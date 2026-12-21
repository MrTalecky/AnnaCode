#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod attachments;
mod background;
mod code_audit;
mod project_console;
mod dev_preview;
mod extensions;
mod incognito;
mod library;
mod preview_browser;
mod live_browser;
mod web_artifacts;
mod artifact_app;
mod preview_feedback;
mod preview_scenario;
mod project_context;
mod project_memory;
mod shared_memory;
mod model_profiles;
mod optimization_pilot;
#[cfg(target_os = "macos")]
mod scheduled_wakeup;
mod providers;
#[cfg(test)]
mod protei_queue_audit;
#[cfg(test)]
mod source_recovery_tests;
#[cfg(test)]
mod probe_recovery_tests;
#[cfg(test)]
mod multi_goal_tests;
#[cfg(test)]
mod read_scope_tests;
mod scenario_library;
mod usage;
mod statistics;
mod voice;
#[cfg(target_os = "macos")]
mod updates;
mod workspace_window;
mod side_chat;

use harness_core::{
    ContextCheckpoint, Decision, Event, Extensions, HistoryRequest, HistoryResult, Host, Message,
    Permission, ReviewStore, SteeringInput, TaskMode, TurnHistory, TurnInput, Workspace, WorktreeDiff,
    WorktreeReview,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use tauri::{Manager, State, ipc::Channel};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

#[derive(Default, Deserialize, Serialize)]
struct Session {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    branched_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background_job: Option<background::Job>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    delivered_jobs: BTreeSet<String>,
    workspace: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    worktree: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    branch_origin: Option<(String, String, String)>,
    #[serde(default)]
    archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preview_profile: Option<dev_preview::PreviewProfile>,
    history: Vec<Message>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    usage: Vec<usage::TurnUsage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    user_message_ids: Vec<(usize, String)>,
    #[serde(default, skip_serializing_if = "is_zero")]
    project_history_start: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context_checkpoint: Option<ContextCheckpoint>,
    provider: Option<(String, String)>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pending_mcp_calls: BTreeSet<(String, String)>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    denied_source_targets: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    uncertain_source_writes: HashMap<String, harness_core::SourceWriteState>,
    #[serde(skip)]
    active: Option<CancellationToken>,
    #[serde(skip)]
    steering: Option<ActiveSteering>,
    #[serde(skip)]
    approval: Arc<Approval>,
}

#[derive(Clone)]
struct ActiveSteering {
    agents: Arc<Mutex<HashMap<String, CancellationToken>>>,
    turn_id: String,
    sender: mpsc::Sender<SteeringInput>,
    documents: bool,
    artifact_tools: bool,
    history: Option<Arc<HistoryBridge>>,
}

type HistoryReply = oneshot::Sender<Result<HistoryResult, String>>;

#[derive(Default)]
struct HistoryBridge {
    next_id: AtomicU64,
    pending: Mutex<Option<(u64, HistoryReply)>>,
}

fn is_zero(number: &usize) -> bool {
    *number == 0
}

impl Session {
    fn ensure_resumable(&self) -> Result<(), String> {
        if !self.pending_mcp_calls.is_empty() || !self.uncertain_source_writes.is_empty() {
            return Err("An external operation has an unknown outcome. Check the destination first and send a specific follow-up instead of retrying automatically.".into());
        }
        Ok(())
    }

    fn ensure_unarchived(&self) -> Result<(), String> {
        if self.archived {
            return Err("Restore this archived Code session before continuing work.".into());
        }
        Ok(())
    }

    fn working_path(&self) -> Option<&Path> {
        self.worktree.as_deref().or(self.workspace.as_deref())
    }

    fn project_message_id(&self, index: usize) -> Option<&str> {
        let index = self.project_history_start.checked_add(index)?;
        self.user_message_ids.iter().rev()
            .find_map(|(position, id)| (*position == index).then_some(id.as_str()))
    }

    fn project_history(&self) -> &[Message] {
        self.history
            .get(self.project_history_start..)
            .unwrap_or_default()
    }
}

struct AppState {
    path: PathBuf,
    worker: bool,
    recovery_directory: Option<PathBuf>,
    model_profiles: model_profiles::ModelProfiles,
    store: Mutex<SessionStore>,
    extensions_revision: Mutex<CancellationToken>,
    incognito: incognito::Incognito,
    previews: dev_preview::DevPreviews,
    scenarios: scenario_library::ScenarioLibrary,
    project_processes: harness_core::ProjectProcesses,
    web_artifact_builder: Option<PathBuf>,
}

#[derive(Default, Deserialize, Serialize)]
struct SessionStore {
    sessions: HashMap<String, Session>,
    #[serde(default)]
    projects: BTreeSet<PathBuf>,
    #[serde(default)]
    deleted: BTreeSet<String>,
    #[serde(default)]
    plugins: Vec<extensions::Installation>,
    #[serde(default)]
    project_contexts: HashMap<PathBuf, project_context::ProjectContext>,
    #[serde(skip)]
    memory_jobs: HashMap<PathBuf, project_memory::JobToken>,
    #[serde(skip)]
    memory_errors: HashMap<PathBuf, String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredSessions {
    Current(Box<SessionStore>),
    Legacy(HashMap<String, Session>),
}

impl AppState {
    fn load(path: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let mut store = match std::fs::read(&path) {
            Ok(data) => match serde_json::from_slice(&data)? {
                StoredSessions::Current(store) => *store,
                StoredSessions::Legacy(sessions) => SessionStore {
                    sessions,
                    ..SessionStore::default()
                },
            },
            Err(error) if error.kind() == ErrorKind::NotFound => SessionStore::default(),
            Err(error) => return Err(error.into()),
        };
        for session in store.sessions.values_mut() {
            if session.background_job.as_ref().is_some_and(|job| !job.applied) {
                session.active = Some(CancellationToken::new());
            }
        }
        store.projects.extend(
            store
                .sessions
                .values()
                .filter_map(|session| session.workspace.clone()),
        );
        let directory = path.parent().ok_or("Missing app data directory.")?;
        let scenarios = scenario_library::ScenarioLibrary::new(directory);
        let model_profiles = model_profiles::ModelProfiles::load(directory);
        Ok(Self {
            path,
            model_profiles,
            worker: false,
            recovery_directory: None,
            web_artifact_builder: None,
            store: Mutex::new(store),
            extensions_revision: Mutex::default(),
            incognito: incognito::Incognito::default(),
            previews: dev_preview::DevPreviews::default(),
            scenarios,
            project_processes: harness_core::ProjectProcesses::default(),
        })
    }

    fn save(&self, store: &SessionStore) -> Result<(), String> {
        if self.worker { return Ok(()); }
        self.save_session_store(store, false)
    }

    fn save_session_store(&self, store: &SessionStore, durable: bool) -> Result<(), String> {
        let directory = self
            .path
            .parent()
            .ok_or("Session storage path has no parent.")?;
        std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        let mut file =
            tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
        serde_json::to_writer(&mut file, store).map_err(|error| error.to_string())?;
        if durable {
            file.as_file().sync_all().map_err(|error| error.to_string())?;
        }
        file.persist(&self.path)
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn set_mcp_call_pending(
        &self,
        session_id: &str,
        server: &str,
        tool: &str,
        pending: bool,
    ) -> Result<(), String> {
        let mut store = self.store.lock().expect("session state");
        let session = store
            .sessions
            .get_mut(session_id)
            .ok_or("Session is unavailable.")?;
        let key = (server.to_owned(), tool.to_owned());
        let changed = if pending {
            session.pending_mcp_calls.insert(key.clone())
        } else {
            session.pending_mcp_calls.remove(&key)
        };
        if changed && let Err(error) = self.save(&store) {
            let calls = &mut store
                .sessions
                .get_mut(session_id)
                .expect("existing session")
                .pending_mcp_calls;
            if pending {
                calls.remove(&key);
            } else {
                calls.insert(key);
            }
            return Err(error);
        }
        Ok(())
    }

    fn set_source_access_denied(&self, session_id: &str, target: &str, denied: bool) -> Result<bool, String> {
        let mut store = self.store.lock().expect("session state");
        let session = store.sessions.get_mut(session_id).ok_or("Session is unavailable.")?;
        let changed = if denied {
            session.denied_source_targets.insert(target.into())
        } else {
            session.denied_source_targets.remove(target)
        };
        if changed && let Err(error) = self.save(&store) {
            if !denied {
                store.sessions.get_mut(session_id).unwrap().denied_source_targets.insert(target.into());
            }
            return Err(error);
        }
        Ok(changed)
    }

    fn set_source_write_state(
        &self, session_id: &str, target: &str, status: Option<harness_core::SourceWriteState>,
    ) -> Result<(), String> {
        self.update_source_write(session_id, target, status, false).map(|_| ())
    }

    fn update_source_write(
        &self, session_id: &str, target: &str, status: Option<harness_core::SourceWriteState>,
        before_dispatch: bool,
    ) -> Result<bool, String> {
        if self.worker && before_dispatch {
            return Err("File writes require a chat with a persistent write journal.".into());
        }
        let mut store = self.store.lock().expect("session state");
        let writes = &mut store.sessions.get_mut(session_id).ok_or("Session is unavailable.")?
            .uncertain_source_writes;
        if (before_dispatch && writes.contains_key(target)) || writes.get(target) == status.as_ref() {
            return Ok(false);
        }
        let prior = match status {
            Some(status) => writes.insert(target.into(), status),
            None => writes.remove(target),
        };
        let saved = if before_dispatch { self.save_session_store(&store, true) } else { self.save(&store) };
        if let Err(error) = saved {
            let writes = &mut store.sessions.get_mut(session_id).expect("existing session").uncertain_source_writes;
            if let Some(prior) = prior {
                writes.insert(target.into(), prior);
            } else {
                writes.remove(target);
            }
            return Err(error);
        }
        Ok(true)
    }

    fn code_journal(&self, session_id: &str) -> Option<PathBuf> {
        if self.worker || !valid_task_id(session_id) {
            return None;
        }
        Some(self.path.parent()?.join("code-tasks").join(format!("{session_id}.json")))
    }

    fn reviews(&self, session_id: &str) -> Option<ReviewStore> {
        if !valid_task_id(session_id) {
            return None;
        }
        let directory = self
            .path
            .parent()?
            .join("worktree-reviews")
            .join(session_id);
        Some(ReviewStore::new(directory))
    }

    fn invalidate_extensions(&self, store: &SessionStore) {
        for (id, session) in &store.sessions {
            session.approval.grants.lock().expect("approval grants").clear();
            background::request_stop(self, id, session);
        }
        let revision =
            std::mem::take(&mut *self.extensions_revision.lock().expect("extension state"));
        revision.cancel();
    }
}

#[derive(Default)]
struct Approval {
    next_id: AtomicU64,
    pending: Mutex<Option<(u64, oneshot::Sender<(bool, bool)>)>>,
    grants: Mutex<std::collections::HashSet<(String, String)>>,
}

struct DesktopHost<'a> {
    shared_project: Option<PathBuf>,
    bypass_permissions: bool,
    events: Channel<Event>,
    approval: Arc<Approval>,
    cancel: CancellationToken,
    preview: Option<(&'a dev_preview::DevPreviews, &'a str, &'a Workspace)>,
    scenarios: Option<(&'a scenario_library::ScenarioLibrary, String)>,
    session: Option<(&'a AppState, &'a str)>,
    history: Option<Arc<HistoryBridge>>,
}

impl DesktopHost<'_> {
    // A provider change crosses a data boundary. Do not inherit Bypass,
    // a previous session grant, or an approval for another turn.
    async fn approve_transfer(&self, permission:Permission)->bool {
        if self.cancel.is_cancelled() || self.session.is_some_and(|(state,_)|state.worker) {return false;}
        let id=self.approval.next_id.fetch_add(1,Ordering::Relaxed);
        let (send, receive)=oneshot::channel();
        *self.approval.pending.lock().expect("approval state")=Some((id,send));
        self.emit(Event::ApprovalRequested{id,permission});
        tokio::select! {
            biased;
            _ = self.cancel.cancelled()=>false,
            answer=receive=>matches!(answer,Ok((true,_))),
        }
    }
}

impl Host for DesktopHost<'_> {
    async fn recalled_facts(&self, query: &str) -> String {
        match (self.session, self.shared_project.as_deref()) {
            (Some((state, session)), Some(path)) => shared_memory::lookup(state, session, path, query).await,
            _ => String::new(),
        }
    }

    fn context_usage(&self, estimated: usize, limit: usize) {
        self.emit(Event::ContextUsage { estimated, limit });
    }

    fn system_diagnostics_available(&self) -> bool {
        cfg!(target_os = "macos") && self.session.is_some_and(|(state, _)| !state.worker)
    }

    fn project_process_scope(&self) -> Option<(&harness_core::ProjectProcesses, &str)> {
        let (state, session) = self.session?;
        (!state.worker).then_some((&state.project_processes, session))
    }

    fn save_browser_screenshot(&self, png_base64: &str) -> Option<String> {
        let (state, session) = self.session?;
        library::save_browser_screenshot(state, session, png_base64).ok()
    }

    fn can_open_local_folder(&self) -> bool {
        cfg!(target_os = "macos") && self.session.is_some_and(|(s, _)| !s.worker)
    }
    async fn open_local_folder(&self, path: &str) -> Result<String, String> {
        let path = if let Some(rest) = path.strip_prefix("~/") {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or("Missing home directory")?
                .join(rest)
        } else {
            PathBuf::from(path)
        };
        if !path.is_absolute() {
            return Err("Supply an absolute directory path or ~/path.".into());
        }
        let folder = Workspace::open(&path)?;
        tauri_plugin_opener::open_path(folder.path(), Some("Finder")).map_err(|e| e.to_string())?;
        Ok(format!("Opened {} in Finder.", folder.path().display()))
    }
    fn web_artifacts_available(&self) -> bool {
        cfg!(target_os = "macos") && self.session.is_some_and(|(state, _)| {
            !state.worker && state.web_artifact_builder.is_some()
        })
    }

    async fn build_web_artifact(&self, source: &str) -> Result<String, String> {
        let script = self.session.and_then(|(state, _)| state.web_artifact_builder.as_deref())
            .ok_or("Web Artifacts Builder was not installed.")?;
        web_artifacts::build(script, source).await
    }

    fn chat_cards_available(&self) -> bool {
        true
    }

    fn word_attachment(&self, id: &str) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<harness_core::Attachment, String>> + Send>> {
        let root = self.session.ok_or_else(|| "This Word attachment is unavailable.".to_owned())
            .and_then(|(state, session)| attachments::directory(state, session));
        let id = id.to_owned();
        Box::pin(async move {
            let root = root?;
            tauri::async_runtime::spawn_blocking(move || attachments::load(&root, &id))
                .await
                .map_err(|error| error.to_string())?
        })
    }

    fn chat_history_available(&self) -> bool {
        self.history.is_some()
    }

    async fn chat_history(&self, request: HistoryRequest) -> Result<HistoryResult, String> {
        let history = self
            .history
            .as_ref()
            .ok_or("Chat history is unavailable.")?;
        let id = history.next_id.fetch_add(1, Ordering::Relaxed);
        let (send, receive) = oneshot::channel();
        *history.pending.lock().expect("chat history state") = Some((id, send));
        self.emit(Event::ChatHistoryRequested { id, request });
        receive
            .await
            .map_err(|_| "Chat history response was interrupted.")?
    }

    fn mcp_call_pending(&self, server: &str, tool: &str) -> bool {
        self.session.is_some_and(|(state, id)| {
            state
                .store
                .lock()
                .expect("session state")
                .sessions
                .get(id)
                .is_some_and(|session| {
                    session
                        .pending_mcp_calls
                        .contains(&(server.to_owned(), tool.to_owned()))
                })
        })
    }

    fn source_access_denied(&self, target: &str) -> bool {
        self.session.is_some_and(|(state, id)| {
            state.store.lock().expect("session state").sessions.get(id)
                .is_some_and(|session| session.denied_source_targets.contains(target))
        })
    }

    fn set_source_access_denied(&self, target: &str, denied: bool) -> Result<bool, String> {
        if let Some((state, id)) = self.session {
            state.set_source_access_denied(id, target, denied)
        } else {
            Ok(false)
        }
    }

    fn source_write_state(&self, target: &str) -> Option<harness_core::SourceWriteState> {
        let (state, id) = self.session?;
        state.store.lock().expect("session state").sessions.get(id)?
            .uncertain_source_writes.get(target).cloned()
    }

    fn set_source_write_state(&self, target: &str, status: Option<harness_core::SourceWriteState>) -> Result<(), String> {
        if let Some((state, id)) = self.session {
            state.set_source_write_state(id, target, status)?;
        }
        Ok(())
    }

    fn begin_source_write(&self, target: &str, status: harness_core::SourceWriteState) -> Result<bool, String> {
        let (state, id) = self.session.ok_or("File writes require a chat with a persistent write journal.")?;
        state.update_source_write(id, target, Some(status), true)
    }

    fn unresolved_source_writes(&self) -> Vec<harness_core::SourceWriteState> {
        let Some((state, id)) = self.session else { return Vec::new() };
        state.store.lock().expect("session state").sessions.get(id)
            .map(|session| session.uncertain_source_writes.values().cloned().collect())
            .unwrap_or_default()
    }

    fn set_mcp_call_pending(&self, server: &str, tool: &str, pending: bool) -> Result<(), String> {
        if let Some((state, id)) = self.session {
            state.set_mcp_call_pending(id, server, tool, pending)?;
        }
        Ok(())
    }

    fn preview_available(&self) -> bool {
        self.preview.is_some()
    }

    async fn start_preview(
        &self,
        launch: harness_core::PreviewLaunch,
    ) -> Result<harness_core::PreviewInfo, String> {
        let (previews, session, workspace) = self
            .preview
            .ok_or("Preview requires a Code session with a project.")?;
        let info = previews.start(session, workspace, launch.clone(), &self.cancel).await?;
        if let Some((state, _)) = self.session
            && let Err(error) = state.remember_preview_launch(session, workspace.path(), launch)
        {
            self.emit(Event::Progress { text: format!("Development server started. Its profile could not be saved: {error}") });
        }
        Ok(info)
    }

    async fn inspect_preview(
        &self,
        path: Option<String>,
        include_images: bool,
    ) -> Result<harness_core::PreviewInspection, String> {
        let (previews, session, workspace) = self
            .preview
            .ok_or("Preview requires a Code session with a project.")?;
        previews
            .inspect(session, workspace, path, include_images)
            .await
    }

    async fn run_preview_scenario(
        &self,
        id: &str,
        attempt: usize,
        scenario: &harness_core::PreviewScenario,
    ) -> Result<harness_core::ScenarioReport, String> {
        let (previews, session, workspace) = self
            .preview
            .ok_or("Preview requires a Code session with a project.")?;
        let launch = previews.session_launch(session, workspace);
        let started_at = scenario_library::timestamp();
        let result = previews
            .run_scenario(session, workspace, scenario, |event| {
                self.emit(Event::PreviewScenarioActivity {
                    id: id.into(),
                    attempt,
                    event,
                });
            })
            .await;
        if let Some((library, turn)) = &self.scenarios {
            let source = scenario_library::source_key(session, turn, id);
            let record = scenario_library::AgentAttempt {
                source: &source,
                workspace,
                scenario,
                attempt,
                started_at,
                launch,
                result: &result,
            };
            let event = match library.record_agent_attempt(record) {
                Ok(saved) => harness_core::ScenarioActivity::RunRecorded { source, saved },
                Err(error) => harness_core::ScenarioActivity::RecordingFailed { error },
            };
            self.emit(Event::PreviewScenarioActivity {
                id: id.into(),
                attempt,
                event,
            });
        }
        result
    }

    fn register_subagent(&self, id: &str, token: CancellationToken) {
        if let Some((state, session)) = self.session
            && let Some(turn) = state.store.lock().expect("session state").sessions.get(session).and_then(|s| s.steering.clone())
        {
            turn.agents.lock().expect("subagents").insert(id.into(), token);
        }
    }

    fn emit(&self, event: Event) {
        if let Event::SubagentFinished { id, .. } = &event
            && let Some((state, session)) = self.session
            && let Some(turn) = state.store.lock().expect("session state").sessions.get(session).and_then(|s| s.steering.clone())
        {
            turn.agents.lock().expect("subagents").remove(id);
        }
        if self.events.send(event).is_err() {
            self.cancel.cancel();
        }
    }

    async fn approve(&self, permission: Permission) -> bool {
        if self.session.is_some_and(|(state, _)| state.worker) {
            return false;
        }
        if self.bypass_permissions {
            return !self.cancel.is_cancelled();
        }
        let key = (permission.title.clone(), permission.details.clone());
        if self.approval.grants.lock().expect("approval grants").contains(&key) {
            if self.cancel.is_cancelled() { return false; }
            self.emit(Event::Progress { text: format!("Session permission applied: {}", permission.title) });
            return true;
        }
        let id = self.approval.next_id.fetch_add(1, Ordering::Relaxed);
        let (send, receive) = oneshot::channel();
        *self.approval.pending.lock().expect("approval state") = Some((id, send));
        self.emit(Event::ApprovalRequested { id, permission });
        if self.cancel.is_cancelled() {
            return false;
        }
        tokio::select! {
            biased;
            _ = self.cancel.cancelled() => false,
            result = receive => match result {
                Ok((allowed, for_session)) => {
                    if allowed && for_session {
                        self.approval.grants.lock().expect("approval grants").insert(key);
                    }
                    self.emit(Event::ApprovalResolved { id, allowed });
                    allowed
                }
                Err(_) => false,
            },
        }
    }
}

async fn pick_folder(app: &tauri::AppHandle) -> Result<Option<PathBuf>, String> {
    let (send, receive) = oneshot::channel();
    app.dialog().file().pick_folder(move |path| {
        let _ = send.send(path);
    });
    receive
        .await
        .map_err(|error| error.to_string())?
        .map(|path| path.into_path().map_err(|error| error.to_string()))
        .transpose()
}

#[tauri::command]
async fn open_workspace(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Option<String>, String> {
    let Some(path) = pick_folder(&app).await? else {
        return Ok(None);
    };
    assign_workspace(&state, session_id, Workspace::open(&path)?, false).map(Some)
}

fn assign_workspace(
    state: &AppState,
    session_id: String,
    workspace: Workspace,
    registered: bool,
) -> Result<String, String> {
    let path = workspace.path();
    let mut store = state.store.lock().expect("session state");
    if store.deleted.contains(&session_id) {
        return Err("This conversation has been deleted.".into());
    }
    if registered && !store.projects.contains(path) {
        return Err("This project is unavailable.".into());
    }
    if state.project_processes.busy_elsewhere(&session_id, path) || (workspace_busy(&store.sessions, path)
        && store.sessions.get(&session_id).and_then(Session::working_path) != Some(path))
    {
        return Err("Another task is already using this workspace. Wait for it to finish.".into());
    }
    let existed = store.sessions.contains_key(&session_id);
    let session = store.sessions.entry(session_id.clone()).or_default();
    session.ensure_unarchived()?;
    if session.active.is_some() {
        return Err("Stop the current task before changing projects.".into());
    }
    if session.workspace.as_deref() == Some(path) {
        return Ok(path.display().to_string());
    }
    if state.project_processes.session_running(&session_id) {
        return Err("Stop project commands in this chat before changing projects.".into());
    }
    if session.worktree.is_some() {
        return Err("Start a new session to change the project of a Git worktree.".into());
    }
    if session.workspace.is_some() && Message::pending_decision(&session.history).is_some() {
        return Err("Answer the pending question before changing projects.".into());
    }
    session.approval.grants.lock().expect("approval grants").clear();
    let previous = session.workspace.replace(path.to_path_buf());
    let previous_start =
        std::mem::replace(&mut session.project_history_start, session.history.len());
    let new_project = store.projects.insert(path.to_path_buf());
    if let Err(error) = state.save(&store) {
        if existed {
            let session = store
                .sessions
                .get_mut(&session_id)
                .expect("existing session");
            session.workspace = previous;
            session.project_history_start = previous_start;
        } else {
            store.sessions.remove(&session_id);
        }
        if new_project {
            store.projects.remove(path);
        }
        return Err(error);
    }
    state.previews.remove(&session_id);
    Ok(path.display().to_string())
}

fn switch_workspace_for_prompt(state: &AppState, session_id: &str, prompt: &str) -> Result<Option<String>, String> {
    let target = {
        let store = state.store.lock().expect("session state");
        let session = store.sessions.get(session_id);
        if session.is_some_and(|session| session.worktree.is_some() || Message::pending_decision(&session.history).is_some()) {
            None
        } else {
            Workspace::requested_from_prompt(prompt, session.and_then(Session::working_path), &store.projects)?
        }
    };
    target.map(|target| assign_workspace(state, session_id.to_owned(), target, false)).transpose()
}

#[derive(Serialize)]
struct SessionCatalog {
    projects: Vec<String>,
    deleted: Vec<String>,
    archived: Vec<String>,
    questions: HashMap<String, Decision>,
    worktrees: HashMap<String, String>,
}

#[tauri::command]
fn session_catalog(state: State<'_, AppState>) -> SessionCatalog {
    let store = state.store.lock().expect("session state");
    SessionCatalog::from(&*store)
}

impl From<&SessionStore> for SessionCatalog {
    fn from(store: &SessionStore) -> Self {
        Self {
            projects: store
                .projects
                .iter()
                .map(|path| path.display().to_string())
                .collect(),
            deleted: store.deleted.iter().cloned().collect(),
            archived: store.sessions.iter()
                .filter(|(_, session)| session.archived)
                .map(|(id, _)| id.clone())
                .collect(),
            worktrees: store.sessions.iter().filter_map(|(id, session)| {
                session.worktree.as_ref().map(|path| (id.clone(), path.display().to_string()))
            }).collect(),
            questions: store
                .sessions
                .iter()
                .filter_map(|(id, session)| {
                    Message::pending_decision(&session.history)
                        .map(|question| (id.clone(), question.clone()))
                })
                .collect(),
        }
    }
}

#[tauri::command]
fn open_project(
    state: State<'_, AppState>,
    session_id: String,
    path: String,
    add_if_missing: Option<bool>,
) -> Result<String, String> {
    assign_workspace(
        &state,
        session_id,
        Workspace::open(&PathBuf::from(path))?,
        !add_if_missing.unwrap_or_default(),
    )
}

#[tauri::command]
async fn create_code_worktree(
    app: tauri::AppHandle,
    session_id: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>().attach_code_worktree(&session_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

impl AppState {
    fn attach_code_worktree(&self, session_id: &str) -> Result<String, String> {
        if !valid_task_id(session_id) {
            return Err("Invalid session ID.".into());
        }
        let mut store = self.store.lock().expect("session state");
        let session = store.sessions.get_mut(session_id).ok_or("Attach a Git project first.")?;
        session.ensure_unarchived()?;
        if let Some(path) = &session.worktree {
            library::open_project_directory(path)?;
            return Ok(path.display().to_string());
        }
        if session.active.is_some() || !session.history.is_empty() {
            return Err("Choose a Git worktree before starting this Code session.".into());
        }
        let project = session.workspace.clone().ok_or("Attach a Git project first.")?;
        let root = self.path.parent().ok_or("Missing app data directory.")?.join("session-worktrees");
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let path = root.canonicalize().map_err(|error| error.to_string())?.join(session_id);
        if path.exists() {
            return Err("A worktree already exists at the session's checkout path.".into());
        }
        let target = std::process::Command::new("git").current_dir(&project)
            .args(["symbolic-ref", "--quiet", "--short", "HEAD"]).output().ok()
            .filter(|out| out.status.success()).and_then(|out| String::from_utf8(out.stdout).ok());
        let base = harness_core::create_session_worktree(&project, &path)?;
        session.branch_origin = target.map(|name| (format!("codex/session-{session_id}"), name.trim().to_owned(), base.clone()));
        session.approval.grants.lock().expect("approval grants").clear();
        session.worktree = Some(path.clone());
        if let Err(error) = self.save(&store) {
            let session = store.sessions.get_mut(session_id).expect("existing session");
            session.worktree = None;
            session.branch_origin = None;
            let rollback = harness_core::rollback_session_worktree(&project, &path, &base);
            return Err(match rollback {
                Ok(()) => error,
                Err(cleanup) => format!("{error} Could not roll back Git state for {}. {cleanup}", path.display()),
            });
        }
        Ok(path.display().to_string())
    }
}

#[tauri::command]
async fn create_project(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    name: String,
    choose_location: bool,
) -> Result<Option<String>, String> {
    if choose_location {
        let Some(folder) = pick_folder(&app).await? else { return Ok(None); };
        return assign_workspace(&state, session_id, Workspace::open(&folder)?, false).map(Some);
    }
    create_project_folder(&state, session_id, project_folder_name(&name)?, None).map(Some)
}

fn create_project_folder(
    state: &AppState,
    session_id: String,
    name: &str,
    parent: Option<&Path>,
) -> Result<String, String> {
    let location = match parent {
        Some(parent) => Workspace::open(parent)?,
        None => {
            let home = state
                .path
                .parent()
                .ok_or("Project storage path has no parent.")?
                .join("projects");
            std::fs::create_dir_all(&home).map_err(|error| error.to_string())?;
            Workspace::open(&home)?
        }
    };
    let path = location.path().join(name);
    std::fs::create_dir(&path).map_err(|error| {
        if error.kind() == ErrorKind::AlreadyExists {
            "A folder with that name already exists here. Choose a different name or open the existing folder.".into()
        } else {
            error.to_string()
        }
    })?;
    match Workspace::open(&path)
        .and_then(|workspace| assign_workspace(state, session_id, workspace, false))
    {
        Ok(folder) => Ok(folder),
        Err(error) => {
            let _ = std::fs::remove_dir(&path);
            Err(error)
        }
    }
}

fn project_folder_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty()
        || name.len() > 200
        || name.ends_with('.')
        || name
            .chars()
            .any(|character| character.is_control() || r#"<>:"/\|?*"#.contains(character))
    {
        return Err(
            "Use a folder name up to 200 bytes, without path separators or reserved characters."
                .into(),
        );
    }
    Ok(name)
}

#[tauri::command]
fn set_code_session_archived(
    state: State<'_, AppState>,
    session_id: String,
    archived: bool,
) -> Result<(), String> {
    state.set_code_session_archived(&session_id, archived)
}

impl AppState {
    fn set_code_session_archived(&self, session_id: &str, archived: bool) -> Result<(), String> {
        if !valid_task_id(session_id) {
            return Err("Invalid session ID.".into());
        }
        let mut store = self.store.lock().expect("session state");
        if store.deleted.contains(session_id) {
            return Err("This conversation has been deleted.".into());
        }
        let existed = store.sessions.contains_key(session_id);
        if !archived && !existed {
            return Err("This archived session is unavailable.".into());
        }
        let session = store.sessions.entry(session_id.into()).or_default();
        if session.archived == archived {
            return Ok(());
        }
        if session.active.is_some() {
            return Err("Stop the current task before archiving this Code session.".into());
        }
        if !archived && let Some(worktree) = &session.worktree {
            library::open_project_directory(worktree)
                .map_err(|error| format!("The saved Git worktree is unavailable at {}. {error}", worktree.display()))?;
        }

        if archived && self.project_processes.session_running(session_id) {
            return Err("Stop project commands in this chat before archiving it.".into());
        }
        // Keep the entire session and its checkout in place, including the Git index.
        session.archived = archived;
        if let Err(error) = self.save(&store) {
            if existed {
                store.sessions.get_mut(session_id).expect("existing session").archived = !archived;
            } else {
                store.sessions.remove(session_id);
            }
            return Err(error);
        }
        if archived {
            self.previews.remove(session_id);
        }
        Ok(())
    }
}

#[tauri::command]
async fn branch_code_session(app: tauri::AppHandle, source: String, branch: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<AppState>().branch_code_session(&source, &branch))
        .await.map_err(|error| error.to_string())?
}

impl AppState {
    fn branch_code_session(&self, source: &str, branch: &str) -> Result<(), String> {
        if self.worker || !valid_task_id(source) || !valid_task_id(branch) || source == branch {
            return Err("Invalid branch session ID.".into());
        }
        let mut store = self.store.lock().expect("session state");
        if store.sessions.contains_key(branch) || store.deleted.contains(branch) {
            return Err("That branch ID has already been used.".into());
        }
        let original = store.sessions.get(source).ok_or("The source Code session is unavailable.")?;
        original.ensure_unarchived()?;
        if original.active.is_some() || original.background_job.is_some()
            || !original.pending_mcp_calls.is_empty() || !original.uncertain_source_writes.is_empty()
            || Message::pending_decision(&original.history).is_some()
        {
            return Err("Resolve the current task, decision or uncertain external operation before branching.".into());
        }
        if original.workspace.is_none() || original.history.is_empty() {
            return Err("Start a Code session with a project and saved messages before branching.".into());
        }
        let session = Session {
            branched_from: Some(source.into()),
            workspace: original.workspace.clone(),
            worktree: original.worktree.clone(),
            branch_origin: original.branch_origin.clone(),
            history: original.history.clone(),
            user_message_ids: original.user_message_ids.clone(),
            project_history_start: original.project_history_start,
            context_checkpoint: original.context_checkpoint.clone(),
            provider: original.provider.clone(),
            denied_source_targets: original.denied_source_targets.clone(),
            ..Session::default()
        };
        let target_journal = self.code_journal(branch).ok_or("Missing branch journal path.")?;
        let source_journal = self.code_journal(source).ok_or("Missing source journal path.")?;
        attachments::copy_for_branch(self, source, branch, &session.history)?;
        if let Err(error) = std::fs::copy(&source_journal, &target_journal)
            && error.kind() != ErrorKind::NotFound
        {
            let _ = attachments::clear(self, branch);
            let _ = harness_core::clear_code_task(&target_journal);
            return Err(error.to_string());
        }
        store.sessions.insert(branch.into(), session);
        if let Err(error) = self.save(&store) {
            store.sessions.remove(branch);
            let _ = attachments::clear(self, branch);
            let _ = harness_core::clear_code_task(&target_journal);
            return Err(error);
        }
        Ok(())
    }
}

#[tauri::command]
fn delete_session(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    state.delete_conversation(session_id)
}

impl AppState {
    fn delete_conversation(&self, session_id: String) -> Result<(), String> {
        let mut store = self.store.lock().expect("session state");
        if store.deleted.contains(&session_id) {
            return self.clear_session_files(&session_id);
        }
        if let Some(session) = store.sessions.get(&session_id) {
            session.ensure_unarchived()?;
            if session.active.is_some() {
                return Err("Stop the current task before deleting this conversation.".into());
            }
        }
        let previous = store.sessions.remove(&session_id);
        store.deleted.insert(session_id.clone());
        if let Err(error) = self.save(&store) {
            store.deleted.remove(&session_id);
            if let Some(session) = previous {
                store.sessions.insert(session_id, session);
            }
            return Err(error);
        }
        self.project_processes.stop_session(&session_id);
        self.previews.remove(&session_id);
        self.clear_session_files(&session_id)
    }

    fn clear_session_files(&self, session_id: &str) -> Result<(), String> {
        optimization_pilot::clear_policy(self, session_id)?;
        self.project_processes.forget_session(session_id)?;
        if let Some(reviews) = self.reviews(session_id) {
            reviews.clear()?;
        }
        if let Some(journal) = self.code_journal(session_id) {
            harness_core::clear_code_task(&journal)?;
        }
        library::clear_chat_artifacts(self, session_id)?;
        background::clear(self, session_id)?;
        attachments::clear(self, session_id)
    }
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum TurnCompletion {
    Detached,
    Saved { question: Option<Decision>, prepared: bool, paused: bool },
    Failed { error: String },
}

#[tauri::command]
fn open_incognito(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    if !valid_task_id(&session_id) {
        return Err("Invalid session ID.".into());
    }
    state.incognito.open(session_id);
    Ok(())
}

#[tauri::command]
fn close_incognito(state: State<'_, AppState>, session_id: String) {
    state.incognito.close(Some(&session_id));
}

fn valid_task_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[tauri::command]
fn respond_chat_history(
    state: State<'_, AppState>,
    session_id: String,
    turn_id: String,
    request_id: u64,
    result: Result<HistoryResult, String>,
) -> Result<(), String> {
    let history = state
        .store
        .lock()
        .expect("session state")
        .sessions
        .get(&session_id)
        .and_then(|session| session.steering.as_ref())
        .filter(|turn| turn.turn_id == turn_id)
        .and_then(|turn| turn.history.clone())
        .ok_or("The history request is no longer active.")?;
    let mut pending = history.pending.lock().expect("chat history state");
    if pending.as_ref().is_none_or(|(id, _)| *id != request_id) {
        return Err("The history request is no longer active.".into());
    }
    let (_, reply) = pending.take().expect("pending request");
    if let Ok(page) = &result
        && (page.messages.len() > 6
            || page.messages.iter().any(|message| {
                message.text.len() > 10_000
                    || message.chat_title.len() > 640
                    || message.date.as_ref().is_some_and(|date| date.len() > 48)
            }))
    {
        let _ = reply.send(Err("The chat history response exceeded its limit.".into()));
        return Ok(());
    }
    reply
        .send(result)
        .map_err(|_| "The history request is no longer active.".into())
}

#[derive(Deserialize, Serialize)]
struct DesktopTurnInput {
    #[serde(default)]
    bypass_permissions: bool,
    #[serde(default)]
    code_audit: bool,
    #[serde(default)]
    auto_workspace: bool,
    #[serde(default)]
    background: bool,
    #[serde(default)]
    continuation: bool,
    #[serde(flatten)]
    task: TurnInput,
    #[serde(default)]
    incognito: bool,
    #[serde(default)]
    personal_context: String,
    #[serde(default)]
    withheld_project_topics: Vec<Vec<String>>,
    #[serde(default)]
    web_search_mode: Option<harness_core::WebSearchMode>,
    #[serde(default)]
    history_reference_off: bool,
    #[serde(default)]
    seen_connector_suggestions: Vec<String>,
    #[serde(default)]
    design: bool,
    output: Option<harness_core::OutputChoice>,
    #[serde(default)]
    preview: bool,
    #[serde(default)]
    attachment_ids: Vec<String>,
    decision: Option<DecisionResponse>,
    review_workspace: Option<PathBuf>,
    selected_agent: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct DecisionResponse {
    id: String,
    #[serde(default)]
    skip: bool,
}

impl DecisionResponse {
    fn validate(&self, pending: Option<&Decision>) -> Result<Option<&'static str>, String> {
        let pending = pending.filter(|decision| decision.id == self.id)
            .ok_or("This question is no longer waiting for an answer.")?;
        self.skip.then(|| pending.skip_prompt()).transpose().map_err(str::to_owned)
    }
}

#[tauri::command]
async fn run_turn(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    connection: providers::Connection,
    request: DesktopTurnInput,
    skill_id: Option<String>,
    events: Channel<Event>,
) -> Result<TurnCompletion, String> {
    if request.background {
        let running = background::launch(&state, session_id, connection, request, skill_id)?;
        events.send(Event::TurnFinished).map_err(|e| e.to_string())?;
        return Ok(if running { TurnCompletion::Detached } else {
            TurnCompletion::Saved { question: None, prepared: false, paused: false }
        });
    }
    let ticket = app.state::<statistics::Statistics>().ticket(request.incognito);
    let mode = if request.design { statistics::Mode::Design }
        else if request.task.plan { statistics::Mode::Plan }
        else if !request.auto_workspace { statistics::Mode::Chat }
        else { statistics::Mode::Code };
    let result = execute_turn(Some(app.clone()), &state, session_id, connection, request, skill_id, events).await;
    if let Some(ticket) = ticket && let Some(outcome) = statistics::Outcome::classify(&result) {
        tauri::async_runtime::spawn(async move {
            app.state::<statistics::Statistics>().record(ticket, mode, outcome).await;
        });
    }
    result
}

async fn execute_turn(
    app: Option<tauri::AppHandle>, state: &AppState, session_id: String,
    connection: providers::Connection, request: DesktopTurnInput, skill_id: Option<String>,
    events: Channel<Event>,
) -> Result<TurnCompletion, String> {
    let DesktopTurnInput {
        bypass_permissions,
        code_audit,
        auto_workspace,
        task: mut request,
        background,
        continuation,
        incognito: private,
        personal_context,
        withheld_project_topics,
        web_search_mode,
        history_reference_off,
        seen_connector_suggestions,
        design,
        output,
        preview,
        attachment_ids,
        decision,
        review_workspace,
        selected_agent,
    } = request;
    if (request.prompt.trim().is_empty() && attachment_ids.is_empty())
        || request.prompt.len() > 64 * 1024
    {
        return Err("Enter a non-empty task of at most 64 KiB.".into());
    }
    if !valid_task_id(&request.id) {
        return Err("Invalid task ID.".into());
    }
    if private && (background || request.plan || skill_id.is_some() || selected_agent.is_some() || !attachment_ids.is_empty() || decision.is_some() || review_workspace.is_some()) {
        return Err(
            "Incognito chat is text-only and does not use workspace tools or skills.".into(),
        );
    }
    if !private && personal_context.len() > 32 * 1024 {
        return Err("Workspace preferences exceed the context limit.".into());
    }
    if connection.chat_only && request.plan {
        return Err("Turn off Chat only to use Plan.".into());
    }
    let artifact_tools = !private && !request.plan && !connection.chat_only;
    if output.is_some() && !artifact_tools {
        return Err("The selected output requires artifact tools.".into());
    }
    let mut provider = connection.connect(&state.model_profiles)?;
    let context_window = connection.context_limit(&state.model_profiles)?;
    let identity = connection.identity();
    let agents = if private || connection.chat_only { Vec::new() } else { connection.connect_agents(&state.model_profiles)? };
    let mut metered;
    let cancel = CancellationToken::new();
    let (steering_sender, steering_receiver) = mpsc::channel(1);
    let history = (!state.worker && !private && !connection.chat_only && !history_reference_off)
        .then(|| Arc::new(HistoryBridge::default()));
    let steering = ActiveSteering {
        agents: Default::default(),
        turn_id: request.id.clone(),
        sender: steering_sender,
        documents: connection.provider.is_some(),
        artifact_tools,
        history: history.clone(),
    };
    let skipped_question = decision.as_ref().is_some_and(|answer| answer.skip);
    let task_prompt = harness_core::task_prompt(&request.prompt)?;
    let fresh_code_context = task_prompt.trim().eq_ignore_ascii_case("/resume fresh");
    let standard_code_context = task_prompt.trim().eq_ignore_ascii_case("/resume standard");
    let resume_code_journal = fresh_code_context || standard_code_context || continuation
        || harness_core::code_resume_request(task_prompt);
    let code_journal = (!private && !background && !request.plan && !connection.chat_only)
        .then(|| state.code_journal(&session_id))
        .flatten()
        .map(|path| (path, serde_json::to_string(&identity).expect("serializable provider identity")));

    let reassigned = if auto_workspace && !private && !background && !connection.chat_only
        && !resume_code_journal && !harness_core::code_status_request(task_prompt) && decision.is_none() && review_workspace.is_none()
    {
        switch_workspace_for_prompt(state, &session_id, task_prompt)?
    } else { None };
    let mut transfer=None;
    let (workspace, mut turn, approval, extensions, memory_capture, workspace_history_start) = if private {
        metered = usage::Recorder::new(&provider, None, state.recovery_directory.as_deref())?.with_agents(&agents);
        (
            None,
            state
                .incognito
                .begin(&session_id, &identity, cancel.clone(), Some(steering))?,
            Arc::new(Approval::default()),
            None,
            None,
            0,
        )
    } else {
        let mut store = state.store.lock().expect("session state");
        if store.deleted.contains(&session_id) {
            return Err("This conversation has been deleted.".into());
        }
        let sessions = &mut store.sessions;
        let existing = sessions.get(&session_id);
        if let Some(session) = existing {
            session.ensure_unarchived()?;
        }
        if existing.is_some_and(|session| session.active.is_some()) {
            return Err("This conversation already has a running task.".into());
        }
        let workspace = existing
            .filter(|_| !connection.chat_only)
            .and_then(Session::working_path)
            .map(library::open_project_directory)
            .transpose()?;
        if !connection.chat_only && !background && !design && let Some(w) = &workspace
            && let providers::ModelProvider::OpenAi(ref mut client) = provider {
            client.scope_code_cache(&session_id, w.path(), request.plan, bypass_permissions);
        }
        metered = usage::Recorder::new(&provider, Some(&connection), state.recovery_directory.as_deref())?.with_agents(&agents);
        if let Some(workspace) = &workspace
            && (workspace_busy(sessions, workspace.path())
                || state.project_processes.busy_elsewhere(&session_id, workspace.path()))
        {
            return Err("Another task is already using this workspace. Run it in a different folder or wait for that task.".into());
        }
        if let Some(review_workspace) = &review_workspace
            && workspace.as_ref().map(Workspace::path) != Some(review_workspace.as_path())
        {
            return Err("This review belongs to a different workspace. Reopen its original Code session.".into());
        }
        let pending = existing.and_then(|session| Message::pending_decision(&session.history));
        let pending_question = pending.is_some();
        if pending.is_some_and(|d| d.background) && decision.is_none() {
            return Err("Answer the pending background decision before starting more work.".into());
        }
        if review_workspace.is_some() && pending_question {
            return Err("Answer the pending question before sending a review comment.".into());
        }
        if let Some(response) = decision
            && let Some(prompt) = response.validate(pending)?
        {
            request.prompt = prompt.into();
        }
        let session = sessions.entry(session_id.clone()).or_default();
        if pending_question
            && session
                .provider
                .as_ref()
                .is_none_or(|(endpoint, _)| endpoint != &identity.0)
        {
            return Err("Answer the pending question at the original model endpoint, or start a new session.".into());
        }
        // A pending question cannot establish the outcome of an external write.
        if resume_code_journal {
            session.ensure_resumable()?;
        }
        if session.provider.as_ref().is_some_and(|p| p!=&identity) {
            metered.watch_switch(events.clone(),request.prompt.chars().any(|c|matches!(c,'А'..='я'|'Ё'|'ё')));
        }
        let recoverable = resume_code_journal && code_journal.as_ref().zip(workspace.as_ref())
            .is_some_and(|((path, provider), workspace)| harness_core::can_resume_code_task(path, workspace.path(), provider));
        if fresh_code_context && (!recoverable || pending_question) {
            return Err("Для /resume fresh нужна сохранённая задача Code в этой папке и модели без ожидающего ответа.".into());
        }
        if resume_code_journal && !recoverable && !pending_question && !background
            && let Some(previous)=session.provider.as_ref().filter(|p|p.0!=identity.0)
            && let Some(((path,_),w))=code_journal.as_ref().zip(workspace.as_ref())
            && let Ok(source)=serde_json::to_string(previous)
            && harness_core::can_resume_code_task(path,w.path(),&source)
        {
            transfer=Some(source);
        }
        if continuation && transfer.is_none() && !recoverable && (session.provider.as_ref() != Some(&identity) || session.history.is_empty()) {
            let russian = request.prompt.chars().any(|ch| matches!(ch, 'А'..='я' | 'Ё' | 'ё'));
            if russian {
                return Err(format!("Запрос к {} не отправлен. Для продолжения нужен исходный сервер и сохранённая задача в этой рабочей папке. История не передана.", identity.1));
            } else {
                return Err(format!("No request sent to {}. Resume requires the original endpoint and saved task in this workspace. History was not forwarded.",identity.1));
            }
        }
        let turn = if pending_question || session.provider.as_ref() == Some(&identity) {
            TurnHistory {
                current_checks: Vec::new(),
                current_probe: None,
                current_python_test: None,
                current_independent_review: false,
                messages: session.history.clone(),
                checkpoint: session.context_checkpoint.clone(),
                ..TurnHistory::default()
            }
        } else {
            TurnHistory::default()
        };
        session.active = Some(cancel.clone());
        session.steering = Some(steering);
        let approval = session.approval.clone();
        let workspace_history_start = workspace.as_ref().map_or(0, |_| session.project_history_start.min(turn.messages.len()));
        let project = session.workspace.clone();
        let generation = project.as_ref().and_then(|path| {
            store
                .project_contexts
                .get(path)
                .map_or(Some(0), |context| context.learned.capture_generation())
        });
        let revision = state
            .extensions_revision
            .lock()
            .expect("extension state")
            .clone();
        (
            workspace,
            turn,
            approval,
            Some((store.plugins.clone(), revision, project)),
            generation.map(|generation| (generation, context_window)),
            workspace_history_start,
        )
    };
    let audit_enabled = code_audit && !private && !request.plan && !connection.chat_only;
    let overview_request = workspace.is_some() && Workspace::is_overview_request(&request.prompt);
    let audit_root = workspace.as_ref().map(|workspace| workspace.path().to_path_buf());
    let audit_baseline = if audit_enabled {
        code_audit::Snapshot::capture(audit_root.clone()).await
    } else {
        None
    };
    let output_workspace = if !private
        && !request.plan
        && (!connection.chat_only && (workspace.is_none() || background || Message::pending_decision(&turn.messages).is_some_and(|d| d.background))
            || harness_core::wants_web_preview(&request.prompt, &turn.messages, design))
    {
        library::chat_artifact_workspace(&state, &session_id, true)
    } else {
        Ok(None)
    };
    let host = DesktopHost {
        shared_project: if !private && !background && !state.worker && !history_reference_off && withheld_project_topics.is_empty() {
            extensions.as_ref().and_then(|(_,_,path)| path.clone())
        } else { None },
        bypass_permissions: bypass_permissions && artifact_tools && !background,
        events,
        approval: approval.clone(),
        cancel: cancel.clone(),
        scenarios: preview.then(|| (&state.scenarios, request.id.clone())),
        session: (!private).then_some((&state, session_id.as_str())),
        history,
        preview: workspace
            .as_ref()
            .filter(|_| preview && !private)
            .map(|workspace| (&state.previews, session_id.as_str(), workspace)),
    };
    if let Some(path) = workspace.as_ref().and_then(|workspace| workspace.path().to_str()) {
        host.emit(Event::WorkspaceSelected { path: path.into(), reassigned: reassigned.is_some() });
    }
    let russian=request.prompt.chars().any(|c|matches!(c,'А'..='я'|'Ё'|'ё'));
    let target=tauri::Url::parse(identity.0.strip_prefix("openai:").or_else(||identity.0.strip_prefix("anthropic:")).unwrap_or(&identity.0))
        .map(|url|url.origin().ascii_serialization()).unwrap_or_default();
    let mut result = if transfer.is_some() && !host.approve_transfer(Permission{
        title: if russian {"Передать задачу другой модели?"}else{"Transfer task to another model?"}.into(),
        details: if russian {format!("{} · {}. Передать исходное задание, сохранённый прогресс, фрагменты проверок и контекст проекта. Только для этого продолжения.",identity.1,target)}
            else {format!("{} · {}. Share the original task, progress, check excerpts and project context for this continuation only.",identity.1,target)}
    }).await {
        Err(if russian {"Передача отменена. Запрос не отправлен."}else{"Transfer cancelled. No model request sent."}.into())
    } else if let Err(error) = &output_workspace {
        Err(error.clone())
    } else if let Some((plugins, revision, project)) = extensions {
        let project_context = if let Some(project) = &project {
            if memory_capture.is_some() {
                wait_for_project_memory(&state, project, &cancel).await;
            }
            Some(state
                .store
                .lock()
                .expect("session state")
                .project_contexts
                .get(project)
                .cloned()
                .unwrap_or_default())
        } else {
            None
        };
        let approved_policy = if !private && !connection.chat_only {
            project.as_deref().and_then(|path| {
                optimization_pilot::approved_policy(&state, &session_id, path)
            })
        } else {
            None
        };
        let project_prompt = request.prompt.clone();
        let web_search_allowed = !connection.chat_only && !request.plan;
        let attachment_root = attachments::directory(&state, &session_id).ok();
        match tauri::async_runtime::spawn_blocking(move || {
            let mut configured =
                extensions::turn_extensions(plugins, revision, skill_id, connection.chat_only);
            configured.allow_skill_proposals = !private;
            configured.stream_estimates = !connection.chat_only && !design && !background;
            configured.workspace_history_start = workspace_history_start;
            configured.history_reference_off = history_reference_off;
            configured.seen_connector_suggestions = seen_connector_suggestions
                .into_iter()
                .filter(|id| id.len() <= 256)
                .collect();
            if web_search_allowed {
                configured.web_search_disabled =
                    web_search_mode == Some(harness_core::WebSearchMode::Off);
                (configured.web_search, configured.web_search_pinned) =
                    providers::web_search(web_search_mode);
            }
            if let Some(context) = project_context {
                configured.project_notes = Some(context.project_notes(context_window));
                (configured.project_guidance, configured.project_references) =
                    context.model_context(&project_prompt, context_window, &withheld_project_topics);
                for path in &context.folders {
                    use sha2::{Digest, Sha256};
                    let digest = format!("{:x}", Sha256::digest(path.as_os_str().as_encoded_bytes()));
                    let alias = format!("linked-folder-{}", &digest[..16]);
                    configured.project_guidance.push_str(&format!("\nAdditional read-only folder {}. Read its current directory listing or a text file using read_file with {alias}: or {alias}:relative/path. Git, commands and tests run only in the active workspace. If the task requires running commands in this additional repository, tell the user to switch the Code workspace to it before running anything.", path.display()));
                    configured.linked_folders.insert(alias, path.clone());
                }
                configured.project_files = context.into_files();
            }
            if let Some(policy) = approved_policy {
                configured.project_guidance.push_str(&format!(
                    "\nUser-approved experimental guidance for evaluating CI evidence in this Code chat. \
                     Apply only the relevant evidence rules and preserve the user's requested response format.\n{policy}"
                ));
            }
            if let Some(root) = attachment_root {
                let start = turn
                    .checkpoint
                    .as_ref()
                    .map_or(0, |checkpoint| checkpoint.covered_messages(&turn.messages));
                if !fresh_code_context { attachments::hydrate(&root, &mut turn.messages[start..]); }
                configured.attachments =
                    attachments::load_turn(&root, &attachment_ids, connection.provider.is_some())?;
            } else if !attachment_ids.is_empty() {
                return Err("Invalid conversation ID.".into());
            }
            Ok::<_, String>((configured, turn))
        })
        .await
        {
            Ok(Ok((mut configured, turn))) => {
                configured.personal_context = personal_context;
                configured.selected_agent = selected_agent;
                configured.background = background;
                configured.recovery_directory = state.recovery_directory.clone();
                configured.approved_journal_source=transfer;
                configured.code_journal = code_journal;
                configured.resume_code_journal = resume_code_journal;
                configured.fresh_code_context = fresh_code_context;
                configured.auto_code_context = resume_code_journal && !fresh_code_context && !standard_code_context
                    && state.store.lock().expect("session state").sessions.get(&session_id)
                        .is_some_and(|session| session.pending_mcp_calls.is_empty()
                            && session.uncertain_source_writes.is_empty());
                configured.verify_code_completion = workspace.is_some();
                configured.design = design;
                configured.output = output;
                configured.artifact_workspace = output_workspace.ok().flatten();
                configured.worktree_reviews = state.reviews(&session_id);
                configured.context_window = context_window;
                configured.context_checkpoint = turn.checkpoint;
                configured.steering = Some(steering_receiver);
                harness_core::run_session(
                    &metered,
                    workspace.as_ref(),
                    &turn.messages,
                    request,
                    &host,
                    cancel,
                    configured,
                )
                .await
            }
            Ok(Err(error)) => Err(error),
            Err(error) => Err(format!("Could not load session context: {error}")),
        }
    } else {
        harness_core::run_session(
            &provider,
            None,
            &turn.messages,
            request,
            &host,
            cancel,
            Extensions {
                context_window,
                context_checkpoint: turn.checkpoint,
                steering: Some(steering_receiver),
                ..Extensions::default()
            },
        )
        .await
    };
    if let Ok(turn) = &mut result {
        if skipped_question && !turn.user_message_ids.is_empty() {
            // Skip prompts are generated by the harness. They are not user quotations.
            turn.user_message_ids.remove(0);
        }
        for message in &mut turn.messages {
            if let Message::UserWithFiles { files, .. } = message {
                for file in files {
                    file.content = None;
                }
            }
        }
    }
    approval.pending.lock().expect("approval state").take();
    let paused = result.as_ref().is_ok_and(|turn| turn.paused);
    let prepared = result.as_ref().is_ok_and(|turn| turn.mode == TaskMode::PrepareOnly);
    let read_only_overview = overview_request && result.as_ref().is_ok_and(|turn| {
        turn.messages.iter().rev()
            .take_while(|message| !matches!(message, Message::User(_) | Message::UserWithFiles { .. }))
            .all(|message| match message {
                Message::Assistant(reply) => reply.calls.iter().all(|call| matches!(
                    call.name.as_str(), "task_start" | "read_file" | "load_tools" | "user_message"
                )),
                _ => true,
            })
    });
    let audit = if audit_enabled && !read_only_overview && !host.cancel.is_cancelled() && !prepared && !paused
        && result.as_ref().is_ok_and(|turn| Message::pending_decision(&turn.messages).is_none())
    {
        host.emit(Event::CodeAuditStarted);
        let after = if audit_baseline.is_some() {
            code_audit::Snapshot::capture(audit_root).await
        } else {
            None
        };
        let mut evidence = code_audit::Snapshot::compare(audit_baseline, after);
        evidence.current_checks = result.as_ref().map(|turn| turn.current_checks.clone()).unwrap_or_default();
        evidence.current_probe = result.as_ref().ok().and_then(|turn| turn.current_probe.clone());
        evidence.current_python_test = result.as_ref().ok().and_then(|turn| turn.current_python_test.clone());
        evidence.current_independent_review = result.as_ref().is_ok_and(|turn| turn.current_independent_review);
        Some(evidence)
    } else {
        None
    };
    let usage = metered.finish();
    let output_tokens = usage.as_ref().and_then(usage::TurnUsage::output_tokens);
    let completed = if private {
        state
            .incognito
            .complete(&session_id, identity, result)
            .map(|()| (None, None))
    } else {
        state.finish_turn(&session_id, identity, result, memory_capture, usage)
    };
    let completion = match completed {
        Ok((question, job)) => {
            if let (Some(job), Some(app)) = (job, app) {
                tauri::async_runtime::spawn(job.run(app, provider));
            }
            if let Some(evidence) = audit {
                host.emit(Event::CodeAuditFinished { evidence });
            }
            TurnCompletion::Saved { question, prepared, paused }
        }
        Err(error) => TurnCompletion::Failed { error },
    };
    if let Some(output_tokens) = output_tokens {
        host.emit(Event::TurnUsage { output_tokens });
    }
    // The marker follows every text and tool event on the same ordered channel.
    host.events
        .send(Event::TurnFinished)
        .map_err(|error| error.to_string())?;
    Ok(completion)
}

impl AppState {
    fn finish_turn(
        &self,
        session_id: &str,
        identity: (String, String),
        result: Result<TurnHistory, String>,
        memory_capture: Option<(u64, Option<u32>)>,
        usage: Option<usage::TurnUsage>,
    ) -> Result<(Option<Decision>, Option<project_memory::Job>), String> {
        let mut store = self.store.lock().expect("session state");
        let session = store
            .sessions
            .get_mut(session_id)
            .expect("existing session");
        session.steering = None;
        let has_usage = usage.is_some();
        session.usage.extend(usage);
        let canceled = session.active.take().is_some_and(|token| token.is_cancelled());
        let result = if canceled && !result.as_ref().is_ok_and(|turn| turn.paused) { Err("Turn canceled.".into()) } else { result };
        let turn = match result {
            Ok(turn) => turn,
            Err(error) => {
                if has_usage {
                    self.save(&store)?;
                }
                return Err(error);
            }
        };
        let memory_capture = memory_capture.filter(|_| turn.mode == TaskMode::Start && !turn.paused);
        let decision = Message::pending_decision(&turn.messages).cloned();
        let previous_start = session.project_history_start;
        let reset_history = session.provider.as_ref() != Some(&identity)
            && Message::pending_decision(&session.history).is_none();
        let previous_ids = if reset_history {
            session.project_history_start = 0;
            std::mem::take(&mut session.user_message_ids)
        } else {
            session.user_message_ids.clone()
        };
        session.user_message_ids.extend(turn.user_message_ids.into_iter().filter(|(index, id)| {
            valid_task_id(id) && matches!(turn.messages.get(*index), Some(Message::User(_) | Message::UserWithFiles { .. }))
        }));
        let previous_history = std::mem::replace(&mut session.history, turn.messages);
        let previous_checkpoint =
            std::mem::replace(&mut session.context_checkpoint, turn.checkpoint);
        let previous_provider = session.provider.replace(identity);
        if let Err(error) = self.save(&store) {
            let session = store
                .sessions
                .get_mut(session_id)
                .expect("existing session");
            session.history = previous_history;
            session.user_message_ids = previous_ids;
            session.project_history_start = previous_start;
            session.context_checkpoint = previous_checkpoint;
            session.provider = previous_provider;
            return Err(error);
        }
        let session = &store.sessions[session_id];
        let capture = memory_capture.and_then(|(generation, context_window)| {
            let project = session.workspace.clone()?;
            let current = store
                .project_contexts
                .get(&project)
                .map_or(Some(0), |context| context.learned.capture_generation());
            if current != Some(generation) {
                return None;
            }
            let source = project_memory::Source::completed(
                session_id,
                session.project_history(),
                project_memory::capture_budget(context_window),
                |index| session.project_message_id(index),
            )?;
            Some((project, source))
        });
        let job = capture.and_then(|(project, source)| {
            project_memory::Job::reserve(&mut store, project, vec![source], false)
        });
        Ok((decision, job))
    }
}

async fn wait_for_project_memory(state: &AppState, project: &Path, cancel: &CancellationToken) {
    let pending = {
        let store = state.store.lock().expect("session state");
        store.memory_jobs.get(project).cloned()
    };
    if let Some(done) = pending {
        tokio::select! {
            _ = cancel.cancelled() => {},
            _ = tokio::time::timeout(std::time::Duration::from_secs(30), done.cancelled()) => {},
        }
    }
}

#[tauri::command]
async fn source_icon(host: String) -> Option<String> {
    harness_core::source_icon(&host).await
}

#[tauri::command]
fn decide(
    state: State<'_, AppState>,
    session_id: String,
    id: u64,
    allow: bool,
    for_session: Option<bool>,
) -> Result<(), String> {
    let approvals = state
        .store
        .lock()
        .expect("session state")
        .sessions
        .get(&session_id)
        .map(|session| session.approval.clone())
        .ok_or("Session not found.")?;
    let mut pending = approvals.pending.lock().expect("approval state");
    if pending.as_ref().map(|(current, _)| *current) != Some(id) {
        return Err("This approval request is no longer active.".into());
    }
    if let Some((_, send)) = pending.take() {
        send.send((allow, for_session.unwrap_or(false)))
            .map_err(|_| "This approval request is no longer active.".to_string())?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct SteeringRequest {
    output: Option<harness_core::OutputChoice>,
    turn_id: String,
    id: String,
    prompt: String,
    attachment_ids: Vec<String>,
    incognito: bool,
}

#[tauri::command]
async fn steer_turn(
    state: State<'_, AppState>,
    session_id: String,
    request: SteeringRequest,
) -> Result<bool, String> {
    if request.id == request.turn_id
        || !valid_task_id(&request.id)
        || !valid_task_id(&request.turn_id)
        || (request.prompt.trim().is_empty() && request.attachment_ids.is_empty())
        || request.prompt.len() > 64 * 1024
        || (request.incognito && !request.attachment_ids.is_empty())
    {
        return Err("Enter a valid follow-up of at most 64 KiB.".into());
    }
    let steering = if request.incognito {
        state.incognito.steering(&session_id)
    } else {
        state
            .store
            .lock()
            .expect("session state")
            .sessions
            .get(&session_id)
            .and_then(|session| session.steering.clone())
    };
    let Some(steering) = steering.filter(|steering| steering.turn_id == request.turn_id) else {
        return Ok(false);
    };
    if request.output.is_some() && !steering.artifact_tools {
        return Err("The active turn cannot create the selected output.".into());
    }
    let files = if request.attachment_ids.is_empty() {
        Vec::new()
    } else {
        let root = attachments::directory(&state, &session_id)?;
        tauri::async_runtime::spawn_blocking(move || {
            attachments::load_turn(&root, &request.attachment_ids, steering.documents)
        })
        .await
        .map_err(|error| error.to_string())??
    };
    Ok(steering
        .sender
        .try_send(SteeringInput {
            output: request.output,
            id: request.id,
            prompt: request.prompt,
            files,
        })
        .is_ok())
}

#[tauri::command]
fn stop_subagent(state: State<'_, AppState>, session_id: String, turn_id: String, agent_id: String) -> Result<(), String> {
    let store = state.store.lock().expect("session state");
    let session = store.sessions.get(&session_id).ok_or("Session closed.")?;
    if let Some(turn) = session.steering.as_ref().filter(|t| t.turn_id == turn_id) {
        let agents = turn.agents.lock().expect("subagents");
        agents.get(&agent_id).ok_or("Agent already finished.")?.cancel();
        return Ok(());
    }
    if let Some(job) = session.background_job.as_ref().filter(|j| !j.applied && j.id == turn_id) {
        return background::stop_agent(&state, &session_id, &job.id, &agent_id);
    }
    Err("Turn already finished.".into())
}

#[tauri::command]
fn cancel_turn(state: State<'_, AppState>, session_id: String, incognito: Option<bool>) {
    if incognito.unwrap_or(false) {
        state.incognito.cancel(&session_id);
        return;
    }
    background::cancel(&state, &session_id);
    if let Some(cancel) = state
        .store
        .lock()
        .expect("session state")
        .sessions
        .get(&session_id)
        .and_then(|session| session.active.as_ref())
    {
        cancel.cancel();
    }
    state.project_processes.stop_session(&session_id);
}

#[tauri::command]
async fn worktree_diff(
    state: State<'_, AppState>,
    session_id: String,
    summary: Option<bool>,
) -> Result<WorktreeDiff, String> {
    let (path, origin) = {
        let store = state.store.lock().expect("session state");
        let session = store.sessions.get(&session_id).ok_or("Session unavailable.")?;
        (session.working_path().ok_or("Open a workspace folder first.")?.to_owned(), session.branch_origin.clone())
    };
    let tracking = origin.as_ref().map(|(branch, target, start)| (branch.as_str(), target.as_str(), start.as_str()));
    library::open_project_directory(&path)?.session_diff(summary.unwrap_or(false), tracking).await
}

#[tauri::command]
async fn read_diff_source(
    state: State<'_, AppState>,
    session_id: String,
    anchor: harness_core::DiffLineAnchor,
) -> Result<harness_core::DiffSource, String> {
    let workspace = {
        let store = state.store.lock().expect("session state");
        review_project(&store, &session_id)?
    };
    workspace.diff_source(&anchor).await
}

fn review_project(store: &SessionStore, session_id: &str) -> Result<Workspace, String> {
    let path = store
        .sessions
        .get(session_id)
        .and_then(Session::working_path)
        .ok_or("Open the original project to review this patch.")?;
    library::open_project_directory(path)
}

#[tauri::command]
async fn read_worktree_review(
    app: tauri::AppHandle,
    session_id: String,
    review_id: String,
) -> Result<WorktreeReview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.lock().expect("session state");
        let project = review_project(&store, &session_id)?;
        state
            .reviews(&session_id)
            .ok_or("Invalid conversation ID.")?
            .read(project.path(), &review_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn apply_worktree_review(
    app: tauri::AppHandle,
    session_id: String,
    review_id: String,
    files: Vec<String>,
) -> Result<WorktreeReview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // Starting another turn and applying a patch share the same workspace lock.
        let store = state.store.lock().expect("session state");
        let project = review_project(&store, &session_id)?;
        if workspace_busy(&store.sessions, project.path()) {
            return Err(
                "Wait for the task using this project to finish before applying a patch.".into(),
            );
        }
        state
            .reviews(&session_id)
            .ok_or("Invalid conversation ID.")?
            .apply(project.path(), &review_id, &files)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn workspace_busy(sessions: &HashMap<String, Session>, workspace: &Path) -> bool {
    sessions.values().any(|session| {
        session.active.is_some()
            && session.working_path()
                .is_some_and(|path| workspace.starts_with(path) || path.starts_with(workspace))
    })
}

fn main() {
    #[cfg(unix)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--project-command-guard")) {
        std::process::exit(if harness_core::ProjectProcesses::run_command_guard().is_ok() { 0 } else { 1 });
    }
    #[cfg(unix)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--project-command-worker")) {
        let Some(directory) = std::env::args_os().nth(2) else { std::process::exit(2); };
        let result = tauri::async_runtime::block_on(harness_core::ProjectProcesses::run_desktop_worker(directory.into()));
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }

    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--background-supervisor"))
    {
        std::process::exit(if background::supervise().is_ok() {
            0
        } else {
            1
        });
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--background-worker")) {
        std::process::exit(background::worker_main());
    }
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::InstallState::default());
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let directory = app.path().app_data_dir()?;
            let mut state = AppState::load(directory.join("sessions.json"))?;
            state.project_processes = harness_core::ProjectProcesses::desktop(directory.join("project-commands"));
            state.web_artifact_builder = app.path()
                .resolve("_up_/scripts/web-artifact.sh", tauri::path::BaseDirectory::Resource)
                .ok().filter(|path| path.is_file());
            app.manage(statistics::Statistics::load(&directory));
            app.manage(state);
            app.manage(project_console::Terminals::default());
            app.manage(workspace_window::DockWindow::default());
            let vad = app.path().resolve(voice::VAD_RESOURCE, tauri::path::BaseDirectory::Resource)?;
            app.manage(voice::VoiceState::new(&directory, vad));
            preview_feedback::create_window(app)?;
            Ok(())
        })
        .on_page_load(|view, payload| {
            if view.label() == "main" && payload.event() == tauri::webview::PageLoadEvent::Started
                && let Some(state) = view.try_state::<AppState>()
            {
                state.incognito.close(None);
                workspace_window::close_with_main(view.app_handle());
            }
        })
        .on_window_event(|window, event| {
            #[cfg(target_os = "macos")]
            if window.label() == "main"
                && let tauri::WindowEvent::CloseRequested { api, .. } = event
                && let Some(state) = window.try_state::<AppState>()
                && !state.incognito.is_open()
                && state.store.lock().expect("session state").sessions.values().any(|s| s.active.is_some() && s.background_job.as_ref().is_none_or(|j| j.applied))
                && window.hide().is_ok()
            {
                // Keep the webview and its turn channel alive until the user reopens the app.
                api.prevent_close();
                return;
            }
            if !matches!(event, tauri::WindowEvent::Destroyed) { return; }
            if let Some(terminals) = window.try_state::<project_console::Terminals>() {
                project_console::close_for_window(&terminals, window.label());
            }
            if window.label() == "main" {
                if let Some(state) = window.try_state::<AppState>() {
                    state.incognito.close(None);
                }
                workspace_window::close_with_main(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            statistics::product_counts,
            #[cfg(target_os = "macos")]
            updates::check_app_update,
            #[cfg(target_os = "macos")]
            updates::install_app_update,
            #[cfg(target_os = "macos")]
            updates::restart_after_update,
            respond_chat_history,
            open_workspace,
            open_project,
            create_project,
            create_code_worktree,
            session_catalog,
            optimization_pilot::optimization_status,
            optimization_pilot::revert_optimization,
            optimization_pilot::optimization_pilot_report,
            optimization_pilot::run_optimization_pilot,
            optimization_pilot::apply_optimization_pilot,
            background::background_updates,
            background::ack_background,
            set_code_session_archived,
            delete_session,
            branch_code_session,
            open_incognito,
            close_incognito,
            run_turn,
            steer_turn,
            project_console::start_console,
            project_console::console_input,
            project_console::resize_console,
            project_console::close_console,
            attachments::browse_project,
            attachments::save_project_document,
            attachments::open_project_in_editor,
            attachments::read_project_preview,
            workspace_window::detach_workspace,
            workspace_window::detached_workspace,
            workspace_window::dock_workspace,
            side_chat::ask_code_side_chat,
            attachments::pick_attachments,
            attachments::preview_attachment,
            attachments::list_project_attachments,
            attachments::attach_project_file,
            attachments::store_dropped_attachments,
            providers::generate_title,
            providers::plan_project_threads,
            usage::list_usage,
            #[cfg(target_os = "macos")]
            scheduled_wakeup::set_scheduled_wakeups,
            providers::list_model_profiles,
            providers::provider_key_status,
            providers::set_provider_key,
            providers::probe_model,
            decide,
            cancel_turn,
            stop_subagent,
            dev_preview::dev_preview_profile,
            dev_preview::launch_dev_preview_profile,
            dev_preview::dev_preview_status,
            dev_preview::stop_dev_preview,
            dev_preview::check_dev_preview,
            scenario_library::save_project_scenario,
            scenario_library::list_project_scenarios,
            scenario_library::project_scenario_history,
            scenario_library::run_project_scenario,
            preview_feedback::capture_preview_feedback,
            preview_feedback::attach_preview_feedback,
            live_browser::live_browser_surface,
            live_browser::interactive_artifact_surface,
            live_browser::design_snapshot,
            live_browser::live_browser_action,
            worktree_diff,
            read_diff_source,
            read_worktree_review,
            apply_worktree_review,
            shared_memory::shared_memory,
            project_memory::set_project_memory,
            project_memory::edit_project_memory,
            project_memory::apply_chat_memory,
            project_memory::learn_project_history,
            project_context::get_project_context,
            project_context::save_project_context,
            project_context::change_project_folder,
            project_context::add_project_references,
            project_context::import_project_references,
            project_context::import_project_source,
            project_context::import_project_artifact,
            project_context::pin_project_reference,
            project_context::remove_project_reference,
            library::list_artifacts,
            library::reveal_artifact,
            library::reveal_project,
            library::open_artifact,
            library::open_artifact_in_editor,
            library::preview_artifact,
            library::save_document,
            library::export_artifact,
            artifact_app::install_artifact_app,
            library::copy_text,
            library::export_conversation,
            library::export_visual,
            library::copy_visual_image,
            library::save_visual_artifact,
            library::open_message_link,
            library::load_image_thumbnail,
            extensions::import_plugin,
            extensions::install_package,
            extensions::github_search,
            extensions::github_catalog,
            extensions::github_review,
            extensions::github_install,
            extensions::connect_service,
            extensions::cancel_service,
            source_icon,
            extensions::list_plugins,
            extensions::read_plugin_skill,
            extensions::save_skill_proposal,
            extensions::set_plugin_enabled,
            extensions::set_connector_enabled,
            extensions::inspect_connector_tools,
            extensions::set_connector_tool_enabled,
            extensions::remove_plugin,
            voice::voice_model_ready,
            voice::download_voice_model,
            voice::record_dictation,
            voice::stop_dictation
        ])
        .build(tauri::generate_context!())
        .expect("error while building AnnaCode")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if matches!(event, tauri::RunEvent::Reopen { .. })
                && let Some(window) = app.get_webview_window("main")
                && matches!(window.is_visible(), Ok(false))
            {
                let _ = window.show();
                let _ = window.set_focus();
            }
            if matches!(event, tauri::RunEvent::Exit)
                && let Some(state) = app.try_state::<AppState>()
            {
                tauri::async_runtime::block_on(state.previews.shutdown());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_workspace_request_adds_and_switches_to_a_sibling() {
        let data = tempfile::tempdir().unwrap();
        let storage = data.path().join("sessions.json");
        let (current, target) = match std::env::var_os("ANNACODE_WORKSPACE_REPLAY") {
            Some(target) => {
                let target = PathBuf::from(target);
                (target.with_file_name("scp"), target)
            }
            None => {
                let current = data.path().join("scp");
                let target = data.path().join("scp-fix-mkd");
                std::fs::create_dir(&current).unwrap();
                std::fs::create_dir(&target).unwrap();
                (current, target)
            }
        };
        let state = AppState::load(storage.clone()).unwrap();
        let target = target.canonicalize().unwrap();
        assign_workspace(&state, "switch".into(), Workspace::open(&current).unwrap(), false).unwrap();
        assert!(!state.store.lock().unwrap().projects.contains(&target));
        let incidental = format!("Compare the current code with {}", target.display());
        assert_eq!(switch_workspace_for_prompt(&state, "switch", &incidental).unwrap(), None);
        let explicit = format!("Открой {} как рабочую папку в Code", target.display());
        assert_eq!(switch_workspace_for_prompt(&state, "switch", &explicit).unwrap().as_deref(), target.to_str());
        let restored = AppState::load(storage).unwrap();
        let store = restored.store.lock().unwrap();
        assert!(store.projects.contains(&target));
        assert_eq!(store.sessions["switch"].working_path(), Some(target.as_path()));
        drop(store);
        assign_workspace(&state, "relative".into(), Workspace::open(&current).unwrap(), false).unwrap();
        assert_eq!(switch_workspace_for_prompt(&state, "relative", "Работай в текущем workspace scp-fix-mkd").unwrap().as_deref(), target.to_str());
        if std::env::var_os("ANNACODE_WORKSPACE_REPLAY").is_some() {
            assign_workspace(&state, "qualified".into(), Workspace::open(&current).unwrap(), false).unwrap();
            assert_eq!(switch_workspace_for_prompt(&state, "qualified", "Открой protei/scp-fix-mkd в Code").unwrap().as_deref(), target.to_str());
        }
    }

    #[tokio::test]
    async fn code_worktrees_isolate_two_sessions_and_survive_reload() {
        use harness_core::{Provider, Reply, ToolCall, ToolSpec};

        struct Editor(Mutex<std::collections::VecDeque<Reply>>);
        impl Provider for Editor {
            async fn complete(
                &self,
                _: &[Message],
                _: &[ToolSpec],
                _: impl FnMut(&str) + Send,
            ) -> Result<Reply, String> {
                self.0.lock().unwrap().pop_front().ok_or("Unexpected model request".into())
            }
        }

        #[derive(Default)]
        struct ManualHost(Mutex<Vec<Permission>>);
        impl Host for ManualHost {
            fn emit(&self, _: Event) {}
            async fn approve(&self, permission: Permission) -> bool {
                self.0.lock().unwrap().push(permission);
                true
            }
        }

        let directory = tempfile::tempdir().unwrap();
        let repo = directory.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let git = |args: &[&str]| {
            let result = std::process::Command::new("git").current_dir(&repo)
                .args(args).output().unwrap();
            assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        };
        git(&["init", "-q"]);
        std::fs::write(repo.join("value.txt"), "committed\n").unwrap();
        git(&["add", "value.txt"]);
        git(&["-c", "user.name=Fixture", "-c", "user.email=fixture@example.test",
            "commit", "-qm", "Initial"]);
        std::fs::write(repo.join("value.txt"), "local root edit\n").unwrap();

        let storage = directory.path().join("sessions.json");
        let state = AppState::load(storage.clone()).unwrap();
        let project = Workspace::open(&repo).unwrap();
        let aborted = directory.path().join("aborted");
        let base = harness_core::create_session_worktree(project.path(), &aborted).unwrap();
        harness_core::rollback_session_worktree(project.path(), &aborted, &base).unwrap();
        assert!(!aborted.exists());
        // Retrying after a failed save can create the same branch again.
        let base = harness_core::create_session_worktree(project.path(), &aborted).unwrap();
        harness_core::rollback_session_worktree(project.path(), &aborted, &base).unwrap();
        let first = "a".repeat(32);
        let second = "b".repeat(32);
        for id in [&first, &second] {
            assign_workspace(&state, id.clone(), project.clone(), false).unwrap();
        }
        let one = PathBuf::from(state.attach_code_worktree(&first).unwrap());
        let two = PathBuf::from(state.attach_code_worktree(&second).unwrap());
        assert_ne!(one, two);
        assert_eq!(PathBuf::from(state.attach_code_worktree(&first).unwrap()), one);
        for path in [&one, &two] {
            assert_eq!(std::fs::read_to_string(path.join("value.txt")).unwrap(), "committed\n");
        }
        {
            let mut store = state.store.lock().unwrap();
            store.sessions.get_mut(&first).unwrap().active = Some(CancellationToken::new());
            assert!(workspace_busy(&store.sessions, &one));
            assert!(!workspace_busy(&store.sessions, &two));
            assert!(!workspace_busy(&store.sessions, project.path()));
        }

        let edit = |path: PathBuf, value: &'static str| async move {
            let workspace = library::open_project_directory(&path).unwrap();
            let call = |name: &str, arguments: serde_json::Value| Reply {
                calls: vec![ToolCall { id: name.into(), name: name.into(), arguments: arguments.to_string() }],
                ..Reply::default()
            };
            let provider = Editor(Mutex::new([
                call("read_file", serde_json::json!({"path":"value.txt"})),
                call("replace_text", serde_json::json!({
                    "path":"value.txt", "before":"committed", "after":value,
                })),
                Reply { text: "Updated.".into(), ..Reply::default() },
            ].into()));
            let host = ManualHost::default();
            let turn = harness_core::run_session(
                &provider, Some(&workspace), &[],
                TurnInput { id: value.into(), prompt: "Update value.txt.".into(), plan: false },
                &host, // This provider scripts exactly two tool calls and one answer.
                // Keep the full tool catalog out of the compaction threshold.
                CancellationToken::new(), Extensions { context_window: Some(64_000), ..Extensions::default() },
            ).await.unwrap();
            assert!(turn.messages.iter().any(|message| matches!(
                message, Message::Tool { id, result } if id == "replace_text" && result.contains("Updated value.txt")
            )), "{}", serde_json::to_string(&turn.messages).unwrap());
            assert_eq!(host.0.lock().unwrap().len(), 1);
        };
        tokio::join!(edit(one.clone(), "session one"), edit(two.clone(), "session two"));
        let reloaded = AppState::load(storage).unwrap();
        {
            let store = reloaded.store.lock().unwrap();
            assert_eq!(store.sessions[&first].working_path(), Some(one.as_path()));
            assert_eq!(store.sessions[&second].working_path(), Some(two.as_path()));
            assert_eq!(store.sessions[&first].workspace.as_deref(), Some(project.path()));
            assert_eq!(store.projects.len(), 1);
            let catalog = SessionCatalog::from(&*store);
            assert_eq!(catalog.worktrees[&first], one.display().to_string());
        }
        let diff_one = Workspace::open(&one).unwrap().diff().await.unwrap();
        let diff_two = Workspace::open(&two).unwrap().diff().await.unwrap();
        assert_eq!(diff_one.branch, Some(format!("codex/session-{first}")));
        assert_eq!(diff_two.branch, Some(format!("codex/session-{second}")));
        assert!(diff_one.patch.contains("+session one") && !diff_one.patch.contains("+session two"));
        assert!(diff_two.patch.contains("+session two") && !diff_two.patch.contains("+session one"));
        let page = Path::new("preview.html");
        let pdf = Path::new("preview.pdf");
        std::fs::write(repo.join(page), "<h1>Root</h1>").unwrap();
        std::fs::write(one.join(page), "<h1>First worktree</h1>").unwrap();
        std::fs::write(two.join(page), "<h1>Second worktree</h1>").unwrap();
        std::fs::write(one.join(pdf), "%PDF-1.7\n").unwrap();
        std::fs::write(two.join(pdf), "not a PDF").unwrap();
        assert_eq!(attachments::project_preview_bytes(&one, page).unwrap(), b"<h1>First worktree</h1>");
        assert_eq!(attachments::project_preview_bytes(&one, pdf).unwrap(), b"%PDF-1.7\n");
        assert!(attachments::project_preview_bytes(&two, pdf).is_err());
        assert!(attachments::project_preview_bytes(&one, Path::new("../repo/preview.html")).is_err());
        let source = Path::new("source.ts");
        std::fs::write(one.join(source), "export const value = 1;\n").unwrap();
        std::fs::write(two.join(source), "export const value = 1;\n").unwrap();
        {
            let store = reloaded.store.lock().unwrap();
            assert_eq!(attachments::external_editor_file(&store, &first, project.path(), &one, source).unwrap(), one.join(source));
            assert!(attachments::external_editor_file(&store, &first, project.path(), &two, source).is_err());
            assert!(attachments::external_editor_file(&store, &first, project.path(), &one, Path::new("../repo/source.ts")).is_err());
            let save = |root: &Path, original, text| {
                attachments::save_session_file(&store, &first, project.path(), root, source, original, text)
            };
            assert!(save(&two, "export const value = 1;\n", "wrong worktree").is_err());
            assert_eq!(save(&one, "export const value = 1;\n", "export const value = 2;\n").unwrap(),
                attachments::ProjectSave::Saved);
            assert_eq!(std::fs::read_to_string(one.join(source)).unwrap(), "export const value = 2;\n");
            std::fs::write(one.join(source), "export const value = 3;\n").unwrap();
            assert_eq!(save(&one, "export const value = 2;\n", "export const value = 4;\n").unwrap(),
                attachments::ProjectSave::Conflict { current: Some("export const value = 3;\n".into()) });
        }
        let origin = reloaded.store.lock().unwrap().sessions[&first].branch_origin.clone().unwrap();
        let tracking = Some((origin.0.as_str(), origin.1.as_str(), origin.2.as_str()));
        let checkout = Workspace::open(&one).unwrap();
        assert_eq!(checkout.session_diff(true, tracking).await.unwrap().merged, Some(false));
        let commit = std::process::Command::new("git").current_dir(&one)
            .args(["-c", "user.name=Fixture", "-c", "user.email=fixture@example.test",
                "commit", "-qam", "Session change"]).status().unwrap();
        assert!(commit.success());
        assert_eq!(checkout.session_diff(true, tracking).await.unwrap().merged, Some(false));
        git(&["update-ref", &format!("refs/heads/{}", origin.1), &origin.0]);
        assert_eq!(checkout.session_diff(true, tracking).await.unwrap().merged, Some(true));
        assert!(!repo.join(source).exists());
        assert_eq!(std::fs::read_to_string(one.join(source)).unwrap(), "export const value = 3;\n");
        assert_eq!(std::fs::read_to_string(two.join(source)).unwrap(), "export const value = 1;\n");
        assert_eq!(std::fs::read_to_string(repo.join("value.txt")).unwrap(), "local root edit\n");
    }

    #[test]
    fn unresolved_source_write_survives_reload_until_cleared() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("sessions.json");
        let state = AppState::load(path.clone()).unwrap();
        let target = "a".repeat(64);
        state.store.lock().unwrap().sessions.insert("origin".into(), Session::default());
        let pending: harness_core::SourceWriteState = serde_json::from_value(
            serde_json::json!({"adapter":"fixture-drive","inspected":false})
        ).unwrap();
        state.set_source_write_state("origin", &target, Some(pending.clone())).unwrap();
        let restored = AppState::load(path.clone()).unwrap();
        assert_eq!(restored.store.lock().unwrap().sessions["origin"].uncertain_source_writes.get(&target), Some(&pending));
        assert!(restored.store.lock().unwrap().sessions["origin"].ensure_resumable().is_err());
        restored.set_source_write_state("origin", &target, None).unwrap();
        assert!(restored.store.lock().unwrap().sessions["origin"].ensure_resumable().is_ok());
        assert!(AppState::load(path).unwrap().store.lock().unwrap().sessions["origin"].uncertain_source_writes.is_empty());
    }

    #[test]
    fn branch_preserves_saved_context_without_sharing_session_state() {
        let temp = tempfile::tempdir().unwrap();
        let storage = temp.path().join("sessions.json");
        let project = Workspace::open(temp.path()).unwrap();
        let state = AppState::load(storage.clone()).unwrap();
        let source = "a".repeat(32);
        let branch = "b".repeat(32);
        let rejected = "c".repeat(32);
        let file = "file-abcdefghijklmnop";
        let attachment = attachments::directory(&state, &source).unwrap().join(file);
        std::fs::create_dir_all(&attachment).unwrap();
        std::fs::write(attachment.join("name"), "note.txt").unwrap();
        std::fs::write(attachment.join("payload"), "source attachment").unwrap();
        {
            let mut store = state.store.lock().unwrap();
            store.sessions.insert(source.clone(), Session {
                workspace: Some(project.path().into()),
                history: vec![Message::UserWithFiles { text: "saved message".into(), files: vec![
                    harness_core::Attachment { id: file.into(), name: "note.txt".into(), content: None }
                ]}],
                pending_mcp_calls: [("connector".into(), "write".into())].into_iter().collect(),
                ..Session::default()
            });
        }
        assert!(state.branch_code_session(&source, &rejected).is_err());
        let denied_target = "a".repeat(64);
        assert!(state.set_source_access_denied(&source, &denied_target, true).unwrap());
        state.store.lock().unwrap().sessions.get_mut(&source).unwrap().pending_mcp_calls.clear();
        let journal = state.code_journal(&source).unwrap();
        std::fs::create_dir_all(journal.parent().unwrap()).unwrap();
        std::fs::write(&journal, "{}").unwrap();
        state.branch_code_session(&source, &branch).unwrap();
        assert!(state.branch_code_session(&source, &branch).is_err());
        let reload = AppState::load(storage).unwrap();
        {
            let mut store = reload.store.lock().unwrap();
            assert!(store.sessions[&source].denied_source_targets.contains(&denied_target));
            let copy = store.sessions.get_mut(&branch).unwrap();
            assert_eq!(copy.branched_from.as_deref(), Some(source.as_str()));
            assert!(copy.denied_source_targets.contains(&denied_target));
            assert_eq!(copy.workspace.as_deref(), Some(project.path()));
            assert!(!copy.archived);
            assert!(copy.active.is_none());
            assert!(copy.approval.grants.lock().unwrap().is_empty());
            copy.history.push(Message::User("branch-only message".into()));
            assert_eq!(store.sessions[&source].history.len(), 1);
        }
        assert_eq!(std::fs::read_to_string(reload.code_journal(&branch).unwrap()).unwrap(), "{}");
        reload.delete_conversation(source).unwrap();
        let branch_file = attachments::directory(&reload, &branch).unwrap().join(file).join("payload");
        assert_eq!(std::fs::read_to_string(branch_file).unwrap(), "source attachment");
    }

    #[test]
    fn archived_code_session_preserves_its_dirty_worktree_across_restarts() {
        let directory = tempfile::tempdir().unwrap();
        let repo = directory.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let git = |path: &Path, args: &[&str]| {
            let result = std::process::Command::new("git").current_dir(path)
                .args(args).output().unwrap();
            assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
            result.stdout
        };
        git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("value.txt"), "committed\n").unwrap();
        git(&repo, &["add", "value.txt"]);
        git(&repo, &["-c", "user.name=Fixture", "-c", "user.email=fixture@example.test",
            "commit", "-qm", "Initial"]);

        let storage = directory.path().join("sessions.json");
        let mut state = AppState::load(storage.clone()).unwrap();
        let session_id = "a".repeat(32);
        let project = Workspace::open(&repo).unwrap();
        assign_workspace(&state, session_id.clone(), project.clone(), false).unwrap();
        let worktree = PathBuf::from(state.attach_code_worktree(&session_id).unwrap());
        std::fs::write(worktree.join("value.txt"), "staged\n").unwrap();
        git(&worktree, &["add", "value.txt"]);
        std::fs::write(worktree.join("value.txt"), "unstaged\n").unwrap();
        std::fs::write(worktree.join("untracked.txt"), "new file\n").unwrap();
        let status = git(&worktree, &["status", "--porcelain"]);
        assert_eq!(status, b"MM value.txt\n?? untracked.txt\n");
        let staged = git(&worktree, &["diff", "--cached"]);
        let unstaged = git(&worktree, &["diff"]);
        let registered_worktrees = git(&repo, &["worktree", "list", "--porcelain"]);

        {
            let mut store = state.store.lock().unwrap();
            let session = store.sessions.get_mut(&session_id).unwrap();
            session.active = Some(CancellationToken::new());
            session.history.push(Message::User("Keep this history.".into()));
        }
        assert!(state.set_code_session_archived(&session_id, true).is_err());
        state.store.lock().unwrap().sessions.get_mut(&session_id).unwrap().active = None;

        // A failed save must leave both the live status and the working copy intact.
        state.path = directory.path().to_path_buf();
        assert!(state.set_code_session_archived(&session_id, true).is_err());
        assert!(!state.store.lock().unwrap().sessions[&session_id].archived);
        state.path = storage.clone();
        state.set_code_session_archived(&session_id, true).unwrap();
        state.set_code_session_archived(&session_id, true).unwrap();
        drop(state);

        let state = AppState::load(storage.clone()).unwrap();
        {
            let store = state.store.lock().unwrap();
            let session = &store.sessions[&session_id];
            assert!(session.ensure_unarchived().is_err());
            assert_eq!(session.working_path(), Some(worktree.as_path()));
            assert_eq!(SessionCatalog::from(&*store).archived, vec![session_id.clone()]);
        }
        assert!(state.delete_conversation(session_id.clone()).is_err());
        assert!(assign_workspace(&state, session_id.clone(), project, false).is_err());
        let moved = directory.path().join("moved-worktree");
        std::fs::rename(&worktree, &moved).unwrap();
        assert!(state.set_code_session_archived(&session_id, false).is_err());
        assert!(state.store.lock().unwrap().sessions[&session_id].archived);
        std::fs::rename(moved, &worktree).unwrap();
        state.set_code_session_archived(&session_id, false).unwrap();
        drop(state);

        let state = AppState::load(storage).unwrap();
        let store = state.store.lock().unwrap();
        let session = &store.sessions[&session_id];
        assert!(!session.archived);
        assert!(session.ensure_unarchived().is_ok());
        assert_eq!(session.working_path(), Some(worktree.as_path()));
        assert!(matches!(session.history.as_slice(), [Message::User(text)] if text == "Keep this history."));
        assert!(SessionCatalog::from(&*store).archived.is_empty());
        assert_eq!(git(&worktree, &["status", "--porcelain"]), status);
        assert_eq!(git(&worktree, &["diff", "--cached"]), staged);
        assert_eq!(git(&worktree, &["diff"]), unstaged);
        assert_eq!(git(&repo, &["worktree", "list", "--porcelain"]), registered_worktrees);
        assert_eq!(std::fs::read(worktree.join("untracked.txt")).unwrap(), b"new file\n");
        assert_eq!(std::fs::read(repo.join("value.txt")).unwrap(), b"committed\n");
    }

    #[test]
    fn pending_mcp_call_survives_reload_and_is_scoped_to_its_chat() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("sessions.json");
        let state = AppState::load(path.clone()).unwrap();
        state
            .store
            .lock()
            .unwrap()
            .sessions
            .insert("origin".into(), Session::default());
        state
            .store
            .lock()
            .unwrap()
            .sessions
            .insert("other".into(), Session::default());
        state
            .set_mcp_call_pending("origin", "connector", "publish", true)
            .unwrap();
        let state = AppState::load(path.clone()).unwrap();
        {
            let store = state.store.lock().unwrap();
            let key = ("connector".to_owned(), "publish".to_owned());
            assert!(store.sessions["origin"].pending_mcp_calls.contains(&key));
            assert!(store.sessions["origin"].ensure_resumable().is_err());
            assert!(store.sessions["other"].ensure_resumable().is_ok());
            assert!(store.sessions["other"].pending_mcp_calls.is_empty());
        }
        state
            .set_mcp_call_pending("origin", "connector", "publish", false)
            .unwrap();
        let state = AppState::load(path).unwrap();
        assert!(
            state.store.lock().unwrap().sessions["origin"]
                .pending_mcp_calls
                .is_empty()
        );
    }

    #[tokio::test]
    async fn transfer_requires_a_new_decision_even_in_bypass() {
        let host=DesktopHost { shared_project:None,bypass_permissions:true,events:Channel::new(|_|Ok(())),
            approval:Arc::new(Approval::default()),cancel:CancellationToken::new(),preview:None,scenarios:None,session:None,history:None };
        for allowed in [true,false] {
            let (result,())=tokio::join!(host.approve_transfer(Permission{title:"transfer".into(),details:"test".into()}),async{
                tokio::task::yield_now().await;
                let (_,send)=host.approval.pending.lock().unwrap().take().unwrap();
                send.send((allowed,true)).unwrap();
            });
            assert_eq!(result,allowed);
            assert!(host.approval.grants.lock().unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn approval_events_share_the_tool_event_channel() {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let events = Channel::new({
            let captured = captured.clone();
            move |body: tauri::ipc::InvokeResponseBody| {
                captured
                    .lock()
                    .unwrap()
                    .push(body.deserialize::<serde_json::Value>().unwrap());
                Ok(())
            }
        });
        let host = DesktopHost {
            shared_project: None,
            bypass_permissions: false,
            events,
            approval: Arc::new(Approval::default()),
            cancel: CancellationToken::new(),
            preview: None,
            scenarios: None,
            session: None,
            history: None,
        };
        host.emit(Event::ToolStarted {
            id: "check".into(),
            name: "run_check".into(),
            input: "{}".into(),
        });
        let (allowed, ()) = tokio::join!(
            host.approve(Permission {
                title: "Run check".into(),
                details: "test".into()
            }),
            async {
                tokio::task::yield_now().await;
                let (_, send) = host.approval.pending.lock().unwrap().take().unwrap();
                send.send((true, true)).unwrap();
            }
        );
        assert!(allowed);
        assert!(host.approve(Permission { title: "Run check".into(), details: "test".into() }).await);
        assert_eq!(host.approval.next_id.load(Ordering::Relaxed), 1);
        assert!(!host.approval.grants.lock().unwrap().contains(&("Run check".into(), "another command".into())));
        assert!(Session::default().approval.grants.lock().unwrap().is_empty());
        host.emit(Event::ToolFinished {
            id: "check".into(),
            name: "run_check".into(),
            result: "Success".into(),
            status: harness_core::ToolStatus::Succeeded,
        });
        let captured = captured.lock().unwrap();
        let kinds: Vec<_> = captured
            .iter()
            .map(|event| event["type"].as_str().unwrap())
            .collect();
        assert_eq!(
            kinds,
            [
                "tool_started",
                "approval_requested",
                "approval_resolved",
                "progress",
                "tool_finished"
            ]
        );
        assert_eq!(captured[1]["id"], captured[2]["id"]);
    }

    #[test]
    fn incognito_history_survives_turns_but_never_enters_the_session_file() {
        let data = tempfile::tempdir().unwrap();
        let file = data.path().join("sessions.json");
        let app = AppState::load(file.clone()).unwrap();
        let provider = ("http://127.0.0.1:11434/v1".to_owned(), "local".to_owned());
        let secret = "private-test-message";
        let private_handoff = "private-test-handoff";
        let checkpoint =
            serde_json::from_value(serde_json::json!({ "covered": 1, "summary": private_handoff }))
                .unwrap();
        app.incognito.open("private-test-session".into());
        assert!(
            app.incognito
                .begin(
                    "private-test-session",
                    &provider,
                    CancellationToken::new(),
                    None
                )
                .unwrap()
                .messages
                .is_empty()
        );

        // Unrelated persistent operations can save while a private turn is active.
        app.save(&app.store.lock().unwrap()).unwrap();
        app.incognito
            .complete(
                "private-test-session",
                provider.clone(),
                Ok(TurnHistory {
                    current_checks: Vec::new(),
                    current_probe: None,
                    current_python_test: None,
                    current_independent_review: false,
                    messages: vec![Message::User(secret.into())],
                    checkpoint: Some(checkpoint),
                    ..TurnHistory::default()
                }),
            )
            .unwrap();
        app.save(&app.store.lock().unwrap()).unwrap();
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(!saved.contains(secret));
        assert!(!saved.contains(private_handoff));
        assert!(!saved.contains("private-test-session"));
        assert_eq!(
            AppState::load(file)
                .unwrap()
                .store
                .lock()
                .unwrap()
                .sessions
                .len(),
            0
        );

        let token = CancellationToken::new();
        let next = app
            .incognito
            .begin("private-test-session", &provider, token.clone(), None)
            .unwrap();
        assert!(matches!(next.messages.as_slice(), [Message::User(value)] if value == secret));
        assert_eq!(next.checkpoint.unwrap().covered_messages(&next.messages), 1);
        app.incognito.cancel("private-test-session");
        assert!(token.is_cancelled());
        assert!(
            app.incognito
                .complete(
                    "private-test-session",
                    provider.clone(),
                    Ok(TurnHistory::default())
                )
                .is_err()
        );

        let token = CancellationToken::new();
        app.incognito
            .begin("private-test-session", &provider, token.clone(), None)
            .unwrap();
        app.incognito.close(Some("private-test-session"));
        assert!(token.is_cancelled());
        assert!(
            app.incognito
                .complete(
                    "private-test-session",
                    provider.clone(),
                    Ok(TurnHistory::default())
                )
                .is_err()
        );
        assert!(
            app.incognito
                .begin(
                    "private-test-session",
                    &provider,
                    CancellationToken::new(),
                    None
                )
                .is_err()
        );
        app.incognito.open("fresh".into());
        assert!(
            app.incognito
                .begin("fresh", &provider, CancellationToken::new(), None)
                .unwrap()
                .messages
                .is_empty()
        );
    }

    #[test]
    fn decision_response_checks_the_waiting_question_before_accepting_a_skip() {
        let make_question = |can_skip| -> Decision {
            let mut question = serde_json::json!({
                "id":"decision-1", "prompt":"Which display style?", "options":[
                    {"label":"List","detail":"Simple rows"}, {"label":"Grid","detail":"Cards"}
                ], "recommendation": 0
            });
            if can_skip { question["can_skip"] = serde_json::Value::Bool(true); }
            serde_json::from_value(question).unwrap()
        };
        let required = make_question(false);
        let optional = make_question(true);
        let mut response = DecisionResponse { id: required.id.clone(), skip: false };
        assert_eq!(response.validate(Some(&required)).unwrap(), None);
        assert!(response.validate(None).is_err());
        response.skip = true;
        assert!(response.validate(Some(&required)).is_err());
        let prompt = response.validate(Some(&optional)).unwrap().unwrap();
        assert!(prompt.contains("reversible default") && prompt.contains("pause"));
        response.id = "another-question".into();
        assert!(response.validate(Some(&optional)).is_err());
    }

    #[test]
    fn restart_reports_only_the_pending_question_and_cancellation_preserves_it() {
        let data = tempfile::tempdir().unwrap();
        let file = data.path().join("sessions.json");
        let app = AppState::load(file.clone()).unwrap();
        let identity = ("http://127.0.0.1:11434/v1".to_owned(), "local".to_owned());
        let mut history: Vec<Message> = serde_json::from_value(serde_json::json!([
            {"User":"I prefer JSON."},
            {"Decision":{
                "preface":"",
                "decision":{
                    "id":"decision-1",
                    "background":true,
                    "prompt":"Which format?",
                    "options":[{"label":"JSON","detail":"Simple"},{"label":"SQLite","detail":"Queries"}],
                    "recommendation":0,
                    "suggested_reply":"Use JSON."
                }
            }}
        ])).unwrap();
        let store = &mut *app.store.lock().unwrap();
        store.sessions.insert(
            "pending".into(),
            Session {
                history: history.clone(),
                context_checkpoint: Some(
                    serde_json::from_value(serde_json::json!({
                        "covered": 1, "summary": "The user said they prefer JSON."
                    }))
                    .unwrap(),
                ),
                provider: Some(identity.clone()),
                ..Session::default()
            },
        );
        history.push(Message::User("Use SQLite instead.".into()));
        store.sessions.insert(
            "done".into(),
            Session {
                history: history.clone(),
                ..Session::default()
            },
        );
        app.save(store).unwrap();

        let reopened = AppState::load(file).unwrap();
        {
            let store = reopened.store.lock().unwrap();
            let pending = &store.sessions["pending"];
            assert!(
                matches!(pending.history.first(), Some(Message::User(text)) if text == "I prefer JSON.")
            );
            assert_eq!(
                pending
                    .context_checkpoint
                    .as_ref()
                    .unwrap()
                    .covered_messages(&pending.history),
                1
            );
            assert!(store.sessions["done"].context_checkpoint.is_none());
        }
        let cancel = CancellationToken::new();
        cancel.cancel();
        reopened
            .store
            .lock()
            .unwrap()
            .sessions
            .get_mut("pending")
            .unwrap()
            .active = Some(cancel);
        assert_eq!(
            reopened
                .finish_turn("pending", identity, Ok(history.into()), None, None)
                .unwrap_err(),
            "Turn canceled."
        );
        let store = reopened.store.lock().unwrap();
        let catalog = SessionCatalog::from(&*store);
        assert_eq!(catalog.questions.len(), 1);
        assert_eq!(catalog.questions["pending"].id, "decision-1");
        assert!(catalog.questions["pending"].background);
        assert_eq!(
            serde_json::to_value(&catalog.questions["pending"]).unwrap()["suggested_reply"],
            "Use JSON."
        );
        assert!(store.sessions["pending"].active.is_none());
    }

    #[test]
    fn attaching_project_retains_existing_messages() {
        let data = tempfile::tempdir().unwrap();
        let file = data.path().join("sessions.json");
        let project = Workspace::open(data.path()).unwrap();
        let workspace = project.path().to_path_buf();
        let state = AppState::load(file.clone()).unwrap();
        state.store.lock().unwrap().sessions.insert(
            "dialog".to_owned(),
            Session {
                history: vec![Message::User("before adding a project".into())],
                ..Session::default()
            },
        );
        assign_workspace(&state, "dialog".to_owned(), project, false).unwrap();
        let saved = AppState::load(file).unwrap();
        let store = saved.store.lock().unwrap();
        let session = &store.sessions["dialog"];
        assert_eq!(session.workspace.as_ref(), Some(&workspace));
        assert!(
            matches!(&session.history[..], [Message::User(text)] if text == "before adding a project")
        );
    }

    #[test]
    fn creates_default_project_directory_and_registers_it() {
        let data = tempfile::tempdir().unwrap();
        let state_file = data.path().join("sessions.json");
        let state = AppState::load(state_file.clone()).unwrap();
        let folder = create_project_folder(&state, "dialog".into(), "Проект", None).unwrap();
        let expected = data.path().join("projects/Проект").canonicalize().unwrap();
        assert_eq!(Path::new(&folder), expected);
        assert!(expected.is_dir());
        let restored = AppState::load(state_file).unwrap();
        let store = restored.store.lock().unwrap();
        assert!(store.projects.contains(&expected));
        assert_eq!(store.sessions["dialog"].workspace.as_ref(), Some(&expected));
        drop(store);
        assert!(create_project_folder(&state, "other".into(), "Проект", None).is_err());
    }

    #[test]
    fn new_project_name_is_one_safe_folder_component() {
        for name in ["", "..", "tests/inner", r"tests\inner", "/tmp"] {
            assert!(project_folder_name(name).is_err());
        }
        assert_eq!(project_folder_name("  Проект  ").unwrap(), "Проект");
    }

    #[test]
    fn deleting_legacy_chat_keeps_project_and_persists_removal() {
        let data = tempfile::tempdir().unwrap();
        let file = data.path().join("sessions.json");
        let project = data.path().join("project");
        let legacy = HashMap::from([(
            "old".to_owned(),
            Session {
                workspace: Some(project.clone()),
                history: vec![Message::User("test".into())],
                ..Session::default()
            },
        )]);
        std::fs::write(&file, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let state = AppState::load(file.clone()).unwrap();
        state.delete_conversation("old".to_owned()).unwrap();
        state.delete_conversation("old".to_owned()).unwrap();

        let restored = AppState::load(file).unwrap();
        let store = restored.store.lock().unwrap();
        assert!(store.sessions.is_empty());
        assert!(store.projects.contains(&project));
        assert!(store.deleted.contains("old"));
    }
}
