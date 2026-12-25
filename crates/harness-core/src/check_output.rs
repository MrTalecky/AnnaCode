use serde::Deserialize;
use serde_json::{Value, json};
use std::ops::Range;

use crate::{Message, ToolCall, ToolSpec, tool_result::ToolFailure};

pub(crate) const TOOL: &str = "read_check_output";
pub(crate) const FILE_TOOL: &str = "read_saved_file";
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

pub(crate) fn file_spec() -> ToolSpec {
    ToolSpec {
        name: FILE_TOOL,
        description: "Read a numbered excerpt from a file snapshot already saved in this Code chat. Use result_message from the preview or handoff. This reads the historical snapshot without opening or verifying the current file. Use read_file when the current on-disk contents are required.",
        schema: json!({"type":"object","properties":{
            "result_message":{"type":"integer","minimum":0},
            "line":{"type":"integer","minimum":1,"description":"Start at this original source line in the saved excerpt. Use instead of offset or find."},
            "offset":{"type":"integer","minimum":0,"description":"Byte offset from the previous saved page. Defaults to zero."},
            "find":{"type":"string","minLength":1,"maxLength":160,"description":"Optional exact, case-sensitive text to locate at or after offset."}
        },"required":["result_message"],"additionalProperties":false}),
    }
}

enum Recorded<'a> {
    Check(&'a str),
    Process(ProcessSnapshot),
    File(FileSnapshot<'a>),
}

struct FileSnapshot<'a> {
    path: &'a str,
    lines: &'a str,
    first_line: usize,
    last_line: usize,
    source_offset: usize,
    next_file_offset: Option<usize>,
}

fn line_number(line: &str) -> Option<usize> {
    line.split_once(" | ")?.0.parse().ok()
}

impl<'a> FileSnapshot<'a> {
    fn parse(call: &ToolCall, result: &'a str) -> Option<Self> {
        let arguments: Value = serde_json::from_str(&call.arguments).ok()?;
        let requested = arguments["path"].as_str()?;
        // Linked folders can be detached independently of the active workspace.
        if requested.contains(':') {
            return None;
        }
        let (header, body) = result.split_once('\n')?;
        let path = header.strip_prefix("File: ")?;
        if path != requested || path.is_empty() {
            return None;
        }
        let body = body
            .strip_prefix("[Reused the unchanged file snapshot from this turn.]\n")
            .unwrap_or(body);
        let (lines, next_file_offset) =
            match body.rsplit_once("\n[File output truncated. Next offset: ") {
                Some((lines, suffix)) => (lines, Some(suffix.strip_suffix(']')?.parse().ok()?)),
                None => (body, None),
            };
        let mut numbered = lines.lines();
        let first_line = line_number(numbered.next()?)?;
        let mut last_line = first_line;
        for line in numbered {
            let number = line_number(line)?;
            if last_line.checked_add(1) != Some(number) {
                return None;
            }
            last_line = number;
        }
        Some(Self {
            path,
            lines,
            first_line,
            last_line,
            source_offset: arguments
                .get("offset")
                .and_then(Value::as_u64)
                .and_then(|offset| usize::try_from(offset).ok())
                .unwrap_or_default(),
            next_file_offset,
        })
    }

    fn metadata(&self) -> Value {
        json!({
            "path":self.path, "first_line":self.first_line, "last_line":self.last_line,
            "source_offset":self.source_offset, "next_file_offset":self.next_file_offset,
        })
    }

    fn offset_for_line(&self, wanted: usize) -> Option<usize> {
        let mut offset = 0;
        for line in self.lines.split_inclusive('\n') {
            if line_number(line) == Some(wanted) {
                return Some(offset);
            }
            offset += line.len();
        }
        None
    }

    fn preview(&self, reference: usize) -> String {
        let mut head_end = 0;
        for line in self.lines.split_inclusive('\n') {
            if head_end + line.len() > PREVIEW_BYTES / 2 {
                break;
            }
            head_end += line.len();
        }
        let tail_cut = self
            .lines
            .len()
            .saturating_sub(PREVIEW_BYTES / 4)
            .max(head_end);
        let tail_cut = self.lines.ceil_char_boundary(tail_cut);
        let tail_start = self.lines[tail_cut..]
            .find('\n')
            .map_or(self.lines.len(), |offset| tail_cut + offset + 1);
        json!({
            "file":self.metadata(),
            "head":&self.lines[..head_end],
            "tail":&self.lines[tail_start..],
            "result_message":reference,
            "instruction":"Use read_saved_file with result_message and an original source line to read the saved excerpt. Use read_file for current file contents or unread offsets."
        }).to_string()
    }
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
                    "read_file" => Recorded::File(FileSnapshot::parse(call, result)?),
                    _ => return None,
                };
                Some((index + offset + 1, recorded))
            })
    })
}

pub(crate) fn oversized(result: &str) -> bool {
    result.len() > PREVIEW_BYTES
}

pub(crate) fn has_results(history: &[Message], tool: &str) -> bool {
    results(history)
        .any(|(_, recorded)| matches!(recorded, Recorded::File(_)) == (tool == FILE_TOOL))
}

pub(crate) fn has_any_results(history: &[Message]) -> bool {
    results(history).next().is_some() || old_catalogs(history).next().is_some()
}

pub(crate) fn has_saved_file(call: &ToolCall, result: &str) -> bool {
    oversized(result) && FileSnapshot::parse(call, result).is_some()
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

// Do not broadcast full connector schemas on every subsequent model round.
// Keep the two newest batches intact for immediate use, including pagination.
// Never replace actual MCP call results or use the index to authorize a call.
fn old_catalogs(history: &[Message]) -> impl Iterator<Item = (usize, &str)> {
    let cutoff = history
        .iter()
        .rposition(|m| matches!(m, Message::User(_) | Message::UserWithFiles { .. }))
        .unwrap_or(0);
    let recent = history
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(i, m)| matches!(m, Message::Assistant(r) if !r.calls.is_empty()).then_some(i))
        .nth(1)
        .unwrap_or(0)
        .max(cutoff);
    history[..recent]
        .iter()
        .enumerate()
        .flat_map(move |(i, m)| {
            let calls = match m {
                Message::Assistant(r) => r.calls.as_slice(),
                _ => &[],
            };
            calls
                .iter()
                .zip(&history[i + 1..recent])
                .enumerate()
                .filter_map(move |(offset, (call, m))| {
                    let Message::Tool { id, result } = m else {
                        return None;
                    };
                    (call.name == "mcp_tools" && call.id == *id && result.len() > 4096)
                        .then_some((i + offset + 1, result.as_str()))
                })
        })
}

pub(crate) fn project_catalogs(projected: &mut [Message], history: &[Message]) {
    for (index, raw) in old_catalogs(history) {
        let Ok(mut page) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        let Some(tools) = page["tools"].as_array() else {
            continue;
        };
        let names: Option<Vec<_>> = tools.iter().map(|t| t["name"].as_str()).collect();
        let Some(names) = names.filter(|n| !n.is_empty()) else {
            continue;
        };
        let names = json!(names);
        page.as_object_mut().unwrap().remove("tools");
        page["historical_tool_names"] = names;
        page["projection_note"] = json!(
            "Historical discovery only. Use mcp_tools on the authorized route for exact schemas if needed. Do not replay operations."
        );
        let summary = page.to_string();
        if summary.len() < raw.len()
            && let Message::Tool { result, .. } = &mut projected[index]
        {
            *result = summary;
        }
    }
}

pub(crate) fn append_previews(request: &mut Vec<Message>, history: &[Message], start: usize) {
    let output_start = request.len();
    request.extend_from_slice(history);
    project_catalogs(&mut request[output_start..], history);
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
            Recorded::File(snapshot) => snapshot.preview(start + index),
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
    line: Option<usize>,
}

pub(crate) fn read(
    history: &[Message],
    start: usize,
    call: &ToolCall,
) -> Result<String, ToolFailure> {
    let request: ReadRequest = serde_json::from_str(&call.arguments)
        .map_err(|_| "Supply the result_message from the saved result preview.")?;
    let recorded = results(history)
        .find_map(|(index, result)| {
            (start + index == request.result_message
                && matches!(result, Recorded::File(_)) == (call.name == FILE_TOOL))
                .then_some(result)
        })
        .ok_or_else(|| {
            // Only offer same-kind receipts from this authorized history slice.
            let mut ids = std::collections::VecDeque::new();
            for (index, result) in results(history) {
                if matches!(result, Recorded::File(_)) == (call.name == FILE_TOOL) {
                    if ids.len() == 4 { ids.pop_front(); }
                    ids.push_back((start + index).to_string());
                }
            }
            if ids.is_empty() {
                "That saved result is unavailable in this Code context. No matching saved previews are available. Do not invent a result_message.".to_owned()
            } else {
                format!("That saved result is unavailable in this Code context. Match the intended preview before using one of these recent result_message values: {}.", ids.make_contiguous().join(", "))
            }
        })?;
    let text;
    let result: &str = match &recorded {
        Recorded::Check(result) => result,
        Recorded::File(snapshot) => snapshot.lines,
        Recorded::Process(snapshot) => {
            text = snapshot.chunks().map(|(_, text)| text).collect::<String>();
            &text
        }
    };
    if !result.is_char_boundary(request.offset) {
        return Err("Supply a valid byte offset from the recorded output.".into());
    }
    let mut offset = request.offset;
    if let Some(line) = request.line {
        if offset != 0 || request.find.is_some() {
            return Err("Use a source line or a byte offset and search, not both.".into());
        }
        let Recorded::File(snapshot) = &recorded else {
            return Err("Source line numbers are only available for saved file snapshots.".into());
        };
        offset = snapshot
            .offset_for_line(line)
            .ok_or_else(|| format!("That source line is outside the saved file excerpt. Use original lines {}–{} for this result_message. For a different range read the current file with read_file if authorized.", snapshot.first_line, snapshot.last_line))?;
    }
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
    let mut end = result.floor_char_boundary((offset + PAGE_BYTES).min(result.len()));
    if matches!(recorded, Recorded::File(_))
        && end < result.len()
        && let Some(boundary) = result[offset..end].rfind('\n')
    {
        end = offset + boundary + 1;
    }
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
        if let Recorded::File(snapshot) = &recorded {
            page["file"] = snapshot.metadata();
        }
        page["content"] = json!(&result[offset..end]);
    }
    Ok(page.to_string())
}
