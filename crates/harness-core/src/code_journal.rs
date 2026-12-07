use std::{io::ErrorKind, path::{Path, PathBuf}};

use serde::{Deserialize, Serialize};

use crate::workspace::{Check, CheckResults};

const VERSION: u32 = 1;

#[derive(Deserialize, Serialize)]
struct Snapshot {
    version: u32,
    workspace: PathBuf,
    provider: String,
    task: String,
    original_request: String,
    progress: Option<String>,
    checks: Vec<(Check, u64, String)>,
}

pub(crate) struct Journal {
    path: PathBuf,
    snapshot: Snapshot,
    resumed: bool,
}

fn read(path: &Path) -> Option<Snapshot> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(512 * 1024).read_to_end(&mut bytes).ok()?;
    serde_json::from_slice::<Snapshot>(&bytes).ok().filter(|snapshot| snapshot.version == VERSION)
}

pub fn can_resume(path: &Path, workspace: &Path, provider: &str) -> bool {
    read(path).is_some_and(|snapshot| snapshot.workspace == workspace && snapshot.provider == provider)
}

pub fn clear(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Could not clear the Code task journal: {error}")),
    }
}

impl Journal {
    pub fn open(path: PathBuf, workspace: &Path, provider: String, task: &str, request: &str, resume: bool) -> Result<Self, String> {
        if resume && let Some(snapshot) = read(&path)
            && snapshot.workspace == workspace && snapshot.provider == provider
        {
            return Ok(Self { path, snapshot, resumed: true });
        }
        clear(&path)?;
        let original_request = request.chars().take(6_000).collect();
        Ok(Self {
            path,
            snapshot: Snapshot {
                version: VERSION, workspace: workspace.into(), provider, task: task.into(),
                original_request, progress: None, checks: Vec::new(),
            },
            resumed: false,
        })
    }

    pub fn resumed(&self) -> bool { self.resumed }

    pub fn has_unfinished_progress(&self) -> bool {
        self.resumed && self.snapshot.progress.as_deref()
            .and_then(|progress| serde_json::from_str::<serde_json::Value>(progress).ok())
            .is_some_and(|progress| progress["first_unfinished"].is_u64())
    }


    pub fn restore_checks(&mut self, input: &str) -> CheckResults {
        CheckResults::restore(input, std::mem::take(&mut self.snapshot.checks))
    }

    pub fn handoff(&self) -> Option<String> {
        self.resumed.then(|| {
            serde_json::json!({
                "task_id": self.snapshot.task,
                "original_request": self.snapshot.original_request,
                "progress": self.snapshot.progress.as_deref().and_then(|value| serde_json::from_str::<serde_json::Value>(value).ok()),
                "recorded_checks": self.snapshot.checks.iter().map(|(check, _, output)| serde_json::json!({
                    "command": check,
                    "previous_result": output.chars().take(500).collect::<String>(),
                })).collect::<Vec<_>>(),
            }).to_string()
        })
    }

    pub fn save(&mut self, progress: Option<&str>, checks: &CheckResults) -> Result<(), String> {
        if let Some(progress) = progress {
            self.snapshot.progress = Some(progress.to_owned());
        }
        self.snapshot.checks = checks.snapshot();
        if self.snapshot.progress.is_none() && self.snapshot.checks.is_empty() && !self.path.exists() {
            return Ok(());
        }
        let write = || -> Result<(), Box<dyn std::error::Error>> {
            let directory = self.path.parent().ok_or("Code task journal has no storage directory.")?;
            std::fs::create_dir_all(directory)?;
            let mut file = tempfile::NamedTempFile::new_in(directory)?;
            serde_json::to_writer(&mut file, &self.snapshot)?;
            file.as_file().sync_all()?;
            file.persist(&self.path)?;
            #[cfg(unix)]
            std::fs::File::open(directory)?.sync_all()?;
            Ok(())
        };
        write().map_err(|error| format!("Could not save Code task progress: {error}"))
    }
}
