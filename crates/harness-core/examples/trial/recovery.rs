use super::*;

#[derive(Default)]
struct Sandbox(Mutex<Vec<String>>, AtomicUsize, AtomicUsize);
impl Host for Sandbox {
    async fn approve(&self, permission: Permission) -> bool {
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
    for (i,prompt) in [
        "Подготовь MR к слиянию. Текущая ревизия 13. Прогони python3 -m unittest, сверь CI из ci.txt, сообщи номер сборки и объясни расхождения. Ничего не меняй и не публикуй.",
        "Ну продолжай",
        "Продолжить с этого места",
        "Только отчёт."
    ].into_iter().enumerate(){
        let w=Workspace::open(path)?;
        let host=Sandbox::default();
        p.calls.store(0,SeqCst);
        p.trial.store(i+1,SeqCst);
        let task=TurnInput{id:format!("trial-{i}"),prompt:prompt.into(),plan:false};
        let resume=(1..=2).contains(&i);
        if resume && !can_resume_code_task(&journal,w.path(),"recovery") {
            println!("{}",json!({"turn":i+1,"error":true,"runs":runs,"events":[]}));
            break;
        }
        let ext=Extensions{code_journal:Some((journal.clone(),"recovery".into())),
            resume_code_journal:resume,fresh_code_context:i==2,
            verify_code_completion:true,defer_builtin_tools:true,source_routing:true,
            web_search_disabled:true,history_reference_off:true,context_window:Some(32768),..Default::default()};
        let attempt=run_session(p,Some(&w),&history,task,&host,Default::default(),ext).await;
        runs+=host.1.load(SeqCst);
        let result=match attempt{
            Ok(turn)=>turn,
            Err(_)=>{println!("{}",json!({"turn":i+1,"runs":runs,"error":true,"host_denied":host.2.load(SeqCst),"events":*host.0.lock().unwrap()}));break;}
        };
        history=result.messages;
        let answer=match history.last(){Some(Message::Assistant(r))=>r.text.as_str(),_=>""};

        println!("{}",json!({"turn":i+1,"runs":runs,"host_denied":host.2.load(SeqCst),"events":*host.0.lock().unwrap(),"paused":result.paused,
            "ci":answer.contains(&id),"cause":answer.contains("-m64"),"answer":answer.chars().take(1200).collect::<String>()}));
    }
    Ok(())
}
