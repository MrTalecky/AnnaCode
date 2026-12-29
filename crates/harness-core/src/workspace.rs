mod snapshot;
use crate::{
    ARTIFACT_DIRECTORY, Event, Host, Permission, ToolCall, ToolStatus,
    artifacts::validate_text_artifact,
    tool_result::{ToolFailure, request_approval},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug)]
pub struct Workspace {
    root: PathBuf,
}

#[derive(Serialize)]
pub struct WorktreeDiff {
    pub workspace: PathBuf,
    pub base: Option<String>,
    pub branch: Option<String>,
    pub target: Option<String>,
    pub merged: Option<bool>,
    pub status: String,
    pub patch: String,
}

#[derive(Deserialize)]
pub struct DiffLineAnchor {
    pub workspace: PathBuf,
    pub path: String,
    pub line: usize,
    pub text: String,
    pub base: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DiffSource {
    pub first_line: usize,
    pub lines: Vec<String>,
}

pub(super) struct ReviewSnapshot {
    pub version: String,
    files: std::collections::BTreeMap<PathBuf, [u8; 32]>,
}

impl ReviewSnapshot {
    pub(super) fn same_except_new(&self, after: &Self, output: &Path) -> bool {
        self.files.iter().all(|(p, hash)| after.files.get(p) == Some(hash))
            && after.files.keys().all(|p| self.files.contains_key(p) || p.starts_with(output))
    }

    // A compact resume-safe baseline. Include pre-existing uncommitted changes.
    pub(super) fn outside_version(&self, spec: &crate::code_contract::Spec) -> String {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for (path, digest) in &self.files {
            if path.to_str().is_some_and(|p| spec.permits(p)) { continue; }
            let bytes = path.as_os_str().as_encoded_bytes();
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
            hash.update(digest);
        }
        format!("{:x}", hash.finalize())
    }

    pub fn changes_from(&self, before: &Self) -> serde_json::Value {
        let paths = self.files.keys().chain(before.files.keys()).collect::<std::collections::BTreeSet<_>>();
        let mut changed_files = Vec::new();
        let mut count = 0;
        for path in paths {
            if self.files.get(path) == before.files.get(path) { continue; }
            count += 1;
            if changed_files.len() < 64 {
                changed_files.push(path.to_string_lossy());
            }
        }
        serde_json::json!({"changed_files":changed_files,"count":count,"truncated":count > changed_files.len(),"baseline_version":before.version})
    }
}

impl Workspace {
    pub fn open(path: &Path) -> Result<Self, String> {
        let root = path.canonicalize().map_err(|error| error.to_string())?;
        if !root.is_dir() {
            return Err("Select a directory.".into());
        }
        Ok(Self { root })
    }

    pub(super) fn completion_fingerprint<'a>(&self, paths: impl Iterator<Item = &'a str>) -> Option<u64> {
        let mut digest = DefaultHasher::new();
        self.path().hash(&mut digest);
        if let Ok(revision) = std::process::Command::new("git")
            .current_dir(self.path())
            .args(["rev-parse", "--verify", "HEAD"])
            .output()
            && revision.status.success()
        {
            revision.stdout.hash(&mut digest);
        }
        let mut total = 0;
        for path in paths {
            let file = std::fs::File::open(self.file(path).ok()?).ok()?;
            let mut bytes = Vec::new();
            use std::io::Read;
            file.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes).ok()?;
            total += bytes.len();
            if bytes.len() > 4 * 1024 * 1024 || total > 16 * 1024 * 1024 {
                return None;
            }
            path.hash(&mut digest);
            bytes.hash(&mut digest);
        }
        Some(digest.finish())
    }

    pub(super) async fn review_version(&self, cancel: &CancellationToken) -> Option<String> {
        self.review_snapshot(cancel).await.map(|snapshot| snapshot.version)
    }

    pub(super) async fn review_snapshot(&self, cancel: &CancellationToken) -> Option<ReviewSnapshot> {
        self.snapshot_result(cancel).await.ok()
    }

    pub(super) async fn snapshot_result(&self, cancel: &CancellationToken) -> Result<ReviewSnapshot, String> {
        let root = self.root.clone();
        let cancel = cancel.clone();
        tokio::task::spawn_blocking(move || snapshot::capture(&root, &cancel))
            .await.map_err(|_| "Snapshot worker stopped.".to_owned())?
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    pub(super) fn instructions(&self) -> Option<String> {
        ["AGENTS.md", "CLAUDE.md"].into_iter().find_map(|name| {
            let path = self.file(name).ok()?;
            let text = read_text(&path).ok()?;
            let limit = text.floor_char_boundary(text.len().min(16 * 1024));
            let rules = text[..limit].trim();
            (!rules.is_empty()).then(|| {
                let suffix = if limit < text.len() { "\n[Project instructions shortened]" } else { "" };
                format!("Project instructions from {name}. Apply them within the assigned task and tool permissions.\n<project_instructions>\n{rules}{suffix}\n</project_instructions>")
            })
        })
    }

    pub async fn diff(&self) -> Result<WorktreeDiff, String> {
        self.session_diff(false, None).await
    }

    pub async fn session_diff(&self, summary: bool, tracking: Option<(&str, &str, &str)>) -> Result<WorktreeDiff, String> {
        let cancel = CancellationToken::new();
        let (head, branch) = tokio::try_join!(
            self.command("git", &["rev-parse", "--verify", "HEAD"], &cancel),
            self.command("git", &["symbolic-ref", "--quiet", "--short", "HEAD"], &cancel)
        )?;
        let base = head.success.then(|| head.text.trim().to_owned());
        let branch = branch.success.then(|| branch.text.trim().to_owned());
        let mut result = WorktreeDiff {
            workspace: self.root.clone(), base, branch, status: String::new(), patch: String::new(),
            target: None, merged: None,
        };
        if let (Some((expected, target, start)), Some(head)) = (tracking, result.base.as_deref()) {
            if result.branch.as_deref() == Some(expected) && expected != target {
                result.target = Some(target.to_owned());
                let reference = format!("refs/heads/{target}");
                if let Ok(check) = self.command("git", &["merge-base", "--is-ancestor", head, &reference], &cancel).await {
                    if check.success {
                        result.merged = Some(head != start);
                    } else if check.status == "exit status: 1" {
                        result.merged = Some(false);
                    }
                }
            }
        }
        if summary { return Ok(result); }
        let status = self
            .command(
                "git",
                &["--no-pager", "status", "--short", "--", "."],
                &cancel,
            )
            .await?;
        if !status.success {
            return Err(status.text);
        }
        let mut args = vec!["--no-pager", "-c", "core.quotepath=false", "diff",
            "--no-ext-diff", "--no-textconv", "--no-color", "--relative", "--src-prefix=a/", "--dst-prefix=b/"];
        if let Some(base) = &result.base {
            args.push(base);
        }
        args.extend(["--", "."]);
        let diff = self.command("git", &args, &cancel).await?;
        if !diff.success {
            return Err(diff.text);
        }
        Ok(WorktreeDiff {
            status: status.text,
            patch: diff.text,
            ..result
        })
    }

    pub async fn diff_source(&self, anchor: &DiffLineAnchor) -> Result<DiffSource, String> {
        if self.root != anchor.workspace || anchor.line == 0 {
            return Err("The comment does not match this session's workspace or line.".into());
        }

        let text = if let Some(base) = &anchor.base {
            project_relative_path(&anchor.path)?;
            if !matches!(base.len(), 40 | 64) || !base.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err("The comment's base revision is unavailable.".into());
            }
            let object = format!("{base}:./{}", anchor.path);
            let result = self.command("git", &["cat-file", "blob", &object], &CancellationToken::new()).await?;
            if !result.success || result.text.contains('\0') {
                return Err("Could not read the file at the comment's base revision.".into());
            }
            result.text
        } else {
            read_text(&self.file(&anchor.path)?)?
        };
        let index = anchor.line - 1;
        if text.lines().nth(index) != Some(anchor.text.as_str()) {
            return Err("The source line has changed. Refresh Changes to review the current diff.".into());
        }
        let first = index.saturating_sub(4);
        Ok(DiffSource {
            first_line: first + 1,
            lines: text.lines().skip(first).take(index - first + 5).map(str::to_owned).collect(),
        })
    }

    pub(super) fn normalize_prompt_paths(&self, prompt: &str, linked: &HashMap<String, PathBuf>) -> Result<String, PathBuf> {
        static PATHS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r#"(?m)(?:^|[\s(\[=:])(?:`(?P<code>/[^`\r\n]+)`|"(?P<double>/[^"\r\n]+)"|'(?P<single>/[^'\r\n]+)'|(?P<bare>/[^\s`"'<>()\[\]{}]+))"#).unwrap()
        });
        let mut rewritten = String::new();
        let mut end = 0;
        for captures in PATHS.captures_iter(prompt).take(32) {
            let path = captures.name("code").or_else(|| captures.name("double"))
                .or_else(|| captures.name("single")).or_else(|| captures.name("bare")).unwrap();
            let raw = path.as_str();
            let shorter = raw.trim_end_matches(['.', ',', ';', ':', '!', '?']);
            let fallback = if captures.name("bare").is_some() { shorter } else { raw };
            let Some((source, resolved)) = [raw, fallback].into_iter().find_map(|source| {
                Path::new(source).canonicalize().ok().filter(|file| file.is_file() || file.is_dir()).map(|file| (source, file))
            }) else { continue };
            let normalized = if let Ok(relative) = resolved.strip_prefix(&self.root) {
                if relative.as_os_str().is_empty() { Some(".".to_owned()) }
                else { project_relative_path(relative.to_str().unwrap_or_default()).ok()
                    .and_then(Path::to_str).map(str::to_owned) }
            } else if let Some((alias, relative)) = linked_path(&resolved, linked) {
                Some(format!("{alias}:{relative}"))
            } else {
                if let Some(repo) = resolved.ancestors().find(|dir| dir.join(".git").exists()) {
                    return Err(repo.to_owned());
                }
                None
            };
            if let Some(normalized) = normalized {
                rewritten.push_str(&prompt[end..path.start()]);
                rewritten.push_str(&normalized);
                end = path.start() + source.len();
            }
        }
        rewritten.push_str(&prompt[end..]);
        Ok(rewritten)
    }

    // Only the user's explicit workspace directive can open a new project.
    pub fn requested_from_prompt(
        prompt: &str,
        current: Option<&Path>,
        projects: &std::collections::BTreeSet<PathBuf>,
    ) -> Result<Option<Workspace>, String> {
        use std::sync::LazyLock;
        static DIRECTIVE: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(
            r#"(?im)^\s*(?:(?:open|switch\s+to|work\s+in|use)\s+(?:(?:the\s+)?(?:current\s+)?(?:workspace|project|folder)\s+)?|(?:открой(?:те)?|переключись\s+на|работай(?:те)?\s+в)\s+(?:(?:текущем\s+)?(?:workspace|папке|проекте|репозитории|папку|проект|репозиторий)\s+)?|workspace\s*[:=]\s*)(?:`([^`\r\n]+)`|"([^"\r\n]+)"|'([^'\r\n]+)'|([^\s,;]+))"#
        ).expect("workspace directive"));
        static NAMED_FOLDER: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(r"^[\p{L}\p{N}_-]+(?:[./][\p{L}\p{N}_-]+)*$").unwrap()
        });
        let first = prompt.trim_start().lines().next().unwrap_or_default();
        let Some(captures) = DIRECTIVE.captures(first) else {
            return Ok(None);
        };
        let raw = (1..=4).find_map(|index| captures.get(index)).unwrap().as_str()
            .trim_end_matches(['.', ':', '!', '?']);
        let path = Path::new(raw);
        let absolute = path.is_absolute();
        let explicit_suffix = captures.get(0).is_some_and(|matched| {
            let trailing = first[matched.end()..].lines().next().unwrap_or("").trim_start().to_lowercase();
            ["как рабочую папку", "as the workspace", "as a workspace", "в code", "in code"].iter().any(|suffix| trailing.starts_with(suffix))
        });
        let directive = captures.get(0).unwrap().as_str().to_lowercase();
        let named = explicit_suffix || ["workspace", "switch to", "work in", "переключись", "работай", "папк", "проект", "репозитори"]
            .iter().any(|word| directive.contains(word));
        let open_directory = absolute && (directive.starts_with("открой") || directive.starts_with("open "))
            && path.is_dir();
        if (!named && !open_directory) || (!absolute && !NAMED_FOLDER.is_match(raw)) {
            return Ok(None);
        }
        let mut candidates = std::collections::BTreeSet::new();
        if absolute {
            if let Ok(path) = path.canonicalize() && path.is_dir() {
                candidates.insert(path);
            }
        } else {
            let roots = current.into_iter().chain(projects.iter().map(PathBuf::as_path));
            for base in roots.flat_map(|root| root.ancestors().take(if path.components().count() > 1 { 3 } else { 2 }))
            {
                if let Ok(path) = base.join(path).canonicalize() && path.is_dir() {
                    candidates.insert(path);
                }
            }
            candidates.extend(projects.iter().filter(|project| project.ends_with(path) && project.is_dir()).cloned());
            if let Some(current) = current && current.ends_with(path) {
                candidates.insert(current.to_path_buf());
            }
        }
        let russian = prompt.chars().any(|ch| matches!(ch, 'А'..='я' | 'Ё' | 'ё'));
        if candidates.len() > 1 {
            return Err(if russian {
                format!("Нашёл несколько папок для «{raw}». Укажите полный путь к нужной.")
            } else {
                format!("Found several folders for “{raw}”. Specify the full path.")
            });
        }
        let Some(candidate) = candidates.into_iter().next() else {
            if !absolute && !raw.contains(['/', '-', '_']) && !explicit_suffix {
                return Ok(None);
            }
            return Err(if russian {
                format!("Не нашёл рабочую папку «{raw}». Проверьте путь.")
            } else {
                format!("Couldn't find workspace “{raw}”. Check the path.")
            });
        };
        if current == Some(candidate.as_path()) {
            return Ok(None);
        }
        Workspace::open(&candidate).map(Some)
    }

    pub fn is_overview_request(prompt: &str) -> bool {
        let prompt = prompt.to_lowercase();
        ["agents.md", "claude.md", "readme", "documentation", "документац",
            "что за проект", "что это за проект", "what is this project",
            "understand this repo", "explain this repository"].iter().any(|term| prompt.contains(term))
    }

    pub(super) fn overview(&self) -> (String, Vec<String>, Vec<String>, bool) {
        use std::{collections::VecDeque, fs};
        let listing = self.directory_listing(&self.root, true)
            .unwrap_or_else(|_| "The workspace root could not be listed.".into());
        let mut overview = format!(
            "Attached workspace: {:?}. Root entries:\n{}",
            self.root.file_name().unwrap_or_default(),
            if listing.is_empty() { "(empty)" } else { &listing },
        );
        let mut paths = Vec::new();
        let mut directories = VecDeque::from([self.root.clone()]);
        let mut visited = 0;
        let mut incomplete = false;
        'search: while let Some(directory) = directories.pop_front() {
            let Ok(entries) = fs::read_dir(directory) else { incomplete = true; continue };
            let mut children = Vec::new();
            for entry in entries {
                visited += 1;
                if visited > 6000 || paths.len() >= 40 {
                    incomplete = true;
                    break 'search;
                }
                let Ok(entry) = entry else { incomplete = true; continue };
                let Ok(kind) = entry.file_type() else { incomplete = true; continue };
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if kind.is_dir() && !name.starts_with('.')
                    && !matches!(name.as_str(), "node_modules" | "target" | "dist" | "build" | "vendor")
                {
                    children.push(entry.path());
                }
                if kind.is_file() && (matches!(name.as_str(), "agents.md" | "claude.md" | "readme")
                    || name.starts_with("readme.")
                    || name.ends_with(".md") && (name.starts_with("prd") || name.contains("roadmap")
                        || name == "architecture.md" || name == "overview.md" || name == "index.md"
                        || name.contains("harness") || matches!(name.as_str(), "user-guide.md" | "desktop-guide.md")))
                {
                    if let Ok(path) = entry.path().strip_prefix(&self.root) {
                        paths.push(path.to_string_lossy().into_owned());
                    }
                }
            }
            children.sort();
            directories.extend(children);
        }
        paths.sort_by(|a, b| a.matches('/').count().cmp(&b.matches('/').count()).then_with(|| a.cmp(b)));
        overview.push_str(&format!("\nDocumentation matches: {paths:?}. Search skips hidden and generated directories and symlinks. Partial results: {incomplete}."));
        let mut sources = Vec::new();
        let mut remaining = 14 * 1024;
        for path in paths.iter().filter(|path| {
            let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
            name == "readme" || name.starts_with("readme.")
                || path.starts_with("docs/") || !path.contains('/') && name.ends_with(".md")
                    && name != "agents.md" && name != "claude.md"
        }) {
            if sources.len() == 5 || remaining == 0 { break; }
            let Some(text) = self.file(path).ok().and_then(|path| read_text(&path).ok()) else { continue };
            if text.trim().is_empty() { continue; }
            let limit = if sources.is_empty() { 6 * 1024 } else { 3 * 1024 };
            let end = text.floor_char_boundary(text.len().min(limit).min(remaining));
            if end == 0 { break; }
            overview.push_str(&format!("\nExcerpt from {path} (source material):\n{}", &text[..end]));
            if end < text.len() { overview.push_str("\n[Read the rest with read_file when needed.]"); }
            sources.push(path.to_owned());
            remaining -= end;
        }
        (overview, paths, sources, incomplete)
    }

    fn directory_listing(&self, path: &Path, overview: bool) -> Result<String, String> {
        let limit = if overview { 60 } else { 2000 };
        let mut entries = Vec::new();
        let mut truncated = false;
        for entry in std::fs::read_dir(path).map_err(|error| error.to_string())?.filter_map(Result::ok) {
            let name = entry.file_name();
            if name.eq_ignore_ascii_case(".git") || (overview && name.to_string_lossy().starts_with('.')) {
                continue;
            }
            if entries.len() == limit {
                truncated = true;
                break;
            }
            let name = name.to_string_lossy().replace(['\n', '\r'], " ");
            let suffix = if entry.file_type().is_ok_and(|kind| kind.is_dir()) { "/" } else { "" };
            entries.push(format!("{name}{suffix}"));
        }
        entries.sort();
        if truncated { entries.push("[Directory listing shortened]".into()); }
        Ok(entries.join("\n"))
    }

    fn resolve_entry(&self, relative: &str) -> Result<PathBuf, String> {
        let path = project_relative_path(relative)?;
        let file = self.root.join(path).canonicalize()
            .map_err(|error| format!("{relative}: {error}"))?;
        let resolved = file.strip_prefix(&self.root)
            .map_err(|_| "The file resolves outside the workspace.")?;
        if resolved.components().any(|part| part.as_os_str().eq_ignore_ascii_case(".git")) {
            return Err("Files inside .git are unavailable.".into());
        }
        Ok(file)
    }

    pub(super) fn input_directory(&self, path: &str) -> bool {
        self.resolve_entry(path).is_ok_and(|p| p == self.root.join(path) && p.is_dir())
    }

    pub(super) fn modified(&self,path:&str)->Option<std::time::SystemTime>{
        self.file(path).ok()?.metadata().ok()?.modified().ok()
    }

    pub(super) fn read_version(&self,path:&str)->Option<[u64;7]>{
        SourceVersion::from_metadata(&self.file(path).ok()?.metadata().ok()?).map(|v|v.0)
    }

    pub(super) fn manifest_text(&self, relative: &str) -> Option<String> {
        read_text(&self.file(relative).ok()?).ok()
    }

    pub(super) fn version_marker(&self, relative: &str) -> Option<String> {
        let text = read_text(&self.file(relative).ok()?).ok()?;
        let marker = text.trim();
        let value = if marker.starts_with('{') {
            let json: serde_json::Value = serde_json::from_str(marker).ok()?;
            json.get("version")?.as_str()?.to_owned()
        } else {
            marker.to_owned()
        };
        (value.len() <= 128 && !value.is_empty() && value.chars().all(|c| c.is_alphanumeric() || "-_.+".contains(c))).then_some(value)
    }

    pub(super) fn small_child_input(&self, path: &str) -> bool {
        self.small_child_path(path).is_some()
    }

    fn small_child_path(&self, path: &str) -> Option<PathBuf> {
        let file = self.file(path).ok()?;
        (file == self.root.join(path) && (1..=4096).contains(&file.metadata().ok()?.len())).then_some(file)
    }

    pub(super) fn small_child_text(&self, path: &str) -> Result<String, String> {
        let file = self.small_child_path(path)
            .ok_or_else(|| format!("Missing, linked, empty or oversized file at {path}. No endpoint proved."))?;
        let text = read_text(&file)?;
        if text.len() > 4096 || text.trim().is_empty() {
            return Err("Expected a small nonempty record.".into());
        }
        Ok(text)
    }

    fn file(&self, relative: &str) -> Result<PathBuf, String> {
        let file = self.resolve_entry(relative)?;
        let metadata = file.metadata().map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() > 256 * 1024 {
            return Err("Expected a regular file of at most 256 KiB.".into());
        }
        Ok(file)
    }

    async fn command(
        &self,
        executable: &str,
        args: &[&str],
        cancel: &CancellationToken,
    ) -> Result<CommandOutput, String> {
        self.command_with_output(executable, args, cancel, CommandOptions::default(), |_, _| {}).await
    }

    async fn command_with_output(
        &self,
        executable: &str,
        args: &[&str],
        cancel: &CancellationToken,
        options: CommandOptions<'_>,
        output: impl Fn(&'static str, String) + Send + Sync,
    ) -> Result<CommandOutput, String> {
        if cancel.is_cancelled() {
            return Err("Command canceled.".into());
        }
        let mut child = project_child(Path::new(executable), args, &self.root, options.stdin.is_some())
            .spawn().map_err(|error| error.to_string())?;
        let mut stdout = child.stdout.take().ok_or("Could not capture stdout.")?;
        let mut stderr = child.stderr.take().ok_or("Could not capture stderr.")?;
        let stdin = child.stdin.take();
        let write_stdin = async {
            if let (Some(mut pipe), Some(text)) = (stdin, options.stdin) {
                if let Err(error) = pipe.write_all(text.as_bytes()).await
                    && error.kind() != std::io::ErrorKind::BrokenPipe
                {
                    return Err(error);
                }
            }
            Ok(())
        };
        let process_group = child.id();
        let outcome = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err("Command canceled.".into()),
            result = tokio::time::timeout(options.timeout, async {
                tokio::try_join!(child.wait(),
                    capture(&mut stdout, |text| output("stdout", text)),
                    capture(&mut stderr, |text| output("stderr", text)), write_stdin)
                    .map(|(status, stdout, stderr, ())| (status, stdout, stderr))
            }) => match result {
                Ok(value) => value.map_err(|error| error.to_string()),
                Err(_) => Err(format!("Command timed out after {} seconds.", options.timeout.as_secs())),
            },
        };
        let (status, stdout, stderr) = match outcome {
            Ok(output) => output,
            Err(error) => {
                terminate_project_child(&mut child, process_group).await;
                return Err(error);
            }
        };
        let text = if stdout.is_empty() {
            stderr
        } else if stderr.is_empty() {
            stdout
        } else {
            format!("{stdout}\n{stderr}")
        };
        Ok(CommandOutput {
            success: status.success(),
            status: status.code().map_or_else(|| status.to_string(), |code| format!("exit status: {code}")),
            text,
        })
    }
}

pub(crate) fn project_child(
    executable: &Path,
    args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>,
    workspace: &Path,
    interactive: bool,
) -> Command {
    let mut command = Command::new(executable);
    command.args(args).env_remove("GIT_DIR").env_remove("GIT_WORK_TREE").env_remove("GIT_INDEX_FILE").env_remove("GIT_COMMON_DIR").env("PATH", crate::executable_path()).current_dir(workspace)
        .stdin(if interactive { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);
    command
}

pub(crate) async fn terminate_project_child(child: &mut tokio::process::Child, group: Option<u32>) {
    #[cfg(unix)]
    if let Some(id) = group {
        // project_child puts each command in its own process group.
        unsafe { libc::kill(-(id as i32), libc::SIGKILL); }
    }
    #[cfg(not(unix))]
    let _ = group;
    let _ = child.kill().await;
}

struct CommandOptions<'a> {
    timeout: Duration,
    stdin: Option<&'a str>,
}

impl Default for CommandOptions<'_> {
    fn default() -> Self {
        Self { timeout: Duration::from_secs(60), stdin: None }
    }
}

struct CommandOutput {
    success: bool,
    status: String,
    text: String,
}

fn project_relative_path(relative: &str) -> Result<&Path, String> {
    let path = Path::new(relative);
    if path.as_os_str().is_empty()
        || path.components().any(|part| !matches!(part, Component::Normal(name) if !name.eq_ignore_ascii_case(".git")))
    {
        return Err("Use a project-relative file path outside .git.".into());
    }
    Ok(path)
}

async fn capture(reader: &mut (impl AsyncRead + Unpin), live: impl Fn(String)) -> std::io::Result<String> {
    const LIMIT: usize = 256 * 1024;
    // session_diff polls several commands together, each with two captures.
    // Inline arrays multiply through join/select and overflow the Desktop worker.
    let mut buffer = vec![0; 8192];
    let mut kept = Vec::new();
    let mut truncated = false;
    const LIVE_LIMIT: usize = 2_048;
    let mut pending = Vec::new();
    let mut next_update = Instant::now();
    loop {
        let read = tokio::select! {
            result = reader.read(&mut buffer) => result?,
            _ = tokio::time::sleep_until(next_update.into()), if !pending.is_empty() => {
                live(String::from_utf8_lossy(&pending).into_owned());
                pending.clear();
                next_update = Instant::now() + Duration::from_millis(500);
                continue;
            }
        };
        if read == 0 {
            if !pending.is_empty() {
                live(String::from_utf8_lossy(&pending).into_owned());
            }
            break;
        }
        let retain = read.min(LIMIT - kept.len());
        kept.extend_from_slice(&buffer[..retain]);
        truncated |= read > retain;
        pending.extend_from_slice(&buffer[..read]);
        if pending.len() > LIVE_LIMIT {
            pending.drain(..pending.len() - LIVE_LIMIT);
        }
        if Instant::now() >= next_update {
            live(String::from_utf8_lossy(&pending).into_owned());
            pending.clear();
            next_update = Instant::now() + Duration::from_millis(500);
        }
    }
    let mut output = String::from_utf8_lossy(&kept).into_owned();
    if truncated {
        output.push_str("\n[Output truncated at 256 KiB]");
    }
    Ok(output)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArtifactPath {
    path: String,
}

pub(super) struct Artifact {
    pub(super) name: String,
    pub(super) content: String,
    pub(super) route_id: Option<String>,
}

impl Artifact {
    pub(super) fn parse(call: &ToolCall) -> Result<Self, ToolFailure> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Arguments {
            name: String,
            content: Option<String>,
            rows: Option<Vec<Vec<serde_json::Value>>>,
            route_id: Option<String>,
        }

        let args: Arguments = serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
        if crate::artifacts::is_docx(Path::new(&args.name)) {
            return Err("DOCX needs route_result with format docx. Choose destination attachment_edit for a DOCX attachment, then call edit_docx. To create a new DOCX, choose file and call write_docx.".into());
        }
        let content = match (args.content, args.rows) {
            (Some(content), None) => content,
            (None, Some(rows)) if Path::new(&args.name).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("csv")) => {
                crate::artifacts::encode_csv(rows)?
            }
            _ => return Err("Supply content, or supply rows alone for a CSV file.".into()),
        };
        validate_text_artifact(&args.name, &content)?;
        Ok(Self { name: args.name, content, route_id: args.route_id })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    path: String,
    before: String,
    after: String,
}

#[derive(Clone, Deserialize, Serialize, Eq, Hash, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    pub executable: String,
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timeout_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stdin: Option<String>,
}

impl Check {
    // Shared by the repair prompt, dispatcher and the runner. Do not rewrite
    // argv: the first operand can itself be a valid search pattern.
    fn parse(arguments: &str) -> Result<Self, String> {
        let check: Check = serde_json::from_str(arguments).map_err(|_| {
            "run_check requires executable and args (a JSON array of strings). Only timeout_seconds and stdin are optional. Never drop a required cwd. Request a workspace switch if needed."
        })?;
        validate_argv(&check.executable, &check.args)?;
        if let Some(reason) = crate::recovery_checks::hint(&check) {
            return Err(reason.to_owned());
        }
        if let Some(data)=&check.stdin { guard_redis(data)?; }
        if !(1..=3600).contains(&check.timeout_seconds.unwrap_or(60)) {
            return Err("Use a command timeout from 1 to 3600 seconds.".into());
        }
        if check.stdin.as_ref().is_some_and(|input| input.len() > 8192) {
            return Err("Command input is limited to 8192 bytes.".into());
        }
        Ok(check)
    }

    pub(super) fn receipt_hash(&self) -> String {
        use sha2::{Digest, Sha256};
        // The timeout is a wait policy, not part of the command identity.
        let key = (&self.executable, &self.args, &self.stdin);
        format!("{:x}", Sha256::digest(serde_json::to_vec(&key).expect("serializable argv")))
    }
}

fn valid_executable_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 80 && !name.starts_with('.')
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte))
}

pub(super) fn guard_redis(command:&str)->Result<(),String> {
    if command.split(|c:char| !c.is_ascii_alphanumeric() && c!='_')
        .any(|s|s.eq_ignore_ascii_case("flushall")||s.eq_ignore_ascii_case("flushdb")) {
        return Err("Redis database reset blocked. Do not clear existing instances. Use an isolated disposable test instance or report a blocker.".into());
    }
    Ok(())
}

fn validate_argv(executable: &str, args: &[String]) -> Result<(), String> {
    if !matches!(executable,"rg"|"grep"|"cat"|"ls"|"echo") {
        guard_redis(&format!("{executable} {}",args.join(" ")))?;
    }
    if !valid_executable_name(executable) {
        return Err("run_check requires a bare executable name on PATH, not an absolute path or a shell command. Use args as an array of literal strings. No command ran.".into());
    }
    if args.len() > 32
        || args
            .iter()
            .any(|arg| arg.len() > 2048 || arg.contains('\0'))
    {
        return Err("Use a command name with up to 32 literal arguments.".into());
    }
    Ok(())
}

pub(super) fn resolve_project_command(
    executable: &str,
    args: &[String],
) -> Result<PathBuf, String> {
    validate_argv(executable, args)?;
    which::which_in(executable, Some(crate::executable_path()), ".")
        .map_err(|_| format!("Command not found on PATH: {executable}"))
}

pub(super) fn input_issue(call: &ToolCall) -> Option<String> {
    match call.name.as_str() {
        "run_check" => {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&call.arguments)
                && value.get("path").is_some() && value.get("executable").is_none() {
                return Some("File reads belong to read_file with path and line or offset. run_check expects executable and an args array.".into());
            }
            let check = match Check::parse(&call.arguments) {
                Ok(check) => check,
                Err(reason) => return Some(reason),
            };
            let name = check.executable.as_str();
            if matches!(name, "grep" | "rg" | "sed")
                && check.args.first().is_some_and(|arg| arg == name)
                && check.args.get(1).is_some_and(|arg| arg.starts_with('-') && arg != "--")
            {
                return Some(format!(r#"run_check repeated {name} before its options. Start args with the option, e.g. {{"executable":"grep","args":["-n","pattern","file"]}}. For a literal pattern equal to the program use -e explicitly."#));
            }
            None
        }
        "read_file" => match serde_json::from_str::<Read>(&call.arguments) {
            Ok(read) if read.line.is_some() && read.offset.is_some() =>
                Some("read_file: choose line (1-based) or offset (0-based characters), never both. Use limit for the number of lines.".into()),
            Ok(read) if !read.path.trim().is_empty() => None,
            _ => Some("read_file accepts only path (required), line or offset, and optional limit. Omit prompt. Use positive line and limit, and nonnegative character offset.".into()),
        },
        _ => None,
    }
}

fn read_text(file: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
    if text.contains('\0') {
        return Err("Expected a UTF-8 text file.".into());
    }
    Ok(text)
}

fn unique_match(text: &str, pattern: &str) -> bool {
    text.find(pattern).is_some_and(|start| {
        let next = start + pattern.chars().next().map_or(0, char::len_utf8);
        !text[next..].contains(pattern)
    })
}

fn read_chunk(text: &str, offset: usize) -> String {
    let mut chars = text.chars().skip(offset);
    let mut result: String = chars.by_ref().take(16_000).collect();
    if chars.next().is_some() {
        result.push_str(&format!(
            "\n[File output truncated. Next offset: {}]",
            offset + 16_000
        ));
    }
    result
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    path: String,
    offset: Option<usize>,
    line: Option<std::num::NonZeroUsize>,
    limit: Option<std::num::NonZeroUsize>,
}

impl Read {
    fn start(&self, text: &str) -> Result<usize, String> {
        match (self.line.map(|n| n.get()), self.offset) {
            (Some(_), Some(_)) => Err("Use either line or offset, not both.".into()),
            (None, offset) => Ok(offset.unwrap_or_default()),
            (Some(1), None) => Ok(0),
            (Some(line), None) => text.match_indices('\n').nth(line - 2)
                .filter(|(index, _)| index + 1 < text.len())
                .map(|(index, _)| text[..=index].chars().count())
                .ok_or_else(|| "Requested line is past the end of the file.".into()),
        }
    }

    fn chunk(&self, text: &str) -> Result<String, String> {
        let start = self.start(text)?;
        if self.limit.is_none() { return Ok(read_chunk(text, start)); }
        Ok(source_excerpt(text, "", start, self.limit, false))
    }
}

#[cfg(test)]
fn read_numbered_source(text: &str, path: &str, offset: usize) -> String {
    source_excerpt(text, path, offset, None, true)
}

fn source_excerpt(text: &str, path: &str, offset: usize, limit: Option<std::num::NonZeroUsize>, numbered: bool) -> String {
    use std::fmt::Write as _;

    let start = text.char_indices().nth(offset).map_or(text.len(), |(index, _)| index);
    let first_line = text.as_bytes()[..start].iter().filter(|&&byte| byte == b'\n').count() + 1;
    let excerpt = &text[start..];
    let visible = excerpt.char_indices().nth(16_000).map_or(excerpt, |(end, _)| &excerpt[..end]);
    let visible = visible.match_indices('\n').nth(limit.map_or(500, |n| n.get().min(500)) - 1).map_or(visible, |(end, _)| &visible[..=end]);
    let mut result = if numbered { format!("File: {path}\n") } else { String::new() };
    for (index, line) in visible.split_inclusive('\n').enumerate() {
        if numbered { let _ = write!(result, "{} | ", first_line + index); }
        result.push_str(line);
    }
    if visible.len() < excerpt.len() {
        let _ = write!(result, "\n[File output truncated. Next offset: {}]", offset + visible.chars().count());
    }
    result
}

#[derive(Default)]
pub(super) struct SourceReads {
    files: VecDeque<SourceRead>,
    // Verifier receipts outlive eviction of the file body. Revalidate each
    // path at the end of the attempt, without retaining its contents.
    child_versions: HashMap<String, [u64; 7]>,
    revisit: Option<bool>,
}

struct SourceRead {
    seen: VecDeque<(usize, String)>,
    // Character offsets, scoped to this exact file version. No source copies.
    covered: Vec<(usize, usize)>,
    relative: String,
    path: PathBuf,
    version: SourceVersion,
    text: String,
}

#[derive(PartialEq, Eq, Hash)]
struct SourceVersion([u64; 7]);

impl SourceVersion {
    #[cfg(unix)]
    fn from_metadata(metadata: &std::fs::Metadata) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        Some(Self([
            metadata.dev(), metadata.ino(), metadata.len(),
            metadata.mtime() as u64, metadata.mtime_nsec() as u64,
            metadata.ctime() as u64, metadata.ctime_nsec() as u64,
        ]))
    }

    #[cfg(not(unix))]
    fn from_metadata(_: &std::fs::Metadata) -> Option<Self> {
        None
    }
}

enum ReadMode { Fresh, Reuse, Child }

impl SourceRead {
    fn cover(&mut self, offset: usize, end: usize) -> bool {
        let repeated = self.covered.iter().any(|&(a, b)| a <= offset && b >= end);
        if !repeated {
            let (mut lo, mut hi) = (offset, end);
            self.covered.retain(|&(a, b)| {
                if b < lo || a > hi { return true; }
                lo = lo.min(a);
                hi = hi.max(b);
                false
            });
            if self.covered.len() == 128 { self.covered.remove(0); }
            self.covered.push((lo, hi));
        }
        repeated
    }


    fn remember(&mut self, offset: usize, result: &str) -> bool {
        let Some((_, body)) = result.split_once('\n') else {
            return false;
        };
        let (body, next) = body
            .rsplit_once("\n[File output truncated. Next offset: ")
            .map_or((body, None), |(body, n)| {
                (body, n.trim_end_matches(']').parse::<usize>().ok())
            });
        let end = next.unwrap_or_else(|| self.text.chars().count());
        let repeated = self.cover(offset, end);
        let mut lines = body
            .lines()
            .filter_map(|line| line.split_once(" | ")?.0.parse::<usize>().ok());
        let Some(first) = lines.next() else { return repeated };
        let last = lines.last().unwrap_or(first);
        let end = body.floor_char_boundary(body.len().min(300));
        let receipt = serde_json::json!({"file":self.relative,"offset":offset,"lines":[first,last],
            "next_offset":next,"excerpt":&body[..end],"excerpt_cut":end<body.len()})
        .to_string();
        self.seen.retain(|(pos, _)| *pos != offset);
        if self.seen.len() >= 8 {
            self.seen.pop_front();
        }
        self.seen.push_back((offset, receipt));
        repeated
    }
}

impl SourceReads {
    pub(super) fn take_revisit(&mut self) -> Option<bool> { self.revisit.take() }

    pub(super) fn child_file(&mut self, workspace: &Workspace, call: &ToolCall) -> Result<String, String> {
        let args: Read = serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
        // Keep the child restricted to regular workspace files (no linked folders).
        let result = self.read(workspace.file(&args.path)?, &args.path, &args, ReadMode::Child)?;
        if let Some(entry) = self.files.back()
            && entry.relative == args.path
            && (entry.text.is_empty() || entry.covered.contains(&(0, entry.text.chars().count())))
            && (self.child_versions.len() < 128 || self.child_versions.contains_key(&args.path)) {
            self.child_versions.insert(args.path, entry.version.0);
        }
        Ok(result)
    }

    pub(super) fn has_file_read(&self,w:&Workspace) -> bool {
        self.files.iter().any(|e|matches!(self.state(w,&e.relative),"read"|"empty"|"partial"))
    }

    pub(super) fn observed_sources<'a>(&'a self, w:&'a Workspace)-> impl Iterator<Item=&'a str> {
        self.files.iter().filter(move |e| self.completed_version(w,&e.relative).is_some()).map(|e|e.text.as_str())
    }

    // A cached snapshot may disprove an example even if the model only
    // requested the failing line. Never expose the omitted text to it or
    // use this as a receipt for reading the entire source.
    pub(super) fn contradicts_call(&self, workspace: &Workspace, answer: &str) -> bool {
        crate::code_focus::contradicted(answer, self.files.iter()
            .filter(|file| matches!(self.state(workspace, &file.relative), "read" | "partial"))
            .map(|file| file.text.as_str()))
    }

    pub(super) fn inspected_paths(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|file| file.relative.as_str())
    }

    pub(super) fn repair_evidence<'a>(&'a self, w: &Workspace) -> Vec<(&'a str, &'a str)> {
        self.files.iter().rev()
            .filter(|e| e.text.len() <= 1200 && self.completed_version(w, &e.relative).is_some())
            .take(3)
            .map(|e| (e.relative.as_str(), e.text.as_str()))
            .collect()
    }

    pub(super) fn completed_text<'a>(&'a self,w:&Workspace,path:&str)->Option<&'a str>{
        self.completed_version(w,path)?;
        Some(&self.files.iter().find(|e|e.relative==path)?.text)
    }

    pub(super) fn contains_literal(&self, path:&str, value:&str)->bool {
        self.files.iter().find(|e|e.relative==path).is_some_and(|e|
            e.text.split(|c:char|!c.is_alphanumeric() && !"-_".contains(c)).any(|token|token==value))
    }

    pub(super) fn short_value(&self, path: &str) -> Option<&str> {
        let value = self.files.iter().find(|e| e.relative == path)?.text.trim();
        (!value.is_empty() && value.len() <= 96
            && value.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')))
            .then_some(value)
    }

    // Only unwrap delimiters if the fresh file confirms the exact literal.
    pub(super) fn plain_literal(&self, workspace: &Workspace, path: &str, task: &str, answer: &str) -> Option<String> {
        self.completed_version(workspace, path)?;
        let text = self.files.iter().find(|e| e.relative == path)?.text.trim();
        super::code_routing::plain_literal(path, task, text, answer)
    }

    pub(super) fn unique_option_line(&self, path: &str, task: &str) -> Option<String> {
        let text = &self.files.iter().find(|e| e.relative == path)?.text;
        let option = task.split_whitespace().map(|t| t.trim_matches('`')).find(|t|
            t.starts_with("--") && t.len()>2 && t.chars().all(|c| c.is_ascii_alphanumeric() || c=='-'))?;
        let mut lines = text.lines().filter(|s| s.contains(option));
        let line = lines.next()?;
        (line.len() <= 240 && lines.next().is_none()).then(|| line.to_owned())
    }

    pub(super) fn complete_child_record(&self, workspace: &Workspace, path: &str) -> Option<String> {
        if self.state(workspace, path) != "read" { return None; }
        let entry = self.files.iter().find(|e| e.relative == path)?;
        (entry.text.len() <= 4096 && !entry.text.trim().is_empty()).then(|| entry.text.clone())
    }

    pub(super) fn completed_paths<'a>(&'a self, workspace: &'a Workspace) -> impl Iterator<Item=&'a str> {
        self.child_versions.iter().filter_map(move |(path, version)| {
            let metadata = std::fs::metadata(workspace.file(path).ok()?).ok()?;
            (SourceVersion::from_metadata(&metadata)?.0 == *version).then_some(path.as_str())
        })
    }

    pub(super) fn completed_version(&self,w:&Workspace,path:&str)->Option<[u64;7]>{
        if !matches!(self.state(w,path),"read"|"empty"){return None}
        self.files.iter().find(|e|e.relative==path).map(|e|e.version.0)
    }

    pub(super) fn state(&self,workspace:&Workspace,path:&str)->&'static str {
        let Ok(file)=workspace.file(path) else { return "path unavailable" };
        let Some(entry)=self.files.iter().find(|e|e.path==file && e.relative==path) else { return "unread" };
        if std::fs::metadata(file).ok().and_then(|m|SourceVersion::from_metadata(&m)).as_ref()!=Some(&entry.version) {
            return "unread";
        }
        if entry.text.is_empty(){return "empty"}
        // cover() merges adjacent ranges in character offsets for this version only.
        if entry.covered.contains(&(0, entry.text.chars().count())) { "read" } else { "partial" }
    }

    pub(super) fn continuation(&self, workspace: &Workspace, limit: usize) -> String {
        let mut result = String::new();
        for entry in self.files.iter().rev() {
            if workspace.resolve_entry(&entry.relative).ok().as_ref() != Some(&entry.path)
                || std::fs::metadata(&entry.path)
                    .ok()
                    .and_then(|m| SourceVersion::from_metadata(&m))
                    .as_ref()
                    != Some(&entry.version)
            {
                continue;
            }
            for (_, receipt) in entry.seen.iter().rev() {
                if result.len() + receipt.len() + 1 <= limit {
                    result.push_str(receipt);
                    result.push('\n');
                }
            }
        }
        result
    }

    fn read(
        &mut self,
        path: PathBuf,
        relative: &str,
        args: &Read,
        mode: ReadMode,
    ) -> Result<String, String> {
        use std::io::Read as _;

        const MAX_SOURCE_BYTES: u64 = 256 * 1024;
        const MAX_FILES: usize = 32;
        let mut file = std::fs::File::open(&path).map_err(|error| error.to_string())?;
        let metadata = file.metadata().map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() > MAX_SOURCE_BYTES {
            return Err("Expected a regular file of at most 256 KiB.".into());
        }
        let version = SourceVersion::from_metadata(&metadata);
        let previous = self
            .files
            .iter()
            .position(|entry| entry.path == path)
            .and_then(|index| self.files.remove(index));
        let previous = previous.filter(|entry| Some(&entry.version) == version.as_ref());
        if matches!(mode, ReadMode::Reuse) && let Some(mut entry) = previous {
            let offset = args.start(&entry.text)?;
            let mut result = source_excerpt(&entry.text, relative, offset, args.limit, true);
            self.revisit = Some(entry.remember(offset, &result));
            result.insert_str(
                "File: ".len() + relative.len() + 1,
                "[Reused the unchanged file snapshot from this turn.]\n",
            );
            self.files.push_back(entry);
            return Ok(result);
        }
        let mut text = String::new();
        (&mut file)
            .take(MAX_SOURCE_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|error| error.to_string())?;
        if text.len() as u64 > MAX_SOURCE_BYTES || text.contains('\0') {
            return Err("Expected a UTF-8 text file of at most 256 KiB.".into());
        }
        let offset = args.start(&text)?;
        // Preserve the plain-text contract used by isolated reviewers. Unlike
        // numbered reads, their default chunk has no 500-line cap.
        let child = matches!(mode, ReadMode::Child);
        let result = if child { args.chunk(&text)? } else { source_excerpt(&text, relative, offset, args.limit, true) };
        if let Some(version) = version
            && file
                .metadata()
                .ok()
                .and_then(|metadata| SourceVersion::from_metadata(&metadata))
                .as_ref()
                == Some(&version)
        {
            if self.files.len() == MAX_FILES {
                self.files.pop_front();
            }
            let (seen, covered) = previous.map(|entry| (entry.seen, entry.covered)).unwrap_or_default();
            let mut entry = SourceRead {
                path,
                version,
                text,
                relative: relative.to_owned(),
                seen, covered,
            };
            self.revisit = Some(if child {
                let mut lines = 0;
                let visible = entry.text.chars().skip(offset).take(16_000).take_while(|&c| {
                    let include = args.limit.is_none_or(|limit| lines < limit.get().min(500));
                    if c == '\n' { lines += 1; }
                    include
                }).count();
                entry.cover(offset, offset.saturating_add(visible))
            } else {
                entry.remember(offset, &result)
            });
            self.files.push_back(entry);
        }
        Ok(result)
    }
}

fn linked_path<'a>(path: &'a Path, linked: &'a HashMap<String, PathBuf>) -> Option<(&'a str, &'a str)> {
    linked.iter().filter_map(|(alias, root)| {
        let relative = path.strip_prefix(root).ok()?.to_str()?;
        if !relative.is_empty() { project_relative_path(relative).ok()?; }
        Some((root.components().count(), alias.as_str(), relative))
    }).max().map(|(_, alias, relative)| (alias, relative))
}

pub(super) fn read_project_file(
    workspace: &Workspace,
    call: &ToolCall,
    linked: &HashMap<String, PathBuf>,
    reads: &mut SourceReads,
    reuse: bool,
) -> Result<String, String> {
    let mut args: Read = serde_json::from_str(&call.arguments).map_err(|e| e.to_string())?;
    if Path::new(&args.path).is_absolute()
        && let Ok(path) = Path::new(&args.path).canonicalize()
        && !path.starts_with(&workspace.root)
        && let Some((alias, relative)) = linked_path(&path, linked)
    {
        args.path = format!("{alias}:{relative}");
    }
    if let Some((alias, _)) = args.path.split_once(':')
        && alias.strip_prefix("linked-folder-").is_some_and(|id| id.len() == 16 && id.bytes().all(|ch| ch.is_ascii_hexdigit()))
        && !linked.contains_key(alias)
    {
        return Err("That folder is not linked to the active project. Use a current linked folder or read a path relative to the active workspace.".into());
    }
    if let Some((alias, relative)) = args.path.split_once(':')
        && let Some(root) = linked.get(alias)
    {
        let folder = Workspace::open(root)?;
        if folder.path() != root {
            return Err("The linked folder moved.".into());
        }
        let path = if relative.is_empty() {
            root.clone()
        } else {
            root.join(project_relative_path(relative)?)
                .canonicalize()
                .map_err(|e| e.to_string())?
        };
        let inside = path
            .strip_prefix(root)
            .map_err(|_| "Path is outside the linked folder.")?;
        if inside
            .components()
            .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
        {
            return Err("Git metadata is unavailable.".into());
        }
        if path.is_dir() {
            let mut names = std::fs::read_dir(path)
                .map_err(|e| e.to_string())?
                .filter_map(Result::ok)
                .filter(|e| !e.file_name().eq_ignore_ascii_case(".git"))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            names.sort();
            return args.chunk(&names.join("\n"));
        }
        return args.chunk(&read_text(&folder.file(relative)?)?);
    }
    let normalized;
    let relative = if Path::new(&args.path).is_absolute() {
        normalized = Path::new(&args.path).canonicalize().map_err(|error| error.to_string())?;
        let relative = normalized.strip_prefix(&workspace.root)
            .map_err(|_| "The file resolves outside the workspace.")?;
        if relative.as_os_str().is_empty() { "." } else {
            relative.to_str().ok_or("Expected a UTF-8 project path.")?
        }
    } else {
        &args.path
    };
    let path = if relative == "." { workspace.root.clone() } else { workspace.resolve_entry(relative)? };
    if path.is_dir() {
        let names = workspace.directory_listing(&path, false)?;
        return args.chunk(if names.is_empty() { "(empty directory)" } else { &names });
    }
    reads.read(path, relative, &args, if reuse { ReadMode::Reuse } else { ReadMode::Fresh })
}

pub(super) fn project_reference(
    files: &HashMap<String, String>,
    call: &ToolCall,
) -> Option<String> {
    let args: Read = serde_json::from_str(&call.arguments).ok()?;
    let name = args
        .path
        .strip_prefix("project-reference:")
        .unwrap_or(&args.path);
    let text = files.get(name)?;
    Some(format!(
        "Imported project reference {name}:\n\n{}",
        args.chunk(text).ok()?
    ))
}

#[derive(Clone, Debug, Serialize)]
pub struct WorkspaceChange {
    pub path: String,
    pub before: String,
    pub after: String,
}

pub(super) fn edit_result(change: &WorkspaceChange) -> String {
    format!("Updated {}. Run a focused check to verify.", change.path)
}

pub(super) async fn apply_edit(
    workspace: &Workspace,
    call: &ToolCall,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<WorkspaceChange, ToolFailure> {
    let args: Edit = serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
    let file = workspace.file(&args.path)?;
    let original = read_text(&file)?;
    if args.before == args.after {
        return Err("The replacement is identical to the original. Propose a change.".into());
    }
    if args.before.is_empty()
        || args.after.len() > 64 * 1024
        || args.after.contains('\0')
        || !unique_match(&original, &args.before)
    {
        return Err("The original string must occur exactly once and the replacement must be text under 64 KiB.".into());
    }
    let details = format!(
        "{}\n\nBefore\n{}\n\nAfter\n{}",
        file.display(),
        args.before,
        args.after
    );
    request_approval(
        host,
        cancel,
        Permission {
            title: "Apply file change".into(),
            details,
        },
    )
    .await?;
    if cancel.is_cancelled() {
        return Err(ToolFailure::canceled());
    }
    if workspace.file(&args.path)? != file || read_text(&file)? != original {
        return Err("The file changed while approval was pending. Read it again.".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(file.parent().ok_or("File has no parent.")?)
        .map_err(|error| error.to_string())?;
    tmp.write_all(original.replacen(&args.before, &args.after, 1).as_bytes())
        .map_err(|error| error.to_string())?;
    tmp.as_file()
        .set_permissions(
            file.metadata()
                .map_err(|error| error.to_string())?
                .permissions(),
        )
        .map_err(|error| error.to_string())?;
    if cancel.is_cancelled() {
        return Err(ToolFailure::canceled());
    }
    tmp.persist(&file).map_err(|error| error.to_string())?;
    if let Ok(path) = Path::new(&args.path).strip_prefix(ARTIFACT_DIRECTORY)
        && workspace.artifact_file(path).is_ok()
    {
        host.emit(Event::ArtifactAvailable {
            path: path.to_string_lossy().into(),
        });
    }
    Ok(WorkspaceChange {
        path: args.path,
        before: args.before,
        after: args.after,
    })
}

pub(super) fn read_artifact(workspace: &Workspace, call: &ToolCall) -> Result<String, String> {
    let args: Read = serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
    let path = workspace.artifact_file(Path::new(&args.path))?;
    let text = if crate::artifacts::is_docx(&path) {
        use std::io::Read as _;
        let file = std::fs::File::open(&path).map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        file.take(8 * 1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        crate::docx::document_text(&bytes)?
    } else {
        read_text(&path)?
    };
    args.chunk(&text)
}

pub(super) async fn save_artifact(
    workspace: &Workspace,
    args: &Artifact,
    host: &impl Host,
    cancel: &CancellationToken,
    approval: bool,
) -> Result<String, ToolFailure> {
    let relative = authorize_save(workspace, &args.name, &args.content, host, cancel, approval).await?;
    workspace.write_artifact(&args.name, &args.content, host)?;
    Ok(publish_output(&args.name, relative, host))
}

pub(super) async fn save_docx(
    workspace: &Workspace,
    document: &crate::word_tools::WordOutput,
    host: &impl Host,
    cancel: &CancellationToken,
    approval: bool,
) -> Result<String, ToolFailure> {
    let relative = authorize_save(workspace, &document.name, &document.excerpt, host, cancel, approval).await?;
    if let Some(original) = &document.original {
        workspace.replace_binary_artifact(&document.name, original, &document.bytes, crate::ArtifactCheckMethod::ParseDocx, host)?;
    } else {
        workspace.write_docx(&document.name, &document.bytes, host)?;
    }
    Ok(publish_output(&document.name, relative, host))
}

pub(super) async fn authorize_save(
    workspace: &Workspace, name: &str, preview: &str, host: &impl Host,
    cancel: &CancellationToken, approval: bool,
) -> Result<String, ToolFailure> {
    let relative = format!("{ARTIFACT_DIRECTORY}/{name}");
    if approval {
        let details = format!(
            "{}\n\n{preview}",
            workspace.path().join(&relative).display()
        );
        request_approval(
            host,
            cancel,
            Permission {
                title: "Save artifact".into(),
                details,
            },
        )
        .await?;
    }
    if cancel.is_cancelled() {
        return Err(ToolFailure::canceled());
    }
    Ok(relative)
}

pub(super) fn publish_output(name: &str, relative: String, host: &impl Host) -> String {
    host.emit(Event::ArtifactAvailable { path: name.into() });
    format!("Saved {relative} after passing the file check. Requested a file card.")
}

#[derive(Default)]
pub(super) struct CommandTiming {
    pub approval_ms: Option<u64>,
    pub command_ms: Option<u64>,
}

#[derive(Default)]
pub(super) struct CheckResults {
    input: String,
    passed: HashMap<Check, (u64, String)>,
}

fn python_test_runner(check: &Check, executable: &Path) -> Option<PathBuf> {
    if check.executable == "pytest" {
        return Some(executable.to_owned());
    }
    let python = if check.executable == "env" {
        let mut args = check.args.iter().map(String::as_str)
            .skip_while(|arg| arg.split_once('=').is_some_and(|(key, _)| {
                !key.is_empty() && key.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            }));
        let python = Path::new(args.next()?);
        if !python.is_absolute() || args.next()? != "-m" || args.next()? != "pytest" {
            return None;
        }
        python
    } else {
        if !matches!(check.args.as_slice(), [module, name, ..] if module == "-m" && matches!(name.as_str(), "pytest" | "unittest")) {
            return None;
        }
        Path::new(&check.executable)
    };
    let version = python.file_name()?.to_str()?.strip_prefix("python")?;
    if !version.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.') {
        return None;
    }
    Some(if python.is_absolute() { python } else { executable }.to_owned())
}

async fn check_snapshot(root: &Path, executable: &Path, runner: &Path) -> Option<u64> {
    let (root, executable, runner) = (root.to_owned(), executable.to_owned(), runner.to_owned());
    tokio::task::spawn_blocking(move || {
        let mut digest = DefaultHasher::new();
        root.hash(&mut digest);
        snapshot::capture(&root, &CancellationToken::new()).ok()?.version.hash(&mut digest);
        if root.join(".git").exists() {
            let head = std::process::Command::new("git").arg("-C").arg(&root)
                .args(["rev-parse", "--verify", "HEAD"]).output().ok()?;
            if !head.status.success() { return None; }
            head.stdout.hash(&mut digest);
        }
        for path in [&executable, &runner] {
            path.canonicalize().ok()?.hash(&mut digest);
            SourceVersion::from_metadata(&std::fs::metadata(path).ok()?)?.hash(&mut digest);
        }
        // Compare project inputs without reading their contents or generated pytest caches.
        let entries = walkdir::WalkDir::new(&root).sort_by_file_name().into_iter()
            .filter_entry(|entry| entry.depth() == 0 || !matches!(
                entry.file_name().to_str(), Some(".git" | ".pytest_cache" | "__pycache__")
            ));
        for (index, entry) in entries.enumerate() {
            if index >= 120_000 {
                return None;
            }
            let entry = entry.ok()?;
            entry.path().strip_prefix(&root).ok()?.hash(&mut digest);
            entry.file_type().is_dir().hash(&mut digest);
            if entry.file_type().is_symlink() && !entry.path().canonicalize().ok()?.starts_with(&root) {
                return None;
            }
            if entry.file_type().is_file() || entry.file_type().is_symlink() {
                SourceVersion::from_metadata(&entry.metadata().ok()?)?.hash(&mut digest);
            } else if !entry.file_type().is_dir() {
                return None;
            }
        }
        Some(digest.finish())
    }).await.ok().flatten()
}

pub(super) const REUSED_PYTEST: &str = "[Reused a successful pytest run from this task. No new process was started.]\n";

const REUSED_UNITTEST: &str = "[Reused a successful unittest run from this task. No new process was started.]\n";
pub(super) fn reused_result(output: &str) -> Option<&str> {
    output.strip_prefix(REUSED_PYTEST).or_else(|| output.strip_prefix(REUSED_UNITTEST))
}

impl CheckResults {
    pub(super) fn restore(input: &str, receipts: Vec<(Check, u64, String)>) -> Self {
        Self {
            input: input.into(),
            passed: receipts.into_iter().take(8).map(|(mut check, fingerprint, output)| {
                check.timeout_seconds = None;
                (check, (fingerprint, output))
            }).collect(),
        }
    }

    pub(super) fn snapshot(&self) -> Vec<(Check, u64, String)> {
        self.passed.iter().map(|(check, (fingerprint, output))|
            (check.clone(), *fingerprint, output.clone())).collect()
    }

    // Resume must never fall through to a real process or a permission prompt.
    pub(super) async fn validated_python_test(
        &self, workspace: &Workspace, hash: &str,
    ) -> Option<(ToolCall, &str)> {
        let (check, (fingerprint, output)) = self.passed.iter()
            .find(|(check, _)| check.stdin.is_none() && check.receipt_hash() == hash)?;
        let executable = resolve_project_command(&check.executable, &check.args).ok()?;
        let runner = python_test_runner(check, &executable)?;
        if check_snapshot(&workspace.root, &executable, &runner).await? != *fingerprint {
            return None;
        }
        let call = ToolCall {
            name: "run_check".into(),
            id: "saved-pytest".into(),
            arguments: serde_json::to_string(check).ok()?,
        };
        Some((call, output))
    }

    pub(super) async fn run(
        &mut self,
        workspace: &Workspace,
        call: &ToolCall,
        host: &impl Host,
        cancel: &CancellationToken,
        input: &str,
        compacted: bool,
        timing: &mut CommandTiming,
        before_start: impl FnOnce() -> Result<(), String>,
    ) -> Result<String, ToolFailure> {
        if self.input != input {
            self.input = input.to_owned();
            self.passed.clear();
        }
        let mut check = Check::parse(&call.arguments).map_err(|e| format!("{e} No command ran."))?;
        let executable = resolve_project_command(&check.executable, &check.args)?;
        // A different wait limit does not invalidate a completed pytest result.
        let timeout = check.timeout_seconds.take().unwrap_or(60);
        let runner = check.stdin.is_none().then(|| python_test_runner(&check, &executable)).flatten();
        let prior = self.passed.get(&check);
        if let (true, Some((previous, output)), Some(runner)) = (compacted, prior, runner.as_ref())
            && check_snapshot(&workspace.root, &executable, runner).await == Some(*previous)
        {
            if cancel.is_cancelled() {
                return Err(ToolFailure::canceled());
            }
            let prefix = if matches!(check.args.as_slice(), [m, name, ..] if m == "-m" && name == "unittest") {
                REUSED_UNITTEST
            } else { REUSED_PYTEST };
            return Ok(format!("{prefix}{output}"));
        }

        let display = serde_json::to_string(&check.args).map_err(|error| error.to_string())?;
        let stdin = check.stdin.as_ref().map(|text| format!("\nStandard input: {}", serde_json::Value::String(text.clone()))).unwrap_or_default();
        let start = Instant::now();
        let approval = request_approval(
            host,
            cancel,
            Permission {
                title: "Run project command".into(),
                details: format!(
                    "Directory: {}\nExecutable: {}\nArguments: {display}\nTimeout: {timeout} seconds{stdin}",
                    workspace.root.display(),
                    executable.display()
                ),
            },
        ).await;
        timing.approval_ms = Some(start.elapsed().as_millis() as u64);
        if let Err(mut failure) = approval {
            if failure.status == ToolStatus::PermissionDenied {
                failure.detail.push_str(" This attempt did not start. Any earlier completed run is a separate result.");
                if let Some((_, output)) = prior {
                    failure.detail.push_str(&format!("\nEarlier successful run (valid for its original workspace state):\n{output}"));
                }
            }
            return Err(failure);
        }
        let before = match &runner {
            Some(runner) => check_snapshot(&workspace.root, &executable, runner).await,
            None => None,
        };
        if cancel.is_cancelled() {
            return Err(ToolFailure::canceled());
        }
        let program = executable.to_str().ok_or("Executable path is not representable as UTF-8.")?;
        let args: Vec<_> = check.args.iter().map(String::as_str).collect();
        // Only checkpoint an authorized action, immediately before dispatch.
        before_start()?;
        let start = Instant::now();
        let output = workspace.command_with_output(program, &args, cancel,
            CommandOptions { timeout: Duration::from_secs(timeout), stdin: check.stdin.as_deref() },
            |stream, text| host.emit(Event::ToolOutput { id: call.id.clone(), stream: stream.into(), text }),
        ).await;
        timing.command_ms = Some(start.elapsed().as_millis() as u64);
        let output = output.map_err(|error| {
            if cancel.is_cancelled() { ToolFailure::canceled() } else { error.into() }
        })?;
        let text: String = output.text.chars().take(16_000).collect();
        let summary = format!("{}\n{text}", output.status);
        self.passed.remove(&check);
        if !output.success {
            return Err(summary.into());
        }
        if crate::recovery_checks::observation(call, "", None).is_some() {
            if let Some(reason) = crate::recovery_checks::failure(&output.text) {
                return Err(format!("{summary}\nVerification failed ({reason}), despite outer exit 0.").into());
            }
            if crate::recovery_checks::masked(&check) {
                return Err(format!("{summary}\nUnverified wrapper. Use direct argv, e.g. docker exec -w DIR CONTAINER PROGRAM ARGS. Preserve the runner exit status; page output separately.").into());
            }
        }
        if let (Some(before), Some(runner)) = (before, runner)
            && check_snapshot(&workspace.root, &executable, &runner).await == Some(before)
        {
            if self.passed.len() == 8 {
                self.passed.clear();
            }
            self.passed.insert(check, (before, summary.clone()));
        }
        Ok(summary)
    }
}

pub(super) async fn execute(
    workspace: &Workspace,
    call: &ToolCall,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    match call.name.as_str() {
        "check_project_commands" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Commands { names: Vec<String> }
            let args: Commands = serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
            if args.names.is_empty() || args.names.len() > 16 || args.names.iter().any(|name| !valid_executable_name(name)) {
                return Err("Supply 1–16 plain executable names of up to 80 bytes.".into());
            }
            let available = args.names.into_iter().map(|name| {
                let found = resolve_project_command(&name, &[]).is_ok();
                serde_json::json!({"name": name, "available": found})
            }).collect::<Vec<_>>();
            Ok(serde_json::Value::Array(available).to_string())
        }
        "read_file" => {
            let args: Read =
                serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
            let text = read_text(&workspace.file(&args.path)?)?;
            args.chunk(&text).map_err(ToolFailure::from)
        }
        "replace_text" => apply_edit(workspace, call, host, cancel)
            .await
            .map(|change| edit_result(&change)),
        "write_artifact" => save_artifact(workspace, &Artifact::parse(call)?, host, cancel, true).await,
        "present_artifact" => {
            let args: ArtifactPath =
                serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
            workspace.artifact_file(Path::new(&args.path))?;
            host.emit(Event::ArtifactAvailable { path: args.path });
            Ok("Artifact shown in the conversation.".into())
        }
        _ => Err(ToolFailure::new(
            ToolStatus::Unavailable,
            format!("Unknown tool: {}", call.name),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_does_not_embed_an_io_buffer_in_the_review_future() {
        let mut reader = tokio::io::empty();
        let future = capture(&mut reader, |_| {});
        assert!(std::mem::size_of_val(&future) < 2048);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn diagnostic_read_of_a_historical_failure_is_successful() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        std::fs::write(dir.path().join("old.log"), "previous build failed\n").unwrap();
        let result = workspace.command("/usr/bin/grep", &["failed", "old.log"], &CancellationToken::new()).await.unwrap();
        assert!(result.success);
        assert!(result.text.contains("previous build failed"));
        assert_eq!(result.status, "exit status: 0");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn project_command_streams_from_workspace_and_returns_exit_status() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(directory.path()).unwrap();
        std::fs::write(workspace.path().join("check.sh"),
            "printf 'ready\\n'; cat; printf 'warning\\n' >&2; sleep 1; exit 7")
            .unwrap();
        let (output, mut received) = tokio::sync::mpsc::unbounded_channel();
        let cancel = CancellationToken::new();
        let run = workspace.command_with_output("/bin/sh", &["check.sh"], &cancel,
            CommandOptions { timeout: Duration::from_secs(5), stdin: Some("sent through stdin\n") },
            |stream, text| { let _ = output.send((stream, text)); });
        let (result, first) = tokio::join!(run, tokio::time::timeout(Duration::from_millis(750), received.recv()));
        let (stream, first) = first.unwrap().unwrap();
        assert_eq!(stream, "stdout");
        assert!(first.starts_with("ready\n"));
        let result = result.unwrap();
        assert_eq!(result.status, "exit status: 7");
        assert!(!result.success);
        assert!(result.text.contains("sent through stdin"));
        assert!(result.text.contains("warning"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn project_command_stops_after_cancel_or_timeout() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(directory.path()).unwrap();
        let cancel = CancellationToken::new();
        let run = workspace.command_with_output("/bin/sh", &["-c", "echo started; sleep 30 & wait"], &cancel,
            CommandOptions::default(), |_, _| cancel.cancel());
        assert_eq!(tokio::time::timeout(Duration::from_secs(2), run).await.unwrap().err().as_deref(),
            Some("Command canceled."));

        let fresh = CancellationToken::new();
        let run = workspace.command_with_output("/bin/sh", &["-c", "sleep 30"], &fresh,
            CommandOptions { timeout: Duration::from_secs(1), stdin: None }, |_, _| {});
        assert_eq!(tokio::time::timeout(Duration::from_secs(3), run).await.unwrap().err().as_deref(),
            Some("Command timed out after 1 seconds."));
    }

    use crate::Event;

    #[test]
    fn numbered_source_preserves_line_numbers_across_character_offsets() {
        assert_eq!(read_numbered_source("é\r\nsecond\nlast", "source.txt", 5),
            "File: source.txt\n2 | cond\n3 | last");
        let long = format!("{}\nnext", "é".repeat(16_000));
        assert!(read_numbered_source(&long, "source.txt", 0).ends_with("[File output truncated. Next offset: 16000]"));
        assert_eq!(read_numbered_source(&long, "source.txt", 16_000), "File: source.txt\n1 | \n2 | next");
        let many_lines = format!("{}next", "\n".repeat(500));
        assert!(read_numbered_source(&many_lines, "source.txt", 0).ends_with("[File output truncated. Next offset: 500]"));
        assert_eq!(read_numbered_source(&many_lines, "source.txt", 500), "File: source.txt\n501 | next");
    }

    #[test]
    fn linked_project_folders_read_live_files_within_their_root() {
        let primary = tempfile::tempdir().unwrap();
        let linked = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(primary.path()).unwrap();
        let roots = HashMap::from([("linked-folder-1".into(), linked.path().canonicalize().unwrap())]);
        let read = |path: &str| read_project_file(&workspace, &ToolCall {
            id: "read".into(), name: "read_file".into(), arguments: serde_json::json!({"path": path}).to_string(),
        }, &roots, &mut SourceReads::default(), false);
        let file = linked.path().join("notes.txt");
        std::fs::write(&file, "first").unwrap();
        assert!(read("linked-folder-1:").unwrap().contains("notes.txt"));
        assert!(read("linked-folder-1:notes.txt").unwrap().contains("first"));
        assert_eq!(read(file.to_str().unwrap()).unwrap(), "first");
        assert!(read(linked.path().to_str().unwrap()).unwrap().contains("notes.txt"));
        assert_eq!(workspace.normalize_prompt_paths(&format!("Read {}", file.display()), &roots).unwrap(),
            "Read linked-folder-1:notes.txt");
        std::fs::write(&file, "updated").unwrap();
        assert!(read("linked-folder-1:notes.txt").unwrap().contains("updated"));
        assert!(read("linked-folder-1:../notes.txt").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(primary.path(), linked.path().join("outside")).unwrap();
            assert!(read("linked-folder-1:outside").is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn coverage_tracks_the_union_of_returned_unicode_ranges_per_version() {
        let project = tempfile::tempdir().unwrap();
        let w = Workspace::open(project.path()).unwrap();
        let path = w.path().join("matrix.txt");
        std::fs::write(&path, "ёж\nbb\ncc\ndd\nee").unwrap();
        let mut reads = SourceReads::default();
        let mut visit = |args: serde_json::Value, reuse| {
            let call = ToolCall {id: "r".into(), name:"read_file".into(), arguments: args.to_string()};
            read_project_file(&w, &call, &HashMap::new(), &mut reads, reuse).unwrap();
            reads.take_revisit().unwrap()
        };
        assert!(!visit(serde_json::json!({"path":"matrix.txt","line":1,"limit":2}), false));
        assert!(!visit(serde_json::json!({"path":"matrix.txt","offset":6,"limit":2}), true));
        assert!(visit(serde_json::json!({"path":"matrix.txt","offset":1,"limit":4}), false));
        assert!(visit(serde_json::json!({"path":"matrix.txt","line":2,"limit":2}), true));
        assert!(!visit(serde_json::json!({"path":"matrix.txt","line":4,"limit":2}), false));
        std::fs::write(&path, "ёж\nbb\nzz\ndd\nee").unwrap();
        assert!(!visit(serde_json::json!({"path":"matrix.txt","line":3,"limit":1}), true));
    }

    #[test]
    fn partial_read_can_refute_a_call_without_proving_a_full_read() {
        let project = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(project.path()).unwrap();
        let path = workspace.path().join("cases.py");
        std::fs::write(&path, "value = offset(21, 14)\nassert value == 7").unwrap();
        let mut reads = SourceReads::default();
        let call = ToolCall { id: "read".into(), name: "read_file".into(),
            arguments: serde_json::json!({"path":"cases.py","line":2}).to_string() };
        let text = read_project_file(&workspace, &call, &HashMap::new(), &mut reads, false).unwrap();
        assert!(!text.contains("offset("));
        assert_eq!(reads.state(&workspace, "cases.py"), "partial");
        assert!(reads.observed_sources(&workspace).next().is_none());
        assert!(reads.contradicts_call(&workspace, "called offset(14, 21)"));
        std::fs::write(path, "value = offset(9, 6)").unwrap();
        assert!(!reads.contradicts_call(&workspace, "called offset(14, 21)"));
    }

    #[test]
    fn source_reads_reuse_an_unchanged_file_at_any_offset_and_invalidate_replacements() {
        let project = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(project.path()).unwrap();
        let path = workspace.path().join("matrix.txt");
        std::fs::write(&path, "original\nline two").unwrap();
        let mut reads = SourceReads::default();
        let read = |reads: &mut SourceReads, offset: usize, reuse: bool| read_project_file(
            &workspace,
            &ToolCall { id: "read".into(), name: "read_file".into(),
                arguments: serde_json::json!({"path": "matrix.txt", "offset": offset}).to_string() },
            &HashMap::new(), reads, reuse,
        ).unwrap();
        assert_eq!(read(&mut reads, 0, false), "File: matrix.txt\n1 | original\n2 | line two");
        assert!(read(&mut reads, 0, true).contains("Reused the unchanged file snapshot"));
        let tail = read(&mut reads, 9, true);
        assert!(tail.contains("Reused the unchanged file snapshot"));
        assert!(tail.ends_with("2 | line two"));
        let receipt=reads.continuation(&workspace,2000);
        assert!(receipt.contains("original") && receipt.contains("\"offset\":9"));
        assert!(reads.continuation(&workspace,10).is_empty());
        let replacement = workspace.path().join("replacement.txt");
        std::fs::write(&replacement, "modified\nline two").unwrap();
        std::fs::rename(replacement, &path).unwrap();
        assert!(reads.continuation(&workspace,2000).is_empty());
        assert_eq!(read(&mut reads, 0, true), "File: matrix.txt\n1 | modified\n2 | line two");
        assert!(read(&mut reads, 0, true).contains("Reused the unchanged file snapshot"));
    }

    struct Decline;

    impl Host for Decline {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool {
            false
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn compacted_pytest_reuses_one_execution_until_project_files_change() {
        use std::{os::unix::fs::PermissionsExt, sync::atomic::{AtomicUsize, Ordering}};

        #[derive(Default)]
        struct ApproveOnce(AtomicUsize);
        impl Host for ApproveOnce {
            fn emit(&self, _: Event) {}
            async fn approve(&self, _: Permission) -> bool {
                self.0.fetch_add(1, Ordering::SeqCst) == 0
            }
        }

        let project = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(project.path()).unwrap();
        let runner = project.path().join("python3");
        std::fs::write(&runner, "#!/bin/sh\n[ \"$*\" = '-m pytest -q' ] || exit 1\nprintf '24 passed\\n'\n").unwrap();
        std::fs::set_permissions(&runner, std::fs::Permissions::from_mode(0o700)).unwrap();
        let source = project.path().join("test_sample.py");
        std::fs::write(&source, "before").unwrap();
        let call = ToolCall {
            id: "check".into(), name: "run_check".into(),
            arguments: serde_json::json!({"executable":"env", "args":[runner, "-m", "pytest", "-q"]}).to_string(),
        };
        let host = ApproveOnce::default();
        let cancel = CancellationToken::new();
        let mut results = CheckResults::default();
        let original = results.run(&workspace, &call, &host, &cancel, "input", false, &mut CommandTiming::default(), || Ok(())).await.unwrap();
        assert_eq!(original, "exit status: 0\n24 passed\n");
        let mut results = CheckResults::restore("input", results.snapshot());
        let mut call = call;
        call.arguments = serde_json::json!({"executable":"env", "args":[runner, "-m", "pytest", "-q"], "timeout_seconds":90}).to_string();
        let repeat = results.run(&workspace, &call, &host, &cancel, "input", true, &mut CommandTiming::default(), || Ok(())).await.unwrap();
        assert!(repeat.starts_with("[Reused a successful pytest run"));
        assert!(repeat.ends_with(&original));
        assert_eq!(host.0.load(Ordering::SeqCst), 1);
        std::fs::write(&source, "change").unwrap();
        let denied = results.run(&workspace, &call, &host, &cancel, "input", true, &mut CommandTiming::default(), || Ok(())).await.unwrap_err();
        assert_eq!(denied.status, ToolStatus::PermissionDenied);
        assert!(denied.detail.contains("This attempt did not start."));
        assert!(denied.detail.contains(&original));
        assert_eq!(host.0.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn declined_edit_keeps_the_file_intact() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("sample.txt");
        std::fs::write(&file, "before").unwrap();
        let workspace = Workspace::open(folder.path()).unwrap();
        let call = ToolCall {
            id: "edit-1".into(),
            name: "replace_text".into(),
            arguments: r#"{"path":"sample.txt","before":"before","after":"after"}"#.into(),
        };
        let result = execute(&workspace, &call, &Decline, &CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(result.status, ToolStatus::PermissionDenied);
        assert_eq!(std::fs::read_to_string(file).unwrap(), "before");
        let cancel = CancellationToken::new();
        cancel.cancel();
        let result = execute(&workspace, &call, &Decline, &cancel)
            .await
            .unwrap_err();
        assert_eq!(result.status, ToolStatus::Canceled);
    }

    #[tokio::test]
    async fn identical_replacement_is_a_tool_error() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("sample.txt"), "same").unwrap();
        let workspace = Workspace::open(folder.path()).unwrap();
        let call = ToolCall {
            id: "edit-2".into(),
            name: "replace_text".into(),
            arguments: r#"{"path":"sample.txt","before":"same","after":"same"}"#.into(),
        };
        let result = execute(&workspace, &call, &Decline, &CancellationToken::new()).await;
        assert!(
            result
                .unwrap_err()
                .detail
                .contains("replacement is identical")
        );
    }

    #[tokio::test]
    async fn review_source_uses_the_worktree_and_the_original_revision() {
        let project = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let result = std::process::Command::new("git")
                .current_dir(project.path())
                .args(args)
                .output()
                .unwrap();
            assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        };
        git(&["init", "-q"]);
        let worktree = other.path().join("review");
        let project_dir = project.path().join("module");
        std::fs::create_dir(&project_dir).unwrap();
        let name = "proof file.txt";
        std::fs::write(project_dir.join(name), "context\nbase line\nend\n").unwrap();
        git(&["add", "."]);
        git(&["-c", "user.name=Review", "-c", "user.email=review@example.test", "commit", "-qm", "base"]);
        git(&["worktree", "add", "--detach", worktree.to_str().unwrap(), "HEAD"]);
        let review_dir = worktree.join("module");
        std::fs::write(review_dir.join(name), "context\nworktree line\nend\n").unwrap();
        let workspace = Workspace::open(&review_dir).unwrap();
        let original = Workspace::open(&project_dir).unwrap();
        let diff = workspace.diff().await.unwrap();
        assert_eq!(diff.workspace, workspace.path());
        assert!(diff.patch.contains("+++ b/proof file.txt"));
        let anchor = DiffLineAnchor {
            workspace: diff.workspace,
            path: name.into(),
            line: 2,
            text: "worktree line".into(),
            base: None,
        };
        let source = workspace.diff_source(&anchor).await.unwrap();
        assert_eq!(source.first_line, 1);
        assert_eq!(source.lines[1], "worktree line");
        assert!(original.diff_source(&anchor).await.is_err());

        let deleted = DiffLineAnchor { text: "base line".into(), base: diff.base, ..anchor };
        let source = workspace.diff_source(&deleted).await.unwrap();
        assert_eq!(source.lines[1], "base line");
        let stale = DiffLineAnchor { base: None, ..deleted };
        assert!(workspace.diff_source(&stale).await.unwrap_err().contains("source line has changed"));
        let invalid = DiffLineAnchor { path: "../outside".into(), ..stale };
        assert!(workspace.diff_source(&invalid).await.is_err());
    }

    #[test]
    fn rejects_overlapping_matches() {
        assert!(unique_match("привет", "вет"));
        assert!(!unique_match("ааа", "аа"));
    }
}
