use std::{
    collections::{BTreeMap, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    sync::{Notify, mpsc},
};
use tokio_util::sync::CancellationToken;

use crate::{
    Host, Permission, ToolCall, ToolSpec, Workspace,
    tool_result::{ToolFailure, request_approval},
    workspace::resolve_project_command,
};

#[cfg(unix)]
mod worker;

const LIMIT: usize = 32;
const SESSION_LIMIT: usize = 4;
const OUTPUT_LIMIT: usize = 64;
const INPUT_LIMIT: usize = 8192;
const CHECKPOINT_INTERVAL: Duration = Duration::from_millis(500);
const MAX_RECORD_BYTES: u64 = 1024 * 1024;

#[derive(Default)]
pub struct ProjectProcesses(Mutex<Registry>, #[cfg(unix)] Option<Arc<worker::Client>>);

#[derive(Default)]
struct Registry {
    next_id: u64,
    processes: BTreeMap<u64, Arc<Process>>,
    directory: Option<PathBuf>,
    _journal_lock: Option<fs::File>,
    storage_error: Option<String>,
    #[cfg(unix)]
    guard_executable: Option<PathBuf>,
}

struct Process {
    session: String,
    workspace: PathBuf,
    executable: String,
    completion_baseline: Option<String>,
    cancel: CancellationToken,
    input: Mutex<Option<mpsc::Sender<String>>>,
    output: Mutex<Output>,
    journal: Mutex<Option<PathBuf>>,
    changed: Notify,
}

#[derive(Default, Deserialize, Serialize)]
struct Output {
    tail: VecDeque<Chunk>,
    cursor: u64,
    outcome: Option<Outcome>,
    #[serde(skip)]
    journal_error: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct Chunk {
    cursor: u64,
    stream: Stream,
    text: String,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Stream {
    Stdout,
    Stderr,
}

#[derive(Deserialize, Serialize)]
struct Record<S, P, O> {
    session: S,
    workspace: P,
    executable: S,
    output: O,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    completion_baseline: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Outcome {
    Exited { exit_code: Option<i32> },
    Stopped,
    TimedOut,
    Interrupted,
    Failed { message: String },
}

impl Process {
    fn running(&self) -> bool {
        self.output
            .lock()
            .expect("process output")
            .outcome
            .is_none()
    }

    fn push(&self, stream: Stream, text: String) {
        let mut output = self.output.lock().expect("process output");
        output.cursor += 1;
        let cursor = output.cursor;
        output.tail.push_back(Chunk {
            cursor,
            stream,
            text,
        });
        if output.tail.len() > OUTPUT_LIMIT {
            output.tail.pop_front();
        }
        self.changed.notify_waiters();
    }

    fn snapshot(&self, id: u64, after: u64) -> (bool, String) {
        let output = self.output.lock().expect("process output");
        let chunks: Vec<_> = output
            .tail
            .iter()
            .filter(|chunk| chunk.cursor > after)
            .take(4)
            .collect();
        let cursor = chunks.last().map_or(output.cursor, |chunk| chunk.cursor);
        let truncated = output
            .tail
            .front()
            .is_some_and(|chunk| chunk.cursor > after.saturating_add(1));
        let running = output.outcome.is_none();
        let changed = !running || cursor != after;
        (changed, json!({
            "process_id": id, "cursor": cursor, "more": cursor < output.cursor, "truncated": truncated,
            "status": output.outcome.as_ref().map_or_else(|| json!({"state":"running"}), |outcome| json!(outcome)),
            "output": chunks, "journal_error": output.journal_error,
            "completion_baseline": self.completion_baseline,
        }).to_string())
    }
    fn checkpoint(&self, previous: Option<u64>, outcome: Option<Outcome>) -> io::Result<u64> {
        let journal = self.journal.lock().expect("process journal");
        let mut output = self.output.lock().expect("process output");
        if let Some(outcome) = outcome {
            output.outcome = Some(outcome);
        }
        let Some(path) = journal.as_ref() else {
            return Ok(output.cursor);
        };
        if previous == Some(output.cursor) {
            return Ok(output.cursor);
        }
        let result = (|| {
            let mut file =
                tempfile::NamedTempFile::new_in(path.parent().expect("process journal parent"))?;
            serde_json::to_writer(
                &mut file,
                &Record {
                    session: self.session.as_str(),
                    workspace: self.workspace.as_path(),
                    executable: self.executable.as_str(),
                    output: &*output,
                    completion_baseline: self.completion_baseline.clone(),
                },
            )?;
            file.persist(path)?;
            Ok(())
        })();
        output.journal_error = result
            .as_ref()
            .err()
            .map(|error: &io::Error| error.to_string());
        result.map(|()| output.cursor)
    }

    fn forget(&self) -> io::Result<()> {
        let mut journal = self.journal.lock().expect("process journal");
        if let Some(path) = journal.as_ref() {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        journal.take();
        self.cancel.cancel();
        Ok(())
    }
}

impl ProjectProcesses {
    pub fn restore(directory: PathBuf) -> Self {
        Self::open_local(directory).unwrap_or_else(|error| {
            let mut manager = Self::default();
            manager
                .0
                .get_mut()
                .expect("project processes")
                .storage_error = Some(error.to_string());
            manager
        })
    }

    fn open_local(directory: PathBuf) -> io::Result<Self> {
        let mut manager = Self::default();
        manager.0 = Mutex::new(Self::read_journal(directory)?);
        Ok(manager)
    }

    pub fn desktop(directory: PathBuf) -> Self {
        #[cfg(unix)]
        {
            Self(Mutex::default(), Some(Arc::new(worker::Client(directory))))
        }
        #[cfg(not(unix))]
        {
            Self::restore(directory)
        }
    }

    #[cfg(unix)]
    pub async fn run_desktop_worker(directory: PathBuf) -> io::Result<()> {
        worker::serve(directory, Some(std::env::current_exe()?)).await
    }

    #[cfg(unix)]
    pub fn run_command_guard() -> io::Result<()> {
        worker::guard_main()
    }

    #[cfg(unix)]
    fn has_running_commands(&self) -> bool {
        self.0
            .lock()
            .expect("project processes")
            .processes
            .values()
            .any(|process| process.running())
    }

    fn read_journal(directory: PathBuf) -> io::Result<Registry> {
        fs::create_dir_all(&directory)?;
        let lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("lock"))?;
        // A concurrent fork can retain the previous owner's file descriptor
        // until exec. Never bypass a live worker or guard's exclusive lease.
        for attempt in 0..=10 {
            match lock.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::WouldBlock) if attempt < 10 => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(fs::TryLockError::WouldBlock) => return Err(io::ErrorKind::WouldBlock.into()),
                Err(fs::TryLockError::Error(error)) => return Err(error),
            }
        }
        let mut records = BTreeMap::new();
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let path = entry.path();
            let Some(id) = path
                .file_stem()
                .and_then(|name| name.to_str())
                .and_then(|name| name.parse::<u64>().ok())
                .filter(|id| {
                    path.extension().is_some_and(|ext| ext == "json")
                        && path.file_name().unwrap() == format!("{id}.json").as_str()
                })
            else {
                continue;
            };
            if entry.file_type()?.is_file() {
                records.insert(id, path);
            }
        }
        let mut registry = Registry {
            next_id: records.keys().next_back().copied().unwrap_or_default(),
            directory: Some(directory),
            _journal_lock: Some(lock),
            ..Registry::default()
        };
        for (index, (id, path)) in records.into_iter().rev().enumerate() {
            if index >= LIMIT {
                fs::remove_file(path)?;
                continue;
            }
            use std::io::Read;
            let file = fs::File::open(&path)?;
            let Ok(record) = serde_json::from_reader::<_, Record<String, PathBuf, Output>>(
                file.take(MAX_RECORD_BYTES),
            ) else {
                continue;
            };
            let mut output = record.output;
            let interrupted = output.outcome.is_none();
            if interrupted {
                output.outcome = Some(Outcome::Interrupted);
            }
            let process = Arc::new(Process {
                session: record.session,
                workspace: record.workspace,
                executable: record.executable,
                completion_baseline: record.completion_baseline,
                cancel: CancellationToken::new(),
                input: Mutex::default(),
                output: Mutex::new(output),
                journal: Mutex::new(Some(path)),
                changed: Notify::new(),
            });
            if interrupted {
                let _ = process.checkpoint(None, None);
            }
            registry.processes.insert(id, process);
        }
        Ok(registry)
    }

    pub fn forget_session(&self, session: &str) -> Result<(), String> {
        #[cfg(unix)]
        if let Some(client) = &self.1 {
            return client
                .call(session, Path::new(""), Operation::ForgetSession)
                .map(|_| ())
                .map_err(|error| error.detail);
        }

        let mut registry = self.0.lock().expect("project processes");
        let ids: Vec<_> = registry
            .processes
            .iter()
            .filter_map(|(&id, process)| (process.session == session).then_some(id))
            .collect();
        for id in ids {
            registry.processes[&id]
                .forget()
                .map_err(|error| error.to_string())?;
            registry.processes.remove(&id);
        }
        Ok(())
    }

    pub fn busy_elsewhere(&self, session: &str, workspace: &Path) -> bool {
        #[cfg(unix)]
        if let Some(client) = &self.1 {
            return client
                .call(session, workspace, Operation::BusyElsewhere)
                .map_or(true, |value| value == "true");
        }

        self.0
            .lock()
            .expect("project processes")
            .processes
            .values()
            .any(|process| {
                process.session != session
                    && (process.workspace.starts_with(workspace)
                        || workspace.starts_with(&process.workspace))
                    && process.running()
            })
    }

    pub fn session_running(&self, session: &str) -> bool {
        #[cfg(unix)]
        if let Some(client) = &self.1 {
            return client
                .call(session, Path::new(""), Operation::SessionRunning)
                .map_or(true, |value| value == "true");
        }

        self.0
            .lock()
            .expect("project processes")
            .processes
            .values()
            .any(|process| process.session == session && process.running())
    }

    pub fn stop_session(&self, session: &str) {
        #[cfg(unix)]
        if let Some(client) = &self.1 {
            let _ = client.call(session, Path::new(""), Operation::StopSession);
            return;
        }

        for process in self.0.lock().expect("project processes").processes.values() {
            if process.session == session {
                process.cancel.cancel();
            }
        }
    }

    fn get(&self, session: &str, workspace: &Path, id: u64) -> Result<Arc<Process>, ToolFailure> {
        self.0
            .lock()
            .expect("project processes")
            .processes
            .get(&id)
            .filter(|process| process.session == session && process.workspace == workspace)
            .cloned()
            .ok_or_else(|| {
                "No such process in this chat and project. Use list_project_processes.".into()
            })
    }

    fn start(
        &self,
        session: &str,
        workspace: &Path,
        args: Start,
        executable: &Path,
        completion_baseline: Option<String>,
        cancel: &CancellationToken,
    ) -> Result<u64, ToolFailure> {
        let mut registry = self.0.lock().expect("project processes");
        if cancel.is_cancelled() {
            return Err(ToolFailure::canceled());
        }
        if registry
            .processes
            .values()
            .filter(|p| p.session == session && p.running())
            .count()
            >= SESSION_LIMIT
        {
            return Err("This chat already has four running commands.".into());
        }
        if registry.processes.values().any(|p| {
            p.session != session
                && (p.workspace.starts_with(workspace) || workspace.starts_with(&p.workspace))
                && p.running()
        }) {
            return Err("Another chat has a running command in this project.".into());
        }
        if let Some(error) = &registry.storage_error {
            return Err(format!("Project command history is unavailable: {error}").into());
        }
        if registry.processes.len() >= LIMIT {
            let oldest_done = registry
                .processes
                .iter()
                .find(|(_, p)| !p.running())
                .map(|(&id, _)| id)
                .ok_or("Too many running commands.")?;
            registry.processes[&oldest_done]
                .forget()
                .map_err(|error| error.to_string())?;
            registry.processes.remove(&oldest_done);
        }
        let id = registry
            .next_id
            .checked_add(1)
            .ok_or("No more project command IDs are available.")?;
        let (sender, receiver) = mpsc::channel(8);
        let process = Arc::new(Process {
            session: session.into(),
            workspace: workspace.into(),
            executable: args.executable,
            completion_baseline,
            cancel: CancellationToken::new(),
            changed: Notify::new(),
            input: Mutex::new(args.interactive.then_some(sender)),
            output: Mutex::default(),
            journal: Mutex::new(
                registry
                    .directory
                    .as_ref()
                    .map(|directory| directory.join(format!("{id}.json"))),
            ),
        });
        process
            .checkpoint(None, None)
            .map_err(|error| error.to_string())?;
        registry.next_id = id;
        let mut command =
            crate::workspace::project_child(executable, &args.args, workspace, args.interactive);
        #[cfg(unix)]
        let guard = if let Some(executable) = &registry.guard_executable {
            let lease = registry
                ._journal_lock
                .as_ref()
                .expect("worker journal lease");
            match worker::Guard::spawn(executable, lease) {
                Ok(guard) => {
                    command.process_group(guard.group());
                    Some(guard)
                }
                Err(error) => {
                    let _ = process.forget();
                    return Err(format!("Could not guard project command: {error}").into());
                }
            }
        } else {
            None
        };
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                let _ = process.forget();
                return Err(error.to_string().into());
            }
        };
        let stdin = child.stdin.take();
        registry.processes.insert(id, process.clone());
        tokio::spawn(run(
            child,
            stdin,
            receiver,
            process,
            Duration::from_secs(args.timeout_seconds),
            #[cfg(unix)]
            guard,
        ));
        Ok(id)
    }
}

impl Drop for ProjectProcesses {
    fn drop(&mut self) {
        for process in self
            .0
            .get_mut()
            .expect("project processes")
            .processes
            .values()
        {
            process.cancel.cancel();
        }
    }
}

async fn drain(
    mut reader: impl AsyncRead + Unpin,
    stream: Stream,
    process: &Process,
) -> std::io::Result<()> {
    let mut buffer = [0; 2048];
    loop {
        let bytes = reader.read(&mut buffer).await?;
        if bytes == 0 {
            return Ok(());
        }
        process.push(
            stream,
            String::from_utf8_lossy(&buffer[..bytes]).into_owned(),
        );
    }
}

async fn run(
    mut child: tokio::process::Child,
    stdin: Option<tokio::process::ChildStdin>,
    mut receiver: mpsc::Receiver<String>,
    process: Arc<Process>,
    timeout: Duration,
    #[cfg(unix)] guard: Option<worker::Guard>,
) {
    let group = child.id();
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let write = async move {
        if let Some(mut stdin) = stdin {
            while let Some(text) = receiver.recv().await {
                if stdin.write_all(text.as_bytes()).await.is_err() {
                    break;
                }
            }
        }
    };
    tokio::pin!(write);
    let mut input_closed = false;
    let mut interval = tokio::time::interval(CHECKPOINT_INTERVAL);
    let mut persisted_cursor = Some(0);
    let wait = async {
        tokio::try_join!(
            child.wait(),
            drain(stdout, Stream::Stdout, &process),
            drain(stderr, Stream::Stderr, &process),
        )
        .map(|(status, (), ())| status)
    };
    let outcome = tokio::select! {
        biased;
        _ = process.cancel.cancelled() => Outcome::Stopped,
        result = tokio::time::timeout(timeout, async {
            tokio::pin!(wait);
            loop {
                tokio::select! {
                    result = &mut wait => break result,
                    _ = interval.tick() => {
                        if let Ok(cursor) = process.checkpoint(persisted_cursor, None) {
                            persisted_cursor = Some(cursor);
                        }
                    }
                    _ = &mut write, if !input_closed => input_closed = true,
                }
            }
        }) => match result {
            Ok(Ok(status)) => Outcome::Exited { exit_code: status.code() },
            Ok(Err(error)) => Outcome::Failed { message: error.to_string() },
            Err(_) => Outcome::TimedOut,
        },
    };
    let completed = matches!(outcome, Outcome::Exited { .. });
    #[cfg(unix)]
    let guarded = match guard {
        Some(guard) => {
            guard.finish(completed).await;
            if !completed {
                let _ = child.kill().await;
            }
            true
        }
        None => false,
    };
    #[cfg(not(unix))]
    let guarded = false;
    if !completed && !guarded {
        crate::workspace::terminate_project_child(&mut child, group).await;
    }
    process.input.lock().expect("process input").take();
    let _ = process.checkpoint(None, Some(outcome));
    process.changed.notify_waiters();
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Start {
    executable: String,
    args: Vec<String>,
    timeout_seconds: u64,
    #[serde(default)]
    interactive: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    process_id: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Read {
    process_id: u64,
    #[serde(default)]
    after: u64,
    #[serde(default)]
    wait_ms: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Input {
    process_id: u64,
    text: Option<String>,
    #[serde(default)]
    close: bool,
}

#[derive(Deserialize, Serialize)]
enum Operation {
    Start {
        args: Start,
        executable: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        completion_baseline: Option<String>,
    },
    List,
    Read(Read),
    InputCommand(u64),
    Write(Input),
    Stop(u64),
    BusyElsewhere,
    SessionRunning,
    StopSession,
    ForgetSession,
}

impl Operation {
    #[cfg(unix)]
    fn mutating(&self) -> bool {
        matches!(
            self,
            Self::Start { .. }
                | Self::Write(_)
                | Self::Stop(_)
                | Self::StopSession
                | Self::ForgetSession
        )
    }
}

impl ProjectProcesses {
    async fn dispatch(
        &self,
        session: &str,
        root: &Path,
        operation: Operation,
        cancel: &CancellationToken,
    ) -> Result<String, ToolFailure> {
        if cancel.is_cancelled() {
            return Err(ToolFailure::canceled());
        }
        #[cfg(unix)]
        if let Some(client) = &self.1 {
            let client = client.clone();
            let session = session.to_owned();
            let root = root.to_path_buf();
            let read = !operation.mutating();
            let job = tokio::task::spawn_blocking(move || client.call(&session, &root, operation));
            return if read {
                tokio::select! {
                    _ = cancel.cancelled() => Err(ToolFailure::canceled()),
                    result = job => result.map_err(|error| error.to_string())?,
                }
            } else {
                job.await.map_err(|error| error.to_string())?
            };
        }
        self.execute_local(session, root, operation, cancel).await
    }

    async fn execute_local(
        &self,
        session: &str,
        root: &Path,
        operation: Operation,
        cancel: &CancellationToken,
    ) -> Result<String, ToolFailure> {
        match operation {
            Operation::Start { args, executable, completion_baseline } => {
                let id = self.start(session, root, args, &executable, completion_baseline, cancel)?;
                Ok(json!({"process_id": id, "cursor":0}).to_string())
            }
            Operation::List => {
                let processes = self.0.lock().expect("project processes");
                if let Some(error) = &processes.storage_error {
                    return Err(format!("Project command history is unavailable: {error}").into());
                }
                Ok(json!(processes.processes.iter().filter(|(_, p)| p.session == session && p.workspace == root)
                    .map(|(id, p)| json!({"process_id": id, "executable": p.executable, "running": p.running()})).collect::<Vec<_>>()).to_string())
            }
            Operation::Read(args) => {
                let process = self.get(session, root, args.process_id)?;
                let changed = process.changed.notified();
                let (ready, snapshot) = process.snapshot(args.process_id, args.after);
                if ready || args.wait_ms == 0 {
                    return Ok(snapshot);
                }
                tokio::select! {
                    _ = cancel.cancelled() => return Err(ToolFailure::canceled()),
                    _ = tokio::time::timeout(Duration::from_millis(args.wait_ms.min(10_000)), changed) => {}
                }
                Ok(process.snapshot(args.process_id, args.after).1)
            }
            Operation::InputCommand(id) => {
                let process = self.get(session, root, id)?;
                if process.input.lock().expect("process input").is_none() {
                    return Err("This process has no open stdin.".into());
                }
                Ok(process.executable.clone())
            }
            Operation::Write(args) => {
                let process = self.get(session, root, args.process_id)?;
                let mut input = process.input.lock().expect("process input");
                let sender = input.as_ref().ok_or("This process has no open stdin.")?;
                if let Some(text) = args.text {
                    sender.try_send(text).map_err(|error| match error {
                        mpsc::error::TrySendError::Full(_) => {
                            "Input queue is full. Read the process output, then try again."
                        }
                        mpsc::error::TrySendError::Closed(_) => {
                            "The process no longer accepts input."
                        }
                    })?;
                }
                if args.close {
                    input.take();
                }
                Ok("Input queued.".into())
            }
            Operation::Stop(id) => {
                let process = self.get(session, root, id)?;
                if !process.running() {
                    return Err(
                        "This command has no live connection. Read its saved status.".into(),
                    );
                }
                process.cancel.cancel();
                Ok("Stop requested. Read the process status to confirm its outcome.".into())
            }
            Operation::BusyElsewhere => Ok(self.busy_elsewhere(session, root).to_string()),
            Operation::SessionRunning => Ok(self.session_running(session).to_string()),
            Operation::StopSession => {
                self.stop_session(session);
                Ok(String::new())
            }
            Operation::ForgetSession => self
                .forget_session(session)
                .map(|()| String::new())
                .map_err(Into::into),
        }
    }
}

pub(crate) fn specs() -> [ToolSpec; 5] {
    [
        ToolSpec {
            name: "start_project_process",
            description: "Start an approved command in the current project and return immediately with a process ID. Use for parallel or interactive tasks. Open stdin only if needed. Regular test evidence still uses run_check.",
            schema: json!({"type":"object","properties":{"executable":{"type":"string"},"args":{"type":"array","items":{"type":"string"}},"timeout_seconds":{"type":"integer","minimum":1,"maximum":3600},"interactive":{"type":"boolean"}},"required":["executable","args","timeout_seconds"],"additionalProperties":false}),
        },
        ToolSpec {
            name: "read_project_process",
            description: "Read output and current status of an existing command. Use the returned cursor to resume, and wait up to 10000 ms for new output. When more is true, read again to drain retained output.",
            schema: json!({"type":"object","properties":{"process_id":{"type":"integer"},"after":{"type":"integer"},"wait_ms":{"type":"integer","maximum":10000}},"required":["process_id"],"additionalProperties":false}),
        },
        ToolSpec {
            name: "write_project_process",
            description: "Send approved text as-is to an interactive command. Include a newline when the program expects one. Set close to send EOF after the text.",
            schema: json!({"type":"object","properties":{"process_id":{"type":"integer"},"text":{"type":"string"},"close":{"type":"boolean"}},"required":["process_id"],"additionalProperties":false}),
        },
        ToolSpec {
            name: "stop_project_process",
            description: "Request stop for one command. Read its status afterward to confirm it stopped.",
            schema: json!({"type":"object","properties":{"process_id":{"type":"integer"}},"required":["process_id"],"additionalProperties":false}),
        },
        ToolSpec {
            name: "list_project_processes",
            description: "Find running and recently finished commands from this chat and project. After an application restart, saved output remains available. An interrupted record has no live connection or confirmed exit status. Do not retry its command automatically.",
            schema: json!({"type":"object","properties":{},"additionalProperties":false}),
        },
    ]
}

pub(crate) fn handles(name: &str) -> bool {
    matches!(
        name,
        "start_project_process"
            | "read_project_process"
            | "write_project_process"
            | "stop_project_process"
            | "list_project_processes"
    )
}

fn parse<T: serde::de::DeserializeOwned>(call: &ToolCall) -> Result<T, ToolFailure> {
    serde_json::from_str(&call.arguments).map_err(|error| error.to_string().into())
}

pub(crate) struct CommandResult {
    pub output: String,
    pub process_id: Option<u64>,
    pub completion_baseline: Option<String>,
}

pub(crate) async fn execute_for_completion(
    workspace: &Workspace,
    call: &ToolCall,
    host: &impl Host,
    cancel: &CancellationToken,
    completion_baseline: Option<String>,
) -> Result<CommandResult, ToolFailure> {
    let (registry, session) = host
        .project_process_scope()
        .ok_or("Managed commands are unavailable here.")?;
    let root = workspace.path();
    let operation = match call.name.as_str() {
        "start_project_process" => {
            let args: Start = parse(call)?;
            if !(1..=3600).contains(&args.timeout_seconds) {
                return Err("Set a timeout between 1 and 3600 seconds.".into());
            }
            let executable = resolve_project_command(&args.executable, &args.args)?;
            request_approval(host, cancel, Permission { title: "Start project command".into(), details: format!(
                "Directory: {}\nExecutable: {}\nArguments: {}\nTimeout: {} seconds\nInteractive input: {}",
                root.display(), executable.display(), json!(args.args), args.timeout_seconds, args.interactive,
            ) }).await?;
            Operation::Start { args, executable, completion_baseline }
        }
        "list_project_processes" => Operation::List,
        "read_project_process" => Operation::Read(parse(call)?),
        "write_project_process" => {
            let args: Input = parse(call)?;
            if let Some(text) = &args.text { crate::workspace::guard_redis(text)?; }
            if args
                .text
                .as_ref()
                .is_some_and(|text| text.len() > INPUT_LIMIT)
                || (args.text.is_none() && !args.close)
            {
                return Err("Supply up to 8192 bytes of text or close stdin.".into());
            }
            let command = registry
                .dispatch(
                    session,
                    root,
                    Operation::InputCommand(args.process_id),
                    cancel,
                )
                .await?;
            request_approval(
                host,
                cancel,
                Permission {
                    title: "Send input to project command".into(),
                    details: format!(
                        "Directory: {}\nCommand: {}\nProcess: {}\nInput: {}\nClose stdin: {}",
                        root.display(),
                        command,
                        args.process_id,
                        json!(args.text),
                        args.close
                    ),
                },
            )
            .await?;
            Operation::Write(args)
        }
        "stop_project_process" => Operation::Stop(parse::<Target>(call)?.process_id),
        _ => unreachable!(),
    };
    let mut output = registry.dispatch(session, root, operation, cancel).await?;
    let mut process_id = None;
    let mut completion_baseline = None;
    if matches!(call.name.as_str(), "start_project_process" | "read_project_process") {
        let mut snapshot: serde_json::Value = serde_json::from_str(&output)
            .map_err(|error| error.to_string())?;
        process_id = snapshot["process_id"].as_u64();
        if let Some(fields) = snapshot.as_object_mut()
            && let Some(baseline) = fields.remove("completion_baseline")
        {
            completion_baseline = baseline.as_str().map(str::to_owned);
            output = snapshot.to_string();
        }
    }
    Ok(CommandResult { output, process_id, completion_baseline })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{Event, Extensions, Message, Provider, Reply, TurnInput, run_session};

    async fn execute(
        workspace: &Workspace,
        call: &ToolCall,
        host: &impl Host,
        cancel: &CancellationToken,
    ) -> Result<String, ToolFailure> {
        execute_for_completion(workspace, call, host, cancel, None).await.map(|result| result.output)
    }

    struct TestHost<'a> {
        processes: &'a ProjectProcesses,
        session: &'a str,
        approve: bool,
    }

    impl Host for TestHost<'_> {
        fn project_process_scope(&self) -> Option<(&ProjectProcesses, &str)> {
            Some((self.processes, self.session))
        }
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool {
            self.approve
        }
    }

    struct Actions(Mutex<VecDeque<Reply>>);
    impl Provider for Actions {
        async fn complete(
            &self,
            _: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            self.0
                .lock()
                .unwrap()
                .pop_front()
                .ok_or_else(|| "Unexpected request".into())
        }
    }

    fn call(name: &str, args: serde_json::Value) -> ToolCall {
        ToolCall {
            id: name.into(),
            name: name.into(),
            arguments: args.to_string(),
        }
    }

    fn start(interactive: bool, script: &str) -> serde_json::Value {
        json!({"executable":"sh","args":["-c",script],"timeout_seconds":10,"interactive":interactive})
    }

    #[tokio::test]
    async fn code_completion_requires_separate_evidence_for_managed_command_edits() {
        use std::os::unix::fs::PermissionsExt;

        for (case, edits, verified) in [
            ("unverified", true, false),
            ("verified", true, true),
            ("interactive", true, false),
            ("read-only", false, false),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let workspace = Workspace::open(directory.path()).unwrap();
            fs::write(directory.path().join("note.txt"), "Old").unwrap();
            let runner = directory.path().join("python3");
            fs::write(&runner, "#!/bin/sh\n[ \"$(cat note.txt)\" = New ] || exit 1\nprintf '1 passed\\n'\n").unwrap();
            fs::set_permissions(&runner, fs::Permissions::from_mode(0o700)).unwrap();
            let registry = ProjectProcesses::default();
            let host = TestHost { processes: &registry, session: case, approve: true };
            let tool = |name, args| Reply { calls: vec![call(name, args)], ..Default::default() };
            let text = |text: &str| Reply { text: text.into(), ..Default::default() };
            let script = match case {
                "interactive" => "read -r value && printf '%s' \"$value\" > note.txt && printf ready",
                "read-only" => "cat note.txt",
                _ => "printf New > note.txt && printf ready",
            };
            let mut replies = VecDeque::from([tool("start_project_process", start(case == "interactive", script))]);
            if case == "interactive" {
                replies.push_back(tool("write_project_process", json!({"process_id":1,"text":"New\n","close":true})));
            }
            replies.push_back(tool("read_project_process", json!({"process_id":1,"after":0,"wait_ms":10000})));
            if verified {
                replies.push_back(tool("run_check", json!({"executable":"env","args":[runner,"-m","pytest"]})));
            }
            replies.push_back(text("Finished the requested operation."));
            if edits && !verified {
                replies.push_back(text("Finished the requested operation."));
            }
            let provider = Actions(Mutex::new(replies));
            let turn = run_session(
                &provider, Some(&workspace), &[],
                TurnInput { id: case.into(), prompt: "Carry out the requested project operation.".into(), plan: false },
                &host, CancellationToken::new(),
                Extensions { verify_code_completion: true, context_window: Some(64_000), ..Default::default() },
            ).await.unwrap();

            assert!(provider.0.lock().unwrap().is_empty(), "{case}");
            assert_eq!(fs::read_to_string(directory.path().join("note.txt")).unwrap(),
                if edits { "New" } else { "Old" }, "{case}");
            assert_eq!(turn.paused, edits && !verified, "{case}");
            let expected = if edits && !verified {
                "no confirmed successful check"
            } else {
                "Finished the requested operation."
            };
            assert!(matches!(turn.messages.last(), Some(Message::Assistant(reply))
                if reply.text.contains(expected)), "{case}");
        }
    }

    #[tokio::test]
    async fn code_completion_rechecks_late_managed_edits_from_the_restored_journal() {
        use std::os::unix::fs::PermissionsExt;

        for case in ["changed", "verified", "read-only", "unavailable"] {
            let directory = tempfile::tempdir().unwrap();
            let workspace = Workspace::open(directory.path()).unwrap();
            let journal = tempfile::tempdir().unwrap();
            let registry = ProjectProcesses::restore(journal.path().into());
            let host = TestHost { processes: &registry, session: case, approve: true };
            fs::write(directory.path().join("note.txt"), "Old").unwrap();
            let runner = directory.path().join("python3");
            fs::write(&runner, "#!/bin/sh\n[ \"$(cat note.txt)\" = New ] || exit 1\nprintf '1 passed\\n'\n").unwrap();
            fs::set_permissions(&runner, fs::Permissions::from_mode(0o700)).unwrap();

            let run = |replies, id| (Actions(Mutex::new(VecDeque::from(replies))), TurnInput {
                id: format!("{case}-{id}"), prompt: "Check the project operation.".into(), plan: false,
            });
            let tool = |name, args| Reply { calls: vec![call(name, args)], ..Default::default() };
            let text = |text: &str| Reply { text: text.into(), ..Default::default() };
            let extensions = || Extensions {
                verify_code_completion: true, context_window: Some(64_000), ..Default::default()
            };
            let script = if case == "read-only" {
                "read -r line && cat note.txt"
            } else {
                "read -r line && printf New > note.txt"
            };
            let (provider, input) = run(vec![
                tool("start_project_process", start(true, script)),
                text("Command started, awaiting input."),
            ], "start");
            let first = run_session(
                &provider, Some(&workspace), &[], input, &host, CancellationToken::new(), extensions(),
            ).await.unwrap();
            assert!(!first.paused, "{case}");
            assert_eq!(fs::read_to_string(directory.path().join("note.txt")).unwrap(), "Old");

            execute(&workspace, &call("write_project_process", json!({
                "process_id":1,"text":"continue\n","close":true
            })), &host, &CancellationToken::new()).await.unwrap();
            let (_, status) = read_until_done(&registry, &workspace, &host, 1).await;
            assert_eq!(status["exit_code"], 0);
            drop(registry);

            if case == "unavailable" {
                // A symlink is a valid snapshot input. Sockets are not.
                std::os::unix::net::UnixListener::bind(directory.path().join("socket")).unwrap();
            }
            let registry = ProjectProcesses::restore(journal.path().into());
            let host = TestHost { processes: &registry, session: case, approve: true };
            let mut replies = vec![tool("read_project_process", json!({"process_id":1}))];
            if case == "verified" {
                replies.push(tool("run_check", json!({"executable":"env","args":[runner,"-m","pytest"]})));
            }
            replies.push(text("The command result is confirmed."));
            let expected = match case {
                "changed" => "no confirmed successful check",
                "unavailable" => "snapshot was unavailable",
                _ => "The command result is confirmed.",
            };
            let pending = matches!(case, "changed" | "unavailable");
            if pending {
                replies.push(text("The command result is confirmed."));
            }
            let (provider, input) = run(replies, "resume");
            let resumed = run_session(
                &provider, Some(&workspace), &[], input, &host, CancellationToken::new(), extensions(),
            ).await.unwrap();
            assert!(provider.0.lock().unwrap().is_empty(), "{case}");
            assert_eq!(resumed.paused, pending, "{case}");
            assert!(matches!(resumed.messages.last(), Some(Message::Assistant(reply))
                if reply.text.contains(expected)), "{case}");
            assert!(resumed.messages.iter().all(|message| !matches!(
                message, Message::Tool { result, .. } if result.contains("completion_baseline")
            )));
        }
    }

    async fn turn(
        workspace: &Workspace,
        host: &TestHost<'_>,
        id: &str,
        calls: Vec<ToolCall>,
    ) -> Vec<String> {
        let provider = Actions(Mutex::new(VecDeque::from([
            Reply {
                calls,
                ..Default::default()
            },
            Reply {
                text: "Done.".into(),
                ..Default::default()
            },
        ])));
        let result = run_session(
            &provider,
            Some(workspace),
            &[],
            TurnInput {
                id: id.into(),
                prompt: "Work with the project commands.".into(),
                plan: false,
            },
            host,
            CancellationToken::new(),
            Extensions {
                context_window: Some(64_000),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        result
            .messages
            .into_iter()
            .filter_map(|message| match message {
                Message::Tool { result, .. } => Some(result),
                _ => None,
            })
            .collect()
    }

    async fn read_until_done(
        registry: &ProjectProcesses,
        workspace: &Workspace,
        host: &TestHost<'_>,
        id: u64,
    ) -> (String, serde_json::Value) {
        let mut output = String::new();
        let mut cursor = 0;
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let read = call(
                    "read_project_process",
                    json!({"process_id":id,"after":cursor,"wait_ms":500}),
                );
                let snapshot: serde_json::Value = serde_json::from_str(
                    &execute(workspace, &read, host, &CancellationToken::new())
                        .await
                        .unwrap(),
                )
                .unwrap();
                for chunk in snapshot["output"].as_array().unwrap() {
                    output.push_str(chunk["text"].as_str().unwrap());
                }
                cursor = snapshot["cursor"].as_u64().unwrap();
                if snapshot["status"]["state"] != "running" && snapshot["more"] == false {
                    assert!(
                        !registry
                            .get(host.session, workspace.path(), id)
                            .unwrap()
                            .running()
                    );
                    return (output, snapshot["status"].clone());
                }
            }
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn disconnected_client_can_rejoin_a_worker_and_write_to_the_original_stdin() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(directory.path()).unwrap();
        let journal = directory.path().join("journal");
        let worker = tokio::spawn(worker::serve(journal.clone(), None));
        tokio::time::timeout(Duration::from_secs(2), async {
            while !journal.join("endpoint").is_file() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let first = ProjectProcesses::desktop(journal.clone());
        let host = TestHost {
            processes: &first,
            session: "original",
            approve: true,
        };
        let cancel = CancellationToken::new();
        let started = execute(
            &workspace,
            &call(
                "start_project_process",
                start(true, "echo original; cat; exit 7"),
            ),
            &host,
            &cancel,
        )
        .await
        .unwrap();
        let id = serde_json::from_str::<serde_json::Value>(&started).unwrap()["process_id"]
            .as_u64()
            .unwrap();
        drop(first);

        let second = ProjectProcesses::desktop(journal);
        let host = TestHost {
            processes: &second,
            session: "original",
            approve: true,
        };
        let other = TestHost {
            session: "other",
            ..host
        };
        let read = call("read_project_process", json!({"process_id":id}));
        assert!(execute(&workspace, &read, &other, &cancel).await.is_err());
        assert!(
            execute(&workspace, &read, &host, &cancel)
                .await
                .unwrap()
                .contains(r#""state":"running""#)
        );
        let input = call(
            "write_project_process",
            json!({"process_id":id,"text":"reconnected\n","close":true}),
        );
        let denied = TestHost {
            approve: false,
            ..host
        };
        assert_eq!(
            execute(&workspace, &input, &denied, &cancel)
                .await
                .unwrap_err()
                .status,
            crate::ToolStatus::PermissionDenied
        );
        execute(&workspace, &input, &host, &cancel).await.unwrap();
        let mut output = String::new();
        let mut cursor = 0;
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let read = call(
                    "read_project_process",
                    json!({"process_id":id,"after":cursor,"wait_ms":500}),
                );
                let snapshot: serde_json::Value = serde_json::from_str(
                    &execute(&workspace, &read, &host, &cancel).await.unwrap(),
                )
                .unwrap();
                for chunk in snapshot["output"].as_array().unwrap() {
                    output.push_str(chunk["text"].as_str().unwrap());
                }
                cursor = snapshot["cursor"].as_u64().unwrap();
                if snapshot["status"]["state"] != "running" && snapshot["more"] == false {
                    assert_eq!(snapshot["status"], json!({"state":"exited","exit_code":7}));
                    break;
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(output, "original\nreconnected\n");
        worker.abort();
    }

    #[tokio::test]
    async fn restart_restores_results_and_marks_incomplete_records_without_replaying() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(directory.path()).unwrap();
        let journal = directory.path().join("journal");
        let manager = ProjectProcesses::restore(journal.clone());
        assert!(
            ProjectProcesses::restore(journal.clone())
                .0
                .lock()
                .unwrap()
                .storage_error
                .is_some()
        );
        let host = TestHost {
            processes: &manager,
            session: "original",
            approve: true,
        };
        let started = turn(
            &workspace,
            &host,
            "start",
            vec![call(
                "start_project_process",
                start(
                    false,
                    "printf 'retained stdout'; printf 'retained stderr' >&2; exit 7",
                ),
            )],
        )
        .await;
        let done = serde_json::from_str::<serde_json::Value>(&started[0]).unwrap()["process_id"]
            .as_u64()
            .unwrap();
        let (_, status) = read_until_done(&manager, &workspace, &host, done).await;
        assert_eq!(status, json!({"state":"exited","exit_code":7}));

        // The last snapshot written by a process owner that disappeared before recording an exit.
        let interrupted = done + 1;
        let unfinished = Record {
            completion_baseline: None,
            session: host.session,
            workspace: workspace.path(),
            executable: "sh",
            output: Output {
                cursor: 9,
                tail: VecDeque::from([Chunk {
                    cursor: 9,
                    stream: Stream::Stdout,
                    text: "checkpoint".into(),
                }]),
                ..Output::default()
            },
        };
        let incomplete = journal.join(format!("{interrupted}.json"));
        serde_json::to_writer(fs::File::create(&incomplete).unwrap(), &unfinished).unwrap();
        drop(manager);

        let reopened = ProjectProcesses::restore(journal.clone());
        let host = TestHost {
            processes: &reopened,
            session: "original",
            approve: true,
        };
        let read = |id| call("read_project_process", json!({"process_id":id}));
        let finished: serde_json::Value = serde_json::from_str(
            &execute(&workspace, &read(done), &host, &CancellationToken::new())
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(finished["status"], json!({"state":"exited","exit_code":7}));
        assert_eq!(finished["output"].as_array().unwrap().len(), 2);
        let saved: serde_json::Value = serde_json::from_str(
            &execute(
                &workspace,
                &read(interrupted),
                &host,
                &CancellationToken::new(),
            )
            .await
            .unwrap(),
        )
        .unwrap();
        assert_eq!(saved["status"], json!({"state":"interrupted"}));
        assert_eq!(saved["cursor"], 9);
        assert!(saved["truncated"].as_bool().unwrap());
        assert_eq!(saved["output"][0]["text"], "checkpoint");
        assert!(!reopened.session_running(host.session));
        let other_host = TestHost {
            session: "other",
            ..host
        };
        assert!(
            execute(
                &workspace,
                &read(interrupted),
                &other_host,
                &CancellationToken::new()
            )
            .await
            .is_err()
        );
        let stdin = call(
            "write_project_process",
            json!({"process_id":interrupted,"text":"not sent"}),
        );
        assert!(
            execute(&workspace, &stdin, &host, &CancellationToken::new())
                .await
                .is_err()
        );

        let started = execute(
            &workspace,
            &call("start_project_process", start(false, "exit 0")),
            &host,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        let new_id = serde_json::from_str::<serde_json::Value>(&started).unwrap()["process_id"]
            .as_u64()
            .unwrap();
        assert!(new_id > interrupted);
        let _ = read_until_done(&reopened, &workspace, &host, new_id).await;
        reopened.forget_session(host.session).unwrap();
        assert!(!incomplete.exists());
        drop(reopened);
        let empty = ProjectProcesses::restore(journal);
        assert!(empty.0.lock().unwrap().processes.is_empty());
    }

    #[tokio::test]
    async fn parallel_commands_reconnect_across_turns_and_accept_input() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(directory.path()).unwrap();
        let manager = ProjectProcesses::default();
        let host = TestHost {
            processes: &manager,
            session: "original",
            approve: true,
        };
        let started = turn(
            &workspace,
            &host,
            "start",
            vec![
                call(
                    "start_project_process",
                    start(true, "printf 'ready\\n'; cat; exit 7"),
                ),
                call(
                    "start_project_process",
                    start(false, "printf 'parallel\\n' >&2; sleep 8"),
                ),
            ],
        )
        .await;
        assert_eq!(started.len(), 2);
        let id = |index: usize| {
            serde_json::from_str::<serde_json::Value>(&started[index]).unwrap()["process_id"]
                .as_u64()
                .unwrap()
        };
        let interactive = id(0);
        let parallel = id(1);
        assert_ne!(interactive, parallel);
        assert!(
            manager
                .get(host.session, workspace.path(), interactive)
                .unwrap()
                .running()
        );
        assert!(
            manager
                .get(host.session, workspace.path(), parallel)
                .unwrap()
                .running()
        );
        assert!(manager.busy_elsewhere("other", workspace.path()));
        let other = TestHost {
            processes: &manager,
            session: "other",
            approve: true,
        };
        let wrong_scope = call("read_project_process", json!({"process_id":interactive}));
        assert!(
            execute(&workspace, &wrong_scope, &other, &CancellationToken::new())
                .await
                .is_err()
        );
        let another = tempfile::tempdir().unwrap();
        let another = Workspace::open(another.path()).unwrap();
        assert!(
            execute(&another, &wrong_scope, &host, &CancellationToken::new())
                .await
                .is_err()
        );

        let resumed = turn(
            &workspace,
            &host,
            "continue",
            vec![
                call("list_project_processes", json!({})),
                call(
                    "write_project_process",
                    json!({"process_id":interactive,"text":"hello\n","close":true}),
                ),
                call("stop_project_process", json!({"process_id":parallel})),
            ],
        )
        .await;
        let processes: serde_json::Value = serde_json::from_str(&resumed[0]).unwrap();
        assert_eq!(processes.as_array().unwrap().len(), 2);
        assert_eq!(resumed[1], "Input queued.");
        let (output, status) = read_until_done(&manager, &workspace, &host, interactive).await;
        assert_eq!(output, "ready\nhello\n");
        assert_eq!(status, json!({"state":"exited","exit_code":7}));
        let (_, status) = read_until_done(&manager, &workspace, &host, parallel).await;
        assert_eq!(status, json!({"state":"stopped"}));
    }

    #[tokio::test]
    async fn rejected_command_never_starts_and_cursor_detects_truncation() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let manager = ProjectProcesses::default();
        let host = TestHost {
            processes: &manager,
            session: "reject",
            approve: false,
        };
        let cancel = CancellationToken::new();
        let command = call("start_project_process", start(false, "touch forbidden"));
        assert!(execute(&workspace, &command, &host, &cancel).await.is_err());
        assert!(!workspace.path().join("forbidden").exists());
        assert!(!manager.session_running(host.session));

        let process = Process {
            completion_baseline: None,
            session: "test".into(),
            workspace: workspace.path().into(),
            executable: "fixture".into(),
            cancel,
            input: Mutex::new(None),
            journal: Mutex::default(),
            output: Mutex::default(),
            changed: Notify::new(),
        };
        for _ in 0..(OUTPUT_LIMIT + 10) {
            process.push(Stream::Stdout, "chunk".into());
        }
        let (_, output) = process.snapshot(1, 0);
        let output: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(output["truncated"], true);
        assert_eq!(output["more"], true);
        assert_eq!(output["output"][0]["cursor"], 11);
        assert_eq!(output["cursor"], 14);
    }
}
