use std::{
    collections::VecDeque,
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use harness_core::{Attachment, AttachmentContent, Message};
use serde::Deserialize;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

use crate::{AppState, valid_task_id};

const COUNT: usize = 4;
pub(super) const MAX_BINARY: usize = 4 * 1024 * 1024;
const MAX_TEXT: usize = 128 * 1024;
const PROJECT_RESULTS: usize = 12;
const PROJECT_SCAN_LIMIT: usize = 20_000;

pub(super) fn directory(state: &AppState, session: &str) -> Result<PathBuf, String> {
    if !valid_task_id(session) {
        return Err("Invalid conversation ID.".into());
    }
    Ok(state
        .path
        .parent()
        .ok_or("Missing app data directory.")?
        .join("attachments")
        .join(session))
}

#[tauri::command]
pub(super) async fn pick_attachments(
    app: tauri::AppHandle,
    session_id: String,
    remaining: usize,
    documents: bool,
) -> Result<Vec<Attachment>, String> {
    if !(1..=COUNT).contains(&remaining) {
        return Err("You can attach up to four files per message.".into());
    }
    let root = directory(&app.state::<AppState>(), &session_id)?;
    let (send, receive) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Attach files")
        .pick_files(move |files| {
            let _ = send.send(files.unwrap_or_default());
        });
    let paths = receive.await.map_err(|error| error.to_string())?;
    if paths.len() > remaining {
        return Err(format!("Select at most {remaining} more file(s)."));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.lock().expect("session state");
        if store.deleted.contains(&session_id) {
            return Err("This conversation has been deleted.".into());
        }

        let paths = paths
            .into_iter()
            .map(|path| path.into_path().map_err(|error| error.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        save(&root, &paths, documents)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(super) async fn list_project_attachments(
    app: tauri::AppHandle,
    session_id: String,
    project: PathBuf,
    query: String,
    exact_name: Option<bool>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let workspace = {
            let store = state.store.lock().expect("session state");
            project_workspace(&store, &session_id, &project)?.to_path_buf()
        };
        search_project(&workspace, &query, exact_name.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(super) async fn attach_project_file(
    app: tauri::AppHandle,
    session_id: String,
    project: PathBuf,
    path: PathBuf,
    documents: bool,
) -> Result<Attachment, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let root = directory(&state, &session_id)?;
        let store = state.store.lock().expect("session state");
        let workspace = project_workspace(&store, &session_id, &project)?;
        let source = project_file(workspace, &path)?;
        let name = path
            .to_str()
            .ok_or("Invalid project file name.")?
            .to_owned();
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        stage_path(&root, name, &source, documents).map(keep)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn project_workspace<'a>(
    store: &'a crate::SessionStore,
    session_id: &str,
    expected: &Path,
) -> Result<&'a Path, String> {
    store
        .sessions
        .get(session_id)
        .filter(|session| session.workspace.as_deref() == Some(expected) && !store.deleted.contains(session_id))
        .and_then(crate::Session::working_path)
        .ok_or_else(|| "The project changed. Choose a file from the current project.".into())
}

fn visible_project_entry(name: &str, directory: bool) -> bool {
    !name.starts_with('.')
        && !name.chars().any(char::is_control)
        && !(directory && matches!(name, "node_modules" | "target" | "__pycache__"))
}

fn search_project(root: &Path, query: &str, exact_name: bool) -> Result<Vec<String>, String> {
    if !root.is_dir() || !root.canonicalize().is_ok_and(|path| path == root) {
        return Err("The project folder is unavailable.".into());
    }
    let query = query.to_lowercase();
    let mut pending = VecDeque::from([PathBuf::new()]);
    let mut paths = Vec::new();
    let mut visited = 0;
    'scan: while let Some(folder) = pending.pop_front() {
        let Ok(entries) = fs::read_dir(root.join(&folder)) else {
            continue;
        };
        for entry in entries {
            if visited >= PROJECT_SCAN_LIMIT {
                break 'scan;
            }
            visited += 1;
            let Ok(entry) = entry else { continue };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let exact_file = exact_name && kind.is_file() && name.to_lowercase() == query
                && !name.eq_ignore_ascii_case(".git") && !name.chars().any(char::is_control);
            if !exact_file && !visible_project_entry(&name, kind.is_dir()) {
                continue;
            }
            let relative = folder.join(&name);
            if kind.is_dir() {
                pending.push_back(relative);
            } else if kind.is_file() && (!exact_name || exact_file) {
                let Some(path) = relative.to_str() else {
                    continue;
                };
                let leaf = name.to_lowercase();
                let full = path.to_lowercase();
                let rank = if query.is_empty() || leaf == query || full == query {
                    0
                } else if leaf.starts_with(&query) || full.starts_with(&query) {
                    1
                } else if full.contains(&query) {
                    2
                } else {
                    continue;
                };
                paths.push((rank, folder.components().count(), full, path.to_owned()));
            }
        }
    }
    paths.sort_unstable();
    Ok(paths
        .into_iter()
        .take(PROJECT_RESULTS)
        .map(|(_, _, _, path)| path)
        .collect())
}

fn project_file(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let count = path.components().count();
    if count == 0 || !path.components().enumerate().all(|(index, part)| {
        matches!(part, Component::Normal(name) if name.to_str().is_some_and(|name| visible_project_entry(name, index + 1 < count)))
    }) {
        return Err("Choose a regular file inside the current project.".into());
    }
    let source = root.join(path);
    if !source.canonicalize().is_ok_and(|path| path == source) {
        return Err("This project file moved or is unavailable.".into());
    }
    Ok(source)
}

#[derive(Deserialize)]
pub(super) struct DroppedFile {
    name: String,
    base64: String,
}

#[tauri::command]
pub(super) async fn store_dropped_attachments(
    app: tauri::AppHandle,
    session_id: String,
    remaining: usize,
    documents: bool,
    files: Vec<DroppedFile>,
) -> Result<Vec<Attachment>, String> {
    if !(1..=COUNT).contains(&remaining) || files.len() > remaining {
        return Err("You can attach up to four files per message.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let root = directory(&state, &session_id)?;
        let store = state.store.lock().expect("session state");
        if store.deleted.contains(&session_id) {
            return Err("This conversation has been deleted.".into());
        }
        save_dropped(&root, files, documents)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn save_dropped(
    root: &Path,
    files: Vec<DroppedFile>,
    documents: bool,
) -> Result<Vec<Attachment>, String> {
    fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let staged = files
        .into_iter()
        .map(|file| {
            let name = attachment_name(Path::new(&file.name));
            if file.base64.len() > MAX_BINARY.div_ceil(3) * 4 {
                return Err(format!("{name}: Attachments can be up to 4 MiB each."));
            }
            let bytes = STANDARD
                .decode(file.base64)
                .map_err(|error| format!("{name}: {error}"))?;
            stage_checked(root, name, &bytes, documents)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(staged.into_iter().map(keep).collect())
}

fn attachment_name(path: &Path) -> String {
    let name: String = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(200)
        .collect();
    if name.is_empty() {
        "Attachment".into()
    } else {
        name
    }
}

fn save(root: &Path, paths: &[PathBuf], documents: bool) -> Result<Vec<Attachment>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let mut staged = Vec::new();
    for path in paths {
        staged.push(stage_path(root, attachment_name(path), path, documents)?);
    }
    Ok(staged.into_iter().map(keep).collect())
}

fn stage_path(
    root: &Path,
    name: String,
    path: &Path,
    documents: bool,
) -> Result<(tempfile::TempDir, Attachment), String> {
    let data = read_file(path).map_err(|error| format!("{name}: {error}"))?;
    stage_checked(root, name, &data, documents)
}

fn stage_checked(
    root: &Path,
    name: String,
    data: &[u8],
    documents: bool,
) -> Result<(tempfile::TempDir, Attachment), String> {
    if data.len() > MAX_BINARY {
        return Err(format!("{name}: Attachments can be up to 4 MiB each."));
    }
    if is_word(&name) {
        harness_core::docx::attachment_excerpt(data).map_err(|error| format!("{name}: {error}"))?;
    } else if classify_attachment(&name, data)
        .map_err(|error| format!("{name}: {error}"))?
        .0
        == Some("application/pdf")
        && !documents
    {
        return Err("PDF attachments require a model endpoint with PDF input. Try a supported cloud model or attach the document as text.".into());
    }
    stage(root, name, data)
}

pub(super) fn save_preview_capture(root: &Path, data: &[u8]) -> Result<Attachment, String> {
    if data.len() > MAX_BINARY || classify(data)?.0 != Some("image/png") {
        return Err("The preview screenshot must be a PNG of at most 4 MiB.".into());
    }
    fs::create_dir_all(root).map_err(|error| error.to_string())?;
    stage(root, "preview-selection.png".into(), data).map(keep)
}

fn stage(
    root: &Path,
    name: String,
    data: &[u8],
) -> Result<(tempfile::TempDir, Attachment), String> {
    let folder = tempfile::Builder::new()
        .prefix("file-")
        .rand_bytes(16)
        .tempdir_in(root)
        .map_err(|error| error.to_string())?;
    let id = folder
        .path()
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid attachment storage path.")?
        .to_owned();
    fs::write(folder.path().join("name"), &name).map_err(|error| error.to_string())?;
    fs::write(folder.path().join("payload"), data).map_err(|error| error.to_string())?;
    Ok((
        folder,
        Attachment {
            id,
            name,
            content: None,
        },
    ))
}

fn keep((folder, file): (tempfile::TempDir, Attachment)) -> Attachment {
    let _ = folder.keep();
    file
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    if !path.metadata().is_ok_and(|meta| meta.is_file()) {
        return Err("Select a regular file.".into());
    }
    let mut file = File::open(path)
        .map_err(|error| error.to_string())?
        .take((MAX_BINARY + 1) as u64);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > MAX_BINARY {
        return Err("Attachments can be up to 4 MiB each.".into());
    }
    Ok(bytes)
}

fn classify_attachment<'a>(name: &str, bytes: &'a [u8]) -> Result<(Option<&'static str>, &'a str), String> {
    if Path::new(name).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("bin")) {
        return Ok((Some("application/octet-stream"), ""));
    }
    classify(bytes)
}

fn classify(bytes: &[u8]) -> Result<(Option<&'static str>, &str), String> {
    let media = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else if bytes.starts_with(b"%PDF-") {
        "application/pdf"
    } else {
        let Some(text) = std::str::from_utf8(bytes)
            .ok()
            .filter(|text| !text.contains('\0'))
        else {
            return Ok((Some("application/octet-stream"), ""));
        };
        if bytes.len() > MAX_TEXT {
            return Err("Text attachments can be up to 128 KiB each.".into());
        }
        return Ok((None, text));
    };
    Ok((Some(media), ""))
}

fn is_word(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("docx"))
}

pub(super) fn load(root: &Path, id: &str) -> Result<Attachment, String> {
    let valid = id.strip_prefix("file-").is_some_and(|suffix| {
        suffix.len() == 16 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    });
    if !valid {
        return Err("Invalid attachment ID.".into());
    }
    let folder = root.join(id);
    let name = fs::read_to_string(folder.join("name")).map_err(|_| "Attachment is unavailable.")?;
    let data = read_file(&folder.join("payload"))?;
    let content = if is_word(&name) {
        let excerpt = harness_core::docx::attachment_excerpt(&data)?;
        AttachmentContent::Word {
            bytes: data.into(),
            excerpt,
        }
    } else {
        let (media, text) = classify_attachment(&name, &data)?;
        match media {
            Some(media_type) => AttachmentContent::Binary {
                media_type,
                base64: STANDARD.encode(data).into(),
            },
            None => AttachmentContent::Text(text.to_owned()),
        }
    };
    Ok(Attachment {
        id: id.into(),
        name,
        content: Some(content),
    })
}

#[tauri::command]
pub(super) async fn preview_attachment(
    app: tauri::AppHandle,
    session_id: String,
    id: String,
) -> Result<serde_json::Value, String> {
    let root = directory(&app.state::<AppState>(), &session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let content = load(&root, &id)?.content.ok_or("Missing attachment contents")?;
        Ok(match content {
            AttachmentContent::Binary { media_type, base64 } => serde_json::json!({"type":media_type,"data":base64.as_ref()}),
            AttachmentContent::Text(text) | AttachmentContent::Word { excerpt: text, .. } =>
                serde_json::json!({"type":"text/plain","data":text.chars().take(250).collect::<String>()}),
        })
    }).await.map_err(|e| e.to_string())?
}

pub(super) fn load_turn(
    root: &Path,
    ids: &[String],
    documents: bool,
) -> Result<Vec<Attachment>, String> {
    if ids.len() > COUNT
        || ids
            .iter()
            .enumerate()
            .any(|(index, id)| ids[..index].contains(id))
    {
        return Err("Select up to four distinct files per message.".into());
    }
    let files = ids
        .iter()
        .map(|id| load(root, id))
        .collect::<Result<Vec<_>, _>>()?;
    if !documents
        && files.iter().any(|file| {
            matches!(
                file.content,
                Some(AttachmentContent::Binary {
                    media_type: "application/pdf",
                    ..
                })
            )
        })
    {
        return Err("Select a model endpoint that accepts PDF input or remove the PDF.".into());
    }
    Ok(files)
}

pub(super) fn hydrate(root: &Path, history: &mut [Message]) {
    for message in history {
        if let Message::UserWithFiles { files, .. } = message {
            for file in files {
                if let Ok(loaded) = load(root, &file.id) {
                    file.content = loaded.content;
                }
            }
        }
    }
}

pub(super) fn copy_for_branch(
    state: &AppState,
    source: &str,
    branch: &str,
    history: &[harness_core::Message],
) -> Result<(), String> {
    let ids = history.iter().filter_map(|message| match message {
        harness_core::Message::UserWithFiles { files, .. } => Some(files.iter().map(|file| file.id.as_str())),
        _ => None,
    }).flatten().collect::<std::collections::BTreeSet<_>>();
    if ids.is_empty() { return Ok(()); }
    let source = directory(state, source)?;
    let target = directory(state, branch)?;
    let parent = target.parent().ok_or("Missing branch attachment directory.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let staging = tempfile::tempdir_in(parent).map_err(|error| error.to_string())?;
    for id in ids {
        load(&source, id)?;
        let folder = staging.path().join(id);
        fs::create_dir(&folder).map_err(|error| error.to_string())?;
        for file in ["name", "payload"] {
            fs::copy(source.join(id).join(file), folder.join(file)).map_err(|error| error.to_string())?;
        }
    }
    fs::rename(staging.path(), target).map_err(|error| error.to_string())
}

pub(super) fn clear(state: &AppState, session: &str) -> Result<(), String> {
    if !valid_task_id(session) {
        return Ok(());
    }
    match fs::remove_dir_all(directory(state, session)?) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_file_picker_ranks_names_and_paths_inside_the_selected_folder() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        for folder in ["src", "docs", "node_modules", ".git"] {
            fs::create_dir(root.join(folder)).unwrap();
        }
        for file in [
            "Данные.md",
            "docs/Данные old.md",
            "src/main.rs",
            "node_modules/Данные.md",
            ".git/config",
            ".env",
        ] {
            fs::write(root.join(file), "content").unwrap();
        }
        assert_eq!(
            search_project(&root, "данные", false).unwrap(),
            ["Данные.md", "docs/Данные old.md"]
        );
        assert_eq!(search_project(&root, ".env", true).unwrap(), [".env"]);
        assert_eq!(search_project(&root, "данные.md", true).unwrap(), ["Данные.md"]);
        assert_eq!(search_project(&root, "src/main", false).unwrap(), ["src/main.rs"]);
        assert_eq!(
            project_file(&root, Path::new("Данные.md")).unwrap(),
            root.join("Данные.md")
        );
        for invalid in [
            Path::new("../outside"),
            Path::new(".git/config"),
            &root.join("Данные.md"),
        ] {
            assert!(project_file(&root, invalid).is_err());
        }
        #[cfg(unix)]
        {
            let outside = tempfile::NamedTempFile::new().unwrap();
            std::os::unix::fs::symlink(&outside, root.join("external.md")).unwrap();
            assert!(search_project(&root, "external", false).unwrap().is_empty());
            assert!(project_file(&root, Path::new("external.md")).is_err());
        }

        let staged = tempfile::tempdir().unwrap();
        let file = stage_path(
            staged.path(),
            "src/main.rs".into(),
            &root.join("src/main.rs"),
            false,
        )
        .map(keep)
        .unwrap();
        assert_eq!(
            load_turn(staged.path(), &[file.id], false).unwrap()[0].name,
            "src/main.rs"
        );

        let mut store = crate::SessionStore::default();
        store.sessions.insert(
            "chat".into(),
            crate::Session {
                workspace: Some(root.clone()),
                ..Default::default()
            },
        );
        assert_eq!(project_workspace(&store, "chat", &root).unwrap(), root);
        assert!(project_workspace(&store, "chat", &root.join("src")).is_err());
        store.deleted.insert("chat".into());
        assert!(project_workspace(&store, "chat", &root).is_err());
    }

    #[test]
    fn dropped_files_share_validation_and_store_a_batch_atomically() {
        fn dropped(name: &str, data: &[u8]) -> DroppedFile {
            DroppedFile {
                name: name.into(),
                base64: STANDARD.encode(data),
            }
        }

        let root = tempfile::tempdir().unwrap();
        let files = vec![
            dropped("notes.txt", b"fixture"),
            dropped("invalid.docx", b"invalid\0file"),
        ];
        assert!(save_dropped(root.path(), files, false).is_err());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);

        let files = vec![
            dropped("notes.txt", "текст".as_bytes()),
            dropped("diagram.png", b"\x89PNG\r\n\x1a\nfixture"),
            dropped("packet.bin", &[0, 255, 12]),
        ];
        let saved = save_dropped(root.path(), files, false).unwrap();
        let ids = saved.iter().map(|file| file.id.clone()).collect::<Vec<_>>();
        let loaded = load_turn(root.path(), &ids, false).unwrap();
        assert_eq!(loaded[0].name, "notes.txt");
        assert!(
            matches!(&loaded[0].content, Some(AttachmentContent::Text(text)) if text == "текст")
        );
        assert!(matches!(
            &loaded[1].content,
            Some(AttachmentContent::Binary {
                media_type: "image/png",
                ..
            })
        ));
        assert!(matches!(
            &loaded[2].content,
            Some(AttachmentContent::Binary { media_type: "application/octet-stream", base64 })
                if STANDARD.decode(base64.as_bytes()).unwrap() == [0, 255, 12]
        ));
        assert!(
            save_dropped(root.path(), vec![dropped("report.pdf", b"%PDF-1.6")], false).is_err()
        );
        assert!(
            save_dropped(
                root.path(),
                vec![dropped("large.png", &vec![0; MAX_BINARY + 1])],
                false
            )
            .is_err()
        );
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 3);
    }

    #[test]
    fn keeps_an_immutable_attachment_copy_scoped_to_its_conversation() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("first");
        let source = temp.path().join("данные.md");
        fs::write(&source, "первый текст").unwrap();
        let files = save(&root, std::slice::from_ref(&source), false).unwrap();
        fs::write(source, "новое содержимое").unwrap();
        let ids = [files[0].id.clone()];
        let files = load_turn(&root, &ids, false).unwrap();
        assert_eq!(files[0].name, "данные.md");
        assert!(
            matches!(&files[0].content, Some(AttachmentContent::Text(text)) if text == "первый текст")
        );
        let saved = serde_json::to_string(&Message::UserWithFiles {
            text: String::new(),
            files,
        })
        .unwrap();
        assert!(!saved.contains("первый текст"));
        let mut history: Vec<Message> = vec![serde_json::from_str(&saved).unwrap()];
        hydrate(&root, &mut history);
        assert!(
            matches!(&history[0], Message::UserWithFiles { files, .. } if files[0].content.is_some())
        );
        assert!(load_turn(&temp.path().join("other"), &ids, false).is_err());
        assert!(load_turn(&root, &["../escape".into()], false).is_err());
    }

    #[test]
    fn preview_capture_uses_the_regular_image_attachment_path() {
        let temp = tempfile::tempdir().unwrap();
        let data = b"\x89PNG\r\n\x1a\nfixture";
        let file = save_preview_capture(temp.path(), data).unwrap();
        assert_eq!(file.name, "preview-selection.png");
        let files = load_turn(temp.path(), &[file.id], false).unwrap();
        assert!(matches!(
            &files[0].content,
            Some(AttachmentContent::Binary { media_type: "image/png", base64 })
                if STANDARD.decode(base64.as_ref()).unwrap() == data
        ));
        assert!(save_preview_capture(temp.path(), b"plain text").is_err());
    }

    #[test]
    fn rejects_pdf_for_text_only_endpoints_and_recognizes_supported_binary_formats() {
        let temp = tempfile::tempdir().unwrap();
        let pdf = temp.path().join("document.pdf");
        fs::write(&pdf, b"%PDF-1.6\n").unwrap();
        let root = temp.path().join("files");
        assert!(save(&root, std::slice::from_ref(&pdf), false).is_err());
        let files = save(&root, &[pdf], true).unwrap();
        let ids = [files[0].id.clone()];
        assert!(load_turn(&root, &ids, false).is_err());
        assert!(matches!(
            load_turn(&root, &ids, true).unwrap()[0].content,
            Some(AttachmentContent::Binary {
                media_type: "application/pdf",
                ..
            })
        ));
        assert_eq!(classify(b"\x89PNG\r\n\x1a\n").unwrap().0, Some("image/png"));
        assert_eq!(classify(&[0xFF, 0xFE]).unwrap().0, Some("application/octet-stream"));
    }
}

#[derive(serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum ProjectNode {
    Folder { entries: Vec<(String, bool)> },
    File { text: String, working_path: PathBuf },
}

#[tauri::command]
pub(super) async fn browse_project(app: tauri::AppHandle, session_id: String, project: PathBuf, path: PathBuf) -> Result<ProjectNode, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let root = project_workspace(&state.store.lock().expect("sessions"), &session_id, &project)?.to_owned();
        let source = if path.as_os_str().is_empty() { root.clone() } else { project_file(&root, &path)? };
        if source.is_dir() {
            let mut entries = Vec::new();
            for item in fs::read_dir(source).map_err(|e| e.to_string())? {
                let item = item.map_err(|e| e.to_string())?;
                let ty = item.file_type().map_err(|e| e.to_string())?;
                let Some(name) = item.file_name().to_str().map(str::to_owned) else { continue };
                if (ty.is_file() || ty.is_dir()) && visible_project_entry(&name, ty.is_dir()) {
                    entries.push((name, ty.is_dir()));
                }
            }
            entries.sort_by(|a,b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            Ok(ProjectNode::Folder { entries })
        } else {
            if !source.is_file() { return Err("Choose a regular project file.".into()); }
            let mut bytes = Vec::new();
            File::open(source).map_err(|e| e.to_string())?.take(256 * 1024 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            if bytes.len() > 256 * 1024 || bytes.contains(&0) { return Err("Preview supports text files up to 256 KiB.".into()); }
            Ok(ProjectNode::File { text: String::from_utf8(bytes).map_err(|_| "This file is not UTF-8 text.")?, working_path: root })
        }
    }).await.map_err(|e| e.to_string())?
}

pub(super) fn project_preview_bytes(root: &Path, path: &Path) -> Result<Vec<u8>, String> {
    let source = project_file(root, path)?;
    if !source.is_file() { return Err("Choose a regular file inside the current project.".into()); }
    let extension = source.extension().and_then(|value| value.to_str()).unwrap_or("").to_ascii_lowercase();
    let limit = match extension.as_str() {
        "pdf" => 24 * 1024 * 1024,
        "html" | "htm" => 1024 * 1024,
        "css" => 256 * 1024,
        "png" | "jpeg" | "jpg" | "gif" | "webp" | "avif" | "svg" => 2 * 1024 * 1024,
        _ => return Err("This file type is unavailable in the local preview.".into()),
    };
    let mut bytes = Vec::new();
    File::open(source).map_err(|error| error.to_string())?.take((limit + 1) as u64)
        .read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() > limit { return Err("This file exceeds the local preview size limit.".into()); }
    if extension == "pdf" && !bytes.starts_with(b"%PDF-") {
        return Err("This file does not have a PDF header.".into());
    }
    Ok(bytes)
}

#[tauri::command]
pub(super) async fn read_project_preview(app: tauri::AppHandle, session_id: String, project: PathBuf, working_path: PathBuf, path: PathBuf) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = {
            let state = app.state::<AppState>();
            let store = state.store.lock().expect("sessions");
            let root = project_workspace(&store, &session_id, &project)?;
            if root != working_path { return Err("The session worktree changed. Reopen the preview.".into()); }
            root.to_owned()
        };
        project_preview_bytes(&root, &path).map(tauri::ipc::Response::new)
    }).await.map_err(|error| error.to_string())?
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ProjectEditor {
    VsCode,
    Cursor,
    Zed,
    TextEdit,
}

pub(super) fn external_editor_file(store: &crate::SessionStore, session_id: &str, project: &Path, working_path: &Path, path: &Path) -> Result<PathBuf, String> {
    let root = project_workspace(store, session_id, project)?;
    if root != working_path {
        return Err("The session worktree changed. Reopen the file from the current worktree.".into());
    }
    let file = project_file(root, path)?;
    if !file.is_file() { return Err("Choose a regular file inside the current project.".into()); }
    Ok(file)
}

#[tauri::command]
pub(super) async fn open_project_in_editor(app: tauri::AppHandle, session_id: String, project: PathBuf, working_path: PathBuf, path: PathBuf, editor: ProjectEditor) -> Result<(), String> {
    let file = {
        let state = app.state::<AppState>();
        let store = state.store.lock().expect("sessions");
        external_editor_file(&store, &session_id, &project, &working_path, &path)?
    };
    #[cfg(target_os = "macos")]
    {
        let (bundle, name) = match editor {
            ProjectEditor::VsCode => ("com.microsoft.VSCode", "Visual Studio Code"),
            ProjectEditor::Cursor => ("com.todesktop.230313mzl4w4u92", "Cursor"),
            ProjectEditor::Zed => ("dev.zed.Zed", "Zed"),
            ProjectEditor::TextEdit => ("com.apple.TextEdit", "TextEdit"),
        };
        let status = tokio::process::Command::new("/usr/bin/open")
            .args(["-b", bundle, "--"])
            .arg(file)
            .status().await.map_err(|error| error.to_string())?;
        if !status.success() {
            return Err(format!("Could not open the file in {name}. Check that the editor is installed."));
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = editor;
        tauri_plugin_opener::open_path(file, None::<&str>).map_err(|error| error.to_string())
    }
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum ProjectSave {
    Saved,
    Conflict { current: Option<String> },
}

#[tauri::command]
pub(super) fn save_project_document(state: tauri::State<'_, AppState>, session_id: String, project: PathBuf, working_path: PathBuf, path: PathBuf, original: String, text: String) -> Result<ProjectSave, String> {
    let store = state.store.lock().expect("sessions");
    save_session_file(&store, &session_id, &project, &working_path, &path, &original, &text)
}

pub(super) fn save_session_file(store: &crate::SessionStore, session_id: &str, project: &Path, working_path: &Path, path: &Path, original: &str, text: &str) -> Result<ProjectSave, String> {
    let root = project_workspace(store, session_id, project)?;
    if root != working_path { return Err("The session worktree changed. Reopen the file to edit the current worktree.".into()); }
    store.sessions[session_id].ensure_unarchived()?;
    save_document(root, path, original, text)
}

fn save_document(root: &Path, path: &Path, original: &str, text: &str) -> Result<ProjectSave, String> {
    use std::io::Write;
    const LIMIT: usize = 256 * 1024;
    if text.len() > LIMIT || original.len() > LIMIT || text.contains('\0') || original.contains('\0') {
        return Err("Editing supports UTF-8 text files up to 256 KiB.".into());
    }
    let file = project_file(root, path)?;
    let metadata = fs::metadata(&file).map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.permissions().readonly() {
        return Err("File is not writable.".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(file.parent().ok_or("Missing folder")?).map_err(|error| error.to_string())?;
    temp.as_file().set_permissions(metadata.permissions()).map_err(|error| error.to_string())?;
    temp.write_all(text.as_bytes()).map_err(|error| error.to_string())?;
    let mut current = Vec::new();
    File::open(project_file(root, path)?).map_err(|error| error.to_string())?
        .take((LIMIT + 1) as u64).read_to_end(&mut current).map_err(|error| error.to_string())?;
    if current != original.as_bytes() {
        let current = if current.len() <= LIMIT && !current.contains(&0) { String::from_utf8(current).ok() } else { None };
        return Ok(ProjectSave::Conflict { current });
    }
    temp.persist(file).map_err(|error| error.to_string())?;
    Ok(ProjectSave::Saved)
}

#[cfg(test)]
mod document_tests {
    use super::*;
    #[test]
    fn save_reopens_in_worktree_and_preserves_external_edits() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let name = Path::new("report.md");
        let file = root.join(name);
        fs::write(&file, "# Original").unwrap();
        assert_eq!(save_document(&root, name, "# Original", "# Edited").unwrap(), ProjectSave::Saved);
        assert_eq!(fs::read_to_string(&file).unwrap(), "# Edited");
        fs::write(&file, "# External").unwrap();
        assert_eq!(save_document(&root, name, "# Edited", "# Retry").unwrap(),
            ProjectSave::Conflict { current: Some("# External".into()) });
        assert_eq!(fs::read_to_string(file).unwrap(), "# External");
    }
}
