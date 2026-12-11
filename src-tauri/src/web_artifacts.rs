use crate::dev_preview::ManagedChild;
use std::{
    ffi::OsString,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::Command;

fn executable_path() -> Result<OsString, String> {
    let mut paths: Vec<_> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    paths.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        let mut versions: Vec<_> = std::fs::read_dir(home.join(".nvm/versions/node"))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name();
                let mut version = name.to_str()?.strip_prefix('v')?.split('.');
                let key = (
                    version.next()?.parse::<u32>().ok()?,
                    version.next()?.parse::<u32>().ok()?,
                    version.next()?.parse::<u32>().ok()?,
                );
                ((key.0, key.1) >= (22, 12) && entry.path().join("bin/node").is_file())
                    .then(|| (key, entry.path().join("bin")))
            })
            .collect();
        versions.sort_by_key(|(key, _)| std::cmp::Reverse(*key));
        paths.splice(0..0, versions.into_iter().map(|(_, path)| path));
    }
    std::env::join_paths(paths).map_err(|error| error.to_string())
}

pub(super) async fn build(script: &Path, source: &str) -> Result<String, String> {
    let scratch = tempfile::tempdir().map_err(|error| error.to_string())?;
    let root = scratch
        .path()
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let bin = executable_path()?;
    let runner = Runner {
        root: &root,
        bin: &bin,
    };
    let output = runner
        .run(
            "/bin/sh",
            &[script.as_os_str(), "init".as_ref(), "chat-app".as_ref()],
        )
        .await?;
    let project = PathBuf::from(output.trim())
        .canonicalize()
        .map_err(|_| "The builder did not create its project.")?;
    if !project.starts_with(&root) {
        return Err("The builder project escaped its temporary directory.".into());
    }
    tokio::fs::write(project.join("src/App.tsx"), source)
        .await
        .map_err(|error| error.to_string())?;
    let validator = script.with_file_name("validate-web-artifact.cjs");
    runner
        .run("node", &[validator.as_os_str(), project.as_os_str()])
        .await?;
    let output = runner
        .run(
            "/bin/sh",
            &[script.as_os_str(), "bundle".as_ref(), project.as_os_str()],
        )
        .await?;
    let file = PathBuf::from(output.trim())
        .canonicalize()
        .map_err(|_| "No HTML bundle was produced.")?;
    if file != project.join("bundle.html") {
        return Err("Unexpected bundle path.".into());
    }
    let file = File::open(file).map_err(|error| error.to_string())?;
    let limit = harness_core::MAX_WEB_ARTIFACT_BYTES;
    let mut html = String::new();
    file.take((limit + 1) as u64)
        .read_to_string(&mut html)
        .map_err(|error| error.to_string())?;
    if html.is_empty() || html.len() > limit {
        return Err("The app bundle is empty or over 1 MiB.".into());
    }
    Ok(html)
}

struct Runner<'a> {
    root: &'a Path,
    bin: &'a OsString,
}

impl Runner<'_> {
    async fn run(&self, executable: &str, args: &[&std::ffi::OsStr]) -> Result<String, String> {
        let output = tempfile::tempfile_in(self.root).map_err(|error| error.to_string())?;
        let errors = tempfile::tempfile_in(self.root).map_err(|error| error.to_string())?;
        let mut command = Command::new(executable);
        command
            .args(args)
            .current_dir(self.root)
            .env_clear()
            .env("PATH", self.bin)
            .env("HOME", self.root)
            .env("TMPDIR", self.root)
            .env("npm_config_ignore_scripts", "true")
            .stdin(Stdio::null())
            .stdout(Stdio::from(
                output.try_clone().map_err(|error| error.to_string())?,
            ))
            .stderr(Stdio::from(
                errors.try_clone().map_err(|error| error.to_string())?,
            ));
        let mut child = ManagedChild::spawn(command).map_err(|error| error.to_string())?;
        let status =
            match tokio::time::timeout(Duration::from_secs(180), child.process.wait()).await {
                Ok(status) => status.map_err(|error| error.to_string())?,
                Err(_) => {
                    child.stop().await;
                    return Err("Building the app took too long.".into());
                }
            };
        if !status.success() {
            let detail = tail(errors).unwrap_or_default();
            return Err(format!("Web Artifacts Builder failed. {}", detail.trim()));
        }
        tail(output).map_err(|error| error.to_string())
    }
}

fn tail(mut file: File) -> std::io::Result<String> {
    file.seek(SeekFrom::Start(file.metadata()?.len().saturating_sub(4096)))?;
    let mut bytes = Vec::new();
    file.take(4096).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
