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
