use serde::Deserialize;
use serde_json::json;

use crate::{Message, ToolCall, ToolSpec, tool_result::ToolFailure};

pub(crate) const TOOL: &str = "read_check_output";
const PREVIEW_BYTES: usize = 2_048;
const PAGE_BYTES: usize = 3_072;

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Read a page of a saved run_check result from this Code chat without running the command again. Use the result_message reference in the check preview. An optional literal find string starts the page near its next match.",
        schema: json!({"type":"object","properties":{
            "result_message":{"type":"integer","minimum":0},
            "offset":{"type":"integer","minimum":0,"description":"Byte offset from the previous page. Defaults to zero."},
            "find":{"type":"string","minLength":1,"maxLength":160,"description":"Optional exact, case-sensitive text to locate at or after offset."}
        },"required":["result_message"],"additionalProperties":false}),
    }
}

fn results(history: &[Message]) -> impl Iterator<Item = (usize, &str)> {
    history.iter().enumerate().flat_map(|(index, message)| {
        let calls = match message {
            Message::Assistant(reply) => reply.calls.as_slice(),
            _ => &[],
        };
        calls
            .iter()
            .zip(&history[index + 1..])
            .enumerate()
            .filter_map(move |(offset, (call, result))| match result {
                Message::Tool { id, result }
                    if call.id == *id && call.name == "run_check" && oversized(result) =>
                {
                    Some((index + offset + 1, result.as_str()))
                }
                _ => None,
            })
    })
}

pub(crate) fn oversized(result: &str) -> bool {
    result.len() > PREVIEW_BYTES
}

pub(crate) fn has_results(history: &[Message]) -> bool {
    results(history).next().is_some()
}

pub(crate) fn append_previews(request: &mut Vec<Message>, history: &[Message], start: usize) {
    let output_start = request.len();
    request.extend_from_slice(history);
    for (index, result) in results(history) {
        let Message::Tool {
            result: preview, ..
        } = &mut request[output_start + index]
        else {
            unreachable!("recorded result already matched a Tool message");
        };
        let head = result.floor_char_boundary(PREVIEW_BYTES / 2);
        let tail = result.ceil_char_boundary(result.len() - PREVIEW_BYTES / 4);
        *preview = format!(
            "{}\n[Middle omitted from this preview. Use read_check_output with result_message {} to read the recorded output without rerunning the check.]\n{}",
            &result[..head],
            start + index,
            &result[tail..],
        );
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
    let result = results(history)
        .find_map(|(index, result)| (start + index == request.result_message).then_some(result))
        .ok_or("That saved check output is unavailable in this Code context.")?;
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
    Ok(json!({
        "result_message":request.result_message, "offset":offset,
        "next_offset":(end < result.len()).then_some(end), "total_bytes":result.len(),
        "content":&result[offset..end],
    })
    .to_string())
}
