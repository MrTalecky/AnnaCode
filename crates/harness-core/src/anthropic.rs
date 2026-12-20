use crate::{
    AttachmentContent, Message, Provider, ProviderDelta, RateLimits, Reply, ResponseUsage, ToolCall, ToolSpec, transport,
};
use reqwest::{Client, header::HeaderValue};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const ANTHROPIC_BASE_URL: &str = "https://api.anthropic.com/v1";

pub struct AnthropicProvider {
    client: Client,
    policy: crate::ModelPolicy,
    model: String,
    key: HeaderValue,
}

impl AnthropicProvider {
    pub fn with_policy(mut self, policy: crate::ModelPolicy) -> Result<Self,String> {
        self.policy = policy.validate()?;
        self.client = transport::streaming_client(policy)?;
        Ok(self)
    }

    pub fn new(model: &str, key: &str) -> Result<Self, String> {
        let model = model.trim();
        if model.is_empty() {
            return Err("Enter the model ID exposed by the server.".into());
        }
        Ok(Self {
            client: transport::streaming_client(Default::default())?,
            policy: Default::default(),
            model: model.into(),
            key: transport::secret(key)?,
        })
    }
}

impl Provider for AnthropicProvider {
    fn model_policy(&self) -> crate::ModelPolicy { self.policy }
    fn model_id(&self) -> &str { &self.model }
    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        mut on_text: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        self.request(history, tools, false, |delta| {
            if let ProviderDelta::Text(text) = delta {
                on_text(text);
            }
        })
        .await
    }

    async fn complete_streaming(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        on_delta: impl FnMut(ProviderDelta<'_>) + Send,
    ) -> Result<Reply, String> {
        self.request(history, tools, true, on_delta).await
    }
}

impl AnthropicProvider {
    async fn request(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        thinking: bool,
        mut on_delta: impl FnMut(ProviderDelta<'_>) + Send,
    ) -> Result<Reply, String> {
        let mut request = encode_request(&self.model, history, tools)?;
        let adaptive = [
            "claude-opus-4-6",
            "claude-sonnet-4-6",
            "claude-opus-4-7",
            "claude-opus-4-8",
            "claude-opus-5",
            "claude-sonnet-5",
            "claude-haiku-5",
            "claude-fable-5",
            "claude-mythos",
        ]
        .iter()
        .any(|supported| {
            self.model == *supported
                || self
                    .model
                    .strip_prefix(supported)
                    .is_some_and(|suffix| suffix.starts_with('-'))
        });
        if thinking && adaptive {
            request["thinking"] = json!({"type":"adaptive","display":"summarized"});
            request["max_tokens"] = json!(16_384);
        }
        let builder = self
            .client
            .post(format!("{ANTHROPIC_BASE_URL}/messages"))
            .header("x-api-key", self.key.clone())
            .header("anthropic-version", "2023-06-01")
            .json(&request);
        let (response, first) = transport::send(builder, self.policy).await?;
        if !response.status().is_success() {
            return Err(format!("Anthropic returned {}.", response.status()));
        }
        let mut stream = Stream::default();
        stream.usage.rate_limits = RateLimits::anthropic(response.headers());
        transport::read_stream(response, first, self.policy.idle_secs, |line| stream.line(line, &mut on_delta)).await?;
        stream.finish()
    }
}

fn encode_request(model: &str, history: &[Message], tools: &[ToolSpec]) -> Result<Value, String> {
    let mut system = Vec::new();
    let mut messages: Vec<(&str, Vec<Value>)> = Vec::new();
    for message in history {
        let (role, blocks) = match message {
            Message::System(text) => {
                system.push(text.as_str());
                continue;
            }
            Message::User(text) => ("user", vec![text_block(text)]),
            Message::UserWithFiles { text, files } => {
                let mut blocks = Vec::new();
                if !text.trim().is_empty() {
                    blocks.push(text_block(text));
                }
                for file in files {
                    let block = match &file.content {
                        Some(AttachmentContent::Text(text) | AttachmentContent::Word { excerpt: text, .. }) => {
                            text_block(&file.text_context(text))
                        }
                        Some(AttachmentContent::Binary { media_type: "application/octet-stream", .. }) => {
                            text_block(&file.transfer_description())
                        }
                        Some(AttachmentContent::Binary { media_type, base64 }) => {
                            let kind = if *media_type == "application/pdf" {
                                "document"
                            } else {
                                "image"
                            };
                            json!({"type":kind,"source":{"type":"base64","media_type":media_type,"data":base64.as_ref()}})
                        }
                        None => text_block(&format!("Attachment {} is unavailable.", file.name)),
                    };
                    blocks.push(block);
                }
                ("user", blocks)
            }
            Message::Decision { decision, preface } => (
                "assistant",
                vec![text_block(&decision.question.as_message(preface))],
            ),
            Message::Tool { id, result } => (
                "user",
                vec![json!({
                    "type":"tool_result","tool_use_id":id,"content":result
                })],
            ),
            Message::Assistant(reply) if !reply.anthropic_blocks.is_empty() => {
                ("assistant", reply.anthropic_blocks.clone())
            }
            Message::Assistant(reply) => {
                let mut blocks = Vec::new();
                if !reply.text.trim().is_empty() {
                    blocks.push(text_block(&reply.text));
                }
                for call in &reply.calls {
                    let input: Value = serde_json::from_str(&call.arguments)
                        .map_err(|_| "Saved Anthropic tool arguments are invalid.")?;
                    blocks.push(
                        json!({"type":"tool_use","id":call.id,"name":call.name,"input":input}),
                    );
                }
                ("assistant", blocks)
            }
        };
        if blocks.is_empty() {
            continue;
        }
        if let Some((previous, content)) = messages.last_mut()
            && *previous == role
        {
            content.extend(blocks);
        } else {
            messages.push((role, blocks));
        }
    }
    let messages: Vec<_> = messages
        .into_iter()
        .map(|(role, content)| json!({"role":role,"content":content}))
        .collect();
    let mut request = json!({"model":model,"messages":messages,"stream":true,"max_tokens":4096,"cache_control":{"type":"ephemeral"}});
    if !system.is_empty() {
        // Long, reusable system instructions get their own checkpoint even
        // when the moving end of the dialogue is many blocks away.
        let text = system.join("\n\n");
        let split = text.rfind(crate::routing::CLOCK_PREFIX).unwrap_or(text.len());
        request["system"] = if split >= 8192 {
            let (prefix, tail) = text.split_at(split);
            let mut blocks = vec![json!({"type":"text","text":prefix,"cache_control":{"type":"ephemeral"}})];
            if !tail.is_empty() {
                blocks.push(json!({"type":"text","text":tail}));
            }
            Value::Array(blocks)
        } else {
            json!(text)
        };
    }
    if !tools.is_empty() {
        request["tools"] = json!(
            tools
                .iter()
                .map(|tool| json!({
                    "name":tool.name,"description":tool.description,"input_schema":tool.schema
                }))
                .collect::<Vec<_>>()
        );
    }
    Ok(request)
}

fn text_block(text: &str) -> Value {
    json!({"type":"text","text":text})
}

#[derive(Default)]
struct Stream {
    usage: ResponseUsage,
    text: String,
    blocks: BTreeMap<u64, Value>,
    tool_input: BTreeMap<u64, String>,
    reasoning_bytes: usize,
}

impl Stream {
    fn line(
        &mut self,
        line: &[u8],
        on_delta: &mut impl FnMut(ProviderDelta<'_>),
    ) -> Result<bool, String> {
        let Some(data) = line.strip_prefix(b"data:") else {
            return Ok(false);
        };
        let message: Value =
            serde_json::from_slice(data).map_err(|_| "Invalid Anthropic stream event.")?;
        match message["type"].as_str() {
            Some("message_start") => {
                self.usage.observe_anthropic(&message["message"]["usage"]);
                return Ok(false);
            }
            Some("message_delta") => {
                self.usage.observe_anthropic(&message["usage"]);
                return Ok(false);
            }
            Some("message_stop") => return Ok(true),
            Some("error") => return Err("Anthropic interrupted the response stream.".into()),
            Some("content_block_start" | "content_block_delta") => {}
            _ => return Ok(false),
        }
        let index = message["index"]
            .as_u64()
            .filter(|index| *index < 512)
            .ok_or("Missing or invalid Anthropic block index.")?;
        if message["type"] == "content_block_start" {
            let block = message["content_block"].clone();
            self.emit(block["text"].as_str(), block["thinking"].as_str(), on_delta)?;
            self.blocks.insert(index, block);
        } else {
            let delta = &message["delta"];
            let (field, part) = match delta["type"].as_str() {
                Some("text_delta") => ("text", &delta["text"]),
                Some("thinking_delta") => ("thinking", &delta["thinking"]),
                Some("signature_delta") => ("signature", &delta["signature"]),
                Some("input_json_delta") => {
                    let args = self.tool_input.entry(index).or_default();
                    let part = delta["partial_json"].as_str().unwrap_or_default();
                    args.push_str(part);
                    if args.len() > 256 * 1024 {
                        return Err("Tool arguments are too large.".into());
                    }
                    if let Some(name) = self.blocks.get(&index).and_then(|b| b["name"].as_str()) {
                        on_delta(ProviderDelta::ToolInput { index, name, part });
                    }
                    return Ok(false);
                }
                _ => return Ok(false),
            };
            let part = part.as_str().unwrap_or_default();
            if let Some(block) = self.blocks.get_mut(&index) {
                let value = block[field].as_str().unwrap_or_default();
                if value.len() + part.len() > 1024 * 1024 {
                    return Err("Model output block is too large.".into());
                }
                block[field] = Value::String(format!("{value}{part}"));
            }
            self.emit(
                (field == "text").then_some(part),
                (field == "thinking").then_some(part),
                on_delta,
            )?;
        }
        Ok(false)
    }

    fn emit(
        &mut self,
        text: Option<&str>,
        reasoning: Option<&str>,
        on_delta: &mut impl FnMut(ProviderDelta<'_>),
    ) -> Result<(), String> {
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            if self.text.len() + text.len() > 1024 * 1024 {
                return Err("Model output is too large.".into());
            }
            self.text.push_str(text);
            on_delta(ProviderDelta::Text(text));
        }
        if let Some(reasoning) = reasoning.filter(|text| !text.is_empty()) {
            crate::emit_reasoning(&mut self.reasoning_bytes, reasoning, on_delta);
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Reply, String> {
        let mut calls = Vec::new();
        let mut signed = false;
        for (index, block) in &mut self.blocks {
            match block["type"].as_str() {
                Some("thinking" | "redacted_thinking") => signed = true,
                Some("tool_use") => {
                    if let Some(args) = self
                        .tool_input
                        .remove(index)
                        .filter(|args| !args.is_empty())
                    {
                        block["input"] = serde_json::from_str(&args)
                            .map_err(|_| "Anthropic returned incomplete tool arguments.")?;
                    }
                    let id = block["id"].as_str().filter(|id| !id.is_empty());
                    let name = block["name"].as_str().filter(|name| !name.is_empty());
                    let (Some(id), Some(name), true) = (id, name, block["input"].is_object())
                    else {
                        return Err("Anthropic returned an incomplete tool call.".into());
                    };
                    calls.push(ToolCall {
                        id: id.into(),
                        name: name.into(),
                        arguments: block["input"].to_string(),
                    });
                }
                _ => {}
            }
        }
        Ok(Reply {
            text: self.text,
            calls,
            usage: self.usage,
            anthropic_blocks: if signed {
                self.blocks.into_values().collect()
            } else {
                Vec::new()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_cumulative_usage_and_counts_cache_tokens_once() {
        let mut stream = Stream::default();
        for line in [
            r#"data: {"type":"message_start","message":{"usage":{"input_tokens":7,"cache_creation_input_tokens":9,"cache_read_input_tokens":20,"output_tokens":0}}}"#,
            r#"data: {"type":"message_delta","usage":{"output_tokens":2}}"#,
            r#"data: {"type":"message_delta","usage":{"output_tokens":5}}"#,
        ] {
            stream.line(line.as_bytes(), &mut |_| {}).unwrap();
        }
        let usage = stream.finish().unwrap().usage;
        assert_eq!(usage.input_tokens, Some(36));
        assert_eq!(usage.cache_read_tokens, Some(20));
        assert_eq!(usage.cache_write_tokens, Some(9));
        assert_eq!(usage.output_tokens, Some(5));
    }

    #[test]
    fn groups_parallel_tool_results_in_the_next_user_message() {
        let history = [
            Message::System("Be concise.".into()),
            Message::User("Check two files.".into()),
            Message::Assistant(Reply {
                text: "I’ll read both.".into(),
                calls: ["left", "right"]
                    .into_iter()
                    .map(|id| ToolCall {
                        id: id.into(),
                        name: "read_file".into(),
                        arguments: json!({"path":id}).to_string(),
                    })
                    .collect(),
                ..Reply::default()
            }),
            Message::Tool {
                id: "left".into(),
                result: "A".into(),
            },
            Message::Tool {
                id: "right".into(),
                result: "B".into(),
            },
        ];
        let payload = encode_request("test", &history, &[]).unwrap();
        assert_eq!(payload["cache_control"], json!({"type":"ephemeral"}));
        let first = encode_request("test", &history[..2], &[]).unwrap();
        assert_eq!(first["system"], payload["system"]);
        assert_eq!(first["messages"][0], payload["messages"][0]);
        assert_eq!(payload["system"], "Be concise.");
        assert_eq!(
            payload["messages"][1]["content"][1]["input"],
            json!({"path":"left"})
        );
        assert_eq!(
            payload["messages"][2],
            json!({
                "role":"user","content":[
                    {"type":"tool_result","tool_use_id":"left","content":"A"},
                    {"type":"tool_result","tool_use_id":"right","content":"B"}
                ]
            })
        );
        assert!(payload.get("tools").is_none());
    }

    #[test]
    fn shows_only_reasoning_text_and_replays_unchanged_signed_blocks_for_tools() {
        let mut stream = Stream::default();
        let mut seen = String::new();
        for line in [
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}"#,
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"First step."}}"#,
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"opaque"}}"#,
            r#"data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"read","name":"read_file","input":{"path":"README.md"}}}"#,
        ] {
            stream
                .line(line.as_bytes(), &mut |delta| {
                    if let ProviderDelta::Reasoning(part) = delta {
                        seen.push_str(part);
                    }
                })
                .unwrap();
        }
        let reply = stream.finish().unwrap();
        assert_eq!(seen, "First step.");
        assert!(reply.text.is_empty());
        let payload = encode_request(
            "test",
            &[
                Message::User("Investigate".into()),
                Message::Assistant(reply),
                Message::Tool {
                    id: "read".into(),
                    result: "Done.".into(),
                },
            ],
            &[],
        )
        .unwrap();
        assert_eq!(
            payload["messages"][1]["content"][0],
            json!({"type":"thinking","thinking":"First step.","signature":"opaque"})
        );
        assert_eq!(payload["messages"][1]["content"][1]["id"], "read");
    }

    #[test]
    fn assembles_anthropic_text_and_tool_input_deltas() {
        let mut staged = String::new();
        let mut stream = Stream::default();
        let mut text = String::new();
        let frames = [
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Checking"}}"#,
            r#"data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"one","name":"read_file","input":{}}}"#,
            r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":"}}"#,
            r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\"readme\"}"}}"#,
            r#"data: {"type":"message_stop"}"#,
        ];
        for (index, frame) in frames.iter().enumerate() {
            assert_eq!(
                stream
                    .line(frame.as_bytes(), &mut |part| {
                        match part {
                            ProviderDelta::Text(part) => text.push_str(part),
                            ProviderDelta::ToolInput { index: 1, part, .. } => staged.push_str(part),
                            _ => {}
                        }
                    })
                    .unwrap(),
                index == frames.len() - 1
            );
        }
        let reply = stream.finish().unwrap();
        assert_eq!(text, "Checking");
        assert_eq!(reply.text, text);
        assert_eq!(reply.calls[0].id, "one");
        assert_eq!(serde_json::from_str::<Value>(&staged).unwrap(), json!({"path":"readme"}));
        assert_eq!(
            serde_json::from_str::<Value>(&reply.calls[0].arguments).unwrap(),
            json!({"path":"readme"})
        );
    }
}

#[test]
fn long_system_checkpoint_does_not_duplicate_text_or_mix_usage() {
    let instructions = "stable instructions ".repeat(512);
    let body = encode_request(
        "model",
        &[
            Message::System(instructions.clone()),
            Message::User("First".into()),
        ],
        &[],
    )
    .unwrap();
    assert_eq!(body["system"].as_array().unwrap().len(), 1);
    assert_eq!(body["system"][0]["text"], instructions);
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["cache_control"]["type"], "ephemeral");
    for clock in ["12:00", "12:01"] {
        let full = format!("{instructions}{}{clock}", crate::routing::CLOCK_PREFIX);
        let req = encode_request(
            "model",
            &[Message::System(full.clone()), Message::User("Hi".into())],
            &[],
        )
        .unwrap();
        assert_eq!(req["system"][0], body["system"][0]);
        assert!(req["system"][1].get("cache_control").is_none());
        assert_eq!(
            instructions.clone() + req["system"][1]["text"].as_str().unwrap(),
            full
        );
    }
    let mut first = crate::ResponseUsage::default();
    first.observe_anthropic(&json!({"input_tokens":20,"cache_creation_input_tokens":4096}));
    let mut next = crate::ResponseUsage::default();
    next.observe_anthropic(&json!({"input_tokens":30,"cache_read_input_tokens":4096}));
    assert_eq!(first.input_tokens, Some(4116));
    assert_eq!(next.input_tokens, Some(4126));
    assert_eq!(next.cache_write_tokens, None);
}
