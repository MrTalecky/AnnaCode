use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use tauri::{Manager, State, WebviewWindow, WebviewWindowBuilder};

use crate::{AppState, attachments};

pub(super) fn create_window(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let config = app
        .config()
        .app
        .windows
        .first()
        .ok_or("Missing main window configuration.")?;
    let window = WebviewWindowBuilder::from_config(app, config)?;
    #[cfg(target_os = "macos")]
    let window = {
        let mut secret = [0; 24];
        getrandom::fill(&mut secret).map_err(std::io::Error::other)?;
        let secret = serde_json::to_string(&STANDARD.encode(secret))?;
        window.initialization_script_for_all_frames(format!(
            "({})({secret});",
            include_str!("preview_picker.js")
        ))
    };
    window.build()?;
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct Crop {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Crop {
    fn valid(&self) -> bool {
        [self.x, self.y, self.width, self.height]
            .into_iter()
            .all(f64::is_finite)
            && self.x >= 0.0
            && self.y >= 0.0
            && (4.0..=1800.0).contains(&self.width)
            && (4.0..=1200.0).contains(&self.height)
    }
}

#[tauri::command]
pub(super) async fn capture_preview_feedback(
    window: WebviewWindow,
    state: State<'_, AppState>,
    session_id: String,
    crop: Crop,
) -> Result<String, String> {
    if !crop.valid() {
        return Err("The selected area is outside the visible preview.".into());
    }
    let project = state
        .store
        .lock()
        .expect("session state")
        .sessions
        .get(&session_id)
        .and_then(|session| session.working_path().map(std::path::Path::to_path_buf))
        .ok_or("Attach a project first.")?;
    if !state.previews.ready_for(&session_id, &project) {
        return Err("The development server has stopped.".into());
    }
    let bytes = snapshot(&window, crop).await?;
    if bytes.len() > attachments::MAX_BINARY {
        return Err("The screenshot exceeds 4 MiB. Select a smaller area.".into());
    }
    Ok(STANDARD.encode(bytes))
}

#[tauri::command]
pub(super) async fn attach_preview_feedback(
    app: tauri::AppHandle,
    session_id: String,
    project: String,
    png: String,
) -> Result<harness_core::Attachment, String> {
    if png.len() > attachments::MAX_BINARY.div_ceil(3) * 4 {
        return Err("The screenshot exceeds 4 MiB.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.lock().expect("session state");
        if store
            .sessions
            .get(&session_id)
            .and_then(|session| session.workspace.as_deref())
            != Some(std::path::Path::new(&project))
        {
            return Err("The source project is no longer attached to this chat.".into());
        }
        let bytes = STANDARD
            .decode(png)
            .map_err(|_| "The preview screenshot is invalid.")?;
        attachments::save_preview_capture(&attachments::directory(&state, &session_id)?, &bytes)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(target_os = "macos")]
async fn snapshot(window: &WebviewWindow, crop: Crop) -> Result<Vec<u8>, String> {
    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
    use objc2_foundation::{NSDictionary, NSError, NSNumber, NSPoint, NSRect, NSSize};
    use objc2_web_kit::{WKSnapshotConfiguration, WKWebView};

    let (send, receive) = tokio::sync::oneshot::channel();
    window
        .with_webview(move |platform| {
            // Tauri invokes this closure on the UI thread and owns the webview for its duration.
            let view = unsafe { &*platform.inner().cast::<WKWebView>() };
            let bounds = view.bounds();
            let zoom = unsafe { view.pageZoom() };
            let width = (crop.width * zoom).min(bounds.size.width - crop.x * zoom);
            let height = (crop.height * zoom).min(bounds.size.height - crop.y * zoom);
            if width < 4.0 || height < 4.0 {
                let _ = send.send(Err("The selected area is no longer visible.".into()));
                return;
            }
            let rect = NSRect::new(
                NSPoint::new(crop.x * zoom, crop.y * zoom),
                NSSize::new(width, height),
            );
            let main_thread =
                MainThreadMarker::new().expect("webview callback runs on its UI thread");
            let snapshot = unsafe { WKSnapshotConfiguration::new(main_thread) };
            // Keep the output within the regular attachment limit, including on Retina screens.
            let scale = (200_000.0 / (width * height)).sqrt().min(2.0);
            let output_width = NSNumber::new_f64(width * scale);
            let sender = std::cell::RefCell::new(Some(send));
            let completion = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
                let Some(send) = sender.borrow_mut().take() else {
                    return;
                };
                let result = if let Some(image) = unsafe { image.as_ref() } {
                    let properties = NSDictionary::new();
                    image
                        .TIFFRepresentation()
                        .and_then(|data| NSBitmapImageRep::imageRepWithData(&data))
                        .and_then(|bitmap| unsafe {
                            bitmap.representationUsingType_properties(
                                NSBitmapImageFileType::PNG,
                                &properties,
                            )
                        })
                        .map(|data| data.to_vec())
                        .ok_or_else(|| "Could not encode the preview screenshot.".to_owned())
                } else {
                    Err(unsafe { error.as_ref() }.map_or_else(
                        || "WebKit did not capture the preview.".to_owned(),
                        |error| error.localizedDescription().to_string(),
                    ))
                };
                let _ = send.send(result);
            });
            // The rectangle was checked against the view bounds and the block is copied by WebKit.
            unsafe {
                snapshot.setRect(rect);
                snapshot.setSnapshotWidth(Some(&output_width));
                view.takeSnapshotWithConfiguration_completionHandler(Some(&snapshot), &completion);
            }
        })
        .map_err(|error| error.to_string())?;

    tokio::time::timeout(std::time::Duration::from_secs(8), receive)
        .await
        .map_err(|_| "The preview screenshot timed out.")?
        .map_err(|_| "The preview closed before the screenshot was ready.")?
}

#[cfg(not(target_os = "macos"))]
async fn snapshot(_: &WebviewWindow, _: Crop) -> Result<Vec<u8>, String> {
    Err("Element screenshots are available in the macOS app.".into())
}
