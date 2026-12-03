use std::{
    collections::HashSet,
    fs::{self, File},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use harness_core::{
    PreviewLaunch, PreviewScenario, ScenarioReport, ScenarioStepResult, ScenarioViewport, Workspace,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use tauri::State;
use tokio_util::sync::CancellationToken;

use crate::{AppState, dev_preview::DevPreviews, library::registered_workspace};

const HISTORY_PAGE: usize = 20;
const MAX_RECORD: u64 = 512 * 1024;

pub(super) struct ScenarioLibrary {
    root: PathBuf,
    storage: Mutex<()>,
    active_projects: Mutex<HashSet<PathBuf>>,
}

pub(super) struct AgentAttempt<'a> {
    pub source: &'a str,
    pub workspace: &'a Workspace,
    pub scenario: &'a PreviewScenario,
    pub attempt: usize,
    pub started_at: u64,
    pub launch: Option<PreviewLaunch>,
    pub result: &'a Result<ScenarioReport, String>,
}

#[derive(Deserialize, Serialize)]
struct Draft {
    project: PathBuf,
    definition: PreviewScenario,
    launch: Option<PreviewLaunch>,
    run: SavedRun,
}

#[derive(Deserialize, Serialize)]
pub(super) struct SavedRun {
    id: String,
    started_at: u64,
    finished_at: Option<u64>,
    source: String,
    attempts: Vec<SavedAttempt>,
}

#[derive(Deserialize, Serialize)]
struct SavedAttempt {
    number: usize,
    labels: Vec<String>,
    passed: bool,
    steps: Vec<ScenarioStepResult>,
    error: Option<String>,
}

impl SavedAttempt {
    fn new(
        number: usize,
        scenario: &PreviewScenario,
        result: &Result<ScenarioReport, String>,
    ) -> Self {
        Self {
            number,
            labels: scenario.labels(),
            passed: result.as_ref().is_ok_and(|report| report.passed),
            steps: result
                .as_ref()
                .map(|report| report.steps.clone())
                .unwrap_or_default(),
            error: result.as_ref().err().cloned(),
        }
    }
}

#[derive(Serialize)]
pub(super) struct SavedScenarioRow {
    id: String,
    title: String,
    path: Option<String>,
    viewport: ScenarioViewport,
    steps: usize,
    runnable: bool,
}

#[derive(Serialize)]
pub(super) struct RunPage {
    runs: Vec<SavedRun>,
    next: Option<String>,
}

pub(super) fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(super) fn source_key(session: &str, turn: &str, id: &str) -> String {
    digest(
        serde_json::json!([session, turn, id])
            .to_string()
            .as_bytes(),
    )
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn checked_id(id: &str) -> Result<&str, String> {
    if id.len() == 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        Ok(id)
    } else {
        Err("Invalid saved scenario identifier.".into())
    }
}

fn definition_id(definition: &PreviewScenario) -> Result<String, String> {
    serde_json::to_vec(definition)
        .map(|data| digest(&data))
        .map_err(|error| error.to_string())
}

impl ScenarioLibrary {
    pub(super) fn new(app_data: &Path) -> Self {
        Self {
            root: app_data.join("saved-scenarios"),
            storage: Mutex::default(),
            active_projects: Mutex::default(),
        }
    }

    fn draft_path(&self, source: &str) -> Result<PathBuf, String> {
        Ok(self
            .root
            .join("sources")
            .join(format!("{}.json", checked_id(source)?)))
    }

    fn approval_path(&self, workspace: &Workspace, id: &str) -> Result<PathBuf, String> {
        let project = digest(workspace.path().as_os_str().as_encoded_bytes());
        Ok(self
            .root
            .join("launches")
            .join(project)
            .join(format!("{}.json", checked_id(id)?)))
    }

    pub(super) fn record_agent_attempt(&self, record: AgentAttempt<'_>) -> Result<bool, String> {
        let _lock = self.storage.lock().expect("saved scenarios");
        let file = self.draft_path(record.source)?;
        let mut draft = match read_json::<Draft>(&file)? {
            Some(draft) => draft,
            None => {
                let mut definition = record.scenario.clone();
                definition.path = record
                    .result
                    .as_ref()
                    .ok()
                    .map(|report| report.path.clone())
                    .or_else(|| definition.path.clone())
                    .or_else(|| record.launch.as_ref().map(|launch| launch.path.clone()));
                definition.repair_on_failure = false;
                Draft {
                    project: record.workspace.path().into(),
                    definition,
                    launch: record.launch.clone(),
                    run: SavedRun {
                        id: record.source.into(),
                        started_at: record.started_at,
                        finished_at: None,
                        source: "agent".into(),
                        attempts: Vec::new(),
                    },
                }
            }
        };
        if draft.project != record.workspace.path() {
            return Err("The scenario belongs to a different project.".into());
        }
        let attempt = SavedAttempt::new(record.attempt, record.scenario, record.result);
        if let Some(position) = draft
            .run
            .attempts
            .iter()
            .position(|old| old.number == record.attempt)
        {
            draft.run.attempts[position] = attempt;
        } else {
            draft.run.attempts.push(attempt);
        }
        draft.run.finished_at = Some(timestamp());
        write_json(&file, &draft)?;

        let id = definition_id(&draft.definition)?;
        let saved = read_definition(record.workspace, &id)?.is_some();
        if saved {
            self.publish_run(record.workspace, &id, &draft)?;
        }
        Ok(saved)
    }

    fn publish_run(&self, workspace: &Workspace, id: &str, draft: &Draft) -> Result<(), String> {
        if let Some(launch) = &draft.launch {
            let path = self.approval_path(workspace, id)?;
            if read_json::<PreviewLaunch>(&path)?.is_none() {
                write_json(&path, launch)?;
            }
        }
        write_run(workspace, id, &draft.run)
    }

    fn save_source(&self, workspace: &Workspace, source: &str) -> Result<String, String> {
        let _lock = self.storage.lock().expect("saved scenarios");
        let draft: Draft =
            read_json(&self.draft_path(source)?)?.ok_or("This scenario capture is unavailable.")?;
        if draft.project != workspace.path() {
            return Err("The scenario belongs to a different project.".into());
        }
        let definition = PreviewScenario::parse(
            &serde_json::to_string(&draft.definition).map_err(|error| error.to_string())?,
        )?;
        let id = definition_id(&definition)?;
        let folder = workspace
            .harness_directory(&["scenarios"], true)?
            .ok_or("Could not create the scenarios folder.")?;
        self.publish_run(workspace, &id, &draft)?;
        write_json(&folder.join(format!("{id}.json")), &definition)?;
        Ok(id)
    }

    fn entries(
        &self,
        workspace: &Workspace,
        previews: &DevPreviews,
    ) -> Result<Vec<SavedScenarioRow>, String> {
        let _lock = self.storage.lock().expect("saved scenarios");
        let Some(folder) = workspace.harness_directory(&["scenarios"], false)? else {
            return Ok(Vec::new());
        };
        let mut rows = Vec::new();
        for path in json_files(&folder)? {
            let Some(id) = path
                .file_stem()
                .and_then(|name| name.to_str())
                .filter(|id| checked_id(id).is_ok())
            else {
                continue;
            };
            let Some(definition) = read_definition(workspace, id)? else {
                continue;
            };
            let launch = read_json::<PreviewLaunch>(&self.approval_path(workspace, id)?)?;
            let runnable = launch.is_some() || previews.running_session(workspace, None).is_some();
            rows.push(SavedScenarioRow {
                id: id.into(),
                title: definition.title,
                path: definition.path,
                viewport: definition.viewport,
                steps: definition.steps.len(),
                runnable,
            });
        }
        rows.sort_by(|left, right| {
            left.title
                .to_lowercase()
                .cmp(&right.title.to_lowercase())
                .then(left.id.cmp(&right.id))
        });
        Ok(rows)
    }

    fn history(
        &self,
        workspace: &Workspace,
        id: &str,
        before: Option<&str>,
    ) -> Result<RunPage, String> {
        let _lock = self.storage.lock().expect("saved scenarios");
        if read_definition(workspace, id)?.is_none() {
            return Err("The saved scenario is unavailable.".into());
        }
        let folder = workspace.harness_directory(&["scenario-runs", id], false)?;
        let Some(folder) = folder else {
            return Ok(RunPage {
                runs: Vec::new(),
                next: None,
            });
        };
        let mut paths = json_files(&folder)?;
        paths.sort_unstable_by(|left, right| right.cmp(left));
        let visible = paths
            .iter()
            .filter(|path| {
                before.is_none_or(|cursor| {
                    path.file_stem()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name < cursor)
                })
            })
            .take(HISTORY_PAGE + 1)
            .collect::<Vec<_>>();
        let mut runs = Vec::new();
        for path in visible.iter().take(HISTORY_PAGE) {
            if let Some(run) = read_json(path)? {
                runs.push(run);
            }
        }
        let next = if visible.len() > HISTORY_PAGE {
            visible[HISTORY_PAGE - 1]
                .file_stem()
                .and_then(|name| name.to_str())
                .map(str::to_owned)
        } else {
            None
        };
        Ok(RunPage { runs, next })
    }

    async fn run(
        &self,
        workspace: &Workspace,
        previews: &DevPreviews,
        id: &str,
    ) -> Result<SavedRun, String> {
        let _lease = self.acquire(workspace.path())?;
        let (definition, launch) = {
            let _lock = self.storage.lock().expect("saved scenarios");
            let definition =
                read_definition(workspace, id)?.ok_or("The saved scenario is unavailable.")?;
            let launch = read_json::<PreviewLaunch>(&self.approval_path(workspace, id)?)?;
            (definition, launch)
        };
        let session = previews.running_session(workspace, launch.as_ref());
        if session.is_none() && launch.is_none() {
            return Err("Start the project's preview once to run this scenario.".into());
        }
        // A managed preview can only have been started with an approved command.
        // Store that local approval when a copied scenario is first run on this machine.
        if launch.is_none()
            && let Some(known) = session
                .as_deref()
                .and_then(|session| previews.session_launch(session, workspace))
        {
            let _lock = self.storage.lock().expect("saved scenarios");
            let path = self.approval_path(workspace, id)?;
            if read_json::<PreviewLaunch>(&path)?.is_none() {
                write_json(&path, &known)?;
            }
        }
        let started_at = timestamp();
        let unique = tempfile::Builder::new()
            .rand_bytes(24)
            .tempfile()
            .map_err(|error| error.to_string())?;
        let run_id = digest(unique.path().as_os_str().as_encoded_bytes());
        let mut run = SavedRun {
            id: run_id,
            started_at,
            finished_at: None,
            source: "manual".into(),
            attempts: Vec::new(),
        };
        {
            let _lock = self.storage.lock().expect("saved scenarios");
            write_run(workspace, id, &run)?;
        }
        let result = if let Some(session) = session {
            previews
                .run_scenario(&session, workspace, &definition, |_| {})
                .await
        } else {
            let launch = launch.expect("launch was checked");
            run_on_temporary_server(previews, workspace, launch, &definition, &run.id).await
        };
        run.attempts
            .push(SavedAttempt::new(1, &definition, &result));
        run.finished_at = Some(timestamp());
        let _lock = self.storage.lock().expect("saved scenarios");
        write_run(workspace, id, &run)?;
        Ok(run)
    }

    fn acquire(&self, project: &Path) -> Result<ProjectRunLease<'_>, String> {
        if !self
            .active_projects
            .lock()
            .expect("active scenarios")
            .insert(project.into())
        {
            return Err("A saved scenario is already running for this project.".into());
        }
        Ok(ProjectRunLease {
            active: &self.active_projects,
            project: project.into(),
        })
    }
}

struct ProjectRunLease<'a> {
    active: &'a Mutex<HashSet<PathBuf>>,
    project: PathBuf,
}

impl Drop for ProjectRunLease<'_> {
    fn drop(&mut self) {
        self.active
            .lock()
            .expect("active scenarios")
            .remove(&self.project);
    }
}

async fn run_on_temporary_server(
    previews: &DevPreviews,
    workspace: &Workspace,
    launch: PreviewLaunch,
    definition: &PreviewScenario,
    run: &str,
) -> Result<ScenarioReport, String> {
    struct TemporaryPreview<'a>(&'a DevPreviews, String);
    impl Drop for TemporaryPreview<'_> {
        fn drop(&mut self) {
            self.0.remove(&self.1);
        }
    }

    let temporary = TemporaryPreview(previews, format!("saved-scenario-{run}"));
    let result = match previews
        .start(&temporary.1, workspace, launch, &CancellationToken::new())
        .await
    {
        Ok(_) => {
            previews
                .run_scenario(&temporary.1, workspace, definition, |_| {})
                .await
        }
        Err(error) => Err(error),
    };
    previews.stop_session(&temporary.1).await?;
    result
}

fn read_definition(workspace: &Workspace, id: &str) -> Result<Option<PreviewScenario>, String> {
    checked_id(id)?;
    let Some(folder) = workspace.harness_directory(&["scenarios"], false)? else {
        return Ok(None);
    };
    let Some(definition) = read_json::<serde_json::Value>(&folder.join(format!("{id}.json")))?
    else {
        return Ok(None);
    };
    let mut definition = PreviewScenario::parse(&definition.to_string())?;
    definition.repair_on_failure = false;
    if definition_id(&definition)? != id {
        return Err(
            "The saved scenario changed on disk. Save the updated scenario from a new run.".into(),
        );
    }
    Ok(Some(definition))
}

fn write_run(workspace: &Workspace, id: &str, run: &SavedRun) -> Result<(), String> {
    let directory = workspace
        .harness_directory(&["scenario-runs", checked_id(id)?], true)?
        .ok_or("Could not create the scenario history folder.")?;
    write_json(
        &directory.join(format!(
            "{:020}-{}.json",
            run.started_at,
            checked_id(&run.id)?
        )),
        run,
    )
}

fn json_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    fs::read_dir(folder)
        .map_err(|error| error.to_string())?
        .filter_map(|entry| match entry {
            Ok(entry) if entry.path().extension().is_some_and(|ext| ext == "json") => {
                Some(Ok(entry.path()))
            }
            Ok(_) => None,
            Err(error) => Some(Err(error.to_string())),
        })
        .collect()
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Ok(metadata) if metadata.is_file() && metadata.len() <= MAX_RECORD => {}
        Ok(_) => return Err("Expected a regular scenario file within the size limit.".into()),
        Err(error) => return Err(error.to_string()),
    }
    let file = File::open(path).map_err(|error| error.to_string())?;
    serde_json::from_reader(file.take(MAX_RECORD + 1))
        .map(Some)
        .map_err(|error| format!("Could not read the scenario record: {error}"))
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let parent = path.parent().ok_or("Missing scenario folder.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let data = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    if data.len() as u64 > MAX_RECORD {
        return Err("The scenario record exceeded its size limit.".into());
    }
    let file = tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    fs::write(file.path(), data).map_err(|error| error.to_string())?;
    file.persist(path).map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub(super) fn save_project_scenario(
    state: State<'_, AppState>,
    project: PathBuf,
    source: String,
) -> Result<String, String> {
    state
        .scenarios
        .save_source(&registered_workspace(&state, &project)?, &source)
}

#[tauri::command]
pub(super) fn list_project_scenarios(
    state: State<'_, AppState>,
    project: PathBuf,
) -> Result<Vec<SavedScenarioRow>, String> {
    state
        .scenarios
        .entries(&registered_workspace(&state, &project)?, &state.previews)
}

#[tauri::command]
pub(super) fn project_scenario_history(
    state: State<'_, AppState>,
    project: PathBuf,
    id: String,
    before: Option<String>,
) -> Result<RunPage, String> {
    state.scenarios.history(
        &registered_workspace(&state, &project)?,
        &id,
        before.as_deref(),
    )
}

#[tauri::command]
pub(super) async fn run_project_scenario(
    state: State<'_, AppState>,
    project: PathBuf,
    id: String,
) -> Result<SavedRun, String> {
    state
        .scenarios
        .run(
            &registered_workspace(&state, &project)?,
            &state.previews,
            &id,
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpListener, TcpStream};

    #[tokio::test]
    #[ignore = "requires installed Python 3 and Chrome or Chromium"]
    async fn saved_scenarios_survive_restart_and_run_with_the_locally_approved_launcher() {
        let project = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(project.path()).unwrap();
        let page = project.path().join("receipt.html");
        fs::write(&page, "<h1>Incorrect heading</h1>").unwrap();
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let launch = PreviewLaunch {
            executable: which::which("python3").unwrap(),
            args: vec![
                "-m".into(),
                "http.server".into(),
                port.to_string(),
                "--bind".into(),
                "127.0.0.1".into(),
            ],
            port,
            path: "/receipt.html".into(),
        };
        let previews = DevPreviews::default();
        previews
            .start(
                "chat",
                &workspace,
                launch.clone(),
                &CancellationToken::new(),
            )
            .await
            .unwrap();
        let scenario = PreviewScenario::parse(
            r#"{
            "title":"Receipt", "viewport":"mobile", "repair_on_failure":false,
            "steps":[{"action":"assert_text","selector":"h1","text":"Receipt ready"}]
        }"#,
        )
        .unwrap();
        let library = ScenarioLibrary::new(data.path());
        let source = source_key("chat", "turn", "receipt");
        let first = previews
            .run_scenario("chat", &workspace, &scenario, |_| {})
            .await;
        assert!(!first.as_ref().unwrap().passed);
        assert!(
            !library
                .record_agent_attempt(AgentAttempt {
                    source: &source,
                    workspace: &workspace,
                    scenario: &scenario,
                    attempt: 1,
                    started_at: timestamp(),
                    launch: Some(launch.clone()),
                    result: &first,
                })
                .unwrap()
        );
        assert!(library.entries(&workspace, &previews).unwrap().is_empty());
        let id = library.save_source(&workspace, &source).unwrap();
        assert_eq!(library.save_source(&workspace, &source).unwrap(), id);
        let definition = read_definition(&workspace, &id).unwrap().unwrap();
        assert_eq!(definition.path.as_deref(), Some("/receipt.html"));

        fs::write(&page, "<h1>Receipt ready</h1>").unwrap();
        let second = previews
            .run_scenario("chat", &workspace, &scenario, |_| {})
            .await;
        assert!(second.as_ref().unwrap().passed);
        assert!(
            library
                .record_agent_attempt(AgentAttempt {
                    source: &source,
                    workspace: &workspace,
                    scenario: &scenario,
                    attempt: 2,
                    started_at: timestamp(),
                    launch: Some(launch),
                    result: &second,
                })
                .unwrap()
        );
        previews.stop_session("chat").await.unwrap();
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());

        let restarted = ScenarioLibrary::new(data.path());
        let new_previews = DevPreviews::default();
        assert!(restarted.entries(&workspace, &new_previews).unwrap()[0].runnable);
        let run = restarted.run(&workspace, &new_previews, &id).await.unwrap();
        assert_eq!(run.source, "manual");
        assert!(run.attempts[0].passed);
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());

        let history = restarted.history(&workspace, &id, None).unwrap().runs;
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].id, run.id);
        assert_eq!(history[1].id, source);
        assert_eq!(history[1].attempts.len(), 2);
        for attempt in history.iter().flat_map(|run| &run.attempts) {
            let path = attempt.steps.last().unwrap().screenshot.as_ref().unwrap();
            let bytes = fs::read(workspace.artifact_file(Path::new(path)).unwrap()).unwrap();
            assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 390);
        }

        let fresh_data = tempfile::tempdir().unwrap();
        let imported = ScenarioLibrary::new(fresh_data.path());
        assert!(!imported.entries(&workspace, &new_previews).unwrap()[0].runnable);
        let unavailable = imported.run(&workspace, &new_previews, &id).await;
        assert!(
            matches!(unavailable, Err(error) if error.contains("Start the project's preview once"))
        );
    }
}
