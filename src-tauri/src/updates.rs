use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, State, WebviewWindow, ipc::Channel};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

use crate::AppState;

#[derive(Default)]
pub(crate) struct InstallState(Mutex<bool>);

#[derive(Serialize)]
pub(crate) struct UpdateStatus {
    current: String,
    available: Option<String>,
    installed: bool,
}

#[derive(Serialize)]
pub(crate) struct DownloadProgress {
    downloaded: u64,
    total: Option<u64>,
}

fn require_main_window(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Open Updates in the main AnnaCode window.".into());
    }
    Ok(())
}

async fn check(app: &AppHandle) -> Result<Option<Update>, String> {
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?;
    updater.check().await.map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn check_app_update(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, InstallState>,
) -> Result<UpdateStatus, String> {
    require_main_window(&window)?;
    let installed = *state.0.lock().await;
    let available = if installed {
        None
    } else {
        check(&app).await?.map(|update| update.version)
    };
    Ok(UpdateStatus {
        current: app.package_info().version.to_string(),
        available,
        installed,
    })
}

#[tauri::command]
pub(crate) async fn install_app_update(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, InstallState>,
    version: String,
    progress: Channel<DownloadProgress>,
) -> Result<(), String> {
    require_main_window(&window)?;
    let mut installed = state
        .0
        .try_lock()
        .map_err(|_| "An update is already in progress.")?;
    if *installed {
        return Ok(());
    }

    let mut update = check(&app)
        .await?
        .filter(|update| update.version == version)
        .ok_or("The available version changed. Check for updates again.")?;
    update.timeout = Some(Duration::from_secs(300));
    let mut downloaded = 0;
    update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk as u64;
                let _ = progress.send(DownloadProgress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|error| error.to_string())?;
    *installed = true;
    Ok(())
}

#[tauri::command]
pub(crate) async fn restart_after_update(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, InstallState>,
    workspace: State<'_, AppState>,
) -> Result<(), String> {
    require_main_window(&window)?;
    if !*state.0.lock().await {
        return Err("Install an update before restarting.".into());
    }
    let active = workspace
        .store
        .lock()
        .map_err(|error| error.to_string())?
        .sessions
        .values()
        .any(|session| session.active.is_some());
    if active || workspace.incognito.is_open() {
        return Err("Finish running chats and close Incognito before restarting.".into());
    }
    app.request_restart();
    Ok(())
}
