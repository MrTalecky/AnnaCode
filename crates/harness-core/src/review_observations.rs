//! Evidence from tool replies, separate from workspace verification and user claims.
use crate::Message;
use serde_json::{Value, json};

fn user(m: &Message) -> Option<&str> {
    match m {
        Message::User(t) | Message::UserWithFiles { text: t, .. } => Some(t),
        _ => None,
    }
}

fn excerpt(s: &str, limit: usize) -> Value {
    if s.len() <= limit {
        return json!(s);
    }
    let end = s.floor_char_boundary(limit * 2 / 3);
    let tail = s.ceil_char_boundary(s.len() - limit / 3);
    json!({"prefix":&s[..end],"suffix":&s[tail..],"omitted_bytes":tail-end})
}

pub(crate) fn resuming(text: &str) -> bool {
    crate::code_resume_request(text)
        || ["/resume fresh", "/resume standard"]
            .iter()
            .any(|s| text.trim().eq_ignore_ascii_case(s))
}

fn scope(messages: &[Message], original: Option<&str>) -> Option<(usize, usize)> {
    let Some(last) = messages.iter().rposition(|m| user(m).is_some()) else {
        return None;
    };
    let mut start = last;
    if let Some(task) = original
        && matches!(&messages[last],Message::User(t) if resuming(t))
    {
        for i in (0..last).rev() {
            if let Some(text) = user(&messages[i]) {
                if text == task {
                    start = i;
                    break;
                }
                // Journal status is a side turn. Never cross an attached
                // request, a tool-using turn, or an unrelated user goal.
                if matches!(&messages[i], Message::User(_))
                    && crate::code_status_request(text)
                    && matches!(messages.get(i+1), Some(Message::Assistant(r)) if r.calls.is_empty())
                    && messages.get(i + 2).and_then(user).is_some()
                {
                    continue;
                }
                if !resuming(text) {
                    break;
                }
            }
        }
    }
    Some((start, last))
}

fn successful_connector(result: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(result) else {
        return false;
    };
    v["isError"] != true
        && v["error"].is_null()
        && (v["content"].is_array() || !v["structuredContent"].is_null())
}

pub(crate) fn local_reference(request: &str) -> bool {
    request
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| {
            matches!(
                w,
                "git" | "checkout" | "workspace" | "locally" | "local" | "head"
            ) || w.starts_with("локальн")
        })
}

// Focus only the immediate follow-up to a successful connector-only batch.
// Local checks return after any other response, including a tool-load request.
pub(crate) fn connector_followup(messages: &[Message], request: &str) -> bool {
    if local_reference(request) {
        return false;
    }
    let Some(i) = messages
        .iter()
        .rposition(|m| !matches!(m, Message::Tool { .. }))
    else {
        return false;
    };
    let Message::Assistant(r) = &messages[i] else {
        return false;
    };
    let results = &messages[i + 1..];
    !r.calls.is_empty()
        && results.len() == r.calls.len()
        && r.calls.iter().zip(results).all(|(call, msg)| {
            let Message::Tool { id, result } = msg else {
                return false;
            };
            id == &call.id
                && match call.name.as_str() {
                    "mcp_call" => successful_connector(result),
                    crate::routing::CATALOG => {
                        serde_json::from_str::<Value>(result).is_ok_and(|v| {
                            v["next_action"]["tool"] == "route_source"
                                && v["next_action"]["source"] == "user_data"
                        })
                    }
                    "mcp_tools" => serde_json::from_str::<Value>(result).is_ok_and(|v| {
                        v["error"].is_null()
                            && v["isError"] != true
                            && v["tools"].as_array().is_some_and(|a| !a.is_empty())
                    }),
                    _ => false,
                }
        })
}

// Reject exact replays on a write route, including after a journal resume.
// A new explicit request establishes a new boundary.
pub(crate) fn duplicate_write(
    messages: &[Message],
    original: Option<&str>,
    call: &crate::ToolCall,
) -> bool {
    let Some((start, _)) = scope(messages, original) else {
        return false;
    };
    let Ok(new) = serde_json::from_str::<Value>(&call.arguments) else {
        return false;
    };
    for (i, m) in messages.iter().enumerate().skip(start) {
        let Message::Assistant(r) = m else { continue };
        for (c, m) in r.calls.iter().zip(&messages[i + 1..]) {
            let Message::Tool { id, result } = m else {
                continue;
            };
            if c.name != "mcp_call" || c.id != *id {
                continue;
            }
            let Ok(old) = serde_json::from_str::<Value>(&c.arguments) else {
                continue;
            };
            if ["server", "name", "arguments"]
                .iter()
                .all(|k| old[*k] == new[*k])
                && successful_connector(result)
            {
                return true;
            }
        }
    }
    false
}

pub(crate) fn collect(messages: &[Message], original: Option<&str>) -> Vec<Value> {
    let Some((start, last)) = scope(messages, original) else {
        return vec![];
    };
    let mut rows = Vec::new();
    // Packet-local equality only. Never copy raw request bodies, credentials
    // or stable hashes of low-entropy parameters into the reviewer context.
    let mut bindings = std::collections::HashMap::new();
    let mut budget = 12000;
    let mut seen = std::collections::HashSet::new();
    for i in (start..messages.len()).rev() {
        let Message::Assistant(reply) = &messages[i] else {
            continue;
        };
        for (call, msg) in reply.calls.iter().zip(&messages[i + 1..]).rev() {
            let Message::Tool { id, result } = msg else {
                continue;
            };
            if id != &call.id || result.starts_with("Tool error:") || result.trim().is_empty() {
                continue;
            }
            let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
                continue;
            };
            if !matches!(call.name.as_str(), "run_check" | "mcp_call") {
                continue;
            }
            let mut key = args.clone();
            if call.name == "mcp_call"
                && let Some(map) = key.as_object_mut()
            {
                map.remove("route_id");
            }
            if !seen.insert((call.name.as_str(), key.to_string(), result.as_str())) {
                continue;
            }
            let mut row = match call.name.as_str() {
                "mcp_call" => {
                    if !successful_connector(result) {
                        continue;
                    }
                    let (Some(server), Some(name)) =
                        (args["server"].as_str(), args["name"].as_str())
                    else {
                        continue;
                    };
                    if server.len() + name.len() > 512 {
                        continue;
                    }
                    let next = bindings.len() + 1;
                    let group = bindings.entry(key.to_string()).or_insert(next);
                    json!({"server":server,"tool":name,"request_group":*group,
                        "target_binding":"response only","response":excerpt(result,3500)})
                }
                "run_check" if result.starts_with("exit status: 0\n") => {
                    json!({"command":excerpt(&call.arguments,500),"output":excerpt(result,1000)})
                }
                _ => continue,
            };
            row["prior_turn"] = json!(i < last);
            row["call_id"] = excerpt(id, 128);
            let bytes = row.to_string().len();
            if bytes > budget {
                break;
            }
            budget -= bytes;
            rows.push(row);
            if rows.len() == 8 {
                break;
            }
        }
        if rows.len() == 8 || budget < 256 {
            break;
        }
    }
    rows.reverse();
    rows
}

// Route handles expire on every user boundary. Keep original history intact for
// review; project only the data that remains actionable into the worker request.
pub(crate) fn project(request: &mut [Message]) {
    let Some(last) = request.iter().rposition(|m| user(m).is_some()) else {
        return;
    };
    let mut names = std::collections::HashMap::new();
    let mut seen = std::collections::HashMap::new();
    let mut redundant = Vec::new();
    for (i, msg) in request.iter_mut().enumerate() {
        match msg {
            Message::Assistant(r) => {
                names.clear();
                for c in &mut r.calls {
                    if matches!(
                        c.name.as_str(),
                        "route_source" | "catalog_capabilities" | "mcp_tools" | "mcp_call"
                    ) {
                        if i < last
                            && let Ok(mut args) = serde_json::from_str::<Value>(&c.arguments)
                            && let Some(map) = args.as_object_mut()
                            && map.remove("route_id").is_some()
                        {
                            c.arguments = args.to_string();
                        }
                        names.insert(c.id.clone(), (c.name.clone(), c.arguments.clone()));
                    }
                }
            }
            Message::Tool { id, result } if !result.starts_with("Tool error:") => {
                let Some((name, arguments)) = names.remove(id) else {
                    continue;
                };
                if i < last && name != "mcp_call" {
                    *result="Expired discovery. Select a current route before access. Never replay a write.".into();
                } else if name == "mcp_call" && result.len() > 900 {
                    // Keep the latest full reply, especially the first read
                    // after a write whose receipt returned the same content.
                    if let Some(prev) = seen.insert((arguments, result.clone()), i) {
                        redundant.push((prev, id.clone()));
                    }
                }
            }
            Message::User(_) | Message::UserWithFiles { .. } => {
                names.clear();
                seen.clear();
            }
            _ => {}
        }
    }
    for (index, latest) in redundant {
        if let Message::Tool { result, .. } = &mut request[index] {
            *result = format!("Earlier reply identical to later call {latest}.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Reply, ToolCall};
    fn pair(name: &str, id: &str, arguments: Value, result: &str) -> [Message; 2] {
        [
            Message::Assistant(Reply {
                calls: vec![ToolCall {
                    id: id.into(),
                    name: name.into(),
                    arguments: arguments.to_string(),
                }],
                ..Default::default()
            }),
            Message::Tool {
                id: id.into(),
                result: result.into(),
            },
        ]
    }
    fn args() -> Value {
        json!({"server":"calendar","name":"schedule","arguments":{"day":12},"route_id":"source-3"})
    }
    #[test]
    fn connector_focus_ends_on_error_local_request_or_next_action() {
        let catalog = |result| pair("catalog_capabilities", "catalog", json!({}), result);
        assert!(connector_followup(
            &catalog(r#"{"next_action":{"tool":"route_source","source":"user_data"}}"#),
            "List notes"
        ));
        assert!(!connector_followup(
            &catalog(r#"{"capabilities":[]}"#),
            "List notes"
        ));
        assert!(!connector_followup(
            &catalog(r#"{"capabilities":[{"enabled":false}]}"#),
            "List notes"
        ));
        assert!(!connector_followup(
            &catalog(r#"{"next_action":{"tool":"route_source","source":"public_web"}}"#),
            "List notes"
        ));
        let mut m = pair("mcp_call", "a", args(), r#"{"content":[]}"#).to_vec();
        assert!(connector_followup(&m, "Confirm the booking"));
        assert!(!connector_followup(&m, "Check local changes too"));
        assert!(!connector_followup(&m, "Сверь локальную версию"));
        m.extend(pair("load_tools", "b", args(), "ok"));
        assert!(!connector_followup(&m, "Confirm the booking"));
        m.extend(pair(
            "mcp_call",
            "c",
            args(),
            r#"{"content":[],"isError":true}"#,
        ));
        assert!(!connector_followup(&m, "Confirm the booking"));
    }
    #[test]
    fn proof_survives_only_a_bound_continuation() {
        let mut m = vec![Message::User("book".into())];
        m.extend(pair(
            "mcp_call",
            "a",
            args(),
            r#"{"content":[{"text":"reserved"}]}"#,
        ));
        m.extend(pair(
            "run_check",
            "b",
            json!({"program":"git"}),
            "exit status: 0\nabc",
        ));
        m.push(Message::User("status".into()));
        m.push(Message::Assistant(Reply {
            text: "pending".into(),
            ..Default::default()
        }));
        m.push(Message::User("/RESUME fresh".into()));
        m.push(Message::User("/resume Standard".into()));
        m.push(Message::User("continue".into()));
        assert!(collect(&m, None).is_empty());
        let items = collect(&m, Some("book"));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["prior_turn"], true);
        assert_eq!(items[1]["output"], "exit status: 0\nabc");
        let mut change = args();
        change["route_id"] = json!("source-7");
        let mut c = ToolCall {
            id: "again".into(),
            name: "mcp_call".into(),
            arguments: change.to_string(),
        };
        assert!(duplicate_write(&m, Some("book"), &c));
        let mut unrelated = m.clone();
        unrelated.insert(5, Message::User("new assignment".into()));
        assert!(!duplicate_write(&unrelated, Some("book"), &c));
        assert!(collect(&unrelated, Some("book")).is_empty());
        change["arguments"]["day"] = json!(13);
        c.arguments = change.to_string();
        assert!(!duplicate_write(&m, Some("book"), &c));
        m.push(Message::User("different task".into()));
        m.push(Message::User("continue".into()));
        assert!(collect(&m, Some("book")).is_empty());
    }
    #[test]
    fn ignore_failed_mismatched_and_discovery_results() {
        let mut m = vec![Message::User("status".into())];
        m.extend(pair("mcp_tools", "s", args(), r#"{"content":[]}"#));
        m.extend(pair(
            "mcp_call",
            "e",
            args(),
            r#"{"isError":true,"content":[]}"#,
        ));
        m.extend(pair(
            "run_check",
            "f",
            json!({}),
            "Tool error: exit status: 1",
        ));
        let mut other = pair("mcp_call", "x", args(), r#"{"content":[]}"#);
        if let Message::Tool { id, .. } = &mut other[1] {
            *id = "wrong".into()
        }
        m.extend(other);
        assert!(collect(&m, None).is_empty());
    }
    #[test]
    fn repeated_reads_do_not_evict_distinct_receipts() {
        let mut m = vec![Message::User("book".into())];
        m.extend(pair(
            "mcp_call",
            "write",
            args(),
            r#"{"content":[{"text":"ok"}]}"#,
        ));
        let text = json!({"content":[{"text":"x".repeat(5000)}]}).to_string();
        for n in 0..15 {
            let mut a = args();
            a["name"] = json!("lookup");
            a["route_id"] = json!(format!("source-{n}"));
            a["arguments"]["day"] = json!(n % 2);
            m.extend(pair("mcp_call", &format!("read-{n}"), a, &text));
        }
        let rows = collect(&m, None);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["call_id"], "write");
        assert_eq!(rows[2]["call_id"], "read-14");
        assert_ne!(rows[1]["request_group"], rows[2]["request_group"]);
        assert_eq!(rows[1]["target_binding"], "response only");
        assert!(!rows[1].to_string().contains("day"));
    }
    #[test]
    fn read_back_matching_write_receipt_stays_complete() {
        let mut m = vec![Message::User("book".into())];
        let text = json!({"content":[{"text":"x".repeat(1500)}]}).to_string();
        m.extend(pair("mcp_call", "write", args(), &text));
        let mut read = args();
        read["name"] = json!("lookup");
        m.extend(pair("mcp_call", "read", read, &text));
        project(&mut m);
        for i in [2, 4] {
            assert!(matches!(&m[i],Message::Tool{result,..} if result==&text));
        }
    }

    #[test]
    fn bounded_projection_keeps_the_original_and_latest_state() {
        let mut m = vec![Message::User("status".into())];
        let text = json!({"content":[{"text":"Я".repeat(4000)}]}).to_string();
        m.extend(pair("mcp_call", "first", args(), &text));
        m.extend(pair("mcp_call", "second", args(), &text));
        m.extend(pair(
            "mcp_call",
            "last",
            args(),
            r#"{"content":[{"text":"changed"}]}"#,
        ));
        let mut p = m.clone();
        project(&mut p);
        assert!(
            matches!(&p[2],Message::Tool{result,..} if result.contains("second") && result.len()<100)
        );
        assert!(matches!(&p[4],Message::Tool{result,..} if result==&text));
        assert!(matches!(&m[4],Message::Tool{result,..} if result==&text));
        let evidence = collect(&m, None);
        assert_eq!(evidence.last().unwrap()["call_id"], "last");
        assert!(evidence[0]["response"]["omitted_bytes"].is_number());
    }
}
