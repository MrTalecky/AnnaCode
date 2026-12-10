use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{Message, Provider, ProviderDelta, Reply, RuntimeUsage, ToolSpec, ToolStatus};

pub(super) const LIMIT_REACHED: &str = "The user-set model budget was reached.";

pub(super) struct Budget {
    requests: u64,
    seconds: Option<u64>,
}

pub(super) fn take_from_prompt(prompt: &mut String) -> Result<Option<Budget>, String> {
    let (line, body) = prompt.split_once('\n').unwrap_or((prompt, ""));
    let line = line.trim();
    let mut parts = line.split_whitespace();
    if parts.next() != Some("/budget") {
        return Ok(None);
    }
    let invalid = || {
        "Use /budget followed by 1–96 requests and optionally 1–86400 seconds (for example /budget 8 120s) on the first line. Put the task on the next line.".to_owned()
    };
    let requests = parts
        .next()
        .and_then(|part| part.parse::<u64>().ok())
        .filter(|value| (1..=96).contains(value))
        .ok_or_else(invalid)?;
    let seconds = parts
        .next()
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
    *prompt = body.trim_start().to_owned();
    Ok(Some(Budget { requests, seconds }))
}

pub(super) struct BudgetedProvider<'a, P> {
    inner: &'a P,
    limit: Option<u64>,
    attempts: AtomicU64,
    deadline: Option<Instant>,
    denied: AtomicBool,
}

impl<'a, P: Provider> BudgetedProvider<'a, P> {
    pub(super) fn new(inner: &'a P, budget: Option<Budget>, recovering: bool) -> Self {
        let saved = if recovering && budget.is_some() {
            inner.runtime_usage()
        } else {
            None
        };
        let attempts = saved.as_ref().map_or(0, |usage| usage.attempts);
        let deadline = budget
            .as_ref()
            .and_then(|budget| budget.seconds)
            .map(|seconds| {
                let elapsed = saved
                    .and_then(|usage| usage.started_at_ms)
                    .and_then(|started| {
                        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
                        u64::try_from(now.as_millis())
                            .ok()?
                            .checked_sub(started)
                            .map(Duration::from_millis)
                    })
                    .unwrap_or_default();
                Instant::now() + Duration::from_secs(seconds).saturating_sub(elapsed)
            });
        Self {
            inner,
            limit: budget.map(|budget| budget.requests),
            attempts: AtomicU64::new(attempts),
            deadline,
            denied: AtomicBool::new(false),
        }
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
            .map(|limit| limit.saturating_sub(self.attempts.load(Relaxed)))
    }

    pub(super) fn denied(&self) -> bool {
        self.denied.load(Relaxed)
    }

    fn reserve(&self) -> Result<(), String> {
        if let Some(limit) = self.limit
            && (self.exhausted()
                || self
                    .attempts
                    .fetch_update(Relaxed, Relaxed, |used| (used < limit).then(|| used + 1))
                    .is_err())
        {
            self.denied.store(true, Relaxed);
            return Err(LIMIT_REACHED.into());
        }
        Ok(())
    }
}

impl<P: Provider> Provider for BudgetedProvider<'_, P> {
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
        self.inner
            .complete_streaming(history, tools, on_delta)
            .await
    }
}

pub(super) fn pause_notice(prompt: &str) -> &'static str {
    if prompt.chars().any(|ch| matches!(ch, 'А'..='я' | 'Ё' | 'ё')) {
        "Достигнут заданный бюджет работы модели. Прогресс сохранён. Продолжите задачу новым сообщением и при необходимости укажите новый лимит."
    } else {
        "The model budget was reached. Progress is saved. Send a new message to continue, with a new budget if needed."
    }
}
