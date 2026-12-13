use crate::{Message, ToolCall, workspace::Check};
use std::collections::{VecDeque, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

/// Compare complete batches, ignoring provider-generated IDs. Changed results
/// (even for identical queries) count as progress.
#[derive(Default)]
pub(super) struct Progress {
    recent: VecDeque<u64>,
    last_position: usize,
    discarded: usize,
    quiet_waits: usize,
}

impl Progress {
    pub fn stalled(&mut self, position: usize) -> bool {
        if self.last_position == position {
            self.discarded += 1;
        } else {
            self.last_position = position;
            self.discarded = 0;
        }
        self.discarded >= 6
            || (1..=4).any(|period| {
                let n = self.recent.len();
                n >= 4 * period
                    && (n - 3 * period..n).all(|i| self.recent[i] == self.recent[i - period])
            })
    }

    pub fn observe_batch(&mut self, batch: &[Message], elapsed: std::time::Duration) {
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
        self.recent.push_back(hash.finish());
    }
}

fn waiting_on_process(batch: &[Message]) -> bool {
    let [Message::Assistant(reply), Message::Tool { id, result }] = batch else { return false };
    let [call] = reply.calls.as_slice() else { return false };
    if call.name != "read_project_process" || call.id != *id { return false; }
    let Ok(args) = serde_json::from_str::<serde_json::Value>(&call.arguments) else { return false };
    let Ok(data) = serde_json::from_str::<serde_json::Value>(result) else { return false };
    args["wait_ms"].as_u64().unwrap_or(0) >= 500
        && args["process_id"].is_u64() && args["process_id"] == data["process_id"]
        && data["cursor"].as_u64() == Some(args["after"].as_u64().unwrap_or(0))
        && data["status"]["state"] == "running"
        && data["output"].as_array().is_some_and(Vec::is_empty)
}

// Repair only unambiguous transport encoding. Never parse a shell command,
// discard fields or bypass schema visibility, validation or approval.
pub fn normalize(call: &mut ToolCall) {
    if call.name != "run_check" {
        return;
    }
    let Ok(serde_json::Value::Object(mut obj)) = serde_json::from_str(&call.arguments) else {
        return;
    };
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
    fn blocking_wait_has_bounded_grace_but_fast_poll_stalls() {
        let batch = [
            Message::Assistant(crate::Reply { calls: vec![ToolCall {
                id: "poll".into(), name: "read_project_process".into(),
                arguments: json!({"process_id":1,"after":2,"wait_ms":500}).to_string(),
            }], ..Default::default() }),
            Message::Tool { id: "poll".into(), result: json!({
                "process_id":1,"cursor":2,"status":{"state":"running"},"output":[]
            }).to_string() },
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
            json!({"executable":"git","args":"status a b"}),
            json!({"executable":"git","args":[],"arguments":["status"]}),
            json!({"executable":"git","args":"[]","extra":true}),
        ] {
            assert_eq!(repair(input.clone()), input);
        }
    }
}
