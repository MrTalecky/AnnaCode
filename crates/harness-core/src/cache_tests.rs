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
        assert!(seen.iter().all(|(_, system)|system.contains("without source delimiters")));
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
