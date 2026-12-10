use std::{
    collections::{BTreeMap, VecDeque},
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

const LIMIT: usize = 32;
const SESSION_LIMIT: usize = 4;
const OUTPUT_LIMIT: usize = 64;
const INPUT_LIMIT: usize = 8192;

#[derive(Default)]
pub struct ProjectProcesses(Mutex<Registry>);

#[derive(Default)]
struct Registry {
    next_id: u64,
    processes: BTreeMap<u64, Arc<Process>>,
}

struct Process {
    session: String,
    workspace: PathBuf,
    executable: String,
    cancel: CancellationToken,
    input: Mutex<Option<mpsc::Sender<String>>>,
    output: Mutex<Output>,
    changed: Notify,
}

#[derive(Default)]
struct Output {
    tail: VecDeque<Chunk>,
    cursor: u64,
    outcome: Option<Outcome>,
}

#[derive(Serialize)]
struct Chunk {
    cursor: u64,
    stream: &'static str,
    text: String,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Outcome {
    Exited { exit_code: Option<i32> },
    Stopped,
    TimedOut,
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

    fn push(&self, stream: &'static str, text: String) {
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
            "output": chunks,
        }).to_string())
    }
}

impl ProjectProcesses {
    pub fn busy_elsewhere(&self, session: &str, workspace: &Path) -> bool {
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
        self.0
            .lock()
            .expect("project processes")
            .processes
            .values()
            .any(|process| process.session == session && process.running())
    }

    pub fn stop_session(&self, session: &str) {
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
        if registry.processes.len() >= LIMIT {
            let oldest_done = registry
                .processes
                .iter()
                .find(|(_, p)| !p.running())
                .map(|(&id, _)| id);
            registry
                .processes
                .remove(&oldest_done.ok_or("Too many running commands.")?);
        }
        let mut child =
            crate::workspace::project_child(executable, &args.args, workspace, args.interactive)
                .spawn()
                .map_err(|error| error.to_string())?;
        let (sender, receiver) = mpsc::channel(8);
        let stdin = child.stdin.take();
        let process = Arc::new(Process {
            session: session.into(),
            workspace: workspace.into(),
            executable: args.executable,
            cancel: CancellationToken::new(),
            changed: Notify::new(),
            input: Mutex::new(args.interactive.then_some(sender)),
            output: Mutex::default(),
        });
        registry.next_id += 1;
        let id = registry.next_id;
        registry.processes.insert(id, process.clone());
        tokio::spawn(run(
            child,
            stdin,
            receiver,
            process,
            Duration::from_secs(args.timeout_seconds),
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
    stream: &'static str,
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
    let wait = async {
        tokio::try_join!(
            child.wait(),
            drain(stdout, "stdout", &process),
            drain(stderr, "stderr", &process),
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
                    _ = &mut write, if !input_closed => input_closed = true,
                }
            }
        }) => match result {
            Ok(Ok(status)) => Outcome::Exited { exit_code: status.code() },
            Ok(Err(error)) => Outcome::Failed { message: error.to_string() },
            Err(_) => Outcome::TimedOut,
        },
    };
    if !matches!(outcome, Outcome::Exited { .. }) {
        crate::workspace::terminate_project_child(&mut child, group).await;
    }
    process.input.lock().expect("process input").take();
    process.output.lock().expect("process output").outcome = Some(outcome);
    process.changed.notify_waiters();
}

#[derive(Deserialize)]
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    process_id: u64,
    #[serde(default)]
    after: u64,
    #[serde(default)]
    wait_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    process_id: u64,
    text: Option<String>,
    #[serde(default)]
    close: bool,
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
            description: "Find running and recently finished commands from this chat and project, including after reconnecting to the chat.",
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

pub(crate) async fn execute(
    workspace: &Workspace,
    call: &ToolCall,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    let (registry, session) = host
        .project_process_scope()
        .ok_or("Managed commands are unavailable here.")?;
    let root = workspace.path();
    match call.name.as_str() {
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
            if cancel.is_cancelled() {
                return Err(ToolFailure::canceled());
            }
            let id = registry.start(session, root, args, &executable, cancel)?;
            Ok(json!({"process_id": id, "cursor":0}).to_string())
        }
        "list_project_processes" => {
            let processes = registry.0.lock().expect("project processes");
            Ok(json!(processes.processes.iter().filter(|(_, p)| p.session == session && p.workspace == root)
                .map(|(id, p)| json!({"process_id": id, "executable": p.executable, "running": p.running()})).collect::<Vec<_>>()).to_string())
        }
        "read_project_process" => {
            let args: Read = parse(call)?;
            let process = registry.get(session, root, args.process_id)?;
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
        "write_project_process" => {
            let args: Input = parse(call)?;
            let process = registry.get(session, root, args.process_id)?;
            if args
                .text
                .as_ref()
                .is_some_and(|text| text.len() > INPUT_LIMIT)
                || (args.text.is_none() && !args.close)
            {
                return Err("Supply up to 8192 bytes of text or close stdin.".into());
            }
            if process.input.lock().expect("process input").is_none() {
                return Err("This process has no open stdin.".into());
            }
            request_approval(
                host,
                cancel,
                Permission {
                    title: "Send input to project command".into(),
                    details: format!(
                        "Directory: {}\nCommand: {}\nProcess: {}\nInput: {}\nClose stdin: {}",
                        root.display(),
                        process.executable,
                        args.process_id,
                        json!(args.text),
                        args.close,
                    ),
                },
            )
            .await?;
            if cancel.is_cancelled() {
                return Err(ToolFailure::canceled());
            }
            let mut input = process.input.lock().expect("process input");
            let sender = input.as_ref().ok_or("This process has no open stdin.")?;
            if let Some(text) = args.text {
                sender.try_send(text).map_err(|error| match error {
                    mpsc::error::TrySendError::Full(_) => {
                        "Input queue is full. Read the process output, then try again."
                    }
                    mpsc::error::TrySendError::Closed(_) => "The process no longer accepts input.",
                })?;
            }
            if args.close {
                input.take();
            }
            Ok("Input queued.".into())
        }
        "stop_project_process" => {
            let args: Target = parse(call)?;
            registry
                .get(session, root, args.process_id)?
                .cancel
                .cancel();
            Ok("Stop requested. Read the process status to confirm its outcome.".into())
        }
        _ => unreachable!(),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{Event, Extensions, Message, Provider, Reply, TurnInput, run_session};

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
            session: "test".into(),
            workspace: workspace.path().into(),
            executable: "fixture".into(),
            cancel,
            input: Mutex::new(None),
            output: Mutex::default(),
            changed: Notify::new(),
        };
        for _ in 0..(OUTPUT_LIMIT + 10) {
            process.push("stdout", "chunk".into());
        }
        let (_, output) = process.snapshot(1, 0);
        let output: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(output["truncated"], true);
        assert_eq!(output["more"], true);
        assert_eq!(output["output"][0]["cursor"], 11);
        assert_eq!(output["cursor"], 14);
    }
}
