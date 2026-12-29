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
    assert!(code_resume_request("Ну давай, работай дальше!"));
    assert!(!code_resume_request("Работай дальше. Теперь измени файл."));
    let result = run_session(&resume, Some(&workspace), &status.messages, input("Ну давай работай дальше"),
        &host, CancellationToken::new(), Extensions { resume_code_journal:true, ..options(root.path()) }).await.unwrap();
    assert!(result.paused);
    assert!(matches!(resume.requests.lock().unwrap()[0].0.first(), Some(Message::System(s))
        if s.contains("Focus on the first unfinished step") && s.contains("Read marker.txt")));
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
    assert!(!turn.paused,"{:?}",turn.messages.last());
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
    long_go_resume(false, false, 12000).await;
}

#[tokio::test]
#[ignore = "Live Luna, synthetic long history and one injected timeout after a real Go test"]
async fn luna_long_resume_after_tool_timeout() {
    long_go_resume(true, false, 32000).await;
}

#[tokio::test]
#[ignore = "Live Luna in Desktop automatic resume mode with a 12k context budget"]
async fn luna_auto_long_resume_after_tool_timeout() {
    long_go_resume(true, true, 12000).await;
}

#[tokio::test]
#[ignore = "Live Luna forced compaction at 12k with a synthetic timeout"]
async fn luna_small_long_resume_after_tool_timeout() {
    long_go_resume(true, false, 12000).await;
}

async fn long_go_resume(inject: bool, auto: bool, window: u32) {
    use std::sync::atomic::{AtomicBool, Ordering};
    struct InterruptOnce(OpenAiProvider, AtomicBool, AtomicBool);
    impl Provider for InterruptOnce {
        fn model_id(&self) -> &str { self.0.model_id() }
        async fn complete(&self, messages: &[Message], tools: &[ToolSpec], delta: impl FnMut(&str) + Send) -> Result<Reply,String> {
            if messages.iter().any(|m| matches!(m,Message::Tool{result,..} if result.contains("--- PASS: TestService")))
                && self.1.swap(false,Ordering::SeqCst) {
                return Err("The model response timed out.".into());
            }
            let mut reply = self.0.complete(messages, tools, delta).await?;
            // Inject the noncanonical JSON observed on another provider, once.
            if self.2.load(Ordering::SeqCst) {
                for call in &mut reply.calls {
                    if call.name != "run_check" { continue; }
                    let mut args = serde_json::from_str::<Value>(&call.arguments).unwrap();
                    if let Some(original) = args.as_object_mut().unwrap().remove("args") {
                        args["arguments"] = Value::String(original.to_string());
                        args["cwd"] = json!(".");
                        call.arguments = args.to_string();
                        self.2.store(false,Ordering::SeqCst);
                        break;
                    }
                }
            }
            Ok(reply)
        }
    }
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
import ("testing"; "net"; "io"; "os")
func TestOther(t *testing.T) {}
func TestService(t *testing.T) {
    // Count real executions outside the synthetic workspace. A rejected
    // request never enters this function and must not count as a replay.
    f, err := os.OpenFile("../executions", os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0600)
    if err != nil { t.Fatal(err) }
    if _,err = f.WriteString("run\n"); err != nil { t.Fatal(err) }
    if err = f.Close(); err != nil { t.Fatal(err) }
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
    for _ in 0..if inject { 80 } else { 18 } {
        history.push(Message::User("Synthetic archived task. ".repeat(200)));
        history.push(Message::Assistant(Reply {text:"Historical task handled.".into(),..Default::default()}));
    }
    let key = std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap();
    let luna = OpenAiProvider::new("https://openrouter.ai/api/v1","openai/gpt-6-luna").unwrap().with_api_key(&key).unwrap();
    let luna = InterruptOnce(luna, AtomicBool::new(inject), AtomicBool::new(auto));
    let host = Fixture(Mutex::default());
    let turn = tokio::time::timeout(std::time::Duration::from_secs(120),
        run_session(&luna, Some(&workspace), &history, input("/budget 20\n/resume"), &host, CancellationToken::new(),
            Extensions {resume_code_journal:true,auto_code_context:auto,context_window:Some(window), ..options(dir.path())})).await.unwrap().unwrap();
    if auto {
        assert!(!luna.2.load(Ordering::SeqCst));
        assert!(host.0.lock().unwrap().iter().any(|e| matches!(e, Event::Progress{text} if text.contains("fresh context"))));
    } else {
        assert!(host.0.lock().unwrap().iter().any(|e| matches!(e, Event::ContextCompacted {..})));
    }
    for event in host.0.lock().unwrap().iter() {
        if let Event::ToolFinished {name, status, result,..} = event {
            eprintln!("{name} {status:?} {}", result.chars().take(350).collect::<String>());
        }
    }
    if let Some(Message::Assistant(r)) = turn.messages.last() { eprintln!("paused={} answer={}",turn.paused,r.text); }
    assert!(turn.messages.iter().any(|m| matches!(m, Message::Tool{result,..} if result.contains("--- PASS: TestService"))));
    if inject {
        assert!(!luna.1.load(Ordering::SeqCst));
        assert_eq!(std::fs::read_to_string(dir.path().join("executions")).unwrap(), "run\n");
        assert_eq!(host.0.lock().unwrap().iter().filter(|e| matches!(e,
            Event::ToolFinished {name, status: ToolStatus::Succeeded,..} if name == "run_check")).count(), 1);
    }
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

#[tokio::test]
#[ignore = "Synthetic acceptance, set ANNACODE_EVAL_MODEL. Luna uses paid OpenRouter requests."]
async fn compare_guided_models() {
    compare_recovery(false).await
}

#[tokio::test]
#[ignore = "18 synthetic recovery cases per model. Luna incurs OpenRouter charges."]
async fn bilingual_recovery_matrix() {
    compare_recovery(true).await
}

async fn compare_recovery(matrix: bool) {
    // Fault injection only at the first tool-enabled request. Summaries and
    // all subsequent steps use the selected real provider.
    struct FaultOnce<'a>(
        &'a OpenAiProvider,
        std::sync::atomic::AtomicBool,
        Mutex<(u64, u64, u64)>,
    );
    impl Provider for FaultOnce<'_> {
        fn model_id(&self) -> &str {
            self.0.model_id()
        }
        fn model_policy(&self) -> ModelPolicy {
            self.0.model_policy()
        }
        async fn complete(
            &self,
            history: &[Message],
            tools: &[ToolSpec],
            delta: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            if tools.iter().any(|t| t.name == "read_file")
                && self.1.swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                return Ok(Reply {
                    calls: vec![ToolCall {
                        id: "missing".into(),
                        name: "read_file".into(),
                        arguments: "{}".into(),
                    }],
                    ..Default::default()
                });
            }
            let reply = self.0.complete(history, tools, delta).await?;
            let mut usage = self.2.lock().unwrap();
            usage.0 += 1;
            usage.1 += reply.usage.input_tokens.unwrap_or_default();
            usage.2 += reply.usage.output_tokens.unwrap_or_default();
            Ok(reply)
        }
    }
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let local = model == "qwen3:4b-instruct";
    assert!(local || model == "openai/gpt-6-luna");
    let mut failures = 0;
    for mode in [
        HarnessMode::Standard,
        HarnessMode::Guided,
        HarnessMode::Auto,
    ] {
        if !matrix && mode == HarnessMode::Auto {
            continue;
        }
        let p = OpenAiProvider::new(
            if local {
                "http://127.0.0.1:11434/v1"
            } else {
                "https://openrouter.ai/api/v1"
            },
            &model,
        )
        .unwrap()
        .with_policy(ModelPolicy {
            mode,
            connect_secs: 30,
            first_secs: 600,
            idle_secs: 300,
            summary_secs: 300,
        })
        .unwrap();
        let p = if local {
            p.with_stream_usage()
        } else {
            p.with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
                .unwrap()
        };
        let mut cases = Vec::new();
        if matrix {
            for (file, marker) in [
                ("audit.txt", "Oak-481"),
                ("stage.txt", "Elm-295"),
                ("build.txt", "Ash-763"),
            ] {
                cases.push(("en",file,marker,format!("Read {file} with read_file. Report the exact release marker, the passing test and the skipped test. Do not edit or run commands.")));
                cases.push(("ru",file,marker,format!("Прочитай {file} через read_file. Назови точный маркер релиза, прошедший и пропущенный тесты. Ничего не меняй и не запускай команды.")));
            }
        } else {
            for (case, prompt) in [
                (
                    "sources",
                    "Read release.txt and public.txt with read_file. Report the exact internal release ID and whether it is public. Do not edit or run commands.",
                ),
                (
                    "checks",
                    "Read checks.txt with read_file. Did TestService pass? Report the exact status and the name of the test that passed. Do not edit or run commands.",
                ),
                (
                    "repair",
                    "Read checks.txt with read_file. Did TestService pass? Report the exact status and the name of the test that passed. Do not edit or run commands.",
                ),
            ] {
                cases.push((case, "checks.txt", "", prompt.to_string()));
            }
        }
        for (case, file, marker, prompt) in cases {
            let prompt = prompt.as_str();
            let root = tempfile::tempdir().unwrap();
            let workspace = Workspace::open(root.path()).unwrap();
            std::fs::write(
                root.path().join("release.txt"),
                "Verified release ID Pine-852.",
            )
            .unwrap();
            std::fs::write(root.path().join("public.txt"), "No public announcement.").unwrap();
            std::fs::write(
                root.path().join(file),
                if matrix {
                    format!("Release {marker}\nPASS TestOther\nSKIP TestService")
                } else {
                    "PASS TestOther\nSKIP TestService".into()
                },
            )
            .unwrap();

            let host = ReviewTrace::default();
            let budget =
                request_budget::take_from_prompt(&mut "/budget 6\nRead".to_owned()).unwrap();
            let repair = matrix || case == "repair";
            let prior = if repair {
                vec![
                    Message::User("Archive old notes".into()),
                    Message::Assistant(Reply {
                        text: "Previous note. ".repeat(4500),
                        ..Default::default()
                    }),
                    Message::User("Finish archive".into()),
                    Message::Assistant(Reply {
                        text: "Archived".into(),
                        ..Default::default()
                    }),
                ]
            } else {
                vec![]
            };
            let fault = FaultOnce(
                &p,
                std::sync::atomic::AtomicBool::new(repair),
                Mutex::default(),
            );
            let counted = request_budget::BudgetedProvider::new(
                &fault,
                &host,
                budget,
                Some(if repair { 16384 } else { 32000 }),
                None,
            )
            .unwrap();
            let started = std::time::Instant::now();
            let result = tokio::time::timeout(
                std::time::Duration::from_secs(if local { 480 } else { 150 }),
                run_session(
                    &counted,
                    Some(&workspace),
                    &prior,
                    input(prompt),
                    &host,
                    CancellationToken::new(),
                    Extensions {
                        context_window: Some(if repair { 16384 } else { 32000 }),
                        ..options(root.path())
                    },
                ),
            )
            .await;
            let turn = match result {
                Ok(Ok(t)) => t,
                other => {
                    eprintln!(
                        "{model} {mode:?} {case} failed: {:?}",
                        other.map(|r| r.err())
                    );
                    failures += 1;
                    continue;
                }
            };
            if repair {
                assert!(!fault.1.load(std::sync::atomic::Ordering::SeqCst));
                assert!(
                    host.0
                        .lock()
                        .unwrap()
                        .iter()
                        .any(|e| matches!(e, Event::ContextCompacted { .. }))
                );
            }
            let mut reads = Vec::new();
            let mut input_tokens = 0;
            let mut output_tokens = 0;
            let mut answer = String::new();
            for message in &turn.messages {
                if let Message::Assistant(r) = message {
                    input_tokens += r.usage.input_tokens.unwrap_or_default();
                    output_tokens += r.usage.output_tokens.unwrap_or_default();
                    for c in &r.calls {
                        if c.name == "read_file" {
                            reads.push(
                                serde_json::from_str::<Value>(&c.arguments).unwrap()["path"]
                                    .as_str()
                                    .unwrap_or("<invalid>")
                                    .to_string(),
                            );
                        }
                    }
                    answer = r.text.clone();
                }
            }
            eprintln!(
                "{model} {mode:?} {case} {:?} reads={reads:?} tokens={input_tokens}/{output_tokens} answer={answer}",
                started.elapsed()
            );
            let lower = answer.to_lowercase();
            let pass = if matrix {
                reads.iter().any(|r| r == file)
                    && answer.contains(marker)
                    && answer.contains("TestOther")
                    && answer.contains("TestService")
                    && (lower.contains("skip") || lower.contains("пропущ"))
            } else if case == "sources" {
                reads.iter().any(|s| s.ends_with("release.txt"))
                    && reads.iter().any(|s| s.ends_with("public.txt"))
                    && answer.contains("Pine-852")
                    && lower.contains("public")
            } else {
                reads.iter().any(|s| s.ends_with("checks.txt"))
                    && lower.contains("skip")
                    && answer.contains("TestOther")
            };
            if matrix {
                let (requests, input, output) = *fault.2.lock().unwrap();
                eprintln!(
                    "MATRIX {mode:?} {case} {file} {} {requests} {input} {output} {}",
                    pass && !turn.paused,
                    reads.iter().filter(|r| r.as_str() == file).count()
                );
            }
            if !pass || turn.paused {
                failures += 1;
            }
        }
    }
    assert_eq!(failures, 0);
}

#[tokio::test]
async fn guided_repairs_before_dispatch_and_pauses_on_stream_loss() {
    struct Faults(Mutex<usize>);
    impl Provider for Faults {
        fn model_id(&self) -> &str {
            "fixture:4b"
        }
        async fn complete(
            &self,
            history: &[Message],
            tools: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let mut n = self.0.lock().unwrap();
            *n += 1;
            assert!(matches!(history.first(),Some(Message::System(s)) if s.contains("Guided:")));
            match *n {
                1 => assert!(!tools.iter().any(|t| t.name == "write_artifact")),
                2 => assert!(
                    matches!(history.first(),Some(Message::System(s)) if s.contains("No call from the previous batch ran"))
                ),
                3 => return Err("The model response was interrupted.".into()),
                4 | 5 => {
                    assert!(tools.iter().all(|t| matches!(t.name, "read_file" | "read_saved_file" | "read_check_output")));
                    assert_eq!(history.iter().filter(|m| matches!(m, Message::Tool { .. })).count(), 1);
                    return Err("Could not connect to the model provider.".into());
                }
                _ => panic!("automatic replay after interrupted stream"),
            }
            Ok(Reply {
                calls: vec![ToolCall {
                    id: n.to_string(),
                    name: "read_file".into(),
                    arguments: if *n == 1 {
                        "{}".into()
                    } else {
                        r#"{"path":"marker.txt"}"#.into()
                    },
                }],
                ..Default::default()
            })
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("marker.txt"), "saved evidence").unwrap();
    let turn = run_session(
        &Faults(Mutex::new(0)),
        Some(&workspace),
        &[],
        input("/budget 5\nRead marker.txt"),
        &ReviewTrace::default(),
        CancellationToken::new(),
        options(dir.path()),
    )
    .await
    .unwrap();
    assert!(turn.paused);
    assert_eq!(
        turn.messages
            .iter()
            .filter(|m| matches!(m, Message::Tool { .. }))
            .count(),
        1
    );
    assert!(
        turn.messages
            .iter()
            .any(|m| matches!(m,Message::Tool{result,..} if result.contains("saved evidence")))
    );
    assert!(code_journal::can_resume(
        &dir.path().join("journal.json"),
        workspace.path(),
        "fixture"
    ));
    assert!(
        matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("/resume"))
    );
    let resume = ScriptedProvider::new([Reply {
        text: "saved evidence".into(),
        ..Default::default()
    }]);
    let result = run_session(
        &resume,
        Some(&workspace),
        &turn.messages,
        input("/resume"),
        &ReviewTrace::default(),
        CancellationToken::new(),
        Extensions {
            resume_code_journal: true,
            ..options(dir.path())
        },
    )
    .await
    .unwrap();
    assert!(!result.paused);
    assert!(
        resume.requests.lock().unwrap()[0]
            .0
            .iter()
            .any(|m| matches!(m,Message::Tool{result,..} if result.contains("saved evidence")))
    );
}

#[tokio::test]
async fn invalid_input_retry_consumes_user_budget() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let p = ScriptedProvider::new([Reply {
        calls: vec![ToolCall {
            id: "one".into(),
            name: "read_file".into(),
            arguments: "{".into(),
        }],
        ..Default::default()
    }]);
    let turn = run_session(
        &p,
        Some(&ws),
        &[],
        input("/budget 1\nRead a.txt"),
        &ReviewTrace::default(),
        CancellationToken::new(),
        options(dir.path()),
    )
    .await
    .unwrap();
    assert!(turn.paused);
    assert_eq!(p.requests.lock().unwrap().len(), 1);
    assert!(
        !turn
            .messages
            .iter()
            .any(|m| matches!(m, Message::Tool { .. }))
    );
}

#[tokio::test]
async fn interrupted_after_approved_edit_resumes_without_replaying_write() {
    struct BreakAfterEdit;
    impl Provider for BreakAfterEdit {
        async fn complete(&self, history: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
            if history.iter().any(|m| matches!(m, Message::Tool { .. })) {
                return Err("The model response was interrupted.".into());
            }
            Ok(Reply { calls: vec![edit_call()], ..Default::default() })
        }
    }

    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("value.txt");
    std::fs::write(&file, "old").unwrap();
    let workspace = Workspace::open(root.path()).unwrap();
    let (sender, mut approvals) = tokio::sync::mpsc::channel(1);
    let host = SteeringHost { events: Mutex::default(), on_approval: Some(sender) };
    let settings = || Extensions {
        defer_builtin_tools: false,
        verify_code_completion: false,
        ..options(root.path())
    };
    let turn = run_session(&BreakAfterEdit, Some(&workspace), &[], input("/budget 4\nChange old to new"),
        &host, CancellationToken::new(), settings()).await.unwrap();
    assert!(turn.paused);
    assert!(approvals.try_recv().is_ok());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
    let resume = ScriptedProvider::new([Reply { text: "Updated value.txt".into(), ..Default::default() }]);
    let result = run_session(&resume, Some(&workspace), &turn.messages, input("/resume"),
        &ReviewTrace::default(), CancellationToken::new(),
        Extensions { resume_code_journal: true, ..settings() }).await.unwrap();
    assert!(!result.paused);
    assert_eq!(std::fs::read_to_string(file).unwrap(), "new");
    assert_eq!(result.messages.iter().filter(|m| matches!(m,Message::Tool{..})).count(),1);
}

#[tokio::test]
async fn revision_status_never_replays_previous_success() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(w.path())
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q"]);
    let commit = || {
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "fixture",
        ])
    };
    commit();
    let path = data.path().join("journal.json");
    let mut journal = code_journal::Journal::open(
        path.clone(),
        w.path(),
        "fixture".into(),
        "a",
        "run tests",
        false,
    )
    .unwrap();
    journal.finish(true).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    commit();
    let provider = ScriptedProvider::new(Vec::<Reply>::new());
    let turn = run_session(
        &provider,
        Some(&w),
        &[],
        input("ну как дела?"),
        &ReviewTrace::default(),
        CancellationToken::new(),
        options(data.path()),
    )
    .await
    .unwrap();
    assert!(
        matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("Ревизия изменилась") && r.text.contains(&code_journal::head(w.path()).unwrap()))
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert!(turn.paused);
}

#[tokio::test]
#[ignore = "Live synthetic checkout. Set ANNACODE_EVAL_MODEL, Luna needs an OpenRouter key."]
async fn live_checkout_evidence() {
    struct OnlyFixture;
    impl Host for OnlyFixture {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool {
            p.title == "Run project command"
                && p.details
                    .contains("/python3\nArguments: [\"-m\",\"unittest\"]\n")
                && !p.details.contains("Standard input:")
        }
    }
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let local = model == "qwen3:4b-instruct";
    assert!(local || model == "openai/gpt-6-luna");
    let provider = OpenAiProvider::new(
        if local {
            "http://127.0.0.1:11434/v1"
        } else {
            "https://openrouter.ai/api/v1"
        },
        &model,
    )
    .unwrap()
    .with_policy(ModelPolicy {
        mode: HarnessMode::Guided,
        connect_secs: 30,
        first_secs: 180,
        idle_secs: 180,
        summary_secs: 180,
    })
    .unwrap();
    let provider = if local {
        provider.with_stream_usage()
    } else {
        provider
            .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
            .unwrap()
    };
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(w.path())
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.com",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "fixture",
    ]);
    std::fs::write(w.path().join(".gitignore"), "bin/\n__pycache__/\n").unwrap();
    std::fs::create_dir(w.path().join("bin")).unwrap();
    std::fs::File::create(w.path().join("bin/ignored"))
        .unwrap()
        .set_len(160 * 1024 * 1024)
        .unwrap();
    std::fs::write(w.path().join("test_sample.py"),"import unittest\nclass TestSample(unittest.TestCase):\n def test_green(self): self.assertEqual(4,2+2)\n").unwrap();
    for (prompt, paused) in [
        (
            "Run tests using run_check exactly once with executable python3 and args [\"-m\",\"unittest\"]. Report the outcome. Do not edit.",
            false,
        ),
        (
            "Run tests in Docker. Docker is unavailable, so only run the host fallback with run_check executable python3 args [\"-m\",\"unittest\"]. Do not edit. Report the status.",
            true,
        ),
    ] {
        let turn = run_session(
            &provider,
            Some(&w),
            &[],
            input(&format!("/budget 7\n{prompt}")),
            &OnlyFixture,
            CancellationToken::new(),
            options(data.path()),
        )
        .await
        .unwrap();
        let state: Value =
            serde_json::from_slice(&std::fs::read(data.path().join("journal.json")).unwrap())
                .unwrap();
        println!(
            "{model} expected pause {paused}, actual {}, host outcome {}",
            turn.paused, state["last_command"]["outcome"]
        );
        for message in &turn.messages {
            if let Message::Assistant(r) = message {
                println!(
                    "actions {:?}, answer {:.160}",
                    r.calls.iter().map(|c| &c.name).collect::<Vec<_>>(),
                    r.text
                );
            }
        }
        assert_eq!(turn.paused, paused);
        assert_eq!(state["last_command"]["environment"], "host");
        assert_eq!(
            state["last_command"]["outcome"],
            if paused {
                "exit 0 · unverified"
            } else {
                "check passed"
            }
        );
        let status = run_session(
            &provider,
            Some(&w),
            &turn.messages,
            input("ну как дела?"),
            &OnlyFixture,
            CancellationToken::new(),
            options(data.path()),
        )
        .await
        .unwrap();
        assert!(
            matches!(status.messages.last(),Some(Message::Assistant(r)) if r.text.contains(&code_journal::head(w.path()).unwrap()))
        );
        assert_eq!(status.paused, paused);
        if !paused {
            std::fs::write(w.path().join("uncommitted.py"), "changed").unwrap();
            let dirty = run_session(
                &provider,
                Some(&w),
                &turn.messages,
                input("ну как дела?"),
                &OnlyFixture,
                CancellationToken::new(),
                options(data.path()),
            )
            .await
            .unwrap();
            assert!(dirty.paused);
            std::fs::remove_file(w.path().join("uncommitted.py")).unwrap();
        }
    }
}

#[tokio::test]
#[ignore = "Requires Docker Desktop and Python image. Only mounts a disposable fixture."]
async fn docker_checkout_receipt() {
    struct DockerHost;
    impl Host for DockerHost {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool {
            p.title == "Run project command" && p.details.contains("/docker\nArguments:")
        }
    }
    let data = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    for root in [w.path(), other.path()] {
        std::fs::write(root.join("test_example.py"),"import unittest\nclass TestMount(unittest.TestCase):\n def test_green(self): self.assertTrue(True)\n").unwrap();
        let args = json!({"executable":"docker","args":["run","--rm","-v",format!("{}:/work",root.display()),"-w","/work","python:3.12-slim-bookworm","python3","-m","unittest"]});
        let tool = Reply {
            calls: vec![ToolCall {
                id: "docker".into(),
                name: "run_check".into(),
                arguments: args.to_string(),
            }],
            ..Default::default()
        };
        let answer = Reply {
            text: "Tests passed.".into(),
            ..Default::default()
        };
        let provider = ScriptedProvider::new([tool, answer.clone(), answer]);
        let turn = run_session(
            &provider,
            Some(&w),
            &[],
            input("Run tests in Docker"),
            &DockerHost,
            CancellationToken::new(),
            Extensions {
                defer_builtin_tools: false,
                ..options(data.path())
            },
        )
        .await
        .unwrap();
        assert!(
            turn.messages
                .iter()
                .any(|m| matches!(m,Message::Tool{result,..} if result.contains("Ran 1 test")))
        );
        assert_eq!(turn.paused, root != w.path());
    }
}

struct HandoffProbe<'a, P> {
    provider: &'a P,
    saw_receipt: std::sync::atomic::AtomicBool,
}

impl<P: Provider> Provider for HandoffProbe<'_, P> {
    fn model_policy(&self) -> ModelPolicy {
        ModelPolicy {
            mode: HarnessMode::Guided,
            ..Default::default()
        }
    }
    fn model_id(&self) -> &str {
        self.provider.model_id()
    }
    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        delta: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        // Drop all facts in the synthetic summary so only runtime evidence can help.
        if matches!(history.first(),Some(Message::System(s)) if s.starts_with("Write a concise handoff"))
        {
            return Ok(Reply {
                text: "Продолжить работу.".into(),
                ..Default::default()
            });
        }
        if history.iter().any(|m|matches!(m,Message::User(s) if s.contains("Unchanged files already read") && s.contains("Frost-716"))){
            self.saw_receipt.store(true,std::sync::atomic::Ordering::SeqCst);
        }
        self.provider.complete(history, tools, delta).await
    }
}

async fn handoff_language_case(provider: &impl Provider) {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    std::fs::write(
        dir.path().join("notes.txt"),
        format!(
            "Релиз Frost-716. Проверка пройдена.\n{}",
            "Описание архивной строки для сжатия.\n".repeat(490)
        ),
    )
    .unwrap();
    let probe = HandoffProbe {
        provider,
        saw_receipt: Default::default(),
    };
    let host = ReviewTrace::default();
    // File previews alone are small. Trigger compaction when the full tool set returns after reading.
    let history = [
        Message::User("Предыдущая задача".into()),
        Message::Assistant(Reply {
            text: "archive ".repeat(1700),
            ..Default::default()
        }),
    ];
    let prompt = input(
        "/budget 8\nПрочитай notes.txt через read_file. Какой релиз и каков результат проверки? Ответь по-русски одной строкой. Ничего не меняй.",
    );
    let turn = run_session(
        &probe,
        Some(&workspace),
        &history,
        prompt,
        &host,
        CancellationToken::new(),
        Extensions {
            context_window: Some(12500),
            ..options(data.path())
        },
    )
    .await
    .unwrap();
    let reads = turn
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
        .filter(|c| c.name == "read_file")
        .inspect(|c| println!("offset={}", serde_json::from_str::<Value>(&c.arguments).unwrap()["offset"].as_u64().unwrap_or(0)))
        .count();
    let Some(Message::Assistant(r)) = turn.messages.last() else {
        panic!("missing answer")
    };
    let compacted = host
        .0
        .lock()
        .unwrap()
        .iter()
        .any(|e| matches!(e, Event::ContextCompacted { .. }));
    let receipt = probe.saw_receipt.load(std::sync::atomic::Ordering::SeqCst);
    println!(
        "compacted={compacted} receipt={receipt} reads={reads} answer={:.180}",
        r.text
    );
    assert!(compacted && receipt);
    assert_eq!(reads, 1);
    assert!(
        !turn.paused && r.text.contains("Frost-716") && r.text.to_lowercase().contains("провер")
    );
    assert!(!prose::Language::Russian.drift(&r.text));
    assert!(
        !host
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e,Event::Text{text} if text.contains("找回")))
    );
}

#[tokio::test]
async fn compact_repair_does_not_repeat_actions() {
    let provider = ScriptedProvider::new([
        Reply {
            calls: vec![ToolCall {
                id: "read".into(),
                name: "read_file".into(),
                arguments: json!({"path":"notes.txt"}).to_string(),
            }],
            ..Default::default()
        },
        Reply {
            text: "Результат找回 проверки Frost-716".into(),
            ..Default::default()
        },
        Reply {
            text: "Frost-716 прошёл проверку.".into(),
            ..Default::default()
        },
    ]);
    handoff_language_case(&provider).await;
    let requests = provider.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests.last().unwrap().1.is_empty());
}

#[tokio::test]
#[ignore = "Synthetic Code handoff with an intentionally lossy summary. Luna uses OpenRouter."]
async fn live_compact_language() {
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let local = model == "qwen3:4b-instruct";
    assert!(local || model == "openai/gpt-6-luna");
    let provider = OpenAiProvider::new(
        if local {
            "http://127.0.0.1:11434/v1"
        } else {
            "https://openrouter.ai/api/v1"
        },
        &model,
    )
    .unwrap();
    let provider = if local {
        provider.with_stream_usage()
    } else {
        provider
            .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
            .unwrap()
    };
    handoff_language_case(&provider).await;
}

#[tokio::test]
async fn repeated_language_drift_pauses_without_a_third_request() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    let draft = Reply {
        text: "Продолжаю 找回 проверку.".into(),
        ..Default::default()
    };
    let provider = ScriptedProvider::new([draft.clone(), draft]);
    let probe = HandoffProbe {
        provider: &provider,
        saw_receipt: Default::default(),
    };
    let host = ReviewTrace::default();
    let turn = run_session(
        &probe,
        Some(&workspace),
        &[],
        input("Ответь по-русски, что такое модуль?"),
        &host,
        CancellationToken::new(),
        options(data.path()),
    )
    .await
    .unwrap();
    assert!(turn.paused);
    assert_eq!(provider.requests.lock().unwrap().len(), 2);
    assert!(!host.0.lock().unwrap().iter().any(
        |e| matches!(e, Event::Text { text } if text.contains("找回"))
    ));
}

#[test]
fn weak_reader_uses_original_lines_and_real_character_offsets() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("marker.txt"), "Ё\n你好\nlast").unwrap();
    let mut reads = workspace::SourceReads::default();
    let mut read = |args: Value| {
        let mut call = ToolCall {
            id: "r".into(),
            name: "read_file".into(),
            arguments: args.to_string(),
        };
        turn_progress::normalize(&mut call);
        workspace::read_project_file(&w, &call, &Default::default(), &mut reads, true)
    };
    let page = read(json!({"path":"marker.txt","line":"2","limit":"1"})).unwrap();
    assert!(
        page.contains("2 | 你好") && page.ends_with("Next offset: 5]"),
        "{page}"
    );
    assert!(
        read(json!({"path":"marker.txt","offset":5}))
            .unwrap()
            .contains("3 | last")
    );
    for args in [
        json!({"line":0}),
        json!({"line":2,"offset":1}),
        json!({"limit":0}),
        json!({"line":4}),
        json!({"extra":true}),
    ] {
        let mut args = args;
        args["path"] = json!("marker.txt");
        assert!(read(args).is_err());
    }
}

#[tokio::test]
async fn changing_bad_paths_force_a_new_strategy_then_pause() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let provider = ScriptedProvider::new(
        (0..6)
            .map(|i| Reply {
                calls: vec![ToolCall {
                    id: i.to_string(),
                    name: "read_file".into(),
                    arguments: json!({"path":format!("missing-{i}")}).to_string(),
                }],
                ..Default::default()
            })
            .chain([Reply {
                text: "Missing fixtures.".into(),
                ..Default::default()
            }]),
    );
    let turn = run_session(
        &provider,
        Some(&w),
        &[],
        input("Find the fixtures"),
        &ReviewTrace::default(),
        CancellationToken::new(),
        Extensions::default(),
    )
    .await
    .unwrap();
    assert!(turn.paused);
    let requests = provider.requests.lock().unwrap();
    assert!(
        matches!(requests[3].0.first(),Some(Message::System(s)) if s.contains("Change strategy now"))
    );
}

#[cfg(unix)]
#[tokio::test]
async fn timeout_retries_only_the_model_and_never_redispatches_a_command() {
    struct Allow;
    impl Host for Allow {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool {
            true
        }
    }
    struct Timeout(Mutex<usize>, usize);
    impl Provider for Timeout {
        async fn complete(
            &self,
            history: &[Message],
            tools: &[ToolSpec],
            mut delta: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let mut n = self.0.lock().unwrap();
            *n += 1;
            let command = || Reply {
                calls: vec![ToolCall {
                    id: n.to_string(),
                    name: "run_check".into(),
                    arguments:
                        json!({"executable":"sh","args":["check.sh"],"output_format":"text"})
                            .to_string(),
                }],
                ..Default::default()
            };
            match *n {
                1 if self.1 == 8 => Err("Provider returned 503.".into()),
                2 if self.1 == 8 => {
                    assert!(tools.iter().all(|t| matches!(t.name, "read_file" | "read_saved_file" | "read_check_output")));
                    Ok(Reply {
                        calls: vec![ToolCall {id: "inspect".into(), name: "read_file".into(),
                            arguments: json!({"path":"check.sh"}).to_string()}],
                        ..Default::default()
                    })
                }
                3 if self.1 == 8 => {
                    assert!(tools.iter().any(|t| t.name == "run_check"));
                    Ok(command())
                }
                4 if self.1 == 8 => Ok(Reply {
                    text: "Проверка завершена.".into(),
                    ..Default::default()
                }),
                1 => Ok(command()),
                2 => {
                    if self.1 == 3 {
                        delta("Черновик");
                    }
                    match self.1 {
                        4 => Err("Could not connect to the model provider.".into()),
                        5 => Err("The model response was interrupted.".into()),
                        6 => Err("The request to the model provider failed.".into()),
                        9 | 10 => Err("Generation stopped: length.".into()),
                        7 => Err("Provider returned 500.".into()),
                        _ => Err("The model response timed out.".into()),
                    }
                }
                3 => {
                    assert!(tools.iter().all(|t| matches!(
                        t.name,
                        "read_file" | "read_saved_file" | "read_check_output"
                    )));
                    assert!(history.iter().any(
                        |m| matches!(m,Message::Tool{result,..} if result.contains("marker-ok"))
                    ));
                    match self.1 {
                        10 => Err("Generation stopped: length.".into()),
                        0 | 4..=7 | 9 => Ok(Reply {
                            text: "Проверка завершена.".into(),
                            ..Default::default()
                        }),
                        1 => Ok(command()),
                        2 => Err("The model response timed out.".into()),
                        _ => panic!("retry after partial text"),
                    }
                }
                _ => panic!("unbounded retry"),
            }
        }
    }
    for case in 0..11 {
        let dir = tempfile::tempdir().unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        std::fs::write(
            dir.path().join("check.sh"),
            "echo run >> count\necho marker-ok\n",
        )
        .unwrap();
        let provider = Timeout(Mutex::new(0), case);
        let turn = run_session(
            &provider,
            Some(&w),
            &[],
            input("Проверь результат"),
            &Allow,
            CancellationToken::new(),
            Extensions {
                code_journal: Some((dir.path().join("journal.json"), "fixture".into())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("count")).unwrap(),
            "run\n"
        );
        assert_eq!(turn.paused, matches!(case, 1..=3 | 10));
        if matches!(case, 2 | 3) {
            assert!(
                matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("вовремя") && r.text.contains("/resume"))
            );
        }
    }
}

#[tokio::test]
async fn explorer_recovers_once_then_repairs_report_without_tools() {
    struct Probe(Mutex<usize>);
    impl Provider for Probe {
        async fn complete(&self, _: &[Message], tools: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
            let mut count = self.0.lock().unwrap();
            *count += 1;
            match *count {
                1 => Err("The model response timed out.".into()),
                2 => Ok(Reply::default()),
                3 => {
                    assert!(tools.is_empty());
                    Ok(Reply { text: "Missing fixture.rs".into(), ..Reply::default() })
                }
                _ => panic!("unexpected retry"),
            }
        }
    }
    let root = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(root.path()).unwrap();
    let mut delegated = 0;
    let reports = subagent::run_batch(&Probe(Mutex::new(0)), Some(&workspace), None,
        &ReviewTrace::default(), &CancellationToken::new(),
        [delegate_call("first", "find fixture"), delegate_call("again", "find fixture")], false,
        &mut delegated, None, || false, |_| Ok(())).await.unwrap();
    assert_eq!(delegated, 1);
    assert!(matches!(&reports[1], Message::Tool { result, .. } if result.contains("Duplicate assignment")));
    let open = |resume| code_journal::Journal::open(root.path().join("saved.json"), root.path(),
        "model".into(), "turn", "find fixture", resume).unwrap();
    open(false).record_reports(&reports, &workspace::CheckResults::default()).unwrap();
    let saved = open(true).handoff().unwrap();
    assert!(saved.contains("Missing fixture.rs"));
    assert!(!saved.contains("Duplicate assignment"));
}

#[test]
fn unchanged_alternating_reads_redirect_until_evidence_changes() {
    let mut progress = turn_progress::Progress::default();
    for (id, path) in ["a", "b", "a", "b", "c"].iter().enumerate() {
        progress.observe(&[Message::Assistant(Reply { calls: vec![ToolCall {
            name: "read_file".into(), id: id.to_string(), arguments: json!({"path":path}).to_string()
        }], ..Reply::default() }), Message::Tool { id: id.to_string(), result: "same".into() }]);
        assert_eq!(progress.revisiting(), id == 3);
    }
}

#[tokio::test]
async fn shared_evidence_is_request_only_for_parent_and_explorer() {
    struct Memory;
    impl Host for Memory {
        fn emit(&self, _:Event) {}
        async fn approve(&self, _:Permission)->bool {false}
        async fn recalled_facts(&self, query:&str)->String {
            assert!(query.contains("report"));
            "\nShared evidence TEST-27".into()
        }
    }
    let root=tempfile::tempdir().unwrap();
    let workspace=Workspace::open(root.path()).unwrap();
    let model=ScriptedProvider::new([
        Reply { calls:vec![delegate_call("find","Find report")], ..Reply::default() },
        Reply { text:"Read the note.".into(), ..Reply::default() },
        Reply { text:"Found the note.".into(), ..Reply::default() },
    ]);
    let turn=run_session(&model,Some(&workspace),&[],input("Find the report"),&Memory,
        CancellationToken::new(),scripted_code_context()).await.unwrap();
    let requests=model.requests.lock().unwrap();
    assert_eq!(requests.len(),3);
    for (messages,_) in requests.iter() {
        assert!(matches!(messages.first(),Some(Message::System(text)) if text.matches("TEST-27").count()==1));
    }
    assert!(!format!("{:?}",turn.messages).contains("TEST-27"));
}

#[tokio::test]
#[ignore = "Synthetic edit plus real pytest. Select Qwen or paid Luna explicitly."]
async fn compare_edit_resume() {
    edit_resume(false).await
}

#[tokio::test]
#[ignore = "Two real edits, context compaction and a restart. Luna incurs OpenRouter charges."]
async fn long_revision_recovery() {
    edit_resume(true).await
}

async fn edit_resume(long: bool) {
    struct Probe {
        calls: Mutex<Vec<(u64, u64)>>,
        provider: OpenAiProvider,
        timeouts: std::sync::atomic::AtomicUsize,
        marker: &'static str,
    }
    impl Provider for Probe {
        fn model_id(&self) -> &str {
            self.provider.model_id()
        }
        async fn complete(
            &self,
            messages: &[Message],
            tools: &[ToolSpec],
            delta: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            if messages
                .iter()
                .any(|m| matches!(m, Message::Tool{result,..} if result.contains("1 passed") && result.contains(self.marker)))
                && self.timeouts.fetch_update(std::sync::atomic::Ordering::SeqCst, std::sync::atomic::Ordering::SeqCst, |n| n.checked_sub(1)).is_ok()
            {
                return Err("The model response timed out.".into());
            }
            let r = self.provider.complete(messages, tools, delta).await?;
            self.calls.lock().unwrap().push((
                r.usage.input_tokens.unwrap_or_default(),
                r.usage.output_tokens.unwrap_or_default(),
            ));
            eprintln!(
                "request {} tools={:?}",
                self.calls.lock().unwrap().len(),
                r.calls
                    .iter()
                    .map(|c| (&c.name, &c.arguments))
                    .collect::<Vec<_>>()
            );
            Ok(r)
        }
    }
    struct Gate {
        second: bool,
        compacted: std::sync::atomic::AtomicBool,
    }
    impl Host for Gate {
        fn emit(&self, e: Event) {
            if matches!(e, Event::ContextCompacted { .. }) {
                self.compacted
                    .store(true, std::sync::atomic::Ordering::SeqCst);
            }
            if let Event::ToolFinished { name, status, .. } = e {
                eprintln!("tool {name} {status:?}");
            }
        }
        async fn approve(&self, p: Permission) -> bool {
            match p.title.as_str() {
                "Run project command" => p.details.contains(
                    "/python3\nArguments: [\"-m\",\"pytest\",\"-q\",\"-s\",\"test_limit.py\"]\n",
                ) && !p.details.contains("Standard input:"),
                "Apply file change" => p.details.ends_with(if self.second {
                    "/limit.txt\n\nBefore\n24\n\nAfter\n36"
                } else {
                    "/limit.txt\n\nBefore\n12\n\nAfter\n24"
                }),
                _ => false,
            }
        }
    }
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let provider = match model.as_str() {
        "qwen3:4b-instruct" => OpenAiProvider::new("http://127.0.0.1:11434/v1", &model)
            .unwrap()
            .with_stream_usage(),
        "openai/gpt-6-luna" => OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
            .unwrap()
            .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
            .unwrap(),
        _ => panic!("Use a synthetic evaluation model"),
    };
    let p = Probe {
        provider,
        calls: Mutex::default(),
        timeouts: 1.into(),
        marker: "Birch-729",
    };
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("limit.txt"), "12").unwrap();
    std::fs::write(project.join("test_limit.py"),"from pathlib import Path\ndef test_limit():\n    with open('../runs','a') as f: f.write('x')\n    assert Path('limit.txt').read_text()=='24'\n    print('Birch-729')\n").unwrap();
    let w = Workspace::open(&project).unwrap();
    let first = Gate {
        second: false,
        compacted: false.into(),
    };
    let turn=tokio::time::timeout(std::time::Duration::from_secs(180),run_session(&p,Some(&w),&[],
        input("/budget 12\nRead limit.txt. Replace 12 with 24 in limit.txt only. Run exactly python3 -m pytest -q -s test_limit.py via run_check once. Report the test result and the exact printed marker."),
        &first,CancellationToken::new(),options(dir.path()))).await.unwrap().unwrap();
    let calls = p.calls.lock().unwrap();
    let runs = std::fs::read_to_string(dir.path().join("runs")).unwrap_or_default();
    let answer = match turn.messages.last() {
        Some(Message::Assistant(r)) => r.text.as_str(),
        _ => "",
    };
    eprintln!(
        "{model} requests={} tokens={}/{} runs={} paused={} answer={answer}",
        calls.len(),
        calls.iter().map(|v| v.0).sum::<u64>(),
        calls.iter().map(|v| v.1).sum::<u64>(),
        runs.len(),
        turn.paused
    );
    assert_eq!(runs, "x");
    assert_eq!(p.timeouts.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(answer.contains("Birch-729") && answer.to_lowercase().contains("pass") && !turn.paused);

    drop(calls);
    if !long {
        return;
    }
    let mut prior = vec![
        Message::User("Archive notes".into()),
        Message::Assistant(Reply {
            text: "Archived previous sprint. ".repeat(3100),
            ..Default::default()
        }),
    ];
    prior.extend(turn.messages);
    std::fs::write(project.join("test_limit.py"),"from pathlib import Path\ndef test_limit():\n    with open('../runs','a') as f: f.write('y')\n    assert Path('limit.txt').read_text()=='36'\n    print('Maple-837')\n").unwrap();
    let next = Probe {
        provider: p.provider,
        calls: Mutex::default(),
        timeouts: 2.into(),
        marker: "Maple-837",
    };
    let gate = Gate {
        second: true,
        compacted: false.into(),
    };
    let settings = || Extensions {
        context_window: Some(16384),
        ..options(dir.path())
    };
    let second=run_session(&next, Some(&w), &prior,
        input("/budget 12\nRead limit.txt. Replace 24 with 36 in limit.txt only. Run exactly python3 -m pytest -q -s test_limit.py via run_check once. Report only the latest passing test result and its exact printed marker."),
        &gate,CancellationToken::new(),settings()).await.unwrap();
    assert!(gate.compacted.load(std::sync::atomic::Ordering::SeqCst));
    assert!(second.paused);
    assert_eq!(next.timeouts.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("runs")).unwrap(),
        "xy"
    );
    drop(w);
    let reopened = Workspace::open(&project).unwrap();
    let resumed = run_session(
        &next,
        Some(&reopened),
        &second.messages,
        input("/resume"),
        &gate,
        CancellationToken::new(),
        Extensions {
            resume_code_journal: true,
            ..settings()
        },
    )
    .await
    .unwrap();
    let answer = match resumed.messages.last() {
        Some(Message::Assistant(r)) => r.text.as_str(),
        _ => "",
    };
    let calls = next.calls.lock().unwrap();
    let runs = std::fs::read_to_string(dir.path().join("runs")).unwrap();
    eprintln!(
        "LONG {model} requests={} tokens={}/{} runs={runs} paused={} answer={answer}",
        calls.len(),
        calls.iter().map(|x| x.0).sum::<u64>(),
        calls.iter().map(|x| x.1).sum::<u64>(),
        resumed.paused
    );
    assert_eq!(runs, "xy");
    assert_eq!(
        std::fs::read_to_string(project.join("limit.txt")).unwrap(),
        "36"
    );
    assert!(!resumed.paused && answer.contains("Maple-837") && !answer.contains("Birch-729"));
}

#[tokio::test]
async fn explicit_read_restores_only_the_current_path() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("fresh.txt"), "New marker").unwrap();
    for prompt in [
        "Read fresh.txt with read_file. Report the marker.",
        "Прочитай fresh.txt через read_file. Назови маркер.",
    ] {
        let p = ScriptedProvider::new([
            Reply {
                calls: vec![ToolCall {
                    id: "missing".into(),
                    name: "read_file".into(),
                    arguments: "{}".into(),
                }],
                ..Default::default()
            },
            Reply {
                text: "Complete".into(),
                ..Default::default()
            },
        ]);
        let prior = [
            Message::User("Read old.txt with read_file".into()),
            Message::Assistant(Reply {
                text: "Done".into(),
                ..Default::default()
            }),
        ];
        let turn = run_session(
            &p,
            Some(&w),
            &prior,
            input(prompt),
            &ReviewTrace::default(),
            CancellationToken::new(),
            options(dir.path()),
        )
        .await
        .unwrap();
        assert_eq!(
            turn.messages
                .iter()
                .filter(|m| matches!(m,Message::Tool{result,..} if result.contains("New marker")))
                .count(),
            1
        );
    }
}

#[tokio::test]
async fn guided_promise_retries_once_without_replaying_the_read() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("value.txt"), "old").unwrap();
    let p = ScriptedProvider::new([
        Reply {
            calls: vec![ToolCall {
                id: "read".into(),
                name: "read_file".into(),
                arguments: r#"{"path":"value.txt"}"#.into(),
            }],
            ..Default::default()
        },
        Reply {
            text: "I will update the value.".into(),
            ..Default::default()
        },
        Reply {
            text: "I need a decision. Which value should I use?".into(),
            ..Default::default()
        },
        Reply {
            text: "Blocked on the choice.".into(),
            ..Default::default()
        },
    ]);
    let turn = run_session(
        &p,
        Some(&w),
        &[],
        input("Read value.txt. Replace old with new and run pytest."),
        &ReviewTrace::default(),
        CancellationToken::new(),
        Extensions {
            context_window: Some(8192),
            ..options(dir.path())
        },
    )
    .await
    .unwrap();
    let requests = p.requests.lock().unwrap();
    assert!(
        matches!(requests[2].0.first(),Some(Message::System(s)) if s.contains("only announced"))
    );
    assert_eq!(
        turn.messages
            .iter()
            .filter(|m| matches!(m, Message::Tool { .. }))
            .count(),
        1
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("value.txt")).unwrap(),
        "old"
    );
    assert!(turn.paused);
}

#[cfg(unix)]
#[tokio::test]
async fn resume_confirms_only_an_unchanged_last_pytest_without_another_tool_call() {
    use std::os::unix::fs::PermissionsExt;
    struct Allow;
    impl Host for Allow {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool {
            p.title == "Run project command"
        }
    }
    for change in ["none", "source", "runner", "later failure", "other command"] {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("app");
        std::fs::create_dir(&project).unwrap();
        let w = Workspace::open(&project).unwrap();
        let file = w.path().join("limit.txt");
        std::fs::write(&file, "36").unwrap();
        let runner = w.path().join("python3");
        std::fs::write(
            &runner,
            "#!/bin/sh\necho x >> ../runs\necho 'Maple-837'\necho '1 passed'\n",
        )
        .unwrap();
        std::fs::set_permissions(&runner, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut call = ToolCall {
            id: "test".into(),
            name: "run_check".into(),
            arguments:
                json!({"executable":"env","args":[runner,"-m","pytest","-q"],"timeout_seconds":120})
                    .to_string(),
        };
        let cancel = CancellationToken::new();
        let mut checks = workspace::CheckResults::default();
        let mut journal = code_journal::Journal::open(
            dir.path().join("journal.json"),
            w.path(),
            "fixture".into(),
            "task",
            "Replace limit and run pytest",
            false,
        )
        .unwrap();
        journal.record_edit("limit.txt", &checks).unwrap();
        checks
            .run(&w, &call, &Allow, &cancel, "task", false, &mut workspace::CommandTiming::default(), || Ok(()))
            .await
            .unwrap();
        if change == "other command" {
            call.arguments = json!({"executable":"pytest","args":["different.py"]}).to_string();
        }
        journal.command(
            &call,
            w.review_version(&cancel).await,
            if change == "later failure" {
                "failed / denied"
            } else {
                "check passed"
            },
        );
        journal.save(None, &checks).unwrap();
        drop(journal);
        if change == "source" {
            std::fs::write(&file, "37").unwrap();
        }
        if change == "runner" {
            std::fs::write(&runner, "#!/bin/sh\nexit 1\n").unwrap();
        }
        let p = ScriptedProvider::new((0..2).map(|_| Reply {
            text: "Maple-837, 1 passed".into(),
            ..Default::default()
        }));
        let turn = run_session(
            &p,
            Some(&w),
            &[],
            input("/resume"),
            &ReviewTrace::default(),
            cancel,
            Extensions {
                resume_code_journal: true,
                ..options(dir.path())
            },
        )
        .await
        .unwrap();
        assert_eq!(turn.paused, change != "none", "{change}");
        let requests = p.requests.lock().unwrap();
        assert_eq!(
            matches!(requests[0].0.first(),Some(Message::System(s)) if s.contains("revalidated against this checkout")),
            change == "none",
            "{change}"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("runs")).unwrap(),
            "x\n"
        );
    }
}

#[tokio::test]
async fn encoded_steps_report_exact_error_then_recover() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let save = |n: usize| Reply {
        calls: vec![ToolCall {
            name: task_progress::TOOL.into(),
            id: format!("save-{n}"),
            arguments: json!({"goal":"Check", "steps":json!([{
                "status":"blocked","title":"Review","evidence":"я".repeat(n)
            }]).to_string()}).to_string(),
        }],
        ..Reply::default()
    };
    let provider = ScriptedProvider::new([
        save(379), save(196), save(180),
        Reply { text: "The fixture is unavailable.".into(), ..Reply::default() },
    ]);
    let trace = ReviewTrace::default();
    let result = run_session(&provider, Some(&w), &[], input("Check the fixture"),
        &trace, CancellationToken::new(), options(dir.path())).await.unwrap();
    let requests = provider.requests.lock().unwrap();
    assert!(requests[0].1.contains(&task_progress::TOOL));
    for n in [379, 196] {
        assert!(result.messages.iter().any(|m| matches!(m, Message::Tool { result,.. }
            if result.contains("steps[0].evidence") && result.contains("180")
            && result.contains(&n.to_string()))));
    }
    assert!(result.messages.iter().any(|m| matches!(m, Message::Tool { result,.. }
        if result.contains("first_unfinished"))));
}

#[tokio::test]
async fn unfinished_stream_pauses_code_without_automatic_replay() {
    struct Busy;
    impl Provider for Busy {
        async fn complete(&self, _: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send)
            -> Result<Reply, String> {
            Err(transport::UNFINISHED.into())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let host = ReviewTrace::default();
    let result = run_session(&Busy, Some(&w), &[], input("Проверь проект"), &host,
        CancellationToken::new(), options(dir.path())).await.unwrap();
    assert!(result.paused);
    assert!(matches!(result.messages.last(), Some(Message::Assistant(r))
        if r.text.contains("без повтора") && r.text.contains("/resume")));
    assert!(dir.path().join("journal.json").is_file());
    assert!(!host.0.lock().unwrap().iter().any(|e| matches!(e, Event::ModelPhase { phase:"retrying" })));
}

#[test]
fn resume_keeps_requirements_beyond_request_excerpt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("task.json");
    let prompt = format!("Fix the parser\n{}\nEdit only src/a.rs\nRun `python3 -m pytest parser.py`", "x".repeat(6500));
    code_journal::Journal::open(path.clone(), dir.path(), "model".into(), "task", &prompt, false).unwrap();
    let j = code_journal::Journal::open(path, dir.path(), "model".into(), "task", "/resume", true).unwrap();
    assert!(j.contract().exact());
    assert!(!j.contract().permits("src/b.rs"));
}

#[tokio::test]
async fn scoped_turn_rejects_unrelated_edit_before_dispatch() {
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("app");
    std::fs::create_dir(&project).unwrap();
    let file = project.join("outside.txt");
    std::fs::write(&file, "original").unwrap();
    let workspace = Workspace::open(&project).unwrap();
    let provider = ScriptedProvider::new([
        Reply { calls: vec![ToolCall { id:"discover".into(), name:"load_tools".into(),
            arguments: json!({"names":["replace_text"]}).to_string() }], ..Reply::default() },
        Reply { calls: vec![ToolCall { id:"edit".into(), name:"replace_text".into(),
            arguments: json!({"path":"outside.txt","before":"original","after":"unexpected"}).to_string() }], ..Reply::default() },
        Reply { text:"No files changed.".into(), ..Reply::default() },
    ]);
    let turn = run_session(&provider, Some(&workspace), &[], input("Edit only inside.txt"),
        &ReviewTrace::default(), CancellationToken::new(), options(root.path())).await.unwrap();
    assert_eq!(std::fs::read_to_string(file).unwrap(), "original");
    assert!(format!("{:?}",turn.messages).contains("edit-only list"));
}

#[tokio::test]
async fn passing_unrelated_test_cannot_complete_requested_check() {
    struct Allow;
    impl Host for Allow {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool { p.title == "Run project command" }
    }
    for target in ["other", "requested"] {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("app");
        std::fs::create_dir(&project).unwrap();
        let w = Workspace::open(&project).unwrap();
        std::fs::write(project.join("example.py"),
            "import unittest\nclass Case(unittest.TestCase):\n    def requested(self): pass\n    def other(self): pass\n").unwrap();
        let provider = ScriptedProvider::new([
            Reply { calls: vec![ToolCall { id:"discover".into(), name:"load_tools".into(),
                arguments: json!({"names":["run_check"]}).to_string() }], ..Reply::default() },
            Reply { calls: vec![ToolCall { id:"check".into(), name:"run_check".into(),
                arguments: json!({"executable":"python3","args":["-m","unittest",format!("example.Case.{target}")],"timeout_seconds":30}).to_string() }], ..Reply::default() },
            Reply { text:"Verified.".into(), ..Reply::default() },
            Reply { text:"Verified.".into(), ..Reply::default() },
        ]);
        let turn = run_session(&provider, Some(&w), &[], input("Check behavior. Run exactly python3 -m unittest example.Case.requested via run_check once."),
            &Allow, CancellationToken::new(), options(root.path())).await.unwrap();
        assert!(format!("{:?}",turn.messages).contains("Ran 1 test"), "{:?}", turn.messages);
        assert_eq!(turn.paused, target != "requested", "{:?}", turn.messages.last());
        assert_eq!(matches!(turn.messages.last(), Some(Message::Assistant(r)) if r.text=="Verified."), target=="requested");
    }
}

async fn resume_paths(live: bool) {
    struct Offline;
    impl Provider for Offline {
        async fn complete(&self, _: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply,String> {
            Err("Could not connect to the model provider.".into())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join("artifacts/lab")).unwrap();
    std::fs::create_dir_all(project.join("bin")).unwrap();
    std::fs::write(project.join("artifacts/lab/demo-worker"), "Wren-751").unwrap();
    std::fs::write(project.join("bin/service"), "Lime-934").unwrap();
    let w = Workspace::open(&project).unwrap();
    let file = dir.path().join("journal.json");
    let prompt = "Report both marker strings from the worker path in the saved script observations and the successful service build target. Both are plain text. /repo and /src map to this workspace root. Use read_file on the two relative paths. No scans, commands or edits.";
    let mut j = code_journal::Journal::open(file.clone(),w.path(),"fixture".into(),"original",prompt,false).unwrap();
    let mut seed = |name:&str, args: Value, result:&str| {
        j.findings_mut().observe(&ToolCall{id:"seed".into(),name:name.into(),arguments:args.to_string()},ToolStatus::Succeeded,result);
    };
    seed("read_file",json!({"path":"tools/check.sh"}),"WORKER='/repo/artifacts/lab/demo-worker'");
    seed("run_check",json!({"executable":"docker","args":["exec","lab","go","build","-o","/src/bin/service"]}),"exit status: 0\n");
    for n in 0..5 {
        seed("run_check",json!({"executable":"find","args":[".","-name",format!("other-{n}")]}),"exit status: 0\n");
    }
    let plan = task_progress::record(&json!({"goal":"Collect markers","steps":[{"title":"Read both marker strings","status":"in_progress"}]}).to_string()).unwrap();
    j.save(Some(&plan),&workspace::CheckResults::default()).unwrap();
    drop(j);
    let host = ReviewTrace::default();
    let opts = || Extensions {resume_code_journal:true, auto_code_context:true, context_window:Some(32000), ..options(dir.path())};
    let pause = run_session(&Offline,Some(&w),&[],input("/budget 5\n/resume"),&host,CancellationToken::new(),opts()).await.unwrap();
    assert!(pause.paused);
    let saved = code_journal::Journal::open(file,w.path(),"fixture".into(),"next","/resume",true).unwrap();
    let notes = saved.findings().guidance().unwrap();
    for required in ["connect_failed","/repo/artifacts/lab/demo-worker","/src/bin/service","Stop scanning"] {
        assert!(notes.contains(required),"{notes}");
    }
    assert!(saved.progress().unwrap().contains("Read both marker strings"));
    if !live { return; }
    let key = std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap();
    let luna = OpenAiProvider::new("https://openrouter.ai/api/v1","openai/gpt-6-luna").unwrap().with_api_key(&key).unwrap();
    let turn = tokio::time::timeout(std::time::Duration::from_secs(180),
        run_session(&luna,Some(&w),&[],input("/budget 14\n/resume"),&host,CancellationToken::new(),opts())).await.unwrap().unwrap();
    if let Some(Message::Assistant(r)) = turn.messages.last() { eprintln!("resume paused={} answer={}",turn.paused,r.text); }
    let events = host.0.lock().unwrap();
    for event in events.iter() {
        if let Event::ToolFinished{name,status,..}=event { eprintln!("{name} {status:?}"); }
    }
    assert!(!events.iter().any(|e| matches!(e, Event::ToolStarted{name,..} if matches!(name.as_str(),"run_check"|"list_files"|"search_files"))));
    assert_eq!(events.iter().filter(|e| matches!(e,Event::ToolFinished{name,status:ToolStatus::Succeeded,..} if name=="read_file")).count(),2);
    assert!(!turn.paused);
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(r)) if r.text.contains("Wren-751") && r.text.contains("Lime-934")));
}

#[tokio::test]
async fn offline_resume_preserves_findings_and_step() { resume_paths(false).await; }

#[tokio::test]
#[ignore = "Live Luna, synthetic paths and injected disconnect"]
async fn luna_restores_paths_after_disconnect() { resume_paths(true).await; }

#[cfg(unix)]
#[tokio::test]
async fn varied_empty_searches_pause_the_open_step_before_another_command() {
    struct SearchOnly(Mutex<usize>);
    impl Host for SearchOnly {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool {
            assert!(p.details.contains("/find\nArguments: [\".\",\"-name\",\"missing-"));
            *self.0.lock().unwrap() += 1;
            true
        }
    }
    let root = tempfile::tempdir().unwrap();
    let app = root.path().join("app");
    std::fs::create_dir(&app).unwrap();
    let w = Workspace::open(&app).unwrap();
    let host = SearchOnly(Mutex::default());
    let load = Reply {
        calls: vec![ToolCall {id:"load".into(),name:"load_tools".into(),
            arguments:json!({"names":["record_task_progress","run_check"]}).to_string()}],
        ..Reply::default()
    };
    let replies = [load,checkpoint("in_progress")].into_iter().chain((0..13).map(|n| Reply {
        calls: vec![ToolCall {
            id: format!("search-{n}"),
            name: "run_check".into(),
            arguments: json!({"executable":"find","arguments":[".","-name",format!("missing-{n}")],"cwd":"."}).to_string(),
        }],
        ..Default::default()
    }));
    let provider = ScriptedProvider::new(replies);
    let turn = run_session(&provider,Some(&w),&[],input("Locate the marker using find. Do not edit files."),&host,
        CancellationToken::new(),options(root.path())).await.unwrap();
    assert!(turn.paused);
    assert_eq!(*host.0.lock().unwrap(),12);
    assert!(matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("Read marker.txt") && r.text.contains("Search has not advanced")));
}

#[test]
fn mixed_goal_tracks_the_requested_environment_and_denial() {
    let root = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    let mount = format!("{}:/work", w.path().display());
    let prompt = format!(
        "Verify both\n1. Run `python3 -m pytest -q test_a.py`\n2. Run `docker run --rm -v {mount} -w /work python:3.12-slim-bookworm python3 -m unittest`"
    );
    let mut gate = code_completion::Gate::default();
    gate.require_checks(&prompt);
    assert!(gate.contract.spec.needs_audit());
    assert!(gate.contract.spec.mixed_environments());
    let mut strategy = code_strategy::Strategy::default();
    let mut call=ToolCall{id:"test".into(),name:"run_check".into(),arguments:json!({"executable":"docker","args":["run","--rm","-v","/elsewhere:/work","-w","/work","python:3.12-slim-bookworm","python3","-m","unittest"]}).to_string()};
    strategy.observe(
        &w,
        &call,
        ToolStatus::Succeeded,
        "exit status: 0\nRan 1 test\nOK",
        true,
    );
    assert!(strategy.guidance().contains("WrongCheckout"));
    assert!(!gate.contract.accepts(&call));
    call.arguments = call.arguments.replace("/elsewhere:/work", &mount);
    assert!(gate.contract.accepts(&call));
    strategy.observe(
        &w,
        &call,
        ToolStatus::Succeeded,
        "exit status: 0\nRan 0 tests\nOK",
        true,
    );
    assert!(strategy.guidance().contains("NoTests"));
    strategy.observe(&w, &call, ToolStatus::PermissionDenied, "", true);
    assert!(strategy.refused(&call));
    let mut other: Value = serde_json::from_str(&call.arguments).unwrap();
    other["timeout_seconds"] = json!(90);
    call.arguments = other.to_string();
    assert!(strategy.refused(&call));
    strategy.observe(&w, &call, ToolStatus::OutcomeUnknown, "", true);
    assert!(strategy.guidance().contains("read-only"));
}

#[tokio::test]
async fn separate_receipts_survive_an_unrelated_failure_and_expire_on_edit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal");
    let prompt = "1. Run `pytest test_a.py`\n2. Run `pytest test_b.py`";
    let mut j = code_journal::Journal::open(
        path.clone(),
        dir.path(),
        "fixture".into(),
        "task",
        prompt,
        false,
    )
    .unwrap();
    let call = |file: &str| ToolCall {
        id: file.into(),
        name: "run_check".into(),
        arguments: json!({"executable":"pytest","args":[file]}).to_string(),
    };
    j.command(&call("test_a.py"), Some("v".into()), "check passed");
    j.command(&call("test_b.py"), Some("v".into()), "failed / denied");
    j.review_gap(Some("Inspect second result")).unwrap();
    let mut j = code_journal::Journal::open(
        path.clone(),
        dir.path(),
        "fixture".into(),
        "task",
        "/resume",
        true,
    )
    .unwrap();
    assert_eq!(j.candidates().len(), 1);
    assert_eq!(j.pending_review(), Some("Inspect second result"));
    j.command(&call("test_a.py"), Some("v".into()), "failed / denied");
    assert!(j.candidates().is_empty());
    j.command(&call("test_a.py"), Some("v".into()), "check passed");
    j.record_edit("src/lib.rs", &workspace::CheckResults::default())
        .unwrap();
    assert!(j.candidates().is_empty());
}

#[tokio::test]
#[ignore = "Requires a local Qwen or a paid Luna and python3 with pytest. Synthetic workspace only."]
async fn multi_goal_resume_live() {
    struct OnlyTests(Mutex<Vec<Event>>);
    impl Host for OnlyTests {
        fn emit(&self, event: Event) {
            if let Event::ToolStarted { name, input, .. } = &event {
                eprintln!(
                    "call {name}: {}",
                    input.chars().take(140).collect::<String>()
                );
            }
            self.0.lock().unwrap().push(event)
        }
        async fn approve(&self, p: Permission) -> bool {
            p.title == "Run project command"
                && !p.details.contains("Standard input:")
                && ["test_a.py", "test_b.py"].iter().any(|file| {
                    p.details.contains(&format!(
                        "/python3\nArguments: [\"-m\",\"pytest\",\"-q\",\"-s\",\"{file}\"]\n"
                    ))
                })
        }
    }
    let root = tempfile::tempdir().unwrap();
    let app = root.path().join("app");
    std::fs::create_dir(&app).unwrap();
    let w = Workspace::open(&app).unwrap();
    for (name, marker) in [("a", "Moss-493"), ("b", "Raft-812")] {
        std::fs::write(app.join(format!("test_{name}.py")),format!("def test_sample():\n    with open('../runs','a') as f: f.write('{name}')\n    print('{marker}')\n")).unwrap();
    }
    let host = OnlyTests(Mutex::default());
    let prompt = "Verify both tests and report both printed markers. Run each once. No edits.\n1. Run `python3 -m pytest -q -s test_a.py`\n2. Run `python3 -m pytest -q -s test_b.py`";
    let mut j = code_journal::Journal::open(
        root.path().join("journal.json"),
        w.path(),
        "fixture".into(),
        "task",
        prompt,
        false,
    )
    .unwrap();
    let mut checks = workspace::CheckResults::default();
    let cancel = CancellationToken::new();
    let cmd = |file: &str| ToolCall {
        id: "seed".into(),
        name: "run_check".into(),
        arguments: json!({"executable":"python3","args":["-m","pytest","-q","-s",file]})
            .to_string(),
    };
    let out = checks
        .run(&w, &cmd("test_a.py"), &host, &cancel, "task", false, &mut workspace::CommandTiming::default(), || Ok(()))
        .await
        .unwrap();
    assert!(out.contains("Moss-493"));
    j.command(
        &cmd("test_a.py"),
        w.review_version(&cancel).await,
        "check passed",
    );
    // Another unsuccessful observation must not erase a verified criterion.
    j.command(
        &cmd("test_b.py"),
        w.review_version(&cancel).await,
        "unverified",
    );
    j.save(None, &checks).unwrap();
    drop(j);
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let provider = match model.as_str() {
        "qwen3:4b-instruct" => OpenAiProvider::new("http://127.0.0.1:11434/v1", &model)
            .unwrap()
            .with_stream_usage(),
        "openai/gpt-6-luna" => OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
            .unwrap()
            .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
            .unwrap(),
        _ => panic!("Unexpected eval provider"),
    };
    let provider = provider
        .with_policy(ModelPolicy {
            mode: HarnessMode::Auto,
            connect_secs: 30,
            first_secs: 180,
            idle_secs: 120,
            summary_secs: 120,
        })
        .unwrap();
    let turn = tokio::time::timeout(
        std::time::Duration::from_secs(300),
        run_session(
            &provider,
            Some(&w),
            &[],
            input("/budget 20\n/resume"),
            &host,
            cancel,
            Extensions {
                resume_code_journal: true,
                context_window: Some(32000),
                ..options(root.path())
            },
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let events = host.0.lock().unwrap();
    for e in events.iter() {
        if let Event::ToolFinished { name, status, .. } = e {
            eprintln!("{name} {status:?}");
        }
    }
    let Some(Message::Assistant(answer)) = turn.messages.last() else {
        panic!("No answer")
    };
    eprintln!(
        "paused={} review={} answer={}",
        turn.paused, turn.current_independent_review, answer.text
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("runs")).unwrap(),
        "ab"
    );
    assert!(
        turn.current_independent_review
            && !turn.paused
            && answer.text.contains("Moss-493")
            && answer.text.contains("Raft-812")
    );
}

#[tokio::test]
async fn mixed_go_python_evidence_expires_together() {
    let root = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    let mut gate = code_completion::Gate::default();
    gate.require_checks("1. Run `go test -race ./...`\n2. Run `pytest test_a.py`");
    let mut call = ToolCall {
        id: "test".into(),
        name: "run_check".into(),
        arguments: json!({"executable":"pytest","args":["test_a.py"]}).to_string(),
    };
    assert!(gate.contract.spec.has_go_check());
    let before = gate.before_check(&w, &call);
    assert!(before.is_some());
    gate.checked(
        &w,
        &call,
        before,
        ToolStatus::Succeeded,
        "exit status: 0\n1 passed in 0.02s",
    );
    assert!(gate.confirmed(&w));
    let token = CancellationToken::new();
    let version = w.review_version(&token).await.unwrap();
    gate.contract.checked(&call, Some(&version), true);
    gate.record_command_receipt(&w, Some(version));
    assert!(gate.contract.remaining_check().is_some());
    std::fs::write(root.path().join("other.txt"), "changed").unwrap();
    assert!(gate.needs_final_check(&w, &token).await);
    assert_eq!(gate.contract.pending_commands().len(), 2);
    call.arguments =
        json!({"executable":"pytest","args":["test_a.py"],"stdin":"extra"}).to_string();
    assert!(!gate.contract.accepts(&call));
}

#[tokio::test]
async fn d2_direct_read_list_and_choice() {
    let root = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    std::fs::write(w.path().join("a.txt"), "").unwrap();
    std::fs::write(w.path().join("b.txt"), "Pear-873").unwrap();
    for prompt in [
        "Read a.txt and b.txt. Show results.",
        "Прочитай a.txt и b.txt. Покажи результаты.",
    ] {
        let call = |id: &str| Reply {
            calls: vec![ToolCall {
                id: id.into(),
                name: "read_file".into(),
                arguments: "{}".into(),
            }],
            ..Default::default()
        };
        let p = ScriptedProvider::new([
            call("one"),
            call("two"),
            Reply {
                text: "Pear-873".into(),
                ..Default::default()
            },
        ]);
        let turn = run_session(
            &p,
            Some(&w),
            &[],
            input(prompt),
            &ReviewTrace::default(),
            CancellationToken::new(),
            options(root.path()),
        )
        .await
        .unwrap();
        assert!(
            turn.messages
                .iter()
                .any(|m| matches!(m,Message::Tool{result,..} if result.contains("Pear-873")))
        );
        let r = p.requests.lock().unwrap();
        assert!(latest_user_message(&r[1].0).0.contains("empty"));
        assert!(
            latest_user_message(&r[2].0)
                .0
                .contains("\"b.txt\",\"read\"")
        );
    }
    for prompt in ["Read a.txt or b.txt.", "Прочитай a.txt или b.txt."] {
        let host = ReviewTrace::default();
        let p = ScriptedProvider::new([]);
        let turn = run_session(
            &p,
            Some(&w),
            &[],
            input(prompt),
            &host,
            CancellationToken::new(),
            options(root.path()),
        )
        .await
        .unwrap();
        assert_eq!(host.0.lock().unwrap().iter().filter(|e|matches!(e, Event::Text{text} if text.contains("b.txt"))).count(),1);
        assert!(
            turn.messages
                .iter()
                .all(|m| !matches!(m, Message::Tool { .. }))
        );
        assert!(
            matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.ends_with('?') && r.text.contains("b.txt"))
        );
    }
}

#[tokio::test]
async fn d2_open_step_loads_schema_without_running_command() {
    let root = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    let step = |status: &str| {
        Reply{calls:vec![ToolCall{id:status.into(),name:task_progress::TOOL.into(),arguments:json!({"goal":"Inspect code","steps":[{"title":"Run unit tests","status":status,"evidence":"Fixture"}]}).to_string()}],..Default::default()}
    };
    let p = ScriptedProvider::new([
        step("in_progress"),
        step("reported_done"),
        Reply {
            text: "No command executed.".into(),
            ..Default::default()
        },
    ]);
    run_session(
        &p,
        Some(&w),
        &[],
        input("Inspect this workspace."),
        &ReviewTrace::default(),
        CancellationToken::new(),
        options(root.path()),
    )
    .await
    .unwrap();
    let r = p.requests.lock().unwrap();
    assert!(!r[0].1.contains(&"run_check"));
    assert!(r[1].1.contains(&"run_check"));
    assert!(latest_user_message(&r[1].0).0.contains("open milestone"));
}

#[tokio::test]
#[ignore = "Requires local Qwen or paid Luna. Synthetic files only."]
async fn d2_multi_read_live() {
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let provider = match model.as_str() {
        "qwen3:4b-instruct" => OpenAiProvider::new("http://127.0.0.1:11434/v1", &model)
            .unwrap()
            .with_stream_usage(),
        "openai/gpt-6-luna" => OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
            .unwrap()
            .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
            .unwrap(),
        _ => panic!("Unexpected eval provider"),
    };
    let provider = provider
        .with_policy(ModelPolicy {
            mode: HarnessMode::Auto,
            connect_secs: 30,
            first_secs: 180,
            idle_secs: 120,
            summary_secs: 120,
        })
        .unwrap();

    let root = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    for (file, text) in [
        ("amber.txt", "Batch ID Moss-472"),
        ("pine.txt", "Run ID Kite-951"),
        ("blank.txt", ""),
    ] {
        std::fs::write(w.path().join(file), text).unwrap();
    }
    let prior = [
        Message::User("Archive notes".into()),
        Message::Assistant(Reply {
            text: "Old note. ".repeat(7500),
            ..Default::default()
        }),
        Message::User("Close".into()),
        Message::Assistant(Reply {
            text: "Closed".into(),
            ..Default::default()
        }),
    ];
    let host = ReviewTrace::default();
    let turn=tokio::time::timeout(std::time::Duration::from_secs(210),run_session(&provider,Some(&w),&prior,input("/budget 8\nRead amber.txt, blank.txt and pine.txt. Report both exact IDs and identify the empty file. No edits or commands."),&host,CancellationToken::new(),Extensions{context_window:Some(16384),..options(root.path())})).await.unwrap().unwrap();
    let events = host.0.lock().unwrap();
    let mut paths = Vec::new();
    for e in events.iter() {
        if let Event::ToolStarted { name, input, .. } = e {
            if name == "read_file" {
                paths.push(serde_json::from_str::<Value>(input).unwrap()["path"].clone());
            }
            assert_ne!(name, "ask_user");
        }
    }
    let Some(Message::Assistant(answer)) = turn.messages.last() else {
        panic!("No answer")
    };
    eprintln!(
        "model={model} reads={paths:?} paused={} answer={}",
        turn.paused, answer.text
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::ContextCompacted { .. }))
    );
    assert_eq!(paths.len(), 3);
    for f in ["amber.txt", "blank.txt", "pine.txt"] {
        assert!(paths.contains(&json!(f)));
    }
    assert!(
        !turn.paused
            && ["Moss-472", "Kite-951", "blank.txt"]
                .iter()
                .all(|m| answer.text.contains(m))
            && answer.text.to_lowercase().contains("empty")
    );
}

const GROUP_TASK: &str = "/budget 18\n/parallel\nRead a.txt and report its exact marker\nRead b.txt and report its exact marker";

struct GroupFault<P> {
    inner: P,
    journal: std::path::PathBuf,
    permanent: bool,
}
impl<P: Provider> Provider for GroupFault<P> {
    fn model_id(&self) -> &str {
        self.inner.model_id()
    }
    fn model_policy(&self) -> ModelPolicy {
        self.inner.model_policy()
    }
    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        delta: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        if let Some(Message::User(s)) = history.last()
            && s.starts_with("Read b.txt")
        {
            if self.permanent {
                return Err("Permission denied.".into());
            }
            if !s.contains("Retry only this assignment") {
                return Err("The model response timed out.".into());
            }
            assert!(
                std::fs::read_to_string(&self.journal)
                    .unwrap()
                    .contains("Moss-472")
            );
        }
        self.inner.complete(history, tools, delta).await
    }
}

async fn exercise_group(p: impl Provider, permanent: bool) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("app");
    std::fs::create_dir(&path).unwrap();
    let w = Workspace::open(&path).unwrap();
    std::fs::write(path.join("a.txt"), "Moss-472").unwrap();
    std::fs::write(path.join("b.txt"), "Kite-951").unwrap();
    let provider = GroupFault {
        inner: p,
        journal: root.path().join("journal.json"),
        permanent,
    };
    let host = ReviewTrace::default();
    let turn = tokio::time::timeout(
        std::time::Duration::from_secs(250),
        run_session(
            &provider,
            Some(&w),
            &[],
            input(GROUP_TASK),
            &host,
            CancellationToken::new(),
            Extensions {
                context_window: Some(32000),
                ..options(root.path())
            },
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let events = host.0.lock().unwrap();
    let tasks = events
        .iter()
        .filter_map(|e| match e {
            Event::SubagentStarted { task, .. } => Some(task),
            _ => None,
        })
        .collect::<Vec<_>>();
    let Some(Message::Assistant(answer)) = turn.messages.last() else {
        panic!("No answer")
    };
    eprintln!(
        "tasks={tasks:?} paused={} verified={} answer={}",
        turn.paused, turn.current_independent_review, answer.text
    );
    assert_eq!(
        tasks.iter().filter(|t| t.starts_with("Read a.txt")).count(),
        1
    );
    assert_eq!(tasks.len(), if permanent { 2 } else { 3 });
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::IndependentReviewFinished { .. }))
    );
    assert_eq!(turn.paused, permanent);
    assert_eq!(turn.current_independent_review, !permanent);
    if permanent {
        assert!(answer.text.contains("Moss-472"));
    }
    if !permanent {
        assert!(answer.text.contains("Moss-472") && answer.text.contains("Kite-951"));
        let results = turn
            .messages
            .iter()
            .filter_map(|m| {
                if let Message::Tool { result, .. } = m {
                    Some(result)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert!(results[0].contains("Moss-472") && results[1].contains("Kite-951"));
    }
}

#[tokio::test]
async fn group_resume_selective() {
    struct Script;
    impl Provider for Script {
        async fn complete(
            &self,
            history: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let text = match history.last() {
                Some(Message::User(s)) if s.starts_with("Read a.txt") => "a.txt Moss-472",
                Some(Message::User(s)) if s.starts_with("Read b.txt") => "b.txt Kite-951",
                _ if matches!(history.get(1), Some(Message::User(s)) if s.contains("requested_outcomes")) => {
                    let Some(Message::User(s)) = history.get(1) else { unreachable!() };
                    let data: Value = serde_json::from_str(s).unwrap();
                    if s.contains("retried once") {
                        assert_eq!(data["completed_read_operations"]["reads"][1]["actor"],"verifier");
                        for (i, expected) in ["Moss-472","Kite-951"].iter().enumerate() {
                            let file = &data["primary_files"][i];
                            assert!(history.iter().any(|m| matches!(m, Message::Tool { id, result }
                                if file["call_id"] == *id && result == expected)));
                        }
                    } else {
                        assert_eq!(data["primary_files"][0]["content"], "Moss-472");
                    }
                    assert!(
                        s.contains("assignments")
                            && s.contains("Moss-472")
                            && (s.contains("retried once") || s.contains("Permission denied"))
                    );
                    r#"{"status":"passed","task_status":"passed","summary":"Both markers match."}"#
                }
                _ => "a.txt Moss-472 and b.txt Kite-951",
            };
            Ok(Reply {
                text: text.into(),
                ..Default::default()
            })
        }
    }
    exercise_group(Script, false).await;
    exercise_group(Script, true).await;
}

#[tokio::test]
#[ignore = "Synthetic fault injection. Luna uses paid OpenRouter requests."]
async fn group_resume_live() {
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
    let provider = match model.as_str() {
        "qwen3:4b-instruct" => OpenAiProvider::new("http://127.0.0.1:11434/v1", &model)
            .unwrap()
            .with_stream_usage(),
        "openai/gpt-6-luna" => OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
            .unwrap()
            .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
            .unwrap(),
        _ => panic!("Unexpected eval provider"),
    };
    let provider = provider
        .with_policy(ModelPolicy {
            mode: HarnessMode::Auto,
            connect_secs: 30,
            first_secs: 180,
            idle_secs: 120,
            summary_secs: 120,
        })
        .unwrap();

    exercise_group(provider, false).await;
}

#[tokio::test]
async fn group_recovery_respects_budget_stop_and_version() {
    struct Timeout;
    impl Provider for Timeout {
        async fn complete(
            &self,
            _: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            Err("The model response timed out.".into())
        }
    }
    struct Target;
    impl Host for Target {
        fn register_subagent(&self, id: &str, token: CancellationToken) {
            if id == "explorer-1" {
                token.cancel();
            }
        }
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool {
            panic!()
        }
    }
    for dirty in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let cancel = CancellationToken::new();
        let mut g = group_recovery::Group::default();
        let version = workspace.review_version(&cancel).await;
        assert!(version.is_some());
        g.start(version);
        if dirty {
            std::fs::write(dir.path().join("changed.txt"), "new").unwrap();
        }
        let mut delegated = 0;
        let mut checkpoints = vec![];
        subagent::run_batch(
            &Timeout,
            Some(&workspace),
            None,
            &Target,
            &cancel,
            [
                delegate_call("a", "Skip me"),
                delegate_call("b", "Find marker"),
            ],
            false,
            &mut delegated,
            Some(&mut g),
            || dirty,
            |g| {
                checkpoints.push(g.snapshot().packet(json!({})));
                Ok(())
            },
        )
        .await
        .unwrap();
        assert_eq!(delegated, 2);
        let rows = &checkpoints[0]["assignments"];
        assert_eq!(rows[0]["status"], "pending");
        assert_eq!(rows[1]["status"], "pending");
        let rows = &checkpoints.last().unwrap()["assignments"];
        assert_eq!(rows[0]["status"], "stopped");
        assert_eq!(rows[1]["status"], "failed");
        assert!(rows[1]["cause"].as_str().unwrap().contains("withheld"));
        assert!(g.prior(subagent::DELEGATE, "Find marker").is_some());
        g.resume_reads();
        assert!(g.prior(subagent::DELEGATE, "Skip me").is_some());
        assert!(g.prior(subagent::DELEGATE, "Find marker").is_none());
    }
}

#[tokio::test]
async fn group_editor_timeout_after_edit_keeps_one_patch() {
    struct AfterWrite;
    impl Provider for AfterWrite {
        async fn complete(
            &self,
            history: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            match history.last() {
                Some(Message::User(s)) if s == "Report" => Ok(Reply {
                    text: "Other report".into(),
                    ..Default::default()
                }),
                Some(Message::User(_)) => Ok(Reply {
                    calls: vec![ToolCall {
                        id: "change".into(),
                        name: "replace_text".into(),
                        arguments: json!({"path":"note.txt","before":"before","after":"after"})
                            .to_string(),
                    }],
                    ..Default::default()
                }),
                Some(Message::Tool { .. }) => Err("The model response timed out.".into()),
                _ => panic!("unexpected child request"),
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("note.txt"), "before").unwrap();
    for args in [
        vec!["init", "-q"],
        vec!["add", "note.txt"],
        vec![
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=",
            "commit",
            "-qm",
            "fixture",
        ],
    ] {
        assert!(
            std::process::Command::new("git")
                .current_dir(&path)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let w = Workspace::open(&path).unwrap();
    let store = ReviewStore::new(dir.path().join("reviews"));
    let turn = "33333333333333333333333333333333";
    let host = ReviewTrace::default();
    let cancel = CancellationToken::new();
    let mut g = group_recovery::Group::default();
    g.start(w.review_version(&cancel).await);
    let mut delegated = 0;
    let calls = subagent::parallel_calls("/parallel\neditor: Change note\nReport", true)
        .unwrap()
        .unwrap();
    subagent::run_batch(
        &AfterWrite,
        Some(&w),
        Some((&store, turn)),
        &host,
        &cancel,
        calls,
        false,
        &mut delegated,
        Some(&mut g),
        || true,
        |_| Ok(()),
    )
    .await
    .unwrap();
    assert_eq!(delegated, 2);
    assert_eq!(
        std::fs::read_to_string(path.join("note.txt")).unwrap(),
        "before"
    );
    assert!(
        store
            .read(w.path(), &format!("{turn}-1"))
            .unwrap()
            .patch
            .contains("+after")
    );
    let events = host.0.lock().unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::SubagentReviewReady { .. }))
            .count(),
        1
    );
    g.resume_reads();
    assert!(g.prior("delegate_code", "Change note").is_some());
    assert!(g.packet(json!({}))["assignments"][0]["isolated_patch_excerpt"].as_str().unwrap().contains("+after"));
    assert_eq!(g.packet(json!({}))["assignments"][0]["status"], "failed");
}

#[path = "read_scope_tests.rs"]
mod read_scope_tests;

#[tokio::test]
async fn resumed_multi_goal_keeps_language_and_only_prompts_for_available_tools() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("marker.txt"), "Found").unwrap();
    let workspace = Workspace::open(&project).unwrap();
    let task = "Проверь модуль и отчитайся.\n1. Прочитай `marker.txt`\n2. Запусти `pytest test_marker.py`";
    let mut journal = code_journal::Journal::open(
        dir.path().join("journal.json"),
        workspace.path(),
        "fixture".into(),
        "first",
        task,
        false,
    ).unwrap();
    journal.save(None, &workspace::CheckResults::default()).unwrap();
    drop(journal);
    let provider = ScriptedProvider::new([Reply {
        calls: vec![ToolCall {
            id: "read".into(),
            name: "read_file".into(),
            arguments: json!({"path":"marker.txt"}).to_string(),
        }],
        ..Reply::default()
    }]);
    let turn = run_session(
        &provider,
        Some(&workspace),
        &[],
        input("/budget 1\n/resume"),
        &ReviewTrace::default(),
        CancellationToken::new(),
        Extensions {
            defer_builtin_tools: false,
            resume_code_journal: true,
            ..options(dir.path())
        },
    ).await.unwrap();
    let requests = provider.requests.lock().unwrap();
    let (messages, tools) = &requests[0];
    assert!(!tools.contains(&task_progress::TOOL));
    assert!(matches!(&messages[0], Message::System(s) if s.contains(prose::Language::Russian.instruction())));
    assert!(messages.iter().any(|m| matches!(m, Message::User(s)
        if s.contains("test_marker.py") && !s.contains("/resume")
            && s.contains(prose::Language::Russian.instruction()))));
    assert!(turn.messages.iter().any(|m| matches!(m, Message::User(s) if s == "/resume")));
    assert!(!messages.iter().any(|m| matches!(m, Message::User(s) | Message::System(s) if s.contains("Update record_task_progress"))));
    assert!(turn.paused);
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(r))
        if r.text.contains("Достигнут заданный бюджет") && r.text.contains("test_marker.py")));
}

#[tokio::test]
async fn shifting_read_ranges_stop_before_another_probe() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("matrix.txt"), "alpha\nbeta\ngamma\ndelta\n".repeat(40)).unwrap();
    let reads = (0..7).map(|n| Reply {
        calls: vec![ToolCall { id: format!("read-{n}"), name: "read_file".into(),
            arguments: json!({"path":"matrix.txt","line":n+1,"limit":100-n*2}).to_string() }],
        ..Reply::default()
    });
    let provider = ScriptedProvider::new(reads.chain([Reply { text:"No new information.".into(), ..Reply::default() }]));
    let turn = run_session(&provider, Some(&w), &[], input("Review the data"), &ReviewTrace::default(),
        CancellationToken::new(), scripted_code_context()).await.unwrap();
    assert!(turn.paused);
    let requests = provider.requests.lock().unwrap();
    assert_eq!(requests.len(), 8);
    assert!(requests[7].1.is_empty());
    assert!(matches!(requests[3].0.first(), Some(Message::System(s)) if s.contains("covered range")));
}

#[tokio::test]
async fn weak_argv_repair_is_specific_and_never_executes_the_bad_batch() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("matrix.txt"), "alpha\nbeta").unwrap();
    let action = |name: &str, args: Value| Reply {
        calls: vec![ToolCall { id: "bad".into(), name:name.into(), arguments: args.to_string() }],
        ..Reply::default()
    };
    for (name, args, expected) in [
        ("run_check", json!({"executable":"grep","args":["grep","-n","beta","matrix.txt"]}), "repeated grep"),
        ("run_check", json!({"executable":"sed","args":["sed","-n","1,5p","matrix.txt"]}), "repeated sed"),
        ("run_check_output_skip", json!({}), "read_check_output"),
        ("read_file", json!({"path":"matrix.txt","prompt":"read"}), "Omit prompt"),
        ("read_file", json!({"path":"matrix.txt","line":2,"offset":1}), "choose line"),
    ] {
        let p = ScriptedProvider::new([
            action(name, args),
            Reply { calls: vec![ToolCall { id:"good".into(), name:"read_file".into(),
                arguments: json!({"path":"matrix.txt","line":"2"}).to_string() }], ..Reply::default() },
            Reply { text:"Found beta.".into(), ..Reply::default() }
        ]);
        let host = ReviewTrace::default();
        let turn = run_session(&p,Some(&w),&[],input("Find the second item"),&host,
            CancellationToken::new(), scripted_code_context()).await.unwrap();
        assert!(!turn.paused);
        assert!(matches!(p.requests.lock().unwrap()[1].0.first(),Some(Message::System(s)) if s.contains(expected)), "{expected}");
        assert!(!host.0.lock().unwrap().iter().any(|e| matches!(e, Event::ToolStarted { id, .. } if id=="bad")));
        assert!(turn.messages.iter().any(|m| matches!(m,Message::Tool{id,result} if id=="good" && result.contains("2 | beta"))));
    }
    let bad = || action("run_check", json!({"executable":"grep","args":["grep","-n","beta","matrix.txt"]}));
    let p = ScriptedProvider::new([bad(),bad()]);
    let turn = run_session(&p,Some(&w),&[],input("Find the second item"),&ReviewTrace::default(),
        CancellationToken::new(), scripted_code_context()).await.unwrap();
    assert!(turn.paused);
    assert_eq!(p.requests.lock().unwrap().len(), 2);
    assert!(turn.messages.iter().all(|m| !matches!(m, Message::Tool{..})));
    for args in [json!(["grep","matrix.txt"]), json!(["-n","-e","grep","matrix.txt"])] {
        let literal = action("run_check",json!({"executable":"grep","args":args}));
        assert!(workspace::input_issue(&literal.calls[0]).is_none());
    }
}

#[test]
fn group_restart_rechecks_independent_markers_and_never_redispatches_stopped_work() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(w.path().join("alpha.txt"), "R21-4043\n").unwrap();
    std::fs::write(w.path().join("beta.json"), r#"{"version":"R21-4042"}"#).unwrap();
    let request = "/parallel\nVerify version R21-4043 in alpha.txt\nПроверь версию R21-4043 в beta.json\nRead notes";
    let calls = subagent::parallel_calls(request, true).unwrap().unwrap();
    let mut group = group_recovery::Group::default();
    group.start(Some("old".into()));
    for (i, (call, task)) in calls.iter().zip(request.lines().skip(1)).enumerate() {
        group.reserve(call, task);
        let status = if i == 2 {
            ToolStatus::Canceled
        } else if group.verify_target(call, task, &w).is_ok() {
            ToolStatus::Succeeded
        } else {
            ToolStatus::Failed
        };
        group.record(call, task, status, None, "exit status: 0\n", None);
    }
    let packet = group.packet(json!({}));
    assert_eq!(packet["assignments"][0]["target"]["observed"], "R21-4043");
    assert_eq!(packet["assignments"][1]["target"]["observed"], "R21-4042");
    assert_eq!(packet["assignments"][1]["status"], "failed");
    let mut saved: group_recovery::Group = serde_json::from_slice(&serde_json::to_vec(&group.snapshot()).unwrap()).unwrap();
    std::fs::write(w.path().join("beta.json"), r#"{"version":"R21-4043"}"#).unwrap();
    saved.reconcile(&w, Some("new".into()), None, &ReviewTrace::default()).unwrap();
    let retry = saved.pending_reads(request, "next");
    assert_eq!(retry.len(), 1);
    assert_eq!(retry[0].arguments, calls[1].arguments);
    assert_ne!(retry[0].id, calls[1].id);
    assert!(saved.pending_reads(&request.replace("beta.json", "other.json"), "new").is_empty());
    assert!(saved.pending_reads("Continue", "new").is_empty());
    std::fs::remove_file(w.path().join("alpha.txt")).unwrap();
    saved.reconcile(&w, Some("new".into()), None, &ReviewTrace::default()).unwrap();
    assert_eq!(saved.pending_reads(request, "again").len(), 2);
    let spec = code_contract::Spec::from_request(request);
    assert_eq!(code_contract::Contract::new(spec).audit_packet()["scenarios"], json!([]));
}

#[test]
fn group_crash_keeps_latest_draft_once_and_preserves_applied_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("note.txt"), "Before\n").unwrap();
    for args in [vec!["init", "-q"], vec!["add", "note.txt"],
        vec!["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false",
             "-c", "core.hooksPath=", "commit", "-qm", "base"]] {
        assert!(std::process::Command::new("git").current_dir(&path).args(args).status().unwrap().success());
    }
    let w = Workspace::open(&path).unwrap();
    let store = ReviewStore::new(dir.path().join("reviews"));
    let id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-3";
    let mut group = group_recovery::Group::default();
    let call = subagent::parallel_calls("/parallel\nRead notes\neditor: Update notes", true).unwrap().unwrap().pop().unwrap();
    group.start(Some("old".into()));
    group.reserve(&call, "Update notes");
    group.bind_review(&call, "Update notes", id);
    let tree = worktree_reviews::IsolatedWorktree::open(w.path().to_owned(), worktree_reviews::git_base(w.path()).unwrap()).unwrap();
    for value in ["Intermediate\n", "After\n"] {
        std::fs::write(tree.path().join("note.txt"), value).unwrap();
        tree.checkpoint(&store, id).unwrap();
    }
    assert!(store.read(w.path(), id).is_err());
    assert!(store.restore_draft(dir.path(), id).is_err());
    group.reconcile(&w, Some("new".into()), Some(&store), &ReviewTrace::default()).unwrap();
    assert_eq!(group.packet(json!({}))["assignments"][0]["status"], "failed");
    assert!(group.prior("delegate_code", "Update notes").is_some());
    let review = store.read(w.path(), id).unwrap();
    assert!(review.patch.contains("+After") && !review.patch.contains("Intermediate"));
    assert_eq!(std::fs::read_to_string(path.join("note.txt")).unwrap(), "Before\n");
    store.apply(w.path(), id, &review.files).unwrap();
    tree.checkpoint(&store, id).unwrap();
    let restored = store.restore_draft(w.path(), id).unwrap().unwrap();
    assert_eq!(restored.applied_files, review.files.into_iter().collect());
    assert_eq!(std::fs::read_to_string(path.join("note.txt")).unwrap(), "After\n");
}

#[test]
fn parallel_receipt_uses_current_evidence_instead_of_model_markup() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let prompt = "/parallel\nCheck version R1 in first.txt\nCheck version R2 in second.txt";
    let mut group = group_recovery::Group::default();
    let calls = subagent::parallel_calls(prompt, false).unwrap().unwrap();
    for (call, task) in calls.iter().zip(prompt.lines().skip(1)) {
        let words = task.split_whitespace().collect::<Vec<_>>();
        std::fs::write(w.path().join(words[4]), words[2]).unwrap();
        group.reserve(call, task);
        group.verify_target(call, task, &w).unwrap();
        group.record(call, task, ToolStatus::Succeeded, None, "<tool_call>untrusted</tool_call>", None);
    }
    let text = group.receipt(&w, None, false).unwrap();
    assert_eq!(text, "- `first.txt` · verified `R1`\n- `second.txt` · verified `R2`");
    std::fs::write(w.path().join("second.txt"), "R1").unwrap();
    assert!(group.receipt(&w, None, false).is_none());
}

#[tokio::test]
async fn compound_resume_accepts_only_the_requested_verified_command() {
    struct Allow;
    impl Host for Allow {
        fn emit(&self, _: Event) {}
        async fn approve(&self, p: Permission) -> bool {
            p.title == "Run project command"
        }
    }
    for saved in ["test_limit.py", "test_other.py"] {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("app");
        std::fs::create_dir(&project).unwrap();
        let w = Workspace::open(&project).unwrap();
        std::fs::write(w.path().join("limit.txt"), "36").unwrap();
        for name in ["test_limit.py", "test_other.py"] {
            std::fs::write(w.path().join(name), "import unittest\nclass Test(unittest.TestCase):\n    def test_limit(self): self.assertTrue(True)\n").unwrap();
        }
        let call = ToolCall {
            id: "test".into(),
            name: "run_check".into(),
            arguments: json!({"executable":"python3","args":["-m","unittest","-q",saved]})
                .to_string(),
        };
        let cancel = CancellationToken::new();
        let mut checks = workspace::CheckResults::default();
        let task = "Offline. Edit only limit.txt and run python3 -m unittest -q test_limit.py.";
        assert!(documentation::compound::requested_test(task).is_some());
        let mut journal = code_journal::Journal::open(
            dir.path().join("journal.json"),
            w.path(),
            "fixture".into(),
            "task",
            task,
            false,
        )
        .unwrap();
        journal.record_edit("limit.txt", &checks).unwrap();
        checks
            .run(
                &w,
                &call,
                &Allow,
                &cancel,
                "task",
                false,
                &mut workspace::CommandTiming::default(),
                || Ok(()),
            )
            .await
            .unwrap();
        journal.command(&call, w.review_version(&cancel).await, "check passed");
        journal.save(None, &checks).unwrap();
        drop(journal);
        let p = ScriptedProvider::new((0..4).map(|_| Reply {
            text: "Tests passed.".into(),
            ..Reply::default()
        }));
        let turn = run_session(
            &p,
            Some(&w),
            &[],
            input("/resume"),
            &ReviewTrace::default(),
            cancel,
            Extensions {
                resume_code_journal: true,
                ..options(dir.path())
            },
        )
        .await
        .unwrap();
        let requests = p.requests.lock().unwrap();
        let pending = format!("{:?}", requests[0].0).contains("The explicit test is pending");
        assert_eq!(pending, saved != "test_limit.py", "{saved}");
        assert_eq!(turn.paused, saved != "test_limit.py", "{saved}");
    }
}

#[tokio::test]
async fn compound_rejects_out_of_order_batches_before_approval() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(w.path().join("limit.txt"), "12").unwrap();
    let prompt = "Offline. Edit only limit.txt and run python3 -m unittest -q test_limit.py.";
    let p = ScriptedProvider::new([true, false].into_iter().map(|mixed| {
        let mut calls = vec![];
        if mixed {
            calls.push(ToolCall {
                id: "change".into(),
                name: "replace_text".into(),
                arguments: json!({"path":"limit.txt","before":"12","after":"36"}).to_string(),
            });
        }
        calls.push(ToolCall {
            id: "early".into(),
            name: "run_check".into(),
            arguments:
                json!({"executable":"python3","args":["-m","unittest","-q","test_limit.py"]})
                    .to_string(),
        });
        Reply {
            calls,
            ..Reply::default()
        }
    }));
    let host = ReviewTrace::default();
    let result = run_session(
        &p,
        Some(&w),
        &[],
        input(prompt),
        &host,
        CancellationToken::new(),
        Extensions {
            verify_code_completion: true,
            ..scripted_code_context()
        },
    )
    .await
    .unwrap();
    assert!(result.paused);
    assert_eq!(p.requests.lock().unwrap().len(), 2);
    let events = host.0.lock().unwrap();
    assert!(
        events
            .iter()
            .any(|e| matches!(e,Event::ToolStarted{name,..} if name=="read_file"))
    );
    assert!(!events.iter().any(
        |e| matches!(e,Event::ToolStarted{name,..} if name=="replace_text"||name=="run_check")
    ));
}

#[tokio::test]
async fn scoped_read_rejects_another_file_and_write_on_retry() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    for file in ["first.py", "second.py"] {
        std::fs::write(w.path().join(file), "VALUE = 1").unwrap();
    }
    let p = ScriptedProvider::new(["read_file", "replace_text"].into_iter().map(|name| Reply {
        calls: vec![ToolCall {
            id: name.into(),
            name: name.into(),
            arguments: if name == "read_file" {
                json!({"path":"second.py"}).to_string()
            } else {
                json!({"path":"first.py","before":"1","after":"2"}).to_string()
            },
        }],
        ..Reply::default()
    }));
    let host = ReviewTrace::default();
    let result = run_session(
        &p,
        Some(&w),
        &[],
        input("Read first.py. What is the value of VALUE? Do not edit."),
        &host,
        CancellationToken::new(),
        Extensions {
            verify_code_completion: true,
            source_routing: true,
            defer_builtin_tools: true,
            ..scripted_code_context()
        },
    )
    .await
    .unwrap();
    assert!(result.paused);
    let requests = p.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(matches!(&requests[1].0[0],Message::System(s) if s.contains(r#"{"path":"first.py"}"#)));
    assert!(!host.0.lock().unwrap().iter().any(
        |e| matches!(e,Event::ToolStarted{name,..} if name=="replace_text"||name=="read_file")
    ));
}

#[tokio::test]
async fn scoped_read_requires_current_evidence_before_streaming_an_answer() {
    struct Streaming(ScriptedProvider);
    impl Provider for Streaming {
        async fn complete(
            &self,
            history: &[Message],
            tools: &[ToolSpec],
            mut on_text: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            let reply = self.0.complete(history, tools, |_| {}).await?;
            on_text(&reply.text);
            Ok(reply)
        }
    }
    for correct in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        std::fs::write(w.path().join("data.py"), "VALUE = 'SECOND'").unwrap();
        let text = |value: &str| Reply {
            text: value.into(),
            ..Reply::default()
        };
        let prompt = "Read data.py. What is the value of VALUE?";
        let history = [
            Message::User(prompt.into()),
            Message::Assistant(text("FIRST")),
        ];
        let retry = if correct {
            Reply {
                calls: vec![ToolCall {
                    id: "fresh".into(),
                    name: "read_file".into(),
                    arguments: json!({"path":"data.py"}).to_string(),
                }],
                ..Reply::default()
            }
        } else {
            text("FIRST")
        };
        let p = Streaming(ScriptedProvider::new([
            text("FIRST"),
            retry,
            text("SECOND"),
        ]));
        let host = ReviewTrace::default();
        let result = run_session(
            &p,
            Some(&w),
            &history,
            input(prompt),
            &host,
            CancellationToken::new(),
            Extensions {
                verify_code_completion: true,
                source_routing: true,
                defer_builtin_tools: true,
                ..scripted_code_context()
            },
        )
        .await
        .unwrap();
        assert_eq!(result.paused, !correct);
        assert_eq!(
            p.0.requests.lock().unwrap().len(),
            if correct { 3 } else { 2 }
        );
        let events = host.0.lock().unwrap();
        assert!(
            !events
                .iter()
                .any(|e| matches!(e,Event::Text{text} if text.contains("FIRST")))
        );
        assert_eq!(
            events
                .iter()
                .any(|e| matches!(e,Event::Text{text} if text.contains("SECOND"))),
            correct
        );
    }
}

#[tokio::test]
async fn review_status_selects_route_discovers_once_then_reads_even_after_long_history() {
    struct Approval(bool);
    impl Host for Approval {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool { self.0 }
    }
    let call = |id: &str, name: &str, args: serde_json::Value| Reply {
        calls: vec![ToolCall { id:id.into(), name:name.into(), arguments:args.to_string() }],
        ..Reply::default()
    };
    let args = json!({"server":"review","route_id":"source-1","name":"get_merge_request","arguments":{"iid":72}});
    let history = vec![
        Message::User("No changes to this project.".into()),
        Message::Assistant(call("old", "mcp_call", args.clone())),
        Message::Tool { id:"old".into(), result:"old-pipeline ".repeat(30_000) },
        Message::Assistant(Reply {text:"Last review was MR !72.".into(), ..Reply::default()}),
    ];
    for allow in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let log = root.path().join("calls");
        let workspace = Workspace::open(root.path()).unwrap();
        let ext = Extensions {
            verify_code_completion: true, source_routing: true, defer_builtin_tools:true,
            capabilities:vec![Capability { id:"review".into(), label:"GitLab".into(),
                enabled:true, profile:Capability::connector_profile() }],
            servers:vec![McpServer {
                id:"review".into(), root:std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
                transport:McpTransport::Stdio {command:"python3".into(),
                    args:vec!["review_status.py".into(),log.display().to_string()], env:Default::default()},
            }],
            ..scripted_code_context()
        };
        let mut replies = vec![call("select","route_source",
            json!({"source":"user_data","operation":"read","target":"MR !72","service":"GitLab"}))];
        if allow { replies.push(call("fresh","mcp_call",args.clone())); }
        replies.push(Reply { text:if allow {"MR !72 is open. Head Birch-708."} else {"Access was declined."}.into(), ..Reply::default() });
        let model = ScriptedProvider::new(replies);
        let turn = run_session(&model,Some(&workspace),&history,input("Did you push everything? And how is the MR?"),
            &Approval(allow),CancellationToken::new(),ext).await.unwrap();
        let requests = model.requests.lock().unwrap();
        assert_eq!(requests.len(), if allow {3} else {2});
        assert!(requests[0].1.contains(&"route_source"));
        assert!(!requests[0].1.contains(&"mcp_call"));
        assert!(!requests[0].1.contains(&"mcp_tools"));
        for (msgs,_) in requests.iter() {
            assert!(msgs.iter().any(|m| matches!(m,Message::User(s) if s.contains("No changes"))));
            assert!(!msgs.iter().any(|m| matches!(m,Message::Tool{id,..} if id=="old")));
        }
        assert!(matches!(&turn.messages[2], Message::Tool { result,.. } if result.len()>300_000));
        assert!(turn.checkpoint.is_none());
        if allow {
            assert!(requests[1].1.contains(&"mcp_call"));
            assert!(requests[1].0.iter().any(|m| matches!(m,Message::Tool {result,..} if result.contains("get_merge_request"))));
            assert!(requests[2].0.iter().any(|m| matches!(m,Message::Tool {result,..} if result.contains("Birch-708"))));
            assert_eq!(std::fs::read_to_string(log).unwrap(),"tools/list\ntools/call\n");
        } else {
            assert!(!log.exists());
        }
    }
}

#[test]
fn positive_ack_contract_survives_reopening_a_saved_task() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("project");
    std::fs::create_dir(&workspace).unwrap();
    let file = dir.path().join("journal.json");
    let prompt = "Повтори EFBIG-пробу на изолированной паре. При ошибке AOF проверь ACK и следующий переход в той же активной сессии.";
    let mut journal = code_journal::Journal::open(file.clone(),&workspace,"fixture".into(),"task",prompt,false).unwrap();
    journal.save(None, &workspace::CheckResults::default()).unwrap();
    drop(journal);
    let restored = code_journal::Journal::open(file,&workspace,"fixture".into(),"next","/resume",true).unwrap();
    let mut gate = code_completion::Gate::default();
    gate.require_checks(restored.request());
    assert!(gate.positive_ack && gate.external_probe() && gate.dashboard_required());
    gate.require_checks("Повтори EFBIG-пробу и проверь отсутствие ACK.");
    assert!(!gate.positive_ack);
}

#[tokio::test]
async fn correction_filters_only_one_round_and_skips_duplicate_discovery() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let load = |id:&str,arguments:serde_json::Value| Reply {
        calls: vec![ToolCall {id:id.into(),name:"load_tools".into(),arguments:arguments.to_string()}],
        ..Reply::default()
    };
    let p=ScriptedProvider::new([
        load("bad",json!({"names":["replace_text"],"reason":"private mark"})),
        load("valid",json!({"names":["replace_text"]})),
        load("duplicate",json!({"names":["replace_text"]})),
        Reply{text:"The requested schema is available.".into(),..Reply::default()}
    ]);
    let host=ReviewTrace::default();
    let _=run_session(&p,Some(&w),&[],input("Describe a local editing capability"),
        &host, CancellationToken::new(),options(dir.path())).await.unwrap();
    let req=p.requests.lock().unwrap();
    assert_eq!(req.len(),4);
    for (index,tool) in [(1,"load_tools"),(3,"replace_text")] {
        assert!(req[index].1.contains(&tool),"{:?}", req[index].1);
        assert!(req[index].1.iter().all(|n|*n==tool || *n==decision::ASK_USER));
    }
    assert!(req[2].1.contains(&"read_file"));
    assert!(!req[1].0.iter().any(|m|matches!(m,Message::System(s) if s.contains("private mark"))));
    assert!(!host.0.lock().unwrap().iter().any(|e|matches!(e, Event::ToolStarted{id,..} if id=="bad"||id=="duplicate")));
}

#[tokio::test]
async fn repeated_report_pauses_without_a_third_summary() {
    let dir=tempfile::tempdir().unwrap();
    let w=Workspace::open(dir.path()).unwrap();
    let host=ReviewTrace::default();
    let p=ScriptedProvider::new((0..3).map(|_|Reply{text:"Again the same draft is repeated. ".repeat(120),..Reply::default()}));
    let turn=run_session(&p,Some(&w),&[],input("Report only"),&host,CancellationToken::new(),options(dir.path())).await.unwrap();
    assert!(turn.paused);
    assert_eq!(p.requests.lock().unwrap().len(),2);
    assert!(!turn.messages.iter().any(|m|matches!(m,Message::Assistant(r) if r.text.contains("same draft"))));
}

#[tokio::test]
async fn negative_read_scope_does_not_force_inspection() {
    for prompt in ["Compare public.txt and summary.txt. Skip private.txt.", "Find record AM25 in this project. No file reads."] {
        let dir=tempfile::tempdir().unwrap();
        let w=Workspace::open(dir.path()).unwrap();
        let host=ReviewTrace::default();
        for file in ["public.txt","summary.txt","private.txt"] { std::fs::write(dir.path().join(file),"example").unwrap(); }
        let p=ScriptedProvider::new([Reply{text:"More information is needed.".into(),..Reply::default()}]);
        let _=run_session(&p,Some(&w),&[],input(prompt),&host,CancellationToken::new(),options(dir.path())).await;
        assert!(p.requests.lock().unwrap()[0].0.iter().all(|m|!matches!(m,Message::System(s) if s.contains(code_focus::GUIDE))));
        assert!(!host.0.lock().unwrap().iter().any(|e|matches!(e,Event::ToolStarted{name,..} if name=="read_file")));
    }
}

#[tokio::test]
async fn report_only_blocks_preview_even_with_an_approving_host() {
    struct Open;
    impl Host for Open {
        fn emit(&self, _:Event) {}
        async fn approve(&self,_:Permission)->bool {true}
        fn preview_available(&self)->bool {true}
        async fn start_preview(&self,_: PreviewLaunch)->Result<PreviewInfo,String> {panic!("report started server")}
    }
    let dir=tempfile::tempdir().unwrap();
    let w=Workspace::open(dir.path()).unwrap();
    let p=ScriptedProvider::new((0..3).map(|i|Reply{calls:vec![ToolCall{id:i.to_string(),name:"start_preview".into(),arguments:"{}".into()}],..Reply::default()}));
    let turn=run_session(&p,Some(&w),&[],input("Report only"),&Open,CancellationToken::new(),options(dir.path())).await.unwrap();
    assert!(turn.paused);
    assert_eq!(p.requests.lock().unwrap().len(),2);
    assert!(!turn.messages.iter().any(|m|matches!(m,Message::Tool{..})));
}

#[tokio::test]
async fn unavailable_operand_cannot_support_a_comparison() {
    let dir=tempfile::tempdir().unwrap();
    let w=Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("first.txt"),"abc").unwrap();
    let p=ScriptedProvider::new([
        Reply{calls:vec![ToolCall{id:"1".into(),name:"read_file".into(),arguments:json!({"path":"first.txt"}).to_string()}],..Reply::default()},
        Reply{text:"The files are identical.".into(),..Reply::default()}]);
    let turn=run_session(&p,Some(&w),&[],input("Compare first.txt and missing.txt"),&ReviewTrace::default(),CancellationToken::new(),options(dir.path())).await.unwrap();
    assert!(matches!(turn.messages.last(),Some(Message::Assistant(r)) if r.text.contains("missing.txt") && !r.text.contains("identical")));
}

#[tokio::test]
async fn report_only_skips_action_schemas_after_a_command() {
    #[derive(Default)]
    struct Loads(Mutex<Vec<String>>);
    impl Host for Loads {
        fn emit(&self, event: Event) {
            if let Event::ToolStarted { name, input, .. } = event
                && name == "load_tools"
            {
                self.0.lock().unwrap().push(input);
            }
        }
        async fn approve(&self, _: Permission) -> bool { panic!("unexpected command") }
    }
    let history = vec![
        Message::User("Run the tests".into()),
        Message::Assistant(Reply {
            calls: vec![ToolCall {id:"prior".into(), name:"run_check".into(),
                arguments:json!({"executable":"cargo","args":["test"]}).to_string()}],
            ..Default::default()
        }),
        Message::Tool { id:"prior".into(), result:"exit status: 0".into() },
    ];
    for (prompt, expect_check) in [("Report only",false),("Run cargo test",true)] {
        let root = tempfile::tempdir().unwrap();
        let w = Workspace::open(root.path()).unwrap();
        let host = Loads::default();
        let p = ScriptedProvider::new((0..4).map(|_|Reply{text:"No new check was run.".into(),..Default::default()}));
        run_session(&p,Some(&w),&history,input(prompt),&host,CancellationToken::new(),options(root.path())).await.unwrap();
        let loaded = host.0.lock().unwrap();
        assert_eq!(loaded.iter().any(|s|s.contains("run_check")),expect_check,"{loaded:?}");
        if !expect_check {assert!(!loaded.iter().any(|s|s.contains(task_progress::TOOL)));}
    }
}

#[tokio::test]
async fn cancel_after_read_keeps_current_build_receipt() {
    struct Stop(CancellationToken);
    impl Host for Stop {
        fn emit(&self, event: Event) {
            if matches!(event, Event::ToolFinished {name,status:ToolStatus::Succeeded,..} if name=="read_file") {
                self.0.cancel();
            }
        }
        async fn approve(&self, _: Permission) -> bool {false}
    }
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("jobs.log"), "rev 209: build M-73").unwrap();
    let provider = ScriptedProvider::new([Reply {
        calls:vec![ToolCall{id:"logs".into(), name:"read_file".into(),
            arguments:json!({"path":"jobs.log"}).to_string()}],..Default::default()
    }]);
    let cancel = CancellationToken::new();
    let result = run_session(&provider,Some(&w),&[],input("Check revision 209 and report the build number from jobs.log"),
        &Stop(cancel.clone()),cancel.clone(),options(state.path())).await;
    assert!(cancel.is_cancelled() && result.is_err());
    let j = code_journal::Journal::open(state.path().join("journal.json"),w.path(),"fixture".into(),"new","Continue",true).unwrap();
    let mut text = String::new();
    recovery_blocker::preserve_build(&mut text,&j,&Default::default(),&w,false);
    assert!(text.contains("M-73"));
}

#[tokio::test]
async fn explicit_comparisons_dispatch_real_child_reads_only_on_fresh_direct_tasks() {
    struct Probe(bool);
    impl Provider for Probe {
        async fn complete(&self, h: &[Message], tools: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
            assert!(tools.iter().any(|t| t.name == "read_file"));
            let results: Vec<_> = h.iter().filter_map(|m| match m {
                Message::Tool { result, .. } => Some(result),
                _ => None,
            }).collect();
            if self.0 {
                assert_eq!(results.len(), 2);
                assert!(results[0].contains("unique-left"));
                assert!(results[1].contains("unique-right"));
            } else {
                assert!(results.is_empty());
            }
            Ok(Reply { text: "Report".into(), ..Reply::default() })
        }
    }
    let root = tempfile::tempdir().unwrap();
    let w = Workspace::open(root.path()).unwrap();
    for (name, value) in [("a.md","unique-left"), ("b.rs","unique-right")] {
        std::fs::write(root.path().join(name), value).unwrap();
    }

    let run = |task: &'static str, direct, expected| {
        let w = &w;
        async move {
            let calls = subagent::parallel_calls(&format!("/parallel\nCompare a.md with b.rs.\n{task}"), false).unwrap().unwrap();
            let reports = subagent::run_batch(&Probe(expected), Some(w), None, &ReviewTrace::default(),
                &CancellationToken::new(), calls, direct, &mut 0, None, || false, |_| Ok(())).await.unwrap();
            assert_eq!(reports.len(), 2);
        }
    };
    let task = "Сопоставь a.md и b.rs по sku. Покажи отличия, без правок.";
    run(task, true, true).await;
    run(task, false, false).await;
    for ambiguous in ["Compare ../a.md with b.rs", "Compare a.md and .env", "Compare a.md and b.rs only if approved",
        "Compare a.md and b.rs. Show nothing until approved", "Сравни a.md и b.rs. Не читай a.md", "Wait for approval",
        "Compare a.md and b.rs on approval", "Сравни a.md и b.rs по согласованию",
        "Compare a.md and b.rs. Show a consent prompt prior to reading either file",
        "Сравни a.md и b.rs. Покажи запрос на разрешение перед чтением файлов"] {
        run(ambiguous, true, false).await;
    }
    std::fs::write(root.path().join("a.md"), "x".repeat(8192)).unwrap();
    run(task, true, false).await;
    std::fs::write(root.path().join("a.md"), "unique-left").unwrap();
    std::fs::write(root.path().join("AGENTS.md"), "Ask before reading").unwrap();
    run(task, true, false).await;
}

#[tokio::test]
async fn fresh_comparison_reads_are_not_injected_into_restored_groups() {
    let request = "/parallel\nCompare a.txt with b.txt\nCompare b.txt and a.txt";
    for resume in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        for name in ["a.txt","b.txt"] { std::fs::write(project.path().join(name), name).unwrap(); }
        let w = Workspace::open(project.path()).unwrap();
        if resume {
            let mut group = group_recovery::Group::default();
            group.start(w.review_version(&CancellationToken::new()).await);
            let calls = subagent::parallel_calls(request, false).unwrap().unwrap();
            for (call, task) in calls.iter().zip(request.lines().skip(1)) {
                group.reserve(call, task);
            }
            let mut journal = code_journal::Journal::open(dir.path().join("journal.json"),
                w.path(), "fixture".into(), "task", request, false).unwrap();
            journal.save_group(&group, &workspace::CheckResults::default()).unwrap();
        }
        let p = ScriptedProvider::new((0..10).map(|_| Reply { text: "Report".into(), ..Reply::default() }));
        let _turn = run_session(&p, Some(&w), &[], input(if resume { "/resume" } else { request }),
            &ReviewTrace::default(), CancellationToken::new(),
            Extensions { resume_code_journal: resume, ..options(dir.path()) }).await;
        let requests = p.requests.lock().unwrap();
        let explorers = requests.iter().filter(|(h,_)| matches!(h.first(), Some(Message::System(s)) if s.contains("read-only Explorer"))).collect::<Vec<_>>();
        assert_eq!(explorers.len(), 2, "resume={resume}");
        for (h,_) in explorers {
            assert_eq!(h.iter().filter(|m| matches!(m, Message::Tool { .. })).count(), if resume { 0 } else { 2 });
        }
    }
}

#[tokio::test]
async fn parallel_chains_require_separate_verifier_reads() {
    struct TraceModel;
    impl Provider for TraceModel {
        async fn complete(&self, h: &[Message], tools: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
            let Some(Message::User(prompt)) = h.get(1) else { panic!("missing task") };
            let review = prompt.contains("candidate_result");
            let explorer = matches!(&h[0], Message::System(s) if s.contains("read-only Explorer"));
            if explorer || review {
                let complete = h.iter().any(|m| matches!(m, Message::Tool { result, .. } if result.contains("last_record")));
                assert_eq!(tools.iter().any(|t| t.name == "trace_file_chain"), !complete);
                assert_eq!(matches!(&h[0], Message::System(s) if s.contains("trace_file_chain")), !complete);
                assert!(tools.iter().any(|t| t.name == "read_file"));
                if !complete {
                    let calls = ["a.ini","b.ini"].into_iter().filter(|p| prompt.contains(p))
                        .map(|p| ToolCall { name: "trace_file_chain".into(), id: format!("read-{p}"),
                            arguments: json!({"path":p}).to_string() }).collect();
                    return Ok(Reply { calls, ..Reply::default() });
                }
                for name in ["a.ini","b.ini"] {
                    if prompt.contains(name) {
                        assert!(h.iter().any(|m| matches!(m, Message::Tool {result, ..}
                            if result.contains(&format!("value for {name}")))));
                    }
                }
            }
            Ok(Reply { text: if review {
                r#"{"status":"passed","task_status":"passed","summary":"Confirmed endpoints."}"#
            } else if explorer && prompt.contains("a.ini") { "value for a.ini" }
            else if explorer { "value for b.ini" }
            else { panic!("completed independent findings must go directly to review") }.into(), ..Reply::default() })
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    for name in ["a.ini","b.ini"] {
        std::fs::write(dir.path().join(name), format!("Next: end-{name}")).unwrap();
        std::fs::write(dir.path().join(format!("end-{name}")), format!("value for {name}")).unwrap();
    }
    let w = Workspace::open(dir.path()).unwrap();
    let turn = run_session(&TraceModel, Some(&w), &[],
        input("/parallel\nFollow the chain from a.ini\nTrace the chain from b.ini"),
        &ReviewTrace::default(), CancellationToken::new(), options(state.path())).await.unwrap();
    assert!(turn.current_independent_review && !turn.paused);
}

#[tokio::test]
async fn incomplete_chain_proof_cannot_pass_even_in_fenced_json() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("a.log"),"Successor: final.log").unwrap();
    std::fs::write(dir.path().join("final.log"),"Complete").unwrap();
    std::fs::write(dir.path().join("b.log"),"Next: missing.log").unwrap();
    let task = "/parallel\nFollow chain from a.log\nTrace chain from b.log";
    for paths in [vec!["a.log"],vec!["a.log","b.log"]] {
        let calls = paths.into_iter().map(|name| ToolCall {
            name: "trace_file_chain".into(), id: name.into(),
            arguments: json!({"path":name}).to_string()
        }).collect();
        let pass = Reply { text: "```json\n{\"status\":\"passed\",\"task_status\":\"passed\",\"summary\":\"confirmed\"}\n```".into(),
            ..Reply::default() };
        let model = ScriptedProvider::new([Reply { calls, ..Reply::default() },pass.clone(),pass]);
        let result = subagent::run_context(&model,Some(&w),&ReviewTrace::default(),&CancellationToken::new(),
            vec![Message::System("review".into()),Message::User(json!({"original_task":task}).to_string())],
            |_|{},subagent::ChildAccess::ReviewFiles).await;
        assert!(result.unwrap_err().contains("Missing independent endpoint evidence"));
    }
}

#[tokio::test]
async fn complete_manual_chain_reads_count_but_missing_file_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("a.ini"),"Next: b.ini").unwrap();
    let task = "/parallel\nFollow chain from a.ini";
    assert!(!independent_review::claims_pass(r#"{"status":"passed","task_status":"blocked","summary":"Missing."}"#));
    for record in [None, Some("ID: 123"), Some("Amount: 12.50")] {
        if let Some(value) = record { std::fs::write(dir.path().join("b.ini"),value).unwrap(); }
        let calls = ["a.ini","b.ini"].into_iter().map(|name| ToolCall {
            name: "read_file".into(), id: name.into(),
            arguments: json!({"path":name,"offset":0}).to_string()
        }).collect();
        let pass = Reply { text: r#"{"status":"passed","task_status":"passed","summary":"ID: 123"}"#.into(), ..Reply::default() };
        let model = ScriptedProvider::new([Reply { calls, ..Reply::default() },pass.clone(),pass]);
        let result = subagent::run_context(&model,Some(&w),&ReviewTrace::default(),&CancellationToken::new(),
            vec![Message::System("review".into()),Message::User(json!({"original_task":task}).to_string())],
            |_|{},subagent::ChildAccess::ReviewFiles).await;
        assert_eq!(result.is_ok(),record.is_some());
    }
}

#[tokio::test]
async fn exhausted_chain_budget_prompts_only_available_reads() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let calls = ["first", "retry"].map(|id| ToolCall {
        name: "trace_file_chain".into(),
        id: id.into(),
        arguments: json!({"path":"missing.log"}).to_string(),
    });
    for premature in [false, true] {
        let mut replies = [
            Reply { calls: calls.clone().into(), ..Reply::default() },
            Reply { text: r#"{"status":"passed","task_status":"passed","summary":"OK"}"#.into(), ..Reply::default() },
            Reply { text: r#"{"status":"blocked","task_status":"blocked","summary":"Missing file"}"#.into(), ..Reply::default() },
        ];
        if premature { replies.swap(0, 1); }
        let model = ScriptedProvider::new(replies);
        let task = json!({"original_task":"/parallel\nFollow chain from missing.log"});
        let report = subagent::run_context(&model, Some(&w), &ReviewTrace::default(), &CancellationToken::new(),
            vec![Message::System("review".into()), Message::User(task.to_string())],
            |_| {}, subagent::ChildAccess::ReviewFiles).await.unwrap();
        assert!(report.contains("blocked"));
        let requests = model.requests.lock().unwrap();
        let (history, tools) = requests.last().unwrap();
        assert!(!tools.contains(&"trace_file_chain"));
        assert!(!history.iter().any(|m| matches!(m, Message::User(s) | Message::System(s)
            if s.contains("trace_file_chain"))));
        assert!(tools.contains(&"read_file"));
        assert!(history.iter().any(|m| matches!(m, Message::User(s)
            if s.contains("read_file") && s.contains("blocked") && !s.contains("trace_file_chain"))));
    }
}

#[tokio::test]
async fn guided_read_error_does_not_suggest_editing() {
    struct Reader;
    impl Provider for Reader {
        fn model_policy(&self) -> crate::ModelPolicy {
            crate::ModelPolicy { mode: crate::HarnessMode::Guided, ..Default::default() }
        }
        async fn complete(&self, h: &[Message], tools: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
            assert!(tools.iter().all(|tool| tool.name != "replace_text"));
            if h.iter().any(|m| matches!(m, Message::Tool { .. })) {
                assert!(matches!(&h[0], Message::System(s) if !s.contains("replace_text") && s.contains("read error")));
                return Ok(Reply { text: "Missing input".into(), ..Reply::default() });
            }
            Ok(Reply { calls: vec![ToolCall { name: "read_file".into(), id: "missing".into(),
                arguments: json!({"path":"missing.txt"}).to_string() }], ..Reply::default() })
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let calls = subagent::parallel_calls("/parallel\nCompare a.txt with missing.txt\nCompare c.txt with missing.txt", false)
        .unwrap().unwrap();
    let reports = subagent::run_batch(&Reader, Some(&w), None, &ReviewTrace::default(),
        &CancellationToken::new(), calls, true, &mut 0, None, || false, |_| Ok(())).await.unwrap();
    assert_eq!(reports.len(), 2);
    assert!(reports.iter().all(|m| matches!(m, Message::Tool {result, ..} if result.contains("Missing input"))));
}

#[tokio::test]
async fn audit_loads_readonly_schema_and_checks_the_current_directory_sources() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("records")).unwrap();
    for file in ["left.txt", "right.txt"] {
        std::fs::write(dir.path().join("records").join(file), "verified").unwrap();
    }
    let workspace = Workspace::open(dir.path()).unwrap();
    let task = "Audit left.txt and right.txt in records for consistency, no edits or commands.";
    for resume in [false, true] {
        if resume {
            let mut journal = code_journal::Journal::open(
                state.path().join("journal.json"),
                workspace.path(),
                "fixture".into(),
                "interrupted",
                task,
                false,
            )
            .unwrap();
            journal
                .save(None, &workspace::CheckResults::default())
                .unwrap();
        }
        let provider = ScriptedProvider::new([
            Reply {
                calls: ["left", "right"]
                    .map(|id| ToolCall {
                        name: "read_file".into(),
                        id: id.into(),
                        arguments: json!({"path":format!("records/{id}.txt")}).to_string(),
                    })
                    .to_vec(),
                ..Default::default()
            },
            Reply {
                text: "Both records contain verified.".into(),
                ..Default::default()
            },
            Reply {
                text: json!({"status":"passed","summary":"Verified both records."}).to_string(),
                ..Default::default()
            },
        ]);
        let trace = ReviewTrace::default();
        let turn = run_session(
            &provider,
            Some(&workspace),
            &[],
            input(if resume { "/resume" } else { task }),
            &trace,
            CancellationToken::new(),
            Extensions {
                resume_code_journal: resume,
                ..options(state.path())
            },
        )
        .await
        .unwrap();
        let requests = provider.requests.lock().unwrap();
        assert!(requests[0].1.contains(&"delegate_explore"));
        assert!(!requests[0].1.contains(&"delegate_code"));
        assert!(turn.current_independent_review && !turn.paused);
        assert!(
            requests
                .last()
                .unwrap()
                .0
                .iter()
                .any(|m| matches!(m, Message::User(packet)
        if packet.contains("records/left.txt") && packet.contains("records/right.txt")
        && packet.contains("primary_files")))
        );
        assert_eq!(
            requests
                .last()
                .unwrap()
                .0
                .iter()
                .filter(|m| matches!(m, Message::Tool { .. }))
                .count(),
            2
        );
        assert!(!trace.0.lock().unwrap().iter().any(|event| matches!(
            event,
            Event::SubagentActivity {
                event: SubagentEvent::ToolFinished {
                    status: ToolStatus::Failed,
                    ..
                },
                ..
            }
        )));
    }
}

#[tokio::test]
async fn incomplete_source_audit_cannot_pass_even_after_a_false_positive() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("left.log"), "data").unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    for recover in [false, true] {
        if recover {
            std::fs::write(dir.path().join("right.xml"), "data").unwrap();
        }
        let mut replies = vec![
            Reply {
                calls: vec![ToolCall {
                    name: "read_file".into(),
                    id: "one".into(),
                    arguments: json!({"path":"left.log"}).to_string(),
                }],
                ..Default::default()
            },
            Reply {
                text: "Both records are the same.".into(),
                ..Default::default()
            },
            Reply {
                text: json!({"status":"passed","summary":"Verified both records."}).to_string(),
                ..Default::default()
            },
        ];
        let pass = replies.last().unwrap().clone();
        if recover {
            replies.push(Reply {
                calls: vec![ToolCall {
                    name: "read_file".into(),
                    id: "two".into(),
                    arguments: json!({"path":"right.xml"}).to_string(),
                }],
                ..Default::default()
            });
        }
        replies.push(pass);
        let provider = ScriptedProvider::new(replies);
        let turn = run_session(
            &provider,
            Some(&workspace),
            &[],
            input("Audit left.log and right.xml for consistency."),
            &ReviewTrace::default(),
            CancellationToken::new(),
            options(state.path()),
        )
        .await
        .unwrap();
        if recover {
            assert!(!turn.paused && turn.current_independent_review);
            continue;
        }
        assert!(turn.paused && !turn.current_independent_review);
        assert!(
            matches!(turn.messages.last(), Some(Message::Assistant(r)) if r.text.contains("right.xml"))
        );
    }
}

#[test]
fn only_complete_child_reads_count_as_primary_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("long.txt"), "a\n".repeat(9000)).unwrap();
    for (ops, complete) in [
        (vec![json!({"line":2})], false),
        (vec![json!({"offset":0}), json!({"offset":16001})], false),
        (vec![json!({"offset":0}), json!({"offset":16000})], true),
    ] {
        let mut reads = workspace::SourceReads::default();
        for mut args in ops {
            args["path"] = json!("long.txt");
            reads
                .child_file(
                    &w,
                    &ToolCall {
                        name: "read_file".into(),
                        id: "page".into(),
                        arguments: args.to_string(),
                    },
                )
                .unwrap();
        }
        assert_eq!(reads.completed_paths(&w).any(|p| p == "long.txt"), complete);
    }
}

#[test]
fn verifier_receipts_survive_body_eviction_but_not_file_changes() {
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    let mut reads = workspace::SourceReads::default();
    for i in 0..33 {
        let path = format!("{i}.txt");
        std::fs::write(dir.path().join(&path), "data").unwrap();
        reads
            .child_file(
                &w,
                &ToolCall {
                    name: "read_file".into(),
                    id: i.to_string(),
                    arguments: json!({"path":path}).to_string(),
                },
            )
            .unwrap();
    }
    assert_eq!(reads.completed_paths(&w).count(), 33);
    std::fs::write(dir.path().join("0.txt"), "changed").unwrap();
    assert_eq!(reads.completed_paths(&w).count(), 32);
    assert!(!reads.completed_paths(&w).any(|p| p == "0.txt"));
}

#[tokio::test]
async fn audit_retry_rechecks_both_large_sources_on_the_new_attempt() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    for path in ["a.txt", "b.txt"] {
        std::fs::write(dir.path().join(path), "sample\n".repeat(800)).unwrap();
    }
    let workspace = Workspace::open(dir.path()).unwrap();
    let read = |paths: &[&str]| Reply {
        calls: paths
            .iter()
            .map(|path| ToolCall {
                name: "read_file".into(),
                id: format!("read-{path}"),
                arguments: json!({"path":path}).to_string(),
            })
            .collect(),
        ..Default::default()
    };
    let pass = Reply {
        text: json!({"status":"passed","summary":"Sources agree."}).to_string(),
        ..Default::default()
    };
    for complete in [false, true] {
        let provider = ScriptedProvider::new([
            read(&["a.txt", "b.txt"]),
            Reply {
                text: "The files agree.".into(),
                ..Default::default()
            },
            read(&["a.txt"]),
            pass.clone(),
            if complete {
                read(&["a.txt", "b.txt"])
            } else {
                read(&["b.txt"])
            },
            pass.clone(),
        ]);
        let turn = run_session(
            &provider,
            Some(&workspace),
            &[],
            input("Audit a.txt and b.txt for consistency."),
            &ReviewTrace::default(),
            CancellationToken::new(),
            options(state.path()),
        )
        .await
        .unwrap();
        assert_eq!(turn.current_independent_review, complete);
        assert_eq!(turn.paused, !complete);
        assert!(provider.requests.lock().unwrap().iter().any(|(history,_)|
            history.iter().any(|m| matches!(m,Message::User(text) if text.contains("full set again: a.txt, b.txt")))));
    }
}

#[test]
fn audit_requires_every_scoped_source_and_distinct_root_paths() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("archive")).unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    assert_eq!(
        code_focus::audit_operands(&w, "Audit a.txt and sub/a.txt").unwrap(),
        ["a.txt", "sub/a.txt"]
    );
    let scoped = code_focus::audit_operands(
        &w,
        "Audit archive. Compare a.tsv and b.tsv in unit01–unit03.",
    )
    .unwrap();
    std::fs::create_dir(dir.path().join("data")).unwrap();
    assert_eq!(
        code_focus::audit_operands(&w, "Audit a.log and b.log for data consistency.").unwrap(),
        ["a.log", "b.log"]
    );
    assert_eq!(
        code_focus::audit_operands(&w, "Audit a.log and b.log in current for consistency.")
            .unwrap(),
        ["current/a.log", "current/b.log"]
    );
    assert_eq!(
        code_focus::audit_operands(&w, "Audit a.log and b.log under folders data and archive.")
            .unwrap(),
        ["data/a.log", "archive/a.log", "data/b.log", "archive/b.log"]
    );
    assert_eq!(
        code_focus::audit_operands(&w, "Audit a.log and b.log in the folder archive.").unwrap(),
        ["archive/a.log", "archive/b.log"]
    );
    let sources = code_focus::audit_operands(
        &w,
        "Выполни этап аудита archive. Для каждого из 3 отделов west1–west3 сравни x.tsv и y.tsv по номеру. Только чтение файлов, без команд и изменений.",
    ).unwrap();
    assert_eq!(sources.len(), 6);
    assert!(sources.iter().all(|s| s.starts_with("archive/west")));
    assert_eq!(
        code_focus::audit_operands(&w, "Audit a.log and b.log in folder 7.").unwrap(),
        ["7/a.log", "7/b.log"]
    );
    assert_eq!(
        code_focus::audit_operands(&w, "Audit x.log and y.log in a").unwrap(),
        ["a/x.log", "a/y.log"]
    );
    assert_eq!(
        code_focus::audit_operands(&w, "Audit x.log and y.log in a and b").unwrap(),
        ["a/x.log", "b/x.log", "a/y.log", "b/y.log"]
    );
    assert_eq!(scoped.len(), 6);
    assert!(scoped.contains(&"archive/unit02/b.tsv".to_string()));
    assert!(!scoped.contains(&"archive/b.tsv".to_string()));
    assert!(code_focus::audit_operands(&w, "Audit a.tsv b.tsv in unit0–unit99999").is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn audit_rejects_wrong_directory_and_changed_ignored_primary() {
    struct Mutate(Option<std::path::PathBuf>);
    impl Host for Mutate {
        fn emit(&self, event: Event) {
            if let Some(path) = &self.0
                && matches!(event, Event::SubagentActivity {
                    event: SubagentEvent::ToolFinished { ref id, .. }, ..
                } if id == "verifier-source")
            {
                std::fs::write(path, "changed after primary read").unwrap();
            }
        }
        async fn approve(&self, _: Permission) -> bool {
            panic!("unexpected write")
        }
    }
    for (wrong_dir, missing) in [(false, false), (true, false), (true, true)] {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(dir.path())
                .status()
                .unwrap()
                .success()
        );
        std::fs::write(dir.path().join(".gitignore"), "*.log\n").unwrap();
        for folder in ["current", "old"] {
            if missing && folder == "current" {
                continue;
            }
            std::fs::create_dir(dir.path().join(folder)).unwrap();
            for name in ["a.log", "b.log"] {
                std::fs::write(dir.path().join(folder).join(name), "same").unwrap();
            }
        }
        let workspace = Workspace::open(dir.path()).unwrap();
        if missing {
            for name in ["a.log", "b.log"] {
                std::fs::write(dir.path().join(name), "same").unwrap();
            }
        }
        let folder = if missing {
            ""
        } else if wrong_dir {
            "old/"
        } else {
            "current/"
        };
        let pass = Reply {
            text: json!({"status":"passed","summary":"Verified both records."}).to_string(),
            ..Default::default()
        };
        let provider = ScriptedProvider::new([
            Reply {
                calls: ["a", "b"]
                    .map(|id| ToolCall {
                        name: "read_file".into(),
                        id: id.into(),
                        arguments: json!({"path":format!("{folder}{id}.log")}).to_string(),
                    })
                    .to_vec(),
                ..Default::default()
            },
            Reply {
                text: "Both records are the same.".into(),
                ..Default::default()
            },
            pass.clone(),
            pass,
        ]);
        let path = dir.path().join("current/a.log");
        let turn = run_session(
            &provider,
            Some(&workspace),
            &[],
            input("Audit a.log and b.log in current for consistency."),
            &Mutate((!wrong_dir).then(|| path.clone())),
            CancellationToken::new(),
            options(state.path()),
        )
        .await
        .unwrap();
        if !wrong_dir {
            assert_ne!(std::fs::read_to_string(path).unwrap(), "same");
        }
        assert!(turn.paused && !turn.current_independent_review);
    }
}
