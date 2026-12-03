use std::sync::Mutex;

use crate::ActiveSteering;
use harness_core::TurnHistory;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub(super) struct Incognito(Mutex<Option<Conversation>>);

struct Conversation {
    id: String,
    history: TurnHistory,
    provider: Option<(String, String)>,
    active: Option<CancellationToken>,
    steering: Option<ActiveSteering>,
}

impl Incognito {
    #[cfg(target_os = "macos")]
    pub(super) fn is_open(&self) -> bool {
        self.0.lock().expect("incognito state").is_some()
    }

    pub(super) fn open(&self, id: String) {
        let mut current = self.0.lock().expect("incognito state");
        if let Some(active) = current.take().and_then(|chat| chat.active) {
            active.cancel();
        }
        *current = Some(Conversation {
            id,
            history: TurnHistory::default(),
            provider: None,
            active: None,
            steering: None,
        });
    }

    pub(super) fn begin(
        &self,
        id: &str,
        provider: &(String, String),
        token: CancellationToken,
        steering: Option<ActiveSteering>,
    ) -> Result<TurnHistory, String> {
        let mut current = self.0.lock().expect("incognito state");
        let chat = current
            .as_mut()
            .filter(|chat| chat.id == id)
            .ok_or("This incognito chat has been closed.")?;
        if chat.active.is_some() {
            return Err("This conversation already has a running task.".into());
        }
        chat.active = Some(token);
        chat.steering = steering;
        Ok(if chat.provider.as_ref() == Some(provider) {
            chat.history.clone()
        } else {
            TurnHistory::default()
        })
    }

    pub(super) fn complete(
        &self,
        id: &str,
        provider: (String, String),
        result: Result<TurnHistory, String>,
    ) -> Result<(), String> {
        let mut current = self.0.lock().expect("incognito state");
        let chat = current
            .as_mut()
            .filter(|chat| chat.id == id)
            .ok_or("Turn canceled.")?;
        chat.steering = None;
        if chat.active.take().is_none_or(|token| token.is_cancelled()) {
            return Err("Turn canceled.".into());
        }
        chat.history = result?;
        chat.provider = Some(provider);
        Ok(())
    }

    pub(super) fn steering(&self, id: &str) -> Option<ActiveSteering> {
        self.0
            .lock()
            .expect("incognito state")
            .as_ref()
            .filter(|chat| chat.id == id)
            .and_then(|chat| chat.steering.clone())
    }

    pub(super) fn cancel(&self, id: &str) {
        let current = self.0.lock().expect("incognito state");
        if let Some(active) = current
            .as_ref()
            .filter(|chat| chat.id == id)
            .and_then(|chat| chat.active.as_ref())
        {
            active.cancel();
        }
    }

    pub(super) fn close(&self, id: Option<&str>) {
        let mut current = self.0.lock().expect("incognito state");
        let matches = current
            .as_ref()
            .is_some_and(|chat| id.is_none_or(|id| chat.id == id));
        if matches
            && let Some(chat) = current.take()
            && let Some(active) = chat.active
        {
            active.cancel();
        }
    }
}
