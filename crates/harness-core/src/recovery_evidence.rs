// Keep only bounded, typed observations. Never persist output, URLs, credentials or arbitrary labels.
use serde_json::Value;
use std::collections::VecDeque;

pub(super) fn observe(facts: &mut VecDeque<String>, result: &str) {
    let mut remember = |fact: String| {
        facts.retain(|s| s != &fact);
        while facts.len() >= 10 {
            facts.pop_front();
        }
        facts.push_back(fact);
    };
    for line in result.lines().take(500) {
        let line = line.trim();
        if let Some(name) = line
            .strip_prefix("--- FAIL: ")
            .and_then(|s| s.split_whitespace().next())
            && name.starts_with("Test")
            && name.len() <= 100
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_/-".contains(&c))
        {
            remember(format!("failed test {name}"));
        }
        if line.starts_with("panic: test timed out after ") {
            remember("test timeout, cause unconfirmed".into());
        }
        if matches!(
            line,
            "linux/arm64" | "linux/amd64" | "darwin/arm64" | "darwin/amd64"
        ) {
            remember(format!("observed platform {line}"));
        }
    }
    if result.len() > 128 * 1024 {
        return;
    }
    let body = result.strip_prefix("exit status: 0\n").unwrap_or(result);
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        collect(&value, 0, &mut 80, &mut remember);
    }
}

fn collect(v: &Value, depth: usize, left: &mut usize, remember: &mut impl FnMut(String)) {
    if depth > 5 || *left == 0 {
        return;
    }
    *left -= 1;
    if let Some(items) = v.as_array() {
        for item in items.iter().take(16) {
            collect(item, depth + 1, left, remember);
        }
        return;
    }
    if let Some(id) = v["id"].as_u64()
        && let Some(
            status @ ("failed" | "success" | "running" | "pending" | "canceled" | "skipped"),
        ) = v["status"].as_str()
        && let Some(sha) = v["sha"].as_str().or_else(|| v["commit"]["id"].as_str())
        && (7..=64).contains(&sha.len())
        && sha.bytes().all(|b| b.is_ascii_hexdigit())
    {
        let kind = if v.get("stage").is_some() {
            "job"
        } else {
            "check"
        };
        remember(format!("{kind} {id} at {sha}: {status}"));
    }
    for key in [
        "content",
        "structuredContent",
        "result",
        "pipeline",
        "head_pipeline",
        "jobs",
        "data",
    ] {
        if let Some(child) = v.get(key) {
            collect(child, depth + 1, left, remember);
        }
    }
    if v["type"] == "text"
        && let Some(text) = v["text"].as_str()
        && let Ok(child) = serde_json::from_str::<Value>(text)
    {
        collect(&child, depth + 1, left, remember);
    }
}
