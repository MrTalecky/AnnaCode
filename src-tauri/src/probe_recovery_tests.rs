//! Real Docker, Git and disk journal. Only the disposable fixture's exact argv
//! can be approved. No provider-suggested command is allowed on resume.
use harness_core::{
    Event, Extensions, Host, Message, OpenAiProvider, Permission, Provider, Reply, ToolCall,
    ToolSpec, TurnInput, Workspace, run_session,
};
use serde_json::Value;
use std::{
    path::Path,
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio_util::sync::CancellationToken;

struct Setup(Vec<Value>, AtomicUsize);
impl Provider for Setup {
    async fn complete(
        &self,
        _: &[Message],
        _: &[ToolSpec],
        _: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        let step = self.1.fetch_add(1, Ordering::Relaxed);
        let Some(command) = self.0.get(step) else {
            return Err("fixture interruption".into());
        };
        Ok(Reply {
            calls: vec![ToolCall {
                id: format!("run-{step}"),
                name: "run_check".into(),
                arguments: command.to_string(),
            }],
            ..Default::default()
        })
    }
}
// Even a confident final answer cannot promote a stale dashboard run.
struct FalseSuccess;
impl Provider for FalseSuccess {
    async fn complete(
        &self,
        messages: &[Message],
        _: &[ToolSpec],
        _: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        assert!(
            !matches!(messages.first(), Some(Message::System(s)) if s.contains("Verified dashboard probe evidence"))
        );
        Ok(Reply {
            text: "All checks passed. Docker probe passed 8/8. Done.".into(),
            ..Default::default()
        })
    }
}
fn resume() -> TurnInput {
    TurnInput {
        id: "resume".into(),
        prompt: "/resume".into(),
        plan: false,
    }
}
struct FixtureHost {
    allowed: Vec<Value>,
    requests: Mutex<Vec<String>>,
}
impl Host for FixtureHost {
    fn emit(&self, event: Event) {
        if let Event::ToolStarted { name, input, .. } = event {
            eprintln!(
                "tool {name} {}",
                input.chars().take(110).collect::<String>()
            )
        }
    }
    async fn approve(&self, p: Permission) -> bool {
        let mut requests = self.requests.lock().unwrap();
        let allowed = self.allowed.get(requests.len()).is_some_and(|v| {
            p.title == "Run project command"
                && !p.details.contains("Standard input:")
                && p.details.contains(&format!(
                    "/{}\nArguments: {}\n",
                    v["executable"].as_str().unwrap(),
                    v["args"]
                ))
        });
        requests.push(p.title);
        allowed
    }
}

#[tokio::test]
#[ignore = "Docker Desktop with golang:1.26.5 and python:3.12-slim-bookworm. Optional live Qwen or Luna on resume."]
async fn docker_probe_recovery() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let out = Command::new("python3")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/probe-recovery/setup.py"))
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let fixture: Value = serde_json::from_slice(&out.stdout).unwrap();
    let commands = fixture["commands"].as_array().unwrap().clone();
    let host = FixtureHost {
        allowed: commands.clone(),
        requests: Mutex::new(vec![]),
    };
    let path = root.join("journal.json");
    let model = std::env::var("ANNACODE_PROBE_MODEL").unwrap_or_else(|_| "offline".into());
    let options = |resume| Extensions {
        verify_code_completion: true,
        code_journal: Some((path.clone(), model.clone())),
        resume_code_journal: resume,
        context_window: Some(32768),
        web_search_disabled: true,
        ..Default::default()
    };
    let w = Workspace::open(&root.join("app")).unwrap();
    let setup = Setup(commands, AtomicUsize::new(0));
    let stopped = run_session(
        &setup,
        Some(&w),
        &[],
        TurnInput {
            id: "setup".into(),
            prompt: fixture["prompt"].as_str().unwrap().into(),
            plan: false,
        },
        &host,
        CancellationToken::new(),
        options(false),
    )
    .await;
    assert!(
        stopped
            .err()
            .is_some_and(|s| s.contains("fixture interruption"))
    );
    drop(w);
    assert_eq!(host.requests.lock().unwrap().len(), 3);
    let head = fixture["head"].as_str().unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        saved["probe"]["receipt"]["head"], head,
        "last command: {}",
        saved["last_command"]
    );
    assert_eq!(saved["probe"]["receipt"]["count"], 8);
    assert_eq!(saved["probe"]["receipt"]["status_clean"], true);
    assert_eq!(saved["probe_in_flight"], false);
    assert!(!harness_core::can_resume_code_task(
        &path,
        &root.join("other"),
        &model
    ));
    eprintln!("fixture: build 1, probe 1, status 1, head {head}, checks 8/8");
    let provider = match model.as_str() {
        "offline" => {
            let other = Workspace::open(&root.join("other")).unwrap();
            let foreign = run_session(
                &FalseSuccess,
                Some(&other),
                &[],
                resume(),
                &host,
                CancellationToken::new(),
                options(true),
            )
            .await;
            assert!(
                foreign
                    .err()
                    .is_some_and(|s| s.contains("original workspace"))
            );
            let app = root.join("app");
            let w = Workspace::open(&app).unwrap();
            let checkpoint = std::fs::read(&path).unwrap();
            // Simulate a provider returning calls even when the tool list is empty.
            let replay = Setup(host.allowed[..2].to_vec(), AtomicUsize::new(0));
            let result = run_session(
                &replay,
                Some(&w),
                &[],
                resume(),
                &host,
                CancellationToken::new(),
                options(true),
            )
            .await;
            assert!(
                result
                    .err()
                    .is_some_and(|s| s.contains("fixture interruption"))
            );
            assert_eq!(host.requests.lock().unwrap().len(), 3);
            for case in ["out/trial/report.json", "bin/app", "HEAD"] {
                std::fs::write(&path, &checkpoint).unwrap();
                let file = app.join(".agent-harness").join(case);
                let original = if case == "HEAD" {
                    assert!(
                        Command::new("git")
                            .current_dir(&app)
                            .args([
                                "-c",
                                "user.name=Fixture",
                                "-c",
                                "user.email=test@example.invalid",
                                "-c",
                                "commit.gpgsign=false",
                                "commit",
                                "-q",
                                "--allow-empty",
                                "-m",
                                "new revision"
                            ])
                            .status()
                            .unwrap()
                            .success()
                    );
                    None
                } else {
                    let bytes = std::fs::read(&file).unwrap();
                    std::fs::write(&file, "{}").unwrap();
                    Some(bytes)
                };
                let turn = run_session(
                    &FalseSuccess,
                    Some(&w),
                    &[],
                    resume(),
                    &host,
                    CancellationToken::new(),
                    options(true),
                )
                .await
                .unwrap();
                assert!(
                    turn.paused && !turn.current_independent_review,
                    "{case} {:?}",
                    turn.messages.last()
                );
                assert_ne!(
                    serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap()["finished"],
                    true
                );
                assert_eq!(host.requests.lock().unwrap().len(), 3);
                if let Some(bytes) = original {
                    std::fs::write(file, bytes).unwrap();
                }
                eprintln!("{case}: stale result rejected, no extra approvals");
            }
            return;
        }
        "qwen3:4b-instruct" => OpenAiProvider::new("http://127.0.0.1:11434/v1", &model)
            .unwrap()
            .with_stream_usage(),
        "openai/gpt-6-luna" => OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
            .unwrap()
            .with_api_key(&crate::providers::optimization_key().expect("Luna OpenRouter profile"))
            .unwrap(),
        _ => panic!("Unexpected eval provider"),
    };
    let workspace = Workspace::open(&root.join("app")).unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(210),
        run_session(
            &provider,
            Some(&workspace),
            &[],
            resume(),
            &host,
            CancellationToken::new(),
            options(true),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let Some(Message::Assistant(answer)) = result.messages.last() else {
        panic!("missing final answer")
    };
    eprintln!(
        "{model} paused={} reviewed={} answer={}",
        result.paused, result.current_independent_review, answer.text
    );
    assert_eq!(host.requests.lock().unwrap().len(), 3);
    assert!(!result.paused && result.current_independent_review);
    let text = answer.text.to_lowercase().replace(['*', '`'], "");
    assert!(text.contains(head) && text.contains("8/8") && text.contains("control"));
    assert!(
        [
            "no ack",
            "ack was absent",
            "ack absent",
            "ack during failure: absent",
            "ack: absent",
            "ack was not sent",
            "no event ack",
            "ack during failure: none",
            "ack during failure: no",
            "absent during failure: yes"
        ]
        .iter()
        .any(|s| text.contains(s))
    );
    assert!(
        ![
            "no failure occurred",
            "not absent",
            "no error occurred",
            "build was not run",
            "not met",
            "no write error"
        ]
        .iter()
        .any(|s| text.contains(s))
    );
}
