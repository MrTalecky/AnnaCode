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
        "exit status: 0\nPASS\nok example/worker 0.02s",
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
    f.observe(&suite(), ToolStatus::Succeeded, "exit status: 0\nok state\nok dialogue");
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

#[test]
fn legacy_failure_diagnostics_and_scope_are_not_success_receipts() {
    let c = call(
        "run_check",
        json!({"executable":"docker","args":["exec","box","go","test","./..."]}),
    );
    let hash = serde_json::from_str::<workspace::Check>(&c.arguments)
        .unwrap()
        .receipt_hash();
    let mut failures: task_scope::Failures = serde_json::from_value(json!([hash])).unwrap();
    let history = [
        Message::Assistant(Reply {
            calls: vec![c.clone()],
            ..Default::default()
        }),
        Message::Tool {
            id: c.id.clone(),
            result: "exit status: 0\ngo version go1.26 linux/arm64\nFAIL\tprivate [build failed]"
                .into(),
        },
    ];
    let facts = failures.diagnostics(&history);
    assert!(
        facts.contains("linux/arm64")
            && facts.contains("build failed")
            && !facts.contains("private")
    );
    failures.new_scope();
    assert!(failures.historical() && !failures.blocking());
    failures.observe(&suite(), ToolStatus::Succeeded, "exit status: 0\nok state\nok dialogue");
    assert!(failures.pending());
    failures.observe(&c, ToolStatus::Succeeded, "exit status: 0\n--- FAIL: TestA");
    assert!(failures.blocking());
    failures.observe(&c, ToolStatus::Succeeded, "exit status: 0\nok internal/ledger");
    assert!(!failures.pending());
}

#[test]
fn rotated_queries_interleaved_with_file_reads_have_bounded_retries() {
    let mut f = code_findings::Findings::default();
    for i in 0..12 {
        f.observe(
            &call("read_file", json!({"path":format!("source-{i}")})),
            ToolStatus::Succeeded,
            "file",
        );
        f.observe(
            &call(
                "run_check",
                json!({"executable":"grep","args":["-C",i.to_string(),"pattern","test.log"]}),
            ),
            ToolStatus::Succeeded,
            "exit status: 0\nsame",
        );
        assert_eq!(f.stalled(), i == 11);
    }
    f.observe(
        &call("replace_text", json!({})),
        ToolStatus::Succeeded,
        "updated",
    );
    assert!(!f.stalled());
}

#[test]
fn catalog_projection_keeps_cursor_and_fresh_pages_without_changing_archive() {
    let mut history = vec![];
    for i in 0..4 {
        let page = json!({"catalog_restarted":true,"file_write":{"requirement":"read_back"},"nextCursor":format!("cursor-{i}"),"tools":[{"name":format!("query_{i}"),"inputSchema":{"description":"x".repeat(30000)}}]});
        history.push(Message::Assistant(Reply {
            calls: vec![call("mcp_tools", json!({}))],
            ..Default::default()
        }));
        history.push(Message::Tool {
            id: "test".into(),
            result: page.to_string(),
        });
    }
    let mut projected = vec![];
    check_output::append_previews(&mut projected, &history, 0);
    assert!(
        matches!(&projected[1],Message::Tool{result,..} if result.len()<400 && result.contains("cursor-0") && result.contains("query_0") && result.contains("read_back") && result.contains("catalog_restarted"))
    );
    assert!(matches!(&projected[5],Message::Tool{result,..} if result.len()>30000));
    assert!(matches!(&history[1],Message::Tool{result,..} if result.len()>30000));
}

#[tokio::test]
async fn answered_decision_preserves_report_and_previous_failure_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let file = dir.path().join("journal");
    let open = |resume| {
        code_journal::Journal::open(
            file.clone(),
            w.path(),
            "fixture".into(),
            "task",
            "Run tests before reporting from result.txt",
            resume,
        )
        .unwrap()
    };
    let mut j = open(false);
    let mut f = j.failures();
    f.observe(&suite(), ToolStatus::Failed, "Tool error: exit status: 1");
    j.set_failures(&f);
    let mut group = group_recovery::Group::default();
    group.reserve(&call("delegate_code", json!({})), "pending editor");
    j.save_group(&group, &Default::default()).unwrap();
    assert!(open(true).group().active());
    let plan=json!({"goal":"Review status","steps":[{"title":"Report CI","status":"reported_done","evidence":"CI success"}]}).to_string();
    j.save(
        Some(&task_progress::record_checked(&plan, true).unwrap()),
        &Default::default(),
    )
    .unwrap();
    let history=[Message::User("Review status".into()),Message::Decision{
        decision:serde_json::from_value(json!({"id":"d","prompt":"Which evidence?","recommendation":0,
        "options":[{"label":"CI only","detail":"Report CI"},{"label":"Both","detail":"Include local"}]})).unwrap(),
        preface:String::new()}];
    let model = crate::tests::ScriptedProvider::new([
        Reply {
            calls: vec![call(
                task_progress::TOOL,
                serde_json::from_str(&plan).unwrap(),
            )],
            ..Default::default()
        },
        Reply {
            text: "The requested CI report is ready.".into(),
            ..Default::default()
        },
    ]);
    let turn = run_session(
        &model,
        Some(&w),
        &history,
        TurnInput {
            id: "answer".into(),
            prompt: "CI only".into(),
            plan: false,
        },
        &Log::default(),
        CancellationToken::new(),
        Extensions {
            verify_code_completion: true,
            code_journal: Some((file.clone(), "fixture".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(
        matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("CI report") && r.text.contains("Earlier checks failed")),
        "{:?}",
        turn.messages.last()
    );
    let saved = open(true);
    assert!(saved.failures().historical() && !saved.failures().blocking());
    assert!(saved.findings().guidance().unwrap().contains("CI only"));
    assert_eq!(saved.request(), "CI only");
    assert!(saved.handoff().unwrap().contains("result.txt"));
    assert!(!saved.group().active());
    assert!(
        saved
            .progress()
            .and_then(task_progress::open_step)
            .is_none()
    );
}

#[tokio::test]
async fn separate_outages_recover_after_successful_reads() {
    struct Intermittent(Mutex<usize>);
    impl Provider for Intermittent {
        async fn complete(
            &self,
            _: &[Message],
            tools: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let mut n = self.0.lock().unwrap();
            *n += 1;
            match *n {
                1 | 5 => Err("Could not connect to the model provider.".into()),
                3 => Err("The model response timed out.".into()),
                2 | 4 | 6 => {
                    assert!(tools.iter().all(|t| matches!(
                        t.name,
                        "read_file" | "read_saved_file" | "read_check_output"
                    )));
                    let mut read = call("read_file", json!({"path":format!("{}.txt",*n)}));
                    read.id = n.to_string();
                    Ok(Reply {
                        calls: vec![read],
                        ..Default::default()
                    })
                }
                7 => Ok(Reply {
                    text: "Three files checked.".into(),
                    ..Default::default()
                }),
                _ => panic!("Unexpected replay"),
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    for n in [2, 4, 6] {
        std::fs::write(dir.path().join(format!("{n}.txt")), format!("content-{n}")).unwrap();
    }
    let turn = run_session(
        &Intermittent(Mutex::new(0)),
        Some(&w),
        &[],
        TurnInput {
            id: "a".into(),
            prompt: "Inspect these files".into(),
            plan: false,
        },
        &Log::default(),
        CancellationToken::new(),
        Extensions {
            verify_code_completion: true,
            code_journal: Some((dir.path().join("journal"), "fixture".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(!turn.paused);
    assert_eq!(
        turn.messages
            .iter()
            .filter(|m| matches!(m,Message::Tool{result,..} if result.contains("content-")))
            .count(),
        3
    );
}

#[tokio::test]
#[ignore = "Explicit model, synthetic workspace, no connector or command access"]
async fn live_resume_report() {
    let dir = tempfile::tempdir().unwrap();
    let saved = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("result.txt"),"CI build id quartz-7231 passed. Local suite failed at TestLedger. Only one isolated test passed.").unwrap();
    let file = saved.path().join("journal");
    let mut j=code_journal::Journal::open(file.clone(),w.path(),"fixture".into(),"previous","Read result.txt and report the exact CI build ID and failed local test. Do not execute commands or change files.",false).unwrap();
    let mut f = j.failures();
    f.observe(&suite(), ToolStatus::Failed, "Tool error: exit status: 1");
    j.set_failures(&f);
    j.decision_answer("Report only").unwrap();
    drop(j);
    let name = std::env::var("REPLAY_MODEL").unwrap();
    let mode=std::env::var("REPLAY_MODE").unwrap_or_else(|_|"auto".into());
    let provider = web_acceptance::evaluation_model(&name).with_policy(ModelPolicy{
        mode:serde_json::from_value(json!(mode)).unwrap(),..Default::default()
    }).unwrap();
    let turn = run_session(
        &provider,
        Some(&w),
        &[Message::User("Earlier conversation".into())],
        TurnInput {
            id: "resume".into(),
            prompt: "Continue".into(),
            plan: false,
        },
        &Log::default(),
        CancellationToken::new(),
        Extensions {
            verify_code_completion: true,
            code_journal: Some((file, "fixture".into())),
            resume_code_journal: true,
            fresh_code_context: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let Some(Message::Assistant(r)) = turn.messages.last() else {
        panic!()
    };
    let calls = turn
        .messages
        .iter()
        .filter_map(|m| {
            if let Message::Assistant(r) = m {
                Some(&r.calls)
            } else {
                None
            }
        })
        .flatten()
        .map(|c| c.name.as_str())
        .collect::<Vec<_>>();
    println!("{name} {mode}: {calls:?} {}", r.text);
    assert!(!turn.paused && r.text.contains("quartz-7231") && r.text.contains("TestLedger"));
    assert!(calls.contains(&"read_file") && calls.len() <= 6 && !calls.contains(&"run_check"));
}

#[test]
fn only_explicit_scope_changes_retire_failed_checks() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("journal");
    let open = |resume| {
        code_journal::Journal::open(
            file.clone(),
            dir.path(),
            "fixture".into(),
            "task",
            "Run tests",
            resume,
        )
        .unwrap()
    };
    let mut j = open(false);
    let mut f = j.failures();
    f.observe(&suite(), ToolStatus::Failed, "Tool error: exit status: 1");
    j.set_failures(&f);
    for answer in [
        "Yes",
        "Russian",
        "Fix and rerun all tests",
        "CI only\n2. Run tests",
        "исправь и повтори весь набор",
        "Не только MR, исправь ошибку и повтори весь набор",
        "Not only MR, fix the failure and rerun the suite",
    ] {
        j.decision_answer(answer).unwrap();
        assert!(open(true).failures().blocking());
        assert_eq!(open(true).request(), "Run tests");
    }
    assert!(task_scope::evidence_only(
        "1. Считать CI достаточным\n2. Нет, не нужно"
    ));
    j.decision_answer("1. Только MR").unwrap();
    assert!(task_scope::mr_only(open(true).request()));
    assert!(!open(true).failures().blocking() && open(true).failures().pending());
}

#[tokio::test]
async fn repeated_empty_searches_without_a_plan_stop_before_next_probe() {
    struct AllowSearch;
    impl Host for AllowSearch {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool {
            p.details.contains("/find\nArguments:")
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let replies = (0..13).flat_map(|i| {
        std::fs::write(dir.path().join(format!("f{i}")), format!("data {i}")).unwrap();
        let mut read = call("read_file", json!({"path":format!("f{i}")}));
        read.id = format!("read-{i}");
        let mut search = call(
            "run_check",
            json!({"executable":"find","args":[".","-name",format!("missing-{i}")]}),
        );
        search.id = format!("search-{i}");
        [read, search].map(|c| Reply {
            calls: vec![c],
            ..Default::default()
        })
    });
    let model = crate::tests::ScriptedProvider::new(replies);
    let turn = run_session(
        &model,
        Some(&w),
        &[],
        TurnInput {
            id: "a".into(),
            prompt: "Find missing input".into(),
            plan: false,
        },
        &AllowSearch,
        CancellationToken::new(),
        Extensions {
            verify_code_completion: true,
            context_window: Some(64000),
            code_journal: Some((dir.path().join("journal"), "fixture".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(turn.paused);
    assert_eq!(turn.messages.iter().filter(|m| matches!(m,Message::Tool{id,result} if id.starts_with("search-") && result.starts_with("exit status: 0"))).count(),12);
}

#[test]
fn generation_december_checkpoint_recovers_targets_without_replaying_commands() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("journal");
    let open = |resume| {
        code_journal::Journal::open(
            file.clone(),
            dir.path(),
            "fixture".into(),
            "task",
            "Continue",
            resume,
        )
        .unwrap()
    };
    let mut j = open(false);
    let suite = call(
        "run_check",
        json!({"executable":"docker","args":["exec","box","sh","-c","go test ./internal/ledger | tail -15; echo RC=$?"]}),
    );
    let fail = "exit status: 0\n--- FAIL: TestLedger (0.03s)\nFAIL\tinternal/ledger\nRC=0";
    j.observe_check(&suite, fail);
    let mut f = j.failures();
    f.observe(&suite, ToolStatus::Succeeded, fail);
    f.observe(&suite, ToolStatus::Succeeded, "exit status: 0\nRC=0\n");
    assert!(f.blocking());
    j.set_failures(&f);
    let ci = call("mcp_call", json!({}));
    for (id, status) in [("101", "failed"), ("102", "success")] {
        let response = json!({"id":id,"stage":"check","status":status,"commit":{"id":"a12b345"},"pipeline":{"id":"108","sha":"a12b345","status":status}});
        j.findings_mut().observe(
            &ci,
            ToolStatus::Succeeded,
            &json!({"content":[{"type":"text","text":response.to_string()}]}).to_string(),
        );
    }
    let log = call("read_file", json!({"path":"log.txt"}));
    let plan=task_progress::record_checked(&json!({"goal":"Verify local package","steps":[{"title":"CI","status":"reported_done","evidence":"retry passed"}]}).to_string(),true).unwrap();
    j.save(Some(&plan), &Default::default()).unwrap();
    j.findings_mut()
        .observe(&log, ToolStatus::Succeeded, "old run");
    j.save_observations().unwrap();
    drop(j);
    let mut j = open(true);
    let summary = j.resume_summary();
    for piece in [
        "Verify local package",
        "TestLedger",
        "./internal/ledger",
        "docker",
        "go test",
    ] {
        assert!(summary.contains(piece), "{summary}");
    }
    let notes = j.findings().guidance().unwrap();
    assert!(
        notes.contains("job 102 at a12b345: success")
            && notes.contains("check 108 at a12b345: success"),
        "{notes}"
    );
    for _ in 0..2 {
        j.findings_mut()
            .observe(&log, ToolStatus::Succeeded, "old run");
    }
    assert!(j.findings().needs_pivot());
    j.findings_mut()
        .observe(&log, ToolStatus::Succeeded, "new run");
    assert!(!j.findings().needs_pivot());
    assert!(j.failures().blocking());
    assert!(!summary.contains("tail -15"));

    let direct = call(
        "run_check",
        json!({"executable":"docker","args":["exec","box","go","test","./internal/ledger"]}),
    );
    let mut resumed = j.failures();
    resumed.observe(&direct, ToolStatus::Succeeded, "exit status: 0\nok internal/ledger");
    assert!(!resumed.pending());
    for (suffix, resolved) in [("EXIT=$?", true), ("RC=0", false), ("RC=$?; echo done", false)] {
        let wrapped = call(
            "run_check",
            json!({"executable":"docker","args":["exec","box","sh","-c",
                format!("go test ./internal/ledger | tail -15; echo {suffix}")]}),
        );
        let mut f = task_scope::Failures::default();
        f.observe(&wrapped, ToolStatus::Succeeded, fail);
        assert!(f.blocking());
        f.observe(&direct, ToolStatus::Succeeded, "exit status: 0\nok internal/ledger");
        assert_eq!(!f.pending(), resolved, "{suffix}");
    }
}

#[test]
fn generation_false_success_and_argv_are_not_receipts() {
    assert_eq!(
        code_routing::report_source("Report the last failure from lib/status.log. Do not edit."),
        Some("lib/status.log")
    );
    assert_eq!(
        code_routing::report_source("Покажи ошибку из журнала.txt."),
        Some("журнала.txt")
    );
    assert_eq!(
        code_routing::report_source("Report the last failure from ../config.yml."),
        None
    );
    let search = call(
        "run_check",
        json!({"executable":"sh","args":["-c","grep 'some go test ./private' logs | tail"]}),
    );
    assert!(recovery_checks::observation(&search, "", None).is_none());
    let masked = call(
        "run_check",
        json!({"executable":"sh","args":["-c","go test ./a | tail; echo ./unrelated"]}),
    );
    let mut failures = task_scope::Failures::default();
    failures.observe(
        &masked,
        ToolStatus::Failed,
        "Tool error: exit status: 0\nUnverified wrapper.",
    );
    assert!(failures.blocking());
    let restored:task_scope::Failures=serde_json::from_value(json!(failures)).unwrap();
    assert!(restored.blocking());
    assert_eq!(
        recovery_checks::observation(&masked, "", None)
            .unwrap()
            .targets,
        vec!["./a"]
    );
    for s in [
        "EXIT=2",
        "panic: runtime error: growslice",
        "sh: docker: not found",
        "--- FAIL: TestLedger",
        "RC=1",
        "FAIL\tledger [build failed]",
    ] {
        assert!(recovery_checks::failure(&format!("exit status: 0\n{s}")).is_some());
    }
    assert!(recovery_checks::failure("exit status: 0\nRC=0\nPASS").is_none());
    for (exe, args) in [
        ("sh", vec!["tail", "-n", "40"]),
        ("docker", vec!["-a", "tail"]),
        (
            "git",
            vec!["rev-parse", "--short", "HEAD", "--abbrev-ref", "HEAD"],
        ),
        ("go", vec!["--version"]),
        ("git", vec!["grep", "--include=*.go", "abc"]),
        ("sed", vec!["head", "-n", "20"]),
    ] {
        assert!(
            workspace::input_issue(&call("run_check", json!({"executable":exe,"args":args})))
                .is_some()
        );
    }
    for (text, invalid) in [
        ("Прогоняю оба пакета целиком.", true),
        ("I'm running the tests.", true),
        ("Подготовил окружение. Дальше проверю пакеты.", false),
    ] {
        assert_eq!(
            communication::unsupported_activity(&call("user_message", json!({"text":text}))),
            invalid
        );
    }
    let mut u = ResponseUsage::default();
    u.observe_openai(&json!({"prompt_tokens":250}));
    assert_eq!(u.cache_read_tokens, None);
    u.observe_openai(
        &json!({"prompt_tokens_details":{"cached_tokens":0},"prompt_cache_hit_tokens":80}),
    );
    assert_eq!(u.cache_read_tokens, Some(0));
    u.observe_openai(&json!({"input_tokens_details":{"cached_tokens":140}}));
    assert_eq!(u.cache_read_tokens, Some(140));
}

#[tokio::test(start_paused = true)]
async fn generation_slow_reconnect_beyond_fast_retries_recovers_with_shared_budget() {
    struct Offline(Mutex<usize>, bool);
    impl Provider for Offline {
        async fn complete(
            &self,
            _: &[Message],
            tools: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let mut count = self.0.lock().unwrap();
            *count += 1;
            if *count > 1 {
                assert!(tools.iter().all(|t| matches!(
                    t.name,
                    "read_file" | "read_saved_file" | "read_check_output"
                )));
            }
            if self.1 && *count <= 6 {
                return Err(transport::FIRST.into());
            }
            if *count == 5 {
                return Err("Provider returned 503 Service Unavailable.".into());
            }
            if *count <= 6 {
                return Err("Could not connect to the model provider.".into());
            }
            assert_eq!(*count, 7);
            Ok(Reply {
                text: "Recovered.".into(),
                ..Default::default()
            })
        }
    }
    for msg in [
        "Provider returned 401 Unauthorized. 503",
        "Provider returned 429 Too Many Requests.",
        "Provider 400: error 502",
    ] {
        assert!(!transport::interrupted(msg));
    }
    assert_eq!(transport::retry_delay(900, false, None).as_secs(), 300);
    let remaining = std::time::Duration::from_secs(3);
    assert_eq!(transport::retry_delay(9, true, Some(remaining)), remaining);
    for (budget, attempts, timeouts) in [(8, 7, false), (5, 5, false), (8, 7, true), (5, 5, true)] {
        let dir = tempfile::tempdir().unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        let offline = Offline(Mutex::new(0), timeouts);
        let turn = run_session(
            &offline,
            Some(&w),
            &[],
            TurnInput {
                id: "task".into(),
                prompt: format!("/budget {budget}\nExplain this project"),
                plan: false,
            },
            &Log::default(),
            CancellationToken::new(),
            Extensions {
                code_journal: Some((dir.path().join("journal"), "fixture".into())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(*offline.0.lock().unwrap(), attempts);
        assert_eq!(turn.paused, budget < 7, "{:?}", turn.messages.last());
    }
}

#[tokio::test]
async fn generation_invalid_pair_changes_strategy_and_keeps_diagnostics_private() {
    struct Attempts(Mutex<usize>);
    impl Provider for Attempts {
        fn model_id(&self) -> &str {
            "fixture:4b"
        }
        fn model_policy(&self) -> ModelPolicy {
            ModelPolicy {
                mode: HarnessMode::Standard,
                ..Default::default()
            }
        }
        async fn complete(
            &self,
            history: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let mut n = self.0.lock().unwrap();
            *n += 1;
            let mut c = match *n {
                1 | 2 => call(
                    "run_check",
                    json!({"executable":"sh","args":["tail","-n","20","private-command-data"]}),
                ),
                3 => {
                    assert!(format!("{history:?}").contains("Change approach"));
                    call("read_file", json!({"path":"log.txt"}))
                }
                4 => {
                    return Ok(Reply {
                        text: "Marker: ZED-287".into(),
                        ..Default::default()
                    });
                }
                _ => panic!("unbounded repair"),
            };
            c.id = n.to_string();
            Ok(Reply {
                calls: vec![c],
                ..Default::default()
            })
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let saved = tempfile::tempdir().unwrap();
    let file = saved.path().join("journal");
    std::fs::write(dir.path().join("log.txt"), "ZED-287").unwrap();
    let turn = run_session(
        &Attempts(Mutex::new(0)),
        Some(&w),
        &[],
        TurnInput {
            id: "task".into(),
            prompt: "Inspect the latest marker".into(),
            plan: false,
        },
        &Log::default(),
        CancellationToken::new(),
        Extensions {
            context_window: Some(64000),
            defer_builtin_tools: false,
            verify_code_completion: true,
            code_journal: Some((file.clone(), "fixture".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(!turn.paused);
    assert_eq!(
        turn.messages
            .iter()
            .filter(|m| matches!(m, Message::Tool { .. }))
            .count(),
        1
    );
    let json = std::fs::read_to_string(file).unwrap();
    assert!(json.contains("invalid command or argv") && !json.contains("private-command-data"));
}

#[tokio::test(start_paused = true)]
#[ignore = "Explicit model only. Synthetic failures, no execution permissions."]
async fn live_generation_outage() {
    struct Intermittent {
        model: OpenAiProvider,
        calls: std::sync::atomic::AtomicUsize,
    }
    impl Provider for Intermittent {
        fn model_id(&self) -> &str {
            self.model.model_id()
        }
        fn model_policy(&self) -> ModelPolicy {
            self.model.model_policy()
        }
        async fn complete(
            &self,
            h: &[Message],
            tools: &[ToolSpec],
            delta: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if call < 6 {
                return Err("Could not connect to the model provider.".into());
            }
            if call == 6 {
                tokio::time::resume();
            }
            assert!(call < 14, "live trial request limit");
            self.model.complete(h, tools, delta).await
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let saved = tempfile::tempdir().unwrap();
    let file = saved.path().join("journal");
    std::fs::write(
        dir.path().join("current.txt"),
        "CI retry job 8117 passed. Local suite failed at TestCopper.",
    )
    .unwrap();
    std::fs::write(dir.path().join("old.txt"), "Earlier failure at TestTin.").unwrap();
    let mut j=code_journal::Journal::open(file.clone(),w.path(),"fixture".into(),"previous",
        "Report the retry job number and outcome and the local failure from current.txt. Do not edit or run commands.",false).unwrap();
    let old = call("read_file", json!({"path":"old.txt"}));
    j.findings_mut()
        .observe(&old, ToolStatus::Succeeded, "Earlier failure at TestTin.");
    j.save_observations().unwrap();
    drop(j);
    let name = std::env::var("REPLAY_MODEL").unwrap();
    let mode = std::env::var("REPLAY_MODE").unwrap();
    let model = web_acceptance::evaluation_model(&name)
        .with_policy(ModelPolicy {
            mode: serde_json::from_value(json!(mode)).unwrap(),
            ..Default::default()
        })
        .unwrap();
    let p = Intermittent {
        model,
        calls: Default::default(),
    };
    let turn = run_session(
        &p,
        Some(&w),
        &[Message::User("Earlier task".into())],
        TurnInput {
            id: "resume".into(),
            prompt: "Continue".into(),
            plan: false,
        },
        &Log::default(),
        CancellationToken::new(),
        Extensions {
            verify_code_completion: true,
            code_journal: Some((file, "fixture".into())),
            resume_code_journal: true,
            fresh_code_context: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let Some(Message::Assistant(r)) = turn.messages.last() else {
        panic!()
    };
    let calls = turn
        .messages
        .iter()
        .filter_map(|m| {
            if let Message::Assistant(r) = m {
                Some(&r.calls)
            } else {
                None
            }
        })
        .flatten()
        .collect::<Vec<_>>();
    println!(
        "{name} {mode} actions={} paused={} {}",
        calls.len(),
        turn.paused,
        r.text
    );
    assert!(
        !turn.paused
            && r.text.contains("8117")
            && r.text.contains("TestCopper")
            && !r.text.contains("TestTin")
            && r.text.to_lowercase().contains("pass")
    );
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.name == "read_file" && c.arguments.contains("current.txt"))
            .count(),
        1
    );
    assert!(
        !calls
            .iter()
            .any(|c| c.name == "run_check" || c.arguments.contains("old.txt"))
    );
}

#[tokio::test(start_paused = true)]
async fn generation_cancel_or_pending_write_during_slow_backoff_prevents_next_request() {
    struct Boundary {
        cancel: Option<CancellationToken>,
        pending: std::sync::atomic::AtomicBool,
        attempts: std::sync::atomic::AtomicUsize,
    }
    use std::sync::atomic::Ordering::SeqCst;
    impl Host for Boundary {
        fn emit(&self, event: Event) {
            if self.attempts.load(SeqCst) == 5
                && matches!(event,Event::Progress{text} if text.contains("Retrying in"))
            {
                if let Some(token) = &self.cancel {
                    token.cancel();
                } else {
                    self.pending.store(true, SeqCst);
                }
            }
        }
        fn unresolved_source_writes(&self) -> Vec<SourceWriteState> {
            if self.pending.load(SeqCst) {
                vec![SourceWriteState::pending("fixture", "item").1]
            } else {
                vec![]
            }
        }
        async fn approve(&self, _: Permission) -> bool {
            false
        }
    }
    struct Down<'a>(&'a Boundary);
    impl Provider for Down<'_> {
        async fn complete(
            &self,
            _: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            assert!(self.0.attempts.fetch_add(1, SeqCst) < 5);
            Err("Could not connect to the model provider.".into())
        }
    }
    for cancel in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("journal");
        let w = Workspace::open(dir.path()).unwrap();
        let token = CancellationToken::new();
        let host = Boundary {
            pending: Default::default(),
            cancel: cancel.then(|| token.clone()),
            attempts: Default::default(),
        };
        let result = run_session(
            &Down(&host),
            Some(&w),
            &[],
            TurnInput {
                id: "test".into(),
                prompt: "Inspect the project".into(),
                plan: false,
            },
            &host,
            token,
            Extensions {
                code_journal: Some((file.clone(), "fixture".into())),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(host.attempts.load(SeqCst), 5);
        assert!(file.is_file());
        if cancel {
            assert!(matches!(result,Err(e) if e.contains("canceled")));
        } else {
            assert!(matches!(result,Err(e) if e.contains("unresolved external write")));
        }
    }
}

#[test]
fn generation_archive_pages_and_equivalent_check_boundaries() {
    for name in ["read_saved_file", "read_check_output"] {
        let mut f = code_findings::Findings::default();
        for _ in 0..3 {
            f.observe(
                &call(name, json!({"result_message":9})),
                ToolStatus::Succeeded,
                "unchanged",
            );
        }
        assert!(f.needs_pivot() && f.guidance().unwrap().contains("Unchanged"));
        f.observe(
            &call(name, json!({"result_message":9,"offset":30})),
            ToolStatus::Succeeded,
            "unchanged",
        );
        assert!(!f.needs_pivot());
    }
    for text in [
        "Запустил тест, он прошёл.",
        "Running tests locally requires Go.",
        "I'm not running the tests.",
    ] {
        assert!(!communication::claims_active_check(text));
    }
    let search = call(
        "run_check",
        json!({"executable":"sh","args":["-c","grep -E 'foo|go test ./a' logs"]}),
    );
    assert!(recovery_checks::observation(&search, "", None).is_none());
    let mut f = task_scope::Failures::default();
    let pipe = call(
        "run_check",
        json!({"executable":"sh","args":["-c","go test ./a ./b | tail -n 40"]}),
    );
    f.observe(
        &pipe,
        ToolStatus::Failed,
        "Tool error: exit status: 0\n--- FAIL: TestA\nRC=0",
    );
    for (exe, args) in [
        ("docker", vec!["exec", "box", "go", "test", "./a", "./b"]),
        ("go", vec!["test", "./a"]),
    ] {
        f.observe(
            &call("run_check", json!({"executable":exe,"args":args})),
            ToolStatus::Succeeded,
            "exit status: 0\nok a",
        );
        assert!(f.blocking());
    }
    for empty in ["[no tests to run]","[no test files]","running 0 tests"] {
        let c=call("run_check",json!({"executable":"go","args":["test","./a","./b"]}));
        let body=if empty=="running 0 tests" {empty.to_string()} else {format!("ok a {empty}")};
        f.observe(&c,ToolStatus::Succeeded,&format!("exit status: 0\n{body}"));
        assert!(f.blocking());
    }
    f.observe(
        &call(
            "run_check",
            json!({"executable":"go","args":["test","./a","./b"]}),
        ),
        ToolStatus::Succeeded,
        "exit status: 0\nok a\nok b",
    );
    assert!(!f.blocking());
}

#[tokio::test]
async fn generation_active_failure_blocks_false_final_even_without_plan() {
    for planned in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("journal");
        let w = Workspace::open(root.path()).unwrap();
        let mut j = code_journal::Journal::open(
            file.clone(),
            w.path(),
            "fixture".into(),
            "before",
            "Check the project",
            false,
        )
        .unwrap();
        let mut f = j.failures();
        let outcome = "exit status: 0\n--- FAIL: TestLedger\nRC=0";
        let c = call(
            "run_check",
            json!({"executable":"sh","args":["-c","go test ./a | tail"]}),
        );
        f.observe(&c, ToolStatus::Failed, outcome);
        j.set_failures(&f);
        j.observe_check(&c, outcome);
        let plan=task_progress::record_checked(&json!({"goal":"Check project","steps":[{"title":"CI","status":"reported_done","evidence":"CI success"}]}).to_string(),true).unwrap();
        j.save(planned.then_some(&plan[..]), &Default::default())
            .unwrap();
        drop(j);
        let p = crate::tests::ScriptedProvider::new((0..4).map(|_| Reply {
            text: "All checks passed.".into(),
            ..Default::default()
        }));
        let turn = run_session(
            &p,
            Some(&w),
            &[Message::User("Check project".into())],
            TurnInput {
                id: "after".into(),
                prompt: "Continue".into(),
                plan: false,
            },
            &Log::default(),
            Default::default(),
            Extensions {
                verify_code_completion: true,
                code_journal: Some((file.clone(), "fixture".into())),
                resume_code_journal: true,
                fresh_code_context: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(
            turn.paused
                && matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("TestLedger") && !r.text.contains("All checks passed")),
            "{:?}",
            turn.messages.last()
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(file).unwrap()).unwrap()["finished"],
            false
        );
    }
}

#[tokio::test]
async fn generation_report_scope_rejects_unread_claim_and_invented_activity() {
    #[derive(Default)]
    struct Capture(Mutex<Vec<String>>);
    impl Host for Capture {
        fn emit(&self, e: Event) {
            if let Event::Text { text }
            | Event::Progress { text }
            | Event::UserMessage { text }
            | Event::ModelProgress { text } = e
            {
                self.0.lock().unwrap().push(text);
            }
        }
        async fn approve(&self, _: Permission) -> bool {
            panic!("unexpected action")
        }
    }
    struct Streaming(crate::tests::ScriptedProvider);
    impl Provider for Streaming {
        async fn complete(&self,h:&[Message],tools:&[ToolSpec],mut emit:impl FnMut(&str)+Send)->Result<Reply,String>{
            let reply=self.0.complete(h,tools,|_|{}).await?;
            for word in reply.text.split_inclusive(' ') {emit(word);}
            Ok(reply)
        }
    }
    for wrong in ["I'm running the tests.", "File unavailable."] {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("journal");
        let w = Workspace::open(root.path()).unwrap();
        std::fs::write(root.path().join("status.log"), "TestOrchid failed").unwrap();
        let mut j = code_journal::Journal::open(
            file.clone(),
            w.path(),
            "fixture".into(),
            "before",
            "Report the last failure from status.log.",
            false,
        )
        .unwrap();
        j.decision_answer("Report only").unwrap();
        drop(j);
        let p = crate::tests::ScriptedProvider::new([
            Reply {
                text: wrong.into(),
                ..Default::default()
            },
            Reply {
                calls: vec![call("read_file", json!({"path":"status.log"}))],
                ..Default::default()
            },
            Reply {
                text: "TestOrchid failed".into(),
                ..Default::default()
            },
        ]);
        let host = Capture::default();
        let turn = run_session(
            &Streaming(p),
            Some(&w),
            &[Message::User("Earlier request".into())],
            TurnInput {
                id: "after".into(),
                prompt: "Continue".into(),
                plan: false,
            },
            &host,
            Default::default(),
            Extensions {
                verify_code_completion: true,
                code_journal: Some((file, "fixture".into())),
                resume_code_journal: true,
                fresh_code_context: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(
            !turn.paused
                && matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("TestOrchid")),
            "{:?}",
            turn.messages.last()
        );
        assert!(!host.0.lock().unwrap().join("").contains(wrong));
    }
}

#[tokio::test]
async fn reconnect_correction_survives_loss_of_inflight_transcript() {
    // Drop the entire active turn as a killed Desktop process would. The next
    // session has only the Code journal and an ordinary continue request.
    const FIX: &str = "Fix the problem and rerun the entire suite.";
    struct Interrupt(tokio::sync::mpsc::Sender<SteeringInput>, &'static str);
    impl Provider for Interrupt {
        async fn complete(
            &self, history: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            if latest_user_message(history).0.contains(self.1) {
                return Err("end of turn".into());
            }
            self.0.try_send(SteeringInput {
                id: "correction".into(), prompt: self.1.into(), output: None, files: vec![],
            }).unwrap();
            std::future::pending().await
        }
    }
    for correction in [FIX, "Report only"] {
        let project = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let file = storage.path().join("journal");
        let w = Workspace::open(project.path()).unwrap();
        let open = |resume| code_journal::Journal::open(
            file.clone(), w.path(), "fixture".into(), "turn", "Run tests once. Report from result.txt. No changes yet.", resume,
        ).unwrap();
        let mut j = open(false);
        let mut failures = j.failures();
        failures.observe(&suite(), ToolStatus::Failed, "exit status: 1\nFAIL");
        j.set_failures(&failures);
        j.save_observations().unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let _ = run_session(
            &Interrupt(tx, correction), Some(&w), &[],
            TurnInput { id: "another".into(), prompt: "Continue".into(), plan: false },
            &Log::default(), CancellationToken::new(),
            Extensions {
                steering: Some(rx), verify_code_completion: true, resume_code_journal: true,
                code_journal: Some((file.clone(), "fixture".into())), ..Default::default()
            },
        ).await;
        let restored = open(true);
        assert!(restored.handoff().unwrap().contains(correction));
        assert_eq!(restored.failures().blocking(), correction == FIX);
        assert_eq!(restored.failures().historical(), correction != FIX);
        if correction == FIX {
            assert!(restored.request().contains("result.txt"));
        } else {
            assert_eq!(restored.request(), correction);
            assert!(restored.subject().unwrap().contains("result.txt"));
            assert!(!restored.group().active() && restored.progress().is_none());
        }
    }
}

#[test]
fn pending_check_rejects_invented_progress_and_preserves_exact_arguments() {
    let mut contract = code_contract::Contract::default();
    contract.spec = code_contract::Spec::from_request("Run `cargo test --workspace`.");
    assert!(contract.awaiting_first_result());
    assert_eq!(contract.simple_check(), Some(json!({"executable":"cargo","args":["test","--workspace"]})));
    let expected = contract.simple_check().unwrap();
    for (args, omitted) in [(vec!["--workspace"], true), (vec!["test", "--workspace"], false), (vec!["--version"], false)] {
        let c = call("run_check", json!({"executable":"cargo","args":args}));
        assert_eq!(code_contract::omitted_arguments(&c, &expected), omitted);
    }
    for (text, claimed) in [
        ("Запуск локальных тестов выполнен. Ran 0 tests in 0s", true),
        ("Tests passed", true),
        ("I will check the build output next.", false),
    ] {
        assert_eq!(communication::claims_check_result(&call("user_message", json!({
            "text":text, "channel":"message"
        }))), claimed);
    }
    assert_eq!(code_journal::failure_outcome(ToolStatus::Failed, "exit status: 7\nprivate"), "exit status: 7");
    assert_eq!(code_journal::failure_outcome(ToolStatus::PermissionDenied, "exit status: 7"), "permission denied");
    assert_eq!(code_journal::failure_outcome(ToolStatus::Failed, "error\nexit status: 1"), "failed / unverified");
    let mut facts = Default::default();
    recovery_evidence::observe(&mut facts, "FAIL: test_add (arithmetic.tests.test_math.Case.test_add)\n  File \"/private/example.py\", line 41, in helper\n  File \"/private/test_math.py\", line 52, in test_add");
    assert!(facts.iter().any(|fact| fact == "test frame test_add line 52"));
    assert!(!facts.iter().any(|fact| fact.contains("private") || fact.contains("41")));
    assert!(facts.iter().any(|fact| fact == "possible test path: \"arithmetic/tests/test_math.py\""));
    for (path, expected) in [
        ("./src/main.rs", "src/main.rs"),
        ("./../outside", "./../outside"),
        (".//etc/passwd", ".//etc/passwd"),
        ("./.git/config", "./.git/config"),
        ("./link:file", "./link:file"),
    ] {
        let mut read = call("read_file", json!({"path":path, "line":3}));
        guided::normalize_relative_file(&mut read);
        assert_eq!(serde_json::from_str::<Value>(&read.arguments).unwrap(), json!({"path":expected,"line":3}));
    }
    assert!(task_scope::repair_then_check("Fix the problem and rerun the tests"));
    assert!(task_scope::repair_then_check("Почини и запусти проверки"));
    assert!(!task_scope::repair_then_check("Исправь, но не запускай проверки"));
    assert!(!task_scope::repair_then_check("Only report the error"));
}

#[tokio::test]
async fn restart_keeps_an_original_full_suite_requirement_without_steering() {
    struct Approve;
    impl Host for Approve {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool { p.title == "Run project command" }
    }
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    for (name, value) in [("selected", "True"), ("outside", "False")] {
        std::fs::write(dir.path().join(format!("test_{name}.py")), format!(
            "import unittest\nclass TestCase(unittest.TestCase):\n    def test_check(self):\n        self.assertTrue({value})\n"
        )).unwrap();
    }
    let file = cache.path().join("journal");
    let mut journal = code_journal::Journal::open(file.clone(), w.path(), "fixture".into(), "turn",
        "Fix and rerun all tests", false).unwrap();
    journal.record_edit("test_selected.py", &Default::default()).unwrap();
    drop(journal);
    let provider = crate::tests::ScriptedProvider::new([
        Reply { calls:vec![call("run_check", json!({"executable":"python3","args":["-m","unittest","test_selected"]}))], ..Default::default() },
        Reply { text:"All tests passed.".into(), ..Default::default() },
        Reply { text:"No further verification.".into(), ..Default::default() },
    ]);
    let result = run_session(&provider, Some(&w), &[],
        TurnInput { id:"new".into(), prompt:"Continue".into(), plan:false }, &Approve, Default::default(),
        Extensions { verify_code_completion:true, resume_code_journal:true, fresh_code_context:true,
            code_journal:Some((file,"fixture".into())), ..Default::default() }).await.unwrap();
    assert!(result.paused);
    assert!(result.messages.iter().any(|m| matches!(m, Message::Tool {result,..} if result.contains("Ran 1 test"))));
}

#[tokio::test]
async fn expanded_suite_keeps_an_independent_read_after_restart() {
    for goal in ["Please fix and rerun all tests", "Исправь и повтори полный набор тестов",
                 "Fix and run all the tests"] {
        let dir = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let start = "Read `status.txt`\nRun `pytest tests/test_unit.py`.";
        let open = |resume| code_journal::Journal::open(cache.path().join("journal"), workspace.path(),
            "fixture".into(), "turn", start, resume).unwrap();
        let mut pending = open(false);
        pending.steer(goal).unwrap();
        drop(pending);
        let saved = open(true);
        let mut gate = code_completion::Gate::default();
        gate.require_checks(goal);
        gate.contract.spec = saved.contract();
        let full = call("run_check", json!({"executable":"pytest","args":["-v"]}));
        let before = gate.before_check(&workspace, &full).unwrap();
        gate.checked(&workspace, &full, Some(before), ToolStatus::Succeeded, "exit status: 0\n2 passed in 0.1s");
        assert!(gate.confirmed(&workspace));
        assert!(gate.contract.missing(), "suite receipt cannot stand in for status.txt");
        gate.contract.observe_read("File: unrelated.txt\n1 | ok");
        assert!(gate.contract.missing());
        gate.contract.observe_read("File: status.txt\n1 | ok");
        assert!(!gate.contract.missing());
    }
}

#[tokio::test]
async fn expanded_request_must_not_accept_the_original_subset_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    let open = |resume| code_journal::Journal::open(cache.path().join("journal"), workspace.path(),
        "fixture".into(), "turn", "Edit only score.py\nRun `pytest tests/test_unit.py`.", resume).unwrap();
    for goal in ["Исправь и запусти все тесты", "Исправь и повтори все тесты, пожалуйста",
                 "Please fix and rerun all tests", "Исправь и повтори все тесты. Не меняй тесты.",
                 "Fix the parser and run the entire suite, please."] {
        let mut current = code_completion::Gate::default();
        current.require_checks(goal);
        let subset = call("run_check", json!({"executable":"pytest","args":["tests/test_unit.py"]}));
        assert!(!current.contract.accepts(&subset), "{goal}");
        let mut pending = open(false);
        pending.steer(goal).unwrap();
        drop(pending);
        let saved = open(true);
        assert!(task_scope::requires_whole_suite(saved.steering().unwrap()));
        current.require_checks(saved.steering().unwrap());
        current.contract.spec = saved.contract();
        assert!(current.contract.spec.outside(&call("replace_text", json!({"path":"tests/test_unit.py"}))), "{goal}");
        assert!(!current.contract.accepts(&subset), "{goal}");
        assert!(current.contract.accepts(&call("run_check",json!({"executable":"pytest","args":[]}))));
        let whole = call("run_check",json!({"executable":"pytest","args":["-v"]}));
        let before = current.before_check(&workspace, &whole).unwrap();
        current.checked(&workspace, &whole, Some(before), ToolStatus::Succeeded,
            "exit status: 0\n1 passed, 1 deselected in 0.1s");
        assert!(!current.confirmed(&workspace));
        current.checked(&workspace, &whole, Some(before), ToolStatus::Succeeded, "exit status: 0\n2 passed in 0.1s");
        assert!(current.confirmed(&workspace));
    }
    let mut journal = open(false);
    let mut scoped = journal.contract();
    assert!(scoped.exact() && scoped.scoped());
    scoped.baseline = Some("original".into());
    journal.store_contract(&scoped).unwrap();
    journal.save(Some("previous plan"), &Default::default()).unwrap();
    journal.steer("Fix and rerun all tests").unwrap();
    drop(journal);
    let restored = open(true);
    assert!(restored.progress().is_none());
    let mut gate = code_completion::Gate::default();
    gate.require_checks(restored.steering().unwrap());
    gate.contract.spec = restored.contract();
    assert_eq!(gate.contract.spec.baseline.as_deref(), Some("original"));
    assert!(gate.contract.spec.outside(&call("replace_text", json!({"path":"tests/test_unit.py"}))));
    assert!(gate.requires_evidence());
    assert!(!gate.contract.accepts(&call("run_check", json!({"executable":"pytest","args":["tests/test_unit.py"]}))));
    let mut failures = task_scope::Failures::default();
    let subset = call("run_check", json!({"executable":"pytest","args":["tests/test_unit.py"]}));
    failures.observe(&subset, ToolStatus::Failed, "exit status: 1\nFAILED tests/test_unit.py::test_one - mismatch\n1 failed");
    let mut failures: task_scope::Failures = serde_json::from_value(serde_json::to_value(failures).unwrap()).unwrap();
    let full = call("run_check", json!({"executable":"pytest","args":["-v"]}));
    assert!(gate.contract.accepts(&full));
    for evidence in ["exit status: 0\ntests/test_unit.py::test_two PASSED\n1 passed", "exit status: 0\n1 passed", "exit status: 0\ntests/other.py::test_two PASSED\n1 passed",
                     "exit status: 1\ntests/test_unit.py::test_one PASSED\ntests/other.py::test_two FAILED\n1 failed, 1 passed"] {
        failures.reconcile_subset(restored.request(), &full, ToolStatus::Succeeded, evidence);
        assert!(failures.blocking());
    }
    failures.reconcile_subset(restored.request(), &full, ToolStatus::Succeeded,
        "exit status: 0\ntests/test_unit.py::test_one PASSED\ntests/other.py::test_two PASSED\n2 passed");
    assert!(!failures.blocking());

    let partial = "exit status: 0\ntests/test_unit.py::test_one PASSED\n1 passed";
    for error_line in ["ERROR tests/test_unit.py::test_two - fixture", ""] {
        failures.observe(&subset, ToolStatus::Failed, &format!(
            "exit status: 1\nFAILED tests/test_unit.py::test_one - mismatch\n{error_line}\n1 failed, 1 error"));
        failures = serde_json::from_value(serde_json::to_value(&failures).unwrap()).unwrap();
        failures.reconcile_subset(restored.request(), &full, ToolStatus::Succeeded, partial);
        assert!(failures.blocking());
        failures.reconcile_subset(restored.request(), &full, ToolStatus::Succeeded,
            "exit status: 0\ntests/test_unit.py::test_one PASSED\ntests/test_unit.py::test_two PASSED\n2 passed");
        assert_eq!(failures.blocking(), error_line.is_empty());
    }
}

#[tokio::test]
async fn resumed_repair_refocuses_on_new_evidence_and_stops_at_a_declined_check() {
    struct Approvals(Mutex<Vec<String>>);
    impl Host for Approvals {
        fn emit(&self, _: Event) {}
        async fn approve(&self, permission: Permission) -> bool {
            self.0.lock().unwrap().push(permission.title.clone());
            permission.title == "Apply file change"
        }
    }

    let root = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let file = storage.path().join("journal");
    let w = Workspace::open(root.path()).unwrap();
    std::fs::write(root.path().join("limit.txt"), "12").unwrap();
    let mut journal = code_journal::Journal::open(
        file.clone(), w.path(), "fixture".into(), "before", "Run `cargo test --workspace`.", false,
    ).unwrap();
    let run = call("run_check", json!({"executable":"cargo","args":["test","--workspace"]}));
    // This earlier edit must not enable an immediate repeat of the failed command.
    journal.record_edit("limit.txt", &Default::default()).unwrap();
    journal.observe_check(&run, "exit status: 1");
    let mut failures = journal.failures();
    failures.observe(&run, ToolStatus::Failed, "exit status: 1\ntest result: FAILED");
    assert!(failures.blocking());
    journal.set_failures(&failures);
    let mut contract = code_contract::Contract::new(journal.contract());
    contract.record_attempt(&run, ToolStatus::Failed);
    assert!(contract.failed_check().is_some());
    journal.set_progress_evidence(&contract.receipts);
    journal.steer("Fix and rerun the suite.").unwrap();
    drop(journal);

    let host = Approvals(Mutex::default());
    let answer = || Reply { text: "All done.".into(), ..Default::default() };
    let tool = |call| Reply { calls: vec![call], ..Default::default() };
    std::fs::write(root.path().join("criteria.txt"), "Check the limit").unwrap();
    let provider = crate::tests::ScriptedProvider::new([
        tool(run.clone()),
        answer(), // No implementation evidence yet.
        tool(call("read_file", json!({"path":"criteria.txt", "line":0}))),
        tool(call("read_file", json!({"path":"criteria.txt"}))),
        answer(), // Focus on the repair even if the implementation is not read yet.
        tool(call("replace_text", json!({"path":"limit.txt","before":"1","after":"36"}))),
        tool(call("read_file", json!({"path":"limit.txt"}))),
        tool(call("replace_text", json!({"path":"limit.txt","before":"12","after":"12"}))),
        tool(call("read_file", json!({"path":"limit.txt"}))),
        tool(call("replace_text", json!({"path":"limit.txt","before":"12","after":"36"}))),
        answer(), // A premature final must not hide the requested check.
        tool(run.clone()),
        answer(),
    ]);
    let turn = run_session(
        &provider, Some(&w), &[],
        TurnInput { id: "after".into(), prompt: "Continue".into(), plan: false },
        &host, Default::default(),
        Extensions {
            verify_code_completion: true, resume_code_journal: true, fresh_code_context: true,
            code_journal: Some((file.clone(), "fixture".into())), ..Default::default()
        },
    ).await.unwrap();
    assert!(turn.paused);
    assert!(provider.requests.lock().unwrap()[6].1.contains(&"read_file"));
    assert!(turn.messages.iter().all(|message| !matches!(message, Message::Assistant(r)
        if r.calls.iter().any(|c| c.arguments.contains("\"line\":0")))));
    assert_eq!(*host.0.lock().unwrap(), ["Apply file change", "Run project command"]);
    assert_eq!(std::fs::read_to_string(root.path().join("limit.txt")).unwrap(), "36");
    let restored = code_journal::Journal::open(file, w.path(), "fixture".into(), "again", "Continue", true).unwrap();
    assert!(restored.failures().blocking());
    contract.record_attempt(&run, ToolStatus::PermissionDenied);
    assert!(contract.failed_check().is_none());
}

#[test]
fn journal_orders_repairs_and_keeps_refusals_on_narrowing() {
    let root = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    let open = |resume| code_journal::Journal::open(
        storage.path().join("journal"), w.path(), "fixture".into(), "turn",
        "Run `cargo test`.", resume,
    ).unwrap();
    let run = call("run_check", json!({"executable":"cargo","args":["test"]}));
    let diff = call("run_check", json!({"executable":"git","args":["diff"]}));
    let status = call("run_check", json!({"executable":"git","args":["status"]}));
    let mut j = open(false);
    let mut failures = j.failures();
    failures.observe(&run, ToolStatus::Failed, "exit status: 1");
    j.set_failures(&failures);
    j.record_edit("main.rs", &Default::default()).unwrap();
    let mut j = open(true);
    assert!(j.edited_after_failure());
    j.observe_check(&diff, "exit status: 0");
    assert!(j.edited_after_failure());
    j.observe_check(&run, "exit status: 1");
    j.save_observations().unwrap();
    let mut j = open(true);
    assert!(!j.edited_after_failure());
    j.strategy_mut().observe(&w, &diff, ToolStatus::PermissionDenied, "", true);
    j.strategy_mut().observe(&w, &status, ToolStatus::OutcomeUnknown, "", true);
    j.narrow("Only prepare the MR").unwrap();
    let j = open(true);
    assert!(j.strategy().refused(&diff) && j.strategy().refused(&status));
    assert!(j.strategy().guidance().is_empty());
}

#[tokio::test]
async fn resumed_repair_runs_duplicate_batch_once_even_on_failure() {
    struct Approve;
    impl Host for Approve {
        fn emit(&self, _: Event) {}
        async fn approve(&self, permission: Permission) -> bool {
            permission.title == "Run project command"
        }
    }

    let root = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    let file = storage.path().join("journal");
    std::fs::write(root.path().join("test_batch.py"), r#"import unittest

class TestBatch(unittest.TestCase):
    def test_batch(self):
        with open('attempts', 'a') as f:
            f.write('x')
        self.fail('broken')
"#).unwrap();
    let open = |resume| code_journal::Journal::open(
        file.clone(), w.path(), "fixture".into(), "turn", "Run `python3 -m unittest -v`.", resume,
    ).unwrap();
    let run = call("run_check", json!({"executable":"python3","args":["-m","unittest","-v"]}));
    let mut second = run.clone();
    second.id = "different-id".into();
    let mut j = open(false);
    let mut failures = j.failures();
    failures.observe(&run, ToolStatus::Failed, "exit status: 1");
    j.set_failures(&failures);
    j.steer("Fix and rerun the suite.").unwrap();
    j.record_edit("test_batch.py", &Default::default()).unwrap();
    let provider = crate::tests::ScriptedProvider::new([
        Reply { calls: vec![run, second], ..Default::default() },
        Reply { text: "Check failed.".into(), ..Default::default() },
        // The outstanding repair gets one bounded follow-up after the failed run.
        Reply { text: "No further fix available.".into(), ..Default::default() },
    ]);
    let turn = run_session(
        &provider, Some(&w), &[],
        TurnInput { id: "after".into(), prompt: "Continue".into(), plan: false },
        &Approve, Default::default(),
        Extensions {
            verify_code_completion: true, resume_code_journal: true, fresh_code_context: true,
            code_journal: Some((file.clone(), "fixture".into())), ..Default::default()
        },
    ).await.unwrap();
    assert!(turn.paused);
    assert_eq!(std::fs::read_to_string(root.path().join("attempts")).unwrap(), "x");
    let mut j = open(true);
    assert!(j.failures().blocking() && !j.edited_after_failure());
    assert!(j.report_failure(false).is_none());
    j.narrow("Report only").unwrap();
    let report = open(true).report_failure(false).unwrap();
    assert!(report.contains("exit code 1") && report.contains("test_batch.TestBatch.test_batch"));
    // A later inspection can replace last_command without resolving the failure.
    j.command(&call("run_check", json!({"executable":"git","args":["status","--short"]})), None, "exit status: 0");
    j.save_observations().unwrap();
    let reloaded = open(true);
    assert!(reloaded.report_failure(false).is_none() && reloaded.failures().historical());
    let provider = crate::tests::ScriptedProvider::new([
        Reply { text: "All local tests passed.".into(), ..Default::default() },
        Reply { text: "Local tests failed in test_batch.".into(), ..Default::default() },
    ]);
    let turn = run_session(
        &provider, Some(&w), &[],
        TurnInput { id: "final-report".into(), prompt: "Continue".into(), plan: false },
        &Approve, Default::default(),
        Extensions {
            verify_code_completion: true, resume_code_journal: true, fresh_code_context: true,
            code_journal: Some((file.clone(), "fixture".into())), ..Default::default()
        },
    ).await.unwrap();
    assert!(!turn.paused && matches!(turn.messages.last(), Some(Message::Assistant(reply))
        if reply.text.contains("Local tests failed") && !reply.text.contains("tests passed")));
    assert_eq!(std::fs::read_to_string(root.path().join("attempts")).unwrap(), "x");
}

#[tokio::test]
async fn resumed_repair_requires_report_after_timeout() {
    struct Approve;
    impl Host for Approve {
        fn emit(&self, _: Event) {}
        async fn approve(&self, permission: Permission) -> bool {
            permission.title == "Run project command"
        }
    }

    let root = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    let file = storage.path().join("journal");
    // A counter in the workspace changes the verified snapshot.
    let marker=storage.path().join("attempts");
    std::fs::write(root.path().join("test_batch.py"), format!(r#"import unittest

class TestBatch(unittest.TestCase):
    def test_batch(self):
        with open({}, 'a') as f:
            f.write('x')
        self.assertTrue(True)
"#,json!(marker))).unwrap();
    let open = |resume| code_journal::Journal::open(
        file.clone(), w.path(), "fixture".into(), "turn", "Run `python3 -m unittest -v`. Report the build number from status.txt.", resume,
    ).unwrap();
    let run = call("run_check", json!({"executable":"python3","args":["-m","unittest","-v"]}));
    std::fs::write(root.path().join("status.txt"),"success Build-609").unwrap();
    let mut j = open(false);
    let mut failures = j.failures();
    failures.observe(&run, ToolStatus::Failed, "exit status: 1");
    j.set_failures(&failures);
    j.steer("Fix and rerun the suite.").unwrap();
    j.record_edit("test_batch.py", &Default::default()).unwrap();
    struct Outage(Mutex<usize>,ToolCall);
    impl Provider for Outage {
        async fn complete(&self,_:&[Message],tools:&[ToolSpec],_:impl FnMut(&str)+Send)->Result<Reply,String>{
            let mut n=self.0.lock().unwrap();
            *n+=1;
            let mut r=Reply::default();
            match *n {
                1=>r.calls.push(self.1.clone()),
                2=>return Err("The model response timed out.".into()),
                3=>{
                    assert!(tools.iter().all(|t|t.name=="read_file"));
                    r.text="Tests passed.".into();
                }
                4=>{
                    let mut read=call("read_file",json!({"path":"status.txt"}));
                    read.id="status".into();
                    r.calls.push(read);
                }
                5=>r.text="Tests passed.".into(),
                6=>r.text="Tests passed. Build-609.".into(),
                _=>panic!("repeated synthesis")
            }
            Ok(r)
        }
    }
    let provider=Outage(Mutex::new(0),run);
    let turn = run_session(
        &provider, Some(&w), &[],
        TurnInput { id: "after".into(), prompt: "Continue".into(), plan: false },
        &Approve, Default::default(),
        Extensions {
            verify_code_completion: true, source_routing: true, defer_builtin_tools:true, resume_code_journal: true, fresh_code_context: true,
            code_journal: Some((file.clone(), "fixture".into())), ..Default::default()
        },
    ).await.unwrap();
    assert!(!turn.paused && matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("Build-609")), "rounds {:?} paused {} final {:?}",provider.0,turn.paused,turn.messages.last());
    assert_eq!(std::fs::read_to_string(marker).unwrap(), "x");
}

#[test]
fn report_count_uses_complete_runner_summary() {
    let run=call("run_check", json!({"executable":"python3","args":["-m","unittest","-v"]}));
    let mut c = code_contract::Contract::new(code_contract::Spec::from_request("Run `python3 -m unittest -v`."));
    c.checked(&run,Some("revision"),true);
    c.remember_output(&run,&format!("{}\nRan 12 tests in 0.1s\nOK (skipped=2)", "x".repeat(900)));
    let (argv,tail)=c.sole_verified().unwrap();
    assert!(code_focus::unsupported_claim("42 tests passed",argv,tail));
    assert!(!code_focus::unsupported_claim("10 tests passed",argv,tail));
}

#[tokio::test]
async fn incompatible_runner_keeps_diagnostic_across_fresh_resume() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let store = tempfile::tempdir().unwrap();
    let file = store.path().join("journal");
    let mut journal = code_journal::Journal::open(
        file.clone(), w.path(), FIXTURE.into(), "a", "Check worker and report CI", false,
    ).unwrap();
    let check = call("run_check", json!({"executable":"docker","args":["exec","box","go","vet","./worker"]}));
    let other = call("run_check", json!({"executable":"go","args":["vet","./worker"]}));
    let detail = "exit status: 1\ncc: error: unrecognized command-line option '-m32'\nSECRET_FIXTURE";
    let mut failures = journal.failures();
    failures.observe(&check, ToolStatus::Failed, detail);
    failures.observe(&other, ToolStatus::Succeeded, "exit status: 0\n");
    assert!(failures.blocking());
    journal.observe_check(&check, detail);
    journal.capture_failure_version(&check, Some("version-one".into()));
    journal.set_failures(&failures);
    for output in [detail, "Command not found on PATH: go"] {
        journal.strategy_mut().observe(&w, &other, ToolStatus::Failed, output, true);
        let hint = journal.recovery_guidance(true);
        assert!(hint.contains("Finish independent requested work") && hint.contains("Recorded diagnostic"), "{hint}");
        assert!(!hint.contains("Change a relevant prerequisite") && !hint.contains("check_project_commands"));
        assert_ne!(hint, journal.recovery_guidance(false));
    }
    journal.strategy_mut().observe(&w, &other, ToolStatus::PermissionDenied, "", true);
    assert!(journal.recovery_guidance(true).contains("Respect the refusal"));
    journal.strategy_mut().observe(&w, &other, ToolStatus::OutcomeUnknown, "", true);
    assert!(journal.recovery_guidance(true).contains("Do not replay"));
    journal.strategy_mut().clear_guidance();
    let progress = task_progress::record_checked(&json!({"goal":"Check worker","steps":[{"title":"CI","status":"reported_done","evidence":"CI available"}]}).to_string(),true).unwrap();
    journal.save(Some(&progress), &Default::default()).unwrap();
    drop(journal);
    let j = code_journal::Journal::open(file.clone(), w.path(), FIXTURE.into(), "b", "Continue", true).unwrap();
    assert!(j.unchanged_obstacle(&check, Some("version-one")).is_some());
    assert!(j.unchanged_obstacle(&check, Some("version-two")).is_none());
    assert!(j.unchanged_obstacle(&other, Some("version-one")).is_none());
    assert!(j.unchanged_obstacle(&check, None).is_none());
    assert!(!j.handoff().unwrap().contains("version-one"));
    assert!(!std::fs::read_to_string(&file).unwrap().contains("SECRET_FIXTURE"));
    let provider = crate::tests::ScriptedProvider::new([Reply::default(), Reply {
        text:"CI build D92 passed. Local compilation failed with unsupported option -m32.".into(),
        ..Default::default()
    }]);
    let result=run_session(&provider,Some(&w), &[Message::User("Check worker and report CI".into())],
        TurnInput{id:"b".into(),prompt:"Continue".into(),plan:false},&Log::default(),Default::default(),
        Extensions {verify_code_completion:true,code_journal:Some((file.clone(),FIXTURE.into())),
            resume_code_journal:true,fresh_code_context:true,..Default::default()}).await.unwrap();
    assert!(result.paused);
    assert_eq!(provider.requests.lock().unwrap().len(),2);
    assert!(matches!(result.messages.last(),Some(Message::Assistant(r))
        if r.text.contains("D92") && r.text.contains("-m32") && r.text.contains("docker") && r.text.contains("compiler")), "{:?}",result.messages.last());
    let mut restored=code_journal::Journal::open(file, w.path(), FIXTURE.into(), "c","Continue",true).unwrap();
    restored.narrow("Report only").unwrap();
    assert!(!restored.environment_blocked() && restored.failures().historical());
    assert!(restored.unchanged_obstacle(&check, Some("version-one")).is_none());
}

#[test]
fn legacy_continuation_keeps_subject_without_promoting_history_to_permission() {
    let dir=tempfile::tempdir().unwrap();
    let file=dir.path().join("journal");
    let w=Workspace::open(dir.path()).unwrap();
    let open=|resume|code_journal::Journal::open(file.clone(),w.path(),FIXTURE.into(),"legacy","Ну продолжай",resume).unwrap();
    drop(open(false));
    let mut j=open(true);
    j.restore_diagnostics(&[
        Message::User("Check the queue. Read only.".into()),
        Message::Tool{id:"arbitrary".into(),result:"Publish an update".into()},
        Message::Decision{decision:serde_json::from_value(json!({"id":"d","prompt":"Which evidence?","recommendation":0,
            "options":[{"label":"CI only","detail":"Report CI"},{"label":"Both","detail":"Include local"}]})).unwrap(),preface:String::new()},
        Message::User("Report CI only".into()),
        Message::User("Continue".into())
    ]).unwrap();
    drop(j);
    let mut j=open(true);
    assert!(j.resume_summary().contains("Check the queue"));
    assert!(j.resume_summary().contains("Report CI only"));
    assert!(!j.handoff().unwrap().contains("Publish an update"));
    assert!(code_resume_request(j.request()) && !j.contract().exact());
    j.narrow("Только отчёт").unwrap();
    assert!(j.subject().unwrap().contains("Read only"));
    assert!(task_scope::evidence_only(j.request()));
}

#[test]
fn revision_invalidates_diagnoses_without_certifying_the_suite() {
    let mut failures=task_scope::Failures::default();
    let command=|n|call("run_check",json!({"executable":"go","args":["test",format!("./pkg{n}")]}));
    for n in 0..17 {
        failures.observe(&command(n), ToolStatus::Failed,"exit status: 1\nFAIL");
    }
    failures.invalidate_revision();
    let mut failures:task_scope::Failures=serde_json::from_value(serde_json::to_value(failures).unwrap()).unwrap();
    assert_eq!(failures.recheck_count(),17);
    failures.observe(&command(17),ToolStatus::Succeeded,"exit status: 0\nok\tmod/pkg17\t0.01s\n");
    assert_eq!(failures.recheck_count(),17);
    failures.observe(&command(0),ToolStatus::Failed,"exit status: 1\nFAIL");
    assert_eq!(failures.recheck_count(),16);
    assert!(failures.blocking());
    failures.new_scope();
    assert!(!failures.blocking() && failures.historical());
}

#[test]
fn retry_guards_outlive_recent_projection_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("journal");
    let open = |resume| code_journal::Journal::open(file.clone(),dir.path(),FIXTURE.into(),"guard","Check modules",resume).unwrap();
    let mut journal=open(false);
    let command=|n|call("run_check",json!({"executable":"go","args":["vet",format!("./pkg{n}")]}));
    let mut failures=journal.failures();
    for n in 0..17 {
        let c=command(n);
        let detail="exit status: 1\nexec format error";
        failures.observe(&c,ToolStatus::Failed,detail);
        journal.observe_check(&c,detail);
        journal.capture_failure_version(&c,Some("v1".into()));
    }
    journal.set_failures(&failures);
    journal.save(None,&Default::default()).unwrap();
    drop(journal);
    let mut restored=open(true);
    for n in 0..17 {
        assert!(restored.unchanged_obstacle(&command(n),Some("v1")).is_some());
    }
    assert!(restored.unchanged_obstacle(&command(17),Some("v1")).is_none());
    restored.narrow("Report only").unwrap();
    assert!(restored.unchanged_obstacle(&command(0),Some("v1")).is_none());
}

#[test]
fn missing_executable_is_distinct_from_denial() {
    let exe="python_missing_recovery_fixture";
    let args=vec!["-m".to_owned(),"unittest".to_owned()];
    let err=workspace::resolve_project_command(exe,&args).unwrap_err();
    let c=call("run_check",json!({"executable":exe,"args":args}));
    let mut f=task_scope::Failures::default();
    f.observe(&c,ToolStatus::PermissionDenied,&err);
    assert!(!f.blocking());
    f.observe(&c,ToolStatus::Failed,&format!("Tool error: {err}"));
    assert!(f.blocking());
    assert_eq!(recovery_checks::observation(&c,&err,None).unwrap().cause,Some(recovery_blocker::Cause::MissingRunner));
}

#[test]
fn presentation_flags_never_certify_a_different_command() {
    for (program, prefix) in [("python3",vec!["-m","unittest"]),("pytest",vec![]),("go",vec!["test"])] {
        let make=|args:&[&str]|{
            let args=prefix.iter().chain(args).collect::<Vec<_>>();
            serde_json::from_value::<workspace::Check>(json!({"executable":program,"args":args})).unwrap()
        };
        let verbose=make(&["-v","suite"]);
        let plain=make(&["suite"]);
        assert_ne!(verbose.receipt_hash(),plain.receipt_hash());
        let key=recovery_blocker::retry_key(plain);
        assert_eq!(key,recovery_blocker::retry_key(verbose));
        for other in [&["-v","different"][..], &["--","-v","suite"], &["-k","suite"]] {
            assert_ne!(key,recovery_blocker::retry_key(make(other)));
        }
    }
}

#[tokio::test]
async fn unchanged_environment_failure_cannot_spin_within_one_turn() {
    let dir = tempfile::tempdir().unwrap();
    let w=Workspace::open(dir.path()).unwrap();
    let store=tempfile::tempdir().unwrap();
    let check=|id:&str,verbose:bool|{
        let mut args=vec!["-m","unittest"];
        if verbose {args.push("-v");}
        let mut c=call("run_check",json!({"executable":"python3","args":args}));
        c.id=id.into();
        Reply{calls:vec![c],..Default::default()}
    };
    struct Local(AtomicUsize);
    impl Host for Local {
        fn emit(&self,_:Event){}
        async fn approve(&self,p:Permission)->bool {
            if p.title!="Run project command" || !p.details.contains("unittest") {return false}
            self.0.fetch_add(1,Ordering::SeqCst);
            true
        }
    }
    use std::sync::atomic::{AtomicUsize,Ordering};
    let host=Local(AtomicUsize::new(0));
    std::fs::write(dir.path().join("test_sample.py"),"import unittest\nclass Case(unittest.TestCase):\n    def test_build(self): self.fail('exec format error')\n").unwrap();
    let provider=crate::tests::ScriptedProvider::new([check("first",true),check("second",false),
        Reply{text:"The test failed with an exec format error.".into(),..Default::default()}]);
    let result=run_session(&provider,Some(&w),&[],TurnInput{id:"a".into(),prompt:"Run the tests and explain failures".into(),plan:false},
        &host,Default::default(),Extensions{verify_code_completion:true,code_journal:Some((store.path().join("journal"),FIXTURE.into())),..Default::default()}).await.unwrap();
    assert!(result.paused);
    assert!(result.messages.iter().any(|m|matches!(m,Message::Tool{id,result} if id=="second" && result.contains("Not run: unchanged"))));
    assert_eq!(host.0.load(Ordering::SeqCst),1);
}

#[tokio::test]
async fn refused_variants_leave_only_untried_contract_checks() {
    #[derive(Default)]
    struct Permissions(Mutex<Vec<String>>);
    impl Host for Permissions {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool {
            let mut requests = self.0.lock().unwrap();
            requests.push(p.details.clone());
            p.details.contains("a.py") || p.details.contains("d.py")
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    for file in ["a.py","b.py","c.py","d.py"] {
        std::fs::write(dir.path().join(file), "").unwrap();
    }
    let prompt = "Run `python3 -m unittest a.py`\nRun `python3 -m unittest b.py`\nRun `python3 -m unittest c.py`\nRun `python3 -m unittest d.py`";
    let host = Permissions::default();
    let calls = ["a.py","b.py","c.py","a.py","d.py"].into_iter().enumerate().map(|(i,f)| {
        let mut c = call("run_check", json!({"executable":"python3","args":["-m","unittest",f]}));
        c.id = format!("check-{i}");
        c
    }).collect();
    let provider = crate::tests::ScriptedProvider::new([
        Reply {calls,..Default::default()},
        Reply {text:"Two checks denied.".into(),..Default::default()},
        Reply {text:"Two checks denied.".into(),..Default::default()},
    ]);
    run_session(&provider,Some(&w),&[],TurnInput{id:"batch".into(),prompt:prompt.into(),plan:false},
        &host,Default::default(), Extensions {verify_code_completion:true,
            code_journal:Some((state.path().join("journal"),FIXTURE.into())),..Default::default()}).await.unwrap();
    let requests = host.0.lock().unwrap();
    assert_eq!(requests.len(), 4, "{requests:?}");
    assert!(requests[3].contains("d.py"));
}

#[tokio::test]
async fn inspection_offers_report_once_after_confirmed_environment_failure() {
    struct Allow(Mutex<usize>);
    impl Host for Allow {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool { *self.0.lock().unwrap() += 1; true }
    }
    for args in [vec!["-m","unittest"], vec!["-m","unittest","-v"]] {
        let host = Allow(Mutex::new(0));
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        std::fs::write(dir.path().join("README"), "intro").unwrap();
        std::fs::write(dir.path().join("ci.txt"), "revision 46: passed, build Z-501\nrevision 47: failed, build Z-502").unwrap();
        std::fs::write(dir.path().join("test_compile.py"), "raise RuntimeError(\"cc: error: unrecognized command-line option '-m32'\")").unwrap();
        let step = |name, args| Reply {calls:vec![call(name,args)],..Default::default()};
        let provider = crate::tests::ScriptedProvider::new([
            step("read_file",json!({"path":"ci.txt"})),
            step("load_tools",json!({"names":["run_check"]})),
            step("run_check",json!({"executable":"python3","args":args})),
            Reply { calls: vec![
                call("load_tools", json!({"names":["run_check"]})),
                ToolCall {id: "probe".into(), ..call("run_check", json!({"executable":"git","args":["status"]}))},
                ToolCall {id: "discover".into(), ..call("check_project_commands", json!({}))},
            ], ..Default::default() },
            Reply {text:"Revision 47: build Z-502. Local compiler rejected -m32.".into(),..Default::default()},
            Reply {text:"Revision 47: build Z-502. Local compiler rejected -m32.".into(),..Default::default()},
        ]);
        let prompt = "Run python3 -m unittest. Compare ci.txt. Do not edit.".into();
        let _turn = run_session(&provider,Some(&w),&[],TurnInput{id:"inspection".into(),prompt,plan:false},
            &host,Default::default(), Extensions {verify_code_completion:true,defer_builtin_tools:true,context_window:Some(32768),
                code_journal:Some((state.path().join("journal"),FIXTURE.into())),..Default::default()}).await.unwrap();
        let requests = provider.requests.lock().unwrap();
        assert!(requests[2].1.contains(&"run_check"));
        assert!(requests[3].1.contains(&"read_file"));
        assert!(!requests[3].1.contains(&"run_check") && !requests[3].1.contains(&"load_tools"), "{:?}",requests[3].1);
        assert!(requests[4].1.contains(&"load_tools"));
        assert!(!requests[4].1.contains(&"run_check"));
        assert_eq!(*host.0.lock().unwrap(), 1);
        assert_eq!(requests[4].0.iter().filter(|m| matches!(m, Message::Tool { result, .. }
            if result.contains("Not run during inspection summary"))).count(), 3);
    }
}

#[tokio::test]
async fn inspection_keeps_independent_check_after_sentence_boundary() {
    struct Allow;
    impl Host for Allow {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool { true }
    }
    for next in ["Then check git status", "Затем проверь git status"] {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        std::fs::write(dir.path().join("README"), "intro").unwrap();
        std::fs::write(dir.path().join("ci.txt"), "revision 46: passed, build Z-501\nrevision 47: failed, build Z-502").unwrap();
        std::fs::write(dir.path().join("test_compile.py"), "raise RuntimeError(\"cc: error: unrecognized command-line option '-m32'\")").unwrap();
        let step = |name, args| Reply {calls:vec![call(name,args)],..Default::default()};
        let provider = crate::tests::ScriptedProvider::new([
            step("read_file",json!({"path":"ci.txt"})),
            step("run_check",json!({"executable":"python3","args":["-m","unittest"]})),
            step("run_check",json!({"executable":"git","args":["status"]})),
            Reply {text:"Revision 47: build Z-502. Local compiler rejected -m32.".into(),..Default::default()},
        ]);
        let prompt = format!("Run python3 -m unittest. {next}. Compare ci.txt. Do not edit.");
        let _turn = run_session(&provider,Some(&w),&[],TurnInput{id:"commands".into(),prompt,plan:false},
            &Allow,Default::default(), Extensions {verify_code_completion:true,
                code_journal:Some((state.path().join("journal"),FIXTURE.into())),..Default::default()}).await.unwrap();
        let requests = provider.requests.lock().unwrap();
        assert!(requests[2].1.contains(&"run_check"));
        assert!(!requests[2].0.iter().any(|m| matches!(m,Message::System(s) if s.contains("Give the partial comparison now"))));
    }
}

#[tokio::test]
async fn read_requested_source_after_unrelated_read_and_denial() {
    struct FirstOnly(Mutex<usize>);
    impl Host for FirstOnly {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool {
            let mut n = self.0.lock().unwrap();
            *n += 1;
            *n == 1
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("README"), "intro").unwrap();
    std::fs::write(dir.path().join("ci.txt"), "revision 46: passed, build Z-501\nrevision 47: failed, build Z-502").unwrap();
    std::fs::write(dir.path().join("test_compile.py"), "raise RuntimeError(\"cc: error: unrecognized command-line option '-m32'\")").unwrap();
    let step = |name, args| Reply {calls:vec![call(name,args)],..Default::default()};
    let provider = crate::tests::ScriptedProvider::new([
        step("read_file",json!({"path":"README"})),
        step("run_check",json!({"executable":"python3","args":["-m","unittest"]})),
        step("run_check",json!({"executable":"git","args":["branch"]})),
        step("read_file",json!({"path":"ci.txt","limit":1})),
        step("read_file",json!({"path":"ci.txt","line":2})),
        Reply {text:"Revision 47: build Z-501. Local compiler rejected -m32.".into(),..Default::default()},
        Reply {text:"Revision 47: build Z-501. Local compiler rejected -m32.".into(),..Default::default()},
    ]);
    let host = FirstOnly(Mutex::new(0));
    let turn = run_session(&provider,Some(&w),&[],TurnInput{id:"source".into(),prompt:"Run python3 -m unittest, then check git status. Check revision 47 and report the build number from ci.txt. Do not edit.".into(),plan:false},
        &host,Default::default(), Extensions {verify_code_completion:true,
            code_journal:Some((state.path().join("journal"),FIXTURE.into())),..Default::default()}).await.unwrap();
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(r)) if r.text.contains("Z-502") && !r.text.contains("Z-501")), "{:?}",turn.messages.last());
    let req = provider.requests.lock().unwrap();
    assert_eq!(*host.0.lock().unwrap(),2);
    assert!(req[3].1.contains(&"read_file"));
    assert!(req[4].1.contains(&"read_file"));
    assert!(req[2].1.contains(&"run_check"));
    assert!(req.last().unwrap().0.iter().any(|m|matches!(m, Message::Tool{result,..} if result.contains("Z-502"))));
    assert!(req.iter().any(|(m, tools)| tools.contains(&"run_check") && m.iter().any(|v| matches!(v,Message::Tool{result,..} if result.contains("Z-502")))));
    drop(req);
    let mut journal = code_journal::Journal::open(state.path().join("journal"),w.path(),FIXTURE.into(),"plan","Continue",true).unwrap();
    assert!(journal.current_build(&w).is_some());
    let mut report = String::new();
    recovery_blocker::preserve_build(&mut report, &journal, &Default::default(), &w, false);
    assert!(report.contains("Z-502"));
    let progress = task_progress::record_checked(&json!({"goal":"Verify","steps":[{"title":"Check build","status":"in_progress","evidence":"Compiler rejected option"}]}).to_string(),true).unwrap();
    journal.save(Some(&progress), &Default::default()).unwrap();
    drop(journal);
    let resumed = crate::tests::ScriptedProvider::new([
        step("read_file",json!({"path":"ci.txt"})),
        Reply::default(),
        Reply {text:"Local compiler rejected -m32.".into(),..Default::default()},
    ]);
    let result=run_session(&resumed,Some(&w),&turn.messages,TurnInput{id:"fresh".into(),prompt:"Continue".into(),plan:false},
        &host,Default::default(), Extensions {verify_code_completion:true,resume_code_journal:true,fresh_code_context:true,
            code_journal:Some((state.path().join("journal"),FIXTURE.into())),..Default::default()}).await.unwrap();
    assert!(result.paused);
    assert!(matches!(result.messages.last(), Some(Message::Assistant(r)) if r.text.contains("Z-502") && r.text.contains("-m32")));
    let requests = resumed.requests.lock().unwrap();
    assert!(requests[1].1.contains(&"run_check"));
    assert!(requests.last().unwrap().1.is_empty());
    drop(requests);
    // A provider can request more tools on the text-only retry. Keep the
    // verified facts in the early pause and never dispatch the invalid batch.
    let invalid = crate::tests::ScriptedProvider::new([
        step("read_file",json!({"path":"ci.txt"})),
        Reply::default(),
        step("run_check",json!({"executable":"git","args":["log","-1"]})),
    ]);
    let paused=run_session(&invalid,Some(&w),&result.messages,TurnInput{id:"again".into(),prompt:"Continue".into(),plan:false},
        &host,Default::default(), Extensions {verify_code_completion:true,resume_code_journal:true,fresh_code_context:true,
            code_journal:Some((state.path().join("journal"),FIXTURE.into())),..Default::default()}).await.unwrap();
    assert!(paused.paused);
    assert_eq!(*host.0.lock().unwrap(),2);
    assert!(matches!(paused.messages.last(), Some(Message::Assistant(r)) if r.text.contains("Z-502") && r.text.contains("-m32")));
    let mut restored = code_journal::Journal::open(state.path().join("journal"),w.path(),FIXTURE.into(),"check","Continue",true).unwrap();
    assert!(restored.current_build(&w).is_some());
    std::fs::write(dir.path().join("ci.txt"),"revision 47: passed, build Z-503").unwrap();
    assert!(restored.current_build(&w).is_none());
    restored.narrow("Report only").unwrap();
    assert!(!std::fs::read_to_string(state.path().join("journal")).unwrap().contains("build_receipt"));
}

#[tokio::test]
async fn deferred_schema_does_not_consume_user_check() {
    struct Count(Mutex<usize>);
    impl Host for Count {
        fn emit(&self,_: Event) {}
        async fn approve(&self,_: Permission) -> bool {
            *self.0.lock().unwrap() += 1;
            false
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let host = Count(Mutex::new(0));
    let step = |id:&str, executable:&str, args:Vec<&str>| {
        let mut c = call("run_check", json!({"executable":executable,"args":args}));
        c.id = id.to_owned();
        Reply {calls:vec![c],..Default::default()}
    };
    let provider = crate::tests::ScriptedProvider::new([
        step("discover","python3",vec!["-m","unittest"]),
        step("one","git",vec!["status"]),
        step("two","git",vec!["branch"]),
        step("test","python3",vec!["-m","unittest"]),
        Reply {text:"Checks denied.".into(),..Default::default()},
        Reply {text:"Checks denied.".into(),..Default::default()},
    ]);
    run_session(&provider,Some(&w),&[],TurnInput{id:"schema".into(),prompt:"Run python3 -m unittest, then summarize.".into(),plan:false},
        &host,Default::default(), Extensions {defer_builtin_tools:true,
            code_journal:Some((state.path().join("journal"),FIXTURE.into())),..Default::default()}).await.unwrap();
    let req = provider.requests.lock().unwrap();
    assert!(!req[0].1.contains(&"run_check"));
    assert!(req[3].1.contains(&"run_check"));
    assert_eq!(*host.0.lock().unwrap(),3);
}

#[tokio::test]
async fn repeat_discovery_reuses_only_current_read_route() {
    let ext = fixture();
    let mut rt = extensions::ExtensionRuntime::default();
    let log = Log::default();
    let cancel = CancellationToken::new();
    for (route, operation, count) in [
        ("source-1", Operation::Read, 1),
        ("source-1", Operation::Read, 1),
        ("source-2", Operation::Read, 2),
        ("source-2", Operation::Write, 3),
        ("source-2", Operation::Read, 4),
    ] {
        rt.begin_batch();
        let list = call("mcp_tools", json!({"server":FIXTURE,"route_id":route}));
        let page = rt.execute(&ext, &[], &list, &log, &cancel, None, Some(operation), || {})
            .await.unwrap();
        assert!(page.contains(&format!("page-call-{count}")), "{page}");
    }
}

#[tokio::test]
async fn connector_focus_defers_unsolicited_command_once() {
    struct HostLog(Mutex<Vec<String>>);
    impl Host for HostLog {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool {
            self.0.lock().unwrap().push(p.title.clone());
            p.title != "Run project command"
        }
    }
    let root = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    let mut ext = fixture();
    ext.defer_builtin_tools = true;
    ext.verify_code_completion = true;
    ext.capabilities.push(Capability {
        id: FIXTURE.into(),
        label: FIXTURE.into(),
        enabled: true,
        profile: CapabilityProfile {
            kind: CapabilityKind::Connector,
            operations: vec![Operation::Read],
            aliases: vec![],
            file_write: None,
            native_tools: Default::default(),
            browser_tools: Default::default(),
        },
    });
    let step = |id: &str, name: &str, args: Value| {
        let mut c = call(name, args);
        c.id = id.into();
        Reply {
            calls: vec![c],
            ..Default::default()
        }
    };
    let provider = crate::tests::ScriptedProvider::new([
        step("a", "load_tools", json!({"names":["run_check"]})),
        step("c", "catalog_capabilities", json!({})),
        step(
            "d",
            "route_source",
            json!({"source":"user_data","operation":"read","target":"jobs","service":FIXTURE}),
        ),
        step(
            "e",
            "mcp_tools",
            json!({"server":FIXTURE,"route_id":"source-1"}),
        ),
        step(
            "f",
            "mcp_call",
            json!({"server":FIXTURE,"route_id":"source-1","name":"list_jobs","arguments":{}}),
        ),
        step("g", "run_check", json!({"executable":"git","args":["log"]})),
        step("h", "load_tools", json!({"names":["run_check"]})),
        Reply {
            text: "No jobs.".into(),
            ..Default::default()
        },
        Reply {
            text: "No jobs.".into(),
            ..Default::default()
        },
        Reply {
            text: "No jobs.".into(),
            ..Default::default()
        },
        Reply {
            text: "No jobs.".into(),
            ..Default::default()
        },
        Reply {
            text: "No jobs.".into(),
            ..Default::default()
        },
    ]);
    let host = HostLog(Mutex::default());
    let t = run_session(
        &provider,
        Some(&w),
        &[],
        TurnInput {
            id: "jobs".into(),
            prompt: "List jobs in fixture.".into(),
            plan: false,
        },
        &host,
        Default::default(),
        ext,
    )
    .await
    .unwrap();
    let req = provider.requests.lock().unwrap();
    let results = t
        .messages
        .iter()
        .filter_map(|m| {
            if let Message::Tool { id, result } = m {
                Some((id, result))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert!(
        results
            .iter()
            .any(|(id, r)| *id == "g" && r.starts_with("Not executed")),
        "{results:?}"
    );
    let after = |id: &str| {
        req.iter()
            .find(|(messages, _)| matches!(messages.last(),Some(Message::Tool{id:k,..}) if k==id))
            .unwrap()
            .1
            .contains(&"run_check")
    };
    assert!(!after("e"));
    assert!(!after("f"));
    assert!(after("h"));
    assert!(
        !host
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|s| s == "Run project command")
    );
}
