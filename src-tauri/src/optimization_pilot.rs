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
    halo: HaloSummary,
    gepa: GepaComparison,
}

#[derive(Deserialize, Serialize)]
struct HaloSummary {
    synthetic_traces: usize,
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

#[tauri::command]
pub(crate) async fn run_optimization_pilot(app: AppHandle) -> Result<PilotReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _running = RUN
            .try_lock()
            .map_err(|_| "A GEPA / HALO run is already in progress.")?;
        let root = directory(&app)?;
        let runtime = app
            .path()
            .home_dir()
            .map_err(|e| e.to_string())?
            .join("Library/Application Support/AnnaCode Optimization Pilot");
        let python = runtime.join("gepa-venv/bin/python");
        let driver = runtime.join("desktop_run.py");
        if !python.is_file() || !driver.is_file() {
            return Err(
                "The experimental GEPA / HALO runtime has not been installed on this Mac.".into(),
            );
        }
        let key = crate::providers::optimization_key()?;
        let runs = root.join("runs");
        fs::create_dir_all(&runs).map_err(|e| e.to_string())?;
        let run = tempfile::Builder::new()
            .prefix("run-")
            .tempdir_in(&runs)
            .map_err(|e| e.to_string())?
            .keep();
        let log = fs::File::create(run.join("runner.log")).map_err(|e| e.to_string())?;
        let status = Command::new(python)
            .arg(driver)
            .arg(&run)
            .current_dir(&run)
            .env("ANNACODE_EVAL_OPENROUTER_KEY", key)
            .stdout(Stdio::null())
            .stderr(log)
            .status()
            .map_err(|e| format!("Could not start GEPA / HALO: {e}"))?;
        if !status.success() {
            return Err(format!(
                "GEPA / HALO could not finish. Logs are available in {}.",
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
    let comparison = report.gepa;
    if comparison.candidate_policy.trim().is_empty()
        || comparison.candidate_policy.len() > 8192
        || comparison.cases.is_empty()
        || comparison
            .cases
            .iter()
            .any(|case| case.candidate.as_ref() != Some(&case.expected))
    {
        return Err(
            "The candidate must pass all holdout scenarios before it can be applied.".into(),
        );
    }
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let workspace = store
        .sessions
        .get(&session_id)
        .filter(|session| !session.archived)
        .and_then(|session| session.workspace.clone())
        .ok_or("Send a message in a Code workspace before applying the candidate to this chat.")?;
    let approved = ApprovedPolicy {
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
