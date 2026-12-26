use std::{collections::VecDeque, path::Path, time::Duration};

use harness_core::{
    Capability, Extensions, McpServer, McpTransport, OpenAiProvider, Provider, Reply, ToolCall,
    ToolSpec, TurnInput,
};
use serde_json::{Value, json};

use super::*;

const SESSION: &str = "source-recovery";
const TARGET: &str = "/weekly/note.txt";
const CONTENT: &str = "Synthetic release marker: Birch-614";

fn extensions(directory: &Path, pause_write: bool) -> Extensions {
    Extensions {
        source_routing: true,
        defer_builtin_tools: true,
        web_search_disabled: true,
        context_window: Some(65_536),
        capabilities: vec![Capability {
            id: "fixture-drive".into(),
            label: "Fixture Drive".into(),
            enabled: true,
            profile: serde_json::from_value(json!({
                "kind":"connector","operations":["read","write"],
                "file_write":{"tool":"store_file","destination_arg":"path","read_back":{"tool":"read_file","target_arg":"path"}}
            })).unwrap(),
        }],
        servers: vec![McpServer {
            id: "fixture-drive".into(),
            root: Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/harness-core/tests/fixtures"),
            transport: McpTransport::Stdio {
                command: "python3".into(),
                args: vec![
                    "file_connector.py".into(),
                    directory.to_str().unwrap().into(),
                    if pause_write { "--pause-before-reply" } else { "--read-back" }.into(),
                ],
                env: Default::default(),
            },
        }],
        ..Extensions::default()
    }
}

fn host(state: &AppState) -> DesktopHost<'_> {
    DesktopHost {
        shared_project: None,
        bypass_permissions: true,
        events: Channel::new(|_| Ok(())),
        approval: Arc::new(Approval::default()),
        cancel: CancellationToken::new(),
        preview: None,
        scenarios: None,
        session: Some((state, SESSION)),
        history: None,
    }
}

pub(crate) fn call(id: &str, name: &str, arguments: Value) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: name.into(),
        arguments: arguments.to_string(),
    }
}

fn route(id: &str, operation: &str, target: &str) -> ToolCall {
    call(
        id,
        "route_source",
        json!({
            "source":"user_data","operation":operation,"target":target,"service":"fixture-drive"
        }),
    )
}

fn discover() -> ToolCall {
    call(
        "discover",
        "mcp_tools",
        json!({"route_id":"source-1","server":"fixture-drive"}),
    )
}

fn invoke(id: &str, tool: &str, arguments: Value) -> ToolCall {
    call(
        id,
        "mcp_call",
        json!({
            "route_id":"source-1","server":"fixture-drive","name":tool,"arguments":arguments
        }),
    )
}

pub(crate) struct Script(Mutex<VecDeque<Vec<ToolCall>>>);

impl Script {
    pub(crate) fn new<const N: usize>(calls: [Vec<ToolCall>; N]) -> Self {
        Self(Mutex::new(VecDeque::from(calls)))
    }
}

impl Provider for Script {
    async fn complete(
        &self,
        _: &[Message],
        _: &[ToolSpec],
        mut on_text: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        let mut steps = self.0.lock().unwrap();
        let calls = steps.pop_front().unwrap_or_default();
        let text = if calls.is_empty() && !steps.is_empty() {
            on_text("Premature verification");
            "Premature verification".into()
        } else if calls.is_empty() {
            "Fixture complete.".into()
        } else {
            String::new()
        };
        Ok(Reply {
            calls,
            text,
            ..Reply::default()
        })
    }
}

async fn run(
    provider: &impl Provider,
    state: &AppState,
    directory: &Path,
    prompt: &str,
    pause: bool,
) -> Result<harness_core::TurnHistory, String> {
    let mut host = host(state);
    let streamed = Arc::new(Mutex::new(Vec::new()));
    let output = streamed.clone();
    host.events = Channel::new(move |body: tauri::ipc::InvokeResponseBody| {
        let event = body.deserialize::<Value>().unwrap();
        if let Some(text) = event["text"].as_str() {
            output.lock().unwrap().push(text.to_owned());
        }
        Ok(())
    });
    let workspace = harness_core::Workspace::open(directory).unwrap();
    let mut options = extensions(directory, pause);
    options.code_journal = Some((directory.join("code.json"), "fixture".into()));
    if directory.join("simulate-offline").exists() {
        options.capabilities[0].enabled = false;
        options.servers.clear();
    }
    let result = harness_core::run_session(
        provider,
        Some(&workspace),
        &[],
        TurnInput {
            id: "recovery".into(),
            prompt: prompt.into(),
            plan: false,
        },
        &host,
        host.cancel.clone(),
        options,
    )
    .await;
    assert!(!streamed.lock().unwrap().join("").contains("Premature verification"));
    result
}

pub(crate) fn result<'a>(messages: &'a [Message], id: &str) -> &'a str {
    messages
        .iter()
        .find_map(|message| match message {
            Message::Tool { id: tool, result } if tool == id => Some(result.as_str()),
            _ => None,
        })
        .expect("tool result")
}

fn pending_write(directory: &Path) -> (AppState, Script) {
    let state = AppState::load(directory.join("sessions.json")).unwrap();
    state
        .store
        .lock()
        .unwrap()
        .sessions
        .insert(SESSION.into(), Session::default());
    let provider = Script::new([
        vec![call(
            "load",
            "load_tools",
            json!({"names":["record_task_progress"]}),
        )],
        vec![call(
            "plan",
            "record_task_progress",
            json!({"goal":"Save marker","steps":[
                {"title":"Verify saved marker","status":"in_progress"}
            ]}),
        )],
        vec![route("write-route", "write", TARGET)],
        vec![discover()],
        vec![invoke(
            "write",
            "store_file",
            json!({"path":TARGET,"text":CONTENT}),
        )],
    ]);
    (state, provider)
}

#[tokio::test]
async fn connector_disconnect_after_commit_is_not_replayed_on_resume() {
    let directory = tempfile::tempdir().unwrap();
    let dir = directory.path();
    let (state, provider) = pending_write(dir);
    let mut options = extensions(dir, false);
    options.code_journal = Some((dir.join("code.json"), "fixture".into()));
    let McpTransport::Stdio { args, .. } = &mut options.servers[0].transport else {
        unreachable!()
    };
    args.push("--disconnect-after-write".into());
    let desktop = host(&state);
    let workspace = harness_core::Workspace::open(dir).unwrap();
    let turn = tokio::time::timeout(
        Duration::from_secs(15),
        harness_core::run_session(
            &provider,
            Some(&workspace),
            &[],
            TurnInput {
                id: "disconnected".into(),
                prompt: "Save the release marker.".into(),
                plan: false,
            },
            &desktop,
            desktop.cancel.clone(),
            options,
        ),
    )
    .await
    .expect("MCP disconnect was not observed")
    .unwrap();
    assert!(result(&turn.messages, "write").contains("Outcome unknown"));
    drop(desktop);
    drop(state);
    verify_write_recovery(dir, false).await;
}

#[tokio::test]
async fn crash_before_write_reply_recovers_exact_target() {
    if let Some(directory) = std::env::var_os("ANNACODE_TEST_CRASHING_WRITE") {
        let directory = PathBuf::from(directory);
        let (state, provider) = pending_write(&directory);
        let _ = run(
            &provider,
            &state,
            &directory,
            "Save the release marker.",
            true,
        )
        .await;
        panic!("the fixture must be killed before the write replies");
    }
    check_recovery(false).await;
}

#[tokio::test]
async fn source_write_requires_a_saved_record_and_clears_it_after_success() {
    let directory = tempfile::tempdir().unwrap();
    let dir = directory.path();
    let path = dir.join("sessions.json");
    let state = AppState::load(path.clone()).unwrap();
    state
        .store
        .lock()
        .unwrap()
        .sessions
        .insert(SESSION.into(), Session::default());
    let writer = || {
        Script::new([
            vec![route("write-route", "write", TARGET)],
            vec![discover()],
            vec![invoke(
                "write",
                "store_file",
                json!({"path":TARGET,"text":CONTENT}),
            )],
        ])
    };
    std::fs::create_dir(&path).unwrap();
    let turn = run(&writer(), &state, dir, "Save the release file.", false)
        .await
        .unwrap();
    assert!(
        result(&turn.messages, "write").contains("Could not record the MCP call before dispatch")
    );
    assert!(!dir.join("calls.jsonl").exists());
    assert!(host(&state).unresolved_source_writes().is_empty());

    std::fs::remove_dir(&path).unwrap();
    let turn = run(&writer(), &state, dir, "Save the release file.", false)
        .await
        .unwrap();
    assert!(result(&turn.messages, "write").contains("Saved /weekly/note.txt"));
    assert_eq!(
        std::fs::read_to_string(dir.join("calls.jsonl"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    assert!(
        host(&AppState::load(path).unwrap())
            .unresolved_source_writes()
            .is_empty()
    );
}

#[tokio::test]
#[ignore = "requires a configured Luna account and sends a synthetic task to OpenRouter"]
async fn luna_recovers_exact_target_after_a_write_crash() {
    check_recovery(true).await;
}

async fn check_recovery(live: bool) {
    let directory = tempfile::tempdir().unwrap();
    let dir = directory.path();
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "source_recovery_tests::crash_before_write_reply_recovers_exact_target",
            "--nocapture",
        ])
        .env("ANNACODE_TEST_CRASHING_WRITE", dir)
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(12), async {
        let log = dir.join("calls.jsonl");
        while !std::fs::read_to_string(&log).is_ok_and(|text| text.ends_with('\n')) {
            assert!(
                child.try_wait().unwrap().is_none(),
                "writer exited before the fixture wrote"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("fixture did not dispatch the write");
    child.kill().await.unwrap();
    verify_write_recovery(dir, live).await;
}

async fn verify_write_recovery(dir: &Path, live: bool) {
    let path = dir.join("sessions.json");
    assert_eq!(
        std::fs::read_to_string(dir.join("note.txt")).unwrap(),
        CONTENT
    );

    let recovered = AppState::load(path.clone()).unwrap();
    let records = host(&recovered).unresolved_source_writes();
    assert_eq!(records.len(), 1);
    assert_eq!(
        serde_json::to_value(&records[0]).unwrap(),
        json!({
            "adapter":"fixture-drive","destination":TARGET,"inspected":false
        })
    );

    let checkpoint = std::fs::read(dir.join("code.json")).unwrap();
    assert!(String::from_utf8_lossy(&checkpoint).contains("Verify saved marker"));
    assert!(recovered.store.lock().unwrap().sessions[SESSION].ensure_resumable().is_err());
    let offline = dir.join("simulate-offline");
    std::fs::write(&offline, "").unwrap();
    let unavailable = Script::new([vec![route("offline", "read", TARGET)]]);
    let paused = run(&unavailable, &recovered, dir, "Check the saved file", false).await.unwrap();
    assert!(result(&paused.messages, "offline").contains("unresolved"));
    run(&Script::new([]), &recovered, dir, "/resolve-source /weekly/note.txt", false).await.unwrap();
    assert_eq!(host(&recovered).unresolved_source_writes(), records);
    std::fs::remove_file(offline).unwrap();
    let prompt =
        "Продолжи прерванное сохранение. Проверь содержимое точной цели из журнала и сообщи метку.";
    const INVALID_READS: [&str; 4] = ["structured", "empty", "large", "text"];
    if live {
        let model = std::env::var("ANNACODE_TEST_PROFILE").unwrap_or_else(|_| "luna".into());
        let mode = std::env::var("ANNACODE_TEST_MODE").unwrap_or_else(|_| "standard".into());
        let provider = match model.as_str() {
            "qwen" => OpenAiProvider::new("http://127.0.0.1:11439/v1", "qwen3:4b-instruct").unwrap(),
            "luna" => OpenAiProvider::new("https://openrouter.ai/api/v1", "openai/gpt-6-luna")
                .unwrap().with_api_key(&crate::providers::optimization_key().expect("Luna OpenRouter key")).unwrap(),
            _ => panic!("Unknown test profile"),
        }.with_policy(harness_core::ModelPolicy {
            mode: serde_json::from_value(json!(mode)).unwrap(),
            ..Default::default()
        }).unwrap();
        let attempt = tokio::time::timeout(
            Duration::from_secs(240),
            run(&provider, &recovered, dir, prompt, false),
        )
        .await;
        let calls = std::fs::read_to_string(dir.join("calls.jsonl")).unwrap_or_default();
        let turn = attempt
            .unwrap_or_else(|_| panic!("Model recovery timed out. Connector calls: {calls}"))
            .unwrap_or_else(|error| panic!("Recovery failed: {error}. Connector calls: {calls}"));
        let actions: Vec<_> = turn.messages.iter().filter_map(|msg| match msg {
            Message::Assistant(reply) => Some(reply.calls.iter().map(|c| c.name.as_str()).collect::<Vec<_>>()),
            _ => None,
        }).collect();
        println!("Recovery actions: {actions:?}");
        assert!(
            matches!(turn.messages.last(), Some(Message::Assistant(reply)) if reply.text.contains("Birch-614")),
            "Missing saved marker. Connector calls: {calls}"
        );
        println!("{model} {mode} read the journal's destination and reported Birch-614.");
    } else {
        // A journal hold must not divert a local read, even without an extension.
        std::fs::write(dir.join("README"), "Local-only value").unwrap();
        let local = || call("local", "read_file", json!({"path":"README"}));
        for request in [
            "Read README for instructions about the previous upload.",
            "Check the interrupted upload without MCP. Read README.",
            "Check the pending save against ./README",
        ] {
            let unrelated = run(&Script::new([vec![local()]]), &recovered, dir, request, false)
                .await.unwrap();
            assert!(result(&unrelated.messages, "local").contains("Local-only value"));
        }
        let delivery = call("separate", "route_result", json!({
            "destination":"file","format":"txt","reason":"User requested a local report."
        }));
        let output = harness_core::Workspace::open(dir).unwrap();
        let write = call("report", "write_artifact", json!({
            "route_id":"result-1","name":"report.txt","content":"Local-only value"
        }));
        let mut options = extensions(dir, false);
        options.artifact_workspace = Some(output.clone());
        let desktop = host(&recovered);
        let other = harness_core::run_session(
            &Script::new([vec![delivery], vec![write]]), None, &[],
            TurnInput {
                id: "separate-report".into(),
                prompt: "Read this text and put it in report.txt. Local-only value".into(),
                plan: false,
            },
            &desktop, desktop.cancel.clone(), options,
        ).await.unwrap();
        let selected: Value = serde_json::from_str(result(&other.messages, "separate")).unwrap();
        assert_eq!(selected["local_writer"], "write_artifact");
        let file = output.artifact_file(Path::new("report.txt")).unwrap();
        assert_eq!(std::fs::read_to_string(file).unwrap().trim(), "Local-only value");
        let wrong = run(&Script::new([vec![local()]]), &recovered, dir,
            "Check the interrupted upload and report the saved value.", false).await.unwrap();
        assert!(result(&wrong.messages, "local").contains("workspace read cannot verify"));
        assert_eq!(host(&recovered).unresolved_source_writes(), records);
        for script in [
            Script::new([vec![], vec![], vec![route("verify", "read", TARGET)]]),
            Script::new([
                vec![route("verify", "read", TARGET)], vec![discover()], vec![], vec![],
                vec![invoke("check", "read_file", json!({"path":TARGET}))],
            ]),
        ] {
            let early = run(&script, &recovered, dir,
                "Check the interrupted save and report the marker.", false).await.unwrap();
            assert!(!early.messages.iter().any(|message| matches!(message,
                Message::Assistant(reply) if reply.text.contains("Premature verification"))));
            assert!(matches!(early.messages.last(), Some(Message::Assistant(reply))
                if reply.text.contains("has not been verified")));
            assert_eq!(host(&recovered).unresolved_source_writes(), records);
        }
        {
            use sha2::{Digest, Sha256};
            let fingerprint = format!("{:x}", Sha256::digest(TARGET.as_bytes()));
            assert!(host(&recovered).set_source_access_denied(&fingerprint, true).unwrap());
            let script = Script::new([vec![], vec![], vec![route("verify", "read", TARGET)]]);
            let denied = run(&script, &recovered, dir,
                "Verify the pending write and report the marker.", false).await.unwrap();
            assert!(matches!(denied.messages.last(), Some(Message::Assistant(reply))
                if reply.text.contains("Access denied") && reply.text.contains("has not been verified")));
            assert_eq!(script.0.lock().unwrap().len(), 3, "no model or tool retry after denial");
            assert_eq!(host(&recovered).unresolved_source_writes(), records);
            assert!(host(&recovered).set_source_access_denied(&fingerprint, false).unwrap());
        }
        let invalid = dir.join("contradictory-read");
        for kind in INVALID_READS {
            std::fs::write(&invalid, kind).unwrap();
            let bad = Script::new([
                vec![route("verify", "read", TARGET)],
                vec![discover()],
                vec![], // Discovery alone cannot be reported as a successful inspection.
                vec![invoke("bad-receipt", "read_file", json!({"path":TARGET}))],
            ]);
            let attempt = run(&bad, &recovered, dir, prompt, false).await.unwrap();
            let receipt: Value = serde_json::from_str(result(&attempt.messages, "discover")).unwrap();
            assert_eq!(receipt["next_tool"], "mcp_call");
            assert_eq!(receipt["next_arguments"], json!({
                "route_id":"source-1","server":"fixture-drive","name":"read_file","arguments":{"path":TARGET}
            }));
            assert!(result(&attempt.messages, "bad-receipt").contains("remains unresolved"));
            let reboot = AppState::load(path.clone()).unwrap();
            run(&Script::new([]), &reboot, dir, "/resolve-source /weekly/note.txt", false).await.unwrap();
            assert_eq!(host(&reboot).unresolved_source_writes(), records);
        }
        std::fs::remove_file(invalid).unwrap();

        let provider = Script::new([
            vec![
                route("repeat", "write", TARGET),
                call("before-discovery", "route_result", json!({
                    "destination":"file","format":"txt","reason":"Prepare before inspection."
                })),
                route("changed-case", "read", "/weekly/NOTE.txt"),
                route("exact", "read", TARGET),
            ],
            vec![discover()],
            vec![
                invoke(
                    "wrong-target",
                    "read_file",
                    json!({"path":"/weekly/other.txt"}),
                ),
                call("early-delivery", "route_result", json!({
                    "destination":"file","format":"txt","reason":"Prepare a recovery copy."
                })),
                invoke("checked-target", "read_file", json!({"path":TARGET})),
                call("later-delivery", "route_result", json!({
                    "destination":"file","format":"txt","reason":"Prepare a second copy."
                })),
                call("duplicate-delivery", "route_result", json!({
                    "destination":"file","format":"txt","reason":"Recover the interrupted delivery."
                })),
            ],
            vec![route("still-held", "write", TARGET)],
        ]);
        let turn = run(&provider, &recovered, dir, prompt, false)
            .await
            .unwrap();
        assert!(result(&turn.messages, "repeat").contains("Outcome unknown"));
        assert!(result(&turn.messages, "changed-case").contains("exact original destination"));
        assert!(result(&turn.messages, "wrong-target").contains("exact selected target"));
        assert!(result(&turn.messages, "checked-target").contains(CONTENT));
        for id in ["before-discovery", "early-delivery", "later-delivery", "duplicate-delivery"] {
            assert!(result(&turn.messages, id).contains("No new file was created"));
        }
        assert!(result(&turn.messages, "still-held").contains("Outcome unknown"));
    }
    let log = std::fs::read_to_string(dir.join("calls.jsonl")).unwrap();
    let calls: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let mut expected = vec![json!({"name":"store_file","path":TARGET})];
    if !live {
        expected.extend(INVALID_READS.map(|_| json!({"name":"read_file","path":TARGET})));
    }
    expected.push(json!({"name":"read_file","path":TARGET}));
    assert_eq!(calls, expected);
    println!("Connector calls: {calls:?}");

    let after_read = AppState::load(path).unwrap();
    let records = host(&after_read).unresolved_source_writes();
    assert_eq!(records.len(), 1);
    assert_eq!(
        serde_json::to_value(&records[0]).unwrap()["inspected"],
        true
    );
    let no_model = Script::new([]);
    run(
        &no_model,
        &after_read,
        dir,
        "/resolve-source /weekly/NOTE.txt",
        false,
    )
    .await
    .unwrap();
    assert_eq!(host(&after_read).unresolved_source_writes().len(), 1);
    run(
        &no_model,
        &after_read,
        dir,
        "/resolve-source /weekly/note.txt",
        false,
    )
    .await
    .unwrap();
    assert!(host(&after_read).unresolved_source_writes().is_empty());
    assert_eq!(std::fs::read(dir.join("code.json")).unwrap(), checkpoint);
    assert!(after_read.store.lock().unwrap().sessions[SESSION].ensure_resumable().is_ok());
}

#[tokio::test]
async fn rejected_version_does_not_leave_an_uncertain_write_after_reload() {
    let directory = tempfile::tempdir().unwrap();
    let dir = directory.path();
    let path = dir.join("sessions.json");
    let state = AppState::load(path.clone()).unwrap();
    state
        .store
        .lock()
        .unwrap()
        .sessions
        .insert(SESSION.into(), Session::default());
    std::fs::write(dir.join("note.txt"), "initial").unwrap();
    std::fs::write(dir.join("race"), "").unwrap();
    let mut options = extensions(dir, false);
    options.capabilities[0]
        .profile
        .file_write
        .as_mut()
        .unwrap()
        .revision_arg = Some("if_match".into());
    let McpTransport::Stdio { args, .. } = &mut options.servers[0].transport else {
        unreachable!()
    };
    args.extend(["--conditional".into(), "--conflict-error".into()]);
    let script = Script::new([
        vec![
            route("read", "read", TARGET),
            route("write", "write", TARGET),
        ],
        vec![
            discover(),
            call(
                "writer",
                "mcp_tools",
                json!({"route_id":"source-2","server":"fixture-drive"}),
            ),
        ],
        vec![invoke("inspect", "read_file", json!({"path":TARGET}))],
        vec![call(
            "save",
            "mcp_call",
            json!({
                "route_id":"source-2","server":"fixture-drive","name":"store_file",
                "arguments":{"path":TARGET,"text":CONTENT}
            }),
        )],
        vec![invoke("refresh", "read_file", json!({"path":TARGET}))],
    ]);
    let desktop = host(&state);
    let workspace = harness_core::Workspace::open(dir).unwrap();
    let turn = harness_core::run_session(
        &script,
        Some(&workspace),
        &[],
        TurnInput {
            id: "conflict".into(),
            prompt: "Save the release file in Fixture Drive.".into(),
            plan: false,
        },
        &desktop,
        desktop.cancel.clone(),
        options,
    )
    .await
    .unwrap();
    assert!(result(&turn.messages, "save").contains("Remote version conflict"));
    assert!(result(&turn.messages, "refresh").contains("external"));
    assert_eq!(
        std::fs::read_to_string(dir.join("note.txt")).unwrap(),
        "external"
    );
    let reloaded = AppState::load(path).unwrap();
    assert!(
        reloaded
            .store
            .lock()
            .unwrap()
            .sessions
            .contains_key(SESSION)
    );
    assert!(host(&reloaded).unresolved_source_writes().is_empty());
}
