use crate::{Message, ToolCall, workspace::Check};
use std::collections::{VecDeque, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

/// At most two pivots per turn. Only suppress repeated read-only inspections,
/// never retry or synthesize commands, approvals or remote calls.
#[derive(Default)]
pub(super) struct Pivot {
    attempts: u8,
    blocked: Vec<(String, serde_json::Value)>,
}
impl Pivot {
    fn key(call: &ToolCall) -> Option<(String,serde_json::Value)> {
        let args:serde_json::Value=serde_json::from_str(&call.arguments).ok()?;
        let inspection=matches!(call.name.as_str(),"read_file"|"read_saved_file"|"read_check_output"|"list_files"|"search_files")
            || (call.name=="run_check" && matches!(args["executable"].as_str(),Some("rg"|"grep"|"ls"|"stat"|"which"|"fd"|"tree"|"find"|"locate"|"file"|"cat"|"head"|"tail"|"nl")))
            || (call.name=="run_check" && serde_json::from_value::<Check>(args.clone()).is_ok_and(|c| {
                matches!((c.executable.as_str(), crate::code_findings::subcommand(&c)),
                    ("docker"|"podman", Some("ps"|"inspect"|"images")) |
                    ("git", Some("status"|"grep"|"rev-parse"|"ls-files"|"log"|"show"|"diff")))
            }));
        inspection.then(|| (call.name.clone(),args))
    }
    pub fn start(&mut self, history:&[Message])->bool {
        if self.attempts >= 2 {return false;}
        let previous = self.blocked.len();
        for key in history.iter().rev().take_while(|m|!matches!(m,Message::User(_)|Message::UserWithFiles{..}))
            .filter_map(|m|if let Message::Assistant(r)=m{Some(&r.calls)}else{None})
            .take(6).flatten().filter_map(Self::key) {
            if !self.blocked.contains(&key) { self.blocked.push(key); }
        }
        if self.blocked.len() == previous { return false; }
        self.attempts += 1;
        true
    }
    pub fn final_pivot(&self) -> bool { self.attempts == 2 && self.active() }
    pub fn active(&self)->bool { !self.blocked.is_empty() }
    pub fn blocks(&self,call:&ToolCall)->bool {Self::key(call).is_some_and(|k| self.blocked.contains(&k))}
    pub fn observe(&mut self,call:&ToolCall,status:crate::ToolStatus) {
        if status==crate::ToolStatus::Succeeded && Self::key(call).is_none() && matches!(call.name.as_str(),"replace_text"|"write_file"|"run_check"|"apply_patch") {
            self.blocked.clear();
        }
    }
}

/// Compare complete batches, ignoring provider-generated IDs. Changed results
/// (even for identical queries) count as progress.
#[derive(Default)]
pub(super) struct Progress {
    recent: VecDeque<u64>,
    last_position: usize,
    discarded: usize,
    quiet_waits: usize,
    // Varying bad paths and argv evade exact-period detection.
    setbacks: VecDeque<bool>,
    failed_run: usize,
    reads: VecDeque<u64>,
    repeats: usize,
    covered_reads: usize,
    batch_read: Option<bool>,
}

impl Progress {
    pub fn stalled(&mut self, position: usize) -> bool {
        if self.last_position == position {
            self.discarded += 1;
        } else {
            self.last_position = position;
            self.discarded = 0;
        }
        self.covered_reads >= 6
            || self.failed_run >= 6
            || self.discarded >= 6
            || (1..=4).any(|period| {
                let n = self.recent.len();
                n >= 4 * period
                    && (n - 3 * period..n).all(|i| self.recent[i] == self.recent[i - period])
            })
    }

    pub fn redirect(&self) -> bool {
        self.failed_run >= 3 || self.setbacks.iter().filter(|v| **v).count() >= 4
    }

    pub fn source_read(&mut self, repeated: bool) {
        self.batch_read = Some(self.batch_read.unwrap_or(true) && repeated);
    }

    pub fn observe_batch(&mut self, batch: &[Message], elapsed: std::time::Duration) {
        // Count decisions rather than individual calls in a parallel batch.
        if let Some(repeated) = self.batch_read.take() {
            self.covered_reads = if repeated { self.covered_reads + 1 } else { 0 };
        }
        // A real blocking poll can legitimately return the same empty cursor.
        // Never exempt immediate polls, errors, mixed batches or completed jobs.
        if elapsed.as_millis() >= 400 && waiting_on_process(batch) {
            self.quiet_waits += 1;
            if self.quiet_waits <= 8 {
                self.recent.clear();
                return;
            }
        } else {
            self.quiet_waits = 0;
        }
        self.observe(batch);
    }

    pub fn inspection(&mut self, name: &str, failed: bool) {
        if !failed && matches!(name, "replace_text" | "write_artifact" | "build_web_artifact" | "apply_patch") {
            self.covered_reads = 0;
            self.batch_read = Some(false);
        }
        if matches!(
            name,
            "run_check" | "read_file" | "read_saved_file" | "read_check_output"
        ) {
            self.failed_run = if failed { self.failed_run + 1 } else { 0 };
            if self.setbacks.len() == 8 {
                self.setbacks.pop_front();
            }
            self.setbacks.push_back(failed);
        } else {
            self.failed_run = 0;
            self.setbacks.clear();
        }
    }

    pub fn revisiting(&self) -> bool {
        self.repeats >= 2 || self.covered_reads >= 2
    }

    pub fn observe(&mut self, batch: &[Message]) {
        let mut hash = DefaultHasher::new();
        for message in batch {
            match message {
                Message::Assistant(reply) => {
                    for call in &reply.calls {
                        call.name.hash(&mut hash);
                        match serde_json::from_str::<serde_json::Value>(&call.arguments) {
                            Ok(value) => value.hash(&mut hash),
                            Err(_) => call.arguments.hash(&mut hash),
                        }
                    }
                }
                Message::Tool { result, .. } => result.hash(&mut hash),
                _ => {
                    self.recent.clear();
                    return;
                }
            }
        }
        if self.recent.len() == 16 {
            self.recent.pop_front();
        }
        let fingerprint = hash.finish();
        // Compare arguments and results, excluding call IDs. Never suppress a read.
        if matches!(batch, [Message::Assistant(reply), Message::Tool { result, .. }]
            if reply.calls.len() == 1 && reply.calls[0].name == "read_file" && !result.starts_with("Tool error:")) {
            if self.reads.contains(&fingerprint) {
                self.repeats += 1;
            } else {
                self.repeats = 0;
            }
            if self.reads.len() == 12 { self.reads.pop_front(); }
            self.reads.push_back(fingerprint);
        } else {
            self.reads.clear();
            self.repeats = 0;
        }
        self.recent.push_back(fingerprint);
    }
}

fn waiting_on_process(batch: &[Message]) -> bool {
    let [Message::Assistant(reply), Message::Tool { id, result }] = batch else {
        return false;
    };
    let [call] = reply.calls.as_slice() else {
        return false;
    };
    if call.name != "read_project_process" || call.id != *id {
        return false;
    }
    let Ok(args) = serde_json::from_str::<serde_json::Value>(&call.arguments) else {
        return false;
    };
    let Ok(data) = serde_json::from_str::<serde_json::Value>(result) else {
        return false;
    };
    args["wait_ms"].as_u64().unwrap_or(0) >= 500
        && args["process_id"].is_u64()
        && args["process_id"] == data["process_id"]
        && data["cursor"].as_u64() == Some(args["after"].as_u64().unwrap_or(0))
        && data["status"]["state"] == "running"
        && data["output"].as_array().is_some_and(Vec::is_empty)
}

// Repair only unambiguous transport encoding. Never parse a shell command,
// infer argv or bypass schema visibility, validation or approval.
pub fn normalize_lists(call: &mut ToolCall) {
    // Decode only the expected array type, never shell syntax or nested JSON strings.
    let key = match call.name.as_str() {
        crate::task_progress::TOOL => "steps",
        crate::deferred_tools::LOAD => "names",
        "run_check" => "args",
        _ => return,
    };
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&call.arguments) else { return };
    let Some(raw) = value[key].as_str() else { return };
    let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(raw) else { return };
    if items.iter().all(|v| if key == "steps" { v.is_object() } else { v.is_string() }) {
        value[key] = items.into();
        call.arguments = value.to_string();
    }
}

pub fn normalize(call: &mut ToolCall) {
    if !matches!(
        call.name.as_str(),
        "read_file" | "read_artifact" | "read_check_output" | "read_saved_file" | "run_check"
    ) {
        return;
    }
    let Ok(serde_json::Value::Object(mut obj)) = serde_json::from_str(&call.arguments) else {
        return;
    };
    if call.name != "run_check" {
        for key in ["line", "limit", "offset", "result_message"] {
            if let Some(raw) = obj.get(key).and_then(|v| v.as_str())
                && raw.bytes().all(|b| b.is_ascii_digit())
                && let Ok(n) = raw.parse::<usize>()
            {
                obj.insert(key.into(), n.into());
            }
        }
        call.arguments = serde_json::Value::Object(obj).to_string();
        return;
    }
    // Only "." is unambiguously the existing working directory. Never
    // drop another directory, infer a shell invocation or shorten a path.
    if obj.get("cwd").and_then(|v| v.as_str()) == Some(".") {
        obj.remove("cwd");
    }
    // Text is the only native format. Leave any other format for validation.
    if obj.get("output_format").and_then(|v| v.as_str()) == Some("text") {
        obj.remove("output_format");
    }
    if !obj.contains_key("args")
        && let Some(value) = obj.remove("arguments")
    {
        obj.insert("args".into(), value);
    }
    if let Some(serde_json::Value::String(raw)) = obj.get("args")
        && let Ok(args) = serde_json::from_str::<Vec<String>>(raw)
    {
        obj.insert("args".into(), serde_json::json!(args));
    }
    let value = serde_json::Value::Object(obj);
    if serde_json::from_value::<Check>(value.clone()).is_ok() {
        call.arguments = value.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn covered_ranges_survive_interleaved_probes_but_fresh_batches_reset() {
        let mut p = Progress::default();
        for n in 1..=6 {
            p.source_read(true);
            p.inspection("run_check", false);
            p.observe_batch(&[Message::User("probe".into())], std::time::Duration::ZERO);
            assert_eq!(p.revisiting(), n >= 2);
            assert_eq!(p.stalled(n), n == 6);
        }
        p.source_read(true);
        p.source_read(false);
        p.observe_batch(&[], std::time::Duration::ZERO);
        assert!(!p.stalled(7));
        assert!(!p.revisiting());
    }

    #[test]
    fn blocking_wait_has_bounded_grace_but_fast_poll_stalls() {
        let batch = [
            Message::Assistant(crate::Reply {
                calls: vec![ToolCall {
                    id: "poll".into(),
                    name: "read_project_process".into(),
                    arguments: json!({"process_id":1,"after":2,"wait_ms":500}).to_string(),
                }],
                ..Default::default()
            }),
            Message::Tool {
                id: "poll".into(),
                result: json!({
                    "process_id":1,"cursor":2,"status":{"state":"running"},"output":[]
                })
                .to_string(),
            },
        ];
        for (elapsed, limit) in [(0, 4), (500, 12)] {
            let mut progress = Progress::default();
            for n in 1..=limit {
                progress.observe_batch(&batch, std::time::Duration::from_millis(elapsed));
                assert_eq!(progress.stalled(n * 2), n == limit);
            }
        }
    }

    #[test]
    fn intermittent_failures_warn_without_stopping_fresh_work() {
        let mut p = Progress::default();
        for n in 1..=8 {
            p.inspection("read_file", n % 2 == 0);
            assert!(!p.stalled(n));
        }
        assert!(p.redirect());
        for n in 9..=20 {
            p.inspection("run_check", false);
            assert!(!p.stalled(n));
        }
        assert!(!p.redirect());
    }

    #[test]
    fn only_repair_unambiguous_arrays() {
        let repair = |input: serde_json::Value| {
            let mut call = ToolCall {
                id: "a".into(),
                name: "run_check".into(),
                arguments: input.to_string(),
            };
            normalize(&mut call);
            serde_json::from_str::<serde_json::Value>(&call.arguments).unwrap()
        };
        let expected = json!({"executable":"git","args":["status","a b"]});
        assert_eq!(
            repair(json!({"executable":"git","args":"[\"status\",\"a b\"]"})),
            expected
        );
        assert_eq!(
            repair(json!({"executable":"git","arguments":["status","a b"]})),
            expected
        );
        for input in [
            json!({"executable":"git","args":["status"],"output_format":"json"}),
            json!({"executable":"git","args":"status a b"}),
            json!({"executable":"git","args":[],"arguments":["status"]}),
            json!({"executable":"git","args":"[]","extra":true}),
        ] {
            assert_eq!(repair(input.clone()), input);
        }
    }
}

#[test]
fn list_decoding_is_typed_and_does_not_infer_commands() {
    for (name, key, raw, decode) in [
        ("run_check", "args", r#"["-c","echo ok"]"#, true),
        ("run_check", "args", "echo ok", false),
        ("run_check", "args", "[1]", false),
        ("load_tools", "names", r#"["run_check"]"#, true),
        ("record_task_progress", "steps", r#"["untyped"]"#, false),
        ("mcp_call", "args", "[]", false),
    ] {
        let mut c = ToolCall {
            name: name.into(),
            id: "batch".into(),
            arguments: serde_json::json!({(key):raw}).to_string(),
        };
        normalize_lists(&mut c);
        let value: serde_json::Value = serde_json::from_str(&c.arguments).unwrap();
        assert_eq!(value[key].is_array(), decode);
    }
}
