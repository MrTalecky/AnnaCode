use crate::{
    AttachmentContent, Message, Provider, ProviderDelta, RateLimits, Reply, ResponseUsage, ToolCall, ToolSpec, transport,
};
use reqwest::{
    Client, RequestBuilder, Url,
    header::{AUTHORIZATION, HeaderValue},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, net::IpAddr, time::Duration};

pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelCatalog {
    Ollama,
    Lmstudio,
    Custom,
}

#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct OpenAiSampling {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repetition_penalty: Option<f64>,
}

#[derive(Default, serde::Serialize)]
pub struct OpenAiGeneration {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(flatten)]
    pub sampling: OpenAiSampling,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_template_kwargs: Option<QwenChatTemplate>,
}

#[derive(serde::Serialize)]
pub struct QwenChatTemplate {
    pub enable_thinking: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
}

pub struct OpenAiProvider {
    client: Client,
    policy: crate::ModelPolicy,
    base: Url,
    endpoint: Url,
    model: String,
    authorization: Option<HeaderValue>,
    generation: OpenAiGeneration,
    request_usage: bool,
    routing_scope: Option<String>,
    connection_diagnostics: bool,
}

impl OpenAiProvider {
    pub fn with_policy(mut self, policy: crate::ModelPolicy) -> Result<Self,String> {
        self.policy = policy.validate()?;
        self.client = transport::streaming_client(policy)?;
        Ok(self)
    }

    pub fn new(base_url: &str, model: &str) -> Result<Self, String> {
        let base = Self::base_url(base_url)?;
        let model = model.trim();
        if model.is_empty() {
            return Err("Enter the model ID exposed by the server.".into());
        }
        let openrouter = base.scheme() == "https"
            && base.host_str() == Some("openrouter.ai")
            && base.port_or_known_default() == Some(443);
        Ok(Self {
            client: transport::streaming_client(Default::default())?,
            policy: Default::default(),
            endpoint: Self::completion_url(&base),
            base,
            model: model.into(),
            authorization: None,
            generation: OpenAiGeneration::default(),
            request_usage: openrouter,
            routing_scope: None,
            connection_diagnostics: false,
        })
    }

    fn base_url(value: &str) -> Result<Url, String> {
        let mut base = Url::parse(value.trim()).map_err(|error| error.to_string())?;
        if !matches!(base.scheme(), "http" | "https")
            || base.host_str().is_none()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err(
                "Enter an HTTP(S) base URL without credentials, a query, or a fragment.".into(),
            );
        }
        let path = base.path().trim_end_matches('/').to_owned();
        base.set_path(&path);
        Ok(base)
    }

    fn completion_url(base: &Url) -> Url {
        let mut endpoint = base.clone();
        let path = format!("{}/chat/completions", base.path().trim_end_matches('/'));
        endpoint.set_path(&path);
        endpoint
    }

    pub fn credential_scope(base_url: &str) -> Result<String, String> {
        let base = Self::base_url(base_url)?;
        Self::check_key_transport(&base)?;
        Ok(Self::completion_url(&base).to_string())
    }

    fn check_key_transport(base: &Url) -> Result<(), String> {
        let loopback = base.host_str().is_some_and(|host| {
            host == "localhost"
                || host
                    .trim_matches(['[', ']'])
                    .parse::<IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        });
        if base.scheme() == "https" || loopback {
            Ok(())
        } else {
            Err("Use HTTPS when sending an API key to a remote endpoint.".into())
        }
    }

    pub fn with_api_key(mut self, key: &str) -> Result<Self, String> {
        Self::check_key_transport(&self.base)?;
        self.authorization = Some(transport::secret(&format!("Bearer {key}"))?);
        Ok(self)
    }

    pub fn with_generation(mut self, generation: OpenAiGeneration) -> Self {
        self.generation = generation;
        self
    }

    pub fn with_stream_usage(mut self) -> Self {
        self.request_usage = true;
        self
    }

    pub fn enable_connection_diagnostics(&mut self) {
        self.connection_diagnostics = true;
    }

    /// Optional provider affinity, never a cache of responses, tools or grants.
    /// Use a fresh provider per turn. The routing ID contains neither raw IDs nor paths.
    pub fn scope_code_cache(
        &mut self,
        session: &str,
        project: &std::path::Path,
        plan: bool,
        bypass: bool,
    ) {
        use sha2::{Digest, Sha256};
        static SALT: std::sync::LazyLock<Option<[u8; 32]>> = std::sync::LazyLock::new(|| {
            let mut salt = [0u8; 32];
            getrandom::fill(&mut salt).ok().map(|_| salt)
        });
        self.routing_scope = None;
        if self.endpoint.as_str() != "https://openrouter.ai/api/v1/chat/completions"
            || session.is_empty()
            || !project.is_absolute()
        {
            return;
        }
        let Some(salt) = *SALT else { return };
        let mut digest = Sha256::new();
        digest.update(salt);
        for part in [
            session.as_bytes(),
            project.as_os_str().as_encoded_bytes(),
            self.model.as_bytes(),
        ] {
            digest.update((part.len() as u64).to_le_bytes());
            digest.update(part);
        }
        digest.update([plan as u8, bypass as u8]);
        self.routing_scope = Some(format!("ac-{:x}", digest.finalize()));
    }

    fn completion_body(&self, messages: Vec<Value>, tools: Vec<Value>) -> Result<Value, String> {
        let mut body = serde_json::to_value(&self.generation).map_err(|error| error.to_string())?;
        body["model"] = json!(self.model);
        if let Some(scope) = &self.routing_scope {
            body["session_id"] = json!(scope);
        }
        body["messages"] = json!(messages);
        body["stream"] = json!(true);
        if self.request_usage {
            body["stream_options"] = json!({"include_usage":true});
        }
        if !tools.is_empty() {
            body["tools"] = json!(tools);
        }
        Ok(body)
    }

    pub fn official(model: &str, key: &str) -> Result<Self, String> {
        Self::new(OPENAI_BASE_URL, model)?.with_stream_usage().with_api_key(key)
    }

    fn authorize(&self, builder: RequestBuilder) -> RequestBuilder {
        if let Some(authorization) = &self.authorization {
            builder.header(AUTHORIZATION, authorization.clone())
        } else {
            builder
        }
    }

    pub async fn reported_model_ids(&self) -> Result<Vec<String>, String> {
        let mut url = self.base.clone();
        let path = format!("{}/models", self.base.path().trim_end_matches('/'));
        url.set_path(&path);
        let response = self.authorize(self.client.get(url).timeout(Duration::from_secs(8)))
            .send().await.map_err(|_| "Could not reach the provider model catalog.")?;
        if !response.status().is_success() {
            return Err(format!("Model catalog returned {}.", response.status()));
        }
        let data = transport::read_metadata(response).await.ok_or("Invalid provider model catalog.")?;
        let rows = data["data"].as_array().ok_or("The provider did not return a model list.")?;
        let mut ids = rows.iter().filter_map(|row| row["id"].as_str())
            .filter(|id| !id.is_empty() && id.len() <= 240
                && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b':' | b'/')))
            .map(str::to_owned).collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }

    pub async fn reported_context(&self, catalog: ModelCatalog) -> Option<u32> {
        let mut url = self.base.clone();
        let path = self.base.path().trim_end_matches('/');
        let path = match catalog {
            ModelCatalog::Ollama => format!("{}/api/ps", path.strip_suffix("/v1")?),
            ModelCatalog::Lmstudio => format!("{}/api/v1/models", path.strip_suffix("/v1")?),
            ModelCatalog::Custom => format!("{path}/models"),
        };
        url.set_path(&path);
        let reply = self
            .authorize(self.client.get(url).timeout(Duration::from_secs(4)))
            .send()
            .await
            .ok()?;
        let json = transport::read_metadata(reply).await?;
        reported_context(catalog, &self.model, &json)
    }
}

fn reported_context(catalog: ModelCatalog, model: &str, data: &Value) -> Option<u32> {
    let tokens = match catalog {
        ModelCatalog::Ollama => {
            let running = data["models"].as_array()?.iter().find(|row| {
                row["model"].as_str().is_some_and(|name| {
                    name == model || name.strip_suffix(":latest") == Some(model)
                })
            })?;
            &running["context_length"]
        }
        ModelCatalog::Lmstudio => {
            let running = data["models"].as_array()?.iter().find_map(|row| {
                let instances = row["loaded_instances"].as_array()?;
                instances
                    .iter()
                    .find(|instance| instance["id"].as_str() == Some(model))
                    .or_else(|| {
                        if row["key"].as_str() == Some(model) && instances.len() == 1 {
                            instances.first()
                        } else {
                            None
                        }
                    })
            })?;
            &running["config"]["context_length"]
        }
        ModelCatalog::Custom => {
            let entry = data["data"]
                .as_array()?
                .iter()
                .find(|row| row["id"].as_str() == Some(model))?;
            &entry["context_length"]
        }
    };
    u32::try_from(tokens.as_u64()?)
        .ok()
        .filter(|count| *count > 0)
}

impl Provider for OpenAiProvider {
    fn model_policy(&self) -> crate::ModelPolicy { self.policy }
    fn model_id(&self) -> &str { &self.model }
    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        mut on_text: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        self.complete_streaming(history, tools, |delta| {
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
        mut on_delta: impl FnMut(ProviderDelta<'_>) + Send,
    ) -> Result<Reply, String> {
        let messages: Vec<_> = history.iter().map(encode_message).collect();
        let tools: Vec<_> = tools
            .iter()
            .map(|tool| {
                json!({"type":"function","function":{
                    "name":tool.name,"description":tool.description,"parameters":tool.schema,
                }})
            })
            .collect();
        let request = self.completion_body(messages, tools)?;
        let builder = self.authorize(self.client.post(self.endpoint.clone()).json(&request));
        let (mut response, first) = transport::send(builder, self.policy).await?;
        if !response.status().is_success() {
            let status = response.status();
            if let Some(authorization) = &self.authorization {
                if self.connection_diagnostics {
                    let body = response.chunk().await.ok().flatten().unwrap_or_default();
                    if let Some(detail) = connection_error_detail(&body, authorization) {
                        return Err(format!("Provider returned {status}. {detail}"));
                    }
                }
                return Err(format!("Provider returned {status}."));
            }
            let body = response.chunk().await.ok().flatten().unwrap_or_default();
            return Err(format!(
                "Provider {status}: {}",
                String::from_utf8_lossy(&body[..body.len().min(1024)])
            ));
        }
        let mut stream = Stream::default();
        stream.usage.rate_limits = RateLimits::openai(response.headers());
        transport::read_stream(response, first, self.policy.idle_secs, |line| {
            stream.line(line, &mut on_delta)?;
            Ok(stream.done)
        })
        .await?;
        // A generic OpenAI-compatible provider may use a different cost unit.
        if self.base.scheme() != "https" || self.base.host_str() != Some("openrouter.ai")
            || self.base.port_or_known_default() != Some(443)
        {
            stream.usage.openrouter_cost = None;
        }
        if stream
            .calls
            .values()
            .any(|call| call.id.is_empty() || call.name.is_empty())
        {
            return Err("Provider returned incomplete tool calls.".into());
        }
        Ok(Reply {
            text: stream.text,
            calls: stream.calls.into_values().collect(),
            usage: stream.usage,
            ..Reply::default()
        })
    }
}

fn connection_error_detail(body: &[u8], authorization: &HeaderValue) -> Option<String> {
    let key = authorization.to_str().ok()?.strip_prefix("Bearer ")?;
    if key.is_empty() || body.len() > 4096 {
        return None;
    }
    let body: Value = serde_json::from_slice(body).ok()?;
    let message = body["error"]["message"].as_str()
        .or_else(|| body["detail"].as_str())
        .or_else(|| body["detail"][0]["msg"].as_str())
        .or_else(|| body["message"].as_str())?;
    let safe = message.replace(key, "[redacted]");
    let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    (!safe.is_empty()).then(|| safe.chars().take(240).collect())
}

fn encode_message(message: &Message) -> Value {
    match message {
        Message::System(text) => json!({"role":"system","content":text}),
        Message::User(text) => json!({"role":"user","content":text}),
        Message::UserWithFiles { text, files } => {
            let mut content = Vec::new();
            if !text.trim().is_empty() {
                content.push(json!({"type":"text","text":text}));
            }
            for file in files {
                let part = match &file.content {
                    Some(AttachmentContent::Text(text) | AttachmentContent::Word { excerpt: text, .. }) => {
                        json!({"type":"text","text":file.text_context(text)})
                    }
                    Some(AttachmentContent::Binary { media_type: "application/octet-stream", .. }) => {
                        json!({"type":"text","text":file.transfer_description()})
                    }
                    Some(AttachmentContent::Binary {
                        media_type: "application/pdf",
                        base64,
                    }) => {
                        json!({"type":"file","file":{"filename":file.name,"file_data":format!("data:application/pdf;base64,{base64}")}})
                    }
                    Some(AttachmentContent::Binary { media_type, base64 }) => {
                        json!({"type":"image_url","image_url":{"url":format!("data:{media_type};base64,{base64}")}})
                    }
                    None => {
                        json!({"type":"text","text":format!("Attachment {} is unavailable.", file.name)})
                    }
                };
                content.push(part);
            }
            if content.iter().all(|part| part["type"] == "text") {
                let text = content
                    .iter()
                    .filter_map(|part| part["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                json!({"role":"user","content":text})
            } else {
                json!({"role":"user","content":content})
            }
        }
        Message::Decision { decision, preface } => {
            json!({"role":"assistant","content":decision.question.as_message(preface)})
        }
        Message::Tool { id, result } => json!({"role":"tool","tool_call_id":id,"content":result}),
        Message::Assistant(reply) if reply.calls.is_empty() => {
            json!({"role":"assistant","content":reply.text})
        }
        Message::Assistant(reply) => {
            let calls: Vec<_> = reply
                .calls
                .iter()
                .map(|call| {
                    json!({"type":"function","id":call.id,
                "function":{"name":call.name,"arguments":call.arguments}})
                })
                .collect();
            json!({"role":"assistant","content":reply.text,"tool_calls":calls})
        }
    }
}

#[derive(Default)]
struct Stream {
    usage: ResponseUsage,
    text: String,
    calls: BTreeMap<u64, ToolCall>,
    done: bool,
    reasoning_bytes: usize,
}

impl Stream {
    fn line(
        &mut self,
        line: &[u8],
        on_delta: &mut impl FnMut(ProviderDelta<'_>),
    ) -> Result<(), String> {
        if self.done {
            return Ok(());
        }
        let text = std::str::from_utf8(line).map_err(|error| error.to_string())?;
        let Some(data) = text.strip_prefix("data:").map(str::trim) else {
            return Ok(());
        };
        if data == "[DONE]" {
            self.done = true;
            return Ok(());
        }
        let value: Value = serde_json::from_str(data)
            .map_err(|error| format!("Invalid provider stream: {error}"))?;
        // Interpret status only from the structured envelope. Provider prose
        // must never masquerade as an internal retry or budget signal.
        for error in [&value["error"], &value["choices"][0]["error"]] {
            if error.is_null() { continue; }
            let code = &error["code"];
            let status = code.as_u64().or_else(|| code.as_str()?.parse().ok());
            if let Some(status @ 400..=599) = status {
                return Err(format!("Provider returned {status}."));
            }
            return Err("Provider stream reported an error.".into());
        }
        if self.usage.reported_model.is_none() {
            self.usage.reported_model = value["model"].as_str().filter(|id| !id.is_empty() && id.len() <= 160 &&
                id.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-/:@+".contains(&c))).map(str::to_owned);
        }
        self.usage.observe_openai(&value["usage"]);
        let choice = &value["choices"][0];
        if let Some(reason) = choice["finish_reason"].as_str()
            && !matches!(reason, "stop" | "tool_calls")
        {
            return Err(format!("Generation stopped: {reason}."));
        }
        let delta = &choice["delta"];
        if let Some(reasoning) = delta["reasoning_content"]
            .as_str()
            .or_else(|| delta["reasoning"].as_str())
            .filter(|text| !text.is_empty())
        {
            crate::emit_reasoning(&mut self.reasoning_bytes, reasoning, on_delta);
        }
        if let Some(text) = delta["content"].as_str().filter(|text| !text.is_empty()) {
            if self.text.len() + text.len() > 1024 * 1024 {
                return Err("Model output is too large.".into());
            }
            self.text.push_str(text);
            on_delta(ProviderDelta::Text(text));
        }
        if let Some(parts) = delta["tool_calls"].as_array() {
            for part in parts {
                let index = part["index"]
                    .as_u64()
                    .ok_or("Tool call is missing a stream index.")?;
                if index >= 32 {
                    return Err("Provider returned too many tool calls.".into());
                }
                let call = self.calls.entry(index).or_insert_with(|| ToolCall {
                    id: String::new(),
                    name: String::new(),
                    arguments: String::new(),
                });
                call.id.push_str(part["id"].as_str().unwrap_or_default());
                call.name
                    .push_str(part["function"]["name"].as_str().unwrap_or_default());
                let part = part["function"]["arguments"].as_str().unwrap_or_default();
                call.arguments.push_str(part);
                if call.arguments.len() > 256 * 1024 {
                    return Err("Tool arguments are too large.".into());
                }
                if !part.is_empty() {
                    on_delta(ProviderDelta::ToolInput { index, name: &call.name, part });
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn qwen_generation_sends_chat_completions_options_and_image_input() {
        use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener};

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut headers = Vec::new();
            while !headers.ends_with(b"\r\n\r\n") {
                headers.push(socket.read_u8().await.unwrap());
                assert!(headers.len() < 8192);
            }
            let headers = String::from_utf8(headers).unwrap();
            assert!(headers.starts_with("POST /api/chat/completions HTTP/1.1"));
            assert!(headers.lines().any(|line| line.eq_ignore_ascii_case("authorization: Bearer test-only")));
            let length = headers.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().unwrap())
            }).unwrap();
            let mut bytes = vec![0; length];
            socket.read_exact(&mut bytes).await.unwrap();
            let response = concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"fixture reasoning\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"OK\"},\"finish_reason\":\"stop\"}]}\n\n",
                "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":21,\"completion_tokens\":3}}\n\n",
                "data: [DONE]\n\n"
            );
            socket.write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nx-ratelimit-limit-requests: 60\r\nx-ratelimit-remaining-requests: 0\r\nx-ratelimit-reset-requests: 1m30s\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()
            ).as_bytes()).await.unwrap();
            serde_json::from_slice::<Value>(&bytes).unwrap()
        });
        let provider = OpenAiProvider::new(&base, "test-model")
            .unwrap()
            .with_stream_usage()
            .with_api_key("test-only")
            .unwrap()
            .with_generation(OpenAiGeneration {
                max_tokens: Some(32_000),
                sampling: OpenAiSampling {
                    temperature: Some(1.0),
                    top_p: Some(0.95),
                    top_k: Some(20),
                    presence_penalty: Some(1.5),
                    repetition_penalty: Some(1.0),
                },
                chat_template_kwargs: Some(QwenChatTemplate {
                    enable_thinking: true,
                    reasoning_effort: Some("medium".into()),
                }),
            });
        let input = Message::UserWithFiles {
            text: "Describe this".into(),
            files: vec![crate::Attachment {
                id: "fixture".into(), name: "fixture.png".into(),
                content: Some(AttachmentContent::Binary {
                    media_type: "image/png".into(), base64: "ABC=".into()
                }),
            }],
        };
        let mut reasoning = String::new();
        let reply = provider.complete_streaming(&[input], &[], |delta| {
            if let ProviderDelta::Reasoning(text) = delta {
                reasoning.push_str(text);
            }
        }).await.unwrap();
        assert_eq!(reply.text, "OK");
        assert_eq!(reply.usage.input_tokens, Some(21));
        assert_eq!(reply.usage.output_tokens, Some(3));
        assert_eq!(reply.usage.rate_limits, Some(RateLimits {
            requests: Some(60), requests_remaining: Some(0), requests_reset: Some("1m30s".into()), ..RateLimits::default()
        }));
        assert_eq!(reasoning, "fixture reasoning");
        let body = server.await.unwrap();
        assert_eq!(body["model"], "test-model");
        assert_eq!(body["stream_options"]["include_usage"], true);
        assert_eq!(body["max_tokens"], 32_000);
        assert_eq!(body["temperature"], 1.0);
        assert_eq!(body["top_p"], 0.95);
        assert_eq!(body["top_k"], 20);
        assert_eq!(body["presence_penalty"], 1.5);
        assert_eq!(body["repetition_penalty"], 1.0);
        assert_eq!(body["chat_template_kwargs"], json!({
            "enable_thinking":true, "reasoning_effort":"medium"
        }));
        assert_eq!(body["messages"][0]["content"][1]["image_url"]["url"], "data:image/png;base64,ABC=");
        assert_eq!(provider.endpoint.path(), "/api/chat/completions");
    }

    #[test]
    fn connection_test_does_not_expose_the_saved_bearer_key() {
        let authorization = transport::secret("Bearer test-secret-challenge").unwrap();
        let body = br#"{"detail":"Model not found. Authorization: Bearer test-secret-challenge"}"#;
        let detail = connection_error_detail(body, &authorization).unwrap();
        assert_eq!(detail, "Model not found. Authorization: Bearer [redacted]");
        assert!(connection_error_detail(b"<html>not an API error</html>", &authorization).is_none());
    }

    #[test]
    fn scopes_a_custom_key_to_the_same_request_url_used_by_the_provider() {
        let endpoint = " https://API.example.test:443/tenant-a/v1/ ";
        let scope = OpenAiProvider::credential_scope(endpoint).unwrap();
        let provider = OpenAiProvider::new(endpoint, "model")
            .unwrap()
            .with_api_key("test-only")
            .unwrap();
        let request = provider
            .authorize(provider.client.post(provider.endpoint.clone()))
            .build()
            .unwrap();
        assert_eq!(request.url().as_str(), scope);
        assert_eq!(
            scope,
            "https://api.example.test/tenant-a/v1/chat/completions"
        );
        assert_eq!(request.headers()[AUTHORIZATION], "Bearer test-only");
        assert!(request.headers()[AUTHORIZATION].is_sensitive());
        assert_ne!(
            OpenAiProvider::credential_scope("https://api.example.test/tenant-b/v1").unwrap(),
            scope
        );
        assert_ne!(
            OpenAiProvider::credential_scope("https://other.example.test/tenant-a/v1").unwrap(),
            scope
        );
        assert!(OpenAiProvider::credential_scope("http://api.example.test/v1").is_err());
        assert!(
            OpenAiProvider::credential_scope("https://user:secret@api.example.test/v1").is_err()
        );
        assert!(OpenAiProvider::credential_scope("http://127.0.0.1:8080/v1").is_ok());
        assert!(OpenAiProvider::credential_scope("http://[::1]:8080/v1").is_ok());
    }

    #[test]
    fn picks_the_context_of_the_selected_model_or_running_instance() {
        let ollama = json!({"models":[{"model":"other","context_length":20},{"model":"demo:latest","context_length":8192}]});
        assert_eq!(
            reported_context(ModelCatalog::Ollama, "demo", &ollama),
            Some(8192)
        );
        let lmstudio = json!({"models":[{
            "key":"demo","loaded_instances":[{"id":"demo-run","config":{"context_length":4096}}],"max_context_length":32768
        },{
            "key":"idle","loaded_instances":[],"max_context_length":131072
        }]});
        assert_eq!(
            reported_context(ModelCatalog::Lmstudio, "demo-run", &lmstudio),
            Some(4096)
        );
        assert_eq!(
            reported_context(ModelCatalog::Lmstudio, "idle", &lmstudio),
            None
        );
        let custom = json!({"data":[{"id":"demo","context_length":64000},{"id":"unreported"},{"id":"invalid","context_length":0}]});
        assert_eq!(
            reported_context(ModelCatalog::Custom, "demo", &custom),
            Some(64000)
        );
        assert_eq!(
            reported_context(ModelCatalog::Custom, "unreported", &custom),
            None
        );
        assert_eq!(
            reported_context(ModelCatalog::Custom, "invalid", &custom),
            None
        );
    }

    #[test]
    fn resumed_request_encodes_the_question_and_the_submitted_answer() {
        let message: Message = serde_json::from_value(json!({"Decision": {
            "preface":"I found a choice.",
            "decision": {
                "id":"decision-1",
                "prompt":"Which format?",
                "options":[{"label":"JSON","detail":"Simple"},{"label":"SQLite","detail":"Queries"}],
                "recommendation":0,
                "suggested_reply":"Use JSON."
            }
        }})).unwrap();
        assert_eq!(
            encode_message(&message),
            json!({
                "role":"assistant",
                "content":"I found a choice.\n\nWhich format?\n1. JSON (recommended): Simple\n2. SQLite: Queries"
            })
        );
        assert_eq!(
            encode_message(&Message::User("Use SQLite instead.".into())),
            json!({
                "role":"user", "content":"Use SQLite instead."
            })
        );
    }

    #[test]
    fn only_structured_stream_status_can_trigger_gateway_retry() {
        for (frame, retry) in [
            (r#"data: {"error":{"code":503,"message":"private"}}"#, true),
            (r#"data: {"choices":[{"error":{"code":"502"}}]}"#, true),
            (r#"data: {"error":{"code":429,"message":"Provider returned 503. private"}}"#, false),
            (r#"data: {"error":{"message":"Could not connect to the model provider. private"}}"#, false),
        ] {
            let error = Stream::default().line(frame.as_bytes(), &mut |_| {}).unwrap_err();
            assert!(!error.contains("private"));
            assert_eq!(crate::transport::retry_send(&error,0), retry);
        }
    }

    #[test]
    fn routes_reasoning_separately_and_encodes_a_multimodal_user_message() {
        let mut stream = Stream::default();
        let mut reason = String::new();
        let mut answer = String::new();
        for line in [
            r#"data: {"choices":[{"delta":{"reasoning":"First "}}]}"#,
            r#"data: {"choices":[{"delta":{"reasoning_content":"check"}}]}"#,
            r#"data: {"choices":[{"delta":{"content":"The answer."}}]}"#,
        ] {
            stream
                .line(line.as_bytes(), &mut |delta| match delta {
                    ProviderDelta::Reasoning(part) => reason.push_str(part),
                    ProviderDelta::Text(part) => answer.push_str(part),
                    ProviderDelta::ToolInput { .. } => {}
                })
                .unwrap();
        }
        assert_eq!(reason, "First check");
        assert_eq!(answer, "The answer.");
        assert_eq!(stream.text, answer);
        let file = crate::Attachment {
            id: "image".into(),
            name: "photo.png".into(),
            content: Some(AttachmentContent::Binary {
                media_type: "image/png",
                base64: "value".into(),
            }),
        };
        let request = encode_message(&Message::UserWithFiles {
            text: "Describe this".into(),
            files: vec![file],
        });
        assert_eq!(request["content"][0]["text"], "Describe this");
        assert_eq!(
            request["content"][1]["image_url"]["url"],
            "data:image/png;base64,value"
        );
    }

    #[test]
    fn collects_tool_arguments_split_over_events() {
        let mut stream = Stream::default();
        let mut staged = String::new();
        for line in [
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"read_file","arguments":"{\"path\":"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"main.rs\"}"}}]}}]}"#,
            r#"data: {"choices":[{"finish_reason":"tool_calls","delta":{}}]}"#,
            "data: [DONE]",
        ] {
            stream.line(line.as_bytes(), &mut |delta| {
                if let ProviderDelta::ToolInput { index: 0, name: "read_file", part } = delta {
                    staged.push_str(part);
                }
            }).unwrap();
        }
        let call = &stream.calls[&0];
        assert_eq!(staged, call.arguments);
        assert_eq!(call.name, "read_file");
        assert_eq!(call.id, "call_1");
        assert_eq!(
            serde_json::from_str::<Value>(&call.arguments).unwrap(),
            json!({"path":"main.rs"})
        );
        assert!(stream.done);
    }
}

#[test]
fn code_affinity_is_private_scoped_and_never_grants_tools() {
    use std::path::Path;
    let endpoint = "https://openrouter.ai/api/v1";
    let key = |host, model, chat, project: &str, plan, bypass| {
        let mut client = OpenAiProvider::new(host, model).unwrap();
        client.scope_code_cache(chat, Path::new(project), plan, bypass);
        client.completion_body(vec![], vec![]).unwrap()["session_id"].clone()
    };
    let id = key(endpoint, "m", "private-chat", "/project", false, false);
    assert!(id.as_str().unwrap().starts_with("ac-"));
    assert!(!id.to_string().contains("private-chat") && !id.to_string().contains("project"));
    assert_eq!(
        id,
        key(endpoint, "m", "private-chat", "/project", false, false)
    );
    for other in [
        key(endpoint, "n", "private-chat", "/project", false, false),
        key(endpoint, "m", "other", "/project", false, false),
        key(endpoint, "m", "private-chat", "/other", false, false),
        key(endpoint, "m", "private-chat", "/project", true, false),
        key(endpoint, "m", "private-chat", "/project", false, true),
    ] {
        assert!(other.is_string());
        assert_ne!(id, other);
    }
    for host in [
        "http://127.0.0.1:11434/v1",
        "https://openrouter.ai.example.com/api/v1",
        "https://openrouter.ai/proxy",
    ] {
        assert!(key(host, "m", "chat", "/project", false, false).is_null());
    }
    let mut client = OpenAiProvider::new(endpoint, "m").unwrap();
    assert!(
        client
            .completion_body(vec![], vec![])
            .unwrap()
            .get("session_id")
            .is_none()
    );
    client.scope_code_cache("private-chat", Path::new("/project"), false, false);
    let first = client
        .completion_body(vec![], vec![json!({"name":"run_check"})])
        .unwrap();
    let second = client.completion_body(vec![], vec![]).unwrap();
    assert_eq!(first["session_id"], second["session_id"]);
    assert_eq!(first["tools"][0]["name"], "run_check");
    assert!(second.get("tools").is_none());
    client.scope_code_cache("", Path::new("/project"), false, false);
    assert!(client.routing_scope.is_none());
}
