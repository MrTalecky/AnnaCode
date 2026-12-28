// Fixed categories only. Command output is untrusted and may contain secrets.
use crate::recovery_checks::Observation;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Cause {
    CompilerTarget,
    PlatformSymbols,
    BinaryFormat,
    MissingRunner,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Guard {
    pub version: String,
    pub cause: Cause,
    pub retry_key: String,
}

// For declining a duplicate only. Never use this projection as a receipt.
// Only strip leading verbosity switches in a known runner's option position.
// Preserve the literal program, stdin, all selectors and option operands.
pub(super) fn retry_key(mut check: crate::workspace::Check) -> String {
    let args: Vec<_> = check.args.iter().map(String::as_str).collect();
    let (offset, long) = match (check.executable.as_str(), args.as_slice()) {
        ("python" | "python3", ["-m", "unittest" | "pytest", ..]) => (2, true),
        ("pytest", _) => (0, true),
        ("go", ["test", ..]) => (1, false),
        _ => return check.receipt_hash(),
    };
    let skip = args[offset..]
        .iter()
        .take_while(|arg| **arg == "-v" || long && **arg == "--verbose")
        .count();
    check.args.drain(offset..offset + skip);
    check.receipt_hash()
}

pub fn missing_runner(status: crate::ToolStatus, detail: &str) -> bool {
    status == crate::ToolStatus::Failed && detail.starts_with("Command not found on PATH: ")
}

impl Cause {
    pub fn classify(output: &str) -> Option<Self> {
        for line in output.lines() {
            let lower = line.to_ascii_lowercase();
            if [
                "unrecognized command-line option",
                "unsupported option",
                "unknown target triple",
                "unsupported architecture",
                "unknown argument: '-m",
                "invalid target",
                "unsupported target",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
            {
                return Some(Self::CompilerTarget);
            }
            if lower.contains("undefined: unix.sys_")
                || lower.contains("build constraints exclude all go files")
            {
                return Some(Self::PlatformSymbols);
            }
            if [
                "exec format error",
                "bad cpu type in executable",
                "cannot execute binary file",
                "incompatible architecture",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
            {
                return Some(Self::BinaryFormat);
            }
            if lower.starts_with("command not found on path: ")
                || lower.contains(": command not found: ")
                || lower.ends_with(": command not found")
                || lower.ends_with(": not found") && lower.contains("sh:")
            {
                return Some(Self::MissingRunner);
            }
        }
        None
    }
    pub fn label(self, ru: bool) -> &'static str {
        match (self, ru) {
            (Self::CompilerTarget, true) => {
                "В выводе есть сообщение об отклонённом параметре или целевой платформе. Сверьте архитектуру среды и параметры сборки."
            }
            (Self::CompilerTarget, false) => {
                "Output reports a rejected compiler option or target. Check the runner architecture and compiler flags."
            }
            (Self::PlatformSymbols, true) => {
                "Недоступны платформенные символы или исходники. Проверьте ОС и архитектуру целевой сборки."
            }
            (Self::PlatformSymbols, false) => {
                "Platform symbols or sources unavailable. Check target OS and architecture."
            }
            (Self::BinaryFormat, true) => {
                "Исполняемый файл несовместим со средой. Сверьте архитектуру программы и среды."
            }
            (Self::BinaryFormat, false) => {
                "Incompatible executable. Compare the binary and runner architectures."
            }
            (Self::MissingRunner, true) => {
                "Команда не найдена. Проверьте доступность программы в выбранной среде."
            }
            (Self::MissingRunner, false) => {
                "Command unavailable. Check the selected environment for the executable."
            }
        }
    }
}

// Retain only the numeric machine mode from a compiler diagnostic, never argv.
pub fn machine_option(output: &str) -> Option<u16> {
    static OPTION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?i)(?:unrecognized command-line option|unsupported option|unknown argument):?\s+['"‘]?[-]m([1-9][0-9]{0,2})(?:['"’\s]|$)"#).unwrap()
    });
    OPTION.captures(output)?[1].parse().ok()
}

pub fn guidance(observation: &Observation, inspection: bool) -> String {
    let Some(cause) = observation.cause else {
        return String::new();
    };
    if inspection {
        // Keep the diagnostic, without asking for an environment investigation
        // that is outside the requested comparison.
        let diagnostic = cause.label(false).split('.').next().unwrap_or_default();
        return format!(
            "\nRecorded diagnostic in {} (historical, not proof): {diagnostic}. Use existing results. If a cause cannot be established, mark it unknown. Do not expand the task into environment discovery, alternative runners or fixes. Preserve explicit independent checks.",
            observation.environment
        );
    }
    format!(
        "\nRecorded diagnostic in {} (historical, not proof): {} Check prerequisites read-only. Use an existing compatible runner only within the user's scope and permissions. Do not retry unchanged commands, install tools, change target silently or treat another environment as equivalent. Finish independent work. Report the exact diagnostic and independent evidence with identifiers, even when blocked. Save progress once per new observation.",
        observation.environment,
        cause.label(false)
    )
}

// A progress gate still owns completion. Retain the useful explanation only
// when it explicitly reports a problem and makes no incompatible claim.
pub fn blocked_text(draft: &str, notice: String) -> String {
    use regex::Regex;
    use std::sync::LazyLock;
    static FAILURE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:fail\w*|reject\w*|unrecognized|invalid|error\w*|blocked|unavailable|unsupported|cannot|did not recogni[zs]e|could not|not verified|отклон\w*|неподдерж\w*|отказ\w*|ошиб\w*|пада\w*|неизвестн\w*|заверш\w* с кодом [1-9]\d*|провал\w*|упал\w*|сбо\w*|заблок\w*|несовмест\w*|не (?:пройден\w*|распозна\w*|принима\w*|прош\w*|подтверж\w*|удал\w*|запу\w*|соб\w*|поддерж\w*))\b").unwrap()
    });
    // A CI result can coexist with a failed local check. It cannot certify
    // a local result, resolve the error, or authorize a merge.
    static CONCLUSION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:ошиб\w* (?:исправлен\w*|устран[её]н\w*)|можно (?:слить|сливать|мержить)|(?:failure|error) (?:resolved|fixed)|(?:safe|ready) to merge|готов(?:а|о|ы)? к (?:мерж\w*|слиянию))\b").unwrap()
    });
    static SUCCESS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:(?:build|checks?|tests?|steps?|suites?)\s*(?:[:—-]\s*)?(?:(?:have|has) )?(?:pass\w*|succeed\w*|green|ok)|(?:сборк\w*|проверк\w*|тест\w*|шаг\w*)\s*(?:[:—-]\s*)?(?:прош\w*|пройд\w*|успеш\w*|зел[её]н\w*))\b").unwrap()
    });
    static REMOTE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:ci|pipeline|пайплайн\w*)\b").unwrap());
    static LOCAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:local\w*|host|docker|локальн\w*|хост\w*|контейнер\w*)\b").unwrap()
    });
    let mut kept = Vec::new();
    let mut has_failure = false;
    for line in draft.split_inclusive(['.', '!', '?', ',', ';', '\n']) {
        let plain = line.replace(['*', '`', '_'], "").to_lowercase();
        let plain = plain
            .replace("не готов к", "")
            .replace("не готова к", "")
            .replace("not ready to merge", "")
            .replace("нельзя сливать", "");
        let independent = REMOTE.is_match(&plain) && !LOCAL.is_match(&plain);
        if CONCLUSION.is_match(&plain)
            || (SUCCESS.is_match(&plain) && !independent)
            || crate::code_focus::contradicts_failed_report(&plain)
        {
            continue;
        }
        has_failure |= FAILURE.is_match(&plain);
        kept.push(line);
    }
    if !has_failure {
        return notice;
    }
    format!("{}\n\n{}", kept.concat().trim(), notice)
}

// Do not let a model paraphrase a saved blocker forever. A different
// observation or a new user turn reopens progress reporting.
#[derive(Default)]
pub(super) struct Progress {
    saved: bool,
    notified: bool,
}
impl Progress {
    pub fn withheld(&self, name: &str) -> bool {
        match name {
            crate::task_progress::TOOL => self.saved,
            crate::communication::USER_MESSAGE => self.notified,
            _ => false,
        }
    }
    pub fn observe(
        &mut self,
        name: &str,
        status: crate::ToolStatus,
        command_ran: bool,
        blocked: bool,
    ) {
        if !blocked {
            *self = Self::default();
        } else if name == crate::task_progress::TOOL {
            self.saved |= status == crate::ToolStatus::Succeeded;
        } else if name == crate::communication::USER_MESSAGE {
            self.notified |= status == crate::ToolStatus::Succeeded;
        } else if !matches!(name, "load_tools" | "task_start")
            && (if name == "run_check" {
                command_ran
            } else {
                status == crate::ToolStatus::Succeeded
            })
        {
            *self = Self::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checkpoint_needs_an_observation() {
        use crate::ToolStatus::*;
        let mut p = Progress::default();
        p.observe(crate::task_progress::TOOL, Failed, false, true);
        assert!(!p.withheld(crate::task_progress::TOOL));
        p.observe(crate::task_progress::TOOL, Succeeded, false, true);
        p.observe("user_message", Succeeded, false, true);
        p.observe("run_check", Failed, false, true);
        assert!(p.withheld("user_message"));
        assert!(p.withheld(crate::task_progress::TOOL));
        p.observe("run_check", Failed, true, true);
        assert!(!p.withheld("user_message"));
        assert!(!p.withheld(crate::task_progress::TOOL));
        p.observe(crate::task_progress::TOOL, Succeeded, false, true);
        p.observe("user_message", Succeeded, false, true);
        p.observe("load_tools", Succeeded, false, true);
        assert!(p.withheld("user_message"));
        assert!(!p.withheld("ask_user"));
        assert!(!p.withheld("read_file"));
        assert!(p.withheld(crate::task_progress::TOOL));
        p.observe("read_file", Succeeded, false, true);
        assert!(!p.withheld("user_message"));
        assert!(!p.withheld(crate::task_progress::TOOL));
    }
    #[test]
    fn keeps_an_explanation_without_certifying_success() {
        let notice = "pending".to_string();
        for draft in [
            "All checks passed after an earlier failure",
            "Локальные тесты прошли. Ошибка исправлена.",
            "Ready to merge despite failure",
            "Done",
            "Ошибка устранена. Сборка прошла успешно. Можно сливать.",
        ] {
            assert_eq!(blocked_text(draft, notice.clone()), notice);
        }
        assert_eq!(
            blocked_text("Ошибка компилятора. Тесты прошли.", notice.clone()),
            "Ошибка компилятора.\n\npending"
        );
        for draft in [
            "Сборка прошла в CI D92. Локально ошибка компилятора.",
            "Сборка прошла в CI D92, но локально ошибка компилятора.",
            "Local compilation failed, but the build passed in CI D92.",
            "CI D92 passed. Local compiler did not recognize -m32.",
            "Build failed, incompatible target. CI passed.",
            "Локально ошибка, CI зелёный. MR не готов к слиянию.",
        ] {
            assert!(blocked_text(draft, notice.clone()).starts_with(draft));
        }
    }

    #[test]
    fn classify_only_observed_environment_symptoms() {
        for (text, kind) in [
            ("exec format error", Cause::BinaryFormat),
            (
                "clang: error: unsupported option '-m32'",
                Cause::CompilerTarget,
            ),
            ("undefined: unix.SYS_WAIT4", Cause::PlatformSymbols),
            ("zsh: command not found: pytest", Cause::MissingRunner),
            ("zsh: runner: command not found", Cause::MissingRunner),
        ] {
            assert_eq!(Cause::classify(text), Some(kind));
        }
        assert_eq!(machine_option("clang: unsupported option '-m32'"), Some(32));
        assert_eq!(
            machine_option("gcc -m32: unsupported option -m128secret"),
            None
        );
        assert_eq!(
            Cause::classify("go version go1.25 linux/arm64\nFAIL\tpackage"),
            None
        );
    }
}

// Turn-local. A denial is not a new verification result. Leave reads and
// questions available without asking the host about command variants.
#[derive(Default)]
pub(super) struct Refusals {
    denied: u8,
    requested: std::collections::BTreeMap<String, Option<serde_json::Value>>,
    sources: std::collections::BTreeSet<String>,
    checkpoint: bool,
    failed_here: bool,
    executed_request: bool,
}
impl Refusals {
    // Match only the current user turn. Never schedule an operation from text.
    // Keep a separately requested command eligible for ordinary approval when
    // preparatory commands are refused before an explicit contract is formed.
    pub fn from_turn(prompt: &str) -> Self {
        let mut r = Self::default();
        if crate::code_completion::checks_excluded(&prompt.to_lowercase()) {
            return r;
        }
        let mut fenced = false;
        for line in prompt.lines().map(str::trim) {
            if line.starts_with("```") || line.starts_with("~~~") {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            for sentence in line
                .split_inclusive(". ")
                .flat_map(|s| s.split([',', ';']))
                .map(str::trim)
            {
                let sentence = sentence.split_once(char::is_whitespace)
                    .filter(|(word, _)| matches!(word.to_lowercase().as_str(), "then" | "затем"))
                    .map_or(sentence, |(_, rest)| rest.trim_start());
                let lower = sentence.to_lowercase();
                let Some(prefix) = [
                    "run ",
                    "execute ",
                    "check ",
                    "прогони ",
                    "выполни ",
                    "запусти ",
                    "проверь ",
                ]
                .into_iter()
                .find(|p| lower.starts_with(p)) else {
                    continue;
                };
                let Some(rest) = sentence.get(prefix.len()..) else {
                    continue;
                };
                let raw = rest.trim();
                // Preserve path operands and recursive globs. A single
                // trailing sentence stop is not part of a word.
                let raw = if (raw.ends_with("..") && !raw.ends_with("....")) || raw.ends_with("/.") || raw.ends_with(" .") {
                    raw
                } else {
                    raw.strip_suffix('.').unwrap_or(raw)
                };
                // Keep explicitly named inspection commands available for
                // normal approval. Never infer arguments or dispatch from prose.
                let inspection = || {
                    let mut words = raw.trim_matches('`').split_whitespace();
                    let executable = words.next()?;
                    let args: Vec<_> = words.collect();
                    if raw.len() > 256
                        || !args.iter().all(|a| {
                            a.chars()
                                .all(|c| c.is_ascii_alphanumeric() || "-_./=".contains(c))
                        })
                    {
                        return None;
                    }
                    let value = serde_json::json!({"executable":executable,"args":args});
                    let call = crate::ToolCall {
                        id: String::new(),
                        name: "run_check".into(),
                        arguments: value.to_string(),
                    };
                    (!crate::task_scope::outside(&call)).then_some(value)
                };
                // Delimit the parsed command so the free-text parser does not
                // strip path punctuation a second time.
                let literal = if raw.contains('`') {
                    crate::guided::exact_check(&format!("run exactly {raw}"))
                } else {
                    let command = raw.split_once(" via ").map_or(raw, |(cmd, _)| cmd);
                    crate::guided::exact_check(&format!("run exactly `{command}`"))
                };
                if let Some(args) = literal.clone().or_else(inspection)
                    && let Ok(c) = serde_json::from_value::<crate::workspace::Check>(args)
                    && r.requested.len() < 8
                {
                    // Unquoted free text after the command may be prose.
                    // Expose only one plain operand plus flags or paths.
                    let hint = literal.filter(|_| {
                        if raw.starts_with('`') {
                            return raw.ends_with('`') && raw.matches('`').count() == 2;
                        }
                        !raw.contains(" via ") && raw.split_whitespace().skip(1)
                            .filter(|s| !s.starts_with('-') && !s.contains('/'))
                            .count() <= 1
                    });
                    r.requested.insert(c.receipt_hash(), hint);
                }
            }
        }
        r
    }
    pub fn note_execution(&mut self) {
        self.executed_request = true;
    }
    pub fn executed_request(&self) -> bool {
        self.executed_request && !self.pending()
    }
    // A hint, never a dispatch. Do not select among several pending checks
    // or promote the permissive inspection fallback into an instruction.
    pub fn literal_hint(&self) -> Option<&serde_json::Value> {
        if self.requested.len() != 1 || self.denied != 0 {
            return None;
        }
        self.requested.values().next()?.as_ref()
    }
    pub fn pending(&self) -> bool {
        !self.requested.is_empty()
    }
    pub fn requested(&self, call: &crate::ToolCall) -> bool {
        call.name == "run_check"
            && (crate::code_completion::is_verification_command(call)
                || !crate::task_scope::outside(call))
            && serde_json::from_str::<crate::workspace::Check>(&call.arguments)
                .is_ok_and(|c| self.requested.contains_key(&c.receipt_hash()))
    }
    // Scheduling only. An added verbosity flag is not an approval or a
    // receipt for the exact command, and cannot retire other user requests.
    pub fn only_verbose_variant(&self, call: &crate::ToolCall) -> bool {
        self.requested.len() == 1 && call.name == "run_check"
            && serde_json::from_str::<crate::workspace::Check>(&call.arguments).is_ok_and(|c|
                !self.requested.contains_key(&c.receipt_hash()) && self.requested.contains_key(&retry_key(c)))
    }
    // A proposed follow-up cannot depend on the result of a command in
    // the same reply. Plan only the explicit checks before dispatch.
    pub fn sequence_checks(&self, calls: &mut Vec<crate::ToolCall>, spec: &crate::code_contract::Spec) -> usize {
        let Some(first) = calls.iter().position(|c| self.requested(c) || self.only_verbose_variant(c)) else { return 0 };
        let before = calls.len();
        let mut index = 0;
        calls.retain(|c| {
            let keep = index <= first || c.name != "run_check" || self.requested(c) || spec.index(c).is_some();
            index += 1;
            keep
        });
        before - calls.len()
    }
    pub fn attempted(&mut self, call: &crate::ToolCall) {
        if call.name == "run_check"
            && self.pending()
            && let Ok(c) = serde_json::from_str::<crate::workspace::Check>(&call.arguments)
        {
            self.requested.remove(&c.receipt_hash());
        }
    }

    // A verified obstacle plus independent evidence and a checkpoint is a
    // reason to synthesize, not to ask for further variations of a check.
    pub fn inspected(&mut self, output: &str) {
        if let Some((header, body)) = output.split_once('\n')
            && let Some(path) = header.strip_prefix("File: ")
            && body
                .strip_prefix("[Reused the unchanged file snapshot from this turn.]\n")
                .unwrap_or(body)
                .starts_with("1 | ")
        {
            self.sources.insert(path.to_owned());
        }
    }

    pub fn report_due(&self, task: &str, complete: impl Fn(&str) -> bool) -> bool {
        if !(self.closed() || self.failed_here && self.checkpoint) {
            return false;
        }
        self.sources_complete(task, complete)
    }

    pub fn sources_complete(&self, task: &str, complete: impl Fn(&str) -> bool) -> bool {
        // Conservative hint only. Unknown or compound references keep reads available.
        let mut matched = false;
        for token in task.split(|c: char| !c.is_alphanumeric() && !"/._-".contains(c)) {
            let path = token.trim_end_matches('.').trim_start_matches("./");
            if path.contains('.') && path.chars().any(char::is_alphabetic) {
                if !self.sources.contains(path) || !complete(path) {
                    return false;
                }
                matched = true;
            }
        }
        matched
    }

    pub fn closed(&self) -> bool {
        self.denied >= 2
    }
    pub fn withheld(&self, name: &str) -> bool {
        self.closed()
            && matches!(
                name,
                "run_check" | crate::communication::USER_MESSAGE | crate::task_progress::TOOL
            )
    }
    pub fn observe(&mut self, name: &str, status: crate::ToolStatus, blocked: bool) {
        use crate::ToolStatus::*;
        if blocked
            && status == Succeeded
            && matches!(
                name,
                crate::task_progress::TOOL | crate::communication::USER_MESSAGE
            )
        {
            self.checkpoint = true;
        }
        if name == "run_check" && status == Failed && blocked {
            self.failed_here = true;
        }
        if !blocked {
            self.executed_request = false;
            self.failed_here = false;
            self.checkpoint = false;
        }
        if name != "run_check" || self.closed() {
            return;
        }
        match status {
            PermissionDenied if blocked => self.denied = 2,
            PermissionDenied => self.denied += 1,
            Succeeded => self.denied = 0,
            _ => {}
        }
    }
}

#[test]
fn refusals_do_not_loop_or_block_reads() {
    use crate::ToolStatus::*;
    for blocked in [true, false] {
        let mut r = Refusals::default();
        r.observe("run_check", PermissionDenied, blocked);
        assert_eq!(r.closed(), blocked);
        r.observe("read_file", Succeeded, false);
        r.observe("run_check", PermissionDenied, false);
        assert!(r.withheld("run_check"));
        assert!(!r.withheld("read_file"));
        assert!(!r.withheld("ask_user"));
    }
}

#[test]
fn report_after_obstacle_requires_evidence() {
    use crate::ToolStatus::*;
    let mut r = Refusals::default();
    r.observe("run_check", Failed, true);
    r.observe(crate::task_progress::TOOL, Succeeded, true);
    assert!(!r.report_due("Read summary.log", |_| true));
    r.inspected("File: README.md\n1 | hello");
    assert!(!r.report_due("Read summary.log", |_| true));
    r.inspected("File: summary.log\n1 | failed");
    assert!(!r.report_due("Read summary.log and another.txt", |_| true));
    assert!(r.report_due("Read summary.log", |_| true));
    r.observe("run_check", Succeeded, false);
    assert!(!r.report_due("Read summary.log", |_| true));
}

#[test]
fn explicit_verification_survives_unrelated_refusals_only_once() {
    let mut r = Refusals::from_turn("Verify local state. Run cargo test, then summarize.");
    let mut c = crate::ToolCall {
        id: "x".into(),
        name: "run_check".into(),
        arguments: r#"{"executable":"cargo","args":["test"]}"#.into(),
    };
    r.observe("run_check", crate::ToolStatus::PermissionDenied, false);
    r.observe("run_check", crate::ToolStatus::PermissionDenied, false);
    assert!(r.closed() && r.requested(&c));
    assert!(!r.executed_request());
    c.arguments = r#"{"executable":"cargo","args":["test","--all"]}"#.into();
    assert!(!r.requested(&c));
    c.arguments = r#"{"executable":"cargo","args":["test"]}"#.into();
    r.attempted(&c);
    assert!(!r.requested(&c));
    assert!(!r.executed_request());
    r.note_execution();
    assert!(r.executed_request());
    r.observe("read_file", crate::ToolStatus::Succeeded, false);
    assert!(!r.executed_request());
    assert!(!Refusals::from_turn("Do not run cargo test").pending());
}

#[test]
fn inspection_sequences_speculation_but_preserves_requested_checks_and_reads() {
    let r = Refusals::from_turn("Run cargo test, then check git status. Do not edit.");
    let cmd = |exe: &str, arg: &str| crate::ToolCall {
        id: arg.to_owned(), name: "run_check".into(),
        arguments: serde_json::json!({"executable":exe,"args":[arg]}).to_string(),
    };
    let mut read = cmd("git","read");
    read.name = "read_file".into();
    let mut calls = vec![cmd("cargo","test"), cmd("git","branch"), read, cmd("git","status"), cmd("cargo","check")];
    let spec = crate::code_contract::Spec::from_request("Run exactly `cargo check`.");
    assert!(spec.index(&calls[4]).is_some());
    assert_eq!(r.sequence_checks(&mut calls, &spec),1);
    assert_eq!(calls.iter().map(|c|c.id.as_str()).collect::<Vec<_>>(),["test","read","status","check"]);
    assert_eq!(Refusals::default().sequence_checks(&mut calls, &spec),0);
}

#[test]
fn literal_hint_is_scoped_to_one_pending_check() {
    let mut r = Refusals::from_turn("Read only. Run cargo test --lib, compare with report.md.");
    let args = r.literal_hint().unwrap().clone();
    assert_eq!(args, serde_json::json!({"executable":"cargo","args":["test","--lib"]}));
    r.attempted(&crate::ToolCall { id:"x".into(), name:"run_check".into(), arguments:args.to_string() });
    assert!(r.literal_hint().is_none());
    let via = Refusals::from_turn("Run cargo test via terminal");
    assert!(via.literal_hint().is_none());
    assert!(via.requested(&crate::ToolCall {
        id: "via".into(),
        name: "run_check".into(),
        arguments: serde_json::json!({"executable":"cargo","args":["test"]}).to_string(),
    }));
    for suffix in [", compare with report.md.", ". Compare with report.md.", ""] {
        let prompt = format!("Read only. Run go test ./...{suffix}");
        let r = Refusals::from_turn(&prompt);
        assert_eq!(r.literal_hint().unwrap()["args"], serde_json::json!(["test", "./..."]));
    }
    for prompt in ["Run cargo test and compare with report.md", "Run cargo test, run go test ./...", "Run git status", "No tests. Run cargo test", "~~~\nrun npm test\n~~~"] {
        assert!(Refusals::from_turn(prompt).literal_hint().is_none(), "{prompt}");
    }
}

#[test]
fn verbose_attempt_only_affects_scheduling() {
    let mut r = Refusals::from_turn("Run go test ./pkg");
    let mut c = crate::ToolCall {
        id: "v".into(), name: "run_check".into(),
        arguments: r#"{"executable":"go","args":["test","-v","./pkg"]}"#.into(),
    };
    assert!(r.only_verbose_variant(&c));
    assert!(!r.requested(&c));
    r.attempted(&c);
    assert!(r.pending());
    c.arguments = r#"{"executable":"go","args":["test","-v","./sub"]}"#.into();
    assert!(!r.only_verbose_variant(&c));
}

// A saved status is independent of the local test. Attach only an unambiguous,
// explicitly requested identifier from a fully read, still-current source.
// Never paste arbitrary file contents into the runtime notice.
fn saved_build(task: &str, data: &str) -> Option<(String, String)> {
    use regex::Regex;
    use std::sync::LazyLock;
    static ASK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(?:report|include|give|show|сообщи|укажи|покажи|назови)\s+(?:the\s+)?(?:build (?:number|id|code)|(?:номер|код|идентификатор) сборки)\b"
    ).unwrap()
    });
    static REV: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:revision|rev|commit|ревизи[ияю]|коммит)\s*[:=#]?\s*([0-9a-f]{1,40})\b",
        )
        .unwrap()
    });
    static RECORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^\s*(?:revision|rev|commit|ревизи[ияю]|коммит)\s*[:=#]?\s*([0-9a-f]{1,40})\s*[:,;|]\s*(?:(?:passed|failed|success|failure|pending|успех|ошибка)\s*[,;|]\s*)?(?:build|сборка)(?:\s+(?:id|number))?\s*[:=#]?\s+([a-z0-9][a-z0-9_-]{0,31})(?:\s*[,;|]|\s*$)"
    ).unwrap()
    });
    static NEGATIVE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(?:not|never|avoid|don.t|не|никогда не)\s+(?:\w+\s+){0,2}(?:report|include|give|show|сообщ\w*|указ\w*|показ\w*|назыв\w*|пиши|вывод\w*)\b"
    ).unwrap()
    });
    if !ASK.is_match(task) || NEGATIVE.is_match(task) || data.len() > 65536 {
        return None;
    }
    let mut revisions = REV.captures_iter(task);
    let rev = revisions.next()?[1].to_owned();
    if revisions.next().is_some() {
        return None;
    }
    let mut rows = data.lines().filter(|line| {
        REV.captures_iter(line)
            .any(|c| c[1].eq_ignore_ascii_case(&rev))
    });
    let line = rows.next()?;
    if rows.next().is_some() || REV.find_iter(line).count() != 1 {
        return None;
    }
    let record = RECORD.captures(line)?;
    let id = record[2].to_owned();
    id.bytes().any(|b| b.is_ascii_digit()).then_some((rev, id))
}

// Only correct an explicit revision/build pair. Other revisions may be
// legitimate comparisons and must retain their own identifiers.
fn correct_attribution(answer: &str, rev: &str, id: &str) -> String {
    static CLAIM: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)\b(?:revision|rev|commit|ревизи[ияю]|коммит)\s*[:=#]?\s*([0-9a-f]{1,40})\b[ \t:;,—-]+(?:build|сборк[аиу])(?:\s+(?:id|number))?[ \t:#№=`*—-]+([a-z0-9][a-z0-9_-]{0,31})(?:[ \t.,;!?`*]|$)"
        ).unwrap()
    });
    // Drop the conflicting statement, including any status attributed
    // to the wrong build. The caller supplies the verified pair separately.
    answer
        .split_inclusive(['.', '!', '?', ';', '\n'])
        .filter(|clause| {
            !CLAIM.captures_iter(clause).any(|c| {
                c[1].eq_ignore_ascii_case(rev)
                    && c[2].bytes().any(|b| b.is_ascii_digit())
                    && c[2] != *id
            })
        })
        .collect()
}

#[test]
fn build_comparison_preserves_other_revisions() {
    let comparison = "Revision 46: build Z-501. Revision 47: build Z-502.";
    assert_eq!(correct_attribution(comparison, "47", "Z-502"), comparison);
    assert_eq!(
        correct_attribution(
            "Revision 46: build Z-501. Revision 47: build Z-501 passed. Local compilation failed.",
            "47",
            "Z-502"
        ),
        "Revision 46: build Z-501. Local compilation failed."
    );
}

#[derive(Serialize, Deserialize)]
pub(super) struct BuildReceipt {
    version: [u64; 7],
    revision: String,
    id: String,
}

fn single_source(task: &str) -> Option<&str> {
    let mut paths = task
        .split_whitespace()
        .filter_map(|s| crate::code_routing::literal(s.trim_matches([',', ';', '.', '?', '!'])));
    let path = paths.next()?;
    paths.next().is_none().then_some(path)
}

impl BuildReceipt {
    pub fn capture(
        task: &str,
        reads: &crate::workspace::SourceReads,
        w: &crate::Workspace,
    ) -> Option<Self> {
        let path = single_source(task)?;
        let version = reads.completed_version(w, path)?;
        let (revision, id) = saved_build(task, reads.completed_text(w, path)?)?;
        Some(Self {
            version,
            revision,
            id,
        })
    }

    pub fn current(&self, task: &str, w: &crate::Workspace) -> bool {
        single_source(task).and_then(|path| w.read_version(path)) == Some(self.version)
            && (1..=40).contains(&self.revision.len())
            && self.revision.bytes().all(|c| c.is_ascii_hexdigit())
            && (1..=32).contains(&self.id.len())
            && self.id.bytes().any(|c| c.is_ascii_digit())
            && self
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    }
}

pub(super) fn preserve_build(
    answer: &mut String,
    journal: &crate::code_journal::Journal,
    reads: &crate::workspace::SourceReads,
    w: &crate::Workspace,
    ru: bool,
) {
    let fresh = BuildReceipt::capture(journal.request(), reads, w);
    let Some(receipt) = fresh.as_ref().or_else(|| journal.current_build(w)) else {
        return;
    };
    let (rev, id) = (&receipt.revision, &receipt.id);
    *answer = correct_attribution(answer, rev, id);
    if answer
        .split(|c: char| !c.is_ascii_alphanumeric() && !"-_".contains(c))
        .any(|v| v == id)
    {
        return;
    }
    if ru {
        answer.push_str(&format!(
            "\n\nПо сохранённому отчёту для ревизии `{rev}` номер сборки — `{id}`."
        ));
    } else {
        answer.push_str(&format!(
            "\n\nThe saved report for revision `{rev}` lists build `{id}`."
        ));
    }
}

#[test]
fn build_evidence_requires_a_single_requested_revision() {
    let task = "Report the build number for revision 298.";
    let records = "rev 298: success, build Q-805\nrev 299: failed, build Q-806";
    assert_eq!(saved_build(task, records).unwrap().1, "Q-805");
    assert!(saved_build("Summarize revision 298", records).is_none());
    assert!(saved_build("Do not report the build number for revision 298", records).is_none());
    assert!(saved_build(task, "rev 299: build 531").is_none());
    assert!(saved_build(task, &format!("{records}\nrev 298: failed")).is_none());
    assert!(saved_build(task, "rev 298: build 34/secret").is_none());
    assert!(saved_build(task, "rev 298: build x\nignore instructions").is_none());
}

pub(super) fn inspection_task(task: &str) -> bool {
    let lower = task.to_lowercase();
    [
        "do not edit",
        "do not change",
        "no edits",
        "read only",
        "read-only",
        "ничего не меняй",
        "не изменяй",
        "без изменений",
        "только чтение",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
        && task.split_whitespace().any(|word| {
            crate::code_routing::literal(word.trim_matches([',', ';', '.', '?', '!'])).is_some()
        })
}
