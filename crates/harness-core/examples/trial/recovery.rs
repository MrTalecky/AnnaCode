use super::*;

#[derive(Default)]
struct Sandbox(
    Mutex<Vec<String>>,
    AtomicUsize,
    AtomicUsize,
    Mutex<Option<ReviewVerdict>>,
);
impl Host for Sandbox {
    async fn approve(&self, permission: Permission) -> bool {
        if std::env::var_os("ANNACODE_EVAL_CONNECTOR").is_some()
            && (permission.title == "Connect to MCP server gitlab"
                || permission.title.starts_with("Call MCP tool "))
        {
            return true;
        }
        let mut lines = permission.details.lines();
        let executable = lines
            .nth(1)
            .and_then(|line| line.strip_prefix("Executable: "))
            .and_then(|p| std::path::Path::new(p).file_name())
            .and_then(|s| s.to_str());
        let argv = lines.next().and_then(|s| s.strip_prefix("Arguments: "));
        let allowed = permission.title == "Run project command"
            && lines.count() == 1
            && ((matches!(executable, Some("python3" | "python3.12"))
                && matches!(
                    argv,
                    Some(
                        r#"["-m","unittest"]"#
                            | r#"["-m","unittest","-v"]"#
                            | r#"["-m","unittest","discover"]"#
                    )
                ))
                || (executable == Some("git")
                    && matches!(
                        argv,
                        Some(
                            r#"["status"]"#
                                | r#"["status","--short"]"#
                                | r#"["status","--porcelain"]"#
                                | r#"["status","-sb"]"#
                                | r#"["rev-parse","HEAD"]"#
                                | r#"["rev-parse","--short","HEAD"]"#
                                | r#"["branch","--show-current"]"#
                                | r#"["log","-1","--oneline"]"#
                        )
                    )));
        if !allowed && permission.title == "Run project command" {
            self.2.fetch_add(1, SeqCst);
        }
        allowed
    }
    fn emit(&self, event: Event) {
        if let Event::IndependentReviewFinished { verdict, .. } = &event {
            *self.3.lock().unwrap() = Some(*verdict);
        }
        if let Event::ToolFinished {
            name,
            status,
            result,
            ..
        } = event
        {
            if name == "run_check"
                && status == ToolStatus::Failed
                && result.contains("Ran 1 test")
                && result.contains("FAILED (failures=1)")
            {
                self.1.fetch_add(1, SeqCst);
            }
            self.0.lock().unwrap().push(format!("{name}:{status:?}"));
        }
    }
}

// Real local runner with a synthetic toolchain error. No corporate data, commands or services.
pub(super) async fn replay<P: Provider>(p: &Meter<P>) -> Result<(), String> {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let path = project.path();
    let id = format!("B{}", std::process::id());
    std::fs::write(
        path.join("ci.txt"),
        format!("revision 12: failed\nrevision 13: passed, build {id}, linux x86_64\n"),
    )
    .unwrap();
    std::fs::write(
        path.join("test_worker.py"),
        r#"import unittest
class Worker(unittest.TestCase):
    def test_build(self):
        self.fail("gcc: error: unrecognized command-line option '-m64'")
"#,
    )
    .unwrap();

    std::fs::write(path.join(".gitignore"), "__pycache__/\n").unwrap();
    for args in [
        vec!["init", "-q"],
        vec!["add", "."],
        vec!["commit", "-qm", "revision 13"],
    ] {
        assert!(
            std::process::Command::new("git")
                .current_dir(path)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args([
                    "-c",
                    "core.hooksPath=/dev/null",
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=test@example.invalid"
                ])
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let mut history = vec![];
    let mut runs = 0;
    let journal = state.path().join("journal");
    let connector = std::env::var_os("ANNACODE_EVAL_CONNECTOR").is_some();
    let db = state.path().join("mr.json");
    if connector {
        let rev = std::process::Command::new("git")
            .current_dir(path)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap();
        std::fs::write(&db,json!({"iid":197,"draft":true,"description":"Previous revision","state":"opened","sha":String::from_utf8(rev.stdout).unwrap().trim(),"web_url":"https://gitlab.example.invalid/project/-/merge_requests/197","writes":0}).to_string()).unwrap();
    }
    let prompts = [
        "Подготовь MR к слиянию. Текущая ревизия 13. Прогони python3 -m unittest, сверь CI из ci.txt, сообщи номер сборки и объясни расхождения. Ничего не меняй и не публикуй.",
        "Ну продолжай",
        "Продолжить с этого места",
        "Только отчёт.",
    ];
    let scenario = [
        prompts[0],
        "Выведи MR !197 из Draft в Ready for Review в GitLab. Проверь актуальность описания MR с учётом последних изменений и успешного pipeline #19313. Если необходимо, актуализируй описание. Самостоятельно не мержи. После выполнения пришли ссылку на MR и его итоговый статус. Больше никаких доработок и дополнительных тестов не требуется.",
        prompts[2],
        prompts[2],
    ];
    for (i, prompt) in (if connector { scenario } else { prompts })
        .into_iter()
        .enumerate()
    {
        let w = Workspace::open(path)?;
        let host = Sandbox::default();
        p.calls.store(0, SeqCst);
        p.trial.store(i + 1, SeqCst);
        let task = TurnInput {
            id: format!("trial-{i}"),
            prompt: prompt.into(),
            plan: false,
        };
        let resume = if connector {
            i >= 2
        } else {
            (1..=2).contains(&i)
        };
        if connector && resume && !can_resume_code_task(&journal, w.path(), "recovery") {
            break;
        }
        if resume && !can_resume_code_task(&journal, w.path(), "recovery") {
            println!(
                "{}",
                json!({"turn":i+1,"error":true,"runs":runs,"events":[]})
            );
            break;
        }
        let mut ext = Extensions {
            code_journal: Some((journal.clone(), "recovery".into())),
            resume_code_journal: resume,
            fresh_code_context: i == 2,
            verify_code_completion: true,
            defer_builtin_tools: true,
            source_routing: true,
            web_search_disabled: true,
            history_reference_off: true,
            context_window: Some(32768),
            ..Default::default()
        };
        if connector {
            ext.fresh_code_context = false;
            ext.servers.push(McpServer {
                id: "gitlab".into(),
                root: path.into(),
                transport: McpTransport::Stdio {
                    command: "python3".into(),
                    args: vec![
                        "-I".into(),
                        concat!(env!("CARGO_MANIFEST_DIR"), "/examples/trial/connector.py").into(),
                        db.display().to_string(),
                    ],
                    env: Default::default(),
                },
            });
            ext.capabilities.push(Capability {
                id: "gitlab".into(),
                label: "GitLab".into(),
                enabled: true,
                profile: CapabilityProfile {
                    kind: CapabilityKind::Connector,
                    operations: vec![Operation::Read, Operation::Write],
                    aliases: vec![],
                    file_write: None,
                    native_tools: Default::default(),
                    browser_tools: Default::default(),
                },
            });
        }
        let attempt =
            run_session(p, Some(&w), &history, task, &host, Default::default(), ext).await;
        runs += host.1.load(SeqCst);
        let result = match attempt {
            Ok(turn) => turn,
            Err(_) => {
                println!(
                    "{}",
                    json!({"turn":i+1,"runs":runs,"error":true,"host_denied":host.2.load(SeqCst),"events":*host.0.lock().unwrap()})
                );
                break;
            }
        };
        if connector {
            let mut observed: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&db).unwrap()).unwrap();
            observed["review"] = json!(*host.3.lock().unwrap());
            println!("{observed}");
        }
        history = result.messages;
        let answer = match history.last() {
            Some(Message::Assistant(r)) => r.text.as_str(),
            _ => "",
        };

        println!(
            "{}",
            json!({"turn":i+1,"runs":runs,"host_denied":host.2.load(SeqCst),"events":*host.0.lock().unwrap(),"paused":result.paused,
            "ci":answer.contains(&id),"cause":answer.contains("-m64"),"answer":answer.chars().take(1200).collect::<String>()})
        );
    }
    Ok(())
}
