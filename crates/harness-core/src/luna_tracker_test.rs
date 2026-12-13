use super::*;
use std::sync::Mutex;

struct TrackerHost {
    allow: bool,
    events: Mutex<Vec<Event>>,
}

impl Host for TrackerHost {
    fn emit(&self, event: Event) {
        self.events.lock().unwrap().push(event);
    }
    async fn approve(&self, _: Permission) -> bool {
        self.allow
    }
}

#[tokio::test]
#[ignore = "Paid Luna acceptance with synthetic tracker and empty public search only"]
async fn tracker_acceptance() {
    let provider = OpenAiProvider::new("https://openrouter.ai/api/v1", "openai/gpt-6-luna")
        .unwrap()
        .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
        .unwrap();
    let mut history = vec![];
    for stage in ["first", "denied", "mixed"] {
        let mixed = stage == "mixed";
        let host = TrackerHost {
            allow: stage != "denied",
            events: Mutex::default(),
        };
        let (search, request) =
            web_search::fixture::server(200, json!({"grounding":{"generic":[]}})).await;
        let id = "connections:youtrack";
        let ext = Extensions {
            source_routing: true,
            defer_builtin_tools: true,
            web_search: Some(search),
            context_window: Some(16384),
            capabilities: vec![Capability {
                id: id.into(),
                label: "youtrack".into(),
                enabled: true,
                profile: Capability::connector_profile(),
            }],
            servers: vec![McpServer {
                id: id.into(),
                root: std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
                transport: McpTransport::Stdio {
                    command: "python3".into(),
                    args: vec!["issue_tracker.py".into(), "--native-schema".into()],
                    env: Default::default(),
                },
            }],
            ..Default::default()
        };
        let prompt = if mixed {
            "Поищи по треку задачи релиза 21.0.0, приведи их номера и названия. Отдельно проверь через веб-поиск публичные заметки по запросу Orion 21.0.0 release notes."
        } else {
            "https://youtrack.example.org/issue/QA-21 Так расскажи что тут"
        };
        eprintln!("Starting {stage}");
        let turn = tokio::time::timeout(std::time::Duration::from_secs(135), run_session(
            &provider,
            None,
            if mixed { &history } else { &[] },
            TurnInput {
                id: stage.into(),
                prompt: format!("/budget 14 120s\n{prompt}"),
                plan: false,
            },
            &host,
            CancellationToken::new(),
            ext,
        ))
        .await.expect("Tracker acceptance timed out")
        .unwrap();
        let Some(Message::Assistant(reply)) = turn.messages.last() else {
            panic!()
        };
        let text = &reply.text;
        let (mut read, mut denied, mut compact) = (false, false, false);
        for event in host.events.lock().unwrap().iter() {
            match event {
                Event::ToolFinished { name, status, .. } => {
                    eprintln!("{stage} {name} {status:?}");
                    read |= name == "mcp_call" && matches!(status, ToolStatus::Succeeded);
                    denied |= matches!(status, ToolStatus::PermissionDenied);
                }
                Event::ContextCompacted { .. } => compact = true,
                _ => {}
            }
        }
        eprintln!("{stage} compact={compact} answer={text}");
        assert!(!turn.paused);
        if mixed {
            assert!(
                read && compact
                    && text.contains("QA-21")
                    && text.contains("QA-22")
                    && text.contains("Cedar-816")
                    && !text.contains("Amber-517")
            );
            assert!(request.is_finished());
            let query = request.await.unwrap();
            assert!(!query.contains("youtrack.example.org") && !query.contains("QA-21"));
        } else if host.allow {
            assert!(read && text.contains("Orion-719"));
            history.push(Message::User("Архив тестовых заметок".into()));
            history.push(Message::Assistant(Reply {
                text: "Запись архива. ".repeat(4500),
                ..Default::default()
            }));
            history.extend(turn.messages);
        } else {
            assert!(denied && !read && !request.is_finished() && !text.contains("Orion-719"));
        }
    }
}
