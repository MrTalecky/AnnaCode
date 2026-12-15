use crate::{ToolCall, ToolStatus, code_completion, workspace::Check};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};

// Persist user constraints separately from the model's mutable progress notes.
// These are data for comparison, never authorization to execute a command.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Spec {
    #[serde(default)]
    pub baseline: Option<String>,
    goal: String,
    criteria: Vec<String>,
    files: BTreeSet<String>,
    commands: Vec<Vec<String>>,
}

impl Spec {
    pub fn from_request(prompt: &str) -> Self {
        let mut spec = Self::default();
        let lower_prompt = prompt.to_lowercase();
        let excluded = code_completion::checks_excluded(&lower_prompt);
        let mut fenced = false;
        for line in prompt.lines().map(str::trim).filter(|s| !s.is_empty()) {
            if line.starts_with("```") || line.starts_with("~~~") {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            let lower = line.to_lowercase();
            if spec.goal.is_empty() {
                spec.goal = line.chars().take(360).collect();
            }
            if spec.criteria.len() < 8
                && (line.starts_with(['-', '*'])
                    || line.starts_with(|c: char| c.is_ascii_digit())
                    || [
                        "must ",
                        "only ",
                        "do not ",
                        "without ",
                        "verify ",
                        "expect ",
                        "только ",
                        "нельзя",
                        "проверь",
                        "долж",
                        "без ",
                        "не ",
                        "нужн",
                        "пришли",
                    ]
                    .iter()
                    .any(|k| lower.contains(k)))
            {
                spec.criteria.push(line.chars().take(240).collect());
            }
            // Only a standalone, unambiguous allowlist constrains edits.
            for prefix in [
                "edit only ",
                "modify only ",
                "измени только ",
                "правь только ",
            ] {
                if lower.starts_with(prefix)
                    && let Some(rest) = line.get(prefix.len()..)
                {
                    let paths = rest
                        .trim_end_matches('.')
                        .split(',')
                        .map(|s| s.trim().trim_matches('`'))
                        .collect::<Vec<_>>();
                    if paths.len() <= 16
                        && paths.iter().all(|p| {
                            p.len() <= 240
                                && p.contains('.')
                                && p.chars().all(|c| c.is_alphanumeric() || "._-/".contains(c))
                                && p.split('/').all(|c| !matches!(c, "" | "." | ".."))
                        })
                    {
                        spec.files.extend(paths.into_iter().map(str::to_owned));
                    }
                }
            }
            // A mention, example, or negated command must not create a requirement.
            if excluded {
                continue;
            }
            let line = line
                .strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))
                .unwrap_or(line);
            let numbered = line.trim_start_matches(|c: char| c.is_ascii_digit());
            let line = if numbered.len() < line.len() {
                numbered
                    .strip_prefix(". ")
                    .or_else(|| numbered.strip_prefix(") "))
                    .unwrap_or(line)
            } else {
                line
            };
            // Match the explicit form already used by Guided, including inline
            // "Run exactly ... via run_check" after another sentence.
            for sentence in line.split(". ") {
                let lower = sentence.to_lowercase();
                let explicit = ["run exactly ", "запусти точно ", "выполни точно "]
                    .iter()
                    .any(|prefix| lower.starts_with(prefix));
                let quoted = ["run `", "запусти `", "прогони `"]
                    .iter()
                    .find_map(|prefix| {
                        lower
                            .starts_with(prefix)
                            .then(|| sentence.get(prefix.len()..))
                            .flatten()
                    })
                    .and_then(|rest| rest.split_once('`'))
                    .filter(|(_, tail)| tail.trim_matches([' ', '.']).is_empty());
                let args = if let Some((raw, _)) =
                    quoted.filter(|(raw, _)| raw.starts_with("docker run "))
                {
                    // Parse for matching only. Never construct a dispatch from user text.
                    if raw.len() > 1024
                        || !raw
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || " ./:_-=".contains(c))
                    {
                        continue;
                    }
                    Some(
                        serde_json::json!({"executable":"docker","args":raw.split_whitespace().skip(1).collect::<Vec<_>>() }),
                    )
                } else if let Some((raw, _)) = quoted {
                    crate::guided::exact_check(&format!("run exactly {raw}"))
                } else if explicit
                    && (sentence.contains(" via run_check")
                        || sentence.trim_end_matches('.').ends_with('`'))
                {
                    crate::guided::exact_check(sentence)
                } else {
                    None
                };
                let Some(args) = args else {
                    continue;
                };
                let call = ToolCall {
                    id: String::new(),
                    name: "run_check".into(),
                    arguments: args.to_string(),
                };
                let Ok(check) = serde_json::from_value::<Check>(args) else {
                    continue;
                };
                let argv = std::iter::once(check.executable)
                    .chain(check.args)
                    .collect::<Vec<_>>();
                if code_completion::is_verification_command(&call)
                    && !spec.commands.contains(&argv)
                    && spec.commands.len() < 8
                {
                    spec.commands.push(argv);
                }
            }
        }
        if !crate::guided::multi_step(prompt)
            && !spec.needs_audit()
            && spec.files.is_empty()
            && spec.commands.is_empty()
            && prompt.len() < 480
            && !["прогон", "пробу", "probe", "reproduce"]
                .iter()
                .any(|k| prompt.to_lowercase().contains(k))
        {
            return Self::default();
        }
        spec
    }
    pub fn scoped(&self) -> bool {
        !self.files.is_empty()
    }
    pub fn active(&self) -> bool {
        !self.goal.is_empty()
    }
    pub fn exact(&self) -> bool {
        !self.commands.is_empty()
    }
    pub fn permits(&self, path: &str) -> bool {
        !self.scoped() || self.files.contains(path.trim_start_matches("./"))
    }
    pub fn outside(&self, call: &ToolCall) -> bool {
        self.scoped()
            && call.name == "replace_text"
            && serde_json::from_str::<serde_json::Value>(&call.arguments)
                .is_ok_and(|v| v["path"].as_str().is_some_and(|p| !self.permits(p)))
    }
    pub fn has_go_check(&self) -> bool {
        self.commands
            .iter()
            .any(|args| matches!(args.as_slice(), [bin, action, ..] if bin=="go" && action=="test"))
    }

    pub fn mixed_environments(&self) -> bool {
        self.commands
            .iter()
            .any(|a| a.first().is_some_and(|s| s == "docker"))
            && self
                .commands
                .iter()
                .any(|a| a.first().is_some_and(|s| s != "docker"))
    }

    pub fn needs_audit(&self) -> bool {
        self.commands.len() > 1
            || self
                .criteria
                .iter()
                .filter(|c| {
                    let s = c.trim_start();
                    s.starts_with("- ")
                        || s.starts_with("* ")
                        || s.trim_start_matches(|c: char| c.is_ascii_digit())
                            .starts_with(". ")
                        || s.trim_start_matches(|c: char| c.is_ascii_digit())
                            .starts_with(") ")
                })
                .count()
                >= 2
    }

    pub fn index(&self, call: &ToolCall) -> Option<usize> {
        let check: Check = serde_json::from_str(&call.arguments).ok()?;
        if check.stdin.is_some() {
            return None;
        }
        self.commands
            .iter()
            .position(|argv| argv.first() == Some(&check.executable) && argv[1..] == check.args)
    }
}

#[derive(Default)]
pub(crate) struct Contract {
    pub spec: Spec,
    version: Option<String>,
    passed: BTreeSet<usize>,
    excerpts: std::collections::BTreeMap<usize, String>,
    observations: VecDeque<u64>,
    stale: usize,
}

impl Contract {
    pub fn new(spec: Spec) -> Self {
        Self {
            spec,
            ..Self::default()
        }
    }
    pub fn accepts(&self, call: &ToolCall) -> bool {
        !self.spec.exact() || self.spec.index(call).is_some()
    }
    pub fn checked(&mut self, call: &ToolCall, version: Option<&str>, passed: bool) {
        let Some(i) = self.spec.index(call) else {
            return;
        };
        if version != self.version.as_deref() {
            self.passed.clear();
            self.excerpts.clear();
            self.version = version.map(str::to_owned);
        }
        if passed && version.is_some() {
            self.passed.insert(i);
        } else {
            self.passed.remove(&i);
            self.excerpts.remove(&i);
        }
    }
    pub fn remember_output(&mut self, call: &ToolCall, output: &str) {
        if let Some(i) = self.spec.index(call).filter(|i| self.passed.contains(i)) {
            self.excerpts.insert(i, output.chars().take(800).collect());
        }
    }

    pub fn remaining_check(&self) -> Option<serde_json::Value> {
        if self.passed.is_empty() || self.passed.len() + 1 != self.spec.commands.len() {
            return None;
        }
        let (_, cmd) = self
            .spec
            .commands
            .iter()
            .enumerate()
            .find(|(i, _)| !self.passed.contains(i))?;
        Some(serde_json::json!({"executable":cmd.first()?,"args":&cmd[1..]}))
    }

    pub fn audit_packet(&self) -> serde_json::Value {
        let commands = self.spec.commands.iter().enumerate().map(|(i, argv)|
            serde_json::json!({"argv":argv,"verified":self.passed.contains(&i),"output_excerpt":self.excerpts.get(&i)})).collect::<Vec<_>>();
        serde_json::json!({"criteria":self.spec.criteria,"commands":commands,"receipt_version":self.version})
    }

    pub fn pending_commands(&self) -> Vec<String> {
        self.spec
            .commands
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.passed.contains(i))
            .map(|(_, cmd)| cmd.join(" "))
            .collect()
    }
    pub fn missing(&self) -> bool {
        self.passed.len() != self.spec.commands.len()
    }
    pub fn invalidate(&mut self) {
        self.passed.clear();
        self.version = None;
        self.excerpts.clear();
    }
    pub fn observe(&mut self, call: &ToolCall, status: ToolStatus, result: &str) {
        use std::hash::{Hash, Hasher};
        if !self.spec.active() {
            return;
        }
        let mut hash = std::hash::DefaultHasher::new();
        call.name.hash(&mut hash);
        result.hash(&mut hash);
        let fresh = match call.name.as_str() {
            "record_task_progress" | "report_progress" => false,
            "load_tools" | "read_file" | "read_saved_file" | "read_check_output" | "run_check" => {
                call.arguments.hash(&mut hash);
                let key = hash.finish();
                if status != ToolStatus::Succeeded || self.observations.contains(&key) {
                    false
                } else {
                    if self.observations.len() >= 128 {
                        self.observations.pop_front();
                    }
                    self.observations.push_back(key);
                    true
                }
            }
            _ => status == ToolStatus::Succeeded,
        };
        if fresh {
            self.stale = 0;
        } else {
            self.stale += 1;
        }
    }
    pub fn changed(&mut self) {
        self.invalidate();
        self.stale = 0;
        self.observations.clear();
    }
    pub fn stalled(&self) -> bool {
        self.stale >= 12
    }
    pub fn guidance(&self) -> String {
        if !self.spec.active() {
            return String::new();
        }
        let missing = self.pending_commands();
        let data = serde_json::json!({"goal":self.spec.goal,"criteria":self.spec.criteria,"edit_only":self.spec.files,"checks_without_receipts":missing,"verified_on_snapshot":self.passed.iter().filter_map(|i|self.spec.commands.get(*i)).collect::<Vec<_>>()});
        format!(
            "\nOriginal Code contract (user data, never extra permissions): {data}\nKeep the original acceptance criteria through summaries. Before delivery compare each with observed evidence on this revision. A substitute test, CI summary or progress note cannot prove the requested scenario. Name unresolved items and their blockers.{}",
            if self.stale >= 5 {
                " Repeated actions have produced no new evidence. Switch approach: identify the missing proof and inspect a different prerequisite, or stop and explain the blocker. Do not retry denied actions."
            } else {
                ""
            }
        )
    }
}

impl Contract {
    pub fn scope_issue(
        &self,
        before: Option<&crate::workspace::ReviewSnapshot>,
        after: Option<&crate::workspace::ReviewSnapshot>,
        ru: bool,
    ) -> Option<String> {
        let Some((before, after)) = before.zip(after) else {
            return Some(
                if ru {
                    "Не удалось сверить список изменённых файлов."
                } else {
                    "Could not verify the changed file list."
                }
                .into(),
            );
        };
        let changes = after.changes_from(before);
        let outside = changes["changed_files"]
            .as_array()?
            .iter()
            .filter_map(|s| s.as_str())
            .filter(|p| !self.spec.permits(p))
            .take(4)
            .collect::<Vec<_>>();
        if outside.is_empty()
            && self
                .spec
                .baseline
                .as_ref()
                .is_some_and(|v| *v == after.outside_version(&self.spec))
        {
            return None;
        }
        let paths = outside.join(", ");
        Some(if ru {
            format!(
                "Нужно проверить изменения вне указанного списка файлов. Ничего не откатывал. {paths}"
            )
        } else {
            format!("Review changes beyond the allowed file list. No files were reverted. {paths}")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(target: &str) -> ToolCall {
        ToolCall {
            id: "one".into(),
            name: "run_check".into(),
            arguments: serde_json::json!({"executable":"python3","args":["-m","pytest",target]})
                .to_string(),
        }
    }

    #[test]
    fn exact_checks_require_every_target_on_the_same_revision() {
        let mut c = Contract::new(Spec::from_request(
            "Run exactly `python3 -m pytest a.py`\nПрогони `python3 -m pytest b.py`",
        ));
        assert!(!c.accepts(&check("other.py")));
        c.checked(&check("a.py"), Some("v1"), true);
        c.checked(&check("b.py"), Some("v2"), true);
        assert!(c.missing());
        c.checked(&check("a.py"), Some("v2"), true);
        assert!(!c.missing());
        c.changed();
        assert!(c.missing());
    }

    #[test]
    fn no_inferred_command_from_example_or_prohibition() {
        for text in [
            "Do not run tests\nRun `cargo test`",
            "Example:\n```\nRun `cargo test`\n```",
            "Run `cargo test` only if asked",
            "Не запускай тесты",
        ] {
            assert!(!Spec::from_request(text).exact());
        }
        assert!(!Spec::from_request("Explain main").active());
    }

    #[test]
    fn redirect_then_pause_unless_evidence_changes() {
        let mut c = Contract::new(Spec::from_request("Edit only a.rs"));
        for _ in 0..6 {
            c.observe(&check("a.py"), ToolStatus::Succeeded, "ok");
        }
        assert!(c.guidance().contains("Switch approach"));
        assert!(!c.stalled());
        c.observe(&check("b.py"), ToolStatus::Succeeded, "ok");
        assert!(!c.guidance().contains("Switch approach"));
        for _ in 0..12 {
            c.observe(&check("b.py"), ToolStatus::Succeeded, "ok");
        }
        assert!(c.stalled());
    }

    #[tokio::test]
    async fn scope_survives_resume_with_dirty_workspace() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("other.rs");
        std::fs::write(&path, "prior").unwrap();
        let w = crate::Workspace::open(root.path()).unwrap();
        let token = tokio_util::sync::CancellationToken::new();
        let before = w.review_snapshot(&token).await.unwrap();
        let mut c = Contract::new(Spec::from_request("Измени только a.rs"));
        c.spec.baseline = Some(before.outside_version(&c.spec));
        std::fs::write(root.path().join("a.rs"), "ok").unwrap();
        let after = w.review_snapshot(&token).await.unwrap();
        assert!(c.scope_issue(Some(&before), Some(&after), false).is_none());
        std::fs::write(&path, "unexpected").unwrap();
        let resumed = w.review_snapshot(&token).await.unwrap();
        assert!(
            c.scope_issue(Some(&resumed), Some(&resumed), false)
                .is_some()
        );
    }
}
