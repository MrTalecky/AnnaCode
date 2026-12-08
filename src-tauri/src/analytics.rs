//! Optional aggregate product measurements, independent of chat and provider state.
use serde::{Deserialize, Serialize};
use std::{io::Write, path::PathBuf, sync::Mutex, time::Duration};
use tauri::{Manager, State};

const ENDPOINT: Option<&str> = option_env!("ANNACODE_ANALYTICS_URL");
const PUBLIC_KEY: Option<&str> = option_env!("ANNACODE_ANALYTICS_PUBLIC_KEY");

#[derive(Clone, Serialize, Deserialize)]
struct Preferences {
    enabled: bool,
    installation: String,
    activation_kind: String,
    activated: bool,
}

#[derive(Serialize)]
pub(crate) struct Status {
    enabled: bool,
    configured: bool,
}

pub(crate) struct Analytics {
    path: PathBuf,
    preferences: Mutex<Preferences>,
    // Serializes delivery and opt-out so a completed opt-out cannot be followed by a send.
    delivery: tokio::sync::Mutex<()>,
}

fn random_id() -> Result<String, String> {
    // tempfile uses the OS random source; no hardware or account identifier is read.
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

impl Analytics {
    pub(crate) fn load(directory: &std::path::Path) -> Result<Self, String> {
        let path = directory.join("analytics.json");
        let preferences = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| format!("Invalid analytics preferences: {error}"))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Preferences {
                enabled: true,
                installation: random_id()?,
                activation_kind: if directory.join("sessions.json").exists() { "existing" } else { "new" }.into(),
                activated: false,
            },
            Err(error) => return Err(error.to_string()),
        };
        let analytics = Self { path, preferences: Mutex::new(preferences), delivery: tokio::sync::Mutex::new(()) };
        {
            let preferences = analytics.preferences.lock().map_err(|error| error.to_string())?;
            analytics.save(&preferences)?;
        }
        Ok(analytics)
    }

    fn save(&self, preferences: &Preferences) -> Result<(), String> {
        let directory = self.path.parent().ok_or("Missing analytics directory")?;
        std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        let mut file = tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
        serde_json::to_writer(&mut file, preferences).map_err(|error| error.to_string())?;
        file.flush().map_err(|error| error.to_string())?;
        file.as_file().sync_all().map_err(|error| error.to_string())?;
        file.persist(&self.path).map_err(|error| error.to_string())?;
        Ok(())
    }

    fn status(&self) -> Result<Status, String> {
        Ok(Status { enabled: self.preferences.lock().map_err(|error| error.to_string())?.enabled,
            configured: ENDPOINT.is_some() && PUBLIC_KEY.is_some() })
    }

    pub(crate) async fn launch(&self) {
        let (Some(endpoint), Some(key)) = (ENDPOINT, PUBLIC_KEY) else { return; };
        if !endpoint.starts_with("https://") { return; }
        let _delivery = self.delivery.lock().await;
        let Ok(preferences) = self.preferences.lock().map(|value| value.clone()) else { return; };
        if !preferences.enabled { return; }
        let Ok(event_id) = random_id() else { return; };
        let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none()).build() else { return; };
        let send = |event: &str, event_id: &str| client.post(endpoint).bearer_auth(key).header("apikey", key).json(&serde_json::json!({
            "source": "app", "event": event, "event_id": event_id,
            "installation": preferences.installation,
            "version": env!("CARGO_PKG_VERSION"),
            "activation_kind": preferences.activation_kind,
        })).send();
        if !preferences.activated {
            // Reusing the installation ID makes an ambiguous delivery safe to retry on a later launch.
            if send("app_activation", &preferences.installation).await.is_ok_and(|response| response.status().is_success()) {
                if let Ok(mut current) = self.preferences.lock() {
                    current.activated = true;
                    if self.save(&current).is_err() { current.activated = false; }
                }
            }
        }
        let _ = send("app_launch", &event_id).await;
    }
}

#[tauri::command]
pub(crate) fn analytics_status(state: State<'_, Analytics>) -> Result<Status, String> {
    state.status()
}

#[tauri::command]
pub(crate) async fn set_analytics_enabled(app: tauri::AppHandle, enabled: bool) -> Result<Status, String> {
    let state = app.state::<Analytics>();
    let _delivery = state.delivery.lock().await;
    let mut preferences = state.preferences.lock().map_err(|error| error.to_string())?;
    let previous = preferences.enabled;
    preferences.enabled = enabled;
    if let Err(error) = state.save(&preferences) {
        preferences.enabled = previous;
        return Err(error);
    }
    Ok(Status { enabled, configured: ENDPOINT.is_some() && PUBLIC_KEY.is_some() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_and_opt_out_survive_restart_and_existing_install_is_distinguished() {
        let directory = tempfile::tempdir().unwrap();
        let first = Analytics::load(directory.path()).unwrap();
        let identity = {
            let mut preferences = first.preferences.lock().unwrap();
            assert_eq!(preferences.activation_kind, "new");
            preferences.enabled = false;
            preferences.activated = true;
            first.save(&preferences).unwrap();
            preferences.installation.clone()
        };
        let restored = Analytics::load(directory.path()).unwrap();
        let preferences = restored.preferences.lock().unwrap();
        assert_eq!(preferences.installation, identity);
        assert!(!preferences.enabled);
        assert!(preferences.activated);
        let old = tempfile::tempdir().unwrap();
        std::fs::write(old.path().join("sessions.json"), "{}").unwrap();
        assert_eq!(Analytics::load(old.path()).unwrap().preferences.lock().unwrap().activation_kind, "existing");
    }
}
