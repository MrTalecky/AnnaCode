//! The GUI owns sessions.json. A detached process writes only its turn's journal and receipt.
use super::*;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Job {
    pub(super) id: String,
    prompt: String,
    pub applied: bool,
}

#[derive(Deserialize, Serialize)]
struct Request {
    session: String,
    connection: providers::Connection,
    turn: DesktopTurnInput,
    skill: Option<String>,
}

#[derive(Default, Deserialize, Serialize)]
struct Receipt {
    #[serde(default)]
    paused: bool,
    error: Option<String>,
    history: Vec<Message>,
    inputs: Vec<(usize, String)>,
    checkpoint: Option<ContextCheckpoint>,
    history_start: usize,
    provider: Option<(String, String)>,
    usage: Vec<usage::TurnUsage>,
}

#[derive(Serialize)]
pub(super) struct Update {
    session: String,
    id: String,
    prompt: String,
    events: Vec<Value>,
    done: bool,
    paused: bool,
    error: Option<String>,
    answer: Option<String>,
    question: Option<Decision>,
}

fn directory(state: &AppState, session: &str) -> PathBuf {
    state.path.with_file_name("background-turns").join(session)
}

pub(super) fn save(path: &Path, data: &impl Serialize) -> Result<(), String> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or("Missing job directory")?)
        .map_err(err)?;
    serde_json::to_writer(&mut file, data).map_err(err)?;
    file.as_file().sync_all().map_err(err)?;
    file.persist(path).map_err(err)?;
    Ok(())
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(super) fn launch(
    state: &AppState,
    session_id: String,
    connection: providers::Connection,
    turn: DesktopTurnInput,
    skill: Option<String>,
) -> Result<bool, String> {
    if !valid_task_id(&session_id)
        || !valid_task_id(&turn.task.id)
        || turn.incognito
        || connection.chat_only
        || turn.decision.is_some()
        || turn.selected_agent.is_some()
        || turn.review_workspace.is_some()
    {
        return Err("Choose a regular tool-enabled session for background work.".into());
    }
    let mut store = state.store.lock().expect("session state");
    if store.deleted.contains(&session_id) {
        return Err("Conversation was deleted.".into());
    }
    if let Some(s) = store.sessions.get(&session_id) {
        s.ensure_unarchived()?;
        if s.delivered_jobs.contains(&turn.task.id) {
            return Ok(false);
        }
        if s.background_job
            .as_ref()
            .is_some_and(|job| job.id == turn.task.id)
        {
            return Ok(true);
        }
        if s.working_path().is_some_and(|path| state.project_processes.busy_elsewhere("", path)) {
            return Err("Stop project commands in this workspace before starting a background task.".into());
        }
        if s.active.is_some()
            || s.background_job.is_some()
            || Message::pending_decision(&s.history).is_some()
            || s.working_path()
                .is_some_and(|p| workspace_busy(&store.sessions, p))
        {
            return Err("Finish the current turn or answer its question first.".into());
        }
    }
    let job = Job {
        id: turn.task.id.clone(),
        prompt: turn.task.prompt.clone(),
        applied: false,
    };
    let root = directory(state, &session_id);
    fs::create_dir_all(&root).map_err(err)?;
    let dir = root.join(&job.id);
    fs::create_dir(&dir).map_err(err)?;
    let result = (|| {
        let lease = File::create(dir.join("lease")).map_err(err)?;
        lease.lock().map_err(err)?;
        save(
            &dir.join("request"),
            &Request {
                session: session_id.clone(),
                connection,
                turn,
                skill,
            },
        )?;
        let session = store.sessions.entry(session_id.clone()).or_default();
        session.background_job = Some(job.clone());
        session.active = Some(CancellationToken::new());
        state.save(&store)?;
        spawn_supervisor(&state.path, &dir, lease)?;
        Ok(())
    })();
    if result.is_err() {
        if let Some(s) = store.sessions.get_mut(&session_id) {
            s.background_job = None;
            s.active = None;
        }
        state.save(&store)?;
        let _ = fs::remove_dir_all(dir);
    }
    result.map(|()| true)
}

fn spawn_supervisor(store_path: &Path, dir: &Path, lease: File) -> Result<(), String> {
    let mut command = Command::new(std::env::current_exe().map_err(err)?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .arg("--background-supervisor")
        .arg(store_path)
        .arg(dir)
        .stdin(Stdio::from(lease))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn allow_restart(dir: &Path) -> Result<bool, String> {
    if !dir.join("request").is_file()
        || dir.join("cancel").exists()
        || dir.join("unreplayable").exists()
    {
        return Ok(false);
    }
    let count: u32 = match fs::read_to_string(dir.join("restarts")) {
        Ok(value) => value.parse().map_err(err)?,
        Err(e) if e.kind() == ErrorKind::NotFound => 0,
        Err(e) => return Err(err(e)),
    };
    if count >= 3 {
        return Ok(false);
    }
    save(&dir.join("restarts"), &(count + 1))?;
    Ok(true)
}

pub(super) fn supervise() -> Result<(), String> {
    let mut args = std::env::args_os().skip(2);
    let store = args.next().ok_or("Missing session store")?;
    let dir = PathBuf::from(args.next().ok_or("Missing job directory")?);
    loop {
        // Both processes inherit the lease. If the supervisor alone dies, the
        // desktop cannot start a second worker while the original is alive.
        let status = Command::new(std::env::current_exe().map_err(err)?)
            .arg("--background-worker")
            .arg(&store)
            .arg(&dir)
            .status()
            .map_err(err)?;
        if status.success() || dir.join("receipt").exists() || !dir.exists() {
            return Ok(());
        }
        if !allow_restart(&dir)? {
            let failure = Receipt { error: Some("Background work was interrupted. Inspect the last operation before continuing.".into()), ..Default::default() };
            return save(&dir.join("receipt"), &failure);
        }
    }
}

pub(super) fn worker_main() -> i32 {
    let mut args = std::env::args_os().skip(2);
    let (Some(store), Some(dir)) = (args.next(), args.next()) else {
        return 2;
    };
    let dir = PathBuf::from(dir);
    let receipt =
        tauri::async_runtime::block_on(work(PathBuf::from(store), &dir)).unwrap_or_else(|error| {
            Receipt {
                error: Some(error),
                ..Default::default()
            }
        });
    if save(&dir.join("receipt"), &receipt).is_ok() {
        0
    } else {
        1
    }
}

async fn work(path: PathBuf, dir: &Path) -> Result<Receipt, String> {
    let request: Request =
        serde_json::from_reader(File::open(dir.join("request")).map_err(err)?).map_err(err)?;
    let mut state = AppState::load(path).map_err(err)?;
    state.worker = true;
    let session = request.session;
    let old_usage = {
        let store = state.store.get_mut().expect("session state");
        let s = store
            .sessions
            .get_mut(&session)
            .ok_or("Background session was removed.")?;
        if s.background_job
            .as_ref()
            .is_none_or(|j| j.id != request.turn.task.id || j.applied)
        {
            return Err("Background job is no longer current.".into());
        }
        s.active = None;
        s.usage.len()
    };
    state.recovery_directory = Some(dir.into());
    if let Ok(attempt) = fs::read_to_string(dir.join("restarts")) {
        let events = dir.join("events");
        if events.is_file() {
            fs::rename(&events, dir.join(format!("events-before-restart-{attempt}"))).map_err(err)?;
        }
    }
    let journal = Mutex::new(
        tempfile::NamedTempFile::new_in(dir)
            .map_err(err)?
            .persist(dir.join("events"))
            .map_err(err)?,
    );
    let started = std::time::Instant::now();
    let auditing = request.turn.code_audit;
    let events = Channel::new(move |body| {
        if let tauri::ipc::InvokeResponseBody::Json(data) = body {
            let mut event: Value = serde_json::from_str(&data)?;
            let kind = event["type"].as_str().unwrap_or_default();
            if matches!(
                kind,
                "task_started"
                    | "user_message"
                    | "artifact_available"
                    | "chat_artifact_available"
                    | "chat_card"
                    | "progress"
                    | "model_progress"
                    | "model_budget"
                    | "budget_paused"
                    | "subagent_started" | "subagent_finished" | "subagent_review_ready" | "subagent_activity"
                    | "tool_finished"
                    | "turn_usage"
                    | "code_audit_started"
                    | "code_audit_finished"
            ) || (auditing && (kind == "artifact_checked"
                || (kind == "tool_started" && matches!(event["name"].as_str(), Some("run_check" | "read_skill"))))) {
                if kind.starts_with("subagent_") {
                    // Keep the worker journal free of nested raw tool inputs and outputs.
                    if kind == "subagent_activity" {
                        match event["event"]["type"].as_str() {
                            Some("tool_started") => event["event"]["input"] = Value::String(String::new()),
                            Some("tool_finished") => event["event"]["result"] = Value::String(String::new()),
                            Some("model_requested" | "usage") => (),
                            _ => return Ok(()),
                        }
                    }
                    event["elapsed_ms"] = Value::from(started.elapsed().as_millis() as u64);
                } else if kind == "tool_finished" {
                    if let Some(fields) = event.as_object_mut() {
                        let audit_exit = auditing && fields.get("name").and_then(Value::as_str) == Some("run_check")
                            && fields.get("result").and_then(Value::as_str)
                                .is_some_and(|text| text.starts_with("Tool error: exit status: "));
                        fields.remove("result");
                        if audit_exit {
                            fields.insert("result".into(), Value::String("Tool error: exit status: 1".into()));
                        }
                    }
                }
                let mut out = journal.lock().expect("event journal");
                serde_json::to_writer(&mut *out, &event)?;
                out.write_all(b"\n")?;
            }
        }
        Ok(())
    });
    let run = execute_turn(
        None,
        &state,
        session.clone(),
        request.connection,
        request.turn,
        request.skill,
        events,
    );
    tokio::pin!(run);
    let outcome = loop {
        tokio::select! {
            result = &mut run => break result?,
            _ = tokio::time::sleep(Duration::from_millis(250)) => {
                let active = state.store.lock().expect("session state").sessions[&session].steering.clone();
                if let Some(turn) = active {
                    for (id, token) in turn.agents.lock().expect("subagents").iter() {
                        if dir.join(format!("stop-{id}")).exists() { token.cancel(); }
                    }
                }
                if dir.join("cancel").exists() {
                    if let Some(cancel) = state.store.lock().expect("session state").sessions[&session].active.as_ref() {
                        cancel.cancel();
                    }
                }
            }
        }
    };
    let mut store = state.store.lock().expect("session state");
    let mut s = store
        .sessions
        .remove(&session)
        .ok_or("Missing worker session.")?;
    Ok(Receipt {
        paused: matches!(&outcome, TurnCompletion::Saved { paused: true, .. }),
        error: match outcome {
            TurnCompletion::Failed { error } => Some(error),
            _ => None,
        },
        history: s.history,
        inputs: s.user_message_ids,
        checkpoint: s.context_checkpoint,
        history_start: s.project_history_start,
        provider: s.provider,
        usage: s.usage.split_off(old_usage),
    })
}

fn finished(store_path: &Path, dir: &Path) -> Result<Option<Receipt>, String> {
    let receipt = || -> Result<Receipt, String> {
        serde_json::from_reader(File::open(dir.join("receipt")).map_err(err)?).map_err(err)
    };
    if dir.join("receipt").exists() {
        return receipt().map(Some);
    }
    let lease = File::open(dir.join("lease")).map_err(err)?;
    match lease.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(err(e)),
        Ok(()) if dir.join("receipt").exists() => receipt().map(Some),
        Ok(()) => {
            if allow_restart(dir)? {
                spawn_supervisor(store_path, dir, lease)?;
                return Ok(None);
            }
            let failure = Receipt {
                error: Some("Background worker stopped before saving a result.".into()),
                ..Default::default()
            };
            save(&dir.join("receipt"), &failure)?;
            Ok(Some(failure))
        }
    }
}

fn events(dir: &Path) -> Result<Vec<Value>, String> {
    let file = match File::open(dir.join("events")) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(err(error)),
    };
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    let mut events = Vec::new();
    while reader.read_line(&mut line).map_err(err)? > 0 {
        if !line.ends_with('\n') {
            break;
        }
        events.push(serde_json::from_str(&line).map_err(err)?);
        line.clear();
    }
    Ok(events)
}

#[tauri::command]
pub(super) fn background_updates(state: State<'_, AppState>) -> Result<Vec<Update>, String> {
    collect(&state)
}

fn collect(state: &AppState) -> Result<Vec<Update>, String> {
    let mut store = state.store.lock().expect("session state");
    let jobs: Vec<_> = store
        .sessions
        .iter()
        .filter_map(|(id, s)| Some((id.clone(), s.background_job.clone()?)))
        .collect();
    let mut updates = Vec::new();
    for (id, job) in jobs {
        let dir = directory(state, &id).join(&job.id);
        let receipt = finished(&state.path, &dir)?;
        let mut update = Update {
            session: id.clone(),
            id: job.id.clone(),
            prompt: job.prompt,
            events: events(&dir)?,
            done: receipt.is_some(),
            paused: receipt.as_ref().is_some_and(|receipt| receipt.paused),
            error: None,
            answer: None,
            question: None,
        };
        if let Some(mut receipt) = receipt {
            update.error = receipt.error.clone();
            if receipt.error.is_none() {
                update.question = Message::pending_decision(&receipt.history).cloned();
                if let Some(Message::Assistant(reply)) = receipt.history.last() {
                    if !reply.text.is_empty() {
                        update.answer = Some(reply.text.clone());
                    }
                }
            }
            if !job.applied {
                let s = store.sessions.get_mut(&id).unwrap();
                let old = s.active.take();
                let usage_len = s.usage.len();
                s.usage.append(&mut receipt.usage);
                let swap = |s: &mut Session, receipt: &mut Receipt| {
                    if receipt.error.is_none() {
                        std::mem::swap(&mut s.history, &mut receipt.history);
                        std::mem::swap(&mut s.user_message_ids, &mut receipt.inputs);
                        std::mem::swap(&mut s.context_checkpoint, &mut receipt.checkpoint);
                        std::mem::swap(&mut s.project_history_start, &mut receipt.history_start);
                        std::mem::swap(&mut s.provider, &mut receipt.provider);
                    }
                };
                swap(s, &mut receipt);
                s.background_job.as_mut().unwrap().applied = true;
                if let Err(e) = state.save(&store) {
                    let s = store.sessions.get_mut(&id).unwrap();
                    s.active = old;
                    s.usage.truncate(usage_len);
                    swap(s, &mut receipt);
                    s.background_job.as_mut().unwrap().applied = false;
                    return Err(e);
                }
            }
            if update.question.as_ref().map(|q| &q.id)
                != Message::pending_decision(&store.sessions[&id].history).map(|q| &q.id)
            {
                update.question = None;
            }
        }
        updates.push(update);
    }
    Ok(updates)
}

#[tauri::command]
pub(super) fn ack_background(
    state: State<'_, AppState>,
    session_id: String,
    turn_id: String,
) -> Result<(), String> {
    let mut store = state.store.lock().expect("session state");
    let Some(s) = store.sessions.get_mut(&session_id) else {
        return Ok(());
    };
    if !s
        .background_job
        .as_ref()
        .is_some_and(|j| j.id == turn_id && j.applied)
    {
        return Ok(());
    }
    let job = s.background_job.take();
    s.delivered_jobs.insert(turn_id.clone());
    if let Err(e) = state.save(&store) {
        let session = store.sessions.get_mut(&session_id).unwrap();
        session.delivered_jobs.remove(&turn_id);
        session.background_job = job;
        return Err(e);
    }
    fs::remove_dir_all(directory(&state, &session_id).join(turn_id)).map_err(err)
}

pub(super) fn stop_agent(state: &AppState, session: &str, job: &str, agent: &str) -> Result<(), String> {
    if agent.is_empty() || agent.len() > 64 || !agent.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err("Invalid agent ID.".into());
    }
    File::create_new(directory(state, session).join(job).join(format!("stop-{agent}"))).map(|_| ()).map_err(err)
}

pub(super) fn cancel(state: &AppState, id: &str) {
    let store = state.store.lock().expect("session state");
    if let Some(session) = store.sessions.get(id) {
        request_stop(state, id, session);
    }
}

pub(super) fn request_stop(state: &AppState, id: &str, session: &Session) {
    if let Some(job) = session.background_job.as_ref().filter(|job| !job.applied) {
        let _ = File::create(directory(state, id).join(&job.id).join("cancel"));
    }
}

pub(super) fn clear(state: &AppState, id: &str) -> Result<(), String> {
    if !valid_task_id(id) {
        return Ok(());
    }
    match fs::remove_dir_all(directory(state, id)) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        result => result.map_err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_worker_reports_interruption_and_partial_event_is_ignored() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        let lease = File::create(dir.join("lease")).unwrap();
        lease.lock().unwrap();
        fs::write(
            dir.join("events"),
            b"{\"type\":\"progress\",\"text\":\"ready\"}\n{\"type\":",
        )
        .unwrap();
        assert!(finished(&dir.join("sessions.json"), dir).unwrap().is_none());
        assert_eq!(events(dir).unwrap().len(), 1);
        drop(lease);
        // Parallel tests can briefly inherit the locked descriptor across
        // fork, before exec closes it. Poll as the desktop does, with a bound.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let receipt = loop {
            if let Some(receipt) = finished(&dir.join("sessions.json"), dir).unwrap() {
                break receipt;
            }
            assert!(std::time::Instant::now() < deadline, "worker lease remained locked");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(receipt.error.is_some());
        assert!(dir.join("receipt").exists());
    }

    #[test]
    fn replay_before_delivery_ack_does_not_replace_later_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sessions.json");
        let state = AppState::load(path.clone()).unwrap();
        let session = "11111111111111111111111111111111";
        let turn = "22222222222222222222222222222222";
        let job = Job {
            id: turn.into(),
            prompt: "prepare".into(),
            applied: false,
        };
        {
            let mut store = state.store.lock().unwrap();
            store
                .sessions
                .entry(session.into())
                .or_default()
                .background_job = Some(job);
            state.save(&store).unwrap();
        }
        let job_dir = directory(&state, session).join(turn);
        fs::create_dir_all(&job_dir).unwrap();
        save(
            &job_dir.join("receipt"),
            &Receipt {
                history: vec![Message::User("prepare".into())],
                inputs: vec![(0, turn.into())],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(collect(&state).unwrap()[0].done);
        {
            let mut store = state.store.lock().unwrap();
            store
                .sessions
                .get_mut(session)
                .unwrap()
                .history
                .push(Message::User("follow-up".into()));
            state.save(&store).unwrap();
        }
        let reopened = AppState::load(path).unwrap();
        assert!(collect(&reopened).unwrap()[0].done);
        let store = reopened.store.lock().unwrap();
        assert_eq!(store.sessions[session].history.len(), 2);
        assert_eq!(store.sessions[session].user_message_ids.len(), 1);
    }
}
