use std::{
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use harness_core::{
    Message, ModelCatalog, Provider, ProviderDelta, RateLimits, Reply, ResponseUsage, ToolSpec,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::State;

use crate::{
    AppState,
    providers::{CloudProvider, Connection},
};

#[derive(Clone, Deserialize, Serialize)]
struct ConnectionModel {
    key: String,
    name: String,
    provider: String,
}

impl From<&Connection> for ConnectionModel {
    fn from(connection: &Connection) -> Self {
        let (endpoint, name) = connection.identity();
        let provider = match (connection.provider, connection.catalog) {
            (Some(CloudProvider::Openai), _) => "OpenAI",
            (Some(CloudProvider::Anthropic), _) => "Anthropic",
            (_, Some(ModelCatalog::Ollama)) => "Ollama",
            (_, Some(ModelCatalog::Lmstudio)) => "LM Studio",
            _ => "OpenAI-compatible",
        };
        let key = format!(
            "{:x}",
            Sha256::digest(format!("{provider}\0{endpoint}\0{name}"))
        );
        Self {
            key,
            name,
            provider: provider.into(),
        }
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
struct TokenCount {
    tokens: u64,
    responses: u64,
}

impl TokenCount {
    fn record(&mut self, tokens: Option<u64>) {
        if let Some(tokens) = tokens {
            self.tokens = self.tokens.saturating_add(tokens);
            self.responses += 1;
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct ObservedLimits {
    at: u64,
    values: RateLimits,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct TurnUsage {
    at: u64,
    model: ConnectionModel,
    attempts: u64,
    completed: u64,
    input: TokenCount,
    output: TokenCount,
    #[serde(default)]
    cache_read: TokenCount,
    #[serde(default)]
    cache_write: TokenCount,
    rate_limits: Option<ObservedLimits>,
}

impl TurnUsage {
    fn new(model: ConnectionModel) -> Self {
        Self {
            at: now(),
            model,
            attempts: 0,
            completed: 0,
            input: TokenCount::default(),
            output: TokenCount::default(),
            cache_read: TokenCount::default(),
            cache_write: TokenCount::default(),
            rate_limits: None,
        }
    }

    fn complete(&mut self, usage: &ResponseUsage) {
        self.completed += 1;
        self.cache_read.record(usage.cache_read_tokens);
        self.cache_write.record(usage.cache_write_tokens);
        self.input.record(usage.input_tokens);
        self.output.record(usage.output_tokens);
        if let Some(values) = &usage.rate_limits {
            self.rate_limits = Some(ObservedLimits {
                at: now(),
                values: values.clone(),
            });
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(crate) struct Recorder<'a, P> {
    provider: &'a P,
    turn: Option<Mutex<TurnUsage>>,
}

impl<'a, P: Provider> Recorder<'a, P> {
    pub(crate) fn new(provider: &'a P, connection: Option<&Connection>) -> Self {
        Self {
            provider,
            turn: connection.map(|connection| Mutex::new(TurnUsage::new(connection.into()))),
        }
    }

    pub(crate) fn finish(self) -> Option<TurnUsage> {
        self.turn
            .map(|turn| turn.into_inner().expect("usage state"))
            .filter(|turn| turn.attempts > 0)
    }

    fn started(&self) {
        if let Some(turn) = &self.turn {
            turn.lock().expect("usage state").attempts += 1;
        }
    }

    fn received(&self, result: &Result<Reply, String>) {
        if let (Some(turn), Ok(reply)) = (&self.turn, result) {
            turn.lock().expect("usage state").complete(&reply.usage);
        }
    }
}

impl<P: Provider> Provider for Recorder<'_, P> {
    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        on_text: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        self.started();
        let result = self.provider.complete(history, tools, on_text).await;
        self.received(&result);
        result
    }

    async fn complete_streaming(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        on_delta: impl FnMut(ProviderDelta<'_>) + Send,
    ) -> Result<Reply, String> {
        self.started();
        let result = self
            .provider
            .complete_streaming(history, tools, on_delta)
            .await;
        self.received(&result);
        result
    }
}

#[derive(Serialize)]
pub(crate) struct UsageSnapshot {
    loaded_at: u64,
    sessions: Vec<SessionUsage>,
}

#[derive(Serialize)]
struct SessionUsage {
    id: String,
    turns: Vec<TurnUsage>,
}

#[tauri::command]
pub(crate) fn list_usage(state: State<'_, AppState>) -> UsageSnapshot {
    let store = state.store.lock().expect("session state");
    UsageSnapshot {
        loaded_at: now(),
        sessions: store
            .sessions
            .iter()
            .filter(|(_, session)| !session.usage.is_empty())
            .map(|(id, session)| SessionUsage {
                id: id.clone(),
                turns: session.usage.clone(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;

    #[test]
    fn failed_turn_keeps_partial_usage_and_removes_it_with_the_session() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("sessions.json");
        let state = AppState::load(path.clone()).unwrap();
        let id = "a".repeat(32);
        state
            .store
            .lock()
            .unwrap()
            .sessions
            .insert(id.clone(), Session::default());
        let mut record = TurnUsage::new(ConnectionModel {
            key: "model".into(),
            name: "test-model".into(),
            provider: "OpenAI-compatible".into(),
        });
        record.attempts = 3;
        record.complete(&ResponseUsage {
            input_tokens: Some(21),
            output_tokens: Some(0),
            ..ResponseUsage::default()
        });
        record.complete(&ResponseUsage::default());
        let result = state.finish_turn(
            &id,
            ("endpoint".into(), "test-model".into()),
            Err("Fixture interruption".into()),
            None,
            Some(record),
        );
        assert!(matches!(result, Err(error) if error == "Fixture interruption"));

        let reloaded = AppState::load(path.clone()).unwrap();
        {
            let store = reloaded.store.lock().unwrap();
            let usage = &store.sessions[&id].usage[0];
            assert_eq!(usage.attempts, 3);
            assert_eq!(usage.completed, 2);
            assert_eq!((usage.input.tokens, usage.input.responses), (21, 1));
            assert_eq!((usage.output.tokens, usage.output.responses), (0, 1));
            assert!(usage.rate_limits.is_none());
        }
        reloaded.delete_conversation(id.clone()).unwrap();
        assert!(
            !AppState::load(path)
                .unwrap()
                .store
                .lock()
                .unwrap()
                .sessions
                .contains_key(&id)
        );
    }
}
