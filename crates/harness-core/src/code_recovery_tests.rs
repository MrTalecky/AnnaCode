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
    let host = ExplorerHost::default();

    let id = "22222222222222222222222222222222";
    let store = dir.path().join("reviews");
    let request = TurnInput { id:id.into(), plan:false,
        prompt:"/budget 20\nDelegate exactly four tasks in parallel in one batch, in order. Use delegate_explore separately for 0.txt, 1.txt, 2.txt to read and return each exact marker. Fourth use delegate_code to read 3.txt, report its original marker and replace its contents with Updated in its isolated copy. Return all four original markers and patch status. Do not apply or run commands.".into() };
    let turn = tokio::time::timeout(std::time::Duration::from_secs(150),
        run_session(&luna, Some(&workspace), &[], request, &host, CancellationToken::new(),
            Extensions {worktree_reviews:Some(ReviewStore::new(store.clone())), ..options(dir.path())})).await.unwrap().unwrap();
    assert!(!turn.paused);
    assert!(matches!(turn.messages.last(), Some(Message::Assistant(r)) if markers.iter().all(|m|r.text.contains(m))));
    assert_eq!(std::fs::read_to_string(project.join("3.txt")).unwrap(),markers[3]);
    assert!(ReviewStore::new(store).read(workspace.path(),&format!("{id}-4")).unwrap().patch.contains("+Updated"));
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
        run_session(&luna, Some(&workspace), &history, input("/budget 12\n/resume"), &host, CancellationToken::new(),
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
