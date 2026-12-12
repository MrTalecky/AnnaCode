use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};

use tauri::{AppHandle, Manager, State};

use crate::{AppState, valid_task_id};

static RUN: Mutex<()> = Mutex::new(());

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize, Serialize)]
pub(crate) struct PilotReport {
    schema_version: u32,
    model: String,
    run_id: Option<String>,
    completed_at: Option<u64>,
    requests: Option<usize>,
    cost_usd: Option<f64>,
    halo: HaloSummary,
    gepa: GepaComparison,
}

#[derive(Deserialize, Serialize)]
struct HaloSummary {
    synthetic_traces: usize,
    chat_events: Option<usize>,
    confirmed_issues: Option<usize>,
    cost_usd: Option<String>,
    analysis: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct GepaComparison {
    seed_policy: String,
    candidate_policy: String,
    cases: Vec<ComparisonCase>,
}

#[derive(Deserialize, Serialize)]
struct ComparisonCase {
    id: String,
    expected: Value,
    baseline: Option<Value>,
    candidate: Option<Value>,
}

fn parse_report(raw: &str) -> Result<PilotReport, String> {
    let report: PilotReport = serde_json::from_str(raw)
        .map_err(|error| format!("Could not read the optimization report: {error}"))?;
    if report.schema_version != 1 {
        return Err("Unsupported optimization report version.".into());
    }
    Ok(report)
}

fn directory(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|path| path.join("optimization"))
        .map_err(|e| e.to_string())
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Invalid optimization storage path.")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temporary.write_all(data).map_err(|e| e.to_string())?;
    temporary.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub(crate) fn optimization_pilot_report(app: AppHandle) -> Result<PilotReport, String> {
    match fs::read_to_string(directory(&app)?.join("latest.json")) {
        Ok(raw) => parse_report(&raw),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            parse_report(include_str!("../../evals/goal-retention/pilot-report.json"))
        }
        Err(error) => Err(error.to_string()),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AuditSignal {
    CheckPassed,
    CheckFailed,
    CheckUnknown,
    FilesEdited,
    ScopeViolation,
    VerificationStale,
    CiUnverified,
    TaskVerified,
    TaskIncomplete,
    TaskFailed,
}

fn archive(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .resource_dir()
        .map(|p| p.join("resources/optimization/runtime.tar.gz"))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn run_optimization_pilot(
    app: AppHandle,
    confirmed: bool,
    events: Vec<AuditSignal>,
) -> Result<PilotReport, String> {
    if !confirmed || events.len() > 40 {
        return Err("Review the data and confirm the paid run first.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _running = RUN.try_lock().map_err(|_| "A GEPA / HALO run is already in progress.")?;
        let root = directory(&app)?;
        let bundle = archive(&app)?;
        if !bundle.is_file() {
            return Err("The optimizer is missing. Install the complete AnnaCode desktop build.".into());
        }
        let key = crate::providers::optimization_key()?;
        let runtime = tempfile::tempdir().map_err(|e| e.to_string())?;
        let unpack = Command::new("/usr/bin/tar").arg("-xzf").arg(bundle).arg("-C").arg(runtime.path())
            .status().map_err(|e| e.to_string())?;
        if !unpack.success() {
            return Err("Could not unpack the bundled optimizer. Check free disk space or reinstall AnnaCode.".into());
        }
        let python = runtime.path().join("python/bin/python3.12");
        let driver = runtime.path().join("desktop_run.py");
        let runs = root.join("runs");
        fs::create_dir_all(&runs).map_err(|e| e.to_string())?;
        let run = tempfile::Builder::new()
            .prefix("run-")
            .tempdir_in(&runs)
            .map_err(|e| e.to_string())?
            .keep();
        let log = fs::File::create(run.join("runner.log")).map_err(|e| e.to_string())?;
        let mut child = Command::new(python).arg("-IB")
            .arg(driver)
            .arg(&run)
            .current_dir(&run)
            .env_clear()
            .env("HOME",runtime.path())
            .env("TMPDIR",runtime.path())
            .env("PATH","/usr/bin:/bin:/usr/sbin:/sbin")
            .env("ANNACODE_EVAL_OPENROUTER_KEY", key)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .map_err(|e| format!("Could not start GEPA / HALO: {e}"))?;
        serde_json::to_writer(child.stdin.take().ok_or("Missing input pipe")?, &events).map_err(|e| e.to_string())?;
        let status = child.wait().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!(
                "Run stopped. Check your OpenRouter key, balance and network before retrying. Requests already sent may be billed. Logs: {}.",
                run.display()
            ));
        }
        let raw = fs::read_to_string(run.join("report.json")).map_err(|e| e.to_string())?;
        let report = parse_report(&raw)?;
        if report.run_id.as_deref() != run.file_name().and_then(|name| name.to_str()) {
            return Err("The optimization report does not match the run.".into());
        }
        write_atomic(&root.join("latest.json"), raw.as_bytes())?;
        Ok(report)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Deserialize, Serialize)]
struct ApprovedPolicy {
    #[serde(default)]
    previous: Vec<String>,
    workspace: PathBuf,
    policy: String,
}

#[tauri::command]
pub(crate) fn apply_optimization_pilot(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    run_id: String,
) -> Result<(), String> {
    if state.worker || !valid_task_id(&session_id) {
        return Err("Open a Code chat with a workspace to apply this instruction.".into());
    }
    let _idle = RUN
        .try_lock()
        .map_err(|_| "Wait for the current GEPA / HALO run to finish.")?;
    let report = optimization_pilot_report(app)?;
    if report.run_id.as_deref() != Some(run_id.as_str()) {
        return Err(
            "This report was replaced. Reopen the panel to review the latest candidate.".into(),
        );
    }
    if !passes_holdout(&report)? {
        return Err("The candidate must match every bundled holdout scenario.".into());
    }
    let comparison = report.gepa;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let workspace = store
        .sessions
        .get(&session_id)
        .filter(|session| !session.archived)
        .and_then(|session| session.workspace.clone())
        .ok_or("Send a message in a Code workspace before applying the candidate to this chat.")?;
    let path = policy_path(&state, &session_id);
    let mut previous = Vec::new();
    if path.exists() {
        let active = read_policy(&path)?;
        if active.workspace == workspace {
            if active.policy == comparison.candidate_policy {
                return Ok(());
            }
            previous = active.previous;
            previous.push(active.policy);
            if previous.len() > 10 {
                previous.remove(0);
            }
        }
    }
    let approved = ApprovedPolicy {
        previous,
        workspace,
        policy: comparison.candidate_policy,
    };
    let bytes = serde_json::to_vec(&approved).map_err(|e| e.to_string())?;
    write_atomic(&policy_path(&state, &session_id), &bytes)
}

fn policy_path(state: &AppState, session_id: &str) -> PathBuf {
    state
        .path
        .with_file_name("optimization-policies")
        .join(format!("{session_id}.json"))
}

pub(crate) fn approved_policy(
    state: &AppState,
    session_id: &str,
    workspace: &Path,
) -> Option<String> {
    if state.worker || !valid_task_id(session_id) {
        return None;
    }
    let bytes = fs::read(policy_path(state, session_id)).ok()?;
    let approved: ApprovedPolicy = serde_json::from_slice(&bytes).ok()?;
    (approved.workspace == workspace).then_some(approved.policy)
}

fn passes_holdout(report: &PilotReport) -> Result<bool, String> {
    let candidate = &report.gepa.candidate_policy;
    let cases = &report.gepa.cases;
    let expected = include_str!("../../evals/goal-retention/cases.jsonl")
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let tests: Vec<_> = expected
        .iter()
        .filter(|case| case["split"] == "holdout")
        .collect();
    Ok(candidate.trim() != report.gepa.seed_policy.trim()
        && !candidate.trim().is_empty()
        && candidate.len() <= 8192
        && !tests.is_empty()
        && tests.len() == cases.len()
        && tests.iter().all(|test| {
            cases.iter().any(|case| {
                case.id == test["id"]
                    && case.expected == test["expected"]
                    && case.candidate.as_ref() == Some(&case.expected)
            })
        }))
}

fn read_policy(path: &Path) -> Result<ApprovedPolicy, String> {
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

pub(crate) fn clear_policy(state: &AppState, id: &str) -> Result<(), String> {
    if !valid_task_id(id) {
        return Ok(());
    }
    match fs::remove_file(policy_path(state, id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[derive(Serialize)]
pub(crate) struct PilotStatus {
    active: Option<String>,
    previous: Option<String>,
    available: bool,
    history: Vec<PilotReport>,
}

#[tauri::command]
pub(crate) fn optimization_status(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
) -> Result<PilotStatus, String> {
    let mut result = PilotStatus {
        active: None,
        previous: None,
        available: archive(&app)?.is_file(),
        history: Vec::new(),
    };
    if valid_task_id(&session_id) && !state.worker {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        let path = policy_path(&state, &session_id);
        if path.exists() {
            let policy = read_policy(&path)?;
            if store
                .sessions
                .get(&session_id)
                .and_then(|s| s.workspace.as_ref())
                == Some(&policy.workspace)
            {
                result.active = Some(policy.policy);
                result.previous = policy.previous.last().cloned();
            }
        }
    }
    let runs = directory(&app)?.join("runs");
    if runs.exists() {
        let mut files = fs::read_dir(runs)
            .map_err(|e| e.to_string())?
            .flatten()
            .filter_map(|entry| {
                let path = entry.path().join("report.json");
                let info = path.metadata().ok()?;
                (info.len() < 1024 * 1024).then_some((info.modified().ok()?, path))
            })
            .collect::<Vec<_>>();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, path) in files.into_iter().take(20) {
            if let Some(report) = fs::read_to_string(&path)
                .ok()
                .and_then(|s| parse_report(&s).ok())
                && report.run_id.as_deref()
                    == path
                        .parent()
                        .and_then(Path::file_name)
                        .and_then(|n| n.to_str())
            {
                result.history.push(report);
            }
        }
    }
    Ok(result)
}

#[tauri::command]
pub(crate) fn revert_optimization(
    state: State<'_, AppState>,
    session_id: String,
    expected: String,
    reset: bool,
) -> Result<(), String> {
    if !valid_task_id(&session_id) || state.worker {
        return Err("Invalid chat.".into());
    }
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let path = policy_path(&state, &session_id);
    let mut active = read_policy(&path)?;
    if store
        .sessions
        .get(&session_id)
        .filter(|s| !s.archived)
        .and_then(|s| s.workspace.as_ref())
        != Some(&active.workspace)
        || active.policy != expected
    {
        return Err("The active instruction changed. Reopen Experiments.".into());
    }
    if reset {
        return clear_policy(&state, &session_id);
    }
    active.policy = active.previous.pop().ok_or("No previous instruction.")?;
    write_atomic(
        &path,
        &serde_json::to_vec(&active).map_err(|e| e.to_string())?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_untrusted_or_missing_cases() {
        let mut report =
            parse_report(include_str!("../../evals/goal-retention/pilot-report.json")).unwrap();
        assert!(passes_holdout(&report).unwrap());
        report.gepa.cases[0].candidate = Some(Value::Null);
        report.gepa.cases[0].expected = Value::Null;
        assert!(!passes_holdout(&report).unwrap());
        report.gepa.cases.clear();
        assert!(!passes_holdout(&report).unwrap());
    }
    #[test]
    fn chat_export_accepts_only_known_categories() {
        assert!(
            serde_json::from_str::<Vec<AuditSignal>>(r#"["check_failed","ci_unverified"]"#).is_ok()
        );
        assert!(serde_json::from_str::<Vec<AuditSignal>>(r#"["/Users/example/code.rs"]"#).is_err());
    }
}
