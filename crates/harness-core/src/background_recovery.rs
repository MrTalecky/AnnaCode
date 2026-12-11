//! Replay model decisions to rebuild turn-local routing state. Only operations with
//! an explicit replay contract may run again after a worker exits.
use crate::{Reply, ToolCall, Workspace, independent_review::ReviewOutcome};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(crate) fn load<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    match fs::File::open(path) {
        Ok(file) => serde_json::from_reader(file)
            .map(Some)
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn save(path: &Path, value: &impl Serialize) -> Result<(), String> {
    checkpoint_file(path, value)?
        .persist_noclobber(path)
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn replace(path: &Path, value: &impl Serialize) -> Result<(), String> {
    checkpoint_file(path, value)?
        .persist(path)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn checkpoint_file(path: &Path, value: &impl Serialize) -> Result<tempfile::NamedTempFile, String> {
    let file = tempfile::NamedTempFile::new_in(path.parent().ok_or("Missing recovery directory")?)
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(file.as_file(), value).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    Ok(file)
}

pub(crate) struct Journal {
    dir: PathBuf,
    round: usize,
    operation: usize,
}

impl Journal {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            round: 0,
            operation: 0,
        }
    }
    pub(crate) fn has_next(&self) -> Result<bool, String> {
        self.dir
            .join(format!("reply-{}", self.round + 1))
            .try_exists()
            .map_err(|e| e.to_string())
    }
    pub(crate) fn next(&mut self) -> Result<Option<Reply>, String> {
        self.round += 1;
        self.operation = 0;
        load(&self.dir.join(format!("reply-{}", self.round)))
    }
    pub(crate) fn record(&self, reply: &Reply) -> Result<(), String> {
        save(&self.dir.join(format!("reply-{}", self.round)), reply)
    }
    pub(crate) fn review(&self) -> Result<Option<ReviewOutcome>, String> {
        load(&self.dir.join(format!("review-{}", self.round)))
    }

    pub(crate) fn record_review(&self, outcome: &ReviewOutcome) -> Result<(), String> {
        save(&self.dir.join(format!("review-{}", self.round)), outcome)
    }

    pub(crate) fn enter(&mut self, call: &ToolCall) -> Result<(), String> {
        self.operation += 1;
        if !matches!(
            call.name.as_str(),
            "task_start"
                | "route_result"
                | crate::task_progress::TOOL
                | "load_tools"
                | "read_file"
                | "read_artifact"
                | "write_artifact"
                | "user_message"
                | "ask_user"
        ) {
            fs::File::create(self.dir.join("unreplayable")).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub(crate) fn read(
        &self,
        f: impl FnOnce() -> Result<String, String>,
    ) -> Result<String, String> {
        let path = self
            .dir
            .join(format!("read-{}-{}", self.round, self.operation));
        if let Some(result) = load(&path)? {
            return result;
        }
        let result = f();
        save(&path, &result)?;
        result
    }
    pub(crate) fn already_saved(
        &self,
        workspace: &Workspace,
        name: &str,
        content: &str,
    ) -> Result<bool, String> {
        let intent = self
            .dir
            .join(format!("write-{}-{}", self.round, self.operation));
        let target = workspace.path().join(crate::ARTIFACT_DIRECTORY).join(name);
        if let Some(expected) = load::<PathBuf>(&intent)? {
            if expected != target {
                return Err("The background artifact destination changed.".into());
            }
            if target.try_exists().map_err(|e| e.to_string())? {
                use std::io::Read;
                let mut actual = Vec::new();
                let path = workspace.artifact_file(Path::new(name))?;
                fs::File::open(path)
                    .and_then(|f| f.take(content.len() as u64 + 1).read_to_end(&mut actual))
                    .map_err(|e| e.to_string())?;
                return if actual == content.as_bytes() {
                    Ok(true)
                } else {
                    Err("The background artifact changed after the worker stopped.".into())
                };
            }
            if self
                .dir
                .join(format!("saved-{}-{}", self.round, self.operation))
                .exists()
            {
                return Err("The previously saved background artifact is missing.".into());
            }
        } else {
            if target.try_exists().map_err(|e| e.to_string())? {
                return Err(format!("An artifact named {name} already exists."));
            }
            save(&intent, &target)?;
        }
        Ok(false)
    }
    pub(crate) fn written(&self) -> Result<(), String> {
        let path = self
            .dir
            .join(format!("saved-{}-{}", self.round, self.operation));
        if !path.exists() {
            save(&path, &true)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_review_feedback_only_for_its_recorded_round() {
        let job = tempfile::tempdir().unwrap();
        let open = || Journal::new(job.path().to_owned());
        let mut journal = open();
        journal.next().unwrap();
        journal.record(&Reply::default()).unwrap();
        journal
            .record_review(&ReviewOutcome {
                passed_workspace_version: None,
                text: "The result is still unverified.".into(),
                next_step: Some("Check the output.".into()),
                criterion: None,
            })
            .unwrap();

        let mut resumed = open();
        assert!(resumed.has_next().unwrap());
        resumed.next().unwrap();
        assert_eq!(
            resumed.review().unwrap().unwrap().next_step.as_deref(),
            Some("Check the output.")
        );
        assert!(!resumed.has_next().unwrap());
        resumed.next().unwrap();
        assert!(resumed.review().unwrap().is_none());
    }

    #[test]
    fn verifies_committed_write_at_restart_and_detects_external_changes() {
        let job = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let open = || Journal::new(job.path().to_owned());
        let mut journal = open();
        let call = ToolCall {
            id: "write-1".into(),
            name: "write_artifact".into(),
            arguments: "{}".into(),
        };
        let reply = Reply {
            calls: vec![call.clone()],
            ..Default::default()
        };
        assert!(journal.next().unwrap().is_none());
        journal.record(&reply).unwrap();
        journal.enter(&call).unwrap();
        assert!(
            !journal
                .already_saved(&workspace, "draft.txt", "draft")
                .unwrap()
        );
        let artifacts = workspace.path().join(crate::ARTIFACT_DIRECTORY);
        fs::create_dir_all(&artifacts).unwrap();
        let path = artifacts.join("draft.txt");
        fs::write(&path, b"draft").unwrap();
        // A process can die after the write and before recording its completion.
        let mut resumed = open();
        let previous = resumed.next().unwrap().unwrap();
        resumed.enter(&previous.calls[0]).unwrap();
        assert!(
            resumed
                .already_saved(&workspace, "draft.txt", "draft")
                .unwrap()
        );
        resumed.written().unwrap();
        fs::write(&path, b"new content").unwrap();
        assert!(
            resumed
                .already_saved(&workspace, "draft.txt", "draft")
                .is_err()
        );
        fs::remove_file(path).unwrap();
        assert!(
            resumed
                .already_saved(&workspace, "draft.txt", "draft")
                .is_err()
        );
    }
}
