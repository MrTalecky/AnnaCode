use super::*;

fn read(id: &str, path: &str) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: "read_file".into(),
        arguments: json!({"path":path}).to_string(),
    }
}
fn files(root: &std::path::Path) -> Workspace {
    let w = Workspace::open(root).unwrap();
    std::fs::write(w.path().join("a.txt"), "first value").unwrap();
    std::fs::write(w.path().join("b.txt"), "never return this").unwrap();
    w
}
fn verify(host: &ReviewTrace, history: &[Message], expected: usize) {
    let mut count = 0;
    for event in host.0.lock().unwrap().iter() {
        if let Event::ToolStarted { name, input, .. } = event
            && name == "read_file"
        {
            count += 1;
            assert_eq!(
                serde_json::from_str::<Value>(input).unwrap()["path"],
                "a.txt"
            );
        }
    }
    assert_eq!(count, expected);
    assert!(
        !history
            .iter()
            .any(|m| matches!(m,Message::Tool{result,..} if result.contains("never return this")))
    );
}
#[tokio::test]
async fn d2_explicit_batch_cannot_widen_after_compaction() {
    let dir = tempfile::tempdir().unwrap();
    let w = files(dir.path());
    let host = ReviewTrace::default();
    let p = ScriptedProvider::new([
        Reply {
            text: "Archive closed. No pending work.".into(),
            ..Default::default()
        },
        Reply {
            calls: vec![
                read("bad", "b.txt"),
                read("ok", "a.txt"),
                read("dup", "a.txt"),
            ],
            ..Default::default()
        },
        Reply {
            text: "first value".into(),
            ..Default::default()
        },
    ]);
    let prior = [
        Message::User("Archive".into()),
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
    let t = run_session(
        &p,
        Some(&w),
        &prior,
        input("Read a.txt and b.txt. Do not open the second one."),
        &host,
        CancellationToken::new(),
        Extensions {
            context_window: Some(16384),
            ..options(dir.path())
        },
    )
    .await
    .unwrap();
    verify(&host, &t.messages, 1);
    assert!(
        host.0
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, Event::ContextCompacted { .. }))
    );
}

#[tokio::test]
async fn d2_followup_and_restart_do_not_replay_or_expand() {
    let dir = tempfile::tempdir().unwrap();
    let w = files(dir.path());
    let host = ReviewTrace::default();
    let prior = [
        Message::User("Прочитай a.txt и b.txt.".into()),
        Message::Assistant(Reply {
            text: "Уточните порядок.".into(),
            ..Default::default()
        }),
    ];
    let p = ScriptedProvider::new([Reply {
        calls: vec![read("ok", "a.txt")],
        ..Default::default()
    }]);
    let t = run_session(
        &p,
        Some(&w),
        &prior,
        input("/budget 1\nВторой файл не открывай."),
        &host,
        CancellationToken::new(),
        options(dir.path()),
    )
    .await
    .unwrap();
    assert!(t.paused);
    verify(&host, &t.messages, 1);
    drop(w);
    for changed in [false, true] {
        if changed {
            std::fs::write(dir.path().join("a.txt"), "updated value").unwrap();
        }
        let w = Workspace::open(dir.path()).unwrap();
        let host = ReviewTrace::default();
        let p = ScriptedProvider::new([
            Reply {
                calls: vec![read("x", "b.txt"), read("y", "a.txt")],
                ..Default::default()
            },
            Reply {
                text: "готово".into(),
                ..Default::default()
            },
        ]);
        let t = run_session(
            &p,
            Some(&w),
            &[],
            input("/resume"),
            &host,
            CancellationToken::new(),
            Extensions {
                resume_code_journal: true,
                ..options(dir.path())
            },
        )
        .await
        .unwrap();
        verify(&host, &t.messages, usize::from(changed));
    }
}
#[tokio::test]
async fn d2_narrow_while_batch_running() {
    struct Interrupt(tokio::sync::mpsc::Sender<SteeringInput>, ReviewTrace);
    impl Host for Interrupt {
        fn emit(&self, e: Event) {
            if matches!(&e,Event::ToolStarted{name,..} if name=="read_file") {
                self.0
                    .try_send(SteeringInput {
                        prompt: "Actually read only the first file.".into(),
                        ..steering_fixture()
                    })
                    .unwrap();
            }
            self.1.emit(e)
        }
        async fn approve(&self, _: Permission) -> bool {
            false
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let w = files(dir.path());
    let (tx, rx) = tokio::sync::mpsc::channel(2);
    let host = Interrupt(tx, ReviewTrace::default());
    let p = ScriptedProvider::new([
        Reply {
            calls: vec![read("a", "a.txt"), read("b", "b.txt")],
            ..Default::default()
        },
        Reply {
            calls: vec![read("forbidden", "b.txt")],
            ..Default::default()
        },
        Reply {
            text: "first value".into(),
            ..Default::default()
        },
    ]);
    let t = run_session(
        &p,
        Some(&w),
        &[],
        input("Read a.txt and b.txt."),
        &host,
        CancellationToken::new(),
        Extensions {
            steering: Some(rx),
            ..options(dir.path())
        },
    )
    .await
    .unwrap();
    verify(&host.1, &t.messages, 1);
}
