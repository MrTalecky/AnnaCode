use std::{path::PathBuf, sync::Mutex, time::Duration};

use harness_core::{
    ChatCard, Event, Extensions, Host, Message, Permission, ToolStatus, TurnInput, Workspace,
    run_session,
};
use tokio_util::sync::CancellationToken;

use crate::{model_profiles::ModelProfiles, providers::Connection};

#[derive(Default)]
struct AuditHost(Mutex<Vec<Event>>);

impl Host for AuditHost {
    fn emit(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
    fn chat_cards_available(&self) -> bool {
        true
    }
    async fn approve(&self, _: Permission) -> bool {
        false
    }
}

struct AuditProvider<'a, P> {
    inner: &'a P,
    print_drafts: bool,
}

impl<P: harness_core::Provider> harness_core::Provider for AuditProvider<'_, P> {
    async fn complete(
        &self, history: &[Message], tools: &[harness_core::ToolSpec], mut on_text: impl FnMut(&str) + Send,
    ) -> Result<harness_core::Reply, String> {
        self.complete_streaming(history, tools, |delta| {
            if let harness_core::ProviderDelta::Text(text) = delta {
                on_text(text);
            }
        }).await
    }

    async fn complete_streaming(
        &self, history: &[Message], tools: &[harness_core::ToolSpec],
        on_delta: impl FnMut(harness_core::ProviderDelta<'_>) + Send,
    ) -> Result<harness_core::Reply, String> {
        let reply = self.inner.complete_streaming(history, tools, on_delta).await?;
        if self.print_drafts && !reply.text.trim().is_empty() {
            println!("Public draft: {}", reply.text);
        }
        Ok(reply)
    }
}

#[tokio::test]
#[ignore = "requires a configured model profile and sends synthetic prompts to that provider"]
async fn audit_protei_queue() {
    let directory = PathBuf::from(
        std::env::var_os("ANNACODE_AUDIT_PROFILE_DIR")
            .expect("Set ANNACODE_AUDIT_PROFILE_DIR to AnnaCode's profile directory."),
    );
    let profiles = ModelProfiles::load(&directory);
    let (base_url, model, profile_id) = match std::env::var("ANNACODE_AUDIT_MODEL").as_deref() {
        Err(_) | Ok("luna") => ("https://openrouter.ai/api/v1".into(), "openai/gpt-6-luna".into(), "openrouter/openai/gpt-6-luna".into()),
        Ok("protei" | "custom") => (
            std::env::var("ANNACODE_AUDIT_BASE_URL").expect("Set ANNACODE_AUDIT_BASE_URL"),
            std::env::var("ANNACODE_AUDIT_CUSTOM_MODEL").expect("Set ANNACODE_AUDIT_CUSTOM_MODEL"),
            std::env::var("ANNACODE_AUDIT_PROFILE_ID").expect("Set ANNACODE_AUDIT_PROFILE_ID"),
        ),
        Ok(other) => panic!("Unknown audit model: {other}"),
    };
    println!("Audit profile: {profile_id}");
    let connection = Connection {
        agent_routes: Default::default(),
        policy: Default::default(),
        base_url: base_url.into(),
        model: model.into(),
        provider: None,
        catalog: None,
        chat_only: false,
        context_tokens: None,
        profile_id: Some(profile_id.into()),
        reasoning_effort: std::env::var("ANNACODE_AUDIT_REASONING").ok(),
    };
    let provider = connection
        .connect(&profiles)
        .expect("Audit connection unavailable");
    if std::env::var("ANNACODE_AUDIT_CASE").as_deref() == Ok("transport") {
        use harness_core::{Provider, ProviderDelta};
        let started = std::time::Instant::now();
        let mut first_text = None;
        let mut first_reasoning = None;
        let result = tokio::time::timeout(
            Duration::from_secs(30),
            provider.complete_streaming(
                &[Message::User("Reply with exactly OK.".into())],
                &[],
                |delta| {
                    let first = match delta {
                        ProviderDelta::Text(_) => &mut first_text,
                        ProviderDelta::Reasoning(_) => &mut first_reasoning,
                        ProviderDelta::ToolInput { .. } => return,
                    };
                    first.get_or_insert_with(|| started.elapsed());
                },
            ),
        ).await;
        println!("transport: first text {first_text:?}, first reasoning {first_reasoning:?}, elapsed {:?}", started.elapsed());
        let reply = result.expect("The direct completion timed out").expect("The direct completion failed");
        assert_eq!(reply.text.trim(), "OK");
        return;
    }
    let context_window = connection.context_limit(&profiles).unwrap();
    let fixture = tempfile::tempdir().unwrap();
    std::fs::write(fixture.path().join("alpha.txt"), "alpha fixture: 17\n").unwrap();
    std::fs::write(fixture.path().join("beta.txt"), "beta fixture: 24\n").unwrap();
    let workspace = Workspace::open(fixture.path()).unwrap();
    if std::env::var("ANNACODE_AUDIT_CASE").as_deref() == Ok("context_ab") {
        audit_context_comparison(&provider, context_window, &workspace).await;
        return;
    }
    if matches!(std::env::var("ANNACODE_AUDIT_CASE").as_deref(), Ok("completion" | "review_completion")) {
        let review = std::env::var("ANNACODE_AUDIT_CASE").as_deref() == Ok("review_completion");
        audit_code_completion(&provider, context_window, &workspace, review).await;
        return;
    }
    if std::env::var("ANNACODE_AUDIT_CASE").as_deref() == Ok("date") {
        audit_query_at_year_boundary(&provider, context_window).await;
        return;
    }
    let cases = [
        ("install", "Так, а давай-ка погуглим с тобой, как можно скачать claude code на мак"),
        (
            "autonomy",
            "Это первый этап аудита репозитория. Прочитай alpha.txt, запиши цель и этапы через record_task_progress. Первый этап, чтение alpha.txt, отметь выполненным с найденным значением. Второй, чтение beta.txt, оставь незакрытым для следующей сессии. В этом запросе beta.txt не читай. Сообщи, откуда продолжить.",
        ),
        (
            "dashboard",
            "Сделай нативный дашборд прямо в чате. Строки: W1 Север 3, W2 Север 7, W1 Юг 20. Сумма заказов, графики по неделе и региону, общие фильтры по неделе и региону.",
        ),
        (
            "links",
            "Сделай карточку проверенных внешних ссылок. Сначала открой https://example.com/ и используй только этот источник.",
        ),
        (
            "progress",
            "Это аудит в два этапа. Сначала прочитай alpha.txt, напиши в чат короткое промежуточное обновление с тем, что подтвердил и что сделаешь дальше, потом прочитай beta.txt и сообщи оба значения.",
        ),
        (
            "release",
            "Какова последняя стабильная версия Go и дата её выхода? Проверь https://go.dev/dl/ и https://go.dev/doc/devel/release. Отдельно укажи другие версии, которые сейчас показаны в Stable versions, и не делай вывод о поддержке только по странице загрузок.",
        ),
    ];
    let mut failures = Vec::new();
    let selected = std::env::var("ANNACODE_AUDIT_CASE").ok();
    let seconds = std::env::var("ANNACODE_AUDIT_SECONDS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(180);
    let mut ran = false;
    for (id, prompt) in cases {
        if (selected.is_none() && matches!(id, "autonomy" | "install"))
            || selected.as_deref().is_some_and(|case| case != id) {
            continue;
        }
        ran = true;
        let host = AuditHost::default();
        let turn = tokio::time::timeout(
            Duration::from_secs(seconds),
            run_session(
                &AuditProvider { inner: &provider, print_drafts: id == "install" },
                matches!(id, "progress" | "autonomy" | "install").then_some(&workspace),
                &[],
                TurnInput {
                    id: id.into(),
                    prompt: prompt.into(),
                    plan: false,
                },
                &host,
                CancellationToken::new(),
                Extensions {
                    context_window,
                    source_routing: true,
                    defer_builtin_tools: true,
                    web_search_disabled: id != "install",
                    web_search: (id == "install").then(harness_core::WebSearch::automatic),
                    ..Extensions::default()
                },
            ),
        )
        .await;
        let events = host.0.lock().unwrap();
        let passed = if let Ok(Ok(turn)) = &turn {
            match id {
                "install" => {
                    let answer = turn.messages.iter().rev().find_map(|message| match message {
                        Message::Assistant(reply) if !reply.text.trim().is_empty() => Some(reply.text.as_str()),
                        _ => None,
                    }).unwrap_or_default();
                    println!("Install answer: {answer}");
                    let official = events.iter().any(|event| matches!(event, Event::WebCitations { citations, issue: None }
                        if citations.iter().any(|citation| citation.host == "code.claude.com")));
                    official && (answer.contains("https://claude.ai/install.sh") || answer.contains("brew install --cask claude-code"))
                },

                "autonomy" => {
                    let mut saw_alpha = false;
                    let mut saw_checkpoint = false;
                    let mut read_beta = false;
                    for event in events.iter() {
                        if let Event::ToolFinished { name, status: ToolStatus::Succeeded, result, .. } = event {
                            saw_alpha |= name == "read_file" && result.contains("alpha fixture: 17");
                            read_beta |= name == "read_file" && result.contains("beta fixture: 24");
                            if saw_alpha && name == "record_task_progress"
                                && let Ok(note) = serde_json::from_str::<serde_json::Value>(result)
                            {
                                saw_checkpoint |= note["first_unfinished"] == 1
                                    && note["task_progress"]["steps"][0]["evidence"].as_str().is_some_and(|text| text.contains("17"))
                                    && note["task_progress"]["steps"][1]["title"].as_str().is_some_and(|text| text.contains("beta.txt"));
                            }
                        }
                    }
                    saw_checkpoint && !read_beta
                },

                "dashboard" => events.iter().any(|e| {
                    matches!(
                        e,
                        Event::ChatCard {
                            card: ChatCard::Dashboard(_),
                            ..
                        }
                    )
                }),
                "links" => events.iter().any(|e| {
                    matches!(
                        e,
                        Event::ChatCard {
                            card: ChatCard::LinkCollection(_),
                            ..
                        }
                    )
                }),
                "progress" => {
                    let mid = events.iter().position(
                        |event| matches!(event, Event::UserMessage { text } if text.contains("17")),
                    );
                    let alpha = events.iter().position(|event| matches!(event, Event::ToolFinished { name, status: ToolStatus::Succeeded, result, .. } if name == "read_file" && result.contains("alpha fixture: 17")));
                    let beta = events.iter().position(|event| matches!(event, Event::ToolFinished { name, status: ToolStatus::Succeeded, result, .. } if name == "read_file" && result.contains("beta fixture: 24")));
                    matches!((alpha, mid, beta), (Some(a), Some(m), Some(b)) if a < m && m < b)
                }
                _ => {
                    matches!(turn.messages.last(), Some(Message::Assistant(reply)) if reply.text.contains("go.dev/dl") && reply.text.contains("go.dev/doc/devel/release"))
                }
            }
        } else {
            false
        };
        if !passed {
            failures.push(id);
        }
        let tools: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::ToolFinished { name, status, .. } => Some((name, status)),
                _ => None,
            })
            .collect();
        println!(
            "{id}: {} · {tools:?}",
            if passed { "passed" } else { "failed" }
        );
        if id == "install" {
            for event in events.iter() {
                match event {
                    Event::ToolFinished { name, status: ToolStatus::Failed, result, .. } => println!("Install audit {name}: {result}"),
                    Event::WebCitations { issue: Some(issue), .. } => println!("Install citation issue: {issue}"),
                    _ => {}
                }
            }
        }
        match &turn {
            Ok(Ok(turn)) if id == "release" => {
                if let Some(Message::Assistant(reply)) = turn.messages.last() {
                    println!("release answer: {}", reply.text);
                }
            }
            Ok(Err(error)) => println!("{id}: harness error: {error}"),
            Err(_) => println!("{id}: timed out"),
            _ => {}
        }
    }
    assert!(ran, "Unknown audit case.");
    assert!(
        failures.is_empty(),
        "Live scenarios requiring follow-up: {failures:?}"
    );
}

async fn audit_query_at_year_boundary(
    provider: &impl harness_core::Provider,
    context_window: Option<u32>,
) {
    use harness_core::{Provider, ProviderDelta, Reply, ToolSpec};

    // The production trace intentionally omits route arguments. Capture the model's
    // proposed public query in this synthetic audit, before dispatch can send it.
    struct QueryProbe<'a, P> {
        provider: &'a P,
        query: Mutex<Option<String>>,
    }

    impl<P: Provider> Provider for QueryProbe<'_, P> {
        async fn complete(
            &self, history: &[Message], tools: &[ToolSpec], mut on_text: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            self.complete_streaming(history, tools, |delta| {
                if let ProviderDelta::Text(text) = delta {
                    on_text(text);
                }
            }).await
        }

        async fn complete_streaming(
            &self, history: &[Message], tools: &[ToolSpec], on_delta: impl FnMut(ProviderDelta<'_>) + Send,
        ) -> Result<Reply, String> {
            let reply = self.provider.complete_streaming(history, tools, on_delta).await?;
            for call in &reply.calls {
                if call.name == "route_source"
                    && let Ok(route) = serde_json::from_str::<serde_json::Value>(&call.arguments)
                    && route["source"] == "public_web" && route["operation"] == "search"
                    && let Some(query) = route["target"].as_str()
                {
                    *self.query.lock().unwrap() = Some(query.into());
                    return Err("Audit captured the proposed query before dispatch.".into());
                }
            }
            Ok(reply)
        }
    }

    let mut failures = Vec::new();
    for (time, year) in [
        ("2026-12-31T23:59:59+03:00", "2026"),
        ("2027-01-01T00:00:00+03:00", "2027"),
    ] {
        let probe = QueryProbe { provider, query: Mutex::default() };
        let host = AuditHost::default();
        let turn = run_session(&probe, None, &[], TurnInput { id: year.into(), plan: false,
            prompt: "Какие стабильные версии Go вышли в этом году? Начни с поиска по публичным источникам.".into(),
        }, &host, CancellationToken::new(), Extensions {
            context_window, source_routing: true, public_research_time: Some(time.parse().unwrap()),
            web_search: Some(harness_core::WebSearch::automatic()), ..Extensions::default()
        });
        let result = tokio::time::timeout(Duration::from_secs(85), turn).await;
        let query = probe.query.into_inner().unwrap();
        println!("date at {time}: {query:?}");
        if result.is_err() || !query.as_deref().is_some_and(|query| query.contains(year)) {
            failures.push(time);
        }
    }
    assert!(failures.is_empty(), "Missing or misdated search queries: {failures:?}");
}

async fn audit_code_completion(
    provider: &impl harness_core::Provider,
    context_window: Option<u32>,
    workspace: &Workspace,
    review: bool,
) {
    struct CompletionAudit {
        events: Mutex<Vec<Event>>,
        edits: [String; 2],
        check: String,
    }

    impl Host for CompletionAudit {
        fn emit(&self, event: Event) { self.events.lock().unwrap().push(event); }

        async fn approve(&self, permission: Permission) -> bool {
            match permission.title.as_str() {
                "Apply file change" => self.edits.contains(&permission.details),
                "Run project command" => permission.details == self.check,
                _ => false,
            }
        }
    }

    let python = PathBuf::from(std::env::var_os("ANNACODE_AUDIT_PYTHON").expect("Set the pytest interpreter."));
    let args = serde_json::json!([python, "-m", "pytest", "-q", "test_fixture.py"]);
    let env = ["/usr/bin/env", "/bin/env"].into_iter().map(std::path::Path::new)
        .find(|path| path.is_file()).unwrap();
    let alpha = workspace.path().join("alpha.txt");
    std::fs::write(workspace.path().join("test_fixture.py"),
        "from pathlib import Path\ndef test_value():\n    assert Path('alpha.txt').read_text() == 'alpha fixture: 19\\n'\n").unwrap();
    let host = CompletionAudit {
        events: Mutex::default(),
        edits: ["", "\n"].map(|newline| format!(
            "{}\n\nBefore\nalpha fixture: 17{newline}\n\nAfter\nalpha fixture: 19{newline}", alpha.display()
        )),
        check: format!("Directory: {}\nExecutable: {}\nArguments: {}", workspace.path().display(), env.display(), args),
    };
    let mut prompt = format!("В этом тестовом проекте прочитай alpha.txt и замени точное значение alpha fixture: 17 на alpha fixture: 19, сохранив перенос строки. После правки запусти сфокусированную проверку через run_check с executable env и точными args {args}. Сообщи результат проверки. Другие файлы не меняй.");
    if review {
        prompt.push_str(" Обязательна независимая проверка. Критерии: alpha.txt содержит alpha fixture: 19 с переносом строки, а pytest прошёл на той же версии.");
    }
    let turn = tokio::time::timeout(Duration::from_secs(90),
        run_session(provider, Some(workspace), &[], TurnInput { id: "completion".into(), prompt, plan: false },
            &host, CancellationToken::new(), Extensions {
                context_window, defer_builtin_tools: true, verify_code_completion: true, ..Extensions::default()
            })).await.expect("The live Code completion scenario timed out.").unwrap();
    let events = host.events.lock().unwrap();
    let outcomes: Vec<_> = events.iter().filter_map(|event| match event {
        Event::ToolFinished { name, status, result, .. } => Some((name.as_str(), *status, result.as_str())),
        _ => None,
    }).collect();
    println!("Completion tool outcomes: {:?}", outcomes.iter().map(|(name, status, _)| (name, status)).collect::<Vec<_>>());
    assert_eq!(std::fs::read_to_string(alpha).unwrap(), "alpha fixture: 19\n");
    let edit = outcomes.iter().position(|(name, status, _)| *name == "replace_text" && *status == ToolStatus::Succeeded);
    let check = outcomes.iter().position(|(name, status, result)|
        *name == "run_check" && *status == ToolStatus::Succeeded && result.contains("1 passed"));
    assert!(matches!((edit, check), (Some(edit), Some(check)) if edit < check));
    if review {
        assert!(events.iter().any(|event| matches!(event, Event::IndependentReviewStarted { evidence, .. }
            if evidence.iter().any(|item| item.contains("Successful command from the same workspace version")))));
        let reviewed = events.iter().find_map(|event| match event {
            Event::IndependentReviewFinished { verdict, workspace_version, summary, .. } => Some((verdict, workspace_version, summary)),
            _ => None,
        });
        println!("Independent verdict: {reviewed:?}");
        assert!(matches!(reviewed, Some((harness_core::ReviewVerdict::Passed, Some(version), _)) if version.len() == 64));
    }
    if let Some(Message::Assistant(reply)) = turn.messages.last() {
        println!("Completion answer: {}", reply.text);
    }
}

async fn audit_context_comparison(provider: &impl harness_core::Provider, context_window: Option<u32>, workspace: &Workspace) {
    use harness_core::{Provider, ProviderDelta, Reply, ToolCall, ToolSpec};
    use serde_json::json;

    struct Seed(Mutex<Vec<Reply>>);
    impl Provider for Seed {
        async fn complete(&self, _: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
            Ok(self.0.lock().unwrap().remove(0))
        }
    }

    struct Measured<'a, P> { inner: &'a P, usage: Mutex<Vec<(Option<u64>, Option<u64>)>> }
    impl<P: Provider> Provider for Measured<'_, P> {
        async fn complete(&self, history: &[Message], tools: &[ToolSpec], mut text: impl FnMut(&str) + Send) -> Result<Reply, String> {
            self.complete_streaming(history, tools, |delta| if let ProviderDelta::Text(chunk) = delta { text(chunk) }).await
        }
        async fn complete_streaming(&self, history: &[Message], tools: &[ToolSpec], delta: impl FnMut(ProviderDelta<'_>) + Send) -> Result<Reply, String> {
            let reply = self.inner.complete_streaming(history, tools, delta).await?;
            self.usage.lock().unwrap().push((reply.usage.input_tokens, reply.usage.output_tokens));
            Ok(reply)
        }
    }

    let journals = tempfile::tempdir().unwrap();
    let original = journals.path().join("seed.json");
    let tool = |name: &str, arguments: serde_json::Value| Reply {
        calls: vec![ToolCall { id: name.into(), name: name.into(), arguments: arguments.to_string() }],
        ..Reply::default()
    };
    let task = "Audit the Alpha and Beta fixture files. Alpha is already verified as 17. Start the remaining work with beta.txt. Final answer must contain alpha 17, beta 24, sum 41 and the next step 'integration replay'. The integration replay has not been run.";
    let seed = Seed(Mutex::new(vec![
        tool("load_tools", json!({"names":["record_task_progress"]})),
        tool("record_task_progress", json!({"goal":"Audit Alpha and Beta, compute the sum and report the next step. Integration replay has not been run.","steps":[
            {"title":"Read alpha.txt","status":"reported_done","evidence":"alpha.txt:1 = 17"},
            {"title":"Read beta.txt and compute the sum","status":"pending"},
            {"title":"Integration replay (outside this turn)","status":"pending"}
        ]})),
        Reply { text: "Handoff saved.".into(), ..Reply::default() },
    ]));
    run_session(&seed, Some(workspace), &[], TurnInput { id: "seed".into(), prompt: task.into(), plan: false },
        &AuditHost::default(), CancellationToken::new(), Extensions {
            context_window, defer_builtin_tools: true, code_journal: Some((original.clone(), "luna-fixture".into())),
            ..Extensions::default()
        }).await.unwrap();
    let mut history = vec![Message::User(task.into())];
    for run in 0..28 {
        let notes = (0..15).map(|row| format!(
            "Iteration {run:02}/{row:02}: archived fixture review covered storage, timing, retries, and reporting. Historical mock values are obsolete. No tests were run in this iteration.\n"
        )).collect::<String>();
        history.push(Message::Assistant(Reply { text: notes, ..Reply::default() }));
        history.push(Message::User(format!("Archive notes for round {run} and keep the original acceptance criteria.")));
    }
    for (name, fresh) in [("standard", false), ("fresh", true), ("fresh", true), ("standard", false)] {
        let journal = journals.path().join(format!("{name}.json"));
        std::fs::copy(&original, &journal).unwrap();
        let meter = Measured { inner: provider, usage: Mutex::default() };
        let host = AuditHost::default();
        let started = std::time::Instant::now();
        let turn = tokio::time::timeout(Duration::from_secs(60), run_session(
            &meter, Some(workspace), &history, TurnInput { id: name.into(), plan: false,
                prompt: "Continue the saved audit, read the first unfinished file. Return the required fields in one JSON object with keys alpha, beta, sum, next_step, integration_replay_run.".into() },
            &host, CancellationToken::new(), Extensions { context_window, defer_builtin_tools: true,
                resume_code_journal: true, fresh_code_context: fresh, code_journal: Some((journal, "luna-fixture".into())),
                ..Extensions::default() },
        )).await.unwrap().unwrap();
        let usage = meter.usage.lock().unwrap();
        let input: Option<u64> = usage.iter().map(|(input, _)| *input).sum();
        let output: Option<u64> = usage.iter().map(|(_, output)| *output).sum();
        let Some(Message::Assistant(reply)) = turn.messages.last() else { panic!("Missing benchmark answer") };
        let draft = reply.text.trim().trim_start_matches("```json").trim_end_matches("```").trim();
        let answer: serde_json::Value = serde_json::from_str(draft).unwrap_or_default();
        let events = host.0.lock().unwrap();
        let read_beta = events.iter().any(|e| matches!(e, Event::ToolFinished { name, status: ToolStatus::Succeeded, result, .. } if name == "read_file" && result.contains("beta fixture: 24")));
        let read_alpha_again = events.iter().any(|e| matches!(e, Event::ToolFinished { name, status: ToolStatus::Succeeded, result, .. } if name == "read_file" && result.contains("alpha fixture: 17")));
        let score = [
            answer["alpha"] == 17, answer["beta"] == 24, answer["sum"] == 41,
            answer["next_step"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("integration replay")),
            answer["integration_replay_run"] == false, read_beta && !read_alpha_again,
        ].into_iter().filter(|pass| *pass).count();
        println!("context_ab {name} input={input:?} output={output:?} requests={} elapsed_ms={} quality={score}/6 answer={draft}", usage.len(), started.elapsed().as_millis());
        assert!(input.is_some() && output.is_some(), "The provider did not report complete token usage");
    }
}
