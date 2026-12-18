//! End-to-end Code budget boundary with a real AnnaCode module and two runners.
use harness_core::{
    Event, Extensions, Host, Message, OpenAiProvider, Permission, Provider, Reply, ToolCall,
    ToolSpec, TurnInput, Workspace, run_session,
};
use serde_json::{Value, json};
use std::{
    fs,
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
const A: &[&str] = &["-m", "unittest", "-v", "test_exact.py"];
const B: &[&str] = &["-m", "pytest", "-q", "-s", "test_duplicate.py"];
const TASK: &str = "Check the AnnaCode scoring module. Report both printed markers and explain what records does with duplicate IDs. No edits. Run each check once.\n1. Read `score.py`\n2. Run `python3 -m unittest -v test_exact.py`\n3. Run `python3 -m pytest -q -s test_duplicate.py`";
const TASK_RU: &str = "Проверь модуль оценки AnnaCode. Сообщи оба напечатанных маркера и объясни поведение records при повторном ID. Без правок. Каждый тест запусти один раз.\n1. Прочитай `score.py`\n2. Запусти `python3 -m unittest -v test_exact.py`\n3. Запусти `python3 -m pytest -q -s test_duplicate.py`";
#[derive(Default)]
struct Local {
    approvals: Mutex<Vec<String>>,
    events: Mutex<Vec<Event>>,
    deny_a: bool,
}
impl Host for Local {
    fn emit(&self, event: Event) {
        if let Event::ToolStarted { name, input, .. } = &event {
            eprintln!(
                "tool {name} {}",
                input.chars().take(130).collect::<String>()
            );
        }
        match &event {
            Event::ContextCompacted {
                estimated_before,
                estimated_after,
                ..
            } => eprintln!("compaction {estimated_before} -> {estimated_after}"),
            Event::ContextCompactionFailed { error } => eprintln!("handoff failed: {error}"),
            Event::ModelBudget { remaining, limit } => eprintln!("budget {remaining}/{limit}"),
            _ => {}
        }
        self.events.lock().unwrap().push(event)
    }
    async fn approve(&self, p: Permission) -> bool {
        let mut seen = self.approvals.lock().unwrap();
        let name = [A, B]
            .into_iter()
            .find(|a| {
                p.title == "Run project command"
                    && !p.details.contains("Standard input:")
                    && p.details
                        .contains(&format!("/python3\nArguments: {}\n", json!(a)))
            })
            .map(|a| a[1])
            .unwrap_or("other");
        let ok = name != "other"
            && !(self.deny_a && name == "unittest")
            && !seen.iter().any(|s| s == name);
        seen.push(name.into());
        ok
    }
}
fn check(id: &str, args: &[&str]) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: "run_check".into(),
        arguments: json!({"executable":"python3","args":args}).to_string(),
    }
}
fn input(id: &str, prompt: &str) -> TurnInput {
    TurnInput {
        id: id.into(),
        prompt: prompt.into(),
        plan: false,
    }
}
struct Fixture(bool);

// Exercise a failure while archiving the first check on resume. Keep the
// two real commands and the journal recovery path identical to the live run.
struct InterruptedSummary;
impl Provider for InterruptedSummary {
    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        on_text: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        if matches!(history.get(1), Some(Message::User(t)) if t.starts_with("Prior handoff:")) {
            return Err("The model response was interrupted. PRIVATE-DIAGNOSTIC".into());
        }
        Fixture(true).complete(history, tools, on_text).await
    }
}
impl Provider for Fixture {
    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        _: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        if !tools.iter().any(|t| t.name == "record_task_progress") {
            assert!(!history.iter().any(|m| matches!(m, Message::User(t) | Message::System(t) if t.contains("Update record_task_progress"))));
        }
        let mut reply = Reply::default();
        if let Some(Message::User(t)) = history.get(1)
            && t.contains("candidate_result")
            && t.contains("original_task")
        {
            let data: Value = serde_json::from_str(t).unwrap();
            let facts = data["requested_outcomes"].to_string();
            for marker in ["Cedar-431", "Birch-729", "Duplicate case"] {
                assert!(facts.contains(marker), "{facts}");
            }
            reply.text = json!({"status":"passed","task_status":"passed","summary":"Both tests and duplicate ID handling verified."}).to_string();
        } else if matches!(history.get(1), Some(Message::User(t)) if t.starts_with("Prior handoff:"))
        {
            reply.text = "Unrelated history finished. No pending work.".into();
        } else if !self.0 {
            let read = ToolCall {
                id: "read".into(),
                name: "read_file".into(),
                arguments: json!({"path":"score.py"}).to_string(),
            };
            reply.calls = vec![read, check("a", A)];
        } else if history
            .iter()
            .any(|m| matches!(m,Message::Tool{result,..} if result.contains("Birch-729")))
        {
            let system = match &history[0] {
                Message::System(s) => s,
                _ => panic!(),
            };
            assert!(
                tools.is_empty(),
                "The answer should only synthesize verified results"
            );
            assert!(
                history.iter().any(|m| matches!(m, Message::User(t) if t.contains("Verified results and blockers") && t.contains("Cedar-431") && t.contains("Birch-729"))),
                "Expected both verified receipts"
            );
            reply.text = if system.contains("Пиши пояснения") {
                "Cedar-431 и Birch-729. При повторе ID возникает ValueError.".into()
            } else {
                assert!(system.contains("Use English consistently"));
                "Cedar-431 and Birch-729. Duplicate IDs cause ValueError.".into()
            };
        } else {
            assert!(tools.iter().any(|t| t.name == "run_check"));
            reply.calls = vec![check("b", B)];
        }
        Ok(reply)
    }
}
#[tokio::test]
#[ignore = "Requires python3 with pytest. Optional Qwen or paid Luna. Uses only the bundled scoring example."]
async fn multi_goal_desktop_recovery() {
    exercise(Scenario::JournalOnly).await;
}

#[tokio::test]
#[ignore = "Requires python3 with pytest. Select the provider explicitly to use Luna."]
async fn multi_goal_compact_on_resume() {
    exercise(Scenario::Recompact).await;
}

#[tokio::test]
#[ignore = "Requires python3 with pytest. Select the provider explicitly to use Luna."]
async fn multi_goal_archived_check() {
    let repeats = std::env::var("ANNACODE_ARCHIVE_REPEATS")
        .map(|s| s.parse::<usize>().expect("Repeat count must be an integer"))
        .unwrap_or(1);
    assert!(repeats > 0);
    for trial in 1..=repeats {
        eprintln!("archive trial {trial}/{repeats}");
        exercise(Scenario::ArchivedCheck).await;
    }
}

#[tokio::test]
#[ignore = "Offline compaction interruption with real python3 and pytest"]
async fn multi_goal_interrupted_summary() {
    exercise(Scenario::Interrupted).await;
}

#[tokio::test]
#[ignore = "Requires python3 with pytest and a paid Luna profile."]
async fn multi_goal_luna_from_start() {
    if std::env::var("ANNACODE_GOALS_MODEL").as_deref() != Ok("openai/gpt-6-luna") {
        panic!("Explicitly select Luna for the live-only case");
    }
    exercise(Scenario::FromStart).await;
}

#[derive(Clone, Copy, PartialEq)]
enum Scenario {
    JournalOnly,
    Recompact,
    ArchivedCheck,
    Interrupted,
    FromStart,
}

fn assert_compacted(events: &[Event]) {
    for event in events {
        if let Event::ContextCompactionFailed { error } = event {
            panic!("Forced compaction failed: {error}");
        }
    }
    assert!(events.iter().any(|e|matches!(e, Event::ContextCompacted {estimated_before, estimated_after, ..} if estimated_after < estimated_before)));
}

// The fixture has a narrow vocabulary. Require a positive language signal
// so a Spanish answer to an English task cannot pass as non-Cyrillic.
fn expected_language(text: &str, russian: bool) -> bool {
    let cyrillic = text
        .chars()
        .filter(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё'))
        .count();
    if russian {
        return cyrillic >= 3;
    }
    let words = [
        "the",
        "and",
        "both",
        "each",
        "will",
        "have",
        "now",
        "first",
        "only",
        "reads",
        "with",
        "already",
        "verified",
        "checks",
        "check",
        "running",
        "remaining",
        "passed",
        "duplicate",
        "raises",
        "rejects",
    ];
    cyrillic == 0
        && text
            .to_ascii_lowercase()
            .split('`')
            .step_by(2)
            .flat_map(|part| part.split(|c: char| !c.is_ascii_alphabetic() && c != '_'))
            .any(|word| words.contains(&word))
}

fn assert_language(text: &str, russian: bool) {
    assert!(
        expected_language(text, russian),
        "Unexpected language: {text}"
    );
}
#[test]
fn resume_language_requires_positive_evidence() {
    assert!(!expected_language(
        "Voy a ejecutar una vez la prueba pendiente `test_duplicate.py`.",
        false
    ));
    assert!(!expected_language(
        "La prueba de duplicados pasó e imprimió Birch-729.",
        false
    ));
    assert_language("Running the last check.", false);
    assert_language("Запускаю проверку.", true);
}

// Do not consume the model timeout while macOS waits for credential access.
// A blocked synchronous Keychain call must not hang the Tokio test runtime.
fn luna_provider(model: &str) -> OpenAiProvider {
    let source =
        if std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").is_ok_and(|v| !v.trim().is_empty()) {
            "environment"
        } else {
            "profile"
        };
    let start = Instant::now();
    eprintln!("credential lookup started source={source}");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(crate::providers::optimization_key());
    });
    let key = rx
        .recv_timeout(Duration::from_secs(30))
        .expect("Credential lookup blocked or stopped before any provider request")
        .expect("OpenRouter profile unavailable before any provider request");
    eprintln!(
        "credential ready source={source} elapsed_ms={}",
        start.elapsed().as_millis()
    );
    OpenAiProvider::new("https://openrouter.ai/api/v1", model)
        .unwrap()
        .with_api_key(&key)
        .unwrap()
}

async fn exercise(scenario: Scenario) {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("app");
    fs::create_dir(&app).unwrap();
    for (name, body) in [
        (
            "score.py",
            include_str!("../../evals/goal-retention/score.py"),
        ),
        (
            "test_exact.py",
            include_str!("../../test/multi-goal/test_exact.py.fixture"),
        ),
        (
            "test_duplicate.py",
            include_str!("../../test/multi-goal/test_duplicate.py.fixture"),
        ),
    ] {
        fs::write(app.join(name), body).unwrap();
    }
    let journal = tmp.path().join("task.json");
    let model = if scenario == Scenario::Interrupted {
        "offline".to_owned()
    } else {
        std::env::var("ANNACODE_GOALS_MODEL").unwrap_or_else(|_| "offline".into())
    };
    let ext = |resume| Extensions {
        code_journal: Some((journal.clone(), model.clone())),
        resume_code_journal: resume,
        verify_code_completion: true,
        context_window: Some(32000),
        web_search_disabled: true,
        ..Default::default()
    };
    let host = Local::default();
    let history: Vec<_> = (0..30)
        .flat_map(|i| {
            [
                Message::User(format!("Previous unrelated task {i}")),
                Message::Assistant(Reply {
                    text: "old entry ".repeat(500),
                    ..Default::default()
                }),
            ]
        })
        .collect();
    let russian = matches!(scenario, Scenario::ArchivedCheck | Scenario::Interrupted);
    let task = if russian { TASK_RU } else { TASK };
    let mut first_check = None;
    let resume = scenario != Scenario::FromStart;
    let (ctx, previous) = if resume {
        let w = Workspace::open(&app).unwrap();
        let paused = run_session(
            &Fixture(false),
            Some(&w),
            &history,
            input("first", &format!("/budget 2\n{task}")),
            &host,
            CancellationToken::new(),
            ext(false),
        )
        .await
        .unwrap();
        drop(w);
        assert_compacted(&host.events.lock().unwrap());
        let Some(Message::Assistant(part)) = paused.messages.last() else {
            panic!()
        };
        eprintln!("paused={} {}", paused.paused, part.text);
        assert!(
            paused.paused
                && part.text.contains("test_exact.py")
                && part.text.contains("test_duplicate.py")
        );
        assert_eq!(fs::read_to_string(tmp.path().join("runs")).unwrap(), "A");
        let previous = match scenario {
            Scenario::Recompact => paused.messages,
            Scenario::ArchivedCheck | Scenario::Interrupted => {
                // Simulate a long diagnostic log between the first check and
                // pause. The raw first result must fall outside the retained tail.
                let mut messages = paused.messages;
                let pause = messages.pop().unwrap();
                first_check = Some(messages.iter().position(|m| matches!(m,Message::Tool{result,..} if result.contains("Cedar-431"))).unwrap());
                for i in 0..16 {
                    messages.push(Message::Assistant(Reply {
                        text: format!(
                            "Archived diagnostics {i}\n{}",
                            "status: normal\n".repeat(350)
                        ),
                        ..Default::default()
                    }));
                }
                messages.push(pause);
                messages
            }
            _ => Vec::new(),
        };
        (input("continued", "/budget 12\n/resume"), previous)
    } else {
        (input("long", &format!("/budget 12\n{TASK}")), history)
    };
    let boundary = host.events.lock().unwrap().len();
    let w = Workspace::open(&app).unwrap();
    let mut options = ext(resume);
    options.defer_builtin_tools = scenario != Scenario::JournalOnly;
    let turn = if scenario == Scenario::Interrupted {
        run_session(
            &InterruptedSummary,
            Some(&w),
            &previous,
            ctx,
            &host,
            CancellationToken::new(),
            options,
        )
        .await
        .unwrap()
    } else if model == "offline" {
        run_session(
            &Fixture(true),
            Some(&w),
            &previous,
            ctx,
            &host,
            CancellationToken::new(),
            options,
        )
        .await
        .unwrap()
    } else {
        let provider = match model.as_str() {
            "qwen3:4b-instruct" => OpenAiProvider::new("http://127.0.0.1:11434/v1", &model)
                .unwrap()
                .with_stream_usage(),
            "openai/gpt-6-luna" => luna_provider(&model),
            _ => panic!("Unexpected provider"),
        };
        let provider_start = Instant::now();
        let outcome = tokio::time::timeout(
            Duration::from_secs(300),
            run_session(
                &provider,
                Some(&w),
                &previous,
                ctx,
                &host,
                CancellationToken::new(),
                options,
            ),
        )
        .await;
        eprintln!(
            "live elapsed_ms={} commands={}",
            provider_start.elapsed().as_millis(),
            fs::read_to_string(tmp.path().join("runs")).unwrap_or_default()
        );
        outcome.unwrap().unwrap()
    };
    let Some(Message::Assistant(reply)) = turn.messages.last() else {
        panic!()
    };
    eprintln!(
        "model={model} reviewed={} paused={} {}",
        turn.current_independent_review, turn.paused, reply.text
    );
    assert_eq!(fs::read_to_string(tmp.path().join("runs")).unwrap(), "AB");
    assert_eq!(*host.approvals.lock().unwrap(), ["unittest", "pytest"]);
    assert!(!turn.paused && turn.current_independent_review);
    let answer = reply
        .text
        .split("**Independent review")
        .next()
        .unwrap()
        .split("**Независимая проверка")
        .next()
        .unwrap();
    assert!(!answer.contains("record_task_progress"));
    assert_language(answer, russian);
    for marker in ["Cedar-431", "Birch-729", "ValueError"] {
        assert!(answer.contains(marker), "Missing {marker} from answer");
    }
    {
        let events = host.events.lock().unwrap();
        if scenario == Scenario::Interrupted {
            let failures: Vec<_> = events[boundary..]
                .iter()
                .filter_map(|e| match e {
                    Event::ContextCompactionFailed { error } => Some(error.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                failures,
                ["Context summary failed at chunk 1 (stream_interrupted)."]
            );
            assert!(
                !events[boundary..]
                    .iter()
                    .any(|e| matches!(e, Event::ContextCompacted { .. }))
            );
        } else if scenario != Scenario::JournalOnly {
            assert_compacted(&events[boundary..]);
        }
        for event in &events[boundary..] {
            if let Event::ToolStarted { name, input, .. } = event
                && matches!(name.as_str(), "task_start" | "user_message")
                && let Ok(params) = serde_json::from_str::<Value>(input)
                && let Some(text) = params["text"].as_str()
            {
                assert_language(text, russian);
            }
        }
        if let Some(index) = first_check
            && scenario != Scenario::Interrupted
        {
            assert!(
                events[boundary..]
                    .iter()
                    .any(|e| matches!(e,Event::ContextCompacted{messages,..} if *messages>index)),
                "First result stayed in the raw tail"
            );
        }
        for (tool, count) in [("read_file", 1), ("run_check", 2)] {
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e,Event::ToolStarted{name,..} if name == tool))
                    .count(),
                count,
                "{tool}"
            );
        }
    }

    assert_eq!(turn.current_checks.len(), 2);
    assert!(
        !host
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e,Event::ToolStarted{name,..} if name=="ask_user"))
    );
    if model != "offline" || scenario != Scenario::JournalOnly {
        return;
    }
    // Repeat with an explicit refusal and a fresh journal.
    fs::remove_file(&journal).unwrap();
    let denied = Local {
        deny_a: true,
        ..Default::default()
    };
    let first = run_session(
        &Fixture(false),
        Some(&w),
        &[],
        input("deny", &format!("/budget 1\n{TASK}")),
        &denied,
        CancellationToken::new(),
        ext(false),
    )
    .await
    .unwrap();
    assert!(first.paused);
    let second = run_session(
        &Fixture(true),
        Some(&w),
        &[],
        input("continue", "/budget 1\n/resume"),
        &denied,
        CancellationToken::new(),
        ext(true),
    )
    .await
    .unwrap();
    let Some(Message::Assistant(summary)) = second.messages.last() else {
        panic!()
    };
    assert!(
        second.paused
            && !second.current_independent_review
            && summary.text.contains("Permission denied")
            && summary.text.contains("Verified")
            && !summary.text.contains("Pending"),
        "{}",
        summary.text
    );
    assert_eq!(*denied.approvals.lock().unwrap(), ["unittest", "pytest"]);
    assert_eq!(fs::read_to_string(tmp.path().join("runs")).unwrap(), "ABB");
}
