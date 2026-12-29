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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    review_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<VersionTarget>,
}

// A version check is scoped to one user-named marker. Do not infer a
// successful deployment from a command exit code or from an agent's prose.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct VersionTarget {
    path: String,
    expected: String,
    observed: Option<String>,
}

impl VersionTarget {
    pub(super) fn parse(task: &str) -> Option<Self> {
        let words = task.split_whitespace().collect::<Vec<_>>();
        let [verb, noun, expected, prep, path] = words.as_slice() else {
            return None;
        };
        let prefix = format!("{verb} {noun} {prep}").to_lowercase();
        if !matches!(
            prefix.as_str(),
            "verify version in" | "check version in" | "проверь версию в"
        ) {
            return None;
        }
        let expected = expected.trim_matches('`');
        let path = path.trim_end_matches('.').trim_matches('`');
        if expected.is_empty() || expected.len() > 128 || path.is_empty() || path.len() > 512 {
            return None;
        }
        Some(Self {
            path: path.into(),
            expected: expected.into(),
            observed: None,
        })
    }

    pub(super) fn confirm(&mut self, workspace: &crate::Workspace) -> Result<String, String> {
        if self.verify(workspace) {
            Ok(format!("{}: verified {}.", self.path, self.expected))
        } else {
            Err(format!(
                "Version unconfirmed for {}. Expected {}, observed {}.",
                self.path,
                self.expected,
                self.observed.as_deref().unwrap_or("unknown")
            ))
        }
    }

    fn verify(&mut self, workspace: &crate::Workspace) -> bool {
        self.observed = workspace.version_marker(&self.path);
        self.observed.as_deref() == Some(&self.expected)
    }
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
            review_id: None,
            target: if call.name == crate::subagent::DELEGATE && call.id.starts_with("parallel_") {
                VersionTarget::parse(task)
            } else {
                None
            },
        });
    }
    pub fn bind_review(&mut self, call: &ToolCall, task: &str, id: &str) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.key == key(&call.name, task))
        {
            entry.review_id = Some(id.to_owned());
        }
    }

    pub fn verify_target(
        &mut self,
        call: &ToolCall,
        task: &str,
        w: &crate::Workspace,
    ) -> Result<(), String> {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.key == key(&call.name, task) && e.status == "pending")
            && let Some(target) = &mut entry.target
        {
            target.confirm(w)?;
        }
        Ok(())
    }

    // Reconcile on explicit continuation only. Never dispatch an editor
    // because of a lost response, even if HEAD changed during the outage.
    pub fn reconcile(
        &mut self,
        workspace: &crate::Workspace,
        version: Option<String>,
        store: Option<&crate::ReviewStore>,
        host: &impl crate::Host,
    ) -> Result<(), String> {
        let stale = !self.current(&version);
        for entry in &mut self.entries {
            if entry.status == "stopped" {
                continue;
            }
            if entry.role == crate::subagent::DELEGATE {
                if let Some(target) = &mut entry.target {
                    if !target.verify(workspace) || entry.status != "reported" {
                        entry.status = "unfinished".into();
                    }
                } else if stale && entry.status == "reported" {
                    entry.status = "unfinished".into();
                }
                if entry.status == "unfinished" {
                    entry.excerpt.clear();
                }
                continue;
            }
            if let (Some(store), Some(id)) = (store, &entry.review_id)
                && let Some(review) = store.restore_draft(workspace.path(), id)?
                && review
                    .files
                    .iter()
                    .any(|name| !review.applied_files.contains(name))
            {
                entry.isolated_patch_excerpt = Some(review.patch.chars().take(1024).collect());
                host.emit(crate::Event::SubagentReviewRecovered {
                    review_id: id.clone(),
                    task: entry.task.clone(),
                    interrupted: entry.status != "reported" || stale,
                });
            }
            if entry.status == "pending" || stale {
                entry.status = "failed".into();
                entry.cause = None;
                entry.excerpt = "Editor interrupted or workspace changed. Inspect the patch before continuing. Do not repeat the edit.".into();
            }
        }
        self.version = version;
        self.resume_reads();
        Ok(())
    }

    // Only the original user-authored /parallel list may create new work.
    // The journal stores shortened display text, never execute that text.
    pub fn pending_reads(&self, request: &str, turn: &str) -> Vec<ToolCall> {
        if self.omitted > 0 {
            return Vec::new();
        }
        let Ok(Some(calls)) = crate::subagent::parallel_calls(request, true) else {
            return Vec::new();
        };
        calls
            .into_iter()
            .filter_map(|mut call| {
                if call.name != crate::subagent::DELEGATE {
                    return None;
                }
                let args: Value = serde_json::from_str(&call.arguments).ok()?;
                let k = key(&call.name, args["task"].as_str()?);
                if !self
                    .entries
                    .iter()
                    .any(|entry| entry.key == k && entry.status == "unfinished")
                {
                    return None;
                }
                call.id.push_str(&format!("_{turn}"));
                Some(call)
            })
            .collect()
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
    // A group of explicit marker checks with optional patch proposals can
    // be summarized from receipts alone. Never infer a change to the user's files.
    pub fn receipt(
        &self,
        w: &crate::Workspace,
        store: Option<&crate::ReviewStore>,
        ru: bool,
    ) -> Option<String> {
        if self.omitted != 0 || !self.entries.iter().any(|entry| entry.target.is_some()) {
            return None;
        }
        let mut lines = Vec::new();
        for entry in &self.entries {
            if entry.status == "stopped" {
                lines.push(if ru { "- Задание остановлено пользователем." } else { "- Assignment stopped by the user." }.to_owned());
                continue;
            }
            if entry.status != "reported" {
                return None;
            }
            let line = if let Some(marker) = &entry.target {
                if marker.observed.as_ref() != Some(&marker.expected)
                    || w.version_marker(&marker.path).as_ref() != Some(&marker.expected)
                {
                    return None;
                }
                let verb = if ru {
                    "версия подтверждена"
                } else {
                    "verified"
                };
                format!(
                    "- `{}` · {verb} `{}`",
                    marker.path.replace('`', "'"),
                    marker.expected
                )
            } else {
                if entry.role == crate::subagent::DELEGATE {
                    return None;
                }
                let review = store?.read(w.path(), entry.review_id.as_deref()?).ok()?;
                if review.files.is_empty() || !review.applied_files.is_empty() {
                    return None;
                }
                let files = review
                    .files
                    .iter()
                    .map(|name| format!("`{}`", name.replace(['`', '\n', '\r'], "'")))
                    .collect::<Vec<_>>()
                    .join(", ");
                if ru {
                    format!(
                        "- {files} · Сохранён только diff из отдельной рабочей копии. Изменения ещё не применены к проекту."
                    )
                } else {
                    format!(
                        "- {files} · Only an isolated diff is saved for your review. Changes have not been applied to the project."
                    )
                }
            };
            lines.push(line);
        }
        Some(lines.join("\n"))
    }

    // A long independent list may not fit into a single generation. Only
    // complete, bounded explorer reports can be offered as a *candidate*.
    // This is intentionally not a typed receipt and never overrides review.
    pub fn report_candidate(&self, prompt: &str) -> Option<String> {
        let calls = crate::subagent::parallel_calls(prompt, false).ok()??;
        if self.omitted != 0 || calls.len() != self.entries.len() { return None; }
        let mut lines = Vec::new();
        for call in calls {
            let args: Value = serde_json::from_str(&call.arguments).ok()?;
            let task = args["task"].as_str()?;
            let expected = key(&call.name, task);
            let e = self.entries.iter().find(|e| e.key == expected)?;
            if e.status != "reported" || e.target.is_some() || e.role != crate::subagent::DELEGATE
                || e.excerpt.trim().is_empty() || e.excerpt.chars().count() >= 800
                || e.excerpt.contains("```") { return None; }
            lines.push(e.excerpt.trim());
        }
        let candidate = format!("```text\n{}\n```", lines.join("\n"));
        (prompt.len() + candidate.len() <= 24 * 1024).then_some(candidate)
    }

    pub fn packet(&self, mut data: Value) -> Value {
        if self.active() {
            data["group_version"] = json!(self.version);
            let mut rows = json!(self.entries);
            // The child saw its own checkout. "I updated the file" in that
            // report is not evidence that a patch was applied to the project.
            for row in rows.as_array_mut().expect("serialized entries") {
                if row["status"] == "reported" && row["isolated_patch_excerpt"].is_string() {
                    row["excerpt"] = json!("Proposed change in an isolated worktree. Review the saved diff. No application to the main workspace was requested.");
                }
            }
            data["assignments"] = rows;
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


#[test]
fn report_candidate_needs_complete_matching_explorers() {
    let prompt = "/parallel\nfirst\nsecond";
    let calls = crate::subagent::parallel_calls(prompt, false).unwrap().unwrap();
    let mut group = Group::default();
    for (call, task) in calls.iter().zip(["first", "second"]) {
        group.reserve(call, task);
        group.record(call, task, ToolStatus::Succeeded, None, task, None);
    }
    assert!(group.report_candidate(prompt).unwrap().contains("first\nsecond"));
    assert!(group.report_candidate("/parallel\nfirst\nother").is_none());
    group.entries[0].status = "stopped".into();
    assert!(group.report_candidate(prompt).is_none());
    group.entries[0].status = "reported".into();
    group.entries[0].excerpt = "x".repeat(800);
    assert!(group.report_candidate(prompt).is_none());
}
