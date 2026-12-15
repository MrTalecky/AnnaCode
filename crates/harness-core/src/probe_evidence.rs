//! Receipts for a dashboard running a freshly built binary in a second mount.
//! Only observe authorized run_check calls. Never execute a command from the journal.
use crate::{
    ToolCall, Workspace,
    workspace::{Check, ReviewSnapshot},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let o = Command::new("git")
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .args(args)
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

// Explicit creation still requires a new commit during this task. A unique
// failing reference establishes a different baseline even on a resumed task.
pub(super) fn reference(prompt: &str) -> Option<String> {
    if [
        "create a new commit",
        "make a new commit",
        "commit the changes",
        "сделай коммит",
        "создай коммит",
        "создай новый коммит",
        "закоммить",
        "сделай новый коммит",
    ]
    .iter()
    .any(|s| prompt.contains(s))
    {
        return None;
    }
    let re=regex::Regex::new(r"(?i)\b(?:fail(?:ed|ing)?(?:\s+именно)?\s+(?:на|on|at)|newer than|новее|относительно|базовая ревизия|base commit)\s+[`]?([0-9a-f]{7,40})\b").unwrap();
    let refs = re
        .captures_iter(prompt)
        .map(|c| c[1].to_owned())
        .collect::<std::collections::BTreeSet<_>>();
    (refs.len() == 1).then(|| refs.into_iter().next().unwrap())
}
pub(super) fn descendant(root: &Path, base: &str, head: &str) -> bool {
    let Some(full) = git(
        root,
        &["rev-parse", "--verify", &format!("{base}^{{commit}}")],
    ) else {
        return false;
    };
    full.starts_with(base)
        && full != head
        && git(root, &["merge-base", "--is-ancestor", &full, head]).is_some()
}

#[derive(Default, Serialize, Deserialize, Clone)]
pub(super) struct Evidence {
    build: Option<Build>,
    pub receipt: Option<Receipt>,
}
#[derive(Serialize, Deserialize, Clone)]
struct Build {
    head: String,
    digest: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Receipt {
    pub version: String,
    head: String,
    report: PathBuf,
    digest: String,
    binary: PathBuf,
    sha: String,
    count: usize,
}
impl Receipt {
    pub fn description(&self, ru: bool) -> String {
        let label = if ru {
            "Проверки стенда пройдены"
        } else {
            "Dashboard checks passed"
        };
        format!(
            "{label} ({0}/{0}) · `{1}`",
            self.count,
            self.report.display()
        )
    }
    pub fn summary(&self) -> String {
        serde_json::json!({"head":self.head,"report":self.report,"binary_sha256":self.sha,"verdict":"passed","checks_passed":self.count,"no_ack_during_error":true,"control_passed":true,"event_ack":null}).to_string()
    }
    pub fn review(&self, input: &str) -> crate::independent_review::VerifiedCheck {
        crate::independent_review::VerifiedCheck {
            input: input.to_owned(),
            version: self.version.clone(),
            command: "docker run · probe.py".into(),
            output: self.summary(),
        }
    }
}
fn safe(root: &Path, relative: &Path) -> Option<PathBuf> {
    if !relative.starts_with(".agent-harness")
        || !relative
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    let path = root.join(relative);
    (path.canonicalize().ok()? == path).then_some(path)
}
fn digest(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let mut f = fs::File::open(path).ok()?;
    let meta = f.metadata().ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > 256 * 1024 * 1024 {
        return None;
    }
    let mut h = Sha256::new();
    if std::io::copy(&mut f.by_ref().take(meta.len() + 1), &mut h).ok()? != meta.len() {
        return None;
    }
    Some(format!("{:x}", h.finalize()))
}
impl Evidence {
    pub fn current(&self, root: &Path, version: &str) -> Option<&Receipt> {
        let r = self.receipt.as_ref()?;
        (r.version == version
            && crate::code_journal::head(root)? == r.head
            && digest(&safe(root, &r.report)?)? == r.digest
            && digest(&safe(root, &r.binary)?)? == r.sha)
            .then_some(r)
    }
}
pub(super) enum Attempt {
    Build(PathBuf),
    Run { dir: PathBuf, bin: PathBuf },
    Invalid,
}
fn docker(args: &[String]) -> Option<(Vec<(&str, &str)>, &str, &[String], Option<&str>)> {
    let mut a = args.strip_prefix(&["run".to_string()])?;
    let mut mounts = vec![];
    let mut name = None;
    let mut cwd = None;
    while let Some((flag, rest)) = a.split_first() {
        if !flag.starts_with('-') {
            return Some((mounts, cwd?, rest, name));
        }
        if flag == "--rm" {
            a = rest;
            continue;
        }
        let (v, next) = rest.split_first()?;
        match flag.as_str() {
            "-e" | "--env" => {
                if let Some(n) = v.strip_prefix("RUN_NAME=") {
                    if name.replace(n).is_some() {
                        return None;
                    }
                }
            }
            "-w" | "--workdir" => cwd = Some(v.as_str()),
            "--platform" => {}
            "-v" | "--volume" => mounts.push(v.split_once(':')?),
            "--mount" => {
                if let Some(m) = v.strip_prefix("type=bind,source=") {
                    mounts.push(m.split_once(",target=")?)
                }
            }
            _ => return None,
        }
        a = next;
    }
    None
}
pub(super) fn attempt(w: &Workspace, call: &ToolCall) -> Option<Attempt> {
    let c = serde_json::from_str::<Check>(&call.arguments).ok()?;
    if c.executable != "docker" || c.stdin.is_some() {
        return None;
    }
    let (mounts, cwd, args, name) = docker(&c.args)?;
    let root = w.path();
    if let [go, build, o, dest, package] = args
        && go == "go"
        && build == "build"
        && o == "-o"
        && package.starts_with("./")
        && !package.contains("..")
        && mounts
            .iter()
            .any(|(s, t)| *t == cwd && Path::new(s).canonicalize().ok().as_deref() == Some(root))
    {
        let path = Path::new(dest).strip_prefix(cwd).ok()?;
        if path.starts_with(".agent-harness") && !root.join(path).exists() {
            return Some(Attempt::Build(path.to_owned()));
        }
    }
    let program = match args {
        [py, file] if py == "python3" => file.as_str(),
        [sh, flag, script] if sh == "sh" && flag == "-c" => script
            .rsplit(';')
            .next()?
            .trim()
            .strip_prefix("exec python3 ")?,
        _ => return None,
    };
    if Path::new(program).file_name()?.to_str()? != "probe.py" {
        return None;
    }
    if !mounts.iter().any(|(_, t)| *t == cwd)
        || program.contains("..")
        || !program
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
    {
        return Some(Attempt::Invalid);
    }
    let mount = |target: &str| {
        mounts
            .iter()
            .find(|(_, t)| *t == target)
            .map(|(s, _)| Path::new(s))
    };
    let Some(run) = name.filter(|s| {
        !s.is_empty()
            && s.len() < 128
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
            && *s != ".."
            && *s != "."
    }) else {
        return Some(Attempt::Invalid);
    };
    let Some(dir) = mount("/out")
        .and_then(|p| p.strip_prefix(root).ok())
        .map(|p| p.join(run))
    else {
        return Some(Attempt::Invalid);
    };
    let Some(bin) = mount("/scp").and_then(|p| p.strip_prefix(root).ok()) else {
        return Some(Attempt::Invalid);
    };
    if safe(root, dir.parent()?).is_none()
        || safe(root, bin).is_none()
        || root.join(&dir).try_exists().ok()?
    {
        return Some(Attempt::Invalid);
    }
    Some(Attempt::Run {
        dir,
        bin: bin.into(),
    })
}
fn passed(bytes: &[u8]) -> Option<usize> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let checks = v["checks"].as_object()?;
    (v["verdict"] == "passed"
        && v.get("event_ack")?.is_null()
        && v["control_ack"]["ack_at"].is_number()
        && [
            "both_nodes_started",
            "physical_kill",
            "readiness_failed_closed",
            "baseline_restored",
            "real_write_error",
            "no_ack_during_error",
            "control_passed",
            "readiness_recovered",
        ]
        .iter()
        .all(|k| checks.contains_key(*k))
        && checks.values().all(|v| v == true))
    .then_some(checks.len())
}
impl Evidence {
    pub fn observe(
        &mut self,
        root: &Path,
        attempt: Attempt,
        head: Option<String>,
        before: &ReviewSnapshot,
        after: &ReviewSnapshot,
        output: &str,
    ) -> Option<()> {
        self.receipt = None;
        if let Attempt::Build(_) = attempt {
            self.build = None
        }
        let head = head?;
        if !output.starts_with("exit status: 0\n")
            || crate::code_journal::head(root)? != head
            || !git(root, &["status", "--porcelain", "--untracked-files=no"])?.is_empty()
        {
            return None;
        }
        match attempt {
            Attempt::Invalid => return None,
            Attempt::Build(path) => {
                if !before.same_except_new(after, &path) {
                    return None;
                }
                self.build = Some(Build {
                    head,
                    digest: digest(&safe(root, &path)?)?,
                });
            }
            Attempt::Run { dir, bin } => {
                let build = self.build.as_ref()?;
                if head != build.head
                    || !before.same_except_new(after, &dir)
                    || !output.lines().any(|s| s.starts_with("passed "))
                {
                    return None;
                }
                let report = dir.join("report.json");
                let file = safe(root, &report)?;
                if !file.is_file() || file.metadata().ok()?.len() > 1024 * 1024 {
                    return None;
                }
                let bytes = fs::read(file).ok()?;
                let count = passed(&bytes)?;
                let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
                if v["binary_sha256"]["scp"] != build.digest {
                    return None;
                }
                // A matching file alongside another executable would not prove
                // which one the external runner actually used.
                let mut entries = fs::read_dir(safe(root, &bin)?).ok()?;
                let binary = bin.join(entries.next()?.ok()?.file_name());
                if entries.next().is_some() || digest(&safe(root, &binary)?)? != build.digest {
                    return None;
                }
                self.receipt = Some(Receipt {
                    version: after.version.clone(),
                    head,
                    report,
                    digest: format!("{:x}", Sha256::digest(bytes)),
                    binary,
                    sha: build.digest.clone(),
                    count,
                });
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{code_completion::Gate, code_journal::Journal};
    use serde_json::json;
    use tokio_util::sync::CancellationToken;

    fn commits() -> (tempfile::TempDir, Workspace, String, String) {
        let temp = tempfile::tempdir().unwrap();
        let w = Workspace::open(temp.path()).unwrap();
        let root = w.path();
        git(root, &["init", "-q"]).unwrap();
        let commit = |value: &str| {
            fs::write(root.join("main.go"), value).unwrap();
            git(root, &["add", "main.go"]).unwrap();
            git(
                root,
                &[
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.org",
                    "commit",
                    "-qm",
                    value,
                ],
            )
            .unwrap();
            crate::code_journal::head(root).unwrap()
        };
        let old = commit("failure");
        let head = commit("fixed");
        (temp, w, old, head)
    }
    #[test]
    fn separate_old_failure_from_explicit_new_commit() {
        let (_tmp, w, old, head) = commits();
        let base = &old[..9];
        let task = format!("они показывают fail именно на {base}. нужна новая ревизия");
        assert_eq!(reference(&task).as_deref(), Some(base));
        assert!(descendant(w.path(), base, &head));
        assert!(!descendant(w.path(), base, &old));
        assert!(!descendant(w.path(), &head[..9], &old));
        assert!(!descendant(w.path(), "deadbeef", &head));
        assert_eq!(reference(&format!("{task} сделай новый коммит")), None);
        assert_eq!(reference(&format!("{task} fail на abc1234")), None);
        assert_eq!(reference("see abc1234. return a new sha"), None);
    }
    fn report(sha: &str) -> serde_json::Value {
        json!({"binary_sha256":{"scp":sha},"verdict":"passed","event_ack":null,"control_ack":{"ack_at":42},
       "checks":{"real_write_error":true,"no_ack_during_error":true,"control_passed":true,"readiness_recovered":true,
        "both_nodes_started":true,"physical_kill":true,"readiness_failed_closed":true,"baseline_restored":true}})
    }
    #[test]
    fn contradictory_or_partial_reports_never_pass() {
        let r = report("x");
        for key in r["checks"].as_object().unwrap().keys() {
            let mut incomplete = r.clone();
            incomplete["checks"].as_object_mut().unwrap().remove(key);
            assert!(passed(&serde_json::to_vec(&incomplete).unwrap()).is_none());
            let mut bad = r.clone();
            bad["checks"][key] = json!(false);
            assert!(passed(&serde_json::to_vec(&bad).unwrap()).is_none());
        }
        for (key, value) in [
            ("verdict", json!("failed")),
            ("event_ack", json!(true)),
            ("control_ack", json!(null)),
            ("checks", json!({})),
        ] {
            let mut bad = r.clone();
            bad[key] = value;
            assert!(passed(&serde_json::to_vec(&bad).unwrap()).is_none());
        }
    }
    fn docker_call(args: serde_json::Value) -> ToolCall {
        ToolCall {
            id: "test".into(),
            name: "run_check".into(),
            arguments: json!({"executable":"docker","args":args}).to_string(),
        }
    }
    struct ResumeHost;
    impl crate::Host for ResumeHost {
        fn emit(&self, _: crate::Event) {}
        async fn approve(&self, _: crate::Permission) -> bool {
            panic!("unexpected replay")
        }
    }
    struct ResumeModel(std::sync::atomic::AtomicUsize);
    impl crate::Provider for ResumeModel {
        async fn complete(
            &self,
            history: &[crate::Message],
            _: &[crate::ToolSpec],
            _: impl FnMut(&str) + Send,
        ) -> Result<crate::Reply, String> {
            let text = match self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed) {
                0 => {
                    assert!(
                        matches!(history.first(),Some(crate::Message::System(s)) if s.contains("Verified dashboard probe evidence") && s.contains("trial/report.json"))
                    );
                    "Проверки пройдены.".to_string()
                }
                1 => {
                    let Some(crate::Message::User(packet)) = history.get(1) else {
                        panic!("missing independent review")
                    };
                    let packet: serde_json::Value = serde_json::from_str(packet).unwrap();
                    assert!(packet["original_task"].as_str().unwrap().contains("EFBIG"));
                    let proof: serde_json::Value = serde_json::from_str(
                        packet["successful_check"]["output"].as_str().unwrap(),
                    )
                    .unwrap();
                    assert_eq!(proof["checks_passed"], 8);
                    json!({"status":"passed","task_status":"passed","summary":"Все восемь проверок подтверждены.","revised_answer":format!("SHA {}. Проверки стенда пройдены, 8/8.",proof["head"])}).to_string()
                }
                _ => panic!("unexpected verification loop"),
            };
            Ok(crate::Reply {
                text,
                ..Default::default()
            })
        }
    }
    #[tokio::test]
    async fn dashboard_is_bound_to_build_and_current_checkout_after_resume() {
        let (_tmp, w, old, head) = commits();
        let cancel = CancellationToken::new();
        let root = w.path();
        let task = format!(
            "FAIL именно на {}. Нужна новая ревизия, на которой тот же EFBIG-прогон не выдаёт ACK. Пришли новый SHA",
            &old[..9]
        );
        let gate = || {
            let mut g = Gate::default();
            g.require_checks(&task);
            g.set_baseline(Some(head.clone()));
            g
        };
        let mut g = gate();
        let unrelated = ToolCall {
            id: "test".into(),
            name: "run_check".into(),
            arguments: json!({"executable":"pytest","args":[]}).to_string(),
        };
        assert_eq!(g.before_check(&w, &unrelated), None);
        assert!(g.external_probe());
        assert!(g.needs_final_check(&w, &cancel).await);
        let base = root.join(".agent-harness");
        let bin = base.join("bin");
        let out = base.join("results");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&out).unwrap();
        let snap = || w.review_snapshot(&cancel);
        let build = docker_call(json!([
            "run",
            "--rm",
            "--mount",
            format!("type=bind,source={},target=/src", root.display()),
            "--workdir",
            "/src",
            "-e",
            "GOOS=linux",
            "image",
            "go",
            "build",
            "-o",
            "/src/.agent-harness/app",
            "./cmd/app"
        ]));
        let start = attempt(&w, &build).unwrap();
        let pre = snap().await.unwrap();
        fs::write(base.join("app"), "binary").unwrap();
        let post = snap().await.unwrap();
        g.probe
            .observe(
                root,
                start,
                Some(head.clone()),
                &pre,
                &post,
                "exit status: 0\n",
            )
            .unwrap();
        fs::copy(base.join("app"), bin.join("app")).unwrap();
        let run = docker_call(json!([
            "run",
            "--rm",
            "--platform",
            "linux/arm64",
            "-e",
            "RUN_NAME=trial",
            "-v",
            "/dashboard:/repo",
            "-v",
            format!("{}:/scp", bin.display()),
            "-v",
            format!("{}:/out", out.display()),
            "-w",
            "/repo",
            "image",
            "sh",
            "-c",
            "id; exec python3 tools/probe.py"
        ]));
        let run_start = || attempt(&w, &run).unwrap();
        let ok = run_start();
        let mismatch = run_start();
        let fail = run_start();
        let before = snap().await.unwrap();
        let path = out.join("trial/report.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, report("bad").to_string()).unwrap();
        let after = snap().await.unwrap();
        let stdout = "exit status: 0\npassed None {}";
        assert!(
            g.probe
                .observe(root, mismatch, Some(head.clone()), &before, &after, stdout)
                .is_none()
        );
        assert!(matches!(run_start(), Attempt::Invalid));
        fs::write(
            &path,
            report(&digest(&bin.join("app")).unwrap()).to_string(),
        )
        .unwrap();
        let after = snap().await.unwrap();
        assert!(
            g.probe
                .observe(
                    root,
                    fail,
                    Some(head.clone()),
                    &before,
                    &after,
                    "exit status: 1\npassed"
                )
                .is_none()
        );
        g.probe
            .observe(root, ok, Some(head.clone()), &before, &after, stdout)
            .unwrap();
        g.accept_probe(&w, after.version.clone());
        assert!(!g.needs_final_check(&w, &cancel).await);
        let store = tempfile::tempdir().unwrap();
        let open = |resume| {
            Journal::open(
                store.path().join("task.json"),
                root,
                "model".into(),
                "turn",
                &task,
                resume,
            )
            .unwrap()
        };
        let mut j = open(false);
        j.set_probe(&g.probe);
        j.command(
            &ToolCall {
                id: "log".into(),
                name: "run_check".into(),
                arguments: json!({"executable":"git","args":["status"]}).to_string(),
            },
            Some(after.version.clone()),
            "exit 0 · unverified",
        );
        j.finish(true).unwrap();
        drop(j);
        let saved = open(true);
        let mut resumed = gate();
        resumed.probe = saved.probe().clone();
        assert!(resumed.probe.current(root, &after.version).is_some());
        resumed.accept_probe(&w, after.version.clone());
        assert!(!resumed.needs_final_check(&w, &cancel).await);
        let model = ResumeModel(std::sync::atomic::AtomicUsize::new(0));
        let turn = crate::run_session(
            &model,
            Some(&w),
            &[],
            crate::TurnInput {
                id: "resume".into(),
                prompt: "Продолжить с этого места".into(),
                plan: false,
            },
            &ResumeHost,
            cancel.clone(),
            crate::Extensions {
                context_window: Some(64000),
                code_journal: Some((store.path().join("task.json"), "model".into())),
                resume_code_journal: true,
                verify_code_completion: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(
            matches!(turn.messages.last(),Some(crate::Message::Assistant(r)) if r.text.contains(&head) && r.text.contains("8/8")),
            "{:?}",
            turn.messages.last()
        );
        assert!(!turn.paused);
        resumed.require_checks("create a new commit and repeat the probe");
        assert!(resumed.needs_final_check(&w, &cancel).await);
        let partial = resumed.partial_result(&w, true);
        assert!(
            partial.contains(&head) && partial.contains("8/8"),
            "{partial}"
        );
        fs::write(bin.join("app"), "replacement").unwrap();
        assert!(g.probe.current(root, &after.version).is_none());
        fs::write(bin.join("app"), "binary").unwrap();
        fs::write(&path, "{}").unwrap();
        assert!(g.probe.current(root, &after.version).is_none());
        assert!(g.needs_final_check(&w, &cancel).await);
    }
}
