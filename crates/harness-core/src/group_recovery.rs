// Results are untrusted evidence, never executable instructions.
use crate::{ToolCall, ToolStatus, transport};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Default, Serialize, Deserialize, Clone)]
pub(super) struct Group {
    version: Option<String>,
    entries: Vec<Entry>,
    #[serde(default)]
    omitted: usize,
}
#[derive(Serialize, Deserialize, Clone)]
struct Entry {
    key: String,
    task: String,
    role: String,
    status: String,
    cause: Option<String>,
    excerpt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    isolated_patch_excerpt: Option<String>,
}

pub(super) fn cause(error: &str) -> Option<&'static str> {
    if transport::interrupted(error) {
        Some("connection interrupted")
    } else if matches!(
        error,
        "The subagent returned an incomplete report."
            | "The subagent did not supply the requested report."
    ) {
        Some("incomplete report")
    } else if error == "Subagent repeated invalid tool input. No actions from this batch ran." {
        Some("invalid tool arguments")
    } else {
        None
    }
}

fn key(role: &str, task: &str) -> String {
    format!("{:x}", Sha256::digest(format!("{role}\0{}", task.trim())))
}

impl Group {
    pub fn active(&self) -> bool {
        !self.entries.is_empty()
    }
    pub fn start(&mut self, version: Option<String>) {
        if !self.active() {
            self.version = version
        }
    }
    pub fn current(&self, version: &Option<String>) -> bool {
        version.is_some() && version == &self.version
    }
    // Only a new, explicitly resumed turn may pick up an unfinished read.
    // An interrupted editor may have published a patch before the crash.
    pub fn resume_reads(&mut self) {
        for entry in &mut self.entries {
            if entry.role == crate::subagent::DELEGATE
                && (entry.status == "pending"
                    || (entry.status == "failed" && entry.cause.is_some()))
            {
                entry.status = "unfinished".into();
            }
        }
    }
    pub fn reserve(&mut self, call: &ToolCall, task: &str) {
        let key = key(&call.name, task);
        if let Some(entry) = self.entries.iter_mut().find(|e| e.key == key) {
            if entry.status == "unfinished" {
                entry.status = "pending".into();
            }
            return;
        }
        self.entries.push(Entry {
            key,
            task: task.chars().take(320).collect(),
            role: call.name.clone(),
            status: "pending".into(),
            cause: None,
            excerpt: String::new(),
            isolated_patch_excerpt: None,
        });
    }
    pub fn prior(&self, role: &str, task: &str) -> Option<String> {
        let key = key(role, task);
        let e = self
            .entries
            .iter()
            .find(|e| e.key == key && e.status != "unfinished")?;
        Some(format!(
            "Assignment already handled ({}). Do not repeat. Earlier result, verify against current files: {}",
            e.status, e.excerpt
        ))
    }
    pub fn record(
        &mut self,
        call: &ToolCall,
        task: &str,
        status: ToolStatus,
        reason: Option<&str>,
        result: &str,
        patch: Option<String>,
    ) {
        let key = key(&call.name, task);
        let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.key == key && e.status == "pending")
        else {
            return;
        };
        let status = match status {
            ToolStatus::Succeeded => "reported",
            ToolStatus::Canceled => "stopped",
            _ => "failed",
        };
        entry.isolated_patch_excerpt = patch;
        entry.status = status.into();
        entry.cause = reason.map(str::to_owned);
        entry.excerpt = result.chars().take(800).collect();
    }
    pub fn packet(&self, mut data: Value) -> Value {
        if self.active() {
            data["group_version"] = json!(self.version);
            data["assignments"] = json!(self.entries);
            data["omitted_assignments"] = json!(self.omitted);
        }
        data
    }
    pub fn snapshot(&self) -> Self {
        let mut saved = self.clone();
        saved.omitted += saved.entries.len().saturating_sub(24);
        saved.entries.truncate(24);
        saved
    }
}

// A stopped /parallel line is withdrawn by the user. Only remove exact,
// role-bound matches. Never drop criteria from a free-form parent request.
pub(super) fn review_scope(task: &str, outcomes: &Value) -> String {
    let Some(rows) = outcomes["assignments"].as_array() else {
        return task.to_owned();
    };
    if task.lines().next().map(str::trim) != Some("/parallel")
        || !rows.iter().any(|row| row["status"] == "stopped")
    {
        return task.to_owned();
    }
    let mut lines = vec!["/parallel"];
    for line in task.lines().skip(1) {
        let text = line.trim().trim_start_matches("- ").trim();
        let (role, task) = match text.strip_prefix("editor:") {
            Some(edit) => ("delegate_code", edit.trim()),
            None => (crate::subagent::DELEGATE, text),
        };
        let id = key(role, task);
        if !rows
            .iter()
            .any(|row| row["status"] == "stopped" && row["key"] == id)
        {
            lines.push(line);
        }
    }
    lines.join("\n")
}

#[test]
fn stopped_lines_leave_review_scope_without_erasing_other_goals() {
    let data = json!({"assignments":[{"key":key(crate::subagent::DELEGATE,"Inspect docs"),"status":"stopped"}]});
    assert_eq!(
        review_scope(
            "/parallel\nInspect docs\neditor: Inspect docs\nReport status",
            &data
        ),
        "/parallel\neditor: Inspect docs\nReport status"
    );
    assert_eq!(review_scope("Inspect docs", &data), "Inspect docs");
}
