use super::{ReviewSnapshot, SourceVersion};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tokio_util::sync::CancellationToken;

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("Git {} failed.", args[0]));
    }
    Ok(output.stdout)
}

fn inputs(
    root: &Path,
    cancel: &CancellationToken,
) -> Result<(Vec<u8>, BTreeMap<PathBuf, SourceVersion>), String> {
    let mut files = BTreeMap::new();
    let mut nested = Vec::new();
    let mut add = |path: PathBuf| -> Result<(), String> {
        if cancel.is_cancelled() {
            return Err("Snapshot canceled.".into());
        }
        if files.len() >= 500_000 {
            return Err("Snapshot exceeds 500000 inputs.".into());
        }
        let full = root.join(&path);
        let meta = match fs::symlink_metadata(&full) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        if !meta.is_file() && !meta.is_symlink() {
            return Err(format!("Unsupported workspace input: {}", path.display()));
        }
        files.insert(
            path,
            SourceVersion::from_metadata(&meta).ok_or("Missing file metadata.")?,
        );
        Ok(())
    };
    let mut identity = Vec::new();
    if root.ancestors().any(|dir| dir.join(".git").exists()) {
        identity = git(root, &["rev-parse", "--verify", "HEAD"])
            .or_else(|_| git(root, &["symbolic-ref", "HEAD"]))?;
        identity.extend(git(root, &["symbolic-ref", "-q", "HEAD"]).unwrap_or_default());
        let paths = git(
            root,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                // Only untracked generated Python bytecode. Tracked inputs still count.
                "--exclude=**/__pycache__/*.pyc",
                "--",
                ".",
            ],
        )?;
        for raw in paths.split(|b| *b == 0).filter(|p| !p.is_empty()) {
            #[cfg(unix)]
            let path =
                Path::new(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(raw));
            #[cfg(not(unix))]
            let path = Path::new(std::str::from_utf8(raw).map_err(|_| "Invalid path")?);
            if path
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
            {
                return Err("Unsafe Git path.".into());
            }
            let full = root.join(path);
            if fs::symlink_metadata(&full).is_ok_and(|m| m.is_dir()) {
                if full.canonicalize().map_err(|e| e.to_string())? != full {
                    return Err("Unsafe nested repository path.".into());
                }
                let name = path.to_str().ok_or("Invalid submodule path.")?;
                let pin = git(
                    root,
                    &[
                        "--literal-pathspecs",
                        "ls-files",
                        "--stage",
                        "-z",
                        "--",
                        name,
                    ],
                )?;
                identity.extend(pin);
                if full.join(".git").exists() {
                    let (revision, children) = inputs(&full, cancel)?;
                    identity.extend(revision);
                    nested.extend(
                        children
                            .into_iter()
                            .map(|(child, meta)| (path.join(child), meta)),
                    );
                } else {
                    // An uninitialized gitlink is usually an empty directory.
                    for child in walkdir::WalkDir::new(&full).min_depth(1) {
                        let child = child.map_err(|e| e.to_string())?;
                        if !child.file_type().is_dir() {
                            add(child.path().strip_prefix(root).unwrap().to_owned())?
                        }
                    }
                }
            } else {
                add(path.to_owned())?;
            }
        }
    } else {
        for entry in walkdir::WalkDir::new(root).into_iter().filter_entry(|e| {
            e.depth() == 0
                || !matches!(
                    e.file_name().to_str(),
                    Some(
                        ".git"
                            | ".pytest_cache"
                            | "__pycache__"
                            | "node_modules"
                            | ".venv"
                            | "target"
                    )
                )
        }) {
            let entry = entry.map_err(|e| e.to_string())?;
            if !entry.file_type().is_dir() {
                add(entry.path().strip_prefix(root).unwrap().to_owned())?
            }
        }
    }
    files.extend(nested);
    Ok((identity, files))
}

fn fingerprint(
    root: &Path,
    relative: &Path,
    version: &SourceVersion,
    cancel: &CancellationToken,
    buffer: &mut [u8],
) -> Result<[u8; 32], String> {
    if cancel.is_cancelled() {
        return Err("Snapshot canceled.".into());
    }
    let path = root.join(relative);
    let err = |e: std::io::Error| format!("{}: {e}", relative.display());
    if path.parent().unwrap().canonicalize().map_err(err)? != path.parent().unwrap() {
        return Err("Workspace directory replaced by link.".into());
    }
    let meta = fs::symlink_metadata(&path).map_err(err)?;
    let mut hash = Sha256::new();
    if meta.is_symlink() {
        hash.update(b"link\0");
        hash.update(
            fs::read_link(&path)
                .map_err(err)?
                .as_os_str()
                .as_encoded_bytes(),
        );
    } else {
        if !meta.is_file() {
            return Err("Workspace input changed type.".into());
        }
        let mut f = fs::File::open(&path).map_err(err)?;
        if SourceVersion::from_metadata(&f.metadata().map_err(err)?).as_ref() != Some(version) {
            return Err("Workspace input changed.".into());
        }
        hash.update(b"file\0");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            hash.update(meta.permissions().mode().to_le_bytes());
        }
        loop {
            if cancel.is_cancelled() {
                return Err("Snapshot canceled.".into());
            }
            let n = std::io::Read::read(&mut f, buffer).map_err(err)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
    }
    Ok(hash.finalize().into())
}

pub(super) fn capture(root: &Path, cancel: &CancellationToken) -> Result<ReviewSnapshot, String> {
    let initial = inputs(root, cancel)?;
    let mut digest = Sha256::new();
    digest.update(root.as_os_str().as_encoded_bytes());
    digest.update(b"\0host\0");
    digest.update(&initial.0);
    let mut files = BTreeMap::new();
    // Split only large inventories. Each worker reads every byte of its own
    // inputs. Fold in path order, independently of I/O completion order.
    let workers = if initial.1.len() >= 256 {
        std::thread::available_parallelism().map_or(1, |n| n.get().min(4))
    } else {
        1
    };
    let inputs_by_path: Vec<_> = initial.1.iter().collect();
    let collect = |chunk: &[(&PathBuf, &SourceVersion)]| {
        let mut buffer = vec![0; 128 * 1024];
        chunk
            .iter()
            .map(|(path, version)| fingerprint(root, path, version, cancel, &mut buffer))
            .collect::<Result<Vec<_>, String>>()
    };
    let hashes = if workers == 1 {
        collect(&inputs_by_path)?
    } else {
        std::thread::scope(|scope| {
            let mut tasks = Vec::new();
            for chunk in inputs_by_path.chunks(inputs_by_path.len().div_ceil(workers)) {
                tasks.push(
                    std::thread::Builder::new()
                        .spawn_scoped(scope, move || collect(chunk))
                        .map_err(|error| error.to_string())?,
                );
            }
            let mut hashes = Vec::with_capacity(inputs_by_path.len());
            for task in tasks {
                hashes.extend(task.join().map_err(|_| "Snapshot worker stopped.")??);
            }
            Ok::<_, String>(hashes)
        })?
    };
    for ((relative, _), bytes) in inputs_by_path.into_iter().zip(hashes) {
        let name = relative.as_os_str().as_encoded_bytes();
        digest.update((name.len() as u64).to_le_bytes());
        digest.update(name);
        digest.update(bytes);
        files.insert(relative.clone(), bytes);
    }
    if initial != inputs(root, cancel)? {
        return Err("Workspace changed during snapshot. Retry when writes finish.".into());
    }
    Ok(ReviewSnapshot {
        version: format!("{:x}", digest.finalize()),
        files,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn large_inventory_is_ordered_and_detects_same_size_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for n in 0..259 {
            fs::write(root.join(n.to_string()), "aaa").unwrap();
        }
        let cancel = CancellationToken::new();
        let a = capture(&root, &cancel).unwrap();
        let mut digest = Sha256::new();
        digest.update(root.as_os_str().as_encoded_bytes());
        digest.update(b"\0host\0");
        for (path, version) in inputs(&root, &cancel).unwrap().1 {
            let mut buffer = [0; 4];
            let bytes = fingerprint(&root, &path, &version, &cancel, &mut buffer).unwrap();
            let name = path.as_os_str().as_encoded_bytes();
            digest.update((name.len() as u64).to_le_bytes());
            digest.update(name);
            digest.update(bytes);
        }
        assert_eq!(a.version, format!("{:x}", digest.finalize()));
        fs::write(root.join("258"), "bbb").unwrap();
        let b = capture(&root, &cancel).unwrap();
        assert_ne!(a.version, b.version);
        assert_eq!(a.files.len(), 259);
        assert_ne!(a.files[Path::new("258")], b.files[Path::new("258")]);
        cancel.cancel();
        assert!(capture(&root, &cancel).is_err());
    }

    #[test]
    #[ignore = "synthetic 121 MiB workspace, run with --ignored --nocapture"]
    fn measure_snapshot_pair() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for n in 0..1200 {
            fs::File::create(root.join(format!("{n:04}.dat")))
                .unwrap()
                .set_len(106200)
                .unwrap();
        }
        let cancel = CancellationToken::new();
        let start = std::time::Instant::now();
        let a = capture(&root, &cancel).unwrap();
        let b = capture(&root, &cancel).unwrap();
        eprintln!("1200 files x 106200 bytes, pair {:?}", start.elapsed());
        assert_eq!(a.version, b.version);
        assert_eq!(a.files, b.files);
    }

    #[test]
    fn git_inputs_cover_tracked_ignored_large_new_deleted_links_and_worktrees() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .current_dir(&root)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            )
        };
        git(&["init", "-q"]);
        fs::create_dir(root.join("bin")).unwrap();
        fs::write(root.join(".gitignore"), "bin/\n").unwrap();
        fs::write(root.join("bin/source"), "one").unwrap();
        git(&["add", "-f", "bin/source", ".gitignore"]);
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-qm",
            "fixture",
        ]);
        let token = CancellationToken::new();
        let snap = || capture(&root, &token).unwrap();
        let first = snap();
        fs::create_dir(root.join("__pycache__")).unwrap();
        let bytecode = root.join("__pycache__/test_demo.pyc");
        fs::write(&bytecode, "generated").unwrap();
        assert_eq!(first.version, snap().version);
        git(&["add", "-f", "__pycache__/test_demo.pyc"]);
        assert_ne!(first.version, snap().version);
        git(&["rm", "-q", "-f", "__pycache__/test_demo.pyc"]);
        fs::File::create(root.join("bin/large"))
            .unwrap()
            .set_len(160 * 1024 * 1024)
            .unwrap();
        assert_eq!(first.version, snap().version);
        fs::write(root.join("bin/source"), "two").unwrap();
        assert_ne!(first.version, snap().version);
        fs::remove_file(root.join("bin/source")).unwrap();
        assert_eq!(snap().changes_from(&first)["count"], 1);
        std::os::unix::fs::symlink("missing", root.join("link")).unwrap();
        let linked = snap();
        assert_eq!(linked.changes_from(&first)["count"], 2);
        fs::write(root.join("new file"), "added").unwrap();
        assert_ne!(linked.version, snap().version);
        let before_branch = snap();
        git(&["branch", "another"]);
        git(&["symbolic-ref", "HEAD", "refs/heads/another"]);
        assert_ne!(before_branch.version, snap().version);
        assert_ne!(linked.version, snap().version);
        token.cancel();
        assert!(capture(&root, &token).is_err());
    }
}

#[test]
#[ignore = "Read-only local workspace smoke, no data sent to providers"]
fn snapshot_local_checkout() {
    let path = PathBuf::from(std::env::var_os("ANNACODE_SNAPSHOT_ROOT").unwrap())
        .canonicalize()
        .unwrap();
    let token = CancellationToken::new();
    let first = capture(&path, &token).unwrap();
    assert_eq!(first.version, capture(&path, &token).unwrap().version);
    println!("Stable snapshot: {} inputs", first.files.len());
}
