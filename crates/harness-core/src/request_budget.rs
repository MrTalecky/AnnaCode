use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::{
    Event, Host, Message, Provider, ProviderDelta, Reply, RuntimeUsage, ToolSpec, ToolStatus,
    background_recovery,
};

pub(super) const LIMIT_REACHED: &str = "The user-set model budget was reached.";

pub(super) struct Budget {
    requests: Option<u64>,
    seconds: Option<u64>,
}

pub(super) fn take_from_prompt(prompt: &mut String) -> Result<Option<Budget>, String> {
    let Some((budget, body)) = parse(prompt)? else { return Ok(None); };
    *prompt = body.to_owned();
    Ok(Some(budget))
}

// Desktop routing runs before run_session consumes the budget line.
pub fn task_prompt(prompt: &str) -> Result<&str, String> {
    Ok(parse(prompt)?.map_or(prompt, |(_, body)| body))
}

fn parse(prompt: &str) -> Result<Option<(Budget, &str)>, String> {
    let (line, body) = prompt.split_once('\n').unwrap_or((prompt, ""));
    let line = line.trim();
    let mut parts = line.split_whitespace();
    if parts.next() != Some("/budget") {
        return Ok(None);
    }
    let invalid = || {
        "Use /budget with a request limit (positive integer), a time limit (1–86400 seconds), or both (for example /budget 600s or /budget 8 120s) on the first line. Put the task on the next line.".to_owned()
    };
    let first = parts.next().ok_or_else(invalid)?;
    let (requests, time) = if first.ends_with('s') {
        (None, Some(first))
    } else {
        let count = first
            .parse::<u64>()
            .ok()
            .filter(|n| (1..=9_007_199_254_740_991).contains(n))
            .ok_or_else(invalid)?;
        (Some(count), parts.next())
    };
    let seconds = time
        .map(|part| {
            part.strip_suffix('s')
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|value| (1..=86_400).contains(value))
                .ok_or_else(invalid)
        })
        .transpose()?;
    if parts.next().is_some() || body.trim().is_empty() {
        return Err(invalid());
    }
    Ok(Some((Budget { requests, seconds }, body.trim_start())))
}

/// Turn-local counters. Compare snapshots around a single read-only batch,
/// never infer parent latency from a separately routed provider.
#[derive(Default)]
struct ResponseTimes {
    completed: std::sync::atomic::AtomicU64,
    slow: std::sync::atomic::AtomicU64,
}

#[derive(Clone, Copy)]
pub(super) struct Sample {
    completed: u64,
    slow: u64,
}

impl Sample {
    pub(super) fn sustained_since(self, start: Self) -> bool {
        let count = self.completed.saturating_sub(start.completed);
        let slow = self.slow.saturating_sub(start.slow);
        count >= 2 && slow > count / 2
    }
}

impl ResponseTimes {
    fn record(&self, policy: crate::ModelPolicy, first: Option<Duration>, elapsed: Duration) {
        // Waiting for the first event and slow generation both make another
        // synthesis round expensive relative to the configured time budgets.
        let waiting = first.is_some_and(|t| t >= Duration::from_secs(policy.first_secs) / 10);
        if waiting || elapsed >= Duration::from_secs(policy.summary_secs) / 3 {
            self.slow.fetch_add(1, Relaxed);
        }
        self.completed.fetch_add(1, Relaxed);
    }

    fn sample(&self) -> Sample {
        Sample { completed: self.completed.load(Relaxed), slow: self.slow.load(Relaxed) }
    }
}

#[test]
fn latency_is_local_to_batch_and_respects_budget() {
    let times = ResponseTimes::default();
    let policy = crate::ModelPolicy::default();
    let start = times.sample();
    times.record(policy, Some(Duration::from_secs(policy.first_secs / 2)), Duration::from_secs(90));
    assert!(!times.sample().sustained_since(start));
    times.record(policy, None, Duration::from_secs(policy.summary_secs));
    assert!(times.sample().sustained_since(start));
    let next = times.sample();
    times.record(policy, Some(Duration::ZERO), Duration::ZERO);
    times.record(policy, None, Duration::from_secs(policy.summary_secs));
    assert!(!times.sample().sustained_since(next));
}

pub(super) struct BudgetedProvider<'a, P, H> {
    response_times: ResponseTimes,
    context_window: Option<u32>,
    inner: &'a P,
    host: &'a H,
    limit: Option<u64>,
    routes: Vec<(crate::AgentRole, Self)>,
    remaining: std::sync::Arc<Mutex<u64>>,
    checkpoint: Option<(PathBuf, Option<u64>)>,
    deadline: Option<Instant>,
    denied: std::sync::Arc<AtomicBool>,
}

#[derive(Serialize, Deserialize)]
struct Checkpoint {
    remaining: u64,
    deadline_ms: Option<u64>,
}

fn unix_ms() -> Result<u64, String> {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_millis(),
    )
    .map_err(|e| e.to_string())
}

impl<'a, P: Provider, H: Host> BudgetedProvider<'a, P, H> {
    pub(super) fn new(
        inner: &'a P,
        host: &'a H,
        budget: Option<Budget>,
        context_window: Option<u32>,
        recovery_directory: Option<&Path>,
    ) -> Result<Self, String> {
        let path = recovery_directory
            .filter(|_| budget.is_some())
            .map(|dir| dir.join("budget"));
        let saved = path
            .as_deref()
            .map(background_recovery::load::<Checkpoint>)
            .transpose()?
            .flatten();
        let limit = budget.as_ref().and_then(|budget| budget.requests);
        let duration_ms = budget
            .and_then(|budget| budget.seconds)
            .map(|seconds| seconds * 1000);
        let now = duration_ms
            .map(|_| unix_ms())
            .transpose()?
            .unwrap_or_default();
        let checkpoint = match saved {
            Some(saved) => saved,
            None => {
                // Older workers recorded requests and start time in the usage journal.
                let usage = path.as_ref().and_then(|_| inner.runtime_usage());
                let started = usage
                    .as_ref()
                    .and_then(|usage| usage.started_at_ms)
                    .unwrap_or(now)
                    .min(now);
                let initial = Checkpoint {
                    remaining: limit
                        .unwrap_or_default()
                        .saturating_sub(usage.map_or(0, |usage| usage.attempts)),
                    deadline_ms: duration_ms.map(|duration| started.saturating_add(duration)),
                };
                if let Some(path) = &path {
                    background_recovery::replace(path, &initial)?;
                }
                initial
            }
        };
        let deadline = match (duration_ms, checkpoint.deadline_ms) {
            (Some(duration), Some(deadline)) => Some(
                Instant::now() + Duration::from_millis(deadline.saturating_sub(now).min(duration)),
            ),
            (None, None) => None,
            _ => return Err("The time limit differs from the saved background budget.".into()),
        };
        let mut root = Self {
            response_times: ResponseTimes::default(),
            routes: Vec::new(),
            context_window,
            inner,
            host,
            limit,
            remaining: Mutex::new(checkpoint.remaining.min(limit.unwrap_or_default())).into(),
            deadline,
            checkpoint: path.map(|path| (path, checkpoint.deadline_ms)),
            denied: AtomicBool::new(false).into(),
        };
        // Children have independent contexts but consume the same turn budget.
        use crate::AgentRole::*;
        for role in [Explorer, Editor, Local, Verifier] {
            if let Some(child) = inner.agent_provider(role) {
                root.routes.push((role, Self {
                    response_times: ResponseTimes::default(),
                    inner: child, host, limit, deadline, routes: Vec::new(),
                    context_window: child.context_window(),
                    checkpoint: root.checkpoint.clone(),
                    remaining: root.remaining.clone(),
                    denied: root.denied.clone(),
                }));
            }
        }
        Ok(root)
    }

    pub(super) fn response_sample(&self) -> Sample {
        self.response_times.sample()
    }

    pub(super) fn time_remaining(&self) -> Option<Duration> {
        self.deadline
            .map(|deadline| deadline.saturating_duration_since(Instant::now()))
    }

    pub(super) fn exhausted(&self) -> bool {
        self.remaining() == Some(0) || self.time_remaining().is_some_and(|time| time.is_zero())
    }

    pub(super) fn remaining(&self) -> Option<u64> {
        self.limit
            .map(|_| *self.remaining.lock().expect("request budget"))
    }

    pub(super) fn denied(&self) -> bool {
        self.denied.load(Relaxed)
    }

    pub(super) fn report(&self) {
        if let Some((limit, remaining)) = self.limit.zip(self.remaining()) {
            self.host.emit(Event::ModelBudget { remaining, limit });
        }
    }

    pub(super) fn pause_reason(&self) -> &'static str {
        if self.remaining() == Some(0) {
            "requests"
        } else {
            "time"
        }
    }

    fn reserve(&self) -> Result<(), String> {
        let Some(limit) = self.limit else {
            if self.exhausted() {
                self.denied.store(true, Relaxed);
                return Err(LIMIT_REACHED.into());
            }
            return Ok(());
        };
        let mut remaining = self.remaining.lock().expect("request budget");
        if *remaining == 0 || self.time_remaining().is_some_and(|time| time.is_zero()) {
            self.denied.store(true, Relaxed);
            return Err(LIMIT_REACHED.into());
        }
        let next = *remaining - 1;
        if let Some((path, deadline_ms)) = &self.checkpoint {
            background_recovery::replace(
                path,
                &Checkpoint {
                    remaining: next,
                    deadline_ms: *deadline_ms,
                },
            )?;
        }
        *remaining = next;
        self.host.emit(Event::ModelBudget {
            remaining: next,
            limit,
        });
        Ok(())
    }
}

impl<P: Provider, H: Host> Provider for BudgetedProvider<'_, P, H> {
    fn agent_provider(&self, role: crate::AgentRole) -> Option<&Self> {
        self.routes.iter().find(|(key, _)| *key == role).map(|(_, child)| child)
    }

    fn model_policy(&self) -> crate::ModelPolicy { self.inner.model_policy() }
    fn model_id(&self) -> &str { self.inner.model_id() }
    fn context_window(&self) -> Option<u32> { self.context_window }

    fn runtime_usage(&self) -> Option<RuntimeUsage> {
        self.inner.runtime_usage()
    }

    fn record_child_tool(&self, status: ToolStatus) {
        self.inner.record_child_tool(status);
    }

    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        on_text: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        self.reserve()?;
        self.inner.complete(history, tools, on_text).await
    }

    async fn complete_streaming(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        on_delta: impl FnMut(ProviderDelta<'_>) + Send,
    ) -> Result<Reply, String> {
        self.reserve()?;
        let start = tokio::time::Instant::now();
        let mut first = None;
        let mut on_delta = on_delta;
        let reply = self.inner.complete_streaming(history, tools, |delta| {
            if first.is_none() && match &delta {
                ProviderDelta::Text(s) | ProviderDelta::Reasoning(s) => !s.is_empty(),
                ProviderDelta::ToolInput { name, part, .. } => !name.is_empty() || !part.is_empty(),
            } {
                first = Some(start.elapsed());
            }
            on_delta(delta);
        }).await?;
        if !tools.is_empty() {
            self.response_times.record(self.model_policy(), first, start.elapsed());
        }
        Ok(reply)
    }
}

pub(super) fn pause_notice(prompt: &str) -> &'static str {
    if prompt.chars().any(|ch| matches!(ch, 'А'..='я' | 'Ё' | 'ё')) {
        "Достигнут заданный бюджет работы модели. Прогресс сохранён. Продолжите задачу новым сообщением и при необходимости укажите новый лимит."
    } else {
        "The model budget was reached. Progress is saved. Send a new message to continue, with a new budget if needed."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_recognizes_resume_under_the_same_budget_as_the_runtime() {
        assert_eq!(task_prompt("/budget 12 60s\n/resume fresh").unwrap(), "/resume fresh");
        assert_eq!(task_prompt("plain request").unwrap(), "plain request");
        assert!(task_prompt("/budget 0\n/resume").is_err());
    }

    #[test]
    fn time_only_budget_has_no_request_cap() {
        let mut prompt = "/budget 600s\nReview the task.".to_owned();
        let budget = take_from_prompt(&mut prompt).unwrap().unwrap();
        assert_eq!(budget.requests, None);
        assert_eq!(budget.seconds, Some(600));
        assert_eq!(prompt, "Review the task.");
        for limits in ["0s", "86401s", "600s 1", ""] {
            assert!(take_from_prompt(&mut format!("/budget {limits}\nReview")).is_err());
        }
    }
}
