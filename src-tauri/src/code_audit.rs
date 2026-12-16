use harness_core::{CodeAuditEvidence, CodeAuditFile};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

const MAX_FILES: usize = 6_000;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_BYTES: u64 = 96 * 1024 * 1024;
const MAX_REPORTED_FILES: usize = 250;

#[derive(Default)]
pub(super) struct Snapshot {
    files: BTreeMap<String, Option<[u8; 32]>>,
    incomplete: bool,
    truncated: bool,
}

impl Snapshot {
    pub(super) async fn capture(root: Option<PathBuf>) -> Option<Self> {
        let root = root?;
        tauri::async_runtime::spawn_blocking(move || Self::read(&root))
            .await
            .ok()
            .flatten()
    }

    fn read(root: &Path) -> Option<Self> {
        let root = root.canonicalize().ok()?;
        // Git only lists names. No status filters, hooks, index writes or network.
        let listing = Command::new("git")
            .current_dir(&root)
            .args([
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--",
                ".",
            ])
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::null())
            .output()
            .ok()?;
        if !listing.status.success() {
            return None;
        }
        let mut snapshot = Self::default();
        let mut remaining = MAX_BYTES;
        for (index, bytes) in listing
            .stdout
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .enumerate()
        {
            if index == MAX_FILES {
                snapshot.incomplete = true;
                snapshot.truncated = true;
                break;
            }
            let Ok(path) = std::str::from_utf8(bytes) else {
                snapshot.incomplete = true;
                continue;
            };
            let relative = Path::new(path);
            if !relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
            {
                snapshot.incomplete = true;
                continue;
            }
            let file = root.join(relative);
            let metadata = match fs::symlink_metadata(&file) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => {
                    snapshot.files.insert(path.into(), None);
                    snapshot.incomplete = true;
                    continue;
                }
            };
            let digest = if metadata.is_file()
                && metadata.len() <= MAX_FILE_BYTES
                && metadata.len() <= remaining
                && file
                    .canonicalize()
                    .is_ok_and(|path| path.starts_with(&root))
            {
                remaining -= metadata.len();
                hash(&file, metadata.len())
            } else {
                None
            };
            snapshot.incomplete |= digest.is_none();
            snapshot.files.insert(path.into(), digest);
        }
        Some(snapshot)
    }

    pub(super) fn compare(before: Option<Self>, after: Option<Self>) -> CodeAuditEvidence {
        let (Some(before), Some(after)) = (before, after) else {
            return CodeAuditEvidence {
                current_checks: Vec::new(),
                current_probe: None,
                current_python_test: None,
                current_independent_review: false,
                coverage: "unavailable".into(),
                files: Vec::new(),
                file_count: 0,
            };
        };
        let mut incomplete = before.incomplete || after.incomplete;
        let mut files = Vec::new();
        let mut file_count = 0;
        let paths: BTreeSet<_> = before.files.keys().chain(after.files.keys()).collect();
        for path in paths {
            let change = match (before.files.get(path), after.files.get(path)) {
                (None, Some(_)) if !before.truncated => "added",
                (Some(_), None) if !after.truncated => "removed",
                (Some(Some(left)), Some(Some(right))) if left != right => "modified",
                _ => continue,
            };
            file_count += 1;
            if files.len() == MAX_REPORTED_FILES {
                incomplete = true;
                continue;
            }
            files.push(CodeAuditFile {
                path: path.clone(),
                change: change.into(),
            });
        }
        CodeAuditEvidence {
            current_checks: Vec::new(),
            current_probe: None,
            current_python_test: None,
            current_independent_review: false,
            coverage: if incomplete { "partial" } else { "complete" }.into(),
            files,
            file_count,
        }
    }
}

fn hash(path: &Path, size: u64) -> Option<[u8; 32]> {
    let mut digest = Sha256::new();
    let mut file = File::open(path).ok()?.take(size + 1);
    let read = std::io::copy(&mut file, &mut digest).ok()?;
    (read == size).then(|| digest.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn compares_local_changes_including_untracked_files_but_excludes_preexisting_edits() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .current_dir(root)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            )
        };
        git(&["init", "-q"]);
        fs::write(root.join(".gitignore"), "private.env\n").unwrap();
        fs::write(root.join("prior.txt"), "staged").unwrap();
        fs::write(root.join("changed.txt"), "before").unwrap();
        fs::write(root.join("removed.txt"), "before").unwrap();
        git(&["add", "."]);
        fs::write(root.join("prior.txt"), "pre-existing edit").unwrap();
        let before = Snapshot::read(root);
        fs::write(root.join("changed.txt"), "after!").unwrap();
        fs::write(root.join("new.txt"), "new").unwrap();
        fs::write(root.join("private.env"), "ignored").unwrap();
        fs::remove_file(root.join("removed.txt")).unwrap();
        let result = Snapshot::compare(before, Snapshot::read(root));
        assert_eq!(result.coverage, "complete");
        assert_eq!(result.file_count, 3);
        assert_eq!(
            result
                .files
                .iter()
                .map(|file| (file.path.as_str(), file.change.as_str()))
                .collect::<Vec<_>>(),
            [
                ("changed.txt", "modified"),
                ("new.txt", "added"),
                ("removed.txt", "removed")
            ]
        );
    }
}
