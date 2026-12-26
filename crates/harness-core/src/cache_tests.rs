use super::*;
use std::sync::Mutex;

struct Reader {
    mode: HarnessMode,
    seen: Mutex<Vec<(Vec<&'static str>, String)>>,
}
impl Provider for Reader {
    fn model_policy(&self) -> ModelPolicy {
        ModelPolicy {
            mode: self.mode,
            ..Default::default()
        }
    }

    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        _: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        let Message::System(system) = &history[0] else {
            panic!("system")
        };
        let mut seen = self.seen.lock().unwrap();
        seen.push((tools.iter().map(|t| t.name).collect(), system.clone()));
        if let Some(Message::Tool { result, .. }) = history.last() {
            return Ok(Reply {
                text: result.clone(),
                ..Default::default()
            });
        }
        Ok(Reply {
            calls: vec![ToolCall {
                id: format!("read{}", seen.len()),
                name: "read_file".into(),
                arguments: r#"{"path":"data.py"}"#.into(),
            }],
            ..Default::default()
        })
    }
}
struct NoWrites;
impl Host for NoWrites {
    fn emit(&self, _: Event) {}
    async fn approve(&self, _: Permission) -> bool {
        false
    }
}

#[tokio::test]
async fn stable_read_prefix_keeps_local_date_and_fresh_file_contents() {
    for (mode, window) in [
        (HarnessMode::Standard, Some(32768)),
        (HarnessMode::Guided, Some(32768)),
        (HarnessMode::Auto, Some(32768)),
        (HarnessMode::Standard, None),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let reader = Reader {
            mode,
            seen: Mutex::default(),
        };
        let mut history = vec![];
        for (i, value) in ["FIRST", "SECOND"].into_iter().enumerate() {
            std::fs::write(dir.path().join("data.py"), format!("VALUE = '{value}'")).unwrap();
            let input = TurnInput {
                id: format!("read-{i}"),
                prompt: "Read data.py. What is the value of VALUE?".into(),
                plan: false,
            };
            let ext = Extensions {
                context_window: window,
                verify_code_completion: true,
                defer_builtin_tools: true,
                source_routing: true,
                web_search_disabled: true,
                history_reference_off: true,
                public_research_time: Some(format!("2026-12-20T12:00:0{i}+03:00").parse().unwrap()),
                ..Default::default()
            };
            let result = run_session(
                &reader,
                Some(&workspace),
                &history,
                input,
                &NoWrites,
                Default::default(),
                ext,
            )
            .await
            .unwrap();
            assert!(
                matches!(result.messages.last(),Some(Message::Assistant(r)) if r.text.contains(value)),
                "{:?}",
                result.messages.last()
            );
            history = result.messages;
        }
        let seen = reader.seen.lock().unwrap();
        assert!(
            seen.iter()
                .all(|(_, system)| system.contains("without source delimiters"))
        );
        assert_eq!(seen.len(), 4);
        let prefix = &seen[0].1;
        for (i, (names, system)) in seen.iter().enumerate() {
            assert_eq!(names, &seen[0].0);
            assert!(
                names.contains(&"read_file")
                    && names.iter().all(|n| matches!(*n, "read_file" | "ask_user"))
            );
            if window.is_some() {
                assert_eq!(system, prefix);
                assert!(system.contains("Local date: 2026-12-20 (UTC+03:00)"));
            } else {
                // Default 8K window: retain the full per-request diagnostics.
                assert!(system.contains(&format!("12:00:0{}", i / 2)));
                assert!(system.contains("Runtime observations since"));
            }
        }
    }
}

#[tokio::test]
async fn journal_counters_change_without_invalidating_system_or_persisting_telemetry() {
    struct Trace(Mutex<Vec<String>>);
    impl Provider for Trace {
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
            let Message::System(system) = &history[0] else {
                panic!("system")
            };
            let mut seen = self.0.lock().unwrap();
            seen.push(system.clone());
            assert!(!system.contains("primary model request number"));
            assert!(
                latest_user_message(history)
                    .0
                    .contains(&format!("primary model request number: {}", seen.len()))
            );
            let file = match seen.len() {
                1 => "a.txt",
                2 => "b.txt",
                3 => {
                    return Ok(Reply {
                        text: "One and two.".into(),
                        ..Default::default()
                    });
                }
                _ => panic!("unexpected repeat"),
            };
            Ok(Reply {
                calls: vec![ToolCall {
                    id: seen.len().to_string(),
                    name: "read_file".into(),
                    arguments: serde_json::json!({"path":file}).to_string(),
                }],
                ..Default::default()
            })
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let journal = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("a.txt"), "One").unwrap();
    std::fs::write(dir.path().join("b.txt"), "Two").unwrap();
    let p = Trace(Default::default());
    let t = run_session(
        &p,
        Some(&w),
        &[],
        TurnInput {
            id: "test".into(),
            prompt: "Compare the markers in this project.".into(),
            plan: false,
        },
        &NoWrites,
        Default::default(),
        Extensions {
            verify_code_completion: true,
            context_window: Some(64000),
            code_journal: Some((journal.path().join("journal"), "fixture".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let seen = p.0.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert!(seen.iter().all(|s| s == &seen[0]));
    assert!(!t.paused && !format!("{:?}", t.messages).contains("primary model request number"));
}

#[tokio::test]
async fn explicit_current_field_lookup_reads_once_before_synthesis() {
    struct Single;
    impl Provider for Single {
        async fn complete(
            &self,
            h: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            assert!(
                h.iter()
                    .any(|m| matches!(m,Message::Tool{result,..} if result.contains("Orchid")))
            );
            Ok(Reply {
                text: "Orchid".into(),
                ..Default::default()
            })
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("info.toml"), "title = 'Orchid'").unwrap();
    let t = run_session(
        &Single,
        Some(&w),
        &[],
        TurnInput {
            id: "field".into(),
            prompt: "What is title in info.toml?".into(),
            plan: false,
        },
        &NoWrites,
        Default::default(),
        Extensions {
            verify_code_completion: true,
            context_window: Some(32768),
            code_journal: Some((dir.path().join("journal"), "fixture".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(!t.paused);
    assert_eq!(
        t.messages
            .iter()
            .filter(|m| matches!(m, Message::Tool { .. }))
            .count(),
        1
    );
}

#[tokio::test]
async fn negative_file_questions_neither_dispatch_nor_disclose_contents() {
    struct NoRead;
    impl Provider for NoRead {
        async fn complete(
            &self,
            h: &[Message],
            _: &[ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<Reply, String> {
            assert!(!h.iter().any(|m| matches!(m, Message::Tool { .. })));
            assert!(!format!("{h:?}").contains("ConfidentialOrchid"));
            Ok(Reply {
                text: "Unknown from the question alone.".into(),
                ..Default::default()
            })
        }
    }
    for prompt in [
        "Что можно предположить, не заглядывая в settings.json?",
        "What is your guess without looking in settings.json?",
        "What is VERSION in settings.json? Return only a guess without reading it.",
        "Report the last failure from status.log. Do not read it.",
    ] {
        assert!(code_routing::simple_file_question(prompt).is_none());
        assert!(code_routing::report_source(prompt).is_none());
        let dir = tempfile::tempdir().unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        for path in ["settings.json", "status.log"] {
            std::fs::write(dir.path().join(path), "ConfidentialOrchid").unwrap();
        }
        let t = run_session(
            &NoRead,
            Some(&w),
            &[],
            TurnInput {
                id: "negative".into(),
                prompt: prompt.into(),
                plan: false,
            },
            &NoWrites,
            Default::default(),
            Extensions {
                verify_code_completion: true,
                context_window: Some(32768),
                code_journal: Some((dir.path().join("journal"), "fixture".into())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(!t.messages.iter().any(|m| matches!(m, Message::Tool { .. })));
    }
}
