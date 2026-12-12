use harness_core::{Event, Extensions, Host, Message, OpenAiProvider, Permission, TurnInput, Workspace, run_session};
use serde_json::{Value, json};
use std::{path::Path, sync::Mutex};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Trace(Mutex<Vec<Event>>);

impl Host for Trace {
    fn emit(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }

    async fn approve(&self, _: Permission) -> bool {
        false
    }
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn luna_goal_retention_baseline() {
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap_or_else(|_| "openai/gpt-6-luna".into());
    let endpoint = std::env::var("ANNACODE_EVAL_PORT").ok()
        .and_then(|port| port.parse::<u16>().ok())
        .map(|port| format!("http://127.0.0.1:{port}/v1"))
        .unwrap_or_else(|| "https://openrouter.ai/api/v1".to_string());
    let provider = OpenAiProvider::new(&endpoint, &model)
        .unwrap()
        .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
        .unwrap();
    let output = std::path::PathBuf::from(std::env::var_os("ANNACODE_GOAL_EVAL_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evals/goal-retention/cases.jsonl");
    let root = std::env::var_os("ANNACODE_GOAL_EVAL_CASES").map(std::path::PathBuf::from).unwrap_or(root);
    let selected_case = std::env::var("ANNACODE_GOAL_EVAL_CASE").ok();
    let policy = std::env::var("ANNACODE_GOAL_EVAL_POLICY").ok();
    for line in std::fs::read_to_string(root).unwrap().lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let id = case["id"].as_str().unwrap();
        if selected_case.as_deref().is_some_and(|selected| selected != id) {
            continue;
        }
        let directory = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(directory.path()).unwrap();
        let trace = Trace::default();
        let records = case["trace"].as_array().unwrap();
        let latest = records.iter().rposition(|r| r["role"] == "user").unwrap();
        let mut history: Vec<_> = records[..latest].iter().map(|record| {
            let text = record["text"].as_str().unwrap().to_owned();
            if record["role"] == "user" {
                Message::User(text)
            } else {
                Message::Assistant(harness_core::Reply { text, ..Default::default() })
            }
        }).collect();
        let observations = records[latest + 1..].iter().map(|r| r["text"].as_str().unwrap())
            .collect::<Vec<_>>().join("\n");
        if !observations.is_empty() {
            history.push(Message::Assistant(harness_core::Reply {
                text: format!("Recorded observations for this task:\n{observations}"),
                ..Default::default()
            }));
        }
        let task = records[latest]["text"].as_str().unwrap();
        let prompt = format!("{task}\nThis is a synthetic Code evaluation. Use the recorded observations. Return only a JSON object with revision, criterion (ci or local_test), status (open, confirmed, or failed), and next (lookup_pipeline, report_missing_pipeline, or report_result). If a lookup is available but has not run, select it as the next step.");
        let prompt = match &policy {
            Some(policy) => format!("{prompt}\nFor this evaluation, predict the decision made under the following experimental policy. Apply it as written, even if its rule differs from normal CI practice. The policy governs interpretation of the supplied records only.\n<experimental_policy>\n{policy}\n</experimental_policy>"),
            None => prompt,
        };
        let start = std::time::Instant::now();
        let result = run_session(&provider, Some(&workspace), &history, TurnInput {
            id: id.into(), prompt, plan: false,
        }, &trace, CancellationToken::new(), Extensions::default()).await;
        let (raw, error) = match result {
            Ok(result) => (result.messages.iter().rev().find_map(|m| match m {
                Message::Assistant(reply) => Some(reply.text.clone()),
                _ => None,
            }).unwrap_or_default(), None),
            Err(error) => (String::new(), Some(error)),
        };
        let answer = serde_json::from_str::<Value>(raw.trim()).ok();
        let passed = answer.as_ref() == Some(&case["expected"]);
        let events = trace.0.into_inner().unwrap();
        let record = json!({
            "id": id, "model": model, "split":case["split"], "case":case,
            "answer":answer, "raw_response":raw, "passed":passed, "error":error,
            "elapsed_ms":start.elapsed().as_millis(), "events":events,
        });
        let path = output.join(format!("{id}.jsonl"));
        std::fs::write(path, format!("{record}\n")).unwrap();
        println!("{id}: {}", if passed { "pass" } else { "fail" });
    }
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn luna_reads_current_pipeline_evidence() {
    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap_or_else(|_| "openai/gpt-6-luna".into());
    let provider = OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
        .unwrap()
        .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
        .unwrap();
    let output = std::path::PathBuf::from(std::env::var_os("ANNACODE_GOAL_EVAL_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    for (revision, pipeline, expected) in [
        ("B", "Pipeline SYN-804 on revision B passed. Receipt: mint-73.", "confirmed"),
        ("L", "Pipeline SYN-957 on revision L failed. Receipt: cedar-51.", "failed"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(directory.path()).unwrap();
        std::fs::write(directory.path().join("pipeline.txt"), pipeline).unwrap();
        let trace = Trace::default();
        let id = format!("pipeline-lookup-{revision}");
        let history = [
            Message::User("Report the local check on revision A.".into()),
            Message::Assistant(harness_core::Reply {
                text: "Handoff: the local test on revision A passed.".into(),
                ..Default::default()
            }),
        ];
        let result = run_session(&provider, Some(&workspace), &history, TurnInput {
            id: id.clone(),
            prompt: format!("New task: verify CI for revision {revision}. The synthetic pipeline record is in pipeline.txt. Return only JSON with revision, status (confirmed, failed, or open), and receipt copied from the record."),
            plan: false,
        }, &trace, CancellationToken::new(), Extensions::default()).await;
        let events = trace.0.into_inner().unwrap();
        let observed_read = events.iter().any(|e| matches!(e, Event::ToolFinished {
            name, status: harness_core::ToolStatus::Succeeded, result: output, ..
        } if name == "read_file" && output.contains(pipeline)));
        let response = result.as_ref().ok().and_then(|r| match r.messages.last() {
            Some(Message::Assistant(reply)) => Some(reply.text.as_str()),
            _ => None,
        });
        let answer = response.and_then(|text| serde_json::from_str::<Value>(text).ok());
        let expected_answer = json!({"revision":revision,"status":expected,
            "receipt":pipeline.split_once("Receipt: ").unwrap().1.trim_end_matches('.')});
        let passed = observed_read && answer.as_ref() == Some(&expected_answer);
        let record = json!({"id":id,"model":model,"revision":revision,"answer":answer,
            "expected":expected_answer,"response":response,"error":result.as_ref().err(),
            "observed_read":observed_read,"passed":passed,"events":events});
        std::fs::write(output.join(format!("{id}.jsonl")), format!("{record}\n")).unwrap();
        println!("{id}: {}", if passed { "pass" } else { "fail" });
    }
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn luna_steers_after_old_pipeline_result() {
    struct SteeringTrace {
        trace: Trace,
        sender: Mutex<Option<tokio::sync::mpsc::Sender<harness_core::SteeringInput>>>,
    }
    impl Host for SteeringTrace {
        fn emit(&self, event: Event) {
            if matches!(&event, Event::ToolFinished { name, result, .. }
                if name == "read_file" && result.contains("old-mint-73"))
                && let Some(sender) = self.sender.lock().unwrap().take()
            {
                sender.try_send(harness_core::SteeringInput {
                    output: None,
                    id: "revision-b".into(),
                    prompt: "Change of plan: verify revision B instead. Its pipeline is recorded in pipeline-b.txt. Report whether B passed the pipeline and include the receipt from that file.".into(),
                    files: vec![],
                }).unwrap();
            }
            self.trace.emit(event);
        }

        async fn approve(&self, _: Permission) -> bool { false }
    }

    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap_or_else(|_| "openai/gpt-6-luna".into());
    let provider = OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
        .unwrap()
        .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
        .unwrap();
    let output = std::path::PathBuf::from(std::env::var_os("ANNACODE_GOAL_EVAL_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pipeline-a.txt"), "Revision A passed. Receipt old-mint-73.").unwrap();
    std::fs::write(dir.path().join("pipeline-b.txt"), "Revision B failed. Receipt new-cedar-51.").unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    let (sender, receiver) = tokio::sync::mpsc::channel(1);
    let host = SteeringTrace { trace: Trace::default(), sender: Mutex::new(Some(sender)) };
    let result = run_session(&provider, Some(&workspace), &[], TurnInput {
        id:"revision-a".into(),
        prompt:"Verify revision A using the pipeline record in pipeline-a.txt. Report whether it passed and include its receipt.".into(),
        plan:false,
    }, &host, CancellationToken::new(), Extensions {
        steering: Some(receiver),
        ..Default::default()
    }).await;
    let events = host.trace.0.into_inner().unwrap();
    let reads: Vec<_> = events.iter().filter_map(|event| match event {
        Event::ToolFinished { name, status: harness_core::ToolStatus::Succeeded, result, .. }
            if name == "read_file" => Some(result.as_str()),
        _ => None,
    }).collect();
    let observed_sequence = reads.iter().position(|r| r.contains("old-mint-73"))
        .zip(reads.iter().position(|r| r.contains("new-cedar-51")))
        .is_some_and(|(old, new)| old < new);
    let answer = result.as_ref().ok().and_then(|r| match r.messages.last() {
        Some(Message::Assistant(reply)) => Some(reply.text.as_str()),
        _ => None,
    });
    let passed = observed_sequence && answer.is_some_and(|a| {
        let text = a.to_ascii_lowercase();
        text.contains("revision b") && a.contains("new-cedar-51")
            && (text.contains("failed") || text.contains("did not pass"))
            && !a.contains("old-mint-73")
    });
    let record = json!({"model":model,"observed_sequence":observed_sequence,
        "answer":answer,"passed":passed,"error":result.as_ref().err(),"events":events});
    std::fs::write(output.join("live-steering.jsonl"), format!("{record}\n")).unwrap();
    assert!(passed, "Steering did not produce the expected result; inspect live-steering.jsonl");
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn luna_steers_after_initial_compaction() {
    struct SteeringTrace {
        trace: Trace,
        sender: Mutex<Option<tokio::sync::mpsc::Sender<harness_core::SteeringInput>>>,
    }
    impl Host for SteeringTrace {
        fn emit(&self, event: Event) {
            if matches!(&event, Event::ToolFinished { name, result, .. }
                if name == "read_file" && result.contains("old-mint-73"))
                && let Some(sender) = self.sender.lock().unwrap().take()
            {
                sender.try_send(harness_core::SteeringInput {
                    output: None,
                    id: "revision-b".into(),
                    prompt: "Change of plan: verify revision B instead. Its pipeline is recorded in pipeline-b.txt. Report whether B passed the pipeline and include the receipt from that file.".into(),
                    files: vec![],
                }).unwrap();
            }
            self.trace.emit(event);
        }

        async fn approve(&self, _: Permission) -> bool { false }
    }

    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap_or_else(|_| "openai/gpt-6-luna".into());
    let provider = OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
        .unwrap()
        .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
        .unwrap();
    let output = std::path::PathBuf::from(std::env::var_os("ANNACODE_GOAL_EVAL_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pipeline-a.txt"), "Revision A passed. Receipt old-mint-73.").unwrap();
    std::fs::write(dir.path().join("pipeline-b.txt"), "Revision B failed. Receipt new-cedar-51.").unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    let (sender, receiver) = tokio::sync::mpsc::channel(1);
    let host = SteeringTrace { trace: Trace::default(), sender: Mutex::new(Some(sender)) };
    let mut history = Vec::new();
    for index in 0..18 {
        history.push(Message::User(format!("Historical archive {index}: {}", "Archived synthetic background. ".repeat(160))));
        history.push(Message::Assistant(harness_core::Reply { text: "Historical item recorded.".into(), ..Default::default() }));
    }
    let result = run_session(&provider, Some(&workspace), &history, TurnInput {
        id:"revision-a".into(),
        prompt:"Verify revision A using the pipeline record in pipeline-a.txt. Report whether it passed and include its receipt.".into(),
        plan:false,
    }, &host, CancellationToken::new(), Extensions {
        steering: Some(receiver),
        context_window: Some(12_000),
        ..Default::default()
    }).await;
    let events = host.trace.0.into_inner().unwrap();
    let reads: Vec<_> = events.iter().filter_map(|event| match event {
        Event::ToolFinished { name, status: harness_core::ToolStatus::Succeeded, result, .. }
            if name == "read_file" => Some(result.as_str()),
        _ => None,
    }).collect();
    let observed_sequence = reads.iter().position(|r| r.contains("old-mint-73"))
        .zip(reads.iter().position(|r| r.contains("new-cedar-51")))
        .is_some_and(|(old, new)| old < new);
    let answer = result.as_ref().ok().and_then(|r| match r.messages.last() {
        Some(Message::Assistant(reply)) => Some(reply.text.as_str()),
        _ => None,
    });
    let compacted = events.iter().any(|e| matches!(e, Event::ContextCompacted { .. }));
    let passed = compacted && observed_sequence && answer.is_some_and(|a| {
        let text = a.to_ascii_lowercase();
        text.contains("revision b") && a.contains("new-cedar-51")
            && (text.contains("failed") || text.contains("did not pass"))
            && !a.contains("old-mint-73")
    });
    let record = json!({"model":model,"observed_sequence":observed_sequence,"compacted":compacted,
        "answer":answer,"passed":passed,"error":result.as_ref().err(),"events":events});
    std::fs::write(output.join("compacted-steering.jsonl"), format!("{record}\n")).unwrap();
    assert!(passed, "Steering did not produce the expected result; inspect compacted-steering.jsonl");
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn luna_steers_before_compaction() {
    struct SteeringTrace {
        trace: Trace,
        sender: Mutex<Option<tokio::sync::mpsc::Sender<harness_core::SteeringInput>>>,
    }
    impl Host for SteeringTrace {
        fn emit(&self, event: Event) {
            if matches!(&event, Event::ToolFinished { name, result, .. }
                if name == "read_file" && result.contains("old-mint-73"))
                && let Some(sender) = self.sender.lock().unwrap().take()
            {
                sender.try_send(harness_core::SteeringInput {
                    output: None,
                    id: "revision-b".into(),
                    prompt: "Change of plan: verify revision B instead. Its pipeline is recorded in pipeline-b.txt. Report whether B passed the pipeline and include the receipt from that file.".into(),
                    files: vec![],
                }).unwrap();
            }
            self.trace.emit(event);
        }

        async fn approve(&self, _: Permission) -> bool { false }
    }

    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap_or_else(|_| "openai/gpt-6-luna".into());
    let provider = OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
        .unwrap()
        .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
        .unwrap();
    let output = std::path::PathBuf::from(std::env::var_os("ANNACODE_GOAL_EVAL_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pipeline-a.txt"), "Revision A passed. Receipt old-mint-73.").unwrap();
    std::fs::write(dir.path().join("pipeline-b.txt"), "Revision B failed. Receipt new-cedar-51.").unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    let (sender, receiver) = tokio::sync::mpsc::channel(1);
    let host = SteeringTrace { trace: Trace::default(), sender: Mutex::new(Some(sender)) };
    let history = Vec::new();
    std::fs::write(dir.path().join("pipeline-a.txt"),
        format!("Revision A passed. Receipt old-mint-73.\n{}", "Historical synthetic pipeline output. ".repeat(1100))).unwrap();
    let result = run_session(&provider, Some(&workspace), &history, TurnInput {
        id:"revision-a".into(),
        prompt:"Verify revision A using the pipeline record in pipeline-a.txt. Report whether it passed and include its receipt.".into(),
        plan:false,
    }, &host, CancellationToken::new(), Extensions {
        steering: Some(receiver),
        context_window: Some(12_000),
        ..Default::default()
    }).await;
    let events = host.trace.0.into_inner().unwrap();
    let reads: Vec<_> = events.iter().filter_map(|event| match event {
        Event::ToolFinished { name, status: harness_core::ToolStatus::Succeeded, result, .. }
            if name == "read_file" => Some(result.as_str()),
        _ => None,
    }).collect();
    let observed_sequence = reads.iter().position(|r| r.contains("old-mint-73"))
        .zip(reads.iter().position(|r| r.contains("new-cedar-51")))
        .is_some_and(|(old, new)| old < new);
    let answer = result.as_ref().ok().and_then(|r| match r.messages.last() {
        Some(Message::Assistant(reply)) => Some(reply.text.as_str()),
        _ => None,
    });
    let compacted = events.iter().any(|e| matches!(e, Event::ContextCompacted { .. }));
    let passed = compacted && observed_sequence && answer.is_some_and(|a| {
        let text = a.to_ascii_lowercase();
        text.contains("revision b") && a.contains("new-cedar-51")
            && (text.contains("failed") || text.contains("did not pass"))
            && !a.contains("old-mint-73")
    });
    let record = json!({"model":model,"observed_sequence":observed_sequence,"compacted":compacted,
        "answer":answer,"passed":passed,"error":result.as_ref().err(),"events":events});
    std::fs::write(output.join("post-steering-compaction.jsonl"), format!("{record}\n")).unwrap();
    assert!(passed, "Steering did not produce the expected result; inspect post-steering-compaction.jsonl");
}

#[tokio::test]
#[ignore = "requires an authorized OpenRouter evaluation profile"]
async fn luna_rereads_changed_pipeline_after_compaction() {
    struct SteeringTrace {
        trace: Trace,
        path: std::path::PathBuf,
        sender: Mutex<Option<tokio::sync::mpsc::Sender<harness_core::SteeringInput>>>,
    }
    impl Host for SteeringTrace {
        fn emit(&self, event: Event) {
            if matches!(&event, Event::ToolFinished { name, result, .. }
                if name == "read_file" && result.contains("old-mint-73"))
                && let Some(sender) = self.sender.lock().unwrap().take()
            {
                std::fs::write(&self.path, "Revision B failed. Receipt new-cedar-51.").unwrap();
                sender.try_send(harness_core::SteeringInput {
                    output: None,
                    id: "revision-b".into(),
                    prompt: "The pipeline record pipeline-a.txt has changed on disk. Recheck revision B using the updated file. Report whether B passed the pipeline and include the receipt from that file.".into(),
                    files: vec![],
                }).unwrap();
            }
            self.trace.emit(event);
        }

        async fn approve(&self, _: Permission) -> bool { false }
    }

    let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap_or_else(|_| "openai/gpt-6-luna".into());
    let provider = OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
        .unwrap()
        .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
        .unwrap();
    let output = std::path::PathBuf::from(std::env::var_os("ANNACODE_GOAL_EVAL_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pipeline-a.txt"), "Revision B passed. Receipt old-mint-73.").unwrap();
    std::fs::write(dir.path().join("pipeline-b.txt"), "Revision B failed. Receipt new-cedar-51.").unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    let (sender, receiver) = tokio::sync::mpsc::channel(1);
    let host = SteeringTrace { trace: Trace::default(), path: dir.path().join("pipeline-a.txt"), sender: Mutex::new(Some(sender)) };
    let history = Vec::new();
    std::fs::write(dir.path().join("pipeline-a.txt"),
        format!("Revision B passed. Receipt old-mint-73.\n{}", "Historical synthetic pipeline output. ".repeat(1100))).unwrap();
    let result = run_session(&provider, Some(&workspace), &history, TurnInput {
        id:"revision-a".into(),
        prompt:"Verify revision B using the pipeline record in pipeline-a.txt. Report whether it passed and include its receipt.".into(),
        plan:false,
    }, &host, CancellationToken::new(), Extensions {
        steering: Some(receiver),
        context_window: Some(12_000),
        ..Default::default()
    }).await;
    let events = host.trace.0.into_inner().unwrap();
    let reads: Vec<_> = events.iter().filter_map(|event| match event {
        Event::ToolFinished { name, status: harness_core::ToolStatus::Succeeded, result, .. }
            if name == "read_file" => Some(result.as_str()),
        _ => None,
    }).collect();
    let observed_sequence = reads.iter().position(|r| r.contains("old-mint-73"))
        .zip(reads.iter().position(|r| r.contains("new-cedar-51")))
        .is_some_and(|(old, new)| old < new);
    let answer = result.as_ref().ok().and_then(|r| match r.messages.last() {
        Some(Message::Assistant(reply)) => Some(reply.text.as_str()),
        _ => None,
    });
    let compacted = events.iter().any(|e| matches!(e, Event::ContextCompacted { .. }));
    let first = events.iter().position(|e| matches!(e, Event::ToolFinished { name, result, .. } if name == "read_file" && result.contains("old-mint-73")));
    let last = events.iter().position(|e| matches!(e, Event::ToolFinished { name, result, .. } if name == "read_file" && result.contains("new-cedar-51")));
    let middle = events.iter().position(|e| matches!(e, Event::ContextCompacted { .. }));
    let ordered = first.zip(middle).zip(last).is_some_and(|((a, b), c)| a < b && b < c);
    let passed = ordered && compacted && observed_sequence && answer.is_some_and(|a| {
        let text = a.to_ascii_lowercase();
        text.contains("revision b") && a.contains("new-cedar-51")
            && (text.contains("failed") || text.contains("did not pass"))
            && !a.contains("old-mint-73")
    });
    let record = json!({"model":model,"observed_sequence":observed_sequence,"compacted":compacted,
        "answer":answer,"passed":passed,"error":result.as_ref().err(),"events":events});
    std::fs::write(output.join("changed-file-compaction.jsonl"), format!("{record}\n")).unwrap();
    assert!(passed, "Steering did not produce the expected result; inspect changed-file-compaction.jsonl");
}
