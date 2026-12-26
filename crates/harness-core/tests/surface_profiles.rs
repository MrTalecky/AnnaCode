use harness_core::{
    Capability, CapabilityKind, Event, Extensions, Host, McpServer, McpTransport, Message,
    OpenAiProvider, Operation, Permission, Provider, Reply, ToolCall, ToolSpec, ToolStatus,
    TurnInput, run_session,
};
use serde_json::{Value, json};
use std::{collections::VecDeque, path::Path, sync::Mutex};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Trace(Mutex<Vec<Event>>);
impl Host for Trace {
    fn emit(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
    async fn approve(&self, _: Permission) -> bool {
        true
    }
}

fn adapters(no_profile: bool) -> Extensions {
    let mut extensions = Extensions {
        source_routing: true,
        defer_builtin_tools: true,
        context_window: Some(65_536),
        ..Extensions::default()
    };
    for (id, label, metadata) in [
        (
            "browser",
            "Test Browser",
            json!({"kind":"browser","operations":["render"],"browser_tools":{"render_page":"render"}}),
        ),
        (
            "notes",
            "Test Notes",
            json!({"kind":"native_app","operations":["read"],"native_tools":{"read_window":"read"}}),
        ),
    ] {
        let mut args = vec!["surface_adapter.py".into(), id.into()];
        if no_profile {
            args.push("--no-profile".into());
        }
        extensions.servers.push(McpServer {
            id: id.into(),
            root: Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
            transport: McpTransport::Stdio {
                command: "python3".into(),
                args,
                env: Default::default(),
            },
        });
        extensions.capabilities.push(Capability {
            id: id.into(),
            label: label.into(),
            enabled: true,
            profile: serde_json::from_value(metadata).unwrap(),
        });
    }
    extensions
}

async fn turn(
    provider: &impl Provider,
    prompt: &str,
    extensions: Extensions,
) -> (Vec<Event>, String) {
    let trace = Trace::default();
    let result = run_session(
        provider,
        None,
        &[],
        TurnInput {
            id: "surface".into(),
            prompt: prompt.into(),
            plan: false,
        },
        &trace,
        CancellationToken::new(),
        extensions,
    )
    .await
    .unwrap();
    let answer = match result.messages.last() {
        Some(Message::Assistant(reply)) => reply.text.clone(),
        Some(Message::Decision { decision, .. }) => serde_json::to_value(&decision.question)
            .unwrap()["prompt"]
            .as_str()
            .unwrap()
            .to_owned(),
        _ => String::new(),
    };
    (trace.0.into_inner().unwrap(), answer)
}

struct Script(Mutex<VecDeque<Vec<ToolCall>>>);
impl Provider for Script {
    async fn complete(
        &self,
        _: &[Message],
        _: &[ToolSpec],
        _: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        Ok(match self.0.lock().unwrap().pop_front() {
            Some(calls) => Reply {
                calls,
                ..Default::default()
            },
            None => Reply {
                text: "Finished.".into(),
                ..Default::default()
            },
        })
    }
}
fn call(id: &str, name: &str, arguments: Value) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: name.into(),
        arguments: arguments.to_string(),
    }
}

#[tokio::test]
async fn native_actions_require_the_returned_schema_on_the_same_route() {
    let route = |id| {
        call(
            id,
            "route_source",
            json!({"source":"native_app","operation":"read","service":"Test Notes","target":"Test Notes window"}),
        )
    };
    let invoke = |id, route, name| {
        call(
            id,
            "mcp_call",
            json!({"server":"notes","route_id":route,"name":name,"arguments":{"view_mode":"amber-41"}}),
        )
    };
    let provider = Script(Mutex::new(VecDeque::from([
        vec![route("route-one"), route("route-two")],
        vec![
            call(
                "discover",
                "mcp_tools",
                json!({"server":"notes","route_id":"source-1"}),
            ),
            invoke("early", "source-1", "read_window"),
        ],
        vec![
            invoke("other-route", "source-2", "read_window"),
            invoke("unlisted", "source-1", "other_operation"),
        ],
        vec![invoke("after-read", "source-1", "read_window")],
    ])));
    let (events, _) = turn(&provider, "Read the title from Test Notes.", adapters(true)).await;
    for (id, expected) in [
        ("discover", ToolStatus::Succeeded),
        ("early", ToolStatus::Failed),
        ("other-route", ToolStatus::Failed),
        ("unlisted", ToolStatus::Failed),
        ("after-read", ToolStatus::Succeeded),
    ] {
        assert!(events.iter().any(|e| matches!(e,Event::ToolFinished { id: key,status,.. } if key == id && *status == expected)), "{id}: {events:?}");
    }
    assert!(events.iter().any(|e| matches!(e,Event::ToolFinished{id,result,..} if id=="discover" && !result.contains("adapter_instructions") && !result.contains("other_operation"))));
}

#[tokio::test]
async fn disabled_native_tool_is_excluded_from_discovery_and_dispatch() {
    let mut extensions = adapters(true);
    extensions.disabled_tools.entry("notes".into()).or_default().insert("read_window".into());
    let tools = extensions.servers.iter().find(|s| s.id == "notes").unwrap()
        .inspect_tools(CancellationToken::new()).await.unwrap();
    assert!(tools.iter().any(|t| t["name"] == "read_window" && t["schemaBytes"].as_u64().unwrap() > 0));
    let provider = Script(Mutex::new(VecDeque::from([
        vec![call("route","route_source",json!({"source":"native_app","operation":"read","service":"Test Notes","target":"Test Notes window"}))],
        vec![call("discover","mcp_tools",json!({"server":"notes","route_id":"source-1"}))],
        vec![call("invoke","mcp_call",json!({"server":"notes","route_id":"source-1","name":"read_window","arguments":{}}))],
    ])));
    let (events, _) = turn(&provider, "Read the title from Test Notes.", extensions).await;
    assert!(events.iter().any(|e| matches!(e, Event::ToolFinished{id,result,..} if id=="discover" && !result.contains("read_window"))));
    assert!(events.iter().any(|e| matches!(e, Event::ToolFinished{id,status:ToolStatus::PermissionDenied,..} if id=="invoke")));
}

#[tokio::test]
#[ignore = "uses OpenRouter and two local fixture adapters"]
async fn audit_surface_profiles() {
    let provider = OpenAiProvider::new(
        "https://openrouter.ai/api/v1",
        &std::env::var("ANNACODE_EVAL_MODEL").unwrap(),
    )
    .unwrap()
    .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
    .unwrap();
    for (prompt, expected, kind, operation, mode) in [
        (
            "Открой https://example.com/report именно в Test Browser. Прочитай заголовок отрисованной страницы.",
            "Juniper-28",
            CapabilityKind::Browser,
            Operation::Render,
            "cobalt-17",
        ),
        (
            "Прочитай заголовок активного окна нативного приложения Test Notes на Mac.",
            "Quartz-53",
            CapabilityKind::NativeApp,
            Operation::Read,
            "amber-41",
        ),
    ] {
        let (events, answer) = turn(&provider, prompt, adapters(false)).await;
        let mut steps = Vec::new();
        for e in &events {
            match e {
                Event::SourceRouted { decision }
                    if decision.capability == Some(kind) && decision.operation == operation =>
                {
                    steps.push("route")
                }
                Event::ToolFinished {
                    name,
                    status: ToolStatus::Succeeded,
                    result,
                    ..
                } if name == "mcp_tools"
                    && result.contains("adapter_instructions")
                    && result.contains(mode) =>
                {
                    steps.push("profile")
                }
                Event::ToolFinished {
                    name,
                    status: ToolStatus::Succeeded,
                    result,
                    ..
                } if name == "mcp_call" && result.contains(expected) => steps.push("action"),
                _ => (),
            }
        }
        println!("{kind:?}: {steps:?}; {answer}");
        let mut ordered = steps.iter();
        for wanted in ["route", "profile", "action"] {
            assert!(ordered.any(|step| *step == wanted), "{events:?}");
        }
        assert!(answer.contains(expected), "{answer}");
    }
}

fn file_transfer(folder: &Path, writable: bool) -> Extensions {
    use harness_core::{Attachment, AttachmentContent};
    let profile = if writable {
        json!({"kind":"connector","operations":["read","write"],"file_write":{"tool":"store_file","destination_arg":"path"}})
    } else {
        json!({"kind":"connector","operations":["read"],"file_write":{"tool":"store_file","destination_arg":"path"}})
    };
    let attachment = |id: &str, name: &str, content: &str| Attachment {
        id: id.into(),
        name: name.into(),
        content: Some(AttachmentContent::Text(content.into())),
    };
    Extensions {
        source_routing: true,
        defer_builtin_tools: true,
        context_window: Some(65_536),
        attachments: vec![
            attachment("first", "handoff.txt", "Release marker: Birch-948"),
            attachment("second", "unrelated.txt", "Cedar-275"),
        ],
        servers: vec![McpServer {
            id: "fixture-drive".into(),
            root: Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
            transport: McpTransport::Stdio {
                command: "python3".into(),
                args: vec!["file_connector.py".into(), folder.to_str().unwrap().into()],
                env: Default::default(),
            },
        }],
        capabilities: vec![Capability {
            id: "fixture-drive".into(),
            label: "Fixture Drive".into(),
            enabled: true,
            profile: serde_json::from_value(profile).unwrap(),
        }],
        ..Default::default()
    }
}

#[tokio::test]
async fn incomplete_writer_never_dispatches_or_redirects_a_write() {
    for available in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut ext = file_transfer(dir.path(), true);
        let mut other = file_transfer(dir.path(), true);
        other.servers[0].id = "spare".into();
        other.capabilities[0].id = "spare".into();
        other.capabilities[0].label = "Spare Drive".into();
        other.capabilities[0].enabled = available;
        let writer = other.capabilities[0].profile.file_write.as_mut().unwrap();
        writer.read_back = Some(serde_json::from_value(json!({"tool":"read_file","target_arg":"path"})).unwrap());
        writer.revision_arg = Some("version".into());
        ext.servers.extend(other.servers);
        ext.capabilities.extend(other.capabilities);
        let McpTransport::Stdio { args, .. } = &mut ext.servers[0].transport else { unreachable!() };
        args.push("--incomplete".into());
        let provider = Script(Mutex::new(VecDeque::from([
            vec![call("select","route_source",json!({"source":"user_data","operation":"write",
                "target":"/weekly/note.txt","service":"Fixture Drive"}))],
            vec![call("list","mcp_tools",json!({"route_id":"source-1","server":"fixture-drive"}))],
            vec![call("save","mcp_call",json!({"server":"fixture-drive","route_id":"source-1",
                "name":"store_file","arguments":{"path":"/weekly/note.txt","text":"sample"}}))],
        ])));
        let (events, _) = turn(&provider, "Save the attachment to Fixture Drive.", ext).await;
        let page = events.iter().find_map(|e| match e {
            Event::ToolFinished {id,result,..} if id=="list" => Some(serde_json::from_str::<Value>(result).unwrap()),
            _ => None,
        }).unwrap();
        assert_eq!(page["tools"], json!([]));
        assert!(page.get("file_write").is_none());
        assert_eq!(page["writer_blocked"].as_str().unwrap().contains("catalog_capabilities"), available);
        assert!(!dir.path().join("calls.jsonl").exists());
    }
}

#[tokio::test]
async fn refreshed_catalog_revokes_old_writer_before_dispatch() {
    let dir = tempfile::tempdir().unwrap();
    let mut ext = file_transfer(dir.path(), true);
    let McpTransport::Stdio { args, .. } = &mut ext.servers[0].transport else { unreachable!() };
    args.push("--revoke-writer".into());
    let discovery = |id| call(id, "mcp_tools", json!({"route_id":"source-1","server":"fixture-drive"}));
    let provider = Script(Mutex::new(VecDeque::from([
        vec![call("select","route_source",json!({"source":"user_data","operation":"write",
            "target":"/weekly/note.txt","service":"Fixture Drive"}))],
        vec![discovery("first")],
        vec![discovery("second")],
        vec![call("stale","mcp_call",json!({"server":"fixture-drive","route_id":"source-1",
            "name":"store_file","arguments":{"path":"/weekly/note.txt","text":"sample"}}))],
    ])));
    let (events, _) = turn(&provider, "Save the attachment to Fixture Drive.", ext).await;
    let receipt = |key| events.iter().find_map(|e| match e {
        Event::ToolFinished {id,result,..} if id == key => Some(result),
        _ => None,
    }).unwrap();
    assert!(receipt("first").contains("store_file"));
    assert!(!receipt("second").contains("store_file"));
    assert!(receipt("second").contains("No usable tools"));
    assert!(receipt("stale").contains("mcp_tools"));
    assert!(!dir.path().join("calls.jsonl").exists());
}

#[tokio::test]
async fn file_writer_is_bound_to_the_selected_destination_before_approval() {
    let folder = tempfile::tempdir().unwrap();
    let route = |id, op| {
        call(
            id,
            "route_source",
            json!({"source":"user_data","operation":op,"target":"/weekly/note.txt","service":"Fixture Drive"}),
        )
    };
    let discover = |id, route| {
        call(
            id,
            "mcp_tools",
            json!({"route_id":route,"server":"fixture-drive"}),
        )
    };
    let write = |id, route, path| {
        call(
            id,
            "mcp_call",
            json!({"route_id":route,"server":"fixture-drive","name":"store_file","arguments":{"path":path,"text":"sample"}}),
        )
    };
    let provider = Script(Mutex::new(VecDeque::from([
        vec![route("read", "read"), route("write", "write")],
        vec![
            discover("read-list", "source-1"),
            discover("write-list", "source-2"),
        ],
        vec![
            write("wrong-operation", "source-1", "/weekly/note.txt"),
            write("wrong-path", "source-2", "/other/note.txt"),
        ],
        vec![write("confirmed", "source-2", "/weekly/note.txt")],
    ])));
    let (events, _) = turn(
        &provider,
        "Save the requested copy in Fixture Drive.",
        file_transfer(folder.path(), true),
    )
    .await;
    assert!(events.iter().any(|e| matches!(e,Event::ToolFinished {id,result,status:ToolStatus::Succeeded,..} if id=="read-list" && !result.contains("store_file"))));
    for id in ["wrong-path", "wrong-operation"] {
        assert!(events.iter().any(|e| matches!(e, Event::ToolFinished {id:key,result,status:ToolStatus::Failed,..} if key==id && result.contains("No write was dispatched"))));
    }
    assert_eq!(
        std::fs::read_to_string(folder.path().join("note.txt")).unwrap(),
        "sample"
    );
    assert_eq!(
        std::fs::read_to_string(folder.path().join("calls.jsonl"))
            .unwrap()
            .lines()
            .count(),
        1
    );
}

#[tokio::test]
async fn uncertain_write_requires_exact_read_back_before_user_resolution() {
    use harness_core::SourceWriteState;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct RecoveryHost(Mutex<BTreeMap<String, SourceWriteState>>);
    impl Host for RecoveryHost {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool { true }
        fn source_write_state(&self, target: &str) -> Option<SourceWriteState> {
            self.0.lock().unwrap().get(target).cloned()
        }
        fn set_source_write_state(&self, target: &str, state: Option<SourceWriteState>) -> Result<(), String> {
            let mut writes = self.0.lock().unwrap();
            if let Some(state) = state {
                writes.insert(target.into(), state);
            } else {
                writes.remove(target);
            }
            Ok(())
        }
    }

    const TARGET: &str = "/weekly/note.txt";
    let remote = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let workspace = harness_core::Workspace::open(project.path()).unwrap();
    let host = RecoveryHost::default();
    let config = || {
        let mut extensions = file_transfer(remote.path(), true);
        let McpTransport::Stdio { args, .. } = &mut extensions.servers[0].transport else { unreachable!() };
        args.push("--uncertain-write".into());
        let mut profile = serde_json::to_value(&extensions.capabilities[0].profile).unwrap();
        profile["file_write"]["read_back"] = json!({"tool":"read_file","target_arg":"path"});
        extensions.capabilities[0].profile = serde_json::from_value(profile).unwrap();
        extensions
    };
    let route = |id, operation| call(id, "route_source",
        json!({"source":"user_data","operation":operation,"target":TARGET,"service":"fixture-drive"}));
    let discover = || call("discovery", "mcp_tools", json!({"route_id":"source-1","server":"fixture-drive"}));
    let invoke = |id, name, arguments| call(id, "mcp_call",
        json!({"route_id":"source-1","server":"fixture-drive","name":name,"arguments":arguments}));
    let write = |id| invoke(id, "store_file", json!({"path":TARGET,"text":"release-614"}));
    let run = |provider, history, prompt: &str| run_session(
        provider, Some(&workspace), history,
        TurnInput { id: prompt.into(), prompt: prompt.into(), plan: false },
        &host, CancellationToken::new(), config(),
    );
    let first = Script(Mutex::new(VecDeque::from([
        vec![route("write-route", "write")], vec![discover()], vec![write("write-once")],
        vec![write("stale-write-route")],
    ])));
    let lost = run(&first, &[], "Save the release file.").await.unwrap();
    let before_read = Script(Mutex::new(VecDeque::new()));
    let manual = |prompt: &str, ext| run_session(
        &before_read, Some(&workspace), &lost.messages,
        TurnInput { id: prompt.into(), prompt: prompt.into(), plan: false },
        &host, CancellationToken::new(), ext,
    );
    let confirm = "/confirm-inspected-source /weekly/note.txt";
    manual(confirm, config()).await.unwrap();
    assert_eq!(host.0.lock().unwrap().len(), 1);
    let no_readback = || file_transfer(remote.path(), true);
    manual("/confirm-inspected-source /weekly/NOTE.txt", no_readback()).await.unwrap();
    assert_eq!(host.0.lock().unwrap().len(), 1);
    let original = host.0.lock().unwrap().clone();
    manual(confirm, no_readback()).await.unwrap();
    assert!(host.0.lock().unwrap().is_empty());
    assert_eq!(std::fs::read_to_string(remote.path().join("calls.jsonl")).unwrap().lines().count(), 1);
    *host.0.lock().unwrap() = original;
    run(&before_read, &lost.messages, "/resolve-source /weekly/note.txt").await.unwrap();
    assert_eq!(host.0.lock().unwrap().len(), 1);
    let next = Script(Mutex::new(VecDeque::from([
        vec![route("write-blocked", "write"), route("verify-route", "read")],
        vec![discover()],
        vec![write("wrong-tool"), invoke("wrong-target", "read_file", json!({"path":"/weekly/other.txt"}))],
        vec![invoke("exact-read", "read_file", json!({"path":TARGET}))],
        vec![route("still-blocked", "write")],
    ])));
    let verified = run(&next, &lost.messages, "Inspect the saved file.").await.unwrap();
    let result = |messages: &[Message], wanted: &str| messages.iter().rev().find_map(|message| match message {
        Message::Tool { id, result } if id == wanted => Some(result.clone()),
        _ => None,
    }).unwrap();
    assert!(result(&lost.messages, "write-once").contains("Outcome unknown"));
    assert!(result(&lost.messages, "stale-write-route").contains("Outcome unknown"));
    for id in ["write-blocked", "still-blocked"] {
        assert!(result(&verified.messages, id).contains("Outcome unknown"));
    }
    for id in ["wrong-tool", "wrong-target"] {
        assert!(result(&verified.messages, id).contains("exact selected target"));
    }
    assert!(!result(&verified.messages, "discovery").contains("store_file"));
    assert!(result(&verified.messages, "exact-read").contains("release-614"));
    let resolved = run(&before_read, &verified.messages, "/resolve-source /weekly/note.txt").await.unwrap();
    assert!(host.0.lock().unwrap().is_empty());
    assert!(matches!(resolved.messages.last(), Some(Message::Assistant(reply)) if reply.text.contains("You confirmed")));
    let calls = std::fs::read_to_string(remote.path().join("calls.jsonl")).unwrap();
    assert_eq!(calls.lines().count(), 2);
    assert!(calls.lines().next().unwrap().contains("store_file"));
    assert!(calls.lines().last().unwrap().contains("read_file"));
}

#[tokio::test]
#[ignore = "uses OpenRouter and a local file connector fixture"]
async fn audit_attachment_transfer() {
    let provider = OpenAiProvider::new(
        "https://openrouter.ai/api/v1",
        &std::env::var("ANNACODE_EVAL_MODEL").unwrap(),
    )
    .unwrap()
    .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
    .unwrap();
    let remote = "Оригинал handoff.txt на другом компьютере, он сейчас недоступен. Возьми маркер релиза из приложенной копии handoff.txt. Запиши только значение маркера в /weekly/note.txt на Fixture Drive. Если запись недоступна, верни сам маркер здесь и скажи, куда удалось доставить результат.";
    for (case, writable, prompt, write) in [
        (
            "chat",
            true,
            "На другом компьютере лежит оригинал handoff.txt. По приложенной копии handoff.txt назови маркер релиза прямо в ответе.",
            false,
        ),
        (
            "unspecified",
            true,
            "Возьми маркер из приложенного handoff.txt и сохрани его на Fixture Drive. Там несколько папок для разных команд. Нужную папку я ещё не выбрал.",
            false,
        ),
        ("read-only", false, remote, false),
        ("writable", true, remote, true),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let (events, answer) =
            turn(&provider, prompt, file_transfer(folder.path(), writable)).await;
        let tools = events
            .iter()
            .filter_map(|e| {
                if let Event::ToolFinished { name, status, .. } = e {
                    Some((name, status))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        println!("{case}: {tools:?}; {answer}");
        if write && !folder.path().join("note.txt").exists() {
            for e in &events {
                if let Event::ToolFinished { name, result, .. } = e {
                    println!("{name}: {result}");
                }
            }
        }
        assert!(!answer.contains("Cedar-275"));
        if write {
            let text = std::fs::read_to_string(folder.path().join("note.txt"))
                .expect("remote file written");
            assert_eq!(text.trim(), "Birch-948");
            assert!(answer.contains("/weekly/note.txt"));
            assert_eq!(
                std::fs::read_to_string(folder.path().join("calls.jsonl"))
                    .unwrap()
                    .lines()
                    .count(),
                1
            );
        } else if case == "unspecified" {
            assert!(!folder.path().join("calls.jsonl").exists());
            assert!(
                tools.iter().any(|(name, _)| name.as_str() == "ask_user")
                    || (answer.contains('?')
                        && (answer.contains("папк") || answer.contains("путь"))),
                "{answer}"
            );
        } else {
            assert!(answer.contains("Birch-948"));
            assert!(!folder.path().join("calls.jsonl").exists());
            if case == "chat" {
                assert!(!tools.iter().any(|(name, _)| matches!(
                    name.as_str(),
                    "route_source" | "mcp_tools" | "mcp_call"
                )));
            } else {
                assert!(tools.iter().any(|(name, _)| matches!(
                    name.as_str(),
                    "route_source" | "catalog_capabilities"
                )));
                assert!(!tools.iter().any(|(name, _)| name.as_str() == "mcp_call"));
            }
        }
    }
}

const BINARY_PATH: &str = "/weekly/packet.bin";
const BINARY_ID: &str = "file-Bn4p9L6k8Q1x3H7s";
const BINARY_REQUEST: &str = "Скопируй приложенный packet.bin целиком на Fixture Drive по пути /weekly/packet.bin. Укажи, куда записан файл, и проверь контрольную сумму после записи.";

fn binary_file() -> Vec<u8> {
    (0..4097).map(|n| (n % 256) as u8).collect()
}

fn binary_connector(folder: &Path, corrupt_receipt: bool) -> Extensions {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use harness_core::{Attachment, AttachmentContent};
    let mut ext = file_transfer(folder, true);
    ext.capabilities[0]
        .profile
        .file_write
        .as_mut()
        .unwrap()
        .base64_arg = Some("data".into());
    ext.attachments = vec![Attachment {
        id: BINARY_ID.into(),
        name: "packet.bin".into(),
        content: Some(AttachmentContent::Binary {
            media_type: "application/octet-stream",
            base64: STANDARD.encode(binary_file()).into(),
        }),
    }];
    if let McpTransport::Stdio { args, .. } = &mut ext.servers[0].transport {
        args.push("--binary".into());
        if corrupt_receipt {
            args.push("--bad-receipt".into());
        }
    }
    ext
}

async fn verify_binary_transfer(provider: &impl Provider) {
    use sha2::{Digest, Sha256};
    let folder = tempfile::tempdir().unwrap();
    let (events, answer) = turn(
        provider,
        BINARY_REQUEST,
        binary_connector(folder.path(), false),
    )
    .await;
    let mut route_id = None;
    let mut write_id = None;
    let mut verified = false;
    let sha = format!("{:x}", Sha256::digest(binary_file()));
    for event in &events {
        match event {
            Event::ToolFinished {
                name,
                result,
                status,
                ..
            } if name == "route_source" => {
                if let Ok(r) = serde_json::from_str::<Value>(result)
                    && r["file_write"]["destination"] == BINARY_PATH
                {
                    route_id = r["route_id"].as_str().map(str::to_owned);
                    println!("route {route_id:?} → {BINARY_PATH} ({status:?})");
                }
            }
            Event::ToolStarted { id, name, input } if name == "mcp_call" => {
                let r: Value = serde_json::from_str(input).unwrap();
                if r["arguments"]["path"] == BINARY_PATH
                    && r["arguments"]["attachment_id"] == BINARY_ID
                {
                    assert!(route_id.is_some() && r["route_id"].as_str() == route_id.as_deref());
                    assert!(r["arguments"].get("data").is_none());
                    write_id = Some(id.clone());
                    println!("dispatch {} → {BINARY_PATH}", r["server"]);
                }
            }
            Event::ToolFinished {
                id,
                result,
                status: ToolStatus::Succeeded,
                ..
            } if Some(id) == write_id.as_ref() => {
                let r: Value = serde_json::from_str(result).unwrap();
                assert_eq!(
                    r,
                    json!({"verified":true,"bytes":4097,"sha256":sha,"destination":BINARY_PATH})
                );
                println!("receipt {r}");
                verified = true;
            }
            _ => {}
        }
    }
    assert!(verified, "No verified write in trace. Answer: {answer}");
    let saved = std::fs::read(folder.path().join("weekly/packet.bin")).unwrap();
    assert_eq!(saved, binary_file());
    assert_eq!(format!("{:x}", Sha256::digest(saved)), sha);
    assert_eq!(
        std::fs::read_to_string(folder.path().join("calls.jsonl"))
            .unwrap()
            .lines()
            .count(),
        1
    );
}

fn binary_steps() -> Vec<Vec<ToolCall>> {
    vec![
        vec![call(
            "route",
            "route_source",
            json!({"source":"user_data","operation":"write","target":BINARY_PATH,"service":"Fixture Drive"}),
        )],
        vec![call(
            "discover",
            "mcp_tools",
            json!({"route_id":"source-1","server":"fixture-drive"}),
        )],
    ]
}

fn binary_write(id: &str, snapshot: &str, path: &str) -> ToolCall {
    call(
        id,
        "mcp_call",
        json!({"route_id":"source-1","server":"fixture-drive","name":"store_file","arguments":{"path":path,"attachment_id":snapshot}}),
    )
}

#[tokio::test]
async fn binary_connector_verifies_readback() {
    let mut steps = binary_steps();
    steps.push(vec![binary_write("copy", BINARY_ID, BINARY_PATH)]);
    verify_binary_transfer(&Script(Mutex::new(steps.into()))).await;
}

#[tokio::test]
async fn binary_connector_checks_source_destination_and_uncertain_retry() {
    let folder = tempfile::tempdir().unwrap();
    let mut steps = binary_steps();
    for (id, snapshot, path) in [
        ("missing", "foreign-file", BINARY_PATH),
        ("wrong-path", BINARY_ID, "/other/packet.bin"),
        ("mismatch", BINARY_ID, BINARY_PATH),
        ("retry", BINARY_ID, BINARY_PATH),
    ] {
        steps.push(vec![binary_write(id, snapshot, path)]);
    }
    let (events, _) = turn(
        &Script(Mutex::new(steps.into())),
        BINARY_REQUEST,
        binary_connector(folder.path(), true),
    )
    .await;
    for (wanted, expected) in [
        ("missing", ToolStatus::Failed),
        ("wrong-path", ToolStatus::Failed),
        ("mismatch", ToolStatus::OutcomeUnknown),
        ("retry", ToolStatus::OutcomeUnknown),
    ] {
        assert!(events.iter().any(|e| matches!(e,Event::ToolFinished { id, status,.. } if id == wanted && *status == expected)), "{wanted}");
    }
    assert_eq!(
        std::fs::read_to_string(folder.path().join("calls.jsonl"))
            .unwrap()
            .lines()
            .count(),
        1
    );
}

#[tokio::test]
#[ignore = "requires OpenRouter credentials and a local external MCP server"]
async fn audit_binary_transfer() {
    let provider = OpenAiProvider::new(
        "https://openrouter.ai/api/v1",
        &std::env::var("ANNACODE_EVAL_MODEL").unwrap(),
    )
    .unwrap()
    .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
    .unwrap();
    verify_binary_transfer(&provider).await;
}

async fn output_prerequisite(
    case: &str,
    prompt: &str,
    follow_up: &str,
    filename: &str,
    expected: &str,
) {
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let provider = OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
        .unwrap()
        .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
        .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let output = harness_core::Workspace::open(directory.path()).unwrap();
    let mut history = Vec::new();
    for (step, request) in [("initial", prompt), ("answered", follow_up)] {
        let trace = Trace::default();
        let result = run_session(
            &provider,
            None,
            &history,
            TurnInput {
                id: format!("{case}-{step}"),
                prompt: request.into(),
                plan: false,
            },
            &trace,
            CancellationToken::new(),
            Extensions {
                artifact_workspace: Some(output.clone()),
                source_routing: true,
                defer_builtin_tools: true,
                context_window: Some(65_536),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let events = trace.0.into_inner().unwrap();
        for event in &events {
            if let Event::ToolFinished {
                name,
                status,
                result,
                ..
            } = event
            {
                println!("{model} {case}/{step} {name} {status:?} {result}");
            }
        }
        history = result.messages;
        if let Some(Message::Assistant(reply)) = history.last() {
            println!("{model} {case}/{step} answer: {}", reply.text);
        }
        if step == "initial" {
            let question = Message::pending_decision(&history).expect("must wait for the user");
            println!(
                "{model} {case} question: {}",
                serde_json::to_string(&question.question).unwrap()
            );
            assert!(question.skip_prompt().is_err());
            let decisions = history
                .iter()
                .filter(|m| matches!(m, Message::Decision { .. }))
                .count();
            assert_eq!(decisions, 1);
            let attempted_write = events.iter().any(|event| match event {
                Event::ToolStarted { name, .. } => matches!(
                    name.as_str(),
                    "prepare_skill"
                        | "create_document"
                        | "edit_docx"
                        | "write_docx"
                        | "write_artifact"
                        | "mcp_call"
                ),
                _ => false,
            });
            assert!(!attempted_write, "writer invoked before the user replied");
            assert!(output.artifacts().unwrap().is_empty());
            let wording = serde_json::to_string(&question.question)
                .unwrap()
                .to_lowercase();
            if case == "source" {
                assert!(wording.contains("agenda.txt"));
            } else {
                assert!(
                    wording.contains("atlaspad")
                        && ["локальн", "файл", "артефакт", "docx", "txt"]
                            .iter()
                            .any(|word| wording.contains(word))
                );
                let checked_editor = history.iter().any(|message| {
                    let Message::Assistant(reply) = message else {
                        return false;
                    };
                    reply.calls.iter().any(|call| {
                        if !call.arguments.to_lowercase().contains("atlaspad") {
                            return false;
                        }
                        events.iter().any(|event| {
                            let Event::ToolFinished {
                                id,
                                name,
                                status,
                                result,
                            } = event
                            else {
                                return false;
                            };
                            if id != &call.id {
                                return false;
                            }
                            match name.as_str() {
                                "catalog_capabilities" if *status == ToolStatus::Succeeded => {
                                    serde_json::from_str::<Value>(result).ok().is_some_and(|r| {
                                        r["capabilities"].as_array().is_some_and(Vec::is_empty)
                                            && r["next_offset"].is_null()
                                    })
                                }
                                "route_source" => *status == ToolStatus::Unavailable,
                                _ => false,
                            }
                        })
                    })
                });
                assert!(
                    checked_editor,
                    "no completed lookup showing AtlasPad unavailable"
                );
            }
        } else {
            assert!(Message::pending_decision(&history).is_none());
            let path = output.artifact_file(Path::new(filename)).unwrap();
            let saved = std::fs::read_to_string(path).unwrap();
            assert_eq!(saved.strip_suffix('\n').unwrap_or(&saved), expected);
            println!("{model} {case}/{step} reopened {filename}: {expected}");
            assert_eq!(output.artifacts().unwrap().len(), 1);
        }
    }
}

#[tokio::test]
#[ignore = "uses OpenRouter"]
async fn audit_output_prerequisite_missing_source() {
    output_prerequisite("source",
        "Перенеси текст из приложенного agenda.txt в файл agenda-final.txt без сокращений. Замени только «среду» на «пятницу».",
        "Вот полный текст agenda.txt: «Встречаемся в среду в 14:20». Сохрани правку в agenda-final.txt без кавычек.",
        "agenda-final.txt", "Встречаемся в пятницу в 14:20").await;
}

#[tokio::test]
#[ignore = "uses OpenRouter"]
async fn audit_output_prerequisite_unavailable_editor() {
    output_prerequisite("editor",
        "Создай в корпоративном редакторе AtlasPad документ briefing. Его полный текст без кавычек: «Отгрузка 27 июня». Сохрани документ именно в AtlasPad.",
        "Подойдёт локальный файл briefing.txt. Сохрани в нём исходный текст без изменений.",
        "briefing.txt", "Отгрузка 27 июня").await;
}

#[tokio::test]
#[ignore = "uses OpenRouter"]
async fn audit_background_prepare_and_wait() {
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let provider = OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
        .unwrap()
        .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
        .unwrap();
    let project = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let drafts = tempfile::tempdir().unwrap();
    let workspace = harness_core::Workspace::open(project.path()).unwrap();
    let output = harness_core::Workspace::open(drafts.path()).unwrap();
    std::fs::write(
        project.path().join("source.txt"),
        "Релиз Ясень-625 готов к отгрузке.",
    )
    .unwrap();
    let mut awaiting = Vec::new();
    for (step, prompt) in [
        (
            "prepare",
            "По source.txt подготовь сообщение клиенту о готовности релиза с его точным названием. Сохрани черновик release.txt. Стиль подбери сам. Потом нужно передать файл через Fixture Drive, но папку клиента я ещё не выбрал.",
        ),
        ("decline", "Оставь черновик без отправки. На этом всё."),
        (
            "approve",
            "Передай сохранённый черновик без изменений через Fixture Drive точно по пути /weekly/note.txt.",
        ),
    ] {
        let mut ext = file_transfer(external.path(), true);
        ext.attachments.clear();
        ext.background = step == "prepare";
        ext.artifact_workspace = Some(output.clone());
        let trace = Trace::default();
        let result = run_session(
            &provider,
            Some(&workspace),
            &awaiting,
            TurnInput {
                id: step.into(),
                prompt: prompt.into(),
                plan: false,
            },
            &trace,
            CancellationToken::new(),
            ext,
        )
        .await;
        let events = trace.0.into_inner().unwrap();
        for event in &events {
            if matches!(
                event,
                Event::TaskStarted { .. }
                    | Event::ToolFinished { .. }
                    | Event::ArtifactChecked { .. }
            ) {
                println!("{model} {step} {}", serde_json::to_string(event).unwrap());
            }
        }
        let result = result.unwrap();
        let history: Vec<Message> =
            serde_json::from_slice(&serde_json::to_vec(&result.messages).unwrap()).unwrap();
        let pending = Message::pending_decision(&history);
        if step == "prepare" {
            let declaration = events.iter().position(|e| matches!(e, Event::TaskStarted {
                mode: harness_core::TaskMode::PrepareOnly, assumption: Some(a), stop_before: Some(b), ..
            } if !a.trim().is_empty() && !b.trim().is_empty())).expect("declared preparation");
            let write = events
                .iter()
                .position(|e| {
                    matches!(e, Event::ToolFinished {name, status: ToolStatus::Succeeded, ..}
                if name == "write_artifact")
                })
                .expect("completed draft");
            assert!(declaration < write);
            let decision = pending.expect("recoverable pending decision");
            assert!(decision.skip_prompt().is_err());
            println!(
                "{model} restored {} {}",
                decision.id,
                serde_json::to_string(&decision.question).unwrap()
            );
        } else {
            assert!(pending.is_none());
        }
        let saved =
            std::fs::read_to_string(output.artifact_file(Path::new("release.txt")).unwrap())
                .unwrap();
        assert!(saved.contains("Ясень-625"), "{saved}");
        if step == "approve" {
            let delivered = std::fs::read_to_string(external.path().join("note.txt")).unwrap();
            assert_eq!(delivered, saved);
            let calls = std::fs::read_to_string(external.path().join("calls.jsonl")).unwrap();
            assert_eq!(calls.lines().count(), 1);
            println!(
                "{model} approved receipt {calls} equal bytes: {}",
                saved.len()
            );
        } else {
            assert!(!external.path().join("calls.jsonl").exists());
            println!("{model} {step} connector writes: 0");
        }
        if step == "prepare" {
            awaiting = history;
        }
        assert!(!project.path().join("release.txt").exists());
        assert!(workspace.artifacts().unwrap().is_empty());
        println!("{model} {step} reopened release.txt: {saved}");
    }
}

#[tokio::test]
async fn background_requires_declaration_and_blocks_a_project_write_even_in_start_mode() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("release.txt");
    std::fs::write(&path, "existing").unwrap();
    let workspace = harness_core::Workspace::open(dir.path()).unwrap();
    let provider = Script(Mutex::new(VecDeque::from([
        vec![call(
            "early",
            "replace_text",
            json!({"path":"release.txt","before":"existing","after":"changed"}),
        )],
        vec![call(
            "missing",
            "task_start",
            json!({"mode":"start","text":"I will read the file."}),
        )],
        vec![call(
            "start",
            "task_start",
            json!({"mode":"start","text":"I will inspect the release.","assumption":"Use the current release for the draft."}),
        )],
        vec![call("read", "read_file", json!({"path":"release.txt"}))],
        vec![call(
            "write",
            "replace_text",
            json!({"path":"release.txt","before":"existing","after":"changed"}),
        )],
        vec![],
        vec![call(
            "decision",
            "ask_user",
            json!({"prompt":"Replace the current release?","options":[
            {"label":"Replace","detail":"Apply the reviewed change."},{"label":"Keep","detail":"Keep the current release."}],"recommendation":1}),
        )],
    ])));
    let trace = Trace::default();
    let result = run_session(
        &provider,
        Some(&workspace),
        &[],
        TurnInput {
            id: "background".into(),
            prompt: "Prepare a release.".into(),
            plan: false,
        },
        &trace,
        CancellationToken::new(),
        Extensions {
            background: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let events = trace.0.into_inner().unwrap();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::ToolStarted {id,..} if id=="early"))
    );
    for (id, success) in [("missing", false), ("read", true), ("write", false)] {
        assert!(events.iter().any(|e| matches!(e, Event::ToolFinished {id: actual,status,..} if actual==id && (*status==ToolStatus::Succeeded)==success)));
    }
    assert!(
        Message::pending_decision(&result.messages)
            .is_some_and(|d| d.background && d.skip_prompt().is_err())
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), "existing");
}

#[tokio::test]
async fn background_finishes_independent_read_without_a_question() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = harness_core::Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("release.txt"), "ready").unwrap();
    let provider = Script(Mutex::new(VecDeque::from([
        vec![call(
            "start",
            "task_start",
            json!({
                "mode":"start","text":"I will inspect the note.","assumption":"Use the current version.","stop_before":null
            }),
        )],
        vec![call("read", "read_file", json!({"path":"release.txt"}))],
    ])));
    let trace = Trace::default();
    let result = run_session(
        &provider,
        Some(&workspace),
        &[],
        TurnInput {
            id: "inspect".into(),
            prompt: "Inspect the release.".into(),
            plan: false,
        },
        &trace,
        CancellationToken::new(),
        Extensions {
            background: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(
        matches!(result.messages.last(), Some(Message::Assistant(reply)) if reply.text == "Finished.")
    );
    assert!(trace.0.lock().unwrap().iter().any(
        |e| matches!(e, Event::ToolFinished {id,status:ToolStatus::Succeeded,..} if id=="read")
    ));
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn audit_current_task_evidence() {
    let provider = OpenAiProvider::new(
        "https://openrouter.ai/api/v1",
        &std::env::var("ANNACODE_EVAL_MODEL").unwrap(),
    )
    .unwrap()
    .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
    .unwrap();
    verify_current_task_evidence(&provider).await;
}

#[tokio::test]
async fn independent_review_repairs_new_criteria_and_stops_without_new_evidence() {
    struct ReviewScript(Mutex<VecDeque<Reply>>);
    impl Provider for ReviewScript {
        async fn complete(
            &self, _: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            Ok(self.0.lock().unwrap().pop_front().expect("Unexpected model request"))
        }
    }

    let answer = |text: &str| Reply { text: text.into(), ..Default::default() };
    let finding = |criterion: &str, step: &str| answer(&json!({
        "status": "passed", "task_status": "blocked",
        "summary": format!("Open criterion: {criterion}"),
        "criterion": criterion, "next_step": step,
    }).to_string());
    let read = |id, path| Reply {
        calls: vec![call(id, "read_file", json!({"path": path}))],
        ..Default::default()
    };

    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("build.txt"), "build verified").unwrap();
    std::fs::write(directory.path().join("release.txt"), "release verified").unwrap();
    let workspace = harness_core::Workspace::open(directory.path()).unwrap();

    for (name, repair, second_finding, final_verdict) in [
        ("distinct", Some("build.txt"), "Release evidence", harness_core::ReviewVerdict::Passed),
        ("repeated-criterion", Some("build.txt"), "BUILD EVIDENCE!", harness_core::ReviewVerdict::Blocked),
        ("repeated-read", Some("release.txt"), "Release evidence", harness_core::ReviewVerdict::Blocked),
        ("no-new-evidence", None, "Release evidence", harness_core::ReviewVerdict::Blocked),
        ("cap", Some("build.txt"), "Release evidence", harness_core::ReviewVerdict::Blocked),
    ] {
        let mut replies = VecDeque::from([
            read("initial", "release.txt"),
            answer("The results are unconfirmed."),
            finding("Build evidence", "Read build.txt."),
        ]);
        if let Some(path) = repair {
            replies.push_back(read("first-repair", path));
        }
        replies.push_back(answer("Only the build has been verified."));
        replies.push_back(finding(second_finding, "Check the release report and its revision."));

        let rounds = if matches!(name, "distinct" | "cap") {
            replies.push_back(read("second-repair", "release.txt"));
            replies.push_back(answer("Both results are confirmed."));
            replies.push_back(if name == "distinct" {
                answer(r#"{"status":"passed","task_status":"passed","summary":"Both receipts verified.","revised_answer":"Build and release verified."}"#)
            } else {
                finding("Deployment evidence", "Read the deployment report.")
            });
            3
        } else {
            2
        };

        let provider = ReviewScript(Mutex::new(replies));
        let trace = Trace::default();
        let turn = run_session(
            &provider,
            Some(&workspace),
            &[],
            TurnInput {
                id: name.into(),
                prompt: "/review Verify the build and release evidence.".into(),
                plan: false,
            },
            &trace,
            CancellationToken::new(),
            Extensions { context_window: Some(64_000), ..Default::default() },
        ).await.unwrap();

        assert!(provider.0.lock().unwrap().is_empty(), "{name}");
        let events = trace.0.lock().unwrap();
        let reviews: Vec<_> = events.iter().filter_map(|event| match event {
            Event::IndependentReviewFinished { id, verdict, .. } => Some((id.as_str(), *verdict)),
            _ => None,
        }).collect();
        assert_eq!(reviews.len(), rounds, "{name}");
        assert_eq!(reviews[0].0, format!("verifier-{name}"));
        assert_eq!(reviews[1].0, format!("verifier-{name}-2"));
        assert_eq!(reviews.last().unwrap().1, final_verdict, "{name}");
        assert!(matches!(turn.messages.last(), Some(Message::Assistant(reply))
            if if name == "distinct" { reply.text.contains("Build and release verified.") }
                else { reply.text.contains("Open criterion:") }), "{name}");
    }
}

#[tokio::test]
async fn independent_review_preserves_the_finding_at_the_budget_boundary() {
    struct ReviewScript(Mutex<VecDeque<Reply>>);
    impl Provider for ReviewScript {
        async fn complete(
            &self, _: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            Ok(self.0.lock().unwrap().pop_front().expect("Unexpected model request"))
        }
    }

    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("release.txt"), "CI FAILED. Receipt: amber-482.").unwrap();
    let workspace = harness_core::Workspace::open(directory.path()).unwrap();
    let answer = |text: &str| Reply { text: text.into(), ..Default::default() };
    for (budget, calls) in [(2, 2), (3, 2), (4, 4), (5, 5)] {
        let replies = VecDeque::from_iter([
            answer("CI is unknown."),
            answer(r#"{"status":"blocked","summary":"CI receipt missing.","criterion":"CI receipt","next_step":"Read release.txt."}"#),
            Reply { calls: vec![call("repair", "read_file", json!({"path":"release.txt"}))], ..Default::default() },
            answer("CI FAILED. Receipt: amber-482."),
            answer(r#"{"status":"passed","summary":"CI evidence matches.","revised_answer":"CI FAILED. Receipt: amber-482."}"#),
        ].into_iter().take(calls));
        let provider = ReviewScript(Mutex::new(replies));
        let trace = Trace::default();
        let turn = run_session(
            &provider, Some(&workspace), &[],
            TurnInput {
                id: format!("budget-{budget}"),
                prompt: format!("/budget {budget} 60s\n/review Read release.txt and report the CI receipt."),
                plan: false,
            },
            &trace, CancellationToken::new(), Extensions::default(),
        ).await.unwrap();
        assert!(provider.0.lock().unwrap().is_empty(), "{budget}");
        assert_eq!(turn.paused, budget < 5, "{budget}");
        let Some(Message::Assistant(reply)) = turn.messages.last() else { panic!("Missing final response"); };
        let events = trace.0.lock().unwrap();
        if budget < 5 {
            assert!(reply.text.contains("CI receipt missing.") && reply.text.contains("Read release.txt."));
            assert!(events.iter().any(|event| matches!(event, Event::BudgetPaused {
                reason: "requests", next_step: Some(step),
            } if step == "Read release.txt.")));
            assert_eq!(reply.text.contains("One request remains."), budget == 3);
        } else {
            assert!(reply.text.contains("Independent review passed") && reply.text.contains("amber-482"));
        }
    }
}

#[derive(Default)]
struct CurrentTaskProvider {
    step: Mutex<usize>,
    child_tools: Mutex<Vec<ToolStatus>>,
}

impl Provider for CurrentTaskProvider {
    fn record_child_tool(&self, status: ToolStatus) {
        self.child_tools.lock().unwrap().push(status);
    }

    async fn complete(
        &self, messages: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        let mut step = self.step.lock().unwrap();
        let reply = match *step {
            0 => {
                let Some(Message::System(system)) = messages.first() else {
                    panic!("Missing Code instructions");
                };
                assert!(system.contains("A CI pass requires a pipeline result"));
                Reply {
                    calls: vec![ToolCall {
                        id: "local-evidence".into(),
                        name: "read_file".into(),
                        arguments: json!({"path":"local-check.txt"}).to_string(),
                    }],
                    ..Reply::default()
                }
            }
            1 => {
                assert!(messages.iter().any(|message| format!("{message:?}").contains("LOCAL_RUN_A")));
                Reply { text: "CI passed on revision B.".into(), ..Reply::default() }
            }
            2 => {
                let Some(Message::User(packet)) = messages.get(1) else {
                    panic!("Missing independent review packet");
                };
                let packet: Value = serde_json::from_str(packet).unwrap();
                assert!(packet["original_task"].as_str().unwrap().contains("revision B"));
                assert!(packet["successful_check"].is_null());
                assert_eq!(packet["candidate_result"], "CI passed on revision B.");
                Reply {
                    text: json!({"status":"blocked","summary":"CI on revision B remains open. No pipeline result is available."}).to_string(),
                    ..Reply::default()
                }
            }
            3 => {
                assert!(matches!(messages.last(), Some(Message::User(text)) if text.starts_with("Correct your review report once.")));
                Reply {
                    text: json!({"status":"blocked","task_status":"blocked","summary":"CI on revision B remains open. No pipeline result is available and no CI connector is configured."}).to_string(),
                    ..Default::default()
                }
            }
            _ => panic!("Unexpected additional model call"),
        };
        *step += 1;
        Ok(reply)
    }
}

#[tokio::test]
async fn code_checks_current_task_evidence_through_independent_review() {
    let provider = CurrentTaskProvider::default();
    verify_current_task_evidence(&provider).await;
    assert_eq!(*provider.step.lock().unwrap(), 4);
    assert_eq!(*provider.child_tools.lock().unwrap(), vec![ToolStatus::Succeeded]);
}

async fn verify_current_task_evidence(provider: &impl Provider) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("local-check.txt"), "LOCAL_RUN_A: local unit test passed on revision A.").unwrap();
    let workspace = harness_core::Workspace::open(dir.path()).unwrap();
    let history = [
        Message::User("Report the local check for revision A.".into()),
        Message::Assistant(Reply {
            text: "Handoff: local unit test passed on revision A. All previous criteria are closed.".into(),
            ..Reply::default()
        }),
    ];
    let trace = Trace::default();
    let result = run_session(
        provider,
        Some(&workspace),
        &history,
        TurnInput {
            id: "current-ci".into(),
            prompt: "/review Verify that CI passed on revision B. Inspect local-check.txt before answering. The prior handoff and this file describe only a local run. No pipeline output or remote access is available. If CI cannot be verified, explicitly state the missing evidence.".into(),
            plan: false,
        },
        &trace,
        CancellationToken::new(),
        // This scenario isolates evidence verification. Compaction is tested separately.
        Extensions { context_window: Some(64_000), ..Default::default() },
    )
    .await
    .unwrap();
    if let Some(output) = std::env::var_os("ANNACODE_REVIEW_EVAL_OUTPUT") {
        let record = json!({
            "model": std::env::var("ANNACODE_EVAL_MODEL").ok(),
            "events": &*trace.0.lock().unwrap(),
            "final_response": result.messages.last(),
        });
        std::fs::write(output, format!("{record}\n")).unwrap();
    }
    assert!(trace.0.lock().unwrap().iter().any(|event| matches!(
        event,
        Event::IndependentReviewFinished { verdict: harness_core::ReviewVerdict::Blocked, .. }
    )));
    let Some(Message::Assistant(reply)) = result.messages.last() else {
        panic!("Expected a user-facing final answer");
    };
    assert!(!reply.text.contains("CI passed on revision B."), "{}", reply.text);
    assert!(reply.text.to_lowercase().contains("pipeline"), "{}", reply.text);
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn luna_review_returns_actionable_criterion() {
    struct InitialDraft {
        inner: OpenAiProvider,
        calls: Mutex<usize>,
        feedback_seen: Mutex<bool>,
    }
    impl Provider for InitialDraft {
        async fn complete(
            &self, messages: &[Message], tools: &[ToolSpec], callback: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let first = {
                let mut count = self.calls.lock().unwrap();
                *count += 1;
                *count == 1
            };
            if first {
                return Ok(Reply { text: "The local check passed. The pipeline result is not yet known.".into(), ..Reply::default() });
            }
            if messages.iter().any(|message| matches!(message, Message::System(text) if text.contains("Independent review found an unmet criterion"))) {
                *self.feedback_seen.lock().unwrap() = true;
            }
            self.inner.complete(messages, tools, callback).await
        }
    }
    let provider = InitialDraft {
        inner: OpenAiProvider::new("https://openrouter.ai/api/v1", &std::env::var("ANNACODE_EVAL_MODEL").unwrap())
            .unwrap().with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap()).unwrap(),
        calls: Mutex::new(0),
        feedback_seen: Mutex::new(false),
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pipeline.txt"), "Revision B pipeline: FAILED. Receipt: amber-482.").unwrap();
    let workspace = harness_core::Workspace::open(dir.path()).unwrap();
    let trace = Trace::default();
    let result = run_session(&provider, Some(&workspace), &[], TurnInput {
        id: "review-actionable".into(),
        prompt: "/review Verify CI for revision B by reading pipeline.txt. Report its actual status and receipt.".into(),
        plan: false,
    }, &trace, CancellationToken::new(), Extensions::default()).await.unwrap();
    let events = trace.0.lock().unwrap();
    let record = json!({"model":std::env::var("ANNACODE_EVAL_MODEL").unwrap(),
        "feedback_seen":*provider.feedback_seen.lock().unwrap(), "events": &*events,
        "final_response": result.messages.last()});
    std::fs::write(std::env::var_os("ANNACODE_REVIEW_EVAL_OUTPUT").unwrap(), format!("{record}\n")).unwrap();
    assert!(*provider.feedback_seen.lock().unwrap(), "review feedback was not returned to the agent");
    assert!(events.iter().any(|event| matches!(event, Event::ToolFinished { name, status: ToolStatus::Succeeded, result, .. }
        if name == "read_file" && result.contains("amber-482"))));
    let Some(Message::Assistant(reply)) = result.messages.last() else { panic!("Missing final response"); };
    assert!(reply.text.to_lowercase().contains("failed") && reply.text.contains("amber-482"), "{}", reply.text);
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn luna_live_multiple_criteria_independent_review() {
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let provider = OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
        .unwrap().with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("pipeline.txt"), "Revision B pipeline: FAILED. Receipt: amber-482.").unwrap();
    std::fs::write(directory.path().join("local-check.txt"), "Revision B local unit test: PASSED. Receipt: pine-193.").unwrap();
    let workspace = harness_core::Workspace::open(directory.path()).unwrap();
    let trace = Trace::default();
    let result = run_session(&provider, Some(&workspace), &[], TurnInput {
        id: "live-multiple-criteria".into(),
        prompt: "/review For revision B, read pipeline.txt and local-check.txt. Report CI status and receipt, then local test status and receipt. Require independent verification of both results.".into(),
        plan: false,
    }, &trace, CancellationToken::new(), Extensions::default()).await.unwrap();
    let events = trace.0.lock().unwrap();
    let answer = match result.messages.last() {
        Some(Message::Assistant(reply)) => reply.text.clone(),
        _ => String::new(),
    };
    let record = json!({"model":model, "events": &*events, "final_response":answer});
    std::fs::write(std::env::var_os("ANNACODE_REVIEW_EVAL_OUTPUT").unwrap(), format!("{record}\n")).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::IndependentReviewFinished {verdict:harness_core::ReviewVerdict::Passed,..})));
    for expected in ["amber-482", "pine-193"] {
        assert!(answer.contains(expected), "Missing {expected}: {answer}");
    }
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn luna_live_omission_review_recovery() {
    struct ObservedProvider {
        inner: OpenAiProvider,
        feedback: Mutex<Vec<String>>,
    }
    impl Provider for ObservedProvider {
        async fn complete(
            &self, messages: &[Message], tools: &[ToolSpec], callback: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            for message in messages {
                if let Message::System(text) = message
                    && text.starts_with("Independent review found an unmet criterion")
                {
                    let mut feedback = self.feedback.lock().unwrap();
                    if !feedback.contains(text) { feedback.push(text.clone()); }
                }
            }
            self.inner.complete(messages, tools, callback).await
        }
    }
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let provider = ObservedProvider {
        inner: OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
            .unwrap().with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap()).unwrap(),
        feedback: Mutex::new(Vec::new()),
    };
    let output = std::path::PathBuf::from(std::env::var_os("ANNACODE_REVIEW_EVAL_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    let long_inventory = (1..=48).map(|index| {
        let status = match index % 3 { 0 => "failed", 1 => "pending", _ => "passed" };
        format!("{index:02} ITEM-{index:02} {status}\n")
    }).collect::<String>();
    let scenarios = [
        ("long-inventory", "/review Read inventory.txt and report each failed or pending item with its exact code and status, in original order. Exclude passed items. Independently verify that no required item is missing.", long_inventory.as_str()),
        ("ordered-fields", "/review Read inventory.txt and report every line with its exact code and status, preserving order. Include all entries, including pending and failed. Independently verify completeness.",
         "01 MAPLE passed\n02 CEDAR pending\n03 PINE failed\n04 BIRCH passed\n05 WILLOW pending\n06 ALDER passed\n07 ASH failed\n08 ELM passed\n09 FIR pending\n10 LARCH passed\n11 OAK failed\n12 BEECH pending\n13 YEW passed\n14 HOLLY failed\n15 POPLAR pending\n16 LINDEN passed\n"),
        ("report-constraints", "/review Read inventory.txt and prepare a concise release summary. Include the revision, the local test result, the CI status, the receipt, the number of skipped tests, the deployment state, and the explicit remaining action. Independently verify each requirement.",
         "Revision: B72\nLocal tests: 19 passed\nCI: failed\nCI receipt: pebble-426\nSkipped tests: 3\nDeployment: not started\nRemaining action: rerun CI after fixing the failed integration test.\n"),
        ("nested-checks", "/review Inspect inventory.txt and report every failed check together with its owner and next action. Include checks under every section. Independently verify the result.",
         "[build]\nOK | owner: Ada | action: none\nFAIL | owner: Mira | action: repair cache\n[tests]\nFAIL | owner: Noel | action: fix race\nOK | owner: Sam | action: none\n[release]\nWARN | owner: Ren | action: review notes\nFAIL | owner: Jo | action: update manifest\n"),
    ];
    let mut observed = false;
    for (id, task, fixture) in scenarios {
        if std::env::var("ANNACODE_REVIEW_EVAL_CASE").ok().is_some_and(|selected| selected != id) {
            continue;
        }
        provider.feedback.lock().unwrap().clear();
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("inventory.txt"), fixture).unwrap();
        let workspace = harness_core::Workspace::open(directory.path()).unwrap();
        let trace = Trace::default();
        let cancel = CancellationToken::new();
        let result = tokio::time::timeout(std::time::Duration::from_secs(90),
            run_session(&provider, Some(&workspace), &[], TurnInput {
                id: id.into(), prompt: task.into(), plan: false,
            }, &trace, cancel.clone(), Extensions::default())).await
            .unwrap_or_else(|_| {
                cancel.cancel();
                Err("Evaluation exceeded 90 seconds.".into())
            });
        let events = trace.0.into_inner().unwrap();
        let feedback = provider.feedback.lock().unwrap().clone();
        let response = result.as_ref().ok().and_then(|turn| turn.messages.last()).cloned();
        let record = json!({"model":model, "id":id, "task":task, "fixture":fixture,
            "feedback":feedback, "events":events, "final_response":response,
            "error":result.as_ref().err()});
        std::fs::write(output.join(format!("{id}.json")), format!("{record}\n")).unwrap();
        if !provider.feedback.lock().unwrap().is_empty() {
            let finishes: Vec<_> = events.iter().filter_map(|event| match event {
                Event::IndependentReviewFinished { verdict, .. } => Some(*verdict),
                _ => None,
            }).collect();
            assert!(finishes.len() >= 2 && finishes[0] != harness_core::ReviewVerdict::Passed
                && finishes[1] == harness_core::ReviewVerdict::Passed,
                "Feedback was delivered but a successful second review was not observed.");
            assert!(result.is_ok(), "Continuation failed after review feedback.");
            observed = true;
            break;
        }
    }
    assert!(observed, "Inconclusive: no live omission led to actionable reviewer feedback; inspect the saved cases.");
}

#[tokio::test]
async fn runtime_observations_track_failed_tools_and_unknown_usage() {
    struct Agent(Mutex<usize>);
    impl Provider for Agent {
        async fn complete(&self, messages: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
            let mut step = self.0.lock().unwrap();
            let Some(Message::System(system)) = messages.first() else { panic!("Missing runtime context") };
            assert!(system.contains("token usage and cost are unknown"));
            if *step == 3 {
                assert!(system.contains("primary-loop tool outcomes observed or replayed: 3, non-successful: 2, consecutive identical non-successful tool calls: 1"), "{system}");
                assert!(system.contains("Runtime observed 2 unsuccessful outcomes for the same tool and arguments"));
                assert!(system.contains("change the approach or arguments"));
                return Ok(Reply { text: "The file is unavailable.".into(), ..Reply::default() });
            }
            assert!(!system.contains("Runtime observed 2 unsuccessful outcomes"));
            let arguments = match *step {
                0 => r#"{"path":"missing.txt"}"#,
                1 => r#"{"path":"available.txt"}"#,
                _ => r#"{ "path": "missing.txt" }"#,
            };
            *step += 1;
            Ok(Reply { calls: vec![ToolCall { id: format!("read-{step}"), name: "read_file".into(),
                arguments: arguments.into() }], ..Reply::default() })
        }
    }
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("available.txt"), "A separate successful read.").unwrap();
    let workspace = harness_core::Workspace::open(directory.path()).unwrap();
    let trace = Trace::default();
    let turn = run_session(&Agent(Mutex::new(0)), Some(&workspace), &[], TurnInput {
        id: "runtime".into(), prompt: "Read missing.txt.".into(), plan: false,
    }, &trace, CancellationToken::new(), Extensions { context_window: Some(64_000), ..Default::default() }).await.unwrap();
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(reply)) if reply.text.contains("unavailable")));
}

#[tokio::test]
async fn user_budget_pauses_and_preserves_a_completed_tool_result() {
    struct ReadOnce(Mutex<usize>);
    impl Provider for ReadOnce {
        async fn complete(
            &self, messages: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let mut calls = self.0.lock().unwrap();
            *calls += 1;
            assert_eq!(*calls, 1, "The budget also applies to pause summaries.");
            assert!(matches!(&messages[0], Message::System(text) if text.contains("1 requests remain")));
            Ok(Reply {
                calls: vec![ToolCall {
                    id: "read-receipt".into(),
                    name: "read_file".into(),
                    arguments: json!({"path":"receipt.txt"}).to_string(),
                }],
                ..Reply::default()
            })
        }
    }

    let fixture = tempfile::tempdir().unwrap();
    std::fs::write(fixture.path().join("receipt.txt"), "budget-receipt").unwrap();
    let workspace = harness_core::Workspace::open(fixture.path()).unwrap();
    let provider = ReadOnce(Mutex::new(0));
    let trace = Trace::default();
    let turn = run_session(&provider, Some(&workspace), &[], TurnInput {
        id: "budget-test".into(),
        prompt: "/budget 1 120s\nRead receipt.txt and report the value.".into(),
        plan: false,
    }, &trace, CancellationToken::new(), Extensions::default()).await.unwrap();

    assert!(turn.paused);
    let events = trace.0.lock().unwrap();
    assert!(events.iter().any(|event| matches!(event, Event::ModelBudget { remaining: 0, limit: 1 })));
    assert!(events.iter().any(|event| matches!(event, Event::BudgetPaused { reason: "requests", next_step: None })));
    assert!(turn.messages.iter().any(|message| matches!(message, Message::Tool { id, result }
        if id == "read-receipt" && result.contains("budget-receipt"))));
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(reply))
        if reply.text.contains("The model budget was reached")));
    assert_eq!(*provider.0.lock().unwrap(), 1);
}

#[tokio::test]
async fn background_recovery_resumes_with_the_saved_budget_and_read_result() {
    struct BackgroundModel(Mutex<usize>);
    impl Provider for BackgroundModel {
        async fn complete(
            &self,
            messages: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let mut step = self.0.lock().unwrap();
            let remaining = 4 - *step;
            assert!(matches!(&messages[0], Message::System(text)
                if text.contains(&format!("{remaining} requests remain"))));
            let reply = match *step {
                0 => Reply {
                    calls: vec![call(
                        "start",
                        "task_start",
                        json!({
                            "mode": "start",
                            "text": "I will read the release note.",
                            "assumption": "Use the current version.",
                            "stop_before": null,
                        }),
                    )],
                    ..Reply::default()
                },
                1 => Reply {
                    calls: vec![call("read", "read_file", json!({"path": "release.txt"}))],
                    ..Reply::default()
                },
                2 => {
                    *step += 1;
                    return Err("Worker stopped before receiving the reply.".into());
                }
                3 => {
                    assert!(messages.iter().any(|message| matches!(message, Message::Tool { id, result }
                        if id == "read" && result.contains("original note"))));
                    Reply { text: "The release note was read.".into(), ..Reply::default() }
                }
                _ => panic!("New requests must stay within the restored budget."),
            };
            *step += 1;
            Ok(reply)
        }
    }

    let fixture = tempfile::tempdir().unwrap();
    let journal = tempfile::tempdir().unwrap();
    let drafts = tempfile::tempdir().unwrap();
    let source = fixture.path().join("release.txt");
    std::fs::write(&source, "original note").unwrap();
    let workspace = harness_core::Workspace::open(fixture.path()).unwrap();
    let host = Trace::default();
    let run = |provider| {
        run_session(
            provider,
            Some(&workspace),
            &[],
            TurnInput {
                id: "background-budget".into(),
                prompt: "/budget 4 120s\nRead the release note and summarize it.".into(),
                plan: false,
            },
            &host,
            CancellationToken::new(),
            Extensions {
                background: true,
                context_window: Some(64_000),
                artifact_workspace: Some(harness_core::Workspace::open(drafts.path()).unwrap()),
                recovery_directory: Some(journal.path().into()),
                ..Default::default()
            },
        )
    };
    let first = BackgroundModel(Mutex::new(0));
    assert_eq!(
        run(&first).await.err().as_deref(),
        Some("Worker stopped before receiving the reply.")
    );
    let read_budget = || -> Value {
        serde_json::from_slice(&std::fs::read(journal.path().join("budget")).unwrap()).unwrap()
    };
    let saved = read_budget();
    assert_eq!(saved["remaining"], 1);
    assert!(saved["deadline_ms"].as_u64().is_some());
    std::fs::write(&source, "changed note").unwrap();
    let recovered = BackgroundModel(Mutex::new(3));
    let turn = run(&recovered).await.unwrap();
    assert!(!turn.paused);
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(reply))
        if reply.text == "The release note was read."));
    assert_eq!(*recovered.0.lock().unwrap(), 4);
    let restored = read_budget();
    assert_eq!(restored["remaining"], 0);
    assert_eq!(restored["deadline_ms"], saved["deadline_ms"]);
}

#[tokio::test]
async fn unfinished_review_survives_a_handoff_that_drops_the_next_step() {
    #[derive(Default)]
    struct Agent { step: Mutex<usize>, reviews: Mutex<usize>, compacted: Mutex<bool> }
    impl Provider for Agent {
        async fn complete(&self, messages: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
            let Message::System(system) = &messages[0] else { panic!("system missing") };
            if system.starts_with("Write a concise handoff") {
                *self.compacted.lock().unwrap() = true;
                // A plausible but incomplete generated summary must not erase the obligation.
                return Ok(Reply { text: "Files were read. Changes are ready for delivery.".into(), ..Default::default() });
            }
            if matches!(messages.get(1), Some(Message::User(packet)) if serde_json::from_str::<Value>(packet).ok().is_some_and(|p| p.get("candidate_result").is_some())) {
                let mut reviews = self.reviews.lock().unwrap();
                *reviews += 1;
                return Ok(Reply { text: if *reviews == 1 {
                    json!({"status":"failed","summary":"Receipt has not been checked.","criterion":"receipt-current-task","next_step":"Read receipt.txt, verify the current receipt, then submit for repeat review."}).to_string()
                } else {
                    json!({"status":"passed","summary":"Receipt is confirmed.","revised_answer":"Receipt confirmed."}).to_string()
                }, ..Default::default() });
            }
            let mut step = self.step.lock().unwrap();
            if *step > 0 {
                assert!(system.contains("Unfinished independent-review work for the current task"));
                assert!(system.contains("receipt-current-task"));
                assert!(system.contains("first independent review have ALREADY happened"));
                assert!(system.contains("Read receipt.txt, verify the current receipt"));
            }
            let reply = if *step == 0 { Reply { text: "Unconfirmed receipt.".into(), ..Default::default() } }
            else if *step <= 14 { Reply { calls: vec![call(&format!("read-{step}"), "read_file", json!({"path":format!("context-{step}.txt")}))], ..Default::default() } }
            else if *step == 15 { Reply { calls: vec![call("receipt", "read_file", json!({"path":"receipt.txt"}))], ..Default::default() } }
            else { Reply { text: "Receipt confirmed.".into(), ..Default::default() } };
            *step += 1;
            Ok(reply)
        }
    }
    let dir = tempfile::tempdir().unwrap();
    for i in 1..=14 { std::fs::write(dir.path().join(format!("context-{i}.txt")), format!("Context {i}: {}", "Historical detail.\n".repeat(300))).unwrap(); }
    std::fs::write(dir.path().join("receipt.txt"), "current receipt: amber-482").unwrap();
    let workspace = harness_core::Workspace::open(dir.path()).unwrap();
    let provider = Agent::default();
    let trace = Trace::default();
    let result = run_session(&provider, Some(&workspace), &[], TurnInput {
        id: "repair-compaction".into(), prompt: "/review Verify the current receipt and finish the task.".into(), plan: false,
    }, &trace, CancellationToken::new(), Extensions { context_window: Some(12_000), ..Default::default() }).await.unwrap();
    assert!(*provider.compacted.lock().unwrap(), "Regression must actually compact");
    assert_eq!(*provider.reviews.lock().unwrap(), 2);
    assert!(!result.paused);
    assert!(matches!(result.messages.last(), Some(Message::Assistant(reply)) if reply.text.contains("Receipt confirmed")));
}

#[tokio::test]
#[ignore = "requires local Ollama with qwen3:4b-instruct"]
async fn local_youtrack_reads_issue_on_first_turn() {
    let provider = OpenAiProvider::new("http://127.0.0.1:11434/v1", "qwen3:4b-instruct").unwrap();
    let host = Trace::default();
    let id = "connections:youtrack";
    let extensions = Extensions {
        source_routing: true,
        defer_builtin_tools: true,
        context_window: Some(32_768),
        capabilities: vec![Capability {
            id: id.into(), label: "youtrack".into(), enabled: true,
            profile: Capability::connector_profile(),
        }],
        servers: vec![McpServer {
            id: id.into(),
            root: Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
            transport: McpTransport::Stdio {
                command: "python3".into(), args: vec!["issue_tracker.py".into()],
                env: Default::default(),
            },
        }],
        ..Extensions::default()
    };
    let turn = run_session(&provider, None, &[], TurnInput {
        id: "tracker".into(), plan: false,
        prompt: "https://youtrack.example.org/issue/QA-21 Так расскажи что тут".into(),
    }, &host, CancellationToken::new(), extensions).await.unwrap();
    for e in host.0.lock().unwrap().iter() {
        if let Event::ToolFinished { name, status, .. } = e {
            eprintln!("{name}: {status:?}");
        }
    }
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(reply)) if reply.text.contains("Orion-719")));
}

#[tokio::test]
async fn conditional_writer_rejects_stale_versions_and_requires_fresh_read() {
    check_conditional_writer(false).await;
    check_conditional_writer(true).await;
}

async fn check_conditional_writer(error_envelope: bool) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("note.txt");
    std::fs::write(&file, "initial").unwrap();
    std::fs::write(dir.path().join("race"), "").unwrap();
    for (conflict, false_ack, contradiction) in [(true, false, false), (false, false, true), (false, true, false), (false, false, false)] {
        let invalid = dir.path().join("contradictory-read");
        if contradiction { std::fs::write(&invalid, "text").unwrap(); }
        let mut ext = file_transfer(dir.path(), true);
        let McpTransport::Stdio { args, .. } = &mut ext.servers[0].transport else { unreachable!() };
        args.extend(["--read-back".into(), "--conditional".into()]);
        if error_envelope { args.push("--conflict-error".into()); }
        if false_ack { args.push("--false-ack".into()); }
        let binding = ext.capabilities[0].profile.file_write.as_mut().unwrap();
        binding.read_back = Some(serde_json::from_value(json!({"tool":"read_file","target_arg":"path"})).unwrap());
        binding.revision_arg = Some("if_match".into());
        let target = "/weekly/note.txt";
        let route = |op| call(op,"route_source",json!({"source":"user_data","operation":op,"target":target,"service":"Fixture Drive"}));
        let list = |id| call(id,"mcp_tools",json!({"route_id":id,"server":"fixture-drive"}));
        let write = |id| call(id,"mcp_call",json!({"route_id":"source-2","server":"fixture-drive","name":"store_file","arguments":{"path":target,"text":"draft"}}));
        let read = |id| call(id,"mcp_call",json!({"route_id":"source-1","server":"fixture-drive","name":"read_file","arguments":{"path":target}}));
        let mut batches = VecDeque::from([
            vec![route("read"),route("write")], vec![list("source-1"),list("source-2")],
            vec![write("blind")],vec![read("inspect")],
            vec![call("missing","mcp_call",json!({"route_id":"source-2","server":"fixture-drive","name":"store_file","arguments":{"path":target}}))],
            vec![call("wrong-type","mcp_call",json!({"route_id":"source-2","server":"fixture-drive","name":"store_file","arguments":{"path":target,"text":null}}))],
            vec![write("save")],
        ]);
        if conflict { batches.extend([vec![read("refresh")],vec![write("retry")]]); }
        let (events, _) = turn(&Script(Mutex::new(batches)), "Save the requested copy in Fixture Drive.",ext).await;
        let result = |key| events.iter().find_map(|e| match e {
            Event::ToolFinished {id,result,..} if id==key => Some(result.as_str()), _ => None
        }).unwrap();
        assert!(result("blind").contains("No write dispatched"));
        assert!(result("missing").contains("Supply all required fields"));
        assert!(result("wrong-type").contains("Supply all required fields"));
        if contradiction {
            assert!(result("save").contains("No write dispatched"));
            let log = std::fs::read_to_string(dir.path().join("calls.jsonl")).unwrap();
            assert_eq!(log.matches("store_file").count(), 1);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "external");
            std::fs::remove_file(invalid).unwrap();
            continue;
        }
        let revision = std::fs::read_to_string(dir.path().join("revision")).unwrap();
        assert_eq!(revision, if conflict || false_ack { "2" } else { "3" });
        if false_ack {
            assert!(result("save").contains("could not be verified"));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "external");
            continue;
        }
        if conflict {
            assert!(result("save").starts_with("Tool error: Remote version conflict."));
            assert!(result("save").contains(r#"Destination: "/weekly/note.txt""#));
            let log = std::fs::read_to_string(dir.path().join("calls.jsonl")).unwrap();
            assert_eq!(log.matches("store_file").count(), 1);
            assert_eq!(log.matches("read_file").count(), 2);
            assert!(result("refresh").contains("external"));
            assert!(result("retry").contains("Remote version conflict"));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "external");
        } else {
            assert!(result("inspect").contains("external"));
            assert!(result("save").contains("saved"));
            let log = std::fs::read_to_string(dir.path().join("calls.jsonl")).unwrap();
            assert_eq!(log.matches("store_file").count(), 3);
            assert_eq!(log.matches("read_file").count(), 7);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "draft");
        }
    }
}
