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
