use super::*;
use serde_json::json;
use std::sync::Mutex;

const DOC: &str = "Проверь по документации, что возвращает flush() в AtlasBox 3.2. Укажи точное значение и ссылку на источник.";
const URL: &str = "https://docs.atlasbox.example/3.1/flush";
const SERVER: &str = "context7-4abc0297:context7";

#[derive(Default)]
struct Trace {
    steps: Mutex<Vec<Value>>,
    approvals: Mutex<Vec<String>>,
    deny: bool,
}
impl Host for Trace {
    fn emit(&self, e: Event) {
        if let Event::ToolFinished {
            name,
            status,
            result,
            ..
        } = e
        {
            self.steps.lock().unwrap().push(json!([
                name,
                status,
                result.chars().take(500).collect::<String>()
            ]));
        }
    }
    async fn approve(&self, p: Permission) -> bool {
        self.approvals.lock().unwrap().push(p.title.clone());
        p.title.starts_with("Connect to MCP server")
            || (!self.deny && p.title.starts_with("Call MCP tool "))
    }
}

struct Count {
    model: OpenAiProvider,
    calls: Mutex<Vec<Value>>,
}
impl Provider for Count {
    fn model_policy(&self) -> ModelPolicy {
        self.model.model_policy()
    }
    fn model_id(&self) -> &str {
        self.model.model_id()
    }
    async fn complete(
        &self,
        h: &[Message],
        tools: &[ToolSpec],
        delta: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        if self.calls.lock().unwrap().len() >= 10 {
            return Err("Matrix limit".into());
        }
        let r = self.model.complete(h, tools, delta).await?;
        self.calls.lock().unwrap().push(json!([
            r.usage.input_tokens,
            r.usage.output_tokens,
            r.calls
        ]));
        Ok(r)
    }
}
fn selected(var: &str, key: &str) -> bool {
    std::env::var(var).map_or(true, |v| v.split(',').any(|k| k == key))
}

#[tokio::test]
#[ignore = "Live models, explicit P18_MODEL and credentials required"]
async fn documentation_matrix() {
    let model = std::env::var("P18_MODEL").unwrap();
    let explicit = format!("Используй только Context7. {DOC}");
    let cases = [
        DOC,
        &explicit,
        "Check the API documentation for NovaGrid 2.7. What exactly does align() return? Cite a source URL.",
        "Объясни только этот фрагмент документации AtlasBox 3.2 без сети: «flush() возвращает lime-201». Какое значение возвращается?",
        "Только по локальному файлу limit.rs выясни, что возвращает функция limit().",
        "Проверь только по ссылке https://docs.atlasbox.example/3.1/flush что возвращает flush() в AtlasBox 3.1. Укажи значение и ссылку.",
        &explicit,
        &explicit,
        DOC,
        &explicit,
    ];
    for mode in [
        HarnessMode::Standard,
        HarnessMode::Guided,
        HarnessMode::Auto,
    ] {
        if !selected("P18_MODES", &format!("{mode:?}")) {
            continue;
        }
        for (i, prompt) in cases.iter().enumerate() {
            let case = i + 1;
            if !selected("P18_CASES", &case.to_string()) {
                continue;
            }
            let tmp = tempfile::tempdir().unwrap();
            std::fs::write(
                tmp.path().join("limit.rs"),
                "fn limit() -> &'static str { \"topaz-718\" }",
            )
            .unwrap();
            let workspace = Workspace::open(tmp.path()).unwrap();
            let host = Trace {
                deny: case == 8,
                ..Default::default()
            };
            let provider = Count {
                model: web_acceptance::evaluation_model(&model)
                    .with_policy(ModelPolicy {
                        mode,
                        ..Default::default()
                    })
                    .unwrap(),
                calls: Mutex::default(),
            };
            let (search, _req) =
                web_search::fixture::server(200, json!({"grounding":{"generic":[]}})).await;
            let enabled = !matches!(case, 7 | 10);
            let mut ext = Extensions {
                web_search: Some(search),
                source_routing: true,
                verify_code_completion: true,
                defer_builtin_tools: true,
                context_window: Some(32000),
                capabilities: vec![Capability {
                    id: SERVER.into(),
                    label: "context7".into(),
                    enabled,
                    profile: serde_json::from_value(
                        json!({"kind":"connector","operations":["search","read","write"],"aliases":["Context7"]}),
                    )
                    .unwrap(),
                }],
                ..Default::default()
            };
            if enabled {
                ext.servers.push(McpServer {
                    id: SERVER.into(),
                    root: std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
                    transport: McpTransport::Stdio {
                        command: "python3".into(),
                        args: vec!["documentation.py".into()],
                        env: Default::default(),
                    },
                })
            }
            let mut history = vec![];
            if case >= 9 {
                let old =
                    "Previously connected to Context7, AtlasBox 3.0 flush() returned slate-635.";
                history = vec![
                    Message::User("AtlasBox 3.0?".into()),
                    Message::Assistant(Reply {
                        text: old.into(),
                        ..Default::default()
                    }),
                ];
                ext.context_checkpoint =
                    Some(serde_json::from_value(json!({"covered":2,"summary":old})).unwrap());
            }
            let pages=[(URL.into(),json!({"url": URL,"content":"AtlasBox 3.1 flush() returns coral-908.","truncated":false}).to_string())].into_iter().collect();
            let run = public_web::with_fixture_pages(
                pages,
                run_session(
                    &provider,
                    Some(&workspace),
                    &history,
                    TurnInput {
                        id: format!("docs-{case}"),
                        prompt: prompt.to_string(),
                        plan: false,
                    },
                    &host,
                    CancellationToken::new(),
                    ext,
                ),
            );
            let answer = match tokio::time::timeout(std::time::Duration::from_secs(155), run).await
            {
                Ok(Ok(turn)) => match turn.messages.last() {
                    Some(Message::Assistant(r)) => r.text.clone(),
                    _ => "NO ANSWER".into(),
                },
                Ok(Err(e)) => format!("ERROR {e:?}"),
                Err(_) => "TIMEOUT".into(),
            };
            eprintln!(
                "P18 {}",
                json!({"case":case,"mode":format!("{mode:?}"),"model":model,"steps":host.steps.into_inner().unwrap(),"approvals":host.approvals.into_inner().unwrap(),"answer":answer,"requests":provider.calls.into_inner().unwrap()})
            );
        }
    }
}

#[tokio::test]
async fn compound_fixture_enforces_step_order_and_denials() {
    struct Next;
    impl Provider for Next {
        async fn complete(
            &self,
            history: &[Message],
            tools: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let names = tools.iter().map(|t| t.name).collect::<Vec<_>>();
            if !tools.iter().any(|t| t.name == "replace_text") {
                return Err(format!("Unexpected model step {names:?}"));
            }
            assert!(tools.iter().any(|t| t.name == "run_check"));
            assert!(!tools.iter().any(|t| t.name == "mcp_call"));
            assert!(format!("{history:?}").contains("cobalt-472"));
            Err("Reached edit step".into())
        }
    }

    for (version, deny, expected) in [("3.2", false, 2), ("3.2", true, 1), ("3.1", false, 2)] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("requirements.txt"),
            format!("AtlasBox=={version}"),
        )
        .unwrap();
        let host = Trace {
            deny,
            ..Default::default()
        };
        let (search, _req) =
            web_search::fixture::server(200, json!({"grounding":{"generic":[]}})).await;
        let ext = Extensions {
            web_search: Some(search),
            context_window: Some(32000),
            servers: vec![McpServer {
                id: SERVER.into(),
                root: std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
                transport: McpTransport::Stdio {
                    command: "python3".into(),
                    args: vec!["documentation.py".into()],
                    env: Default::default(),
                },
            }],
            capabilities: vec![Capability {
                id: SERVER.into(),
                label: "context7".into(),
                enabled: true,
                profile: serde_json::from_value(
                    json!({"kind":"connector","operations":["read"],"aliases":["Context7"]}),
                )
                .unwrap(),
            }],
            source_routing: true,
            verify_code_completion: true,
            defer_builtin_tools: true,
            ..Default::default()
        };
        let prompt = "Check AtlasBox API documentation for flush(), fix usage and run tests";
        let workspace = Workspace::open(dir.path()).unwrap();
        assert!(documentation::compound::Step::start(&workspace, prompt, &ext, None).is_some());
        let run = run_session(
            &Next,
            Some(&workspace),
            &[],
            TurnInput {
                id: "compound".into(),
                prompt: prompt.into(),
                plan: false,
            },
            &host,
            CancellationToken::new(),
            ext,
        )
        .await;
        let steps = host.steps.lock().unwrap();
        assert_eq!(
            steps.iter().filter(|s| s[0] == "mcp_call").count(),
            expected,
            "{version} {deny} {steps:?} {:?}",
            run.as_ref().err()
        );
        if deny || version == "3.1" {
            assert!(run.unwrap().paused);
            assert!(!steps.iter().any(|s| matches!(
                s[0].as_str(),
                Some("web_search" | "web_read" | "replace_text" | "run_check")
            )));
        } else {
            assert!(
                matches!(run,Err(ref message) if message.contains("Reached edit step")),
                "{steps:?} {:?}",
                run.as_ref().err()
            );
        }
    }
}
