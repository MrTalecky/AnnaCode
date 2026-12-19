use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};

const MAX_PATCH: usize = 512 * 1024;

#[derive(Clone)]
pub struct ReviewStore {
    directory: PathBuf,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct WorktreeReview {
    pub base: String,
    pub files: Vec<String>,
    pub patch: String,
    pub applied_files: BTreeSet<String>,
}

#[derive(Deserialize, Serialize)]
struct Record {
    project: PathBuf,
    base: String,
    patches: BTreeMap<String, String>,
    applied_files: BTreeSet<String>,
}

impl Record {
    fn review(self) -> WorktreeReview {
        WorktreeReview {
            base: self.base,
            files: self.patches.keys().cloned().collect(),
            patch: self.patches.into_values().collect(),
            applied_files: self.applied_files,
        }
    }
}

impl ReviewStore {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    fn path(&self, id: &str) -> Result<PathBuf, String> {
        let (turn, agent) = id.split_once('-').ok_or("Invalid review ID.")?;
        if turn.len() != 32
            || !turn.bytes().all(|byte| byte.is_ascii_hexdigit())
            || agent.starts_with('0')
            || !agent.bytes().all(|byte| byte.is_ascii_digit())
            || agent.parse::<usize>().is_err()
        {
            return Err("Invalid review ID.".into());
        }
        Ok(self.directory.join(format!("{id}.json")))
    }

    fn load(&self, project: &Path, id: &str) -> Result<Record, String> {
        let data = fs::read(self.path(id)?).map_err(|error| error.to_string())?;
        let record: Record = serde_json::from_slice(&data).map_err(|error| error.to_string())?;
        if record.project != project {
            return Err("Open the original project to review this patch.".into());
        }
        Ok(record)
    }

    pub fn read(&self, project: &Path, id: &str) -> Result<WorktreeReview, String> {
        Ok(self.load(project, id)?.review())
    }

    pub fn apply(
        &self,
        project: &Path,
        id: &str,
        files: &[String],
    ) -> Result<WorktreeReview, String> {
        let mut record = self.load(project, id)?;
        if files.is_empty() || files.iter().any(|file| !record.patches.contains_key(file)) {
            return Err("Select files from this subagent's patch.".into());
        }
        let selected: BTreeSet<_> = files
            .iter()
            .filter(|file| !record.applied_files.contains(*file))
            .cloned()
            .collect();
        if selected.is_empty() {
            return Ok(record.review());
        }
        git_base(project)?;
        let mut patch =
            tempfile::NamedTempFile::new_in(&self.directory).map_err(|error| error.to_string())?;
        for file in &selected {
            patch
                .write_all(record.patches[file].as_bytes())
                .map_err(|error| error.to_string())?;
        }
        record.applied_files.extend(selected);
        let marker = self.stage(&record)?;
        let mut command = git(project);
        command
            .args([
                "-c",
                "apply.ignoreWhitespace=no",
                "apply",
                "--whitespace=nowarn",
                "--",
            ])
            .arg(patch.path());
        output(command).map_err(|error| format!("Could not apply the selected changes. Review the current project changes and try again.\n{error}"))?;
        marker.persist(self.path(id)?).map_err(|error| {
            format!("Patch applied, but its review status could not be saved: {error}")
        })?;
        Ok(record.review())
    }

    fn stage(&self, record: &Record) -> Result<tempfile::NamedTempFile, String> {
        let mut file =
            tempfile::NamedTempFile::new_in(&self.directory).map_err(|error| error.to_string())?;
        serde_json::to_writer(&mut file, record).map_err(|error| error.to_string())?;
        Ok(file)
    }

    // A draft is invisible to the review UI until an explicit resume. Never
    // replace an existing review (it may already be partially applied).
    fn drafts(&self) -> Self {
        Self::new(self.directory.join("pending"))
    }

    pub(super) fn restore_draft(&self, project: &Path, id: &str) -> Result<Option<WorktreeReview>, String> {
        let drafts = self.drafts();
        if !self.path(id)?.try_exists().map_err(|e| e.to_string())? {
            if !drafts.path(id)?.try_exists().map_err(|e| e.to_string())? {
                return Ok(None);
            }
            let record = drafts.load(project, id)?;
            self.stage(&record)?.persist_noclobber(self.path(id)?).map_err(|e| e.to_string())?;
        }
        let review = self.read(project, id)?;
        self.clear_draft(id)?;
        Ok(Some(review))
    }

    pub(super) fn clear_draft(&self, id: &str) -> Result<(), String> {
        match fs::remove_file(self.drafts().path(id)?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    pub fn clear(&self) -> Result<(), String> {
        match fs::remove_dir_all(&self.directory) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

fn git(project: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(project)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath="])
        .stdin(Stdio::null());
    command
}

fn output(mut command: Command) -> Result<Vec<u8>, String> {
    let result = command.output().map_err(|error| format!("Git: {error}"))?;
    if result.status.success() {
        return Ok(result.stdout);
    }
    let error = String::from_utf8_lossy(&result.stderr);
    Err(format!(
        "Git exited with {}. {}",
        result.status,
        error.trim().chars().take(2_000).collect::<String>()
    ))
}

pub(super) fn git_base(project: &Path) -> Result<String, String> {
    let mut root = git(project);
    root.args(["rev-parse", "--show-toplevel"]);
    let root = String::from_utf8(output(root)?).map_err(|error| error.to_string())?;
    if fs::canonicalize(root.trim_end_matches(['\r', '\n']))
        .ok()
        .as_deref()
        != Some(project)
    {
        return Err("Attach the Git repository root to create a worktree.".into());
    }
    let mut head = git(project);
    head.args(["rev-parse", "--verify", "HEAD^{commit}"]);
    let head = String::from_utf8(output(head)?).map_err(|error| error.to_string())?;
    Ok(head.trim().to_owned())
}

fn session_branch(path: &Path) -> Result<String, String> {
    let session = path.file_name().and_then(|name| name.to_str()).ok_or("Missing session ID.")?;
    Ok(format!("codex/session-{session}"))
}

pub fn create_session_worktree(project: &Path, path: &Path) -> Result<String, String> {
    let base = git_base(project)?;
    let branch = session_branch(path)?;
    let mut add = git(project);
    add.args(["worktree", "add", "-b", &branch, "--"]).arg(path).arg(&base);
    output(add)?;
    Ok(base)
}

fn add_detached_worktree(project: &Path, path: &Path, base: &str) -> Result<(), String> {
    let mut add = git(project);
    add.args(["worktree", "add", "--detach", "--"]).arg(path).arg(base);
    output(add).map(|_| ())
}

pub fn rollback_session_worktree(project: &Path, path: &Path, base: &str) -> Result<(), String> {
    let reference = format!("refs/heads/{}", session_branch(path)?);
    let mut remove = git(project);
    remove.args(["worktree", "remove", "--"]).arg(path);
    output(remove)?;
    let mut delete = git(project);
    // Keep the branch if its tip advanced since creation.
    delete.args(["update-ref", "-d", &reference, base]);
    output(delete).map(|_| ())
}

pub(super) struct IsolatedWorktree {
    project: PathBuf,
    directory: tempfile::TempDir,
    base: String,
}

impl IsolatedWorktree {
    pub fn open(project: PathBuf, base: String) -> Result<Self, String> {
        let directory = tempfile::Builder::new()
            .prefix("agent-harness-")
            .tempdir()
            .map_err(|error| error.to_string())?;
        let worktree = Self {
            project,
            directory,
            base,
        };
        add_detached_worktree(&worktree.project, &worktree.path(), &worktree.base)?;
        Ok(worktree)
    }

    pub fn path(&self) -> PathBuf {
        self.directory.path().join("checkout")
    }

    pub fn publish(&self, store: &ReviewStore, id: &str) -> Result<bool, String> {
        self.capture(store, id, false)
    }

    pub(super) fn checkpoint(&self, store: &ReviewStore, id: &str) -> Result<(), String> {
        if !self.capture(&store.drafts(), id, true)? {
            store.clear_draft(id)?;
        }
        Ok(())
    }

    fn capture(&self, store: &ReviewStore, id: &str, draft: bool) -> Result<bool, String> {
        let path = self.path();
        let mut files = git(&path);
        files.args([
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            &self.base,
            "--",
        ]);
        let paths = output(files)?;
        let mut patches = BTreeMap::new();
        let mut size = 0;
        for file in paths
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
        {
            let file =
                std::str::from_utf8(file).map_err(|_| "A changed path is not valid UTF-8.")?;
            let mut diff = git(&path);
            diff.args([
                "--literal-pathspecs",
                "diff",
                "--binary",
                "--full-index",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--no-color",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                &self.base,
                "--",
                file,
            ]);
            let patch = output(diff)?;
            size += patch.len();
            if size > MAX_PATCH {
                return Err("The patch exceeds the 512 KiB review limit.".into());
            }
            let patch = String::from_utf8(patch).map_err(|_| "The patch is not valid UTF-8.")?;
            if !patch.is_empty() {
                patches.insert(file.to_owned(), patch);
            }
        }
        if patches.is_empty() {
            return Ok(false);
        }
        let record = Record {
            project: self.project.clone(),
            base: self.base.clone(),
            patches,
            applied_files: BTreeSet::new(),
        };
        let destination = store.path(id)?;
        fs::create_dir_all(&store.directory).map_err(|error| error.to_string())?;
        let staged = store.stage(&record)?;
        if draft {
            staged.persist(destination)
        } else {
            staged.persist_noclobber(destination)
        }.map_err(|error| error.to_string())?;
        Ok(true)
    }
}

impl Drop for IsolatedWorktree {
    fn drop(&mut self) {
        let mut remove = git(&self.project);
        remove
            .args(["worktree", "remove", "--force", "--"])
            .arg(self.path());
        let _ = output(remove);
    }
}

#[test]
fn review_ids_accept_later_editors_and_reject_noncanonical_paths() {
    let store = ReviewStore::new(PathBuf::from("reviews"));
    let path = |agent: &str| store.path(&format!("{}-{agent}", "a".repeat(32)));
    assert!(path("4").is_ok() && path("256").is_ok());
    for invalid in ["", "0", "01", "+4", "../1", "-1", "3/4"] {
        assert!(path(invalid).is_err());
    }
}
