use crate::{
    ARTIFACT_DIRECTORY, Event, Host, Permission, ToolCall, ToolStatus,
    artifacts::validate_text_artifact,
    tool_result::{ToolFailure, request_approval},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::Write,
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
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

impl Workspace {
    pub fn open(path: &Path) -> Result<Self, String> {
        let root = path.canonicalize().map_err(|error| error.to_string())?;
        if !root.is_dir() {
            return Err("Select a directory.".into());
        }
        Ok(Self { root })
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
        let cancel = CancellationToken::new();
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
        let head = self
            .command("git", &["rev-parse", "--verify", "HEAD"], &cancel)
            .await?;
        let base = head.success.then(|| head.text.trim().to_owned());
        let mut args = vec!["--no-pager", "-c", "core.quotepath=false", "diff",
            "--no-ext-diff", "--no-textconv", "--no-color", "--relative", "--src-prefix=a/", "--dst-prefix=b/"];
        if let Some(base) = &base {
            args.push(base);
        }
        args.extend(["--", "."]);
        let diff = self.command("git", &args, &cancel).await?;
        if !diff.success {
            return Err(diff.text);
        }
        Ok(WorktreeDiff {
            workspace: self.root.clone(),
            base,
            status: status.text,
            patch: diff.text,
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
        let mut command = Command::new(executable);
        command
            .args(args)
            .env("PATH", crate::executable_path())
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(unix)]
        command.process_group(0);
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        let mut stdout = child.stdout.take().ok_or("Could not capture stdout.")?;
        let mut stderr = child.stderr.take().ok_or("Could not capture stderr.")?;
        #[cfg(unix)]
        let process_group = child.id();
        let outcome = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err("Command canceled.".into()),
            result = tokio::time::timeout(Duration::from_secs(60), async {
                tokio::try_join!(child.wait(), capture(&mut stdout), capture(&mut stderr))
            }) => match result {
                Ok(value) => value.map_err(|error| error.to_string()),
                Err(_) => Err("Command timed out.".into()),
            },
        };
        let (status, stdout, stderr) = match outcome {
            Ok(output) => output,
            Err(error) => {
                #[cfg(unix)]
                if let Some(id) = process_group {
                    // The child was launched in its own group above.
                    unsafe {
                        libc::kill(-(id as i32), libc::SIGKILL);
                    }
                }
                let _ = child.kill().await;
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
            status: status.to_string(),
            text,
        })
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

async fn capture(reader: &mut (impl AsyncRead + Unpin)) -> std::io::Result<String> {
    const LIMIT: usize = 256 * 1024;
    let mut buffer = [0; 8192];
    let mut kept = Vec::new();
    let mut truncated = false;
    loop {
        let read = reader.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        let retain = read.min(LIMIT - kept.len());
        kept.extend_from_slice(&buffer[..retain]);
        truncated |= read > retain;
    }
    let mut output = String::from_utf8_lossy(&kept).into_owned();
    if truncated {
        output.push_str("\n[Output truncated at 256 KiB]");
    }
    Ok(output)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    path: String,
    #[serde(default)]
    offset: usize,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    executable: String,
    args: Vec<String>,
}

pub(super) fn resolve_project_command(
    executable: &str,
    args: &[String],
) -> Result<PathBuf, String> {
    if executable.is_empty()
        || executable.starts_with('.')
        || !executable
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte))
        || args.len() > 32
        || args
            .iter()
            .any(|arg| arg.len() > 2048 || arg.contains('\0'))
    {
        return Err("Use a command name with up to 32 literal arguments.".into());
    }
    which::which_in(executable, Some(crate::executable_path()), ".")
        .map_err(|_| format!("Command not found on PATH: {executable}"))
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
) -> Result<String, String> {
    let mut args: Read = serde_json::from_str(&call.arguments).map_err(|e| e.to_string())?;
    if Path::new(&args.path).is_absolute()
        && let Ok(path) = Path::new(&args.path).canonicalize()
        && !path.starts_with(&workspace.root)
        && let Some((alias, relative)) = linked_path(&path, linked)
    {
        args.path = format!("{alias}:{relative}");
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
            return Ok(read_chunk(&names.join("\n"), args.offset));
        }
        return Ok(read_chunk(
            &read_text(&folder.file(relative)?)?,
            args.offset,
        ));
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
        return Ok(read_chunk(if names.is_empty() { "(empty directory)" } else { &names }, args.offset));
    }
    Ok(read_chunk(
        &read_text(&workspace.file(relative)?)?,
        args.offset,
    ))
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
        read_chunk(text, args.offset)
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
    Ok(read_chunk(&text, args.offset))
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
    workspace.write_docx(&document.name, &document.bytes, host)?;
    Ok(publish_output(&document.name, relative, host))
}

async fn authorize_save(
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

pub(super) async fn execute(
    workspace: &Workspace,
    call: &ToolCall,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    match call.name.as_str() {
        "read_file" => {
            let args: Read =
                serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
            let text = read_text(&workspace.file(&args.path)?)?;
            Ok(read_chunk(&text, args.offset))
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
        "run_check" => {
            let args: Check =
                serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
            let executable = resolve_project_command(&args.executable, &args.args)?;
            let display = serde_json::to_string(&args.args).map_err(|error| error.to_string())?;
            request_approval(
                host,
                cancel,
                Permission {
                    title: "Run project command".into(),
                    details: format!(
                        "Directory: {}\nExecutable: {}\nArguments: {display}",
                        workspace.root.display(),
                        executable.display()
                    ),
                },
            )
            .await?;
            if cancel.is_cancelled() {
                return Err(ToolFailure::canceled());
            }
            let executable = executable
                .to_str()
                .ok_or("Executable path is not representable as UTF-8.")?;
            let flags: Vec<_> = args.args.iter().map(String::as_str).collect();
            let output = workspace.command(executable, &flags, cancel).await?;
            let text: String = output.text.chars().take(16_000).collect();
            let summary = format!("{}\n{text}", output.status);
            if output.success {
                Ok(summary)
            } else {
                Err(summary.into())
            }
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
    use crate::Event;

    #[test]
    fn linked_project_folders_read_live_files_within_their_root() {
        let primary = tempfile::tempdir().unwrap();
        let linked = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(primary.path()).unwrap();
        let roots = HashMap::from([("linked-folder-1".into(), linked.path().canonicalize().unwrap())]);
        let read = |path: &str| read_project_file(&workspace, &ToolCall {
            id: "read".into(), name: "read_file".into(), arguments: serde_json::json!({"path": path}).to_string(),
        }, &roots);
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

    struct Decline;

    impl Host for Decline {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool {
            false
        }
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
