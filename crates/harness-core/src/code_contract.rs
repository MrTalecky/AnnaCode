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
    #[serde(default)]
    scenarios: Vec<String>,
    files: BTreeSet<String>,
    commands: Vec<Vec<String>>,
    #[serde(default)]
    reads: Vec<String>,
}

// Catch a runner invoked with only the trailing flags of the user's check.
// Ask for corrected arguments. Never fill in missing arguments or execute them.
pub(crate) fn omitted_arguments(call: &ToolCall, expected: &serde_json::Value) -> bool {
    if call.name != "run_check" { return false; }
    let Ok(actual) = serde_json::from_str::<Check>(&call.arguments) else { return false };
    let Some(args) = expected["args"].as_array() else { return false };
    if expected["executable"] != actual.executable || actual.args.is_empty() { return false; }
    if actual.args.len() < args.len() {
        return actual.args.iter().all(|arg| arg.starts_with('-'))
            && args.ends_with(&actual.args.iter().map(|arg| serde_json::json!(arg)).collect::<Vec<_>>());
    }
    // A lost dash can turn a runner option into a positional target.
    // Ask for a corrected call, never rewrite or approve the proposed command.
    let mut missing = false;
    actual.args.len()==args.len() && actual.args.iter().zip(args).all(|(got,want)| {
        if want==got { return true; }
        missing = want.as_str().is_some_and(|s|s.starts_with('-') && !got.is_empty()
            && s.trim_start_matches('-')==got);
        missing
    }) && missing
}

impl Spec {
    pub fn resume_constraints(&self)->serde_json::Value {
        // Do not duplicate raw argv or env assignments in the provider prefix.
        serde_json::json!({"criteria":self.criteria,"scenarios":self.scenarios,"required_checks":self.commands.len()})
    }

    pub fn retain_scope(&mut self, prior: &Self, prompt: &str) {
        if !prior.reads.is_empty() && self.reads.is_empty()
            && crate::task_scope::continues_verification(prompt)
        {
            // Keep the obligation, not the old contents or filtered command.
            self.reads.clone_from(&prior.reads);
            if self.goal.is_empty() {
                self.goal = prompt.chars().take(360).collect();
            }
        }
        if self.files.is_empty() && prior.scoped() {
            self.files.clone_from(&prior.files);
            self.baseline.clone_from(&prior.baseline);
        }
    }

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
            // A typed marker has its own exact receipt in the group. Splitting
            // it at a dot in a filename invents a second, truncated criterion.
            if prompt.trim_start().lines().next().map(str::trim) == Some("/parallel")
                && crate::group_recovery::VersionTarget::parse(line.trim_start_matches("- ")).is_some() {
                continue;
            }
            // Conditional acceptance clauses often occur together in prose.
            // Keep them independently of the model's mutable checklist.
            for clause in line.split_terminator(['.', ';', '!', '?']).map(str::trim) {
                let key=clause.to_lowercase();
                if spec.scenarios.len()<12 && ["если ","при ","после ","в случае ","when ","if ","after ","проверь ","verify ","отдельно "]
                    .iter().any(|prefix|key.starts_with(prefix)) && !clause.is_empty() {
                    spec.scenarios.push(clause.chars().take(400).collect());
                }
            }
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
            // Only standalone file requests in a mixed task are hard gates.
            // Conditional phrasing, directory listings and code examples are not.
            let lower = line.to_lowercase();
            for prefix in ["read ", "прочитай ", "открой файл "] {
                if lower.starts_with(prefix)
                    && let Some(path) = line
                        .get(prefix.len()..)
                        .and_then(|s| s.trim_end_matches('.').strip_prefix('`'))
                        .and_then(|s| s.strip_suffix('`'))
                    && path.len() <= 240
                    && path.contains('.')
                    && path
                        .chars()
                        .all(|c| c.is_alphanumeric() || " /._-".contains(c))
                    && path
                        .split('/')
                        .all(|p| !matches!(p, "" | "." | ".." | ".git"))
                    && !spec.reads.iter().any(|p| p == path)
                    && spec.reads.len() < 8
                {
                    spec.reads.push(path.to_string());
                }
            }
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
        if !spec.exact() {
            spec.reads.clear();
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
        (self.scenarios.len() >= 2 && self.scenarios.iter().any(|c| {
            let lower=c.to_lowercase();
            ["verify ","проверь","отдельно ","must ","долж"].iter().any(|s|lower.contains(s))
        })) || self.commands.len() + self.reads.len() > 1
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

// Only store hashes of accessed source excerpts. A reopened session must
// resolve the same path through the normal workspace reader before use.
#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Progress {
    reads: std::collections::BTreeMap<String, String>,
    blockers: std::collections::BTreeMap<String, Blocker>,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
enum Blocker {
    Denied,
    Unknown,
    Failed,
    Unverified,
}
impl Blocker {
    fn label(self, ru: bool) -> &'static str {
        match (self, ru) {
            (Self::Denied, true) => "Нет разрешения",
            (Self::Denied, false) => "Permission denied",
            (Self::Unknown, true) => "Исход неизвестен, повтор остановлен",
            (Self::Unknown, false) => "Outcome unknown, replay stopped",
            (Self::Failed, true) => "Ошибка проверки",
            (Self::Failed, false) => "Check failed",
            (Self::Unverified, true) => "Результат не подтверждён",
            (Self::Unverified, false) => "Result unverified",
        }
    }
}

impl Contract {
    pub fn record_attempt(&mut self, call: &ToolCall, status: ToolStatus) {
        if call.name != "run_check" {
            return;
        }
        let Some(i) = self.spec.index(call) else {
            return;
        };
        if self.passed.contains(&i) {
            return;
        }
        let key = self.spec.commands[i].join(" ");
        let reason = match status {
            ToolStatus::PermissionDenied => Blocker::Denied,
            ToolStatus::OutcomeUnknown | ToolStatus::Canceled => Blocker::Unknown,
            ToolStatus::Succeeded => Blocker::Unverified,
            _ => Blocker::Failed,
        };
        self.receipts
            .blockers
            .entry(key)
            .and_modify(|old| {
                if *old != Blocker::Unknown && *old != Blocker::Denied {
                    *old = reason
                }
            })
            .or_insert(reason);
    }

    pub fn observe_read(&mut self, output: &str) {
        use sha2::{Digest, Sha256};
        let Some((header, body)) = output.split_once('\n') else {
            return;
        };
        let Some(path) = header.strip_prefix("File: ") else {
            return;
        };
        if !self.spec.reads.iter().any(|p| p == path) {
            return;
        }
        let body = body
            .strip_prefix("[Reused the unchanged file snapshot from this turn.]\n")
            .unwrap_or(body);
        if !body.starts_with("1 | ") {
            return;
        }
        self.receipts
            .reads
            .insert(path.into(), format!("{:x}", Sha256::digest(body)));
        self.read_excerpts
            .insert(path.into(), body.chars().take(850).collect());
    }

    pub fn refresh_reads(&mut self, w: &crate::Workspace) -> bool {
        use sha2::{Digest, Sha256};
        self.read_excerpts.clear();
        let mut valid = true;
        self.receipts.reads.retain(|path, digest| {
            if !self.spec.reads.contains(path) {
                return false;
            }
            let call = ToolCall {
                id: String::new(),
                name: "read_file".into(),
                arguments: serde_json::json!({"path":path}).to_string(),
            };
            if let Ok(text) = crate::workspace::read_project_file(
                w,
                &call,
                &Default::default(),
                &mut Default::default(),
                false,
            ) && let Some((header, body)) = text.split_once('\n')
                && header.strip_prefix("File: ") == Some(path.as_str())
                && format!("{:x}", Sha256::digest(body)) == *digest
            {
                self.read_excerpts
                    .insert(path.clone(), body.chars().take(850).collect());
                return true;
            }
            valid = false;
            false
        });
        valid
    }

    pub fn progress_text(&self, ru: bool) -> String {
        if !self.spec.needs_audit() {
            return String::new();
        }
        let mut lines = Vec::new();
        for path in &self.spec.reads {
            let label = match (self.read_excerpts.contains_key(path), ru) {
                (true, true) => "Файл открыт",
                (true, false) => "File opened",
                (false, true) => "Нужно прочитать",
                (false, false) => "Read pending",
            };
            lines.push(format!("- {label} · `{path}`"));
        }
        for (i, argv) in self.spec.commands.iter().enumerate() {
            let name = argv.join(" ");
            let label = if self.passed.contains(&i) {
                if ru {
                    "Подтверждено"
                } else {
                    "Verified"
                }
            } else if let Some(reason) = self.receipts.blockers.get(&name) {
                reason.label(ru)
            } else if ru {
                "Осталось проверить"
            } else {
                "Pending"
            };
            lines.push(format!("- {label} · `{name}`"));
        }
        lines.join("\n")
    }

    pub fn outstanding_evidence(&self) -> bool {
        self.spec.reads.len() != self.read_excerpts.len()
            || self.spec.commands.iter().enumerate().any(|(i, argv)| {
                !self.passed.contains(&i) && !self.receipts.blockers.contains_key(&argv.join(" "))
            })
    }

    pub fn independent_untried(&self, call: &ToolCall) -> bool {
        call.name == "run_check" && self.next_untried().is_some()
            && self.spec.index(call).is_some_and(|i| {
                !self.passed.contains(&i)
                    && !self.receipts.blockers.contains_key(&self.spec.commands[i].join(" "))
            })
    }

    pub fn next_untried(&self) -> Option<serde_json::Value> {
        if !self.spec.needs_audit()
            || self.spec.reads.len() != self.read_excerpts.len()
            || self.receipts.blockers.is_empty()
        {
            return None;
        }
        let (_, cmd) = self.spec.commands.iter().enumerate().find(|(i, argv)| {
            !self.passed.contains(i) && !self.receipts.blockers.contains_key(&argv.join(" "))
        })?;
        Some(serde_json::json!({"executable":cmd.first()?,"args":&cmd[1..]}))
    }
}

#[derive(Default)]
pub(crate) struct Contract {
    pub spec: Spec,
    pub require_full_suite: bool,
    version: Option<String>,
    passed: BTreeSet<usize>,
    excerpts: std::collections::BTreeMap<usize, String>,
    observations: VecDeque<u64>,
    pub receipts: Progress,
    read_excerpts: std::collections::BTreeMap<String, String>,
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
        if self.require_full_suite {
            let Ok(check) = serde_json::from_str::<Check>(&call.arguments) else { return false };
            let argv = std::iter::once(check.executable).chain(check.args).collect::<Vec<_>>();
            if !Self::is_full_suite(&argv) { return false; }
        }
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
            self.receipts
                .blockers
                .remove(&self.spec.commands[i].join(" "));
        } else {
            self.passed.remove(&i);
            self.excerpts.remove(&i);
        }
    }
    pub fn remember_output(&mut self, call: &ToolCall, output: &str) {
        if let Some(i) = self.spec.index(call).filter(|i| self.passed.contains(i)) {
            // Keep the runner summary and skipped count together. Never
            // splice a truncated line onto an unrelated earlier message.
            let start=output.char_indices().rev().nth(799).map_or(0,|(i,_)|i);
            let tail=&output[start..];
            let tail=if start>0 && !output[..start].ends_with('\n') {
                tail.split_once('\n').map_or(tail,|(_,rest)|rest)
            } else {tail};
            self.excerpts.insert(i,tail.to_owned());
        }
    }

    // A request-only hint for an explicitly named local check. Do not
    // reconstruct shell scripts or copy arguments from arbitrary tool output.
    pub fn simple_check(&self) -> Option<serde_json::Value> {
        let [cmd] = self.spec.commands.as_slice() else { return None };
        if !self.passed.is_empty() || !matches!(cmd.first()?.as_str(),
            "python" | "python3" | "pytest" | "cargo" | "go" | "npm" | "pnpm")
            || cmd.iter().map(String::len).sum::<usize>() > 256
            || !cmd.iter().all(|arg| arg.chars().all(|c| c.is_ascii_alphanumeric() || "./_:-".contains(c)))
        {
            return None;
        }
        Some(serde_json::json!({"executable":cmd.first()?,"args":&cmd[1..]}))
    }

    // Only unfiltered discovery commands can satisfy a request for the
    // entire suite. Never promote a path, test selector or package filter.
    pub fn unfiltered_suite(&self) -> bool {
        let [cmd] = self.spec.commands.as_slice() else { return false };
        Self::is_full_suite(cmd)
    }

    fn is_full_suite(cmd: &[String]) -> bool {
        let args: Vec<_> = cmd.iter().map(String::as_str).collect();
        let flags = match args.as_slice() {
            ["go", "test", flags @ .., "./..."] => {
                return flags.iter().all(|arg| matches!(*arg, "-race" | "-v"));
            }
            ["cargo", "test", "--workspace"] | ["make", "test"]
            | ["npm" | "pnpm" | "yarn", "test"] | ["npm" | "pnpm" | "yarn", "run", "test"] => return true,
            ["python" | "python3", "-m", "unittest", "discover", rest @ ..]
            | ["python" | "python3", "-m", "unittest" | "pytest", rest @ ..]
            | ["pytest", rest @ ..] | ["cargo" | "swift", "test", rest @ ..] => rest,
            _ => return false,
        };
        flags.iter().all(|arg| matches!(*arg, "-v" | "-vv" | "-q" | "--verbose" | "--quiet")
            || (args[0] == "cargo" && matches!(*arg, "--locked" | "--workspace" | "--all-features")))
    }

    pub fn failed_check(&self) -> Option<serde_json::Value> {
        let [cmd] = self.spec.commands.as_slice() else { return None };
        (self.receipts.blockers.get(&cmd.join(" ")) == Some(&Blocker::Failed))
            .then(|| self.simple_check()).flatten()
    }

    pub fn awaiting_first_result(&self) -> bool {
        self.spec.exact() && self.passed.is_empty() && self.receipts.blockers.is_empty()
    }

    pub fn remaining_check(&self) -> Option<serde_json::Value> {
        if self.spec.reads.len() != self.read_excerpts.len()
            || !self.receipts.blockers.is_empty()
            || self.passed.is_empty()
            || self.passed.len() + 1 != self.spec.commands.len()
        {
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

    pub fn evidence_version(&self) -> Option<&str> {
        self.version.as_deref().filter(|_| !self.passed.is_empty())
    }

    pub fn verified_python(&self) -> Vec<String> {
        self.passed
            .iter()
            .filter_map(|i| {
                let cmd = &self.spec.commands[*i];
                let call = ToolCall {
                    id: String::new(),
                    name: "run_check".into(),
                    arguments: serde_json::json!({"executable":cmd.first()?,"args":&cmd[1..]})
                        .to_string(),
                };
                crate::code_completion::python_check(&call).then(|| cmd.join(" "))
            })
            .collect()
    }

    pub fn audit_packet(&self) -> serde_json::Value {
        let commands = self.spec.commands.iter().enumerate().map(|(i, argv)|
            serde_json::json!({"argv":argv,"verified":self.passed.contains(&i),"output_excerpt":self.excerpts.get(&i)})).collect::<Vec<_>>();
        serde_json::json!({"scenarios":self.spec.scenarios,"criteria":self.spec.criteria,"commands":commands,"receipt_version":self.version,
            "required_reads":self.spec.reads,"verified_read_excerpts":self.read_excerpts,"blockers":self.receipts.blockers})
    }

    pub fn sole_verified(&self) -> Option<(&[String], &str)> {
        let [argv] = self.spec.commands.as_slice() else { return None };
        if self.version.is_none() || self.missing() { return None; }
        Some((argv, self.excerpts.get(&0)?))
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
            || self.spec.reads.len() != self.read_excerpts.len()
    }
    pub fn invalidate(&mut self) {
        self.passed.clear();
        self.version = None;
        self.read_excerpts.clear();
        self.receipts.reads.clear();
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
        let data = serde_json::json!({"scenarios":self.spec.scenarios,"required_reads":self.spec.reads,"verified_reads":self.read_excerpts.keys().collect::<Vec<_>>(),"blocked_commands":self.receipts.blockers,"goal":self.spec.goal,"criteria":self.spec.criteria,"edit_only":self.spec.files,"checks_without_receipts":missing,"verified_on_snapshot":self.passed.iter().filter_map(|i|self.spec.commands.get(*i)).collect::<Vec<_>>()});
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
    fn mixed_receipts_recheck_source_and_preserve_refused_checks() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("my file.py");
        std::fs::write(&file, "value = 42").unwrap();
        let w = crate::Workspace::open(tmp.path()).unwrap();
        let task =
            "Прочитай `my file.py`\nRun `python3 -m pytest a.py`\nRun `python3 -m pytest b.py`";
        let mut c = Contract::new(Spec::from_request(task));
        let call = ToolCall {
            id: "read".into(),
            name: "read_file".into(),
            arguments: serde_json::json!({"path":"my file.py"}).to_string(),
        };
        let output = crate::workspace::read_project_file(
            &w,
            &call,
            &Default::default(),
            &mut Default::default(),
            false,
        )
        .unwrap();
        c.observe_read(&output);
        c.record_attempt(&check("a.py"), ToolStatus::PermissionDenied);
        let stored = serde_json::to_string(&c.receipts).unwrap();
        assert!(!stored.contains("value = 42"));
        let mut restored = Contract::new(Spec::from_request(task));
        restored.receipts = serde_json::from_str(&stored).unwrap();
        assert!(restored.refresh_reads(&w));
        assert_eq!(restored.next_untried().unwrap()["args"][2], "b.py");
        assert!(!restored.independent_untried(&check("a.py")));
        assert!(restored.independent_untried(&check("b.py")));
        restored.checked(&check("b.py"), Some("rev"), true);
        assert!(restored.missing());
        assert!(restored.next_untried().is_none());
        assert!(restored.remaining_check().is_none());
        assert!(restored.progress_text(true).contains("Нет разрешения"));
        restored.checked(&check("a.py"), Some("rev"), true);
        assert!(!restored.missing());
        std::fs::write(&file, "value = 41").unwrap();
        assert!(!restored.refresh_reads(&w));
        assert!(restored.missing());
        assert!(!restored.audit_packet().to_string().contains("value = 42"));
    }

    #[test]
    fn a_single_target_cannot_satisfy_an_expanded_suite() {
        for command in ["pytest tests/test_unit.py", "python3 -m unittest tests.subset", "cargo test one"] {
            let c = Contract::new(Spec::from_request(&format!("Run exactly `{command}`")));
            assert!(c.spec.exact());
            assert!(!c.unfiltered_suite());
        }
        for command in ["go test -race -run TestOne ./...", "go test -race ./pkg"] {
            assert!(!Contract::is_full_suite(&command.split_whitespace().map(str::to_string).collect::<Vec<_>>()));
        }
        for command in ["go test -race ./...", "swift test", "yarn test", "python3 -m unittest discover", "cargo test --locked"] {
            assert!(Contract::is_full_suite(&command.split_whitespace().map(str::to_string).collect::<Vec<_>>()));
        }
        let c = Contract::new(Spec::from_request("Run exactly `python3 -m unittest -v`"));
        assert!(c.unfiltered_suite());
    }

    #[test]
    fn withdrawn_read_stays_withdrawn_after_restart() {
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let open = |resume| crate::code_journal::Journal::open(data.path().join("journal"), root.path(),
            "fixture".into(), "turn", "Read `status.txt`\nRun `pytest app/test_math.py`.", resume).unwrap();
        for goal in ["Fix and rerun all tests without reading status.txt",
                     "Исправь и повтори весь набор. Не читай `status.txt`."] {
            for expand in [false, true] {
                let mut pending = open(false);
                if expand { pending.steer("Fix and rerun all tests").unwrap(); }
                assert_eq!(pending.contract().reads, ["status.txt"]);
                pending.steer(goal).unwrap();
                drop(pending);
                let saved = open(true);
                assert!(saved.contract().reads.is_empty(), "{goal}");
                assert!(saved.contract().commands.is_empty());
                assert!(crate::task_scope::requires_whole_suite(saved.steering().unwrap()));
            }
        }
    }

    #[test]
    fn only_a_continuation_keeps_the_previous_read() {
        let prior = Spec::from_request("Read `status.txt`\nRun `pytest -v`.");
        assert_eq!(prior.reads, ["status.txt"]);
        for next in ["Please fix and rerun all tests", "Fix and rerun all tests",
                     "Исправь и повтори весь набор. Не меняй тесты."] {
            let mut spec = Spec::from_request(next);
            spec.retain_scope(&prior, next);
            assert!(spec.active());
            assert_eq!(spec.reads, prior.reads);
        }
        for next in ["Fix and rerun all tests without reading status.txt", "Only report",
                     "Run `pytest other.py`", "Fix and run only the new checks"] {
            let mut spec = Spec::from_request(next);
            spec.retain_scope(&prior, next);
            assert!(spec.reads.is_empty());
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
