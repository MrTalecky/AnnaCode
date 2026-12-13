use std::collections::BTreeSet;

use crate::{ToolCall, ToolStatus, Workspace, workspace::Check};

#[derive(Default)]
pub(crate) struct Gate {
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

impl Gate {
    pub fn select_task(&mut self, task: &str) {
        if self.task.as_deref() == Some(task) {
            return;
        }
        self.task = Some(task.into());
        self.receipt = None;
        self.python_test_command = None;
        self.command_receipt = None;
        self.retry_used = false;
        self.state = State::Missing;
    }

    pub fn require_checks(&mut self, prompt: &str) {
        let original = prompt;
        let prompt = prompt.to_lowercase();
        let excluded = ["no tests", "skip tests", "do not run tests", "don't run tests",
            "не запускай тест", "без тест", "не прогоняй тест", "тесты не запускай"]
            .iter().any(|term| prompt.contains(term));
        self.require_race = !excluded && prompt.contains("go test") && prompt.split_whitespace().any(|arg| arg.trim_matches('`') == "-race");
        self.require_tests = !excluded && (self.require_race || ["regression test", "регресс-тест",
            "регрессионный тест", "регрессионные тест", "прогони затронутые тест", "run tests", "run the tests", "запусти тест", "прогони тест",
            "go test", "cargo test", "npm test", "pytest"].iter().any(|term| prompt.contains(term)));
        self.go_tests.clear();
        if !excluded && (prompt.contains("go test") || prompt.contains("golang") || prompt.contains("_test.go") || prompt.contains("go-тест")) {
            self.go_tests = crate::go_evidence::requested(original);
        }
    }

    pub fn restore_edit(&mut self, path: &str) {
        self.paths.insert(path.to_owned());
    }

    fn accepts(&self, call: &ToolCall) -> bool {
        let Some(kind) = verification_command(call) else { return false };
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
            self.paths.insert(path);
            self.receipt = None;
            self.python_test_command = None;
            self.state = State::Missing;
        }
    }

    pub fn command_changed(&mut self) {
        self.command_edits = true;
        self.receipt = None;
        self.python_test_command = None;
        self.command_receipt = None;
        self.state = State::Missing;
    }

    pub fn record_command_receipt(&mut self, workspace: &Workspace, version: Option<String>) {
        if self.command_edits {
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
        let version = if self.watches_managed_command() || self.command_receipt.is_some() {
            workspace.review_version(cancel).await
        } else {
            None
        };
        self.observe_managed_changes(version.as_deref());
        self.needs_check(workspace)
            || (self.command_edits && self.command_receipt.as_deref().is_none_or(|receipt| {
                version.as_deref() != Some(receipt)
            }))
    }

    pub fn before_check(&self, workspace: &Workspace, call: &ToolCall) -> Option<u64> {
        (self.has_edits() && self.accepts(call))
            .then(|| workspace.completion_fingerprint(self.paths.iter().map(String::as_str)))
            .flatten()
    }

    pub fn checked(&mut self, workspace: &Workspace, call: &ToolCall, before: Option<u64>, status: ToolStatus, output: &str) {
        if !self.has_edits() || !self.accepts(call) {
            return;
        }
        let reused = output.starts_with("[Reused a successful pytest run");
        if (status == ToolStatus::PermissionDenied || reused) && !self.needs_check(workspace) {
            return;
        }
        self.receipt = before.filter(|fingerprint| {
            status == ToolStatus::Succeeded && successful_verification(call, output)
                && (self.go_tests.is_empty() || crate::go_evidence::passed(output, &self.go_tests))
                && workspace.completion_fingerprint(self.paths.iter().map(String::as_str)) == Some(*fingerprint)
        });
        self.python_test_command = self.receipt.and_then(|_| {
            if !matches!(verification_command(call), Some(CheckKind::Pytest | CheckKind::Unittest)) {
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
        self.has_edits() && self.receipt.is_none_or(|fingerprint| {
            workspace.completion_fingerprint(self.paths.iter().map(String::as_str)) != Some(fingerprint)
        })
    }

    pub fn confirmed(&self, workspace: &Workspace) -> bool {
        self.has_edits() && !self.needs_check(workspace)
    }

    pub fn request_retry(&mut self) -> bool {
        if self.retry_used || matches!(self.state, State::Declined) {
            return false;
        }
        self.retry_used = true;
        true
    }

    pub fn final_notice(&self, russian: bool) -> &'static str {
        if self.managed_version == Some(None) {
            return if russian {
                "Состояние файлов после команды не удалось сверить. Результат команды остаётся неподтверждённым."
            } else {
                "The workspace snapshot was unavailable after the command. Its result remains unverified."
            };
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

pub(crate) fn successful_verification(call: &ToolCall, output: &str) -> bool {
    let Some(kind) = verification_command(call) else { return false; };
    if !output.starts_with("exit status: 0\n") { return false; }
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

fn verification_command(call: &ToolCall) -> Option<CheckKind> {
    let check = serde_json::from_str::<Check>(&call.arguments).ok()?;
    let args: Vec<_> = check.args.iter().map(String::as_str).collect();
    // Integration checks often pass service configuration via env.
    let (program, argv) = if check.executable == "env" {
        let mut words = args.iter().copied().skip_while(|word| word.contains('=') && !word.starts_with('-'));
        let program = words.next()?;
        (program, &args[args.len() - words.count()..])
    } else {
        (check.executable.as_str(), args.as_slice())
    };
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
        ("cargo" | "swift" | "make" | "npm" | "pnpm" | "yarn", ["test", rest @ ..])
            if !rest.contains(&"--no-run") && !rest.contains(&"--list") => return Some(CheckKind::Test),
        ("npm" | "pnpm" | "yarn", ["run", "test", ..]) => return Some(CheckKind::Test),
        _ => {}
    }
    matches!((program, argv),
        ("cargo", ["check" | "clippy" | "build", ..])
        | ("go" | "swift", ["build", ..])
        | ("npm" | "pnpm" | "yarn", ["run", "build" | "lint" | "typecheck", ..])
        | ("make", ["check", ..])
    ).then_some(CheckKind::Project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::Path, process::Command};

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

        gate.select_task("new acceptance criteria");
        assert!(gate.needs_check(&workspace));
        let before = gate.before_check(&workspace, &check);
        gate.checked(&workspace, &check, before, ToolStatus::Succeeded, "exit status: 0\n1 passed");
        assert!(gate.confirmed(&workspace));
        git(root, &["-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "--allow-empty", "-m", "new revision"]);
        assert!(gate.needs_check(&workspace));
    }
}
