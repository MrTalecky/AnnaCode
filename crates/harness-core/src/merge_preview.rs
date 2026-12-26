// A successful trial merge in a linked worktree must not silently become
// a second merge in the user's checkout when the agent switches paths.
use crate::{Message, ToolCall, workspace::Check};
use std::path::Path;

pub(super) fn pending(root: &Path) -> bool {
    let marker = root.join(".git");
    if marker.is_dir() {
        return marker.join("MERGE_HEAD").is_file();
    }
    if !marker.is_file() {
        return false;
    }
    std::process::Command::new("git")
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .args(["rev-parse", "--verify", "--quiet", "MERGE_HEAD"])
        .output()
        .is_ok_and(|out| out.status.success())
}

// A -C argument can point anywhere inside the checkout, including a
// subdirectory of the trial. Resolve both sides using the same Git boundary.
fn merge(root: &Path, call: &ToolCall) -> Option<(std::path::PathBuf, bool)> {
    if call.name != "run_check" {
        return None;
    }
    let check: Check = serde_json::from_str(&call.arguments).ok()?;
    if check.executable != "git" {
        return None;
    }
    let mut dir = root.to_owned();
    let mut args = check.args.iter().map(String::as_str);
    loop {
        match args.next()? {
            "merge" => break,
            "-C" => dir.push(args.next()?),
            flag if flag.starts_with("-C") => dir.push(&flag[2..]),
            "-c" => {
                args.next()?;
            }
            "--no-pager" | "--no-optional-locks" => (),
            _ => return None,
        }
    }
    let mut preview = false;
    for arg in args.take_while(|arg| *arg != "--") {
        match arg {
            "--abort" | "--continue" | "--quit" | "--help" => return None,
            "--no-commit" => preview = true,
            "--commit" => preview = false,
            _ => (),
        }
    }
    let dir = dir.canonicalize().ok()?;
    if !dir.starts_with(root) {
        return None;
    }
    let checkout = dir
        .ancestors()
        .find(|p| *p == root || p.join(".git").exists())?;
    Some((checkout.to_owned(), preview))
}

pub(super) fn issue(root: &Path, history: &[Message], call: &ToolCall) -> Option<String> {
    if merge(root, call)?.0 != root {
        return None;
    }
    let mut checked = std::collections::HashSet::new();
    for message in history.iter().rev() {
        let Message::Assistant(reply) = message else {
            continue;
        };
        for (dir, preview) in reply.calls.iter().filter_map(|c| merge(root, c)) {
            if preview
                && dir != root
                && dir.join(".git").is_file()
                && checked.insert(dir.clone())
                && pending(&dir)
            {
                return Some("A trial merge is still open in a linked worktree. No command ran. Keep the checks and fixes in that worktree. Do not start a second merge in the active checkout. Ask the user before switching the merge target.".into());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reply;

    #[tokio::test]
    async fn open_worktree_trial_prevents_second_merge_in_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let run = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .current_dir(&root)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgSign=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(&["init", "-b", "main"]);
        run(&["commit", "--allow-empty", "-m", "base"]);
        run(&["worktree", "add", "--detach", "trial", "HEAD"]);
        run(&["commit", "--allow-empty", "-m", "next"]);
        let call = |args: &[&str]| ToolCall {
            id: "test".into(),
            name: "run_check".into(),
            arguments: serde_json::json!({"executable":"git","args":args}).to_string(),
        };
        let preview = ["-C", "trial", "merge", "--no-ff", "--no-commit", "main"];
        let history = [Message::Assistant(Reply {
            calls: vec![call(&preview)],
            ..Default::default()
        })];
        let merge = call(&["merge", "--no-ff", "--no-commit", "main"]);
        run(&preview);
        assert!(pending(&root.join("trial")));
        let trial = crate::Workspace::open(&root.join("trial")).unwrap();
        struct Offline;
        impl crate::Provider for Offline {
            async fn complete(
                &self,
                _: &[Message],
                _: &[crate::ToolSpec],
                _: impl FnMut(&str) + Send,
            ) -> Result<Reply, String> {
                Err("Could not connect to the model provider.".into())
            }
        }
        impl crate::Host for Offline {
            fn emit(&self, _: crate::Event) {}
            async fn approve(&self, _: crate::Permission) -> bool {
                panic!("no action expected")
            }
        }
        let turn = crate::run_session(
            &Offline,
            Some(&trial),
            &[],
            crate::TurnInput {
                id: "prepare".into(),
                prompt: "/budget 5\nПодготовь к мержу".into(),
                plan: false,
            },
            &Offline,
            crate::CancellationToken::new(),
            crate::Extensions {
                code_journal: Some((root.join("journal.json"), "fixture".into())),
                context_window: Some(64000),
                verify_code_completion: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(turn.paused);
        assert!(
            matches!(turn.messages.last(),Some(Message::Assistant(r))
            if r.text.contains("connect_failed") && r.text.contains("git diff --cached") && !r.text.contains("/resume")),
            "{:?}",
            turn.messages.last()
        );
        assert!(!pending(&root));
        assert!(issue(&root, &history, &merge).is_some());
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::create_dir(root.join("trial/src")).unwrap();
        let nested = [Message::Assistant(Reply {
            calls: vec![call(&["-C", "trial/src", "merge", "--no-commit", "main"])],
            ..Default::default()
        })];
        for args in [
            vec!["-C", "src", "merge", "--no-ff", "--no-commit", "main"],
            vec!["-c", "commit.gpgSign=false", "-Csrc", "merge", "main"],
        ] {
            assert!(issue(&root, &history, &call(&args)).is_some());
            assert!(issue(&root, &nested, &call(&args)).is_some());
        }
        assert!(issue(&root, &history, &call(&["status"])).is_none());
        assert!(issue(&root, &history, &call(&["merge", "--abort"])).is_none());
        assert!(issue(&root, &history, &call(&preview)).is_none());
        run(&["-C", "trial", "merge", "--abort"]);
        assert!(issue(&root, &history, &merge).is_none());
    }
}
