use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct ResponseUsage {
    pub reported_model: Option<String>,
    pub input_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub openrouter_cost: Option<f64>,
    pub rate_limits: Option<RateLimits>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct RateLimits {
    pub requests: Option<u64>,
    pub requests_remaining: Option<u64>,
    pub tokens: Option<u64>,
    pub tokens_remaining: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requests_reset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_reset: Option<String>,
}

impl RateLimits {
    fn parse(headers: &HeaderMap, names: [&str; 4], resets: [&str; 2]) -> Option<Self> {
        let [requests, requests_remaining, tokens, tokens_remaining] =
            names.map(|name| headers.get(name)?.to_str().ok()?.parse::<u64>().ok());
        let [requests_reset, tokens_reset] = resets.map(|name| {
            let value = headers.get(name)?.to_str().ok()?;
            (!value.is_empty() && value.len() <= 48).then(|| value.to_owned())
        });
        if [requests, requests_remaining, tokens, tokens_remaining]
            .iter()
            .all(Option::is_none)
            && requests_reset.is_none() && tokens_reset.is_none()
        {
            return None;
        }
        Some(Self {
            requests,
            requests_remaining,
            tokens,
            tokens_remaining,
            requests_reset,
            tokens_reset,
        })
    }

    pub(crate) fn openai(headers: &HeaderMap) -> Option<Self> {
        Self::parse(
            headers,
            [
                "x-ratelimit-limit-requests",
                "x-ratelimit-remaining-requests",
                "x-ratelimit-limit-tokens",
                "x-ratelimit-remaining-tokens",
            ],
            ["x-ratelimit-reset-requests", "x-ratelimit-reset-tokens"],
        )
    }

    pub(crate) fn anthropic(headers: &HeaderMap) -> Option<Self> {
        Self::parse(
            headers,
            [
                "anthropic-ratelimit-requests-limit",
                "anthropic-ratelimit-requests-remaining",
                "anthropic-ratelimit-tokens-limit",
                "anthropic-ratelimit-tokens-remaining",
            ],
            ["anthropic-ratelimit-requests-reset", "anthropic-ratelimit-tokens-reset"],
        )
    }
}

impl ResponseUsage {
    pub(crate) fn observe_openai(&mut self, usage: &Value) {
        // Preserve an explicit zero and leave an absent counter unknown. Never
        // sum aliases or infer a provider hit from locally matching bytes.
        self.cache_read_tokens = usage["prompt_tokens_details"]["cached_tokens"].as_u64()
            .or_else(||usage["input_tokens_details"]["cached_tokens"].as_u64())
            .or_else(||usage["prompt_cache_hit_tokens"].as_u64())
            .or(self.cache_read_tokens);
        self.input_tokens = usage["prompt_tokens"].as_u64().or_else(||usage["input_tokens"].as_u64()).or(self.input_tokens);
        self.output_tokens = usage["completion_tokens"].as_u64().or_else(||usage["output_tokens"].as_u64()).or(self.output_tokens);
        self.openrouter_cost = usage["cost"].as_f64()
            .filter(|cost| cost.is_finite() && *cost >= 0.0)
            .or(self.openrouter_cost);
    }

    pub(crate) fn observe_anthropic(&mut self, usage: &Value) {
        // A stream can repeat or omit any cumulative counter. Recover the
        // previous uncached component before replacing the counters.
        let uncached = usage["input_tokens"].as_u64().or_else(|| {
            self.input_tokens?
                .checked_sub(self.cache_read_tokens.unwrap_or_default())?
                .checked_sub(self.cache_write_tokens.unwrap_or_default())
        });
        self.cache_read_tokens = usage["cache_read_input_tokens"].as_u64().or(self.cache_read_tokens);
        self.cache_write_tokens = usage["cache_creation_input_tokens"].as_u64().or(self.cache_write_tokens);
        self.input_tokens = uncached.and_then(|n| {
            n.checked_add(self.cache_write_tokens.unwrap_or_default())?
                .checked_add(self.cache_read_tokens.unwrap_or_default())
        });
        self.output_tokens = usage["output_tokens"].as_u64().or(self.output_tokens);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_cache_counters_are_snapshots_not_deltas() {
        let mut usage = ResponseUsage::default();
        usage.observe_anthropic(&serde_json::json!({"cache_read_input_tokens":20}));
        assert_eq!(usage.input_tokens, None);
        usage.observe_anthropic(&serde_json::json!({"input_tokens":7}));
        assert_eq!(usage.input_tokens, Some(27));
        usage.observe_anthropic(&serde_json::json!({"cache_creation_input_tokens":9}));
        usage.observe_anthropic(&serde_json::json!({"input_tokens":7}));
        assert_eq!(usage.input_tokens, Some(36));
        usage.observe_anthropic(&serde_json::json!({"cache_read_input_tokens":0}));
        assert_eq!(usage.input_tokens, Some(16));
        usage.observe_anthropic(&serde_json::json!({"input_tokens":u64::MAX}));
        assert_eq!(usage.input_tokens, None);
    }

    #[test]
    fn parses_reported_cost_and_ignores_invalid_values() {
        let mut usage = ResponseUsage::default();
        usage.observe_openai(&serde_json::json!({"cost":0.0125,"prompt_tokens":12}));
        assert_eq!(usage.openrouter_cost, Some(0.0125));
        usage.observe_openai(&serde_json::json!({"cost":-1}));
        assert_eq!(usage.openrouter_cost, Some(0.0125));
        let mut missing = ResponseUsage::default();
        missing.observe_openai(&serde_json::json!({"prompt_tokens":12}));
        assert_eq!(missing.openrouter_cost, None);
    }
}

#[test]
fn omitted_cache_metrics_are_not_zeroes() {
    let mut u = ResponseUsage::default();
    u.observe_openai(&serde_json::json!({"prompt_tokens": 5000}));
    assert_eq!((u.cache_read_tokens, u.openrouter_cost), (None, None));
    u.observe_openai(&serde_json::json!({"prompt_tokens_details":{"cached_tokens":4000}}));
    u.observe_openai(&serde_json::json!({"completion_tokens":12}));
    assert_eq!(u.cache_read_tokens, Some(4000));
    u.observe_openai(&serde_json::json!({"prompt_tokens_details":{"cached_tokens":0},"cost":0.0}));
    assert_eq!(
        (u.cache_read_tokens, u.openrouter_cost),
        (Some(0), Some(0.0))
    );
}
