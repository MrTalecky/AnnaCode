// Only fixed categories ever cross the statistics boundary.
use super::TurnCompletion;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex, time::Duration};
use tauri::State;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Chat,
    Code,
    Design,
    Plan,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    Completed,
    Question,
    Paused,
    Timeout,
    Connection,
    Permission,
    Canceled,
    Failed,
}

impl Outcome {
    pub fn classify(result: &Result<TurnCompletion, String>) -> Option<Self> {
        Some(match result {
            Ok(TurnCompletion::Detached) => return None,
            Ok(TurnCompletion::Saved {
                question: Some(_), ..
            }) => Self::Question,
            Ok(TurnCompletion::Saved { paused: true, .. }) => Self::Paused,
            Ok(TurnCompletion::Saved { .. }) => Self::Completed,
            Ok(TurnCompletion::Failed { error }) | Err(error) => {
                let s = error.to_ascii_lowercase();
                if s.contains("canceled") || s.contains("cancelled") {
                    Self::Canceled
                } else if s.contains("timed out")
                    || s.contains("timeout")
                    || s.contains("stream stalled")
                {
                    Self::Timeout
                } else if s.contains("connect") || s.contains("interrupted") {
                    Self::Connection
                } else if s.contains("permission") || s.contains("denied") {
                    Self::Permission
                } else {
                    Self::Failed
                }
            }
        })
    }
}

// Builds without a configured collector never initiate a network request.
fn remote() -> bool {
    option_env!("ANNACODE_COUNTS_ENABLED") == Some("1")
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Counts {
    enabled: bool,
    modes: BTreeMap<Mode, u64>,
    outcomes: BTreeMap<Outcome, u64>,
    #[serde(skip)]
    generation: u64,
}
#[derive(Serialize)]
pub(crate) struct View {
    counts: Counts,
    remote: bool,
}
pub(crate) struct Statistics {
    path: PathBuf,
    counts: Mutex<Counts>,
    delivery: tokio::sync::Mutex<()>,
}
impl Statistics {
    pub fn load(directory: &std::path::Path) -> Self {
        // Enabling local diagnostics must never opt someone into network delivery.
        let path = directory.join(if remote() {
            "shared-counts.json"
        } else {
            "product-counts.json"
        });
        let counts = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            path,
            counts: Mutex::new(counts),
            delivery: Default::default(),
        }
    }
    fn persist(&self, counts: &Counts) -> std::io::Result<()> {
        let mut f = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?;
        serde_json::to_writer(&mut f, counts)?;
        f.persist(&self.path)?;
        Ok(())
    }
    pub fn ticket(&self, private: bool) -> Option<u64> {
        if private {
            return None;
        }
        let c = self.counts.lock().ok()?;
        c.enabled.then_some(c.generation)
    }
    fn increment(&self, ticket: u64, mode: Mode, outcome: Outcome) -> bool {
        let Ok(mut c) = self.counts.lock() else {
            return false;
        };
        if !c.enabled || c.generation != ticket {
            return false;
        }
        let n = c.modes.entry(mode).or_default();
        *n = n.saturating_add(1);
        let n = c.outcomes.entry(outcome).or_default();
        *n = n.saturating_add(1);
        let _ = self.persist(&c);
        true
    }
    pub async fn record(&self, ticket: u64, mode: Mode, outcome: Outcome) {
        if !self.increment(ticket, mode, outcome) || !remote() {
            return;
        }
        let Ok(_lock) = self.delivery.try_lock() else {
            return;
        };
        if self.ticket(false) != Some(ticket) {
            return;
        }
        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .redirect(reqwest::redirect::Policy::none())
            .build()
        else {
            return;
        };
        let _ = client
            .post("https://annacode-analytics.onrender.com/v1/count")
            .header("apikey", "annacode-public-events-v1")
            .json(&payload(mode, outcome))
            .send()
            .await;
    }
    fn update(&self, enabled: Option<bool>) -> Result<View, String> {
        let mut c = self.counts.lock().map_err(|_| "Statistics unavailable")?;
        if let Some(enabled) = enabled {
            let next = Counts {
                enabled,
                generation: c.generation.wrapping_add(1),
                ..Default::default()
            };
            self.persist(&next)
                .map_err(|_| "Could not save statistics preference")?;
            *c = next;
        }
        Ok(View {
            counts: c.clone(),
            remote: remote(),
        })
    }
}
fn payload(mode: Mode, outcome: Outcome) -> serde_json::Value {
    serde_json::json!({"mode":mode,"outcome":outcome,"version":env!("CARGO_PKG_VERSION")})
}
#[tauri::command]
pub(crate) async fn product_counts(
    state: State<'_, Statistics>,
    enabled: Option<bool>,
) -> Result<View, String> {
    if enabled.is_none() {
        return state.update(None);
    }
    let _delivery = state.delivery.lock().await;
    state.update(enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consent_private_and_revocation() {
        let d = tempfile::tempdir().unwrap();
        let s = Statistics::load(d.path());
        assert_eq!(s.ticket(false), None);
        s.update(Some(true)).unwrap();
        assert_eq!(s.ticket(true), None);
        let ticket = s.ticket(false).unwrap();
        assert!(s.increment(ticket, Mode::Chat, Outcome::Completed));
        assert_eq!(
            Statistics::load(d.path())
                .update(None)
                .unwrap()
                .counts
                .modes[&Mode::Chat],
            1
        );
        s.update(Some(false)).unwrap();
        assert!(
            Statistics::load(d.path())
                .update(None)
                .unwrap()
                .counts
                .modes
                .is_empty()
        );
        s.update(Some(true)).unwrap();
        assert!(!s.increment(ticket, Mode::Code, Outcome::Failed));
    }
    #[test]
    fn only_fixed_categories() {
        let event = Outcome::classify(&Err("secret timed out at /private".into())).unwrap();
        assert_eq!(
            payload(Mode::Code, event),
            serde_json::json!({"mode":"code","outcome":"timeout","version":env!("CARGO_PKG_VERSION")})
        );
        assert_eq!(Outcome::classify(&Ok(TurnCompletion::Detached)), None);
    }
}
