use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::{
    AppState, SessionStore,
    project_memory::{MemoryView, ProjectMemory},
};

const MAX_FILES: usize = 12;
const MAX_INPUT: usize = 4 * 1024 * 1024;
const MAX_STORED_TEXT: usize = 64 * 1024;
const FIELD_LIMIT: usize = 4096;

#[derive(Clone, Default, Deserialize, Serialize)]
pub struct ProjectContext {
    #[serde(default)]
    pub(super) folders: Vec<PathBuf>,
    instructions: String,
    memory: String,
    files: Vec<Reference>,
    #[serde(default)]
    pub(super) learned: ProjectMemory,
}

#[derive(Clone, Deserialize, Serialize)]
struct Reference {
    id: String,
    name: String,
    text: String,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    bytes: usize,
    #[serde(default)]
    added_at: Option<u64>,
}

#[derive(Serialize)]
pub struct ContextView<'a> {
    folders: &'a [PathBuf],
    instructions: &'a str,
    memory: &'a str,
    learned_memory: MemoryView<'a>,
    files: Vec<ReferenceView<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReferenceView<'a> {
    id: &'a str,
    name: &'a str,
    pinned: bool,
    bytes: usize,
    added_at: Option<u64>,
}

impl ProjectContext {
    fn view(&self, store: &SessionStore, project: &Path) -> Result<serde_json::Value, String> {
        serde_json::to_value(ContextView {
            folders: &self.folders,
            instructions: &self.instructions,
            memory: &self.memory,
            learned_memory: self.learned.view(
                store.memory_jobs.contains_key(project),
                store.memory_errors.get(project).map(String::as_str),
            ),
            files: self
                .files
                .iter()
                .map(|file| ReferenceView {
                    id: &file.id,
                    name: &file.name,
                    pinned: file.pinned,
                    bytes: file.bytes,
                    added_at: file.added_at,
                })
                .collect(),
        })
        .map_err(|error| error.to_string())
    }

    pub(super) fn into_files(self) -> HashMap<String, String> {
        self.files
            .into_iter()
            .map(|file| (file.name, file.text))
            .collect()
    }

    pub(super) fn project_notes(&self, window: Option<u32>) -> (String, usize) {
        (self.memory.clone(), context_budget(window) / 2)
    }

    pub(super) fn model_context(
        &self,
        prompt: &str,
        window: Option<u32>,
        withheld: &[Vec<String>],
    ) -> (String, String) {
        let terms: HashSet<_> = words(prompt).take(100).collect();
        let budget = context_budget(window);
        let mut guidance = format!(
            "Automatic project memory is {}. This is the actual project setting and contents for this turn. If directly asked, report this status. Turning it off hides saved notes from the model while keeping them on disk. Manual notes, personal preferences and chat history do not determine the project's automatic memory status. Only the relevant automatic entries are included below.\n\n",
            self.learned.model_status(),
        );
        if !self.instructions.trim().is_empty() {
            guidance.push_str("Instructions:\n");
            guidance.push_str(prefix(self.instructions.trim(), budget / 2));
            guidance.push_str("\n\n");
        }

        guidance.push_str(&self.learned.context(&terms, budget / 2, withheld));

        let mut excerpts = Vec::new();
        for file in &self.files {
            let paragraphs = paragraphs(&file.text);
            let mut chunks = paragraphs
                .chunks(4)
                .enumerate()
                .map(|(index, lines)| {
                    let content = lines.join("\n");
                    let score = words(&content)
                        .filter(|word| terms.contains(word))
                        .collect::<HashSet<_>>()
                        .len();
                    (score, index, content)
                })
                .collect::<Vec<_>>();
            chunks.sort_by_key(|(score, index, _)| (std::cmp::Reverse(*score), *index));
            if let Some((score, _, content)) = chunks.into_iter().next() {
                excerpts.push((file.pinned, score, file.name.as_str(), content));
            }
        }
        excerpts.sort_by_key(|(pinned, score, _, _)| std::cmp::Reverse((*pinned, *score)));
        let mut references = Vec::new();
        let mut remaining = budget;
        for (_, _, name, content) in excerpts {
            if remaining < 192 {
                break;
            }
            let excerpt = prefix(&content, remaining.min((budget / 3).max(256)));
            remaining = remaining.saturating_sub(excerpt.len() + name.len() + 40);
            references.push(serde_json::json!({ "file": name, "excerpt": excerpt }));
        }
        let material = if references.is_empty() {
            String::new()
        } else {
            serde_json::Value::Array(references).to_string()
        };
        (guidance, material)
    }
}

fn context_budget(window: Option<u32>) -> usize {
    (window.unwrap_or(8192) as usize / 2).clamp(768, 8192)
}

pub(super) fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| word.chars().count() > 2)
        .map(str::to_lowercase)
}

fn prefix(text: &str, bytes: usize) -> &str {
    &text[..text.floor_char_boundary(bytes.min(text.len()))]
}

fn paragraphs(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for mut line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        while line.len() > 512 {
            let part = prefix(line, 512);
            parts.push(part);
            line = &line[part.len()..];
        }
        if !line.is_empty() {
            parts.push(line);
        }
    }
    parts
}

fn read_reference(path: PathBuf) -> Result<Reference, String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid reference name.")?
        .to_owned();
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    if !file
        .metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= MAX_INPUT as u64)
    {
        return Err("Choose a regular file up to 4 MiB.".into());
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take((MAX_INPUT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > MAX_INPUT {
        return Err("Reference files can be up to 4 MiB.".into());
    }
    parse_reference(name, bytes)
}

fn parse_reference(name: String, bytes: Vec<u8>) -> Result<Reference, String> {
    let size = bytes.len();
    let text = if name.to_ascii_lowercase().ends_with(".docx") {
        harness_core::docx::attachment_excerpt(&bytes)?
    } else if bytes.starts_with(b"%PDF-") {
        pdf_extract::extract_text_from_mem(&bytes)
            .map_err(|error| format!("Could not extract PDF text: {error}"))?
    } else {
        String::from_utf8(bytes)
            .map_err(|_| "Choose a UTF-8 text document or a PDF with selectable text.")?
    };
    if text.contains('\0') || text.trim().is_empty() {
        return Err("This file has no usable text.".into());
    }
    if text.len() > MAX_STORED_TEXT {
        return Err("A project reference can contain up to 64 KiB of extracted text.".into());
    }
    let id = format!(
        "{:x}",
        Sha256::digest([name.as_bytes(), b"\0", text.as_bytes()].concat())
    );
    Ok(Reference {
        id,
        name,
        text,
        pinned: false,
        bytes: size,
        added_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|duration| u64::try_from(duration.as_millis()).ok()),
    })
}

pub(super) fn edit(
    state: &AppState,
    project: &Path,
    update: impl FnOnce(&mut ProjectContext) -> Result<(), String>,
) -> Result<serde_json::Value, String> {
    let mut store = state.store.lock().expect("session state");
    if !store.projects.contains(project) {
        return Err("This project is unavailable.".into());
    }
    let previous = store.project_contexts.get(project).cloned();
    let mut context = previous.clone().unwrap_or_default();
    update(&mut context)?;
    let view = context.view(&store, project)?;
    store
        .project_contexts
        .insert(project.to_path_buf(), context);
    if let Err(error) = state.save(&store) {
        if let Some(previous) = previous {
            store
                .project_contexts
                .insert(project.to_path_buf(), previous);
        } else {
            store.project_contexts.remove(project);
        }
        return Err(error);
    }
    Ok(view)
}

#[tauri::command]
pub fn get_project_context(
    state: State<'_, AppState>,
    project: PathBuf,
) -> Result<serde_json::Value, String> {
    view(&state, &project)
}

pub(super) fn view(state: &AppState, project: &Path) -> Result<serde_json::Value, String> {
    let store = state.store.lock().expect("session state");
    if !store.projects.contains(project) {
        return Err("This project is unavailable.".into());
    }
    store
        .project_contexts
        .get(project)
        .unwrap_or(&ProjectContext::default())
        .view(&store, project)
}

#[tauri::command]
pub fn save_project_context(
    state: State<'_, AppState>,
    project: PathBuf,
    instructions: String,
    memory: String,
) -> Result<serde_json::Value, String> {
    if instructions.len() > FIELD_LIMIT || memory.len() > FIELD_LIMIT {
        return Err("Instructions and memory can contain up to 4 KiB each.".into());
    }
    edit(&state, &project, |context| {
        context.instructions = instructions;
        context.memory = memory;
        Ok(())
    })
}

#[tauri::command]
pub async fn add_project_references(
    app: AppHandle,
    state: State<'_, AppState>,
    project: PathBuf,
) -> Result<Option<serde_json::Value>, String> {
    use tauri::Manager;
    if !state
        .store
        .lock()
        .expect("session state")
        .projects
        .contains(&project)
    {
        return Err("This project is unavailable.".into());
    }
    let (send, receive) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Add project reference files")
        .pick_files(move |files| {
            let _ = send.send(files);
        });
    let Some(paths) = receive.await.map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    if paths.len() > MAX_FILES {
        return Err(format!("Select up to {MAX_FILES} files."));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let references = paths
            .into_iter()
            .map(|path| {
                let path = path.into_path().map_err(|error| error.to_string())?;
                read_reference(path.clone()).map_err(|error| format!("{}: {error}", path.display()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        install_references(&app.state::<AppState>(), &project, references).map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn install_references(
    state: &AppState,
    project: &Path,
    references: Vec<Reference>,
) -> Result<serde_json::Value, String> {
    edit(state, project, |context| {
        for mut reference in references {
            if let Some(existing) = context
                .files
                .iter_mut()
                .find(|file| file.name == reference.name)
            {
                reference.pinned = existing.pinned;
                *existing = reference;
            } else {
                context.files.push(reference);
            }
        }
        if context.files.len() > MAX_FILES {
            return Err(format!(
                "A project can include up to {MAX_FILES} reference files."
            ));
        }
        Ok(())
    })
}

#[derive(Deserialize)]
pub struct DroppedReference {
    name: String,
    base64: String,
}

#[tauri::command]
pub async fn import_project_references(
    app: AppHandle,
    project: PathBuf,
    files: Vec<DroppedReference>,
) -> Result<serde_json::Value, String> {
    use tauri::Manager;
    if files.is_empty() || files.len() > MAX_FILES {
        return Err(format!("Select one to {MAX_FILES} files."));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let references = files
            .into_iter()
            .map(|file| {
                if file.name.is_empty()
                    || file
                        .name
                        .chars()
                        .any(|c| c.is_control() || matches!(c, '/' | '\\'))
                {
                    return Err("Invalid reference name.".into());
                }
                if file.base64.len() > MAX_INPUT.div_ceil(3) * 4 {
                    return Err("Reference files can be up to 4 MiB.".into());
                }
                let bytes = STANDARD
                    .decode(file.base64)
                    .map_err(|error| error.to_string())?;
                if bytes.len() > MAX_INPUT {
                    return Err("Reference files can be up to 4 MiB.".into());
                }
                parse_reference(file.name, bytes)
            })
            .collect::<Result<Vec<_>, String>>()?;
        install_references(&app.state::<AppState>(), &project, references)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn import_project_artifact(
    app: AppHandle,
    project: PathBuf,
    source: String,
    path: String,
) -> Result<serde_json::Value, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let path = crate::library::artifact_file(&state, &source, &path)?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("Invalid artifact name.")?;
        let mut bytes = Vec::new();
        File::open(&path)
            .map_err(|error| error.to_string())?
            .take((MAX_INPUT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() > MAX_INPUT {
            return Err("Reference files can be up to 4 MiB.".into());
        }
        let reference = parse_reference(name.to_owned(), bytes)?;
        install_references(&state, &project, vec![reference])
    })
    .await
    .map_err(|error| error.to_string())?
}

fn project_source_url(url: &str) -> Result<reqwest::Url, String> {
    let source = reqwest::Url::parse(url).map_err(|_| "Enter a valid HTTPS link.")?;
    if source.scheme() != "https"
        || source.port().is_some()
        || !source.username().is_empty()
        || source.password().is_some()
    {
        return Err("Use an HTTPS share link without credentials.".into());
    }
    let parts: Vec<_> = source.path_segments().into_iter().flatten().collect();
    let google_id = |id: &str| {
        !id.is_empty()
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    };
    let target = match (source.host_str(), parts.as_slice()) {
        (Some("github.com"), [owner, repo, "blob", revision, path @ ..]) if !path.is_empty() => {
            format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/{revision}/{}",
                path.join("/")
            )
        }
        (Some("raw.githubusercontent.com"), [_, _, _, _, ..]) => {
            format!("https://raw.githubusercontent.com{}", source.path())
        }
        (Some("docs.google.com"), ["document", "d", id, ..]) if google_id(id) => {
            format!("https://docs.google.com/document/d/{id}/export?format=txt")
        }
        (Some("drive.google.com"), ["file", "d", id, ..]) if google_id(id) => {
            let mut download =
                reqwest::Url::parse("https://drive.google.com/uc?export=download").unwrap();
            let mut query = download.query_pairs_mut();
            query.append_pair("id", id);
            if let Some((_, key)) = source.query_pairs().find(|(name, _)| name == "resourcekey") {
                query.append_pair("resourcekey", &key);
            }
            drop(query);
            return Ok(download);
        }
        _ => return Err("Use a supported GitHub file, Google Docs, or Drive file link.".into()),
    };
    reqwest::Url::parse(&target).map_err(|_| "Invalid download URL.".into())
}

#[tauri::command]
pub async fn import_project_source(
    state: State<'_, AppState>,
    project: PathBuf,
    url: String,
    name: String,
) -> Result<serde_json::Value, String> {
    if name.trim().is_empty()
        || name.len() > 200
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\'))
    {
        return Err("Enter a valid reference filename.".into());
    }
    let url = project_source_url(&url)?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            let trusted = url.host_str().is_some_and(|host| {
                matches!(
                    host,
                    "raw.githubusercontent.com"
                        | "docs.google.com"
                        | "drive.google.com"
                        | "drive.usercontent.google.com"
                ) || host.ends_with(".googleusercontent.com")
            });
            if attempt.previous().len() >= 5
                || url.scheme() != "https"
                || url.port().is_some()
                || !trusted
            {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|error| error.to_string())?;
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|_| "Unable to download this reference.")?;
    let html = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/html"));
    if !response.status().is_success() || html {
        return Err(
            "The file could not be downloaded. Check that the link allows public downloads.".into(),
        );
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "The download was interrupted.")?
    {
        if chunk.len() > MAX_INPUT - bytes.len() {
            return Err("Reference files can be up to 4 MiB.".into());
        }
        bytes.extend(chunk);
    }
    let reference = tauri::async_runtime::spawn_blocking(move || parse_reference(name, bytes))
        .await
        .map_err(|error| error.to_string())??;
    install_references(&state, &project, vec![reference])
}

#[tauri::command]
pub fn pin_project_reference(
    state: State<'_, AppState>,
    project: PathBuf,
    id: String,
    pinned: bool,
) -> Result<serde_json::Value, String> {
    edit(&state, &project, |context| {
        let reference = context
            .files
            .iter_mut()
            .find(|file| file.id == id)
            .ok_or("Reference file not found.")?;
        reference.pinned = pinned;
        Ok(())
    })
}

#[tauri::command]
pub async fn change_project_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    project: PathBuf,
    remove: Option<PathBuf>,
) -> Result<Option<serde_json::Value>, String> {
    if let Some(path) = remove {
        return edit(&state, &project, |ctx| {
            ctx.folders.retain(|p| p != &path);
            Ok(())
        })
        .map(Some);
    }
    let (send, receive) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Add folder to project")
        .pick_folder(move |picked| {
            let _ = send.send(picked);
        });
    let Some(path) = receive.await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let path = path
        .into_path()
        .map_err(|e| e.to_string())?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !path.is_dir() || path == project {
        return Err("Choose another project folder.".into());
    }
    edit(&state, &project, |ctx| {
        if !ctx.folders.contains(&path) {
            ctx.folders.push(path);
        }
        Ok(())
    })
    .map(Some)
}

#[tauri::command]
pub fn remove_project_reference(
    state: State<'_, AppState>,
    project: PathBuf,
    id: String,
) -> Result<serde_json::Value, String> {
    edit(&state, &project, |context| {
        context.files.retain(|file| file.id != id);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_supported_public_file_links() {
        assert_eq!(
            project_source_url("https://github.com/example/project/blob/main/doc%20name.md")
                .unwrap()
                .as_str(),
            "https://raw.githubusercontent.com/example/project/main/doc%20name.md"
        );
        assert_eq!(
            project_source_url("https://docs.google.com/document/d/Ab-12/edit")
                .unwrap()
                .as_str(),
            "https://docs.google.com/document/d/Ab-12/export?format=txt"
        );
        assert!(
            project_source_url("https://drive.google.com/file/d/Ab_12/view?resourcekey=test")
                .unwrap()
                .query_pairs()
                .any(|(key, value)| key == "resourcekey" && value == "test")
        );
        assert!(
            project_source_url("https://github.com.example.net/example/project/blob/main/doc.md")
                .is_err()
        );
        assert!(project_source_url("https://drive.google.com/drive/folders/Ab_12").is_err());
    }

    #[test]
    fn importing_a_new_version_preserves_the_reference_pin() {
        let directory = tempfile::tempdir().unwrap();
        let storage = directory.path().join("sessions.json");
        let project = directory.path().join("workspace");
        let state = AppState::load(storage.clone()).unwrap();
        state.store.lock().unwrap().projects.insert(project.clone());
        let initial = parse_reference("brief.txt".into(), b"First draft".to_vec()).unwrap();
        let updated = parse_reference("brief.txt".into(), b"Second draft".to_vec()).unwrap();
        install_references(&state, &project, vec![initial]).unwrap();
        edit(&state, &project, |context| {
            context.files[0].pinned = true;
            Ok(())
        })
        .unwrap();
        install_references(&state, &project, vec![updated]).unwrap();
        let state = AppState::load(storage).unwrap();
        let store = state.store.lock().unwrap();
        let files = &store.project_contexts[&project].files;
        assert_eq!(files.len(), 1);
        assert!(files[0].pinned);
        assert_eq!(files[0].text, "Second draft");
    }

    #[test]
    fn context_prefers_query_matches_and_survives_reload() {
        let directory = tempfile::tempdir().unwrap();
        let storage = directory.path().join("sessions.json");
        let project = directory.path().join("workspace");
        let state = AppState::load(storage.clone()).unwrap();
        state.store.lock().unwrap().projects.insert(project.clone());
        edit(&state, &project, |context| {
            context.instructions = "Use metric units.".into();
            context.memory = "Ship to Warsaw.".into();
            context.files.push(Reference {
                pinned: false,
                bytes: 0,
                added_at: None,
                id: "ref".into(),
                name: "notes.txt".into(),
                text: format!("{}\nКод заявки RX-6317", "unrelated\n".repeat(90)),
            });
            Ok(())
        })
        .unwrap();
        let reloaded = AppState::load(storage).unwrap();
        let store = reloaded.store.lock().unwrap();
        let (guidance, references) =
            store.project_contexts[&project].model_context("Какой код заявки?", Some(4096), &[]);
        assert!(guidance.contains("metric units") && !guidance.contains("Warsaw"));
        assert_eq!(store.project_contexts[&project].project_notes(Some(4096)), ("Ship to Warsaw.".into(), 1024));
        assert!(references.contains("notes.txt") && references.contains("RX-6317"));
        assert!(edit(&state, &project.join("different"), |_| Ok(())).is_err());
    }
}
