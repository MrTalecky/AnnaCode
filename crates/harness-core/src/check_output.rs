use serde::Deserialize;
use serde_json::{Value, json};
use std::ops::Range;

use crate::{Message, ToolCall, ToolSpec, tool_result::ToolFailure};

pub(crate) const TOOL: &str = "read_check_output";
const PREVIEW_BYTES: usize = 2_048;
const PAGE_BYTES: usize = 3_072;

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Read a page of saved output from run_check or read_project_process in this Code chat, without starting or polling a command. Use the result_message from its preview. An optional literal find string starts the page near its next match.",
        schema: json!({"type":"object","properties":{
            "result_message":{"type":"integer","minimum":0},
            "offset":{"type":"integer","minimum":0,"description":"Byte offset from the previous page. Defaults to zero."},
            "find":{"type":"string","minLength":1,"maxLength":160,"description":"Optional exact, case-sensitive text to locate at or after offset."}
        },"required":["result_message"],"additionalProperties":false}),
    }
}

enum Recorded<'a> {
    Check(&'a str),
    Process(ProcessSnapshot),
}

struct ProcessSnapshot(Value);

impl ProcessSnapshot {
    fn parse(result: &str) -> Option<Self> {
        let snapshot: Value = serde_json::from_str(result).ok()?;
        snapshot["process_id"].as_u64()?;
        snapshot["cursor"].as_u64()?;
        snapshot["status"]["state"].as_str()?;
        let chunks = snapshot["output"].as_array()?;
        if !chunks.iter().all(|chunk| {
            chunk["cursor"].is_u64()
                && matches!(chunk["stream"].as_str(), Some("stdout" | "stderr"))
                && chunk["text"].is_string()
        }) {
            return None;
        }
        Some(Self(snapshot))
    }

    fn chunks(&self) -> impl Iterator<Item = (&Value, &str)> {
        self.0["output"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|chunk| {
                (
                    chunk,
                    chunk["text"].as_str().expect("validated process text"),
                )
            })
    }

    fn clip(&self, range: Range<usize>) -> Vec<Value> {
        let mut start = 0;
        self.chunks()
            .filter_map(|(chunk, text)| {
                let from = range.start.saturating_sub(start).min(text.len());
                let to = range.end.saturating_sub(start).min(text.len());
                start += text.len();
                let from = text.ceil_char_boundary(from);
                let to = text.floor_char_boundary(to);
                (from < to).then(|| {
                    json!({
                        "cursor":chunk["cursor"], "stream":chunk["stream"], "text":&text[from..to]
                    })
                })
            })
            .collect()
    }

    fn preview(mut self, reference: usize) -> String {
        let bytes: usize = self.chunks().map(|(_, text)| text.len()).sum();
        let head = self.clip(0..PREVIEW_BYTES / 2);
        let tail = self.clip(
            bytes
                .saturating_sub(PREVIEW_BYTES / 4)
                .max(PREVIEW_BYTES / 2)..bytes,
        );
        self.0
            .as_object_mut()
            .expect("validated snapshot")
            .remove("output");
        self.0["output_preview"] = json!({
            "head":head, "tail":tail, "recorded_bytes":bytes, "result_message":reference,
            "instruction":"Use read_check_output for the recorded text. Use read_project_process with the outer cursor only for new process output."
        });
        self.0.to_string()
    }
}

fn results(history: &[Message]) -> impl Iterator<Item = (usize, Recorded<'_>)> {
    history.iter().enumerate().flat_map(|(index, message)| {
        let calls = match message {
            Message::Assistant(reply) => reply.calls.as_slice(),
            _ => &[],
        };
        calls
            .iter()
            .zip(&history[index + 1..])
            .enumerate()
            .filter_map(move |(offset, (call, message))| {
                let Message::Tool { id, result } = message else {
                    return None;
                };
                if call.id != *id || !oversized(result) {
                    return None;
                }
                let recorded = match call.name.as_str() {
                    "run_check" => Recorded::Check(result),
                    "read_project_process" => Recorded::Process(ProcessSnapshot::parse(result)?),
                    _ => return None,
                };
                Some((index + offset + 1, recorded))
            })
    })
}

pub(crate) fn oversized(result: &str) -> bool {
    result.len() > PREVIEW_BYTES
}

pub(crate) fn has_results(history: &[Message]) -> bool {
    results(history).next().is_some()
}

pub(crate) fn process_evidence(result: &str, reference: usize) -> Option<(u64, u64, String)> {
    if !oversized(result) {
        return None;
    }
    let snapshot = ProcessSnapshot::parse(result)?.0;
    let id = snapshot["process_id"].as_u64()?;
    let cursor = snapshot["cursor"].as_u64()?;
    Some((
        id,
        cursor,
        format!(
            "Project process {id}, cursor {cursor}, status {}, more {}, truncated {}. [read_check_output result_message: {reference}]",
            snapshot["status"], snapshot["more"], snapshot["truncated"],
        ),
    ))
}

pub(crate) fn append_previews(request: &mut Vec<Message>, history: &[Message], start: usize) {
    let output_start = request.len();
    request.extend_from_slice(history);
    for (index, recorded) in results(history) {
        let Message::Tool {
            result: preview, ..
        } = &mut request[output_start + index]
        else {
            unreachable!("recorded result already matched a Tool message");
        };
        *preview = match recorded {
            Recorded::Check(result) => {
                let head = result.floor_char_boundary(PREVIEW_BYTES / 2);
                let tail = result.ceil_char_boundary(result.len() - PREVIEW_BYTES / 4);
                format!(
                    "{}\n[Middle omitted from this preview. Use read_check_output with result_message {} to read the recorded output without rerunning the check.]\n{}",
                    &result[..head],
                    start + index,
                    &result[tail..],
                )
            }
            Recorded::Process(snapshot) => snapshot.preview(start + index),
        };
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadRequest {
    result_message: usize,
    #[serde(default)]
    offset: usize,
    find: Option<String>,
}

pub(crate) fn read(
    history: &[Message],
    start: usize,
    call: &ToolCall,
) -> Result<String, ToolFailure> {
    let request: ReadRequest = serde_json::from_str(&call.arguments)
        .map_err(|_| "Supply the result_message from the saved check preview.")?;
    let recorded = results(history)
        .find_map(|(index, result)| (start + index == request.result_message).then_some(result))
        .ok_or("That saved command output is unavailable in this Code context.")?;
    let text;
    let result: &str = match &recorded {
        Recorded::Check(result) => result,
        Recorded::Process(snapshot) => {
            text = snapshot.chunks().map(|(_, text)| text).collect::<String>();
            &text
        }
    };
    if !result.is_char_boundary(request.offset) {
        return Err("Supply a valid byte offset from the recorded output.".into());
    }
    let mut offset = request.offset;
    if let Some(needle) = request.find.as_deref() {
        if needle.is_empty() || needle.chars().count() > 160 {
            return Err("Search for one literal string of up to 160 characters.".into());
        }
        let Some(relative) = result[offset..].find(needle) else {
            return Ok(json!({"result_message":request.result_message,"found":false}).to_string());
        };
        let matched = offset + relative;
        offset = result.ceil_char_boundary(matched.saturating_sub(256).max(offset));
    }
    let end = result.floor_char_boundary((offset + PAGE_BYTES).min(result.len()));
    let mut page = json!({
        "result_message":request.result_message, "offset":offset,
        "next_offset":(end < result.len()).then_some(end), "total_bytes":result.len(),
    });
    if let Recorded::Process(mut snapshot) = recorded {
        let chunks = snapshot.clip(offset..end);
        snapshot
            .0
            .as_object_mut()
            .expect("validated snapshot")
            .insert("output".into(), json!(chunks));
        page["process"] = snapshot.0;
    } else {
        page["content"] = json!(&result[offset..end]);
    }
    Ok(page.to_string())
}
