use std::{
    sync::{Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use harness_core::{
    Message, ModelCatalog, Provider, ProviderDelta, RateLimits, Reply, ResponseUsage, RuntimeUsage, ToolSpec, ToolStatus,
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
    #[serde(default, skip_serializing_if="Option::is_none")]
    first_response_model: Option<String>,
    attempts: u64,
    completed: u64,
    input: TokenCount,
    output: TokenCount,
    #[serde(default)]
    cache_read: TokenCount,
    #[serde(default)]
    cache_write: TokenCount,
    #[serde(default)]
    openrouter_cost: f64,
    #[serde(default)]
    cost_responses: u64,
    #[serde(default)]
    child_tool_outcomes: u64,
    #[serde(default)]
    child_tool_unsuccessful: u64,
    #[serde(default = "missing_child_tool_counts")]
    child_tool_counts_incomplete: bool,
    #[serde(default)]
    active_ms: u64,
    #[serde(default = "missing_active_time")]
    active_time_incomplete: bool,
    #[serde(default)]
    active_running: bool,
    rate_limits: Option<ObservedLimits>,
}

fn missing_child_tool_counts() -> bool {
    true
}

fn missing_active_time() -> bool {
    true
}

impl TurnUsage {
    pub(crate) fn output_tokens(&self) -> Option<u64> {
        (self.attempts > 0 && self.output.responses == self.attempts)
            .then_some(self.output.tokens)
    }

    fn new(model: ConnectionModel) -> Self {
        Self {
            at: now(),
            model,
            first_response_model: None,
            attempts: 0,
            completed: 0,
            input: TokenCount::default(),
            output: TokenCount::default(),
            cache_read: TokenCount::default(),
            cache_write: TokenCount::default(),
            openrouter_cost: 0.0,
            cost_responses: 0,
            child_tool_outcomes: 0,
            child_tool_unsuccessful: 0,
            child_tool_counts_incomplete: false,
            active_ms: 0,
            active_time_incomplete: false,
            active_running: false,
            rate_limits: None,
        }
    }

    fn complete(&mut self, usage: &ResponseUsage) {
        self.completed += 1;
        self.cache_read.record(usage.cache_read_tokens);
        self.cache_write.record(usage.cache_write_tokens);
        self.input.record(usage.input_tokens);
        self.output.record(usage.output_tokens);
        if let Some(cost) = usage.openrouter_cost.filter(|cost| cost.is_finite() && *cost >= 0.0)
            && (self.openrouter_cost + cost).is_finite()
        {
            self.openrouter_cost += cost;
            self.cost_responses = self.cost_responses.saturating_add(1);
        }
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
    notification: Option<(tauri::ipc::Channel<harness_core::Event>,bool)>,
    first: std::sync::atomic::AtomicBool,
    provider: &'a P,
    routes: Vec<(harness_core::AgentRole, Self)>,
    window: Option<u32>,
    turn: Option<Arc<Mutex<TurnUsage>>>,
    snapshot: Option<std::path::PathBuf>,
    checkpoint: Arc<Mutex<Instant>>,
}

impl<'a, P: Provider> Recorder<'a, P> {
    pub(crate) fn new(provider: &'a P, connection: Option<&Connection>, job: Option<&std::path::Path>) -> Result<Self, String> {
        let snapshot = job.map(|dir| dir.join("usage"));
        let mut turn = connection.map(|connection| TurnUsage::new(connection.into()));
        if let Some(path) = &snapshot {
            match std::fs::File::open(path) {
                Ok(file) => turn = Some(serde_json::from_reader(file).map_err(|e| format!("Invalid saved usage: {e}"))?),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        if let Some(turn) = &mut turn {
            // An unclosed prior segment means the process stopped between checkpoints.
            turn.active_time_incomplete |= turn.active_running;
            turn.child_tool_counts_incomplete |= turn.active_running;
            turn.active_running = true;
            if let Some(path) = &snapshot {
                super::background::save(path, turn)?;
            }
        }
        Ok(Self { notification: None, first: true.into(), provider, turn: turn.map(|t| Arc::new(Mutex::new(t))), snapshot,
            routes: Vec::new(), window: None, checkpoint: Arc::new(Mutex::new(Instant::now())) })
    }

    pub(crate) fn watch_switch(&mut self, events:tauri::ipc::Channel<harness_core::Event>, ru:bool){
        self.notification=Some((events,ru));
    }

    fn observe_first(&self, result: Result<Reply,String>) -> Result<Reply,String> {
        if !self.first.swap(false,std::sync::atomic::Ordering::Relaxed) {return result;}
        if let Ok(reply)=&result {
            self.update(|t|t.first_response_model=reply.usage.reported_model.clone())?;
        }
        let Some((channel,ru))=&self.notification else {return result;};
        let requested=self.provider.model_id();
        let reply=result.map_err(|e|if *ru {format!("Первый запрос к {requested} не удался. {e}")} else {format!("First request to {requested} failed. {e}")})?;
        let text=match (ru,reply.usage.reported_model.as_deref()) {
            (true,Some(id)) if id==requested => format!("Ответила модель {id}"),
            (false,Some(id)) if id==requested => format!("Response from {id}"),
            (true,Some(id)) => format!("Выбрана {requested}. Сервер указал {id}"),
            (false,Some(id)) => format!("Selected {requested}. Server reported {id}"),
            (true,None) => format!("Запрос к {requested} выполнен. Сервер не указал модель"),
            (false,None) => format!("Request to {requested} completed. Server omitted model ID"),
        };
        let _=channel.send(harness_core::Event::Progress{text});
        Ok(reply)
    }

    pub(crate) fn with_agents(mut self, agents: &'a [(harness_core::AgentRole, P, u32)]) -> Self {
        for (role, provider, window) in agents {
            self.routes.push((*role, Self {
                notification: None, first: false.into(), provider, routes: Vec::new(), window: Some(*window),
                turn: self.turn.clone(), snapshot: self.snapshot.clone(), checkpoint: self.checkpoint.clone(),
            }));
        }
        self
    }

    pub(crate) fn finish(self) -> Option<TurnUsage> {
        // Preserve the completed segment even if a final background checkpoint fails.
        if self.update(|turn| turn.active_running = false).is_err()
            && let Some(turn) = &self.turn
        {
            turn.lock().expect("usage state").active_time_incomplete = true;
        }
        drop(self.routes);
        self.turn
            .and_then(Arc::into_inner)
            .map(|turn| turn.into_inner().expect("usage state"))
            .filter(|turn| turn.attempts > 0)
    }

    fn begin_request(&self) -> Result<(), String> {
        self.update(|turn| {
            turn.attempts += 1;
            if self.window.is_some() && turn.model.provider != "Multiple models" {
                turn.model.name.push_str(" + agents");
                turn.model.key.push_str("-agents");
                turn.model.provider = "Multiple models".into();
            }
        })
    }

    fn record_reply(&self, reply: &Reply) -> Result<(), String> {
        self.update(|turn| {
            let limits = turn.rate_limits.take();
            turn.complete(&reply.usage);
            if self.window.is_some() || reply.usage.rate_limits.is_none() {
                turn.rate_limits = limits;
            }
        })
    }

    fn update(&self, record: impl FnOnce(&mut TurnUsage)) -> Result<(), String> {
        if let Some(turn) = &self.turn {
            let mut turn = turn.lock().expect("usage state");
            let mut checkpoint = self.checkpoint.lock().expect("usage clock");
            let elapsed = u64::try_from(checkpoint.elapsed().as_millis()).unwrap_or(u64::MAX);
            turn.active_ms = turn.active_ms.saturating_add(elapsed);
            *checkpoint = Instant::now();
            record(&mut turn);
            if let Some(path) = &self.snapshot {
                super::background::save(path, &*turn)?;
            }
        }
        Ok(())
    }

}

impl<P: Provider> Provider for Recorder<'_, P> {
    fn agent_provider(&self, role: harness_core::AgentRole) -> Option<&Self> {
        self.routes.iter().find(|(key, _)| *key == role).map(|(_, child)| child)
    }
    fn context_window(&self) -> Option<u32> { self.window.or_else(|| self.provider.context_window()) }
    fn model_policy(&self) -> harness_core::ModelPolicy { self.provider.model_policy() }
    fn model_id(&self) -> &str { self.provider.model_id() }

    fn runtime_usage(&self) -> Option<RuntimeUsage> {
        let turn = self.turn.as_ref()?.lock().ok()?;
        let current_ms = self.checkpoint.lock().ok()
            .and_then(|checkpoint| u64::try_from(checkpoint.elapsed().as_millis()).ok())
            .unwrap_or(0);
        Some(RuntimeUsage {
            attempts: turn.attempts,
            completed: turn.completed,
            input_tokens: turn.input.tokens,
            input_responses: turn.input.responses,
            output_tokens: turn.output.tokens,
            output_responses: turn.output.responses,
            openrouter_cost: turn.openrouter_cost,
            cost_responses: turn.cost_responses,
            child_tool_outcomes: turn.child_tool_outcomes,
            child_tool_unsuccessful: turn.child_tool_unsuccessful,
            child_tool_counts_incomplete: turn.child_tool_counts_incomplete,
            active_ms: turn.active_ms.saturating_add(current_ms),
            active_time_incomplete: turn.active_time_incomplete,
            started_at_ms: Some(turn.at),
            rate_limits: turn.rate_limits.as_ref().map(|limits| (limits.at, limits.values.clone())),
        })
    }


    fn record_child_tool(&self, status: ToolStatus) {
        let saved = self.update(|turn| {
            turn.child_tool_outcomes = turn.child_tool_outcomes.saturating_add(1);
            if status != ToolStatus::Succeeded {
                turn.child_tool_unsuccessful = turn.child_tool_unsuccessful.saturating_add(1);
            }
        });
        if saved.is_err() && let Some(turn) = &self.turn {
            turn.lock().expect("usage state").child_tool_counts_incomplete = true;
        }
    }

    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        on_text: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        self.begin_request()?;
        let result = self.provider.complete(history, tools, on_text).await;
        let result=self.observe_first(result);
        if let Ok(reply) = &result {
            self.record_reply(reply)?;
        }
        result
    }

    async fn complete_streaming(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        on_delta: impl FnMut(ProviderDelta<'_>) + Send,
    ) -> Result<Reply, String> {
        self.begin_request()?;
        let result = self
            .provider
            .complete_streaming(history, tools, on_delta)
            .await;
        let result=self.observe_first(result);
        if let Ok(reply) = &result {
            self.record_reply(reply)?;
        }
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

    #[tokio::test]
    async fn model_switch_records_the_first_server_id_only() {
        let provider=harness_core::OpenAiProvider::new("http://localhost:9999/v1","requested").unwrap();
        let connection:Connection=serde_json::from_value(serde_json::json!({"baseUrl":"http://localhost:9999/v1","model":"requested"})).unwrap();
        let mut recorder=Recorder::new(&provider,Some(&connection),None).unwrap();
        let output=Arc::new(Mutex::new(Vec::new()));
        let log=output.clone();
        recorder.watch_switch(tauri::ipc::Channel::new(move|body|{
            log.lock().unwrap().push(body.deserialize::<serde_json::Value>().unwrap().to_string());
            Ok(())
        }),true);
        for id in ["served","later"] {
            recorder.begin_request().unwrap();
            recorder.observe_first(Ok(Reply{usage:ResponseUsage{reported_model:Some(id.into()),..Default::default()},..Default::default()})).unwrap();
        }
        assert_eq!(recorder.finish().unwrap().first_response_model.as_deref(),Some("served"));
        let events=output.lock().unwrap();
        assert_eq!(events.len(),1);
        assert!(events[0].contains("requested") && events[0].contains("served"));
    }

    #[tokio::test]
    async fn routing_shares_usage_but_keeps_children_isolated() {
        use harness_core::AgentRole::*;
        struct Fixture(&'static str);
        impl Provider for Fixture {
            fn model_id(&self) -> &str { self.0 }
            async fn complete(&self, _: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send)
                -> Result<Reply, String>
            {
                Ok(Reply { text: self.0.into(), ..Default::default() })
            }
        }
        let connection: Connection = serde_json::from_value(serde_json::json!({
            "baseUrl":"http://localhost:9999", "model":"parent"
        })).unwrap();
        let routes = [(Local, Fixture("local"), 8192), (Editor, Fixture("editor"), 16384),
            (Verifier, Fixture("check"), 32000), (Explorer, Fixture("read"), 131072)];
        let parent = Recorder::new(&Fixture("parent"), Some(&connection), None).unwrap().with_agents(&routes);
        for (role, fixture, limit) in &routes {
            let child = parent.agent_provider(*role).unwrap();
            assert_eq!(child.context_window(), Some(*limit));
            assert!(child.agent_provider(*role).is_none());
            assert_eq!(child.complete(&[], &[], |_| {}).await.unwrap().text, fixture.0);
        }
        assert_eq!(parent.complete(&[], &[], |_| {}).await.unwrap().text, "parent");
        let usage = parent.finish().unwrap();
        assert_eq!((usage.attempts, usage.completed), (5, 5));
        assert_eq!(usage.model.provider, "Multiple models");
    }

    #[test]
    fn cost_and_rate_limits_survive_usage_serialization() {
        let mut record = TurnUsage::new(ConnectionModel {
            key: "model".into(),
            name: "test-model".into(),
            provider: "OpenAI-compatible".into(),
        });
        record.attempts = 2;
        record.complete(&ResponseUsage {
            openrouter_cost: Some(0.0125),
            rate_limits: Some(RateLimits {
                requests: Some(10), requests_remaining: Some(8),
                tokens: None, tokens_remaining: None,
                requests_reset: None, tokens_reset: None,
            }),
            ..ResponseUsage::default()
        });
        record.complete(&ResponseUsage::default());
        let serialized = serde_json::to_string(&record).unwrap();
        let recovered: TurnUsage = serde_json::from_str(&serialized).unwrap();
        assert_eq!(recovered.openrouter_cost, 0.0125);
        assert_eq!(recovered.cost_responses, 1);
        assert_eq!(recovered.attempts, 2);
        assert_eq!(recovered.rate_limits.unwrap().values.requests_remaining, Some(8));
        let mut legacy: serde_json::Value = serde_json::from_str(&serialized).unwrap();
        legacy.as_object_mut().unwrap().remove("openrouter_cost");
        legacy.as_object_mut().unwrap().remove("cost_responses");
        legacy.as_object_mut().unwrap().remove("active_time_incomplete");
        legacy.as_object_mut().unwrap().remove("child_tool_counts_incomplete");
        let older: TurnUsage = serde_json::from_value(legacy).unwrap();
        assert_eq!((older.openrouter_cost, older.cost_responses), (0.0, 0));
        assert!(older.active_time_incomplete);
        assert!(older.child_tool_counts_incomplete);
    }

    #[test]
    fn interrupted_active_segment_is_reported_as_incomplete() {
        struct NoCalls;
        impl Provider for NoCalls {
            async fn complete(&self, _: &[Message], _: &[ToolSpec], _: impl FnMut(&str) + Send) -> Result<Reply, String> {
                unreachable!()
            }
        }
        let directory = tempfile::tempdir().unwrap();
        let mut original = TurnUsage::new(ConnectionModel {
            key: "model".into(), name: "test-model".into(), provider: "OpenAI-compatible".into(),
        });
        original.attempts = 1;
        original.active_ms = 2500;
        original.active_running = true;
        super::super::background::save(&directory.path().join("usage"), &original).unwrap();
        let recorder = Recorder::new(&NoCalls, None, Some(directory.path())).unwrap();
        recorder.record_child_tool(ToolStatus::Succeeded);
        recorder.record_child_tool(ToolStatus::Unavailable);
        let snapshot = recorder.runtime_usage().unwrap();
        assert!(snapshot.active_time_incomplete);
        assert!(snapshot.child_tool_counts_incomplete);
        assert_eq!((snapshot.child_tool_outcomes, snapshot.child_tool_unsuccessful), (2, 1));
        assert!(snapshot.active_ms >= 2500);
        let finished = recorder.finish().unwrap();
        assert!(!finished.active_running);
        let persisted: TurnUsage = serde_json::from_reader(
            std::fs::File::open(directory.path().join("usage")).unwrap()
        ).unwrap();
        assert!(!persisted.active_running);
        assert!(persisted.active_time_incomplete);
        assert!(persisted.child_tool_counts_incomplete);
        assert_eq!((persisted.child_tool_outcomes, persisted.child_tool_unsuccessful), (2, 1));
        assert!(persisted.active_ms >= 2500);
    }

    #[test]
    fn output_tokens_are_reported_only_when_every_request_is_metered() {
        let mut record = TurnUsage::new(ConnectionModel {
            key: "model".into(),
            name: "test-model".into(),
            provider: "OpenAI-compatible".into(),
        });
        assert_eq!(record.output_tokens(), None);
        record.attempts = 2;
        for tokens in [3, 0] {
            record.complete(&ResponseUsage {
                output_tokens: Some(tokens),
                ..ResponseUsage::default()
            });
        }
        assert_eq!(record.output_tokens(), Some(3));
        record.attempts += 1;
        record.complete(&ResponseUsage::default());
        assert_eq!(record.output_tokens(), None);
    }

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
