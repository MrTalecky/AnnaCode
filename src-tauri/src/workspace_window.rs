use std::{path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};
use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, ipc::Channel};

use crate::AppState;

const LABEL: &str = "workspace-dock";

#[derive(Clone, Deserialize, Serialize)]
struct DockDraft {
    original: String,
    text: String,
    source: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DockSession {
    session_id: String,
    project: PathBuf,
    workspace: PathBuf,
    title: String,
    panes: Vec<String>,
    review: String,
    file: String,
    archived: bool,
    draft: Option<DockDraft>,
}

struct Link {
    session: DockSession,
    closed: Channel<()>,
}

#[derive(Default)]
pub(super) struct DockWindow(Mutex<Option<Link>>);

#[tauri::command]
pub(super) async fn detach_workspace(
    window: WebviewWindow,
    mut session: DockSession,
    closed: Channel<()>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Open the workspace from the main window.".into());
    }
    let app = window.app_handle();
    let state = app.state::<AppState>();
    {
        let store = state.store.lock().expect("sessions");
        let entry = store
            .sessions
            .get(&session.session_id)
            .ok_or("Code session is unavailable.")?;
        if entry.workspace.as_ref() != Some(&session.project)
            || entry.working_path() != Some(session.workspace.as_path())
            || store.deleted.contains(&session.session_id)
        {
            return Err("The session project or worktree changed.".into());
        }
        session.archived = entry.archived;
    }
    if session.title.len() > 2048
        || session.file.len() > 4096
        || session.review.len() > 128
        || session.panes.len() > 3
        || session
            .panes
            .iter()
            .any(|pane| !matches!(pane.as_str(), "files" | "git" | "terminal"))
    {
        return Err("Invalid workspace layout.".into());
    }
    if session
        .draft
        .as_ref()
        .is_some_and(|draft| draft.original.len() > 256 * 1024 || draft.text.len() > 256 * 1024)
    {
        return Err(
            "The file draft exceeds 256 KiB. Shorten it before moving the workspace.".into(),
        );
    }
    let dock = app.state::<DockWindow>();
    {
        let mut link = dock.0.lock().expect("workspace window");
        if link.is_some() {
            return Err("A workspace is already detached.".into());
        }
        *link = Some(Link {
            session: session.clone(),
            closed,
        });
    }
    let created = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .initialization_script("window.__annacodeDetachedWorkspace = true;")
        .title(format!("Workspace · {}", session.title))
        .inner_size(870.0, 690.0)
        .min_inner_size(470.0, 360.0)
        .build();
    let child = match created {
        Ok(child) => child,
        Err(error) => {
            dock.0.lock().expect("workspace window").take();
            return Err(error.to_string());
        }
    };
    let handle = app.clone();
    child.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed)
            && let Some(link) = handle
                .state::<DockWindow>()
                .0
                .lock()
                .expect("workspace window")
                .take()
        {
            let _ = link.closed.send(());
        }
    });
    let _ = child.set_focus();
    Ok(())
}

#[tauri::command]
pub(super) fn detached_workspace(
    window: WebviewWindow,
    dock: tauri::State<'_, DockWindow>,
) -> Result<DockSession, String> {
    if window.label() != LABEL {
        return Err("This window has no detached workspace.".into());
    }
    dock.0
        .lock()
        .expect("workspace window")
        .as_ref()
        .map(|link| link.session.clone())
        .ok_or_else(|| "The detached workspace has closed.".into())
}

#[tauri::command]
pub(super) fn dock_workspace(window: WebviewWindow) -> Result<(), String> {
    if window.label() != LABEL && window.label() != "main" {
        return Err("This window has no detached workspace.".into());
    }
    let app = window.app_handle();
    if let Some(child) = app.get_webview_window(LABEL) {
        child.close().map_err(|error| error.to_string())?;
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.set_focus();
    }
    Ok(())
}

pub(super) fn close_with_main(app: &tauri::AppHandle) {
    if let Some(child) = app.get_webview_window(LABEL) {
        let _ = child.destroy();
    }
}
