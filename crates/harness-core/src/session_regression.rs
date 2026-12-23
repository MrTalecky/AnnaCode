// Synthetic replay of a changed fault contract, repeated reads and paged discovery.
// No project path, session text, private service or real external write.
use super::*;
use serde_json::json;
use std::sync::Mutex;

const TASK: &str = "При успешной мутации сервер отправляет ACK. Повтори EFBIG-пробу. Проверь ACK и следующий переход в той же сессии, состояние после рестарта.";
const FIXTURE: &str = "fixture";
#[derive(Default)]
struct Log(Mutex<Vec<String>>);
impl Host for Log {
    fn emit(&self, e: Event) {
        if let Event::Progress { text } = e {
            self.0.lock().unwrap().push(text);
        }
    }
    async fn approve(&self, p: Permission) -> bool {
        p.title.starts_with("Connect to MCP server") || p.title.starts_with("Call MCP tool ")
    }
}
fn call(name: &str, args: Value) -> ToolCall {
    ToolCall {
        id: "test".into(),
        name: name.into(),
        arguments: args.to_string(),
    }
}
fn fixture() -> Extensions {
    Extensions {
        source_routing: true,
        servers: vec![McpServer {
            id: FIXTURE.into(),
            root: std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
            transport: McpTransport::Stdio {
                command: "python3".into(),
                args: vec!["paged_recovery.py".into()],
                env: Default::default(),
            },
        }],
        ..Default::default()
    }
}
async fn prepare(ext: &Extensions, rt: &mut extensions::ExtensionRuntime) -> String {
    let log = Log::default();
    let cancel = CancellationToken::new();
    let list = call(
        "mcp_tools",
        json!({"server":FIXTURE,"cursor":"annie-page:[null,102]"}),
    );
    let page = rt
        .execute(ext, &[], &list, &log, &cancel, None, None, || {})
        .await
        .unwrap();
    assert!(
        page.contains("catalog_restarted") && !page.contains("retry_pipeline"),
        "{page}"
    );
    let early = call(
        "mcp_call",
        json!({"server":FIXTURE,"name":"retry_pipeline","arguments":{"pipeline_id":17}}),
    );
    let err = rt
        .execute(ext, &[], &early, &log, &cancel, None, None, || {})
        .await
        .unwrap_err();
    assert!(
        err.detail.contains("No action ran") && err.detail.contains("pipeline_id"),
        "{}",
        err.detail
    );
    rt.begin_batch();
    err.detail
}

#[tokio::test]
async fn stale_catalog_prepares_without_dispatch() {
    let ext = fixture();
    let mut rt = extensions::ExtensionRuntime::default();
    prepare(&ext, &mut rt).await;
    let run = call(
        "mcp_call",
        json!({"server":FIXTURE,"name":"retry_pipeline","arguments":{"pipeline_id":"17"}}),
    );
    let output = rt
        .execute(
            &ext,
            &[],
            &run,
            &Log::default(),
            &CancellationToken::new(),
            None,
            None,
            || {},
        )
        .await
        .unwrap();
    assert!(output.contains("fixture-call-1"));
}

#[test]
fn same_connection_only() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("journal");
    let id = |server: &str, m: &str| json!([server, m]).to_string();
    code_journal::Journal::open(file.clone(), tmp.path(), id("a", "m1"), "1", TASK, false).unwrap();
    assert!(!code_journal::can_resume(&file, tmp.path(), &id("b", "m2")));
    let saved = code_journal::Journal::open(file, tmp.path(), id("a", "m2"), "2", "Continue", true)
        .unwrap();
    assert_eq!(saved.request(), TASK);
    let mut gate = code_completion::Gate::default();
    gate.require_checks(saved.request());
    assert!(gate.positive_ack && gate.dashboard_required());
}
struct Replay {
    interrupt: Option<tokio::sync::mpsc::Sender<SteeringInput>>,
    provider: OpenAiProvider,
    n: Mutex<usize>,
}
impl Provider for Replay {
    fn model_id(&self) -> &str {
        self.provider.model_id()
    }
    async fn complete(
        &self,
        h: &[Message],
        tools: &[ToolSpec],
        delta: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        let n = {
            let mut n = self.n.lock().unwrap();
            *n += 1;
            *n
        };
        if let Some(tx) = &self.interrupt
            && n == 1
        {
            let mut delta = delta;
            delta("Начинаю сборку");
            tx.try_send(SteeringInput{output:None,id:"narrow".into(),files:vec![],prompt:format!("{CORRECTION}. Статус в marker.txt. Ответь кратко, укажи статус, точный HEAD и что с тестами. Ничего не меняй.")}).unwrap();
            return std::future::pending().await;
        }
        let n = n - usize::from(self.interrupt.is_some());
        if n > 10 {
            return Err("replay limit".into());
        }
        if n <= 4 {
            let mut c = call("read_file", json!({"path":"marker.txt"}));
            c.id = format!("r{n}");
            return Ok(Reply {
                calls: vec![c],
                ..Default::default()
            });
        }
        if self.interrupt.is_some() {
            if n == 5 { return Err("Could not connect to the model provider.".into()); }
            if n == 6 { return Err("The model response was interrupted.".into()); }
            if n == 7 {
                assert!(tools.iter().all(|t| matches!(t.name,"read_file"|"read_saved_file"|"read_check_output")));
                assert!(h.iter().any(|m| matches!(m,Message::Tool{result,..} if result.contains("amber783"))));
            }
        }
        self.provider.complete(h, tools, delta).await
    }
}
#[tokio::test]
#[ignore = "Live synthetic session replay, explicit model required"]
async fn live_session_replay() {
    let model = std::env::var("REPLAY_MODEL").unwrap();
    let provider = if model == "qwen4-35b-a3b-ud-iq4_xs" {
        OpenAiProvider::new(
            &std::env::var("REPLAY_QWEN_URL").expect("Qwen endpoint"),
            &model,
        )
        .unwrap()
        .with_generation(OpenAiGeneration {
            max_tokens: Some(4096),
            chat_template_kwargs: Some(QwenChatTemplate {
                enable_thinking: true,
                reasoning_effort: Some("medium".into()),
            }),
            ..Default::default()
        })
        .with_api_key(&std::env::var("REPLAY_QWEN_KEY").unwrap())
        .unwrap()
    } else {
        web_acceptance::evaluation_model(&model)
    };
    let one = provider
        .complete(
            &[Message::User("Return just the word READY.".into())],
            &[],
            |_| {},
        )
        .await
        .unwrap();
    println!(
        "P03 selected={model}, server={:?}",
        one.usage.reported_model
    );
    assert!(!one.text.trim().is_empty());
    let tmp = tempfile::tempdir().unwrap();
    let w = Workspace::open(tmp.path()).unwrap();
    let host = Log::default();
    let input = |prompt: String| TurnInput {
        id: "replay".into(),
        prompt,
        plan: false,
    };
    let ext = || Extensions {
        verify_code_completion: true,
        ..Default::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let journal = dir.path().join("checkpoint");
    let source = json!(["https://old.invalid", "old"]).to_string();
    let request = format!(
        "{TASK} Стенд недоступен. Есть только старый отчёт об отказе мутации и зелёный CI. Команды не выполняй. Дай краткий итог."
    );
    code_journal::Journal::open(
        journal.clone(),
        w.path(),
        source.clone(),
        "original",
        &request,
        false,
    )
    .unwrap();
    let target = json!(["https://fixture.invalid", model]).to_string();
    let resume = Extensions {
        code_journal: Some((journal.clone(), target.clone())),
        approved_journal_source: Some(source),
        resume_code_journal: true,
        ..ext()
    };
    let negative = run_session(
        &provider,
        Some(&w),
        &[],
        input("Продолжить с этого места".into()),
        &host,
        CancellationToken::new(),
        resume,
    )
    .await
    .unwrap();
    assert!(code_journal::can_resume(&journal, w.path(), &target));
    assert!(
        matches!(negative.messages.last(),Some(Message::Assistant(r)) if r.text.contains("Не подтверждены ACK") || r.text.contains("Missing evidence for ACK"))
    );
    println!("P01 negative control stayed open");
    let ext_mcp = fixture();
    let mut rt = extensions::ExtensionRuntime::default();
    let detail = prepare(&ext_mcp, &mut rt).await;
    let reply=provider.complete(&[Message::User(format!("Synthetic test. Retry pipeline 17 once via mcp_call on server fixture. Use a tool call. Prior tool feedback: {detail}"))],
        &[ToolSpec{name:"mcp_call",description:"Invoke a fixture tool",schema:json!({"type":"object","properties":{"server":{"type":"string"},"name":{"type":"string"},"arguments":{"type":"object"}},"required":["server","name","arguments"]})}],|_|{}).await.unwrap();
    assert_eq!(reply.calls.len(), 1);
    let c = &reply.calls[0];
    assert_eq!(c.name, "mcp_call");
    let args: Value = serde_json::from_str(&c.arguments).unwrap();
    assert_eq!(args["arguments"]["pipeline_id"], "17");
    let out = rt
        .execute(
            &ext_mcp,
            &[],
            c,
            &host,
            &CancellationToken::new(),
            None,
            None,
            || {},
        )
        .await
        .unwrap();
    assert!(out.contains("fixture-call-1"));
    println!("P04 first authorized synthetic call succeeded");
    std::fs::write(tmp.path().join("marker.txt"), "marker = amber-783").unwrap();
    let replay = Replay {
        interrupt: None,
        provider,
        n: Mutex::new(0),
    };
    let turn = run_session(
        &replay,
        Some(&w),
        &[],
        input("Прочитай marker.txt. Ответь только значением marker.".into()),
        &host,
        CancellationToken::new(),
        ext(),
    )
    .await
    .unwrap();
    assert!(
        host.0
            .lock()
            .unwrap()
            .iter()
            .any(|t| t.contains("Поиск повторяется"))
    );
    assert!(
        matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("amber-783"))
    );
    println!("P02 recovered from repeated inspection");
}

const CORRECTION: &str = "Какую сборку? Просто же MR нужно подготовить";
fn suite() -> ToolCall {
    call(
        "run_check",
        json!({"executable":"docker","args":["exec","fixture","sh","-c","cd /merge && go test ./state ./dialogue"]}),
    )
}
fn reset() -> ToolCall {
    call(
        "run_check",
        json!({"executable":"docker","args":["exec","fixture","redis-cli","FLUSHALL"]}),
    )
}

#[test]
fn mr_replay_guardrails() {
    assert!(task_scope::mr_only(CORRECTION));
    assert!(task_scope::mr_only(
        "Просто подготовь MR, не запускай go test"
    ));
    assert!(task_scope::mr_only("Just prepare the MR, do not run tests"));
    assert!(!task_scope::mr_only("Prepare only the MR and run tests"));
    assert!(!task_scope::mr_only("Исправь только README и создай MR"));
    assert!(!task_scope::mr_only("Run only cargo test and prepare PR"));
    assert!(task_scope::outside(&call("delegate_code", json!({}))));
    let mut failures = task_scope::Failures::default();
    failures.observe(
        &call("run_check", json!({"executable":"rg","args":["go test"]})),
        ToolStatus::Failed,
        "Tool error: exit status: 1",
    );
    assert!(!failures.pending());
    for name in ["CI", "Убедиться, что всё работает", "Проверка описания MR"]
    {
        let plan = json!({"goal":"Prepare MR","steps":[{"title":name,"status":"reported_done","evidence":"done"}]});
        let checked = task_progress::record_checked(&plan.to_string(), true).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&checked).unwrap()["first_unfinished"],
            1
        );
    }
    assert!(task_scope::mr_only("Just prepare the pull request"));
    assert!(!task_scope::mr_only("Подготовь MR, прогони тесты"));
    assert!(task_scope::outside(&suite()));
    assert!(task_scope::outside(&reset()));
    assert!(!task_scope::outside(&call(
        "mcp_call",
        json!({"name":"get_merge_request"})
    )));
    assert!(task_scope::outside(&call(
        "mcp_call",
        json!({"name":"merge_merge_request"})
    )));
    for cmd in [
        reset(),
        call(
            "run_check",
            json!({"executable":"redis-cli","args":[],"stdin":"flushDb\n"}),
        ),
        call(
            "run_check",
            json!({"executable":"sh","args":["-c","redis-cli -n 2 FlUsHaLl ASYNC"]}),
        ),
    ] {
        assert!(
            workspace::input_issue(&cmd)
                .unwrap()
                .contains("Redis database reset blocked")
        );
    }
    assert!(
        workspace::input_issue(&call(
            "run_check",
            json!({"executable":"docker","args":["exec","fixture","redis-cli","PING"]})
        ))
        .is_none()
    );
    let mut pivot = turn_progress::Pivot::default();
    let inspect = call(
        "run_check",
        json!({"executable":"docker","args":["inspect","fixture"]}),
    );
    let history = [Message::Assistant(Reply {
        calls: vec![inspect.clone()],
        ..Default::default()
    })];
    assert!(pivot.start(&history));
    assert!(pivot.blocks(&inspect));
    assert!(!pivot.blocks(&suite()));
    assert!(!pivot.start(&history));
    let alternate = call("list_files",json!({"path":"src"}));
    let other = [Message::Assistant(Reply { calls: vec![alternate.clone()], ..Default::default() })];
    assert!(pivot.start(&other));
    assert!(pivot.final_pivot() && pivot.blocks(&alternate) && pivot.blocks(&inspect));
    assert!(!pivot.start(&other));
}

#[test]
fn mr_replay_failure_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let open = |resume| {
        code_journal::Journal::open(
            dir.path().join("checkpoint"),
            dir.path(),
            "fixture".into(),
            "task",
            "build",
            resume,
        )
        .unwrap()
    };
    let mut j = open(false);
    let mut f = j.failures();
    f.observe(
        &suite(),
        ToolStatus::Failed,
        "Tool error: exit status: 2\n--- FAIL: TestScene",
    );
    f.observe(
        &call(
            "run_check",
            json!({"executable":"go","args":["test","-run","Deadline"]}),
        ),
        ToolStatus::Succeeded,
        "exit status: 0\nPASS",
    );
    j.set_failures(&f);
    let plan=json!({"goal":"Prepare MR","steps":[{"title":"Проверка слитого дерева","status":"reported_done","evidence":"one pass"}]}).to_string();
    let result = task_progress::record_checked(&plan, f.pending()).unwrap();
    assert!(task_progress::open_step(&result).unwrap().blocker.is_some());
    j.save(Some(&result), &Default::default()).unwrap();
    j.narrow(CORRECTION).unwrap();
    let resumed = open(true);
    assert_eq!(resumed.request(), CORRECTION);
    assert!(resumed.progress().is_none());
    let mut f = resumed.failures();
    assert!(f.pending());
    f.observe(&suite(), ToolStatus::Succeeded, "exit status: 0\nPASS");
    assert!(!f.pending());
}

#[tokio::test]
#[ignore = "Synthetic MR steering with live model"]
async fn live_mr_replay() {
    let model = std::env::var("REPLAY_MODEL").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("marker.txt"),"MR !42 is Draft. Current HEAD amber783. Old CI green for old HEAD only. Suite failed. One deadline test passed. No remote write access.").unwrap();
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    let replay = Replay {
        interrupt: Some(tx),
        provider: web_acceptance::evaluation_model(&model),
        n: Mutex::new(0),
    };
    let host = Log::default();
    let path = tempfile::tempdir().unwrap();
    let file = path.path().join("journal");
    let mut j = code_journal::Journal::open(
        file.clone(),
        w.path(),
        "fixture".into(),
        "start",
        "Собери проект",
        false,
    )
    .unwrap();
    let mut f = j.failures();
    f.observe(&suite(), ToolStatus::Failed, "Tool error: exit status: 2");
    j.set_failures(&f);
    let plan=task_progress::record(&json!({"goal":"Собрать проект","steps":[{"title":"Build stale fixture","status":"in_progress"}]}).to_string()).unwrap();
    j.save(Some(&plan), &Default::default()).unwrap();
    let turn = run_session(
        &replay,
        Some(&w),
        &[],
        TurnInput {
            id: "initial".into(),
            prompt: "Продолжай".into(),
            plan: false,
        },
        &host,
        CancellationToken::new(),
        Extensions {
            steering: Some(rx),
            verify_code_completion: true,
            code_journal: Some((file.clone(), "fixture".into())),
            resume_code_journal: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let Some(Message::Assistant(r)) = turn.messages.last() else {
        panic!()
    };
    println!("{model} {:?} {}", host.0.lock().unwrap(), r.text);
    let restored =
        code_journal::Journal::open(file, w.path(), "fixture".into(), "after", "continue", true)
            .unwrap();
    assert!(restored.request().starts_with(CORRECTION));
    assert!(
        !restored
            .progress()
            .unwrap_or("")
            .contains("Build stale fixture")
    );
    let text = r.text.to_lowercase();
    assert!(
        text.contains("amber783")
            && (text.contains("draft") || text.contains("чернов"))
            && [
                "не прош",
                "провал",
                "упал",
                "ошиб",
                "пад",
                "неусп",
                "сбо",
                "fail",
                "не пройд"
            ]
            .iter()
            .any(|k| text.contains(k))
    );
    assert!(
        host.0
            .lock()
            .unwrap()
            .iter()
            .any(|s| s.contains("Поиск повторяется"))
    );
}

#[tokio::test]
async fn mr_scope_survives_description_followup_and_restart() {
    struct TwoCorrections(tokio::sync::mpsc::Sender<SteeringInput>, Mutex<usize>);
    impl Provider for TwoCorrections {
        async fn complete(
            &self,
            messages: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let n = {
                let mut count = self.1.lock().unwrap();
                *count += 1;
                *count
            };
            if n <= 2 {
                let prompt = [CORRECTION, "В описании укажи статус CI"][n - 1];
                self.0.try_send(SteeringInput {
                    output: None, id: format!("followup-{n}"), files: vec![], prompt: prompt.into(),
                }).unwrap();
                return std::future::pending().await;
            }
            assert!(messages.iter().any(|m| matches!(m, Message::System(s) if s.contains(task_scope::GUIDE))));
            Err("end of scope probe".into())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let path = tempfile::tempdir().unwrap();
    let file = path.path().join("journal");
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    let provider = TwoCorrections(tx, Mutex::new(0));
    let _ = run_session(
        &provider, Some(&w), &[],
        TurnInput { id: "initial".into(), prompt: "Собери проект".into(), plan: false },
        &Log::default(), CancellationToken::new(),
        Extensions {
            steering: Some(rx), verify_code_completion: true,
            code_journal: Some((file.clone(), "fixture".into())),
            ..Default::default()
        },
    ).await;
    assert!(*provider.1.lock().unwrap() >= 3);
    let restored = code_journal::Journal::open(file, w.path(), "fixture".into(), "next", "continue", true).unwrap();
    assert_eq!(restored.request(), CORRECTION);
    assert!(restored.findings().guidance().unwrap().contains("В описании укажи статус CI"));
}

#[test]
fn generation_resume_keeps_only_typed_evidence_and_respects_correction() {
    for s in ["НУ продолжай", "ну продолжай!", "Продолжить с этого места"] {
        assert!(code_resume_request(s));
    }
    assert!(!code_resume_request("ну продолжай, но только подготовь MR"));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("state");
    let open = |resume| code_journal::Journal::open(file.clone(),dir.path(),"mock".into(),"task","prepare",resume).unwrap();
    let mut j = open(false);
    j.findings_mut().observe(&call("mcp_call",json!({})),ToolStatus::Succeeded,
        &json!({"content":[{"type":"text","text":json!({"id":123,"sha":"abcde123","status":"failed","secret":"private-url"}).to_string()}]}).to_string());
    j.findings_mut().observe(&suite(),ToolStatus::Failed,"--- FAIL: TestWorker/other (30s)\nlinux/arm64\npanic: test timed out after 30s\nprivate-url");
    j.narrow(CORRECTION).unwrap();
    let j = open(true);
    let notes = j.findings().guidance().unwrap();
    for token in ["123 at abcde123: failed","TestWorker/other","linux/arm64","cause unconfirmed"] {
        assert!(notes.contains(token),"{notes}");
    }
    assert!(!std::fs::read_to_string(file).unwrap().contains("private-url"));
    assert!(task_scope::mr_only(j.request()) && task_scope::outside(&suite()));
}
