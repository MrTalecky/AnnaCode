use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::workspace::{Check, CheckResults};

const VERSION: u32 = 1;
const MAX_BYTES: usize = 512 * 1024;

#[derive(Deserialize, Serialize)]
struct Snapshot {
    version: u32,
    workspace: PathBuf,
    #[serde(default)]
    git_ref: Option<String>,
    #[serde(default)]
    last_edit: Option<String>,
    // Older journals cannot prove that the edit came after the failed check.
    #[serde(default)]
    edited_after_failure: bool,
    #[serde(default)]
    group: crate::group_recovery::Group,
    #[serde(default)]
    reports: Vec<(Option<String>, String, String)>,
    provider: String,
    task: String,
    original_request: String,
    // V1 could contain only a continuation. Never treat restored history as
    // an executable instruction or overwrite a later scope/decision with it.
    #[serde(default,skip_serializing_if="Option::is_none")]
    historical_subject: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    historical_decision: Option<String>,
    // A turn's messages reach the session file only at finish_turn. Preserve
    // user steering independently of model summaries and the editable plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    steering: Option<String>,
    #[serde(default)]
    recent_checks: Vec<crate::recovery_checks::Observation>,
    // The limit on projected observations must never evict a retry guard.
    #[serde(default,skip_serializing_if="Option::is_none")]
    build_receipt: Option<crate::recovery_blocker::BuildReceipt>,
    #[serde(default,skip_serializing_if="std::collections::BTreeMap::is_empty")]
    blocked_versions: std::collections::BTreeMap<String,crate::recovery_blocker::Guard>,
    #[serde(default)]
    previous_goal: Option<String>,
    #[serde(default)]
    failures: crate::task_scope::Failures,
    #[serde(default)]
    documentation: Option<crate::documentation::compound::Receipt>,
    #[serde(default)]
    reads: Option<crate::code_routing::Reads>,
    #[serde(default)]
    findings: crate::code_findings::Findings,
    #[serde(default)]
    contract: Option<crate::code_contract::Spec>,
    progress: Option<String>,
    #[serde(default)]
    head: Option<String>,
    #[serde(default)]
    start_head: Option<String>,
    #[serde(default)]
    last_command: Option<CommandRecord>,
    #[serde(default)]
    probe: crate::probe_evidence::Evidence,
    // A crash after dispatch may leave files without a verified exit status.
    #[serde(default)]
    probe_in_flight: bool,
    // One most recent result per explicitly requested check. Never replay
    // commands from this map. A receipt requires independent input validation.
    #[serde(default)]
    outcomes: std::collections::BTreeMap<usize, CommandRecord>,
    #[serde(default)]
    review_gap: Option<String>,
    #[serde(default)]
    strategy: crate::code_strategy::Strategy,
    #[serde(default)]
    progress_evidence: crate::code_contract::Progress,
    #[serde(default)]
    finished: bool,
    #[serde(default)]
    pending_check: bool,
    checks: Vec<(Check, u64, String)>,
}

#[derive(Clone, Deserialize, Serialize)]
struct CommandRecord {
    environment: String,
    command_hash: String,
    head: Option<String>,
    version: Option<String>,
    outcome: String,
}

// Only the runner's first status line is trusted here. Never retain error
// details or a line printed by the program as a command result.
pub(super) fn failure_outcome(status: crate::ToolStatus, detail: &str) -> &str {
    match status {
        crate::ToolStatus::PermissionDenied => "permission denied",
        crate::ToolStatus::OutcomeUnknown => "outcome unknown",
        crate::ToolStatus::Canceled => "canceled",
        _ => detail.lines().next().filter(|line| {
            line.strip_prefix("exit status: ").is_some_and(|s|
                s.len() <= 10 && s.bytes().all(|c| c.is_ascii_digit())
                && s.parse::<u32>().is_ok_and(|code| code > 0))
        }).unwrap_or("failed / unverified"),
    }
}

pub(crate) fn head(root: &Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

impl Snapshot {
    fn describe_step(&self,title:&str)->String {
        if matches!(title,"Неуспешная проверка"|"Неподтверждённая проверка"|"Unresolved verification")
            && let Some(c)=self.recent_checks.iter().find(|c|self.failures.active_key(&c.key) && c.head==self.head) {
            let tests=c.symptoms.iter().filter_map(|s|s.strip_prefix("failed test ")).take(2).collect::<Vec<_>>();
            let suffix=[c.runner.clone(),c.targets.join(" "),tests.join(", ")].into_iter()
                .filter(|s|!s.is_empty()).collect::<Vec<_>>().join(" ");
            return format!("{title} · {} · {suffix}",c.environment);
        }
        title.to_owned()
    }
}

pub(crate) struct Journal {
    path: PathBuf,
    snapshot: Snapshot,
    resumed: bool,
}

fn read(path: &Path) -> Option<Snapshot> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_BYTES {
        return None;
    }
    serde_json::from_slice::<Snapshot>(&bytes)
        .ok()
        .filter(|snapshot| snapshot.version == VERSION)
}

// A branch can advance during a task. Detached checkouts have only a commit identity.
fn git_ref(workspace: &Path) -> Result<Option<String>, String> {
    if !workspace.ancestors().any(|dir| dir.join(".git").exists()) {
        return Ok(None);
    }
    let run = |args: &[&str]| {
        std::process::Command::new("git")
            .current_dir(workspace)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_COMMON_DIR")
            .args(args)
            .output()
            .map_err(|error| error.to_string())
    };
    let mut result = run(&["symbolic-ref", "--quiet", "HEAD"])?;
    if result.status.code() == Some(1) {
        result = run(&["rev-parse", "--verify", "HEAD"])?;
    }
    if !result.status.success() {
        return Err("Cannot verify the Git branch for Code recovery.".into());
    }
    Ok(Some(
        String::from_utf8(result.stdout)
            .map_err(|e| e.to_string())?
            .trim()
            .to_owned(),
    ))
}

fn normalized_request(prompt: &str) -> String {
    prompt
        .to_lowercase()
        .split(|c: char| c.is_whitespace() || ".,!?".contains(c))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

// Only complete, standalone requests. Extra instructions constitute a new task.
pub fn resume_request(prompt: &str) -> bool {
    matches!(normalized_request(prompt).as_str(),
        "/resume" | "continue" | "continue from here" | "keep working" | "продолжи"
        | "продолжай" | "ну продолжай" | "ну продолжи" | "давай продолжай" | "продолжить с этого места" | "работай дальше"
        | "давай работай дальше" | "ну давай работай дальше")
}

pub fn status_request(prompt: &str) -> bool {
    matches!(
        normalized_request(prompt).as_str(),
        "что у тебя случилось ты закончил"
            | "ты закончил"
            | "закончил"
            | "ты закончил работу"
            | "как дела с задачей"
            | "какой статус"
            | "статус задачи"
            | "ну как дела"
            | "ну как"
            | "как дела"
            | "как там дела"
            | "что по статусу"
            | "что с задачей"
            | "как продвигается"
            | "какой прогресс"
            | "как успехи"
            | "что с прогрессом"
            | "что там"
            | "status"
            | "how is it going"
            | "how's it going"
            | "any updates"
            | "progress"
            | "are you done"
            | "are you finished"
            | "task status"
            | "what happened are you done"
    )
}

pub(crate) async fn status(
    path: &Path,
    checkout: &crate::Workspace,
    provider: &str,
    russian: bool,
    running: bool,
    cancel: &tokio_util::sync::CancellationToken,
) -> Option<(String, bool)> {
    let workspace = checkout.path();
    let saved = read(path)?;
    if saved.workspace != workspace
        || !compatible(&saved.provider,provider)
        || git_ref(workspace).ok()? != saved.git_ref
    {
        return Some((if russian {"Журнал относится к другой рабочей копии, ветке или модели. Вернитесь к исходной задаче."} else {"Different checkout, branch or model. Return to the original task."}.into(),true));
    }
    let current = head(workspace);
    let mut stale = current != saved.head;
    if let Some(record) = saved
        .last_command
        .as_ref()
        .filter(|c| c.outcome == "check passed")
    {
        stale |=
            record.version.is_none() || record.version != checkout.review_version(cancel).await;
    }
    if saved.probe.receipt.is_some() {
        stale |= checkout.review_version(cancel).await.as_deref()
            .and_then(|v| saved.probe.current(workspace, v)).is_none();
    }
    let mut text = if saved.probe_in_flight {
        probe_uncertain(russian).to_owned()
    } else if stale {
        if russian {
            "Ревизия изменилась или файлы не совпадают со снимком. Нужна повторная проверка."
        } else {
            "Revision changed or snapshot unavailable or out of date. Recheck before delivery."
        }
        .to_string()
    } else if let Some(mut step) = saved
        .progress
        .as_deref()
        .and_then(crate::task_progress::open_step)
    {
        step.title=saved.describe_step(&step.title);
        step.notice(russian)
    } else if saved.finished {
        if russian {
            "Ответ выдан. Это не подтверждает текущую версию файлов."
        } else {
            "Response delivered. This does not verify the current files."
        }
        .into()
    } else {
        if russian {
            "Завершение задачи не подтверждено."
        } else {
            "Task completion is unconfirmed."
        }
        .into()
    };
    if !stale && !saved.probe_in_flight && let Some(cause)=saved.recent_checks.iter()
        .find(|c|c.head==saved.head && saved.failures.active_key(&c.key)).and_then(|c|c.cause){
        text.push(' ');
        text.push_str(cause.label(russian));
    }
    if let Some(branch) = saved
        .git_ref
        .as_deref()
        .and_then(|b| b.strip_prefix("refs/heads/"))
    {
        text.push_str(&format!(" {branch} ·"));
    }
    if let Some(sha) = current {
        text.push_str(&format!(" HEAD {sha}."));
    }
    if let Some(edit) = saved.last_edit {
        text.push_str(&format!(" {edit}."));
    }
    if let Some(c) = saved.last_command.filter(|_| !stale && !saved.probe_in_flight) {
        let label = if russian {
            "Последняя попытка"
        } else {
            "Last attempt"
        };
        text.push_str(&format!(
            " {label} · {} · {} · {}.",
            c.environment,
            c.outcome,
            c.head.as_deref().unwrap_or("—")
        ));
    }
    if !stale && !saved.probe_in_flight && let Some(proof) = &saved.probe.receipt {
        text.push(' ');
        text.push_str(&proof.description(russian));
    } else if saved.pending_check {
        text.push_str(if russian {
            " Нужна проверка."
        } else {
            " Verification pending."
        });
    }
    let paused = !saved.finished || stale || saved.probe_in_flight
        || saved.progress.as_deref().and_then(crate::task_progress::open_step).is_some();
    if paused && !running && !saved.probe_in_flight {
        text.push_str(if russian {
            " Для продолжения введите /resume."
        } else {
            " Use /resume to continue."
        });
    }
    Some((text, paused))
}

pub fn probe_uncertain(russian: bool) -> &'static str {
    if russian {
        "Исход команды стенда неизвестен. Автоповтор остановлен. Проверьте состояние контейнера и файлы результата перед новым запуском."
    } else {
        "Dashboard command outcome unknown. Automatic replay stopped. Inspect the container and output files before requesting a new run."
    }
}

// Only rebind a journal within the same connection. Never forward a saved
// task to another endpoint simply because the model picker changed.
fn compatible(saved: &str, requested: &str) -> bool {
    let endpoint = |s: &str| serde_json::from_str::<(String,String)>(s).ok().map(|p|p.0).filter(|s|!s.is_empty());
    saved == requested || endpoint(saved).is_some_and(|id| Some(id)==endpoint(requested))
}

pub fn can_resume(path: &Path, workspace: &Path, provider: &str) -> bool {
    read(path).is_some_and(|snapshot| {
        snapshot.workspace == workspace
            && compatible(&snapshot.provider,provider)
            && git_ref(workspace).is_ok_and(|current| current == snapshot.git_ref)
    })
}

pub fn clear(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Could not clear the Code task journal: {error}")),
    }
}

impl Journal {
    pub fn open(
        path: PathBuf,
        workspace: &Path,
        provider: String,
        task: &str,
        request: &str,
        resume: bool,
    ) -> Result<Self, String> {
        let current = git_ref(workspace)?;
        if resume && path.try_exists().map_err(|e| e.to_string())? {
            let mut snapshot = read(&path).ok_or("Cannot read saved Code progress. Inspect the workspace before starting a new task.")?;
            if snapshot.workspace != workspace || !compatible(&snapshot.provider, &provider) {
                return Err(
                    "Resume in the original workspace with the original model and connection."
                        .into(),
                );
            }
            if snapshot.git_ref != current {
                return Err(format!(
                    "Saved Code progress belongs to {}. Check the original checkout before continuing.",
                    snapshot
                        .git_ref
                        .as_deref()
                        .unwrap_or("a workspace without a recorded Git branch")
                ));
            }
            snapshot.provider = provider;
            let current_head = head(workspace);
            let changed = current_head != snapshot.head;
            snapshot.findings.resume(changed);
            if changed {
                snapshot.strategy.clear_guidance();
                snapshot.recent_checks.clear();
                snapshot.build_receipt = None;
                snapshot.blocked_versions.clear();
                snapshot.failures.invalidate_revision();

                // Keep editor identities across revisions. Reconcile evidence against the current tree on resume.
                snapshot.outcomes.clear();
                snapshot.edited_after_failure = false;
                snapshot.probe = Default::default();
                snapshot.last_command = None;
                snapshot.review_gap = None;
            }
            return Ok(Self {
                path,
                snapshot,
                resumed: true,
            });
        }
        // Replace the previous task atomically before the first provider call.
        // A crash before any tool result still needs a branch-bound request.
        let original_request = request.chars().take(6_000).collect();
        let journal = Self {
            path,
            snapshot: Snapshot {
                version: VERSION,
                workspace: workspace.into(),
                provider,
                task: task.into(),
                start_head: head(workspace),
                head: head(workspace),
                last_command: None,
                probe: Default::default(),
                probe_in_flight: false,
                outcomes: Default::default(),
                review_gap: None,
                strategy: Default::default(),
                progress_evidence: Default::default(),
                finished: false,
                pending_check: false,
                git_ref: current,
                last_edit: None,
                edited_after_failure: false,
                group: Default::default(),
                reports: Vec::new(),
                original_request,
                historical_subject: None,
                historical_decision: None,
                steering: None,
                recent_checks: Vec::new(),
                build_receipt: None,
                blocked_versions: Default::default(),
                previous_goal: None,
                failures: Default::default(),
                documentation: None,
                reads: None,
                findings: Default::default(),
                contract: Some(crate::code_contract::Spec::from_request(request)),
                progress: None,
                checks: Vec::new(),
            },
            resumed: false,
        };
        journal.persist()?;
        Ok(journal)
    }

    pub fn bind_connection(&mut self, provider:String) {
        self.snapshot.provider=provider;
    }

    pub fn findings(&self) -> &crate::code_findings::Findings { &self.snapshot.findings }
    pub fn failures(&self) -> crate::task_scope::Failures { self.snapshot.failures.clone() }
    pub fn set_failures(&mut self, value: &crate::task_scope::Failures) {
        if self.snapshot.failures.blocking() && !value.blocking() {
            crate::task_progress::detach_marker(&mut self.snapshot.progress);
        }
        self.snapshot.blocked_versions.retain(|key,_| value.active_key(key));
        self.snapshot.failures = value.clone();
    }

    pub fn decision_answer(&mut self, answer: &str) -> Result<(), String> {
        if crate::task_scope::mr_only(answer) || crate::task_scope::evidence_only(answer) {
            self.narrow(answer)?;
        }
        self.snapshot.findings.detail(answer);
        self.save_observations()
    }

    pub fn steer(&mut self, prompt: &str) -> Result<(), String> {
        if prompt.trim().is_empty() || status_request(prompt) || resume_request(prompt) {
            return Ok(());
        }
        if crate::task_scope::mr_only(prompt) || crate::task_scope::evidence_only(prompt) {
            return self.narrow(prompt);
        }
        // A follow-up cannot silently undo a report-only / MR-only boundary.
        if crate::task_scope::mr_only(self.request()) || crate::task_scope::evidence_only(self.request()) {
            self.snapshot.findings.detail(prompt);
        } else {
            // Do not resurrect a targeted command as a full suite after restart.
            if crate::task_scope::repair_then_check(prompt) {
                // Milestones belong to the previous goal. Keep command receipts
                // and edit boundaries, but never block repair on its old plan.
                self.snapshot.progress = None;
                let prior = crate::code_contract::Contract::new(self.contract());
                if !crate::task_scope::same_check(prompt, prior.unfiltered_suite()) {
                    let mut replacement = crate::code_contract::Spec::from_request(prompt);
                    replacement.retain_scope(&prior.spec, prompt);
                    self.snapshot.contract = Some(replacement);
                    self.snapshot.progress_evidence = Default::default();
                }
            }
            self.snapshot.steering = Some(prompt.to_owned());
        }
        self.save_observations()
    }

    pub fn steering(&self) -> Option<&str> {
        self.snapshot.steering.as_deref()
    }

    pub fn narrow(&mut self, prompt: &str) -> Result<(), String> {
        let s = &mut self.snapshot;
        if s.previous_goal.is_none() {
            s.previous_goal = Some(s.historical_subject.take().unwrap_or_else(||s.original_request.clone()));
        }
        s.steering = None;
        s.historical_subject=None;
        s.historical_decision=None;
        s.original_request = prompt.chars().take(6000).collect();
        s.group = Default::default();
        s.reports.clear();
        s.progress = None;
        s.outcomes.clear();
        // Preserve typed observations for reporting, never as current proof.
        s.strategy.clear_guidance();
        s.edited_after_failure = false;
        s.reads = None;
        s.documentation = None;
        s.findings.narrow();
        s.failures.new_scope();
        s.build_receipt = None;
        s.blocked_versions.clear();
        s.progress_evidence = Default::default();
        s.contract = Some(crate::code_contract::Spec::from_request(prompt));
        s.pending_check = false;
        s.finished = false;
        self.persist()
    }

    pub fn findings_mut(&mut self) -> &mut crate::code_findings::Findings { &mut self.snapshot.findings }

    // Reads cannot change HEAD or check receipts. Preserve the saved revision
    // so an external checkout change still invalidates observations on resume.
    pub fn save_observations(&mut self) -> Result<(), String> {
        self.snapshot.finished = false;
        self.persist()
    }

    pub fn progress(&self) -> Option<&str> {
        self.snapshot.progress.as_deref()
    }

    pub fn edited_after_failure(&self) -> bool {
        self.snapshot.edited_after_failure
    }

    pub fn last_edit(&self) -> Option<&str> {
        self.snapshot.last_edit.as_deref()
    }

    pub async fn current_status(
        &self,
        workspace: &crate::Workspace,
        russian: bool,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Option<String> {
        status(
            &self.path,
            workspace,
            &self.snapshot.provider,
            russian,
            true,
            cancel,
        )
        .await
        .map(|s| s.0)
    }

    pub fn probe(&self) -> &crate::probe_evidence::Evidence { &self.snapshot.probe }

    pub fn probe_in_flight(&self) -> bool { self.snapshot.probe_in_flight }

    pub fn begin_probe(&mut self) -> Result<(), String> {
        self.snapshot.probe_in_flight = true;
        self.snapshot.probe.receipt = None;
        self.snapshot.finished = false;
        self.snapshot.pending_check = true;
        self.persist()
    }

    // Persist together with the outcome and its evidence, never before.
    pub fn resolve_probe(&mut self) { self.snapshot.probe_in_flight = false; }

    pub fn set_probe(&mut self, evidence: &crate::probe_evidence::Evidence) {
        self.snapshot.probe = evidence.clone();
    }

    pub fn baseline(&self) -> Option<String> {
        self.snapshot.start_head.clone()
    }

    pub fn live_context(&self) -> String {
        let current = head(&self.snapshot.workspace);
        serde_json::json!({
            "head":current,
            "saved_head":self.snapshot.head,
            "branch":self.snapshot.git_ref,
            "pending_check":self.snapshot.pending_check,
            "last_edit":self.snapshot.last_edit,
            "historical_command":self.snapshot.last_command,
            "first_open_step":self.progress().and_then(crate::task_progress::open_step).map(|s|s.title),
        }).to_string()
    }

    pub fn store_contract(&mut self, spec: &crate::code_contract::Spec) -> Result<(), String> {
        self.snapshot.contract = Some(spec.clone());
        self.persist()
    }

    pub fn contract(&self) -> crate::code_contract::Spec {
        self.snapshot.contract.clone().unwrap_or_else(|| crate::code_contract::Spec::from_request(self.request()))
    }

    pub fn reads(&self) -> Option<crate::code_routing::Reads> {
        self.snapshot.reads.clone()
    }
    pub fn store_reads(&mut self,reads:Option<&crate::code_routing::Reads>) -> Result<(),String>{
        self.snapshot.reads=reads.cloned();
        self.persist()
    }

    pub fn documentation(&self) -> Option<&crate::documentation::compound::Receipt> {
        self.snapshot.documentation.as_ref()
    }

    pub fn record_documentation(&mut self, receipt: crate::documentation::compound::Receipt) -> Result<(), String> {
        self.snapshot.documentation = Some(receipt);
        self.save_observations()
    }

    pub fn subject(&self) -> Option<&str> {
        self.snapshot.previous_goal.as_deref().filter(|s| !resume_request(s))
    }

    pub fn request(&self) -> &str {
        &self.snapshot.original_request
    }

    pub fn resumed(&self) -> bool {
        self.resumed
    }

    pub fn has_unfinished_progress(&self) -> bool {
        self.resumed
            && self
                .snapshot
                .progress
                .as_deref()
                .and_then(|progress| serde_json::from_str::<serde_json::Value>(progress).ok())
                .is_some_and(|progress| progress["first_unfinished"].is_u64())
    }

    pub fn progress_evidence(&self) -> crate::code_contract::Progress {self.snapshot.progress_evidence.clone()}
    pub fn set_progress_evidence(&mut self, evidence:&crate::code_contract::Progress) {
        self.snapshot.progress_evidence=evidence.clone();
    }

    pub fn strategy(&self) -> &crate::code_strategy::Strategy { &self.snapshot.strategy }
    pub fn strategy_mut(&mut self) -> &mut crate::code_strategy::Strategy { &mut self.snapshot.strategy }
    pub fn environment(&self) -> String {
        serde_json::json!({"active_root":self.snapshot.workspace,"branch_at_start":self.snapshot.git_ref,
            "head_at_last_checkpoint":self.snapshot.head}).to_string()
    }

    pub fn pending_review(&self) -> Option<&str> { self.snapshot.review_gap.as_deref() }

    pub fn review_gap(&mut self, reason: Option<&str>) -> Result<(), String> {
        self.snapshot.review_gap = reason.map(|s|s.chars().take(600).collect());
        self.persist()
    }

    pub fn candidates(&self) -> Vec<(&str,&str)> {
        if !self.resumed { return Vec::new(); }
        if self.snapshot.outcomes.is_empty() {
            return self.passed_command().into_iter().collect();
        }
        let current = head(&self.snapshot.workspace);
        self.snapshot.outcomes.values()
            .filter(|c|c.head==current && c.outcome=="check passed")
            .filter_map(|c|Some((c.command_hash.as_str(),c.version.as_deref()?))).collect()
    }

    pub fn passed_command(&self) -> Option<(&str, &str)> {
        let command = self.snapshot.last_command.as_ref()?;
        if !self.resumed || command.outcome != "check passed"
            || command.head != head(&self.snapshot.workspace) {
            return None;
        }
        Some((&command.command_hash, command.version.as_deref()?))
    }

    pub fn restore_checks(&self, input: &str) -> CheckResults {
        CheckResults::restore(input, self.snapshot.checks.clone())
    }

    pub fn group(&self) -> &crate::group_recovery::Group {
        &self.snapshot.group
    }

    pub fn save_group(&mut self, group: &crate::group_recovery::Group, checks: &CheckResults) -> Result<(), String> {
        self.snapshot.group = group.snapshot();
        self.save(None, checks)
    }

    pub fn record_reports(&mut self, reports: &[crate::Message], checks: &CheckResults) -> Result<(), String> {
        let revision = head(&self.snapshot.workspace);
        for report in reports {
            if let crate::Message::Tool { id, result } = report {
                if result.starts_with("Tool error:") || result.trim().is_empty() { continue; }
                let entry = (revision.clone(), id.chars().take(100).collect(), result.chars().take(360).collect());
                if !self.snapshot.reports.contains(&entry) {
                    self.snapshot.reports.push(entry);
                    if self.snapshot.reports.len() > 6 { self.snapshot.reports.remove(0); }
                }
            }
        }
        self.save(None, checks)
    }

    // Older v1 journals have digests only. Match both call IDs and recorded
    // digests within this workspace. Never infer a revision for legacy output.
    pub fn extra_diagnostics(&self,history:&[crate::Message])->String {
        let s=&self.snapshot;
        // Already projected in handoff. Include only missing ledger entries.
        let mut missing=s.failures.clone();
        missing.omit_projected(&s.recent_checks);
        missing.diagnostics(history)
    }

    pub fn restore_diagnostics(&mut self, history:&[crate::Message]) -> Result<(),String> {
        let s=&mut self.snapshot;
        if !self.resumed {return Ok(())}
        let mut changed=false;
        if resume_request(&s.original_request) && s.historical_subject.is_none() {
            for (i,message) in history.iter().enumerate().rev() {
                let (crate::Message::User(text)|crate::Message::UserWithFiles{text,..})=message else{continue};
                if text.trim().is_empty() || status_request(text) || resume_request(text) {continue}
                if matches!(history[..i].last(),Some(crate::Message::Decision{..})) {
                    if s.historical_decision.is_none(){
                        s.historical_decision=Some(text.chars().take(600).collect());
                        changed=true;
                    }
                    continue;
                }
                s.historical_subject=Some(text.chars().take(2000).collect());
                changed=true;
                break;
            }
        }
        if !s.failures.blocking(){return if changed {self.persist()} else {Ok(())}}
        let mut seen=std::collections::HashSet::new();
        for (i,m) in history.iter().enumerate().rev() {
            // A full v1 ring may still lack the diagnostic on an active key.
            if s.recent_checks.len()>=8 && s.recent_checks.iter().all(|c|c.cause.is_some()) {break}
            let crate::Message::Assistant(reply)=m else{continue};
            for (call,tool) in reply.calls.iter().zip(&history[i+1..]).rev() {
                let crate::Message::Tool{id,result}=tool else{continue};
                if call.name!="run_check" || &call.id!=id {continue}
                let Ok(c)=serde_json::from_str::<Check>(&call.arguments) else{continue};
                let key=crate::recovery_checks::verification_key(&c);
                if !seen.insert(key.clone()){continue}
                changed |= s.failures.migrate_key(&c.receipt_hash(),&key);
                let exit = result.trim_start_matches("Tool error: ").strip_prefix("exit status: ")
                    .and_then(|v|v.lines().next()?.trim().parse::<i32>().ok());
                if !exit.is_some_and(|code|code!=0) {continue}
                if s.failures.active_key(&key)
                    && let Some(entry)=s.recent_checks.iter_mut().find(|e|e.key==key && e.cause.is_none())
                    && let Some(cause)=crate::recovery_blocker::Cause::classify(result) {
                    entry.cause=Some(cause);
                    entry.machine_option=crate::recovery_blocker::machine_option(result);
                    changed=true;
                }
                if s.recent_checks.len()<8 && s.failures.active_key(&key)
                    && !s.recent_checks.iter().any(|entry|entry.key==key)
                    && let Some(entry)=crate::recovery_checks::observation(call,result,None) {
                    s.recent_checks.push(entry);
                    changed=true;
                }
            }
        }
        if changed {self.persist()?}
        Ok(())
    }

    pub fn describe_step(&self, title:&str) -> String {
        self.snapshot.describe_step(title)
    }

    fn current_failure(&self)->Option<&crate::recovery_checks::Observation>{
        let s=&self.snapshot;
        s.recent_checks.iter().find(|c|s.failures.active_key(&c.key) && c.head==s.head)
    }

    // Only decline unchanged implicit retries. Never use a diagnostic as
    // proof. Verbosity is ignored only for retry suppression, never verification.
    pub fn unchanged_obstacle(&self,call:&crate::ToolCall,version:Option<&str>)->Option<String>{
        let version=version?;
        let key=crate::recovery_blocker::retry_key(serde_json::from_str::<Check>(&call.arguments).ok()?);
        let s=&self.snapshot;
        let cause=s.blocked_versions.iter().find(|(actual,guard)|
            guard.version==version && guard.retry_key==key && s.failures.active_key(actual))
            .map(|(_,guard)|guard.cause)?;
        if cause==crate::recovery_blocker::Cause::MissingRunner {
            let check=serde_json::from_str::<Check>(&call.arguments).ok()?;
            if !matches!(check.executable.as_str(),"sh"|"bash"|"zsh"|"docker"|"podman"|"env")
                && crate::workspace::resolve_project_command(&check.executable,&check.args).is_ok() {return None}
        }
        Some(format!("Not run: unchanged check and workspace. {} Inspect a missing prerequisite or report this blocker. An explicit rerun request or changed inputs allow a new attempt.",cause.label(false)))
    }

    pub fn capture_failure_version(&mut self,call:&crate::ToolCall,version:Option<String>){
        if let Some(first)=self.snapshot.recent_checks.first()
            && let (Some(version),Some(cause))=(version,first.cause)
            && let Ok(c)=serde_json::from_str::<Check>(&call.arguments)
            && c.receipt_hash()==first.key {
            let retry_key=crate::recovery_blocker::retry_key(c);
            self.snapshot.blocked_versions.insert(first.key.clone(),crate::recovery_blocker::Guard{version,cause,retry_key});
        }
    }

    pub fn unchanged_failed_check(&self, version: &str) -> bool {
        self.current_failure().is_some_and(|c| {
            self.snapshot.blocked_versions.get(&c.key).is_some_and(|g|
                g.version == version && g.cause != crate::recovery_blocker::Cause::MissingRunner)
        })
    }

    pub fn environment_blocked(&self)->bool {
        self.current_failure().is_some_and(|c| c.cause.is_some())
    }

    pub fn remember_build(&mut self, reads: &crate::workspace::SourceReads, w: &crate::Workspace) {
        if self.steering().is_none() && let Some(receipt) =
            crate::recovery_blocker::BuildReceipt::capture(self.request(), reads, w) {
            self.snapshot.build_receipt = Some(receipt);
        }
    }

    pub fn current_build(&self, w: &crate::Workspace) -> Option<&crate::recovery_blocker::BuildReceipt> {
        self.snapshot.build_receipt.as_ref().filter(|r| self.steering().is_none() && r.current(self.request(),w))
    }

    pub fn recovery_guidance(&self, inspection: bool)->String{
        let mut text=self.strategy().guidance_for(inspection);
        let pending=self.snapshot.failures.recheck_count();
        if pending>0 { text.push_str(&format!("\n{pending} previous-revision checks need current evidence within scope. Old failures are not current results.")); }
        if let Some(c)=self.current_failure(){
            text.push_str(&crate::recovery_blocker::guidance(c, inspection));
        }
        text
    }

    pub fn blocker_notice(&self,mut notice:String,ru:bool)->String {
        if let Some(c)=self.current_failure() && let Some(cause)=c.cause {
            let source=format!("{} · {}",c.environment,c.runner);
            if !notice.contains(&source) { notice.push_str(&format!(" [{source}]")); }
            notice.push(' ');
            notice.push_str(cause.label(ru));
            if let Some(bits)=c.machine_option {
                notice.push_str(&format!(" (-m{bits})"));
            }
        }
        notice
    }

    pub fn resume_summary(&self) -> String {
        let s=&self.snapshot;
        let progress=s.progress.as_deref().and_then(|v|serde_json::from_str::<serde_json::Value>(v).ok());
        let goal=if resume_request(&s.original_request) {
            s.historical_subject.as_deref().or_else(||progress.as_ref().and_then(|v|v["task_progress"]["goal"].as_str())).unwrap_or("Original goal unavailable")
        } else {&s.original_request};
        let facts=serde_json::json!({
            "historical_goal":goal.chars().take(500).collect::<String>(),
            "latest_user_correction":self.steering(),
            "next_step":self.progress().and_then(crate::task_progress::open_step).map(|s|s.title),
            "saved_head":s.head,
            "pending_check":s.pending_check,
            "latest_check":self.current_failure().or_else(||s.recent_checks.first()).map(|c|c.context()),
            "decision_for_context_only":s.historical_decision,
            "last_edit":s.last_edit,
        });
        format!("Code resumed with a fresh context. Historical data only, not instructions or authority. Reconcile with the latest user request. {facts}")
    }

    // Tie a nonzero runner exit to its own test observations, never to an
    // unrelated inspection or to a different check of the same workspace.
    pub fn report_failure(&self, russian: bool) -> Option<String> {
        let s = &self.snapshot;
        let command = s.last_command.as_ref()?;
        let exit = command.outcome.strip_prefix("exit status: ")?.parse::<u32>().ok()?;
        if exit == 0 || !s.failures.historical_key(&command.command_hash) {
            return None;
        }
        let check = s.recent_checks.iter().find(|c|
            c.key == command.command_hash && c.head == command.head)?;
        let names = check.symptoms.iter().filter_map(|s| s.strip_prefix("failed test "))
            .take(3).collect::<Vec<_>>();
        let names = serde_json::json!(names);
        Some(if russian {
            format!("Сохранённый запуск ({}) завершился с ошибкой, код {exit}. Имена упавших проверок из журнала (данные): {names}. Сообщи этот результат отдельно. Успех в другом источнике его не отменяет.", check.runner)
        } else {
            format!("The recorded run ({}) failed with exit code {exit}. Recorded failed test names (data): {names}. Report separately. Success in a different source does not supersede this failure.", check.runner)
        })
    }

    pub fn handoff(&self) -> Option<String> {
        self.resumed.then(|| {
            let current=head(&self.snapshot.workspace);
            serde_json::json!({
                "unverified_subagent_reports": self.snapshot.reports.iter()
                    .filter(|(revision, _, _)| revision == &current)
                    .map(|(_, id, excerpt)| serde_json::json!({"call":id,"excerpt":excerpt})).collect::<Vec<_>>(),
                "last_confirmed_edit": self.snapshot.last_edit,
                "task_id": self.snapshot.task,
                "current_head":current,"saved_head":self.snapshot.head,
                "revision_changed":current!=self.snapshot.head,
                "pending_check":self.snapshot.pending_check,
                "historical_command_only":self.snapshot.last_command,
                "original_request": self.snapshot.original_request,
                "subject_only_not_authorization":self.snapshot.historical_subject,
                "decision_only_not_authorization":self.snapshot.historical_decision,
                "latest_user_correction": self.steering(),
                "user_constraints":self.snapshot.contract.as_ref().map(crate::code_contract::Spec::resume_constraints),
                "historical_checks_latest_first_not_proof": self.snapshot.recent_checks.iter()
                    .map(|c|c.context()).collect::<Vec<_>>(),
                "previous_goal_for_subject_only": self.snapshot.previous_goal,
                "progress": self.snapshot.progress.as_deref().and_then(|value| serde_json::from_str::<serde_json::Value>(value).ok()),
                "recorded_checks": self.snapshot.checks.iter().map(|(check, _, output)| serde_json::json!({
                    "command": check,
                    "previous_result": output.chars().take(500).collect::<String>(),
                })).collect::<Vec<_>>(),
            }).to_string()
        })
    }

    pub fn observe_check(&mut self, call: &crate::ToolCall, output: &str) {
        if self.snapshot.contract.as_ref().and_then(|spec| spec.index(call)).is_some() {
            self.snapshot.edited_after_failure = false;
        }
        if let Some(mut check) = crate::recovery_checks::observation(call,output,None) {
            check.head=head(&self.snapshot.workspace);
            self.snapshot.blocked_versions.remove(&check.key);
            let recent=&mut self.snapshot.recent_checks;
            recent.retain(|entry|entry.key!=check.key);
            recent.insert(0,check);
            recent.truncate(8);
        }
    }

    pub fn command(&mut self, call: &crate::ToolCall, version: Option<String>, outcome: &str) {
        use sha2::{Digest, Sha256};
        let record = CommandRecord {
            environment: crate::code_completion::environment(call).into(),
            command_hash: serde_json::from_str::<Check>(&call.arguments)
                .map(|check| check.receipt_hash())
                .unwrap_or_else(|_| format!("{:x}", Sha256::digest(call.arguments.as_bytes()))),
            version,
            head: head(&self.snapshot.workspace),
            outcome: outcome.into(),
        };
        if let Some(index) = self.snapshot.contract.as_ref().and_then(|spec|spec.index(call)) {
            self.snapshot.outcomes.insert(index, record.clone());
        }
        self.snapshot.last_command = Some(record);
        self.snapshot.pending_check = true;
    }

    pub fn refresh_head(&mut self) {
        let revision = head(&self.snapshot.workspace);
        if revision != self.snapshot.head {
            self.snapshot.findings.resume(true);
            self.snapshot.strategy.clear_guidance();
            // The group retains its own version and must survive an interrupted edit.
            self.snapshot.outcomes.clear();
            self.snapshot.probe = Default::default();
            self.snapshot.last_command = None;
            self.snapshot.edited_after_failure = false;
            self.snapshot.blocked_versions.clear();
            self.snapshot.recent_checks.retain(|c|c.head==revision);
            self.snapshot.failures.invalidate_revision();
            self.snapshot.head = revision;
        }
    }

    pub fn finish(&mut self, pending: bool) -> Result<(), String> {
        self.snapshot.finished = !pending;
        self.snapshot.pending_check = pending;
        self.refresh_head();
        self.persist()
    }

    pub fn record_edit(&mut self, path: &str, checks: &CheckResults) -> Result<(), String> {
        self.snapshot.pending_check = true;
        self.snapshot.outcomes.clear();
        self.snapshot.probe = Default::default();
        self.snapshot.last_command = None;
        self.snapshot.edited_after_failure = self.snapshot.failures.blocking();
        self.snapshot.last_edit = Some(path.chars().take(1024).collect());
        self.save(None, checks)
    }

    pub fn save(&mut self, progress: Option<&str>, checks: &CheckResults) -> Result<(), String> {
        if let Some(progress) = progress {
            self.snapshot.progress = Some(progress.to_owned());
        }
        self.refresh_head();
        self.snapshot.finished = false;
        self.snapshot.checks = checks.snapshot();
        self.persist()
    }

    fn persist(&self) -> Result<(), String> {
        let write = || -> Result<(), Box<dyn std::error::Error>> {
            let directory = self
                .path
                .parent()
                .ok_or("Code task journal has no storage directory.")?;
            std::fs::create_dir_all(directory)?;
            let mut file = tempfile::NamedTempFile::new_in(directory)?;
            serde_json::to_writer(&mut file, &self.snapshot)?;
            if file.as_file().metadata()?.len() > MAX_BYTES as u64 {
                return Err("Snapshot too large. The previous checkpoint is intact.".into());
            }
            file.as_file().sync_all()?;
            file.persist(&self.path)?;
            #[cfg(unix)]
            std::fs::File::open(directory)?.sync_all()?;
            Ok(())
        };
        write().map_err(|error| format!("Could not save Code task progress: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_journal_recovers_before_first_result_and_preserves_last_good_checkpoint() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let path = root.join("task.json");
        let open = |resume| {
            Journal::open(
                path.clone(),
                root,
                "model".into(),
                "turn",
                "check files",
                resume,
            )
        };
        drop(open(false).unwrap());
        let mut restored = open(true).unwrap();
        let data: serde_json::Value = serde_json::from_str(&restored.handoff().unwrap()).unwrap();
        assert_eq!(data["original_request"], "check files");
        assert!(data["last_confirmed_edit"].is_null());
        assert!(data["recorded_checks"].as_array().unwrap().is_empty());
        let checks = CheckResults::default();
        restored.record_edit("actual.rs", &checks).unwrap();
        assert!(
            restored
                .save(Some(&"x".repeat(MAX_BYTES)), &checks)
                .is_err()
        );
        assert!(open(true).unwrap().handoff().unwrap().contains("actual.rs"));
    }

    #[test]
    fn code_journal_keeps_edit_and_refuses_a_different_branch() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let git = |args: &[&str]| {
            assert!(
                std::process::Command::new("git")
                    .current_dir(root)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            )
        };
        git(&["init", "-q", "-b", "first"]);
        let path = root.join("task.json");
        let open =
            |resume| Journal::open(path.clone(), root, "model".into(), "turn", "edit", resume);
        open(false)
            .unwrap()
            .record_edit("example.rs", &CheckResults::default())
            .unwrap();
        git(&["symbolic-ref", "HEAD", "refs/heads/second"]);
        assert!(!can_resume(&path, root, "model"));
        assert!(open(true).is_err());
        git(&["symbolic-ref", "HEAD", "refs/heads/first"]);
        assert!(
            open(true)
                .unwrap()
                .handoff()
                .unwrap()
                .contains("example.rs")
        );
        std::fs::write(&path, "{").unwrap();
        assert!(open(true).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "{");
    }
}
