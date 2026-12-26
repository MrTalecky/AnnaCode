use std::collections::BTreeSet;

use crate::{ToolCall, ToolStatus, Workspace, workspace::Check};

#[derive(Default)]
pub(crate) struct Gate {
    pub contract: crate::code_contract::Contract,
    paths: BTreeSet<String>,
    receipt: Option<u64>,
    python_test_command: Option<String>,
    command_edits: bool,
    command_receipt: Option<String>,
    managed_version: Option<Option<String>>,
    managed_processes: BTreeSet<u64>,
    task: Option<String>,
    retry_used: bool,
    require_tests: bool,
    explicit_run: bool,
    require_container: bool,
    require_probe: bool,
    require_revision: bool,
    original_head: Option<String>,
    reference: Option<String>,
    dashboard_required: bool,
    pub positive_ack: bool,
    pub probe: crate::probe_evidence::Evidence,
    revision_missing: bool,
    require_race: bool,
    go_tests: BTreeSet<String>,
    state: State,
}

#[derive(Default)]
enum State {
    #[default]
    Missing,
    Failed,
    Declined,
    Unverified,
}

pub(super) fn checks_excluded(prompt:&str)->bool {
    ["no tests", "skip tests", "do not run tests", "don't run tests",
            "не запускай тест", "без тест", "не прогоняй тест", "тесты не запускай",
            "не запускай провер", "не запускай команд", "не запускай ничего", "ничего не запускай",
            "do not run commands","do not run checks","without running","don't run commands"]
            .iter().any(|term| prompt.contains(term))
}

impl Gate {
    pub fn select_task(&mut self, task: &str) {
        if self.task.as_deref() == Some(task) {
            return;
        }
        self.task = Some(task.into());
        self.probe = Default::default();
        self.receipt = None;
        self.python_test_command = None;
        self.command_receipt = None;
        self.retry_used = false;
        self.state = State::Missing;
    }

    pub fn require_checks(&mut self, prompt: &str) {
        let original = prompt;
        let prompt = prompt.to_lowercase();
        let excluded = checks_excluded(&prompt);
        self.contract = crate::code_contract::Contract::new(crate::code_contract::Spec::from_request(original));
        self.require_race = !excluded && prompt.contains("go test") && prompt.split_whitespace().any(|arg| arg.trim_matches('`') == "-race");
        self.require_tests = !excluded && (self.require_race || ["regression test", "регресс-тест",
            "регрессионный тест", "регрессионные тест", "прогони затронутые тест", "run tests", "run the tests", "запусти тест", "прогони тест",
            "go test", "cargo test", "npm test", "pytest"].iter().any(|term| prompt.contains(term)));
        let named_probe = prompt.contains("efbig") && (prompt.contains("проб") || prompt.contains("probe"))
            && ["повтори", "прогони", "проверь", "запусти", "run ", "repeat ", "verify "].iter().any(|k|prompt.contains(k));
        self.require_probe = !excluded && (named_probe || ["повтори ту же пробу","повтори пробу","повтори прогон","rerun the probe","repeat the probe","reproduce the failure","сквозной прогон","end-to-end probe"].iter().any(|w|prompt.contains(w))
            || (prompt.contains("тот же") && prompt.contains("прогон")));
        self.explicit_run = !excluded && (self.require_probe || ["run tests","run the tests","run go test","run cargo test","run pytest","run npm test","run python","прогони","запусти тест","запусти go test","запусти pytest","выполни тест"].iter().any(|w|prompt.contains(w)));
        self.contract.require_full_suite = !excluded && crate::task_scope::requires_whole_suite(original);
        self.explicit_run |= self.contract.require_full_suite;
        self.require_tests |= self.contract.require_full_suite || self.require_probe || self.explicit_run && (prompt.contains("test") || prompt.contains("тест"));
        self.require_container = self.require_tests && ["in docker","inside docker","inside the container","in the container","в контейнере","в docker","в докере"].iter().any(|w| prompt.contains(w));
        self.require_revision = !excluded && ["нужна новая ревизия","пришли новый sha","дай новый sha","create a new commit","return a new sha","provide a new sha"].iter().any(|w|prompt.contains(w));
        self.reference = self.require_revision.then(|| crate::probe_evidence::reference(&prompt)).flatten();
        self.positive_ack = self.require_probe && prompt.contains("efbig") && prompt.contains("ack")
            && ["отправляет", "отправлял", "успешный ack", "следующий переход", "next transition", "same session", "ack during", "sends ack"].iter().any(|w| prompt.contains(w))
            && !["отсутствие ack", "без ack", "не получал успешный ack", "no ack", "must not ack"].iter().any(|w| prompt.contains(w));
        self.dashboard_required = self.require_probe && prompt.contains("efbig") && (prompt.contains("ack") || prompt.contains("aof"));
        self.go_tests.clear();
        if !excluded && (prompt.contains("go test") || prompt.contains("golang") || prompt.contains("_test.go") || prompt.contains("go-тест")) {
            self.go_tests = crate::go_evidence::requested(original);
        }
    }

    pub fn set_baseline(&mut self, head:Option<String>) {self.original_head=head;}

    pub fn requires_evidence(&self)->bool { self.contract.spec.exact() || self.has_edits() || (self.explicit_run && self.require_tests) || self.require_revision }

    pub fn dashboard_required(&self) -> bool { self.dashboard_required }

    fn separate_tests(&self) -> bool {
        self.contract.spec.exact() || !self.go_tests.is_empty() || self.require_race
    }

    pub fn external_probe(&self) -> bool {
        self.dashboard_required || self.require_probe && !self.separate_tests()
    }

    pub fn accept_probe(&mut self, workspace: &Workspace, version: String) {
        // The dashboard cannot fulfill a separately requested named or race test.
        if !self.separate_tests() {
            self.receipt = workspace.completion_fingerprint(self.paths.iter().map(String::as_str));
        }
        self.command_receipt = Some(version);
    }

    pub fn requires_review(&self)->bool { self.require_probe }

    pub fn restore_edit(&mut self, path: &str) {
        self.paths.insert(path.to_owned());
    }

    fn accepts(&self, workspace:&Workspace, call: &ToolCall) -> bool {
        if self.dashboard_required() && !self.separate_tests() { return false; }
        if !self.contract.accepts(call) {return false;}
        if self.require_container && !self.contract.spec.mixed_environments() && environment(call)!="docker" {return false;}
        if !matching_context(workspace,call){return false;}
        let Some(kind) = verification_command(call) else { return false };
        // Exact non-Go criteria have their own evidence. The separate Go
        // command must still pass its race and named-test checks.
        if kind != CheckKind::GoTest && self.contract.spec.has_go_check() {
            return !self.require_tests || kind != CheckKind::Project;
        }
        if self.require_race {
            return kind == CheckKind::GoTest && serde_json::from_str::<Check>(&call.arguments)
                .is_ok_and(|check| check.args.iter().skip(1).take_while(|a| a.as_str() != "-args").any(|a| a == "-race"));
        }
        if !self.go_tests.is_empty() { return kind == CheckKind::GoTest; }
        !self.require_tests || kind != CheckKind::Project
    }

    pub fn has_edits(&self) -> bool {
        self.command_edits || !self.paths.is_empty()
    }

    pub fn edited(&mut self, call: &ToolCall) {
        let path = serde_json::from_str::<serde_json::Value>(&call.arguments)
            .ok().and_then(|value| value["path"].as_str().map(str::to_owned));
        if let Some(path) = path {
            self.contract.changed();
            self.paths.insert(path);
            self.probe = Default::default();
            self.receipt = None;
            self.python_test_command = None;
            self.state = State::Missing;
        }
    }

    pub fn command_changed(&mut self) {
        self.contract.changed();
        self.probe.receipt = None;
        self.command_edits = true;
        self.receipt = None;
        self.python_test_command = None;
        self.command_receipt = None;
        self.state = State::Missing;
    }

    pub fn record_command_receipt(&mut self, workspace: &Workspace, version: Option<String>) {
        if self.requires_evidence() {
            self.command_receipt = version.filter(|_| self.confirmed(workspace));
        }
    }

    pub fn watches_managed_command(&self) -> bool {
        self.managed_version.is_some()
    }

    pub fn knows_managed_process(&self, id: u64) -> bool {
        self.managed_processes.contains(&id)
    }

    pub fn watch_managed_command(&mut self, id: Option<u64>, baseline: Option<String>) {
        self.managed_processes.extend(id);
        if self.managed_version.is_none() {
            if baseline.is_none() {
                self.command_changed();
            }
            self.managed_version = Some(baseline);
        }
    }

    pub fn reattach_managed_command(&mut self, id: u64, baseline: Option<String>, current: Option<String>) {
        self.managed_processes.insert(id);
        self.observe_managed_changes(current.as_deref());
        if baseline.is_none() || baseline != current {
            self.command_changed();
        }
        self.managed_version = Some(current);
    }

    pub fn observe_managed_changes(&mut self, version: Option<&str>) -> bool {
        let Some(previous) = self.managed_version.as_mut() else { return false; };
        if previous.as_deref() == version {
            return false;
        }
        *previous = version.map(str::to_owned);
        self.command_changed();
        true
    }

    pub async fn needs_final_check(&mut self, workspace: &Workspace, cancel: &tokio_util::sync::CancellationToken) -> bool {
        let version = if self.watches_managed_command() || self.command_receipt.is_some() || self.probe.receipt.is_some() || self.contract.evidence_version().is_some() {
            workspace.review_version(cancel).await
        } else {
            None
        };
        self.observe_managed_changes(version.as_deref());
        if self.command_receipt.as_ref().is_some_and(|receipt| Some(receipt) != version.as_ref()) {
            self.command_changed();
        }
        self.revision_missing = self.require_revision && crate::code_journal::head(workspace.path()).is_none_or(|head| {
            match &self.reference {
                Some(base) => !crate::probe_evidence::descendant(workspace.path(), base, &head),
                None => Some(head) == self.original_head,
            }
        });
        if self.probe.receipt.is_some() && version.as_deref().is_none_or(|v| self.probe.current(workspace.path(),v).is_none()) {
            self.command_changed();
        }
        if self.contract.evidence_version().is_some_and(|v| Some(v) != version.as_deref()) {
            self.contract.invalidate();
        }
        self.contract.refresh_reads(workspace);
        self.contract.missing() || self.needs_check(workspace) || self.revision_missing
            || (self.dashboard_required && self.probe.receipt.is_none())
            || ((self.command_edits || self.command_receipt.is_some()) && self.command_receipt.as_deref().is_none_or(|receipt| {
                version.as_deref() != Some(receipt)
            }))
    }

    pub fn before_check(&self, workspace: &Workspace, call: &ToolCall) -> Option<u64> {
        (self.requires_evidence() && self.accepts(workspace,call))
            .then(|| workspace.completion_fingerprint(self.paths.iter().map(String::as_str)))
            .flatten()
    }

    pub fn checked(&mut self, workspace: &Workspace, call: &ToolCall, before: Option<u64>, status: ToolStatus, output: &str) {
        if !self.requires_evidence() || !self.accepts(workspace,call) {
            return;
        }
        let reused = crate::workspace::reused_result(output).is_some();
        if (status == ToolStatus::PermissionDenied || reused) && !self.needs_check(workspace) {
            return;
        }
        self.receipt = before.filter(|fingerprint| {
            status == ToolStatus::Succeeded && successful_verification(call, output)
                && !(self.contract.require_full_suite && partial_suite(output))
                && (self.go_tests.is_empty() || (self.contract.spec.has_go_check() && verification_command(call) != Some(CheckKind::GoTest)) || crate::go_evidence::passed(output, &self.go_tests))
                && workspace.completion_fingerprint(self.paths.iter().map(String::as_str)) == Some(*fingerprint)
        });
        self.python_test_command = self.receipt.and_then(|_| {
            if !python_check(call) {
                return None;
            }
            let check = serde_json::from_str::<Check>(&call.arguments).ok()?;
            Some(std::iter::once(check.executable).chain(check.args).collect::<Vec<_>>().join(" "))
        });
        self.state = match status {
            ToolStatus::PermissionDenied => State::Declined,
            ToolStatus::Succeeded => State::Unverified,
            _ => State::Failed,
        };
    }

    pub async fn current_python_test(&mut self, workspace: &Workspace, cancel: &tokio_util::sync::CancellationToken) -> Option<String> {
        self.python_test_command.as_ref()?;
        if self.needs_final_check(workspace, cancel).await {
            return None;
        }
        self.python_test_command.clone()
    }

    pub fn needs_check(&self, workspace: &Workspace) -> bool {
        self.requires_evidence() && self.receipt.is_none_or(|fingerprint| {
            workspace.completion_fingerprint(self.paths.iter().map(String::as_str)) != Some(fingerprint)
        })
    }

    pub fn confirmed(&self, workspace: &Workspace) -> bool {
        self.requires_evidence() && !self.needs_check(workspace)
    }

    pub fn request_retry(&mut self) -> bool {
        if self.retry_used || matches!(self.state, State::Declined) {
            return false;
        }
        self.retry_used = true;
        true
    }

    pub fn partial_result(&self, workspace: &Workspace, russian: bool) -> String {
        let notice = self.final_notice(russian);
        if !self.require_probe && !self.require_revision { return notice.into(); }
        let Some(head) = crate::code_journal::head(workspace.path()) else {return notice.into()};
        let mut facts = vec![format!("HEAD `{head}`")];
        if !self.revision_missing && let Some(base) = &self.reference {
            facts.push(if russian { format!("Ревизия следует за `{base}`.") }
                else { format!("This revision descends from `{base}`.") });
        }
        if self.revision_missing && !self.needs_check(workspace)
            && let Some(proof) = &self.probe.receipt {
            facts.push(proof.description(russian));
        }
        facts.push(notice.to_owned());
        facts.join("\n\n")
    }

    pub fn final_notice(&self, russian: bool) -> &'static str {
        if self.contract.missing() {
            return if russian {"Не подтверждены все запрошенные команды на текущей версии. Другие проверки не заменяют их."} else {"Not all requested commands were verified on this revision. Other checks cannot substitute for them."};
        }
        if self.managed_version == Some(None) {
            return if russian {
                "Состояние файлов после команды не удалось сверить. Результат команды остаётся неподтверждённым."
            } else {
                "The workspace snapshot was unavailable after the command. Its result remains unverified."
            };
        }
        if self.require_container && !self.dashboard_required {
            return if russian {"Не подтверждён запуск тестов в контейнере на текущей рабочей копии. Проверка на хосте не засчитывается."} else {"Container tests on this checkout remain unverified. A host run cannot satisfy them."};
        }
        if self.revision_missing && self.reference.is_some() {
            return if russian {"Не удалось подтвердить, что текущая ревизия следует за указанным проблемным коммитом."} else {"The current revision was not verified as a descendant of the failing commit."};
        }
        if self.positive_ack && self.probe.receipt.is_none() {
            return if russian {"Не подтверждены ACK при успешной мутации во время ошибки AOF, следующий переход той же сессии и состояние после рестарта. Отказ самой мутации и зелёный CI не доказывают этот сценарий."} else {"Missing evidence for ACK on successful mutation during AOF failure, next transition in the same session and state after restart. A rejected mutation or green CI cannot establish this."};
        }
        if self.require_probe && !self.revision_missing {
            return if russian {"Не подтверждён результат запрошенного прогона на текущей версии. Проверьте отчёт стенда и версию бинарника."} else {"The requested probe is unverified on this checkout. Check the report and binary version."};
        }
        if self.revision_missing && self.reference.is_none() {
            return if russian {"Новый коммит относительно начала задачи не подтверждён."} else {"No new commit was verified since the start of this task."};
        }
        if self.require_revision || self.require_probe {
            return if russian {"Новая ревизия или запрошенная проверка не подтверждены. Задача остаётся открытой."}else{"Requested revision or probe is unverified. The task remains open."};
        }
        if !self.has_edits() {
            return if russian {"Нет подтверждённой успешной проверки текущей рабочей копии."}else{"No confirmed successful check for this checkout."};
        }
        if !self.go_tests.is_empty() && matches!(self.state, State::Unverified | State::Missing) {
            return if russian {
                "Нет подтверждения, что указанные тесты Go прошли на текущей версии. Нужен полный вывод go test -v или -json со статусом каждого теста."
            } else {
                "The named Go tests remain unverified on this version. Use complete go test -v or -json output with the result for each requested test."
            };
        }
        match (&self.state, russian) {
            (State::Declined, true) => "Правки сохранены. Запуск проверки отклонён, поэтому результат изменений остаётся неподтверждённым.",
            (State::Declined, false) => "Changes were saved. Permission to run the check was declined, so the changes remain unverified.",
            (State::Failed, true) => "Правки сохранены, но проверка не прошла. Последний результат команды доступен в журнале действий.",
            (State::Failed, false) => "Changes were saved, but the check did not pass. The last command result is in the activity log.",
            (_, true) => "Правки сохранены. Для текущей версии изменённых файлов нет подтверждённой успешной проверки.",
            (_, false) => "Changes were saved. There is no confirmed successful check for the current version of the edited files.",
        }
    }
}

pub(super) fn partial_suite(output: &str) -> bool {
    static FILTERED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\b[1-9][0-9]*\s+(?:deselected|filtered out)\b").unwrap()
    });
    FILTERED.is_match(output)
}

#[test]
fn detect_runner_filters_even_with_successful_exit() {
    assert!(partial_suite("exit status: 0\n1 passed, 1 deselected in 0.1s"));
    assert!(partial_suite("test result: ok. 1 passed; 12 filtered out"));
    assert!(!partial_suite("test result: ok. 12 passed; 0 filtered out"));
}

pub(crate) fn successful_verification(call: &ToolCall, output: &str) -> bool {
    let Some(kind) = verification_command(call) else { return false; };
    let output = crate::workspace::reused_result(output).unwrap_or(output);
    if !output.starts_with("exit status: 0\n") || crate::recovery_checks::failure(output).is_some() { return false; }
    if kind == CheckKind::Unittest {
        return unittest_passed(output);
    }
    let lower = output.to_ascii_lowercase();
    if kind == CheckKind::GoTest {
        return crate::go_evidence::passed(output, &BTreeSet::new());
    }
    let zero_tests = lower.lines().any(|line| {
        line.contains("no tests ran") || line.contains("no tests to run")
        || line.contains("running 0 tests") || line.contains("test result: ok. 0 passed")
    });
    let tests_ran = lower.lines().any(has_nonzero_test_summary);
    let no_tests = (zero_tests || kind == CheckKind::Pytest) && !tests_ran;
    !no_tests
}

fn unittest_passed(output: &str) -> bool {
    let mut lines = output.lines().map(str::trim).filter(|line| !line.is_empty()).rev();
    let Some(result) = lines.next() else { return false; };
    let Some(count) = lines.next().and_then(|line| {
        let mut words = line.strip_prefix("Ran ")?.split_whitespace();
        let count = words.next()?.parse::<usize>().ok()?;
        matches!(words.next()?, "test" | "tests").then_some(count)
    }) else { return false; };
    if result == "OK" {
        return count > 0;
    }
    result.strip_prefix("OK (").and_then(|text| text.strip_suffix(')')).is_some_and(|text| {
        let mut skipped = 0;
        for entry in text.split(", ") {
            let Some(number) = entry.strip_prefix("skipped=")
                .or_else(|| entry.strip_prefix("expected failures="))
                .and_then(|number| number.parse::<usize>().ok())
            else { return false; };
            skipped += number.min(count.saturating_sub(skipped));
        }
        count > skipped
    })
}

fn has_nonzero_test_summary(line: &str) -> bool {
    line.split_once(" passed").and_then(|(prefix, _)| prefix.split_whitespace().last())
        .and_then(|count| count.parse::<u32>().ok()).is_some_and(|count| count > 0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CheckKind {
    Pytest,
    Unittest,
    Project,
    Test,
    GoTest,
}

pub(crate) fn is_verification_command(call: &ToolCall) -> bool {
    call.name == "run_check" && verification_command(call).is_some()
}

pub(crate) fn environment(call:&ToolCall)->&'static str {
    let Ok(c)=serde_json::from_str::<Check>(&call.arguments) else{return "unknown"};
    match std::path::Path::new(&c.executable).file_name().and_then(|n|n.to_str()){
        Some("docker")=>"docker",
        Some("ssh"|"podman"|"kubectl"|"sh"|"bash"|"zsh")=>"indirect",
        _=>"host",
    }
}

// Only count a container test when its working directory is a direct bind
// of this checkout. Existing docker exec sessions have no such proof.
fn container_check(check:&Check)->Option<(&str,&str,&[String])>{
    let [run,rm,volume,mount,workdir,cwd,image,program,rest @ ..]=check.args.as_slice() else{return None};
    if run!="run" || rm!="--rm" || volume!="-v" || workdir!="-w" || !cwd.starts_with('/') || image.starts_with('-'){return None}
    let (source,target)=mount.split_once(':')?;
    if source.is_empty() || target!=cwd || !source.starts_with('/') {return None}
    Some((source,program,rest))
}

pub(crate) fn matching_context(workspace:&Workspace,call:&ToolCall)->bool {
    let Ok(c)=serde_json::from_str::<Check>(&call.arguments) else{return false};
    let args = if c.executable=="docker" {
        let Some((src,_,args))=container_check(&c) else{return false};
        if std::path::Path::new(src).canonicalize().ok().as_deref()!=Some(workspace.path()){return false}
        args
    }else{c.args.as_slice()};
    !args.iter().enumerate().any(|(i,a)| a.starts_with('/') && !(c.executable=="env" && i==0 && std::path::Path::new(a).canonicalize().is_ok_and(|p|p.starts_with(workspace.path()))) || a.split('/').any(|p|p=="..") || matches!(a.as_str(),"-C"|"--directory"|"--prefix"|"--cwd"|"--manifest-path"|"--rootdir"|"--project") ||
        ["GIT_DIR=","GIT_WORK_TREE=","GIT_INDEX_FILE=","GIT_COMMON_DIR=","--directory=","--prefix=","--cwd=","--manifest-path=","--rootdir=","--project=","-C"].iter().any(|prefix| a.starts_with(prefix)))
}

pub(super) fn python_check(call: &ToolCall) -> bool {
    matches!(verification_command(call), Some(CheckKind::Pytest | CheckKind::Unittest))
}

fn verification_command(call: &ToolCall) -> Option<CheckKind> {
    let mut check = serde_json::from_str::<Check>(&call.arguments).ok()?;
    if check.executable=="docker"{
        let (_,program,rest)=container_check(&check)?;
        let (program,args)=(program.to_string(),rest.to_vec());
        check.executable=program;
        check.args=args;
    }
    let args: Vec<_> = check.args.iter().map(String::as_str).collect();
    // Integration checks often pass service configuration via env.
    let (program, argv) = if check.executable == "env" {
        let mut words = args.iter().copied().skip_while(|word| word.contains('=') && !word.starts_with('-'));
        let program = words.next()?;
        (program, &args[args.len() - words.count()..])
    } else {
        (check.executable.as_str(), args.as_slice())
    };
    // A package manager can print its own version/help or skip the
    // requested script even when "test" precedes the option.
    if matches!(program, "npm" | "pnpm" | "yarn") && argv.iter().any(|arg|
        matches!(*arg, "-v" | "-V" | "-vv" | "-h" | "--version" | "--versions" | "--help"
            | "--dry-run" | "--ignore-scripts" | "--if-present" | "--list" | "--listTests" | "--no-run")
        || arg.starts_with("--version=") || arg.starts_with("--dry-run="))
    {
        return None;
    }
    let module = match (program, argv) {
        (program, ["-m", module, ..]) => Some((program, *module)),
        _ => None,
    };
    if let Some((program, module)) = module
        && std::path::Path::new(program).file_name().and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("python"))
            .is_some_and(|version| version.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.'))
    {
        match module {
            "unittest" => return Some(CheckKind::Unittest),
            "pytest" => return Some(CheckKind::Pytest),
            _ => {}
        }
    }
    if program == "pytest" {
        return Some(CheckKind::Pytest);
    }
    match (program, argv) {
        ("go", ["test", rest @ ..]) => {
            if rest.iter().any(|arg| matches!(*arg, "-c" | "-list") || arg.starts_with("-list=")) {
                return None;
            }
            return Some(CheckKind::GoTest);
        }
        // make -v prints the version, -q only queries freshness.
        ("make", ["test"]) => return Some(CheckKind::Test),
        ("cargo" | "swift" | "npm" | "pnpm" | "yarn", ["test", rest @ ..])
            if !rest.contains(&"--no-run") && !rest.contains(&"--list") => return Some(CheckKind::Test),
        ("npm" | "pnpm" | "yarn", ["run", "test", ..]) => return Some(CheckKind::Test),
        _ => {}
    }
    matches!((program, argv),
        ("cargo", ["check" | "clippy" | "build", ..])
        | ("go" | "swift", ["build", ..])
        | ("npm" | "pnpm" | "yarn", ["run", "build" | "lint" | "typecheck", ..])
        | ("make", ["check"])
    ).then_some(CheckKind::Project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::Path, process::Command};

    #[test]
    fn make_query_and_version_are_not_test_runs() {
        let mut gate = Gate::default();
        gate.require_checks("Fix and rerun all tests");
        for (args, ran) in [(&["test"][..], true), (&["test", "-v"], false), (&["test", "-q"], false)] {
            let check = ToolCall {
                name: "run_check".into(), id: "make".into(),
                arguments: serde_json::json!({"executable":"make","args":args}).to_string(),
            };
            assert_eq!(gate.contract.accepts(&check), ran, "{args:?}");
            let output = if ran { "exit status: 0\n3 passed" } else { "exit status: 0\nGNU Make 4.4" };
            assert_eq!(successful_verification(&check, output), ran, "{args:?}");
        }
    }

    #[test]
    fn package_manager_banners_do_not_verify_a_suite() {
        let mut gate = Gate::default();
        gate.require_checks("Fix and rerun all tests");
        for program in ["npm", "pnpm", "yarn"] {
            for target in [vec!["test"], vec!["run", "test"]] {
                for option in [None, Some("-v"), Some("--version"), Some("--help"), Some("--dry-run")] {
                    let mut args = target.clone();
                    args.extend(option);
                    let check = ToolCall {
                        name: "run_check".into(), id: "manager".into(),
                        arguments: serde_json::json!({"executable":program,"args":args}).to_string(),
                    };
                    assert_eq!(gate.contract.accepts(&check), option.is_none());
                    let output = if option.is_none() { "exit status: 0
3 passed" } else { "exit status: 0
10.9.4" };
                    assert_eq!(successful_verification(&check, output), option.is_none());
                }
            }
        }
    }

    #[test]
    fn regression_requires_tests_on_current_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("store.go");
        std::fs::write(&file, "edited").unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let mut gate = Gate::default();
        gate.restore_edit("store.go");
        gate.require_checks("Добавь регресс-тест и запусти go test -race ./...");
        let go = |args: &[&str]| ToolCall {
            name: "run_check".into(), id: "go".into(),
            arguments: serde_json::json!({"executable":"go","args":args}).to_string(),
        };
        let build = go(&["build","./..."]);
        assert!(gate.before_check(&workspace, &build).is_none());
        assert!(gate.before_check(&workspace, &go(&["test","./..."])).is_none());
        let race = ToolCall {
            name: "run_check".into(), id: "race".into(),
            arguments: serde_json::json!({"executable":"env","args":["SERVICE=local","go","test","-race","./..."]}).to_string(),
        };
        let before = gate.before_check(&workspace, &race);
        for output in ["--- SKIP: TestService\nok pkg 0.1s", "? pkg [no test files]", "ok pkg 0.1s [no tests to run]", "FAIL"] {
            gate.checked(&workspace, &race, before, ToolStatus::Succeeded, &format!("exit status: 0\n{output}"));
            assert!(gate.needs_check(&workspace));
        }
        gate.checked(&workspace, &race, before, ToolStatus::Succeeded, "exit status: 0\nok\tpkg 1.0s");
        assert!(gate.confirmed(&workspace));
        std::fs::write(file, "changed").unwrap();
        assert!(gate.needs_check(&workspace));
        gate.require_checks("Добавь регрессионный тест на реальном сервисе. Прогони затронутые тесты.");
        assert!(gate.before_check(&workspace, &build).is_none());
        assert!(gate.before_check(&workspace, &go(&["test", "./..."])).is_some());
        gate.require_checks("Run go test -race -v -run '^TestService$' ./...");
        let before = gate.before_check(&workspace, &race);
        for (log, expected) in [
            ("--- SKIP: TestService (0s)\n--- PASS: TestOther (0s)", false),
            ("--- PASS: TestServiceExtra (0s)", false),
            ("--- PASS: TestService (0s)\n[Output truncated at 256 KiB]", false),
            ("", false),
            ("--- PASS: TestService (0s)", true),
        ] {
            gate.checked(&workspace, &race, before, ToolStatus::Succeeded, &format!("exit status: 0\n{log}\nok pkg 0.1s"));
            assert_eq!(gate.confirmed(&workspace), expected, "{log}");
        }
        gate.require_checks("Build only, skip tests");
        assert!(gate.before_check(&workspace, &build).is_some());
    }

    fn git(root: &Path, args: &[&str]) {
        let output = Command::new("git").current_dir(root).args(args).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }

    #[tokio::test]
    async fn unittest_receipt_confirms_only_the_tested_edit() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("totals.py");
        std::fs::write(&source, "return subtotal").unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let check = ToolCall {
            id: "check".into(), name: "run_check".into(),
            arguments: r#"{"executable":"python3","args":["-m","unittest","-v"]}"#.into(),
        };
        let mut gate = Gate::default();
        gate.edited(&ToolCall {
            id: "edit".into(), name: "replace_text".into(),
            arguments: r#"{"path":"totals.py"}"#.into(),
        });
        let before = gate.before_check(&workspace, &check);
        assert!(before.is_some());
        gate.checked(&workspace, &check, before, ToolStatus::Failed,
            "exit status: 1\nRan 2 tests in 0.001s\n\nFAILED (failures=1)\n");
        assert!(gate.needs_check(&workspace));
        std::fs::write(&source, "return subtotal + fee").unwrap();
        let after = gate.before_check(&workspace, &check);
        for output in ["Ran 0 tests in 0.001s\n\nOK", "Ran 2 tests in 0.001s\n\nOK (skipped=2)",
            "Ran 2 tests in 0.001s\n\nFAILED (failures=1)"] {
            assert!(!successful_verification(&check, &format!("exit status: 0\n{output}")));
        }
        gate.checked(&workspace, &check, after, ToolStatus::Succeeded,
            "exit status: 0\nRan 2 tests in 0.001s\n\nOK\n");
        let cancel = tokio_util::sync::CancellationToken::new();
        assert_eq!(gate.current_python_test(&workspace, &cancel).await.as_deref(),
            Some("python3 -m unittest -v"));
        std::fs::write(&source, "return subtotal + fee + 1").unwrap();
        assert!(gate.needs_check(&workspace));
        assert_eq!(gate.current_python_test(&workspace, &cancel).await, None);
    }

    #[test]
    fn handoff_receipt_cannot_close_a_new_task_or_revision() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init"]);
        std::fs::write(root.join("result.txt"), "verified content").unwrap();
        git(root, &["add", "result.txt"]);
        git(root, &["-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-m", "baseline"]);
        let workspace = Workspace::open(root).unwrap();
        let mut gate = Gate::default();
        gate.select_task("initial handoff");
        gate.edited(&ToolCall {
            id: "edit".into(),
            name: "edit_file".into(),
            arguments: r#"{"path":"result.txt"}"#.into(),
        });
        let check = ToolCall {
            id: "check".into(),
            name: "run_check".into(),
            arguments: r#"{"executable":"pytest","args":[]}"#.into(),
        };
        let before = gate.before_check(&workspace, &check);
        gate.checked(&workspace, &check, before, ToolStatus::Succeeded, "exit status: 0\n1 passed");
        assert!(gate.confirmed(&workspace));
        gate.select_task("initial handoff");
        assert!(gate.confirmed(&workspace));

        gate.select_task("resume");
        let before = gate.before_check(&workspace, &check);
        let receipt = format!("{}exit status: 0\n1 passed", crate::workspace::REUSED_PYTEST);
        gate.checked(&workspace, &check, before, ToolStatus::Succeeded, &receipt);
        assert!(gate.confirmed(&workspace));
        gate.select_task("new acceptance criteria");
        assert!(gate.needs_check(&workspace));
        let before = gate.before_check(&workspace, &check);
        gate.checked(&workspace, &check, before, ToolStatus::Succeeded, "exit status: 0\n1 passed");
        assert!(gate.confirmed(&workspace));
        git(root, &["-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "--allow-empty", "-m", "new revision"]);
        assert!(gate.needs_check(&workspace));
    }
}

#[cfg(test)]
mod checkout_tests {
    use super::*;
    #[tokio::test]
    async fn container_check_requires_same_checkout_and_invalidates_on_unrelated_edit() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        let mut gate = Gate::default();
        gate.require_checks("Run tests in Docker");
        let command = |executable: &str, args: Vec<&str>| ToolCall {
            id: "1".into(),
            name: "run_check".into(),
            arguments: serde_json::json!({"executable":executable,"args":args}).to_string(),
        };
        let docker = |root: &std::path::Path| {
            command(
                "docker",
                vec![
                    "run",
                    "--rm",
                    "-v",
                    &format!("{}:/work", root.display()),
                    "-w",
                    "/work",
                    "fixture",
                    "go",
                    "test",
                    "./...",
                ],
            )
        };
        assert!(
            gate.before_check(&w, &command("go", vec!["test", "./..."]))
                .is_none()
        );
        assert!(gate.before_check(&w, &docker(other.path())).is_none());
        let call = docker(w.path());
        let before = gate.before_check(&w, &call);
        assert!(before.is_some());
        let token = tokio_util::sync::CancellationToken::new();
        gate.checked(
            &w,
            &call,
            before,
            ToolStatus::Succeeded,
            "exit status: 0\nok\tpkg 1.0s",
        );
        gate.record_command_receipt(&w, w.review_version(&token).await);
        assert!(!gate.needs_final_check(&w, &token).await);
        std::fs::write(dir.path().join("another.go"), "different").unwrap();
        assert!(gate.needs_final_check(&w, &token).await);
    }
}
