use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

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
struct ReferenceView<'a> {
    id: &'a str,
    name: &'a str,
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

    pub(super) fn model_context(&self, prompt: &str, window: Option<u32>, withheld: &[Vec<String>]) -> (String, String) {
        let terms: HashSet<_> = words(prompt).take(100).collect();
        let budget = (window.unwrap_or(8192) as usize / 2).clamp(768, 8192);
        let mut guidance = format!(
            "Automatic project memory is {}. This is the actual project setting and contents for this turn. If directly asked, report this status. Turning it off hides saved notes from the model while keeping them on disk. Manual notes, personal preferences and chat history do not determine the project's automatic memory status. Only the relevant automatic entries are included below.\n\n",
            self.learned.model_status(),
        );
        for (label, text) in [
            ("Instructions", &self.instructions),
            ("Memory", &self.memory),
        ] {
            if !text.trim().is_empty() {
                guidance.push_str(label);
                guidance.push_str(":\n");
                guidance.push_str(prefix(text.trim(), budget / 2));
                guidance.push_str("\n\n");
            }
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
                excerpts.push((score, file.name.as_str(), content));
            }
        }
        excerpts.sort_by_key(|(score, _, _)| std::cmp::Reverse(*score));
        let mut references = Vec::new();
        let mut remaining = budget;
        for (_, name, content) in excerpts {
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
    let text = if bytes.starts_with(b"%PDF-") {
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
    Ok(Reference { id, name, text })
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
        edit(&app.state::<AppState>(), &project, |context| {
            for reference in references {
                if let Some(existing) = context
                    .files
                    .iter_mut()
                    .find(|file| file.name == reference.name)
                {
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
        .map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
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
        assert!(guidance.contains("metric units") && guidance.contains("Warsaw"));
        assert!(references.contains("notes.txt") && references.contains("RX-6317"));
        assert!(edit(&state, &project.join("different"), |_| Ok(())).is_err());
    }
}
