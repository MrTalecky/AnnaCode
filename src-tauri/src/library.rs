use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use calamine::Reader;
use harness_core::{Workspace, documents::Document};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;

use crate::{AppState, SessionStore, valid_task_id};

#[tauri::command]
pub fn copy_text(app: AppHandle, text: String, html: Option<String>) -> Result<(), String> {
    let clipboard = app.clipboard();
    if let Some(html) = html {
        clipboard.write_html(html, Some(text)).map_err(|error| error.to_string())
    } else {
        clipboard.write_text(text).map_err(|error| error.to_string())
    }
}

#[tauri::command]
pub async fn export_conversation(
    app: AppHandle,
    title: String,
    markdown: String,
) -> Result<bool, String> {
    export_text(app, title, "md", "Markdown", markdown).await
}

#[tauri::command]
pub async fn export_visual(
    app: AppHandle,
    title: String,
    format: String,
    content: String,
) -> Result<bool, String> {
    let (extension, label) = match format.as_str() {
        "svg" => ("svg", "SVG image"),
        "html" => ("html", "HTML visual"),
        _ => return Err("Select SVG or HTML.".into()),
    };
    if content.len() > 512 * 1024 {
        return Err("The visual is too large to export.".into());
    }
    export_text(app, title, extension, label, content).await
}

fn safe_stem(title: &str) -> String {
    let name: String = title
        .chars()
        .take(80)
        .map(|character| {
            if character.is_alphanumeric() || matches!(character, ' ' | '-' | '_') {
                character
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim().trim_matches('-');
    if name.is_empty() {
        "visual".into()
    } else {
        name.into()
    }
}

async fn export_text(
    app: AppHandle,
    title: String,
    extension: &str,
    label: &str,
    content: String,
) -> Result<bool, String> {
    let name = safe_stem(&title);
    let (send, receive) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_file_name(format!("{name}.{extension}"))
        .add_filter(label, &[extension])
        .save_file(move |path| {
            let _ = send.send(path);
        });
    let Some(path) = receive.await.map_err(|error| error.to_string())? else {
        return Ok(false);
    };
    let path = path.into_path().map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let parent = path.parent().ok_or("Choose a folder for the export.")?;
        let mut file =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
        file.write_all(content.as_bytes())
            .map_err(|error| error.to_string())?;
        file.persist(path).map_err(|error| error.to_string())?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|error| error.to_string())??;
    Ok(true)
}

#[tauri::command]
pub fn copy_visual_image(
    app: AppHandle,
    width: u32,
    height: u32,
    rgba: String,
) -> Result<(), String> {
    if width == 0 || height == 0 || width > 2048 || height > 4096 || rgba.len() > 24 * 1024 * 1024 {
        return Err("The visual is too large to copy.".into());
    }
    let bytes = STANDARD
        .decode(rgba)
        .map_err(|_| "The visual image could not be decoded.")?;
    if bytes.len() != width as usize * height as usize * 4 {
        return Err("The visual image dimensions are invalid.".into());
    }
    app.clipboard()
        .write_image(&tauri::image::Image::new_owned(bytes, width, height))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn save_visual_artifact(
    state: State<'_, AppState>,
    session_id: String,
    title: String,
    content: String,
) -> Result<Artifact, String> {
    let project = state
        .store
        .lock()
        .expect("session state")
        .sessions
        .get(&session_id)
        .ok_or("This chat is unavailable.")?
        .working_path()
        .map(Path::to_path_buf);
    let (workspace, label) = match project {
        Some(project) => {
            let workspace = registered_artifact_workspace(&state, &project)?;
            (workspace, project.display().to_string())
        }
        None => (
            chat_artifact_workspace(&state, &session_id, true)?
                .ok_or("Chat output storage is unavailable.")?,
            format!("{CHAT_OUTPUT}{session_id}"),
        ),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let title: String = title.chars().take(48).collect();
        let name = format!("{}-{nonce}.html", safe_stem(&title));
        workspace.save_visual_html(&name, &content)?;
        Ok(Artifact {
            project: label,
            path: name,
            catalog: None,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn load_image_thumbnail(url: String) -> Result<String, String> {
    let (mime, bytes) = harness_core::load_commons_thumbnail(&url).await?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

#[tauri::command]
pub fn open_message_link(url: String) -> Result<(), String> {
    let url = reqwest::Url::parse(&url).map_err(|_| "The link address is invalid.")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("The link must be an HTTP(S) address without embedded credentials.".into());
    }
    tauri_plugin_opener::open_url(url.as_str(), None::<&str>).map_err(|error| error.to_string())
}

#[derive(Serialize)]
pub struct Artifact {
    project: String,
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    catalog: Option<ArtifactCatalogItem>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum ArtifactOrigin {
    Project,
    Worktree,
    Chat,
}

#[derive(Serialize)]
struct ArtifactCatalogItem {
    origin: ArtifactOrigin,
    base_project: Option<String>,
    modified_at: Option<u64>,
}

struct ArtifactRoot {
    key: String,
    path: PathBuf,
    origin: ArtifactOrigin,
    base_project: Option<String>,
}

impl ArtifactRoot {
    fn open(&self) -> Result<Option<Workspace>, String> {
        match self.origin {
            ArtifactOrigin::Chat => open_chat_artifact_directory(&self.path, false),
            _ => open_project_directory(&self.path).map(Some),
        }
    }
}

#[derive(Default, Serialize)]
pub struct ArtifactLibrary {
    files: Vec<Artifact>,
    errors: Vec<String>,
}

const CHAT_OUTPUT: &str = "chat:";

pub(super) fn save_browser_screenshot(state: &AppState, id: &str, data: &str) -> Result<String, String> {
    if data.len() > 2 * 1024 * 1024 {
        return Err("Browser screenshot is too large.".into());
    }
    let bytes = STANDARD.decode(data).map_err(|error| error.to_string())?;
    let Some(header) = bytes.get(..24) else { return Err("Invalid browser screenshot.".into()); };
    if &header[..16] != b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR" {
        return Err("Invalid browser screenshot.".into());
    }
    let width = u32::from_be_bytes(header[16..20].try_into().expect("PNG width"));
    let height = u32::from_be_bytes(header[20..24].try_into().expect("PNG height"));
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 8_000_000 {
        return Err("Browser screenshot dimensions are invalid.".into());
    }
    let store = state.store.lock().expect("session state");
    if !store.sessions.get(id).is_some_and(|session| !session.archived) {
        return Err("The browser session is unavailable.".into());
    }
    let workspace = chat_artifact_workspace(state, id, true)?
        .ok_or("Chat output storage is unavailable.")?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).map_err(|error| error.to_string())?.as_nanos();
    let name = format!("preview-browser-{nonce}.png");
    workspace.write_preview_screenshot(&name, &bytes)?;
    Ok(name)
}

fn chat_artifact_root(state: &AppState, id: &str) -> Option<PathBuf> {
    valid_task_id(id)
        .then(|| {
            state
                .path
                .parent()
                .map(|directory| directory.join("outputs").join(id))
        })
        .flatten()
}

pub(super) fn chat_artifact_workspace(
    state: &AppState,
    id: &str,
    create: bool,
) -> Result<Option<Workspace>, String> {
    let path = chat_artifact_root(state, id).ok_or("Invalid chat output location.")?;
    open_chat_artifact_directory(&path, create)
}

fn open_chat_artifact_directory(path: &Path, create: bool) -> Result<Option<Workspace>, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound && !create => return Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let outputs = path.parent().ok_or("Missing chat output directory.")?;
            fs::create_dir_all(outputs).map_err(|error| error.to_string())?;
            if !fs::symlink_metadata(outputs)
                .map_err(|error| error.to_string())?
                .is_dir()
            {
                return Err("Chat output storage must be a local directory.".into());
            }
            fs::create_dir_all(path).map_err(|error| error.to_string())?;
        }
        Err(error) => return Err(error.to_string()),
    }
    open_project_directory(path).map(Some)
}

pub(super) fn clear_chat_artifacts(state: &AppState, id: &str) -> Result<(), String> {
    if !valid_task_id(id) {
        return Ok(());
    }
    let Some(workspace) = chat_artifact_workspace(state, id, false)? else {
        return Ok(());
    };
    fs::remove_dir_all(workspace.path()).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_artifacts(
    state: State<'_, AppState>,
    project: Option<PathBuf>,
) -> Result<ArtifactLibrary, String> {
    let roots = artifact_roots(&state, project.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || ArtifactLibrary::read(roots))
        .await
        .map_err(|error| error.to_string())
}

fn artifact_roots(state: &AppState, selected: Option<&Path>) -> Result<Vec<ArtifactRoot>, String> {
    let store = state.store.lock().expect("session state");
    if selected.is_some_and(|path| !store.projects.contains(path)) {
        return Err("This project is unavailable.".into());
    }
    let mut roots = BTreeMap::new();
    for path in store
        .projects
        .iter()
        .filter(|path| selected.is_none_or(|project| project == *path))
    {
        let key = path.display().to_string();
        roots.insert(
            key.clone(),
            ArtifactRoot {
                base_project: Some(key.clone()),
                key,
                path: path.clone(),
                origin: ArtifactOrigin::Project,
            },
        );
    }
    for (id, session) in &store.sessions {
        if let (Some(worktree), Some(project)) = (&session.worktree, &session.workspace)
            && selected.is_none_or(|selected| selected == project)
        {
            let key = worktree.display().to_string();
            roots.entry(key.clone()).or_insert_with(|| ArtifactRoot {
                key,
                path: worktree.clone(),
                origin: ArtifactOrigin::Worktree,
                base_project: Some(project.display().to_string()),
            });
        }
        if selected.is_none()
            && let Some(path) = chat_artifact_root(state, id)
        {
            let key = format!("{CHAT_OUTPUT}{id}");
            roots.insert(
                key.clone(),
                ArtifactRoot {
                    key,
                    path,
                    origin: ArtifactOrigin::Chat,
                    base_project: None,
                },
            );
        }
    }
    Ok(roots.into_values().collect())
}

impl ArtifactLibrary {
    fn read(roots: Vec<ArtifactRoot>) -> Self {
        let mut library = Self::default();
        for root in roots {
            let result = root.open().and_then(|workspace| {
                workspace
                    .map(|workspace| {
                        let artifacts = workspace.artifacts()?;
                        Ok((workspace, artifacts))
                    })
                    .transpose()
            });
            match result {
                Ok(Some((workspace, paths))) => {
                    library.files.extend(paths.into_iter().map(|path| {
                        let modified_at = workspace
                            .artifact_file(&path)
                            .ok()
                            .and_then(|file| file.metadata().ok()?.modified().ok())
                            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                            .and_then(|time| u64::try_from(time.as_millis()).ok());
                        Artifact {
                            project: root.key.clone(),
                            path: path.display().to_string(),
                            catalog: Some(ArtifactCatalogItem {
                                origin: root.origin,
                                base_project: root.base_project.clone(),
                                modified_at,
                            }),
                        }
                    }))
                }
                Ok(None) => {}
                Err(error) => library.errors.push(format!("{}: {error}", root.key)),
            }
        }
        library
    }
}

#[tauri::command]
pub async fn reveal_artifact(
    state: State<'_, AppState>,
    project: String,
    path: String,
) -> Result<(), String> {
    let file = artifact_file(&state, &project, &path)?;
    tauri_plugin_opener::reveal_item_in_dir(file).map_err(|error| error.to_string())
}

pub(super) fn registered_workspace(state: &AppState, project: &Path) -> Result<Workspace, String> {
    if !state
        .store
        .lock()
        .expect("session state")
        .projects
        .contains(project)
    {
        return Err("This project is unavailable.".into());
    }
    open_project_directory(project)
}

pub(super) fn open_project_directory(project: &Path) -> Result<Workspace, String> {
    let workspace = Workspace::open(project)?;
    if workspace.path() != project {
        return Err("The project folder moved. Reopen it from Projects.".into());
    }
    Ok(workspace)
}

fn registered_artifact_workspace(state: &AppState, project: &Path) -> Result<Workspace, String> {
    let store = state.store.lock().expect("session state");
    artifact_workspace(&store, project)
}

fn artifact_workspace(store: &SessionStore, project: &Path) -> Result<Workspace, String> {
    if !store.projects.contains(project)
        && !store
            .sessions
            .values()
            .any(|session| session.worktree.as_deref() == Some(project))
    {
        return Err("The artifact workspace is unavailable.".into());
    }
    open_project_directory(project)
}

pub(super) fn artifact_file(state: &AppState, project: &str, path: &str) -> Result<PathBuf, String> {
    let store = state.store.lock().expect("session state");
    artifact_file_in_store(state, &store, project, path)
}

fn artifact_file_in_store(
    state: &AppState,
    store: &SessionStore,
    project: &str,
    path: &str,
) -> Result<PathBuf, String> {
    let workspace = if let Some(id) = project.strip_prefix(CHAT_OUTPUT) {
        if !store.sessions.contains_key(id) {
            return Err("This chat is unavailable.".into());
        }
        chat_artifact_workspace(state, id, false)?.ok_or("This chat has no saved output.")?
    } else {
        artifact_workspace(store, Path::new(project))?
    };
    workspace.artifact_file(Path::new(path))
}

fn artifact_is_archived(store: &SessionStore, project: &str) -> bool {
    if let Some(id) = project.strip_prefix(CHAT_OUTPUT) {
        return store
            .sessions
            .get(id)
            .is_some_and(|session| session.archived);
    }
    store
        .sessions
        .values()
        .any(|session| session.archived && session.worktree.as_deref() == Some(Path::new(project)))
}

#[tauri::command]
pub fn reveal_project(state: State<'_, AppState>, project: PathBuf) -> Result<(), String> {
    let workspace = registered_artifact_workspace(&state, &project)?;
    tauri_plugin_opener::open_path(workspace.path(), None::<&str>)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn open_artifact(
    state: State<'_, AppState>,
    project: String,
    path: String,
) -> Result<(), String> {
    let file = artifact_file(&state, &project, &path)?;
    if !matches!(
        extension(&file).as_str(),
        "md" | "txt"
            | "json"
            | "csv"
            | "xlsx"
            | "xls"
            | "ods"
            | "pdf"
            | "doc"
            | "docx"
            | "ppt"
            | "pptx"
            | "odp"
            | "html"
            | "htm"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "svg"
            | "mp3"
            | "wav"
            | "m4a"
            | "mp4"
            | "webm"
            | "mov"
    ) {
        return Err("Use Show in Folder to access this file type.".into());
    }
    tauri_plugin_opener::open_path(file, None::<&str>).map_err(|error| error.to_string())
}

fn office_editor(extension: &str, editor: &str) -> Option<&'static str> {
    match (extension, editor) {
        ("xlsx", "numbers") => Some("com.apple.iWork.Numbers"),
        ("xlsx", "excel") => Some("com.microsoft.Excel"),
        ("pptx", "keynote") => Some("com.apple.iWork.Keynote"),
        ("pptx", "powerpoint") => Some("com.microsoft.Powerpoint"),
        ("docx", "pages") => Some("com.apple.iWork.Pages"),
        ("docx", "word") => Some("com.microsoft.Word"),
        _ => None,
    }
}

#[tauri::command]
pub fn open_artifact_in_editor(
    state: State<'_, AppState>,
    project: String,
    path: String,
    editor: String,
    expected_revision: String,
) -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Err("Opening in a named Office editor is available on macOS.".into());
    }
    let file = artifact_file(&state, &project, &path)?;
    let bundle = office_editor(&extension(&file), &editor)
        .ok_or("That editor does not support this file type.")?;
    office_file_revision(&file).and_then(|revision| {
        if revision != expected_revision {
            return Err("The file changed after it was previewed. Refresh the preview before opening it.".into());
        }
        let status = std::process::Command::new("/usr/bin/open")
            .args(["-b", bundle])
            .arg(&file)
            .output()
            .map_err(|error| error.to_string())?;
        if !status.status.success() {
            return Err("macOS could not open this file in the selected editor. Check that the editor is installed and can access the file.".into());
        }
        Ok(revision)
    })
}

fn office_file_revision(file: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut source = File::open(file).map_err(|error| format!("Cannot read this file: {error}"))?;
    let mut hash = Sha256::new();
    io::copy(&mut source, &mut hash).map_err(|error| format!("Cannot verify this file version: {error}"))?;
    Ok(format!("{:x}", hash.finalize()))
}

#[cfg(test)]
mod editor_handoff_tests {
    use super::*;

    #[test]
    fn editor_handoff_checks_format_and_fingerprints_actual_bytes() {
        assert_eq!(office_editor("xlsx", "numbers"), Some("com.apple.iWork.Numbers"));
        assert_eq!(office_editor("pptx", "excel"), None);
        let fixture = tempfile::NamedTempFile::new().unwrap();
        fs::write(fixture.path(), b"first revision").unwrap();
        let initial = office_file_revision(fixture.path()).unwrap();
        fs::write(fixture.path(), b"next revision").unwrap();
        let updated = office_file_revision(fixture.path()).unwrap();
        assert_eq!(initial.len(), 64);
        assert_ne!(initial, updated);
    }
}

#[tauri::command]
pub async fn export_artifact(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    path: String,
) -> Result<bool, String> {
    let source = artifact_file(&state, &project, &path)?;
    if extension(&source) == "docs" {
        let document = tauri::async_runtime::spawn_blocking(move || Document::read(&source))
            .await
            .map_err(|error| error.to_string())??;
        return export_text(
            app,
            document.title.clone(),
            "md",
            "Markdown",
            document.markdown(),
        )
        .await;
    }
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("artifact");
    let (send, receive) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_file_name(name)
        .save_file(move |path| {
            let _ = send.send(path);
        });
    let Some(destination) = receive.await.map_err(|error| error.to_string())? else {
        return Ok(false);
    };
    let destination = destination.into_path().map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        if source == destination {
            return Ok(true);
        }
        let parent = destination
            .parent()
            .ok_or("Choose a folder for the export.")?;
        let mut temp =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
        let mut original = File::open(source).map_err(|error| error.to_string())?;
        io::copy(&mut original, &mut temp).map_err(|error| error.to_string())?;
        temp.persist(destination)
            .map_err(|error| error.to_string())?;
        Ok(true)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Preview {
    Text {
        content: String,
        format: String,
    },
    InteractiveApp { content: String },
    Table {
        sheets: Vec<Sheet>,
        truncated: bool,
    },
    Document {
        paragraphs: Vec<Paragraph>,
    },
    EditableDocument {
        document: Document,
        read_only: bool,
    },
    Pdf {
        data: String,
        text: String,
    },
    Media {
        media_type: &'static str,
        data: String,
    },
    Unavailable {
        message: &'static str,
    },
}

#[derive(Serialize)]
pub struct Sheet {
    name: String,
    rows: Vec<Vec<String>>,
}

#[derive(Default, Serialize)]
pub struct Paragraph {
    text: String,
    heading: u8,
}

const ROWS: usize = 200;
const COLUMNS: usize = 36;
const SHEETS: usize = 12;

#[derive(Serialize)]
pub struct ArtifactPreview {
    #[serde(flatten)]
    preview: Preview,
    #[serde(skip_serializing_if = "Option::is_none")]
    revision: Option<String>,
}

#[tauri::command]
pub async fn preview_artifact(
    state: State<'_, AppState>,
    project: String,
    path: String,
) -> Result<ArtifactPreview, String> {
    let (file, read_only) = {
        let store = state.store.lock().expect("session state");
        (
            artifact_file_in_store(&state, &store, &project, &path)?,
            artifact_is_archived(&store, &project),
        )
    };
    tauri::async_runtime::spawn_blocking(move || {
        let office = matches!(extension(&file).as_str(), "xlsx" | "pptx" | "docx")
            && fs::metadata(&file).is_ok_and(|metadata| metadata.len() <= 8 * 1024 * 1024);
        let revision = office.then(|| office_file_revision(&file)).transpose()?;
        let preview = preview(&file, read_only)?;
        if let Some(expected) = &revision
            && office_file_revision(&file)? != *expected
        {
            return Err("The file changed during preview. Refresh to see the current version.".into());
        }
        let revision = if matches!(preview, Preview::Unavailable { .. }) { None } else { revision };
        Ok(ArtifactPreview { preview, revision })
    })
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn save_document(
    app: AppHandle,
    project: String,
    path: String,
    document: Document,
) -> Result<Document, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.lock().expect("session state");
        if artifact_is_archived(&store, &project) {
            return Err("Restore the archived session to edit this document.".into());
        }
        let file = artifact_file_in_store(&state, &store, &project, &path)?;
        document.save_edit(&file)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn preview(file: &Path, read_only: bool) -> Result<Preview, String> {
    let ext = extension(file);
    if ext == "docs" {
        return Document::read(file).map(|document| Preview::EditableDocument {
            document,
            read_only,
        });
    }
    let media = match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "mp3" => Some("audio/mpeg"),
        "wav" => Some("audio/wav"),
        "m4a" => Some("audio/mp4"),
        "mp4" | "m4v" => Some("video/mp4"),
        "webm" => Some("video/webm"),
        "mov" => Some("video/quicktime"),
        _ => None,
    };
    let interactive = file.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(".webapp.html"));
    let limit = if interactive {
        harness_core::MAX_WEB_ARTIFACT_BYTES as u64
    } else if media.is_some() {
        12 * 1024 * 1024
    } else if matches!(ext.as_str(), "xlsx" | "docx" | "pptx" | "pdf") {
        8 * 1024 * 1024
    } else if matches!(ext.as_str(), "md" | "txt" | "json" | "html" | "htm" | "csv") {
        512 * 1024
    } else {
        return Ok(Preview::Unavailable {
            message: "Use the original file in your desktop app.",
        });
    };
    let file = File::open(file).map_err(|error| error.to_string())?;
    if file.metadata().map_err(|error| error.to_string())?.len() > limit {
        return Ok(Preview::Unavailable {
            message: "This file is too large for inline preview.",
        });
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > limit {
        return Ok(Preview::Unavailable {
            message: "This file is too large for inline preview.",
        });
    }
    if let Some(media_type) = media {
        return Ok(Preview::Media {
            media_type,
            data: STANDARD.encode(bytes),
        });
    }
    match ext.as_str() {
        "html" if interactive => Ok(Preview::InteractiveApp {
            content: String::from_utf8(bytes).map_err(|_| "This preview requires UTF-8 text.")?,
        }),
        "xlsx" => spreadsheet(bytes),
        "pptx" => {
            let paragraphs = harness_core::presentation_text(&bytes)?.into_iter().flat_map(|slide| {
                slide.into_iter().enumerate().map(|(index, text)| Paragraph { text, heading: u8::from(index == 0) })
            }).collect();
            Ok(Preview::Document { paragraphs })
        }
        "docx" => word_document(&bytes),
        "pdf" => {
            let pages = pdf_extract::extract_text_from_mem_by_pages(&bytes).unwrap_or_default();
            let text = pages.iter()
                .flat_map(|page| page.split("\n\n"))
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .take(1200)
                .map(|text| text.chars().take(4000).collect::<String>())
                .collect::<Vec<_>>().join("\n\n");
            Ok(Preview::Pdf { data: STANDARD.encode(bytes), text })
        }
        "csv" => csv_preview(&bytes),
        _ => Ok(Preview::Text {
            content: String::from_utf8(bytes).map_err(|_| "This preview requires UTF-8 text.")?,
            format: ext,
        }),
    }
}

fn word_document(bytes: &[u8]) -> Result<Preview, String> {
    use quick_xml::{Reader, escape::resolve_predefined_entity, events::Event};

    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
    let document = archive
        .by_name("word/document.xml")
        .map_err(|error| error.to_string())?;
    const XML_LIMIT: u64 = 2 * 1024 * 1024;
    if document.size() > XML_LIMIT {
        return Ok(Preview::Unavailable {
            message: "This document is too large for inline preview.",
        });
    }
    let mut xml = String::new();
    document
        .take(XML_LIMIT + 1)
        .read_to_string(&mut xml)
        .map_err(|error| error.to_string())?;
    if xml.len() as u64 > XML_LIMIT {
        return Ok(Preview::Unavailable {
            message: "This document is too large for inline preview.",
        });
    }
    let mut reader = Reader::from_str(&xml);
    let mut paragraphs = Vec::new();
    let mut paragraph = Paragraph::default();
    let mut reading_text = false;
    loop {
        match reader.read_event().map_err(|error| error.to_string())? {
            Event::Start(tag) if tag.local_name().as_ref() == "t" => reading_text = true,
            Event::End(tag) if tag.local_name().as_ref() == "t" => reading_text = false,
            Event::Text(text) if reading_text => paragraph.text.push_str(&text.xml10_content()),
            Event::GeneralRef(reference) if reading_text => {
                if let Some(character) = reference
                    .resolve_char_ref()
                    .map_err(|error| error.to_string())?
                {
                    paragraph.text.push(character);
                } else if let Some(entity) = resolve_predefined_entity(&reference.xml10_content()) {
                    paragraph.text.push_str(entity);
                }
            }
            Event::Empty(tag) | Event::Start(tag) if tag.local_name().as_ref() == "pStyle" => {
                let style = tag
                    .attributes()
                    .flatten()
                    .find(|attribute| attribute.key.local_name().as_ref() == "val");
                if let Some(style) = style {
                    let style = style.value.to_ascii_lowercase();
                    paragraph.heading = if style == "title" {
                        1
                    } else {
                        style
                            .strip_prefix("heading")
                            .and_then(|level| level.parse::<u8>().ok())
                            .unwrap_or(0)
                            .min(6)
                    };
                }
            }
            Event::Empty(tag) if tag.local_name().as_ref() == "tab" => paragraph.text.push(' '),
            Event::Empty(tag) if tag.local_name().as_ref() == "br" => paragraph.text.push('\n'),
            Event::End(tag) if tag.local_name().as_ref() == "p" => {
                let completed = std::mem::take(&mut paragraph);
                if !completed.text.trim().is_empty() {
                    paragraphs.push(completed);
                }
                if paragraphs.len() == 1200 {
                    break;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if paragraphs.is_empty() {
        Ok(Preview::Unavailable {
            message: "There is no selectable text. Open the original document.",
        })
    } else {
        Ok(Preview::Document { paragraphs })
    }
}

fn cell(value: &str) -> String {
    value.chars().take(500).collect()
}

fn spreadsheet(bytes: Vec<u8>) -> Result<Preview, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(&bytes)).map_err(|error| error.to_string())?;
    if archive.len() > 1024 {
        return Ok(Preview::Unavailable {
            message: "This workbook is too large for inline preview.",
        });
    }
    let mut unpacked = 0u64;
    for index in 0..archive.len() {
        let file = archive
            .by_index_raw(index)
            .map_err(|error| error.to_string())?;
        unpacked = unpacked.saturating_add(file.size());
        if unpacked > 32 * 1024 * 1024 {
            return Ok(Preview::Unavailable {
                message: "This workbook is too large for inline preview.",
            });
        }
    }
    drop(archive);
    let mut book = calamine::Xlsx::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
    let names = book.sheet_names();
    let mut truncated = names.len() > SHEETS;
    let sheets = names
        .into_iter()
        .take(SHEETS)
        .map(|name| {
            let mut reader = book
                .worksheet_cells_reader(&name)
                .map_err(|error| error.to_string())?;
            let mut rows = Vec::<Vec<String>>::new();
            let mut text_bytes = 0;
            for index in 0..=ROWS * COLUMNS * 4 {
                let Some(entry) = reader.next_cell().map_err(|error| error.to_string())? else {
                    break;
                };
                let (row, column) = entry.get_position();
                let (row, column) = (row as usize, column as usize);
                if row >= ROWS || text_bytes >= 96 * 1024 || index == ROWS * COLUMNS * 4 {
                    truncated = true;
                    break;
                }
                if column >= COLUMNS {
                    truncated = true;
                    continue;
                }
                if rows.len() <= row {
                    rows.resize_with(row + 1, Vec::new);
                }
                if rows[row].len() <= column {
                    rows[row].resize_with(column + 1, String::new);
                }
                let value = cell(&calamine::Data::from(entry.get_value().clone()).to_string());
                text_bytes += value.len();
                rows[row][column] = value;
            }
            Ok(Sheet { name, rows })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Preview::Table { sheets, truncated })
}

fn csv_preview(bytes: &[u8]) -> Result<Preview, String> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(bytes);
    let mut rows = Vec::new();
    let mut truncated = false;
    for record in reader.records() {
        if rows.len() == ROWS {
            truncated = true;
            break;
        }
        let record = record.map_err(|error| error.to_string())?;
        truncated |= record.len() > COLUMNS;
        rows.push(record.iter().take(COLUMNS).map(cell).collect());
    }
    Ok(Preview::Table {
        sheets: vec![Sheet {
            name: "CSV".into(),
            rows,
        }],
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_reopens_the_exact_worktree_artifact_after_reload() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let project = root.join("project");
        let worktree = root.join("worktree");
        let other = root.join("other");
        for path in [&project, &worktree, &other] {
            fs::create_dir(path).unwrap();
        }
        let state_path = root.join("sessions.json");
        let state = AppState::load(state_path.clone()).unwrap();
        let code_id = "a".repeat(32);
        let chat_id = "b".repeat(32);
        {
            let mut store = state.store.lock().unwrap();
            store.projects.extend([project.clone(), other.clone()]);
            store.sessions.insert(
                code_id,
                crate::Session {
                    workspace: Some(project.clone()),
                    worktree: Some(worktree.clone()),
                    archived: true,
                    ..Default::default()
                },
            );
            store
                .sessions
                .insert(chat_id.clone(), crate::Session::default());
            state.save(&store).unwrap();
        }
        let write_doc = |workspace: Workspace, title: &str| {
            let dir = workspace
                .harness_directory(&["artifacts"], true)
                .unwrap()
                .unwrap();
            let document = Document::outline(title.into(), vec!["Evidence".into()]).unwrap();
            fs::write(
                dir.join("report.docs"),
                serde_json::to_vec(&document).unwrap(),
            )
            .unwrap();
        };
        write_doc(Workspace::open(&project).unwrap(), "Base project");
        write_doc(Workspace::open(&worktree).unwrap(), "Worktree document");
        write_doc(Workspace::open(&other).unwrap(), "Other project");
        write_doc(
            chat_artifact_workspace(&state, &chat_id, true)
                .unwrap()
                .unwrap(),
            "Chat document",
        );

        let state = AppState::load(state_path).unwrap();
        let global = ArtifactLibrary::read(artifact_roots(&state, None).unwrap());
        assert!(global.errors.is_empty(), "{:?}", global.errors);
        assert_eq!(global.files.len(), 4);
        let scoped = ArtifactLibrary::read(artifact_roots(&state, Some(&project)).unwrap());
        assert_eq!(scoped.files.len(), 2);
        let file = scoped
            .files
            .iter()
            .find(|file| Path::new(&file.project) == worktree)
            .unwrap();
        let catalog = file.catalog.as_ref().unwrap();
        assert!(matches!(catalog.origin, ArtifactOrigin::Worktree));
        assert_eq!(catalog.base_project.as_deref(), project.to_str());
        assert!(catalog.modified_at.is_some());
        let path = artifact_file(&state, &file.project, &file.path).unwrap();
        let store = state.store.lock().unwrap();
        let read_only = artifact_is_archived(&store, &file.project);
        let Preview::EditableDocument {
            document,
            read_only,
        } = preview(&path, read_only).unwrap()
        else {
            panic!("expected an editable document preview");
        };
        assert_eq!(document.title, "Worktree document");
        assert!(read_only);
        assert!(!artifact_is_archived(&store, project.to_str().unwrap()));
        drop(store);
        assert!(artifact_roots(&state, Some(&root)).is_err());
    }

    #[test]
    fn workbook_preview_preserves_cells_and_caps_sparse_sheets() {
        let root_relationships = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="root" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
        let workbook = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Expenses" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
        let relationships = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
        let cells = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="A1:XFD1048576"/><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Supplier</t></is></c><c r="C1"><v>630.1</v></c></row><row r="1048576"><c r="XFD1048576"><v>123456</v></c></row></sheetData></worksheet>"#;
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, xml) in [
            ("_rels/.rels", root_relationships),
            ("xl/workbook.xml", workbook),
            ("xl/_rels/workbook.xml.rels", relationships),
            ("xl/worksheets/sheet1.xml", cells),
        ] {
            archive
                .start_file(path, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(xml.as_bytes()).unwrap();
        }
        let bytes = archive.finish().unwrap().into_inner();
        let Preview::Table { sheets, truncated } = spreadsheet(bytes).unwrap() else {
            panic!("expected workbook preview");
        };
        assert_eq!(sheets[0].name, "Expenses");
        assert_eq!(sheets[0].rows, [vec!["Supplier", "", "630.1"]]);
        assert!(truncated);
    }

    #[test]
    fn csv_preserves_quoted_fields() {
        let Preview::Table { sheets, truncated } =
            csv_preview(b"Name,Note\nTea,\"one,two\"\n").unwrap()
        else {
            panic!("expected table");
        };
        assert_eq!(sheets[0].rows[1], ["Tea", "one,two"]);
        assert!(!truncated);
    }

    #[test]
    fn word_preview_preserves_headings_and_text_entities() {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        archive.write_all(br#"<w:document xmlns:w="urn:test"><w:body>
            <w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Field notes</w:t></w:r></w:p>
            <w:p><w:r><w:t>One &amp; two &#33;</w:t></w:r><w:r><w:br/><w:t>&lt;sample&gt;</w:t></w:r></w:p>
            </w:body></w:document>"#).unwrap();
        let bytes = archive.finish().unwrap().into_inner();
        let Preview::Document { paragraphs } = word_document(&bytes).unwrap() else {
            panic!("Expected a document")
        };
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(
            (&*paragraphs[0].text, paragraphs[0].heading),
            ("Field notes", 2)
        );
        assert_eq!(
            (&*paragraphs[1].text, paragraphs[1].heading),
            ("One & two !\n<sample>", 0)
        );
    }
}
