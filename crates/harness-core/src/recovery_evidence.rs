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
    let mut unittest_method = None;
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
        // Python unittest prints "FAIL: method (module.Class.method)".
        if let Some(case) = line.strip_prefix("FAIL: ").or_else(|| line.strip_prefix("ERROR: "))
            && let Some((method, qualified)) = case.split_once(" (")
            && let Some(name) = qualified.strip_suffix(')')
            && method.starts_with("test")
            && name.rsplit_once('.').is_some_and(|(_, last)| last == method)
            && name.len() <= 150
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"_.".contains(&c))
        {
            remember(format!("failed test {name}"));
            unittest_method = Some(method);
            // A unittest id is module.class.method. This is a relative
            // candidate for inspection, not proof that the file exists.
            if let Some(module) = name.rsplitn(3, '.').nth(2) {
                let candidate = format!("{}.py", module.replace('.', "/"));
                if crate::code_findings::safe(&candidate) {
                    remember(format!("possible test path: {candidate:?}"));
                }
            }
        }
        // Keep only the line number in the matching test frame. Tracebacks
        // may include absolute paths, private values and unrelated frames.
        if let Some(method) = unittest_method
            && line.starts_with("File \"")
            && let Some((_, suffix)) = line.rsplit_once("\", line ")
            && let Some((number, function)) = suffix.split_once(", in ")
            && function == method
            && let Ok(n @ 1..=1_000_000) = number.parse::<u32>()
        {
            remember(format!("test frame {method} line {n}"));
            unittest_method = None;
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
    if let Some(id) = v["id"].as_u64().or_else(||v["id"].as_str()?.parse::<u64>().ok())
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
