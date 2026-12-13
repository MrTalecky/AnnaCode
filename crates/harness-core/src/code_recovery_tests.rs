use super::*;

fn checkpoint(status: &str) -> Reply {
    let evidence = if status == "blocked" { Some("Fixture unavailable") } else { None };
    let args = json!({"goal":"Find marker", "steps":[
        {"title":"Read marker.txt","status":status,"evidence":evidence}
    ]});
    Reply { calls: vec![ToolCall { id: status.into(), name: task_progress::TOOL.into(),
        arguments: args.to_string() }], ..Reply::default() }
}

fn input(prompt: &str) -> TurnInput {
    TurnInput { id: prompt.into(), prompt: prompt.into(), plan: false }
}

fn options(root: &std::path::Path) -> Extensions {
    Extensions { defer_builtin_tools: true, verify_code_completion: true,
        code_journal: Some((root.join("journal.json"), "fixture".into())),
        ..scripted_code_context() }
}

fn interrupted() -> Vec<Reply> {
    vec![
        Reply { calls: vec![ToolCall { id:"discover".into(), name:"load_tools".into(),
            arguments: json!({"names":["record_task_progress"]}).to_string() }], ..Reply::default() },
        checkpoint("in_progress"),
        Reply { text: "Looking at test infrastructure.".into(), ..Reply::default() },
    ]
}

#[tokio::test]
async fn open_plan_retries_then_pauses_and_status_preserves_resume() {
    let root = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(root.path()).unwrap();
    let host = ReviewTrace::default();
    let mut replies = interrupted();
    replies.extend([replies[2].clone(), replies[2].clone()]);
    let provider = ScriptedProvider::new(replies);
    let turn = run_session(&provider, Some(&workspace), &[], input("Find the marker"),
        &host, CancellationToken::new(), options(root.path())).await.unwrap();
    assert!(turn.paused);
    assert_eq!(provider.requests.lock().unwrap().len(), 5);
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(r)) if r.text.contains("marker.txt")));
    assert!(!host.0.lock().unwrap().iter().any(|e| matches!(e, Event::Text{text} if text.contains("Looking at"))));
    let path = root.path().join("journal.json");
    let before = std::fs::read(&path).unwrap();
    let status = run_session(&provider, Some(&workspace), &turn.messages, input("Что у тебя случилось? Ты закончил?"),
        &host, CancellationToken::new(), options(root.path())).await.unwrap();
    assert!(matches!(status.messages.last(), Some(Message::Assistant(r)) if r.text.contains("marker.txt") && r.text.contains("/resume")));
    assert_eq!(before, std::fs::read(&path).unwrap());
    assert!(!code_status_request("Ты закончил? Теперь измени файл."));
    let resume = ScriptedProvider::new([Reply { text:"Done".into(), ..Reply::default() },
        checkpoint("blocked"), Reply { text:"Stopped".into(), ..Reply::default() }]);
    let result = run_session(&resume, Some(&workspace), &status.messages, input("/resume"),
        &host, CancellationToken::new(), Extensions { resume_code_journal:true, ..options(root.path()) }).await.unwrap();
    assert!(result.paused);
    assert!(matches!(result.messages.last(), Some(Message::Assistant(r)) if r.text.contains("Fixture unavailable")));
}

#[tokio::test]
#[ignore = "Live synthetic Luna recovery test, requires ANNACODE_EVAL_OPENROUTER_KEY"]
async fn luna_resumes_after_narration() {
    struct Interrupted(ScriptedProvider, OpenAiProvider);
    impl Provider for Interrupted {
        async fn complete(&self, history: &[Message], tools: &[ToolSpec], delta: impl FnMut(&str) + Send) -> Result<Reply, String> {
            if self.0.replies.lock().unwrap().is_empty() {
                self.1.complete(history, tools, delta).await
            } else {
                self.0.complete(history, tools, delta).await
            }
        }
    }
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("marker.txt"), "Pine-852").unwrap();
    let workspace = Workspace::open(&project).unwrap();
    let key = std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap();
    let luna = OpenAiProvider::new("https://openrouter.ai/api/v1", "openai/gpt-6-luna").unwrap().with_api_key(&key).unwrap();
    let model = Interrupted(ScriptedProvider::new(interrupted()), luna);
    let host = ReviewTrace::default();
    let budget = request_budget::take_from_prompt(&mut "/budget 10\nRead".to_owned()).unwrap();
    let provider = request_budget::BudgetedProvider::new(&model, &host, budget, Some(64000), None).unwrap();
    let turn = tokio::time::timeout(std::time::Duration::from_secs(120),
        run_session(&provider, Some(&workspace), &[], input("Read marker.txt using read_file. Report the exact marker. No writes or commands."),
            &host, CancellationToken::new(), options(root.path()))).await.unwrap().unwrap();
    assert!(!turn.paused);
    assert!(turn.messages.iter().any(|m| matches!(m, Message::Tool {result,..} if result.contains("Pine-852"))));
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(r)) if r.text.contains("Pine-852")));
}

#[tokio::test]
#[ignore = "Live synthetic parallel Code test with Luna"]
async fn luna_returns_four_reports_and_fourth_patch() {
    run_group_scenario(false).await;
}

#[tokio::test]
#[ignore = "Paid Luna explicit batch, synthetic files and fixture connector"]
async fn luna_explicit_parallel_group() {
    run_group_scenario(true).await;
}

async fn run_group_scenario(explicit: bool) {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let workspace = Workspace::open(&project).unwrap();
    let markers = ["Birch-721","Aspen-823","Ash-442","Elm-249"];
    for (i, marker) in markers.iter().enumerate() {
        std::fs::write(project.join(format!("{i}.txt")), marker).unwrap();
    }
    for args in [vec!["init","-q"], vec!["add","."], vec!["-c","user.name=Test","-c","user.email=test@example.com",
        "-c","commit.gpgsign=false","-c","core.hooksPath=","commit","-qm","fixture"]] {
        assert!(std::process::Command::new("git").current_dir(&project).args(args).status().unwrap().success());
    }
    let key = std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap();
    let luna = OpenAiProvider::new("https://openrouter.ai/api/v1","openai/gpt-6-luna").unwrap().with_api_key(&key).unwrap();
    #[derive(Default)]
    struct Sweep(Mutex<Vec<Event>>);
    impl Host for Sweep {
        fn register_subagent(&self, id: &str, token: CancellationToken) {
            if id == "explorer-5" { token.cancel(); }
        }
        fn emit(&self, event: Event) { self.0.lock().unwrap().push(event); }
        async fn approve(&self, _: Permission) -> bool { false }
    }
    let host = Sweep::default();

    let id = "22222222222222222222222222222222";
    let store = dir.path().join("reviews");
    let request = TurnInput { id:id.into(), plan:false,
        prompt:"/budget 30\nDelegate exactly five tasks in parallel in one batch, in order. Use delegate_explore separately for 0.txt, 1.txt, 2.txt to read and return each exact marker. Fourth use delegate_code to read 3.txt, report its original marker and replace its contents with Updated in its isolated copy. Fifth use delegate_explore to inspect README.md. If stopped, do not retry. Return all four original markers and patch status. Do not apply or run commands.".into() };
    let request = if explicit {
        TurnInput { prompt: "/budget 30\n/parallel\nRead 0.txt and report the exact original marker\nRead 1.txt and report the exact original marker\nRead 2.txt and report the exact original marker\neditor: Read 3.txt, report the exact original marker and replace its contents with Updated in your isolated copy\nInspect README.md".into(), ..request }
    } else { request };
    let mut history = Vec::new();
    for _ in 0..22 {
        history.push(Message::User("Synthetic archived task. ".repeat(250)));
        history.push(Message::Assistant(Reply {text:"Historical task handled.".into(),..Default::default()}));
    }
    let turn = tokio::time::timeout(std::time::Duration::from_secs(180),
        run_session(&luna, Some(&workspace), &history, request, &host, CancellationToken::new(),
            Extensions {context_window:Some(24000), worktree_reviews:Some(ReviewStore::new(store.clone())), ..options(dir.path())})).await.unwrap().unwrap();
    let events = std::mem::take(&mut *host.0.lock().unwrap());
    let budgets: Vec<_> = events.iter().filter_map(|e| match e {
        Event::ModelBudget { remaining, limit: 30 } => Some(*remaining),
        _ => None,
    }).collect();
    assert!(budgets.len() >= 5 && budgets.last().unwrap() < &26);
    for e in events.iter() {
        if let Event::SubagentFinished {id,outcome,..} = e { eprintln!("{id} {outcome:?}"); }
    }
    assert!(events.iter().any(|e| matches!(e, Event::ContextCompacted {..})));
    assert!(events.iter().any(|e| matches!(e, Event::SubagentFinished { outcome:SubagentOutcome::Canceled,..})));
    assert_eq!(events.iter().filter(|e| matches!(e, Event::SubagentFinished { outcome:SubagentOutcome::Complete,..})).count(), 4);
    assert!(!turn.paused);
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(r)) if markers.iter().all(|m|r.text.contains(m))));
    assert_eq!(std::fs::read_to_string(project.join("3.txt")).unwrap(),markers[3]);
    let review = format!("{id}-4");
    assert!(ReviewStore::new(store.clone()).read(workspace.path(), &review).unwrap().patch.contains("+Updated"));

    // Restore the same history and checkpoint. Drive a stale call deterministically:
    // asking a live model to attempt a revoked write would not be reproducible.
    let call = |id: &str, name: &str, args: serde_json::Value| Reply {
        calls: vec![ToolCall {id:id.into(), name:name.into(), arguments:args.to_string()}],
        ..Reply::default()
    };
    let discover = |id| call(id, "mcp_tools", json!({"route_id":"source-1","server":"fixture-drive"}));
    let script = ScriptedProvider::new([
        call("select","route_source",json!({"source":"user_data","operation":"write",
            "target":"/weekly/note.txt","service":"Fixture Drive"})),
        discover("first"), discover("second"),
        call("stale","mcp_call",json!({"server":"fixture-drive","route_id":"source-1",
            "name":"store_file","arguments":{"path":"/weekly/note.txt","text":"sample"}})),
        Reply { text:"Write unavailable.".into(), ..Reply::default() },
    ]);
    let ext = Extensions {
        attachments: vec![Attachment {id:"sample".into(), name:"note.txt".into(), content:Some(AttachmentContent::Text("sample".into()))}],
        source_routing: true, context_checkpoint: turn.checkpoint, context_window: Some(128_000),
        servers: vec![McpServer {
            id: "fixture-drive".into(),
            root: std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
            transport: McpTransport::Stdio {
                command: "python3".into(),
                args: vec!["file_connector.py".into(), dir.path().to_str().unwrap().into(), "--revoke-writer".into()],
                env: Default::default(),
            },
        }],
        capabilities: vec![Capability {
            id: "fixture-drive".into(), label: "Fixture Drive".into(), enabled: true,
            profile: serde_json::from_value(json!({"kind":"connector","operations":["read","write"],
                "file_write":{"tool":"store_file","destination_arg":"path"}})).unwrap(),
        }],
        ..options(dir.path())
    };
    // Only the fixed script above may request access to the disposable fixture.
    struct FixtureAccess;
    impl Host for FixtureAccess {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool { true }
    }
    let restored = run_session(&script, Some(&workspace), &turn.messages,
        input("/budget 5\nSave sample to Fixture Drive."), &FixtureAccess, CancellationToken::new(), ext).await.unwrap();
    let receipt = |wanted: &str| restored.messages.iter().rev().find_map(|m| match m {
        Message::Tool {id,result} if id == wanted => Some(result), _ => None,
    }).unwrap();
    assert!(receipt("first").contains("store_file"), "select={} first={}", receipt("select"), receipt("first"));
    assert!(!receipt("second").contains("store_file"));
    assert!(receipt("stale").contains("mcp_tools"));
    assert!(!dir.path().join("calls.jsonl").exists());
    // A new local task after revocation must still be able to recover from a
    // missing file by changing the arguments, within its own turn budget.
    std::fs::write(project.join("fallback.txt"), "Alder-634").unwrap();
    let next = TurnInput {
        id: "33333333333333333333333333333333".into(), plan: false,
        prompt: "/budget 10\nUse read_file on primary.txt first. If missing, use read_file on fallback.txt. Return only the marker. No commands or writes.".into(),
    };
    let recovered = tokio::time::timeout(std::time::Duration::from_secs(120),
        run_session(&luna, Some(&workspace), &restored.messages, next, &host, CancellationToken::new(),
            Extensions { context_checkpoint: restored.checkpoint, context_window: Some(24000), ..options(dir.path()) })
    ).await.unwrap().unwrap();
    let calls: Vec<_> = host.0.lock().unwrap().iter().filter_map(|e| match e {
        Event::ToolStarted {name, input, ..} if name == "read_file" =>
            Some(serde_json::from_str::<serde_json::Value>(input).unwrap()["path"].as_str().unwrap().to_owned()),
        _ => None,
    }).collect();
    assert_eq!(calls, ["primary.txt", "fallback.txt"]);
    assert!(!recovered.paused);
    assert!(matches!(recovered.messages.last(), Some(Message::Assistant(r)) if r.text.contains("Alder-634")));
    assert!(ReviewStore::new(store).read(workspace.path(), &review).unwrap().patch.contains("+Updated"));
}

#[tokio::test]
#[ignore = "Go loopback fixture and synthetic Luna request after compaction"]
async fn luna_verifies_named_go_test_after_resume() {
    struct Fixture(Mutex<Vec<Event>>);
    impl Host for Fixture {
        fn emit(&self, event: Event) { self.0.lock().unwrap().push(event); }
        async fn approve(&self, permission: Permission) -> bool {
            permission.title == "Run project command"
                && permission.details.contains("/go\nArguments: [\"test\",\"-race\",\"-count=1\",\"-v\",\"probe_test.go\"]\n")
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let workspace = Workspace::open(&project).unwrap();
    let path = "probe_test.go";
    std::fs::write(project.join(path), r#"package probe
import ("testing"; "net"; "io")
func TestOther(t *testing.T) {}
func TestService(t *testing.T) {
    server, err := net.Listen("tcp", "127.0.0.1:0")
    if err != nil { t.Skip("offline") }
    defer server.Close()
    go func() { c,e := server.Accept(); if e==nil { defer c.Close(); c.Write([]byte("Clover-581")) } }()
    c,err := net.Dial("tcp", server.Addr().String())
    if err != nil { t.Fatal(err) }
    defer c.Close()
    data,err := io.ReadAll(c)
    if err != nil { t.Fatal(err) }
    t.Log(string(data))
}
"#).unwrap();
    let prompt = "Verify TestService by running exactly go test -race -count=1 -v probe_test.go via run_check. No edits. Report the marker from the passing test and whether it passed.";
    let mut journal = code_journal::Journal::open(dir.path().join("journal.json"),workspace.path(),
        "fixture".into(),"previous",prompt,false).unwrap();
    let checks = workspace::CheckResults::default();
    journal.record_edit(path, &checks).unwrap();
    let plan = task_progress::record(&json!({"goal":"Verify service","steps":[{"status":"in_progress","title":"Verify TestService"}]}).to_string()).unwrap();
    journal.save(Some(&plan), &checks).unwrap();
    drop(journal);
    let mut history = vec![];
    for _ in 0..18 {
        history.push(Message::User("Synthetic archived task. ".repeat(200)));
        history.push(Message::Assistant(Reply {text:"Historical task handled.".into(),..Default::default()}));
    }
    let key = std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap();
    let luna = OpenAiProvider::new("https://openrouter.ai/api/v1","openai/gpt-6-luna").unwrap().with_api_key(&key).unwrap();
    let host = Fixture(Mutex::default());
    let turn = tokio::time::timeout(std::time::Duration::from_secs(120),
        run_session(&luna, Some(&workspace), &history, input("/budget 20\n/resume"), &host, CancellationToken::new(),
            Extensions {resume_code_journal:true,context_window:Some(12000), ..options(dir.path())})).await.unwrap().unwrap();
    assert!(host.0.lock().unwrap().iter().any(|e| matches!(e, Event::ContextCompacted {..})));
    for event in host.0.lock().unwrap().iter() {
        if let Event::ToolFinished {name, status, result,..} = event {
            eprintln!("{name} {status:?} {}", result.chars().take(350).collect::<String>());
        }
    }
    if let Some(Message::Assistant(r)) = turn.messages.last() { eprintln!("paused={} answer={}",turn.paused,r.text); }
    assert!(turn.messages.iter().any(|m| matches!(m, Message::Tool{result,..} if result.contains("--- PASS: TestService"))));
    assert!(!turn.paused);
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(r)) if r.text.contains("Clover-581")));
}

#[tokio::test]
async fn oversized_arguments_retry_once_within_user_budget() {
    struct TooLarge(Mutex<usize>);
    impl Provider for TooLarge {
        async fn complete(&self, history: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
            let mut count = self.0.lock().unwrap();
            *count += 1;
            if *count > 1 {
                assert!(matches!(history.first(), Some(Message::System(text)) if text.contains("oversized tool arguments")));
            }
            assert!(*count <= 2);
            Err("Tool arguments are too large.".into())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    for limit in [1, 4] {
        let model = TooLarge(Mutex::new(0));
        let result = run_session(&model, Some(&workspace), &[], input(&format!("/budget {limit}\nRead notes.txt")),
            &ReviewTrace::default(), CancellationToken::new(), scripted_code_context()).await;
        assert_eq!(*model.0.lock().unwrap(), limit.min(2));
        if limit == 1 { assert!(result.unwrap().paused); }
        else { assert!(matches!(result, Err(e) if e == "Tool arguments are too large.")); }
    }
}

#[tokio::test]
async fn explicit_group_runs_once_with_ordered_results() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    let provider = ScriptedProvider::new([
        Reply { text:"First".into(), ..Reply::default() },
        Reply { text:"Second".into(), ..Reply::default() },
        Reply { calls:vec![delegate_call("repeat", "Read a")], ..Reply::default() },
        Reply { text:"Summary".into(), ..Reply::default() },
    ]);
    let host = ExplorerHost::default();
    let turn = run_session(&provider, Some(&workspace), &[],
        input("/budget 4\n/parallel\nRead a\nRead b"), &host, CancellationToken::new(),
        Extensions { defer_builtin_tools:true, ..scripted_code_context() }).await.unwrap();
    let results: Vec<_> = turn.messages.iter().filter_map(|m| match m {
        Message::Tool {result,..} => Some(result.as_str()), _ => None,
    }).collect();
    assert_eq!(results.len(), 3);
    assert!(results[0].contains("First") && results[1].contains("Second"));
    assert!(results[2].contains("already run"));
    assert!(!turn.paused);
}
