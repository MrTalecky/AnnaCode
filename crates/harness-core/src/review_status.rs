use super::{Context, LazyLock, Message, Regex, ToolSpec, request_tokens};

// Standalone status questions only. Mixed requests, edits and continuations must
// keep normal Code context, including all evidence needed for completion.
pub(crate) fn asks_review_status(prompt: &str) -> bool {
    static ASK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
        r"(?ix)^\s*(?:(?:ну|так|окей|ок|хорошо|получается|что|всё|все|ok|okay)[\s,\.]+)*",
        r"(?:(?:(?:ты\s+)?(?:(?:все|всё|последние|изменения|коммиты)\s+)*запушил(?:\s+которые\s+нужно)?",
        r"|did\s+you\s+push(?:\s+(?:everything|all|the|latest|changes|commits))*)\s*\?[\s,]*(?:и\s+|and\s+)?)?",
        r"(?:(?:как\s+(?:там|дела\s+с)|что\s+(?:с|по)|(?:какой\s+)?статус|проверь\s+статус",
        r"|(?:what's|what\s+is|check)\s+(?:the\s+)?status\s+of|how(?:'s|\s+is))[\s,]+(?:the\s+)?",
        r"(?:mr|pr|merge\s+request|pull\s+request)(?:\s*[!\#]?\d+)?",
        r"|(?:mr|pr)(?:\s*[!\#]?\d+)?\s+status)[?.!\s]*$"
    )).unwrap()
    });
    prompt.len() <= 512 && ASK.is_match(prompt)
}

impl Context {
    // Request-only view. Never checkpoint this or change persisted message IDs.
    // Apply the usual workspace, checkpoint and preview rules first. Once this
    // turn itself has been compacted, let ordinary compaction own its evidence.
    pub(crate) fn review_status_view(
        &self,
        messages: &[Message],
        prior: usize,
        tools: &[ToolSpec],
    ) -> Option<Vec<Message>> {
        if self.checkpoint.as_ref().is_some_and(|c| c.covered > prior) {
            return None;
        }
        let projected = self.project(messages);
        let all = projected.as_deref().unwrap_or(messages);
        let split = all
            .len()
            .checked_sub(messages.len().checked_sub(prior + 1)?)?;
        let (old, current) = all.split_at(split);
        let original_size = request_tokens(old);
        let Message::User(question) = current.first()? else {
            return None;
        };
        // An explicitly numbered review may require details from older calls.
        if original_size < 8_000
            || !asks_review_status(question)
            || question.contains(|ch: char| ch.is_ascii_digit())
        {
            return None;
        }
        static TARGET: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)(?:/merge_requests/|/pull/|(?:\bmr|\bpr)\s*[#!]?|!)\d+\b").unwrap()
        });
        let mut view = Vec::new();
        for message in old {
            match message {
                Message::Tool { .. } => continue,
                Message::Assistant(r) if !r.calls.is_empty() => continue,
                Message::UserWithFiles { .. } => return None,
                _ => view.push(message.clone()),
            }
        }
        // Do not lose the referent of "that MR" if it only appeared in a tool.
        if !matches!(old.last(), Some(Message::Assistant(r)) if r.calls.is_empty()
            && TARGET.is_match(&r.text))
        {
            return None;
        }
        if request_tokens(&view) + 4_000 > original_size {
            return None;
        }
        let Message::System(system) = view.first_mut()? else {
            return None;
        };
        system.push_str("\nThis is a status check only. Earlier tool exchanges are omitted. Use the review identifier from the current question. Only if omitted, resolve it from the previous answer. Verify current remote status. Check push state separately only when explicitly asked. For a routed connector select a new route_source with operation read, then consult its mcp_tools result before mcp_call. If access is unavailable, state what remains unverified. Do not push, merge, edit, or restart checks.");
        view.extend_from_slice(current);
        (self.estimate_request(&view, tools) <= self.window - self.window / 4).then_some(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ContextCheckpoint, Reply, ToolCall};

    #[test]
    fn only_status_questions() {
        for s in [
            "Так окей, получается что все ок. \nТы все последние изменения запушил которые нужно? И как там, MR?",
            "Статус MR !17?",
            "Что с PR?",
            "What's the status of the PR?",
        ] {
            assert!(asks_review_status(s), "{s}");
        }
        for s in [
            "готовь к мержу",
            "/resume",
            "Статус MR и запуши",
            "merge PR",
            "Что с MR? Сними Draft",
            "MR status and fix CI",
        ] {
            assert!(!asks_review_status(s), "{s}");
        }
    }

    #[test]
    fn checkpoint_boundary_and_fresh_call_pairs_survive() {
        let reply = |id: &str| {
            Message::Assistant(Reply {
                calls: vec![ToolCall {
                    id: id.into(),
                    name: "mcp_call".into(),
                    arguments: "{}".into(),
                }],
                ..Default::default()
            })
        };
        let mut history = vec![
            Message::User("previous workspace".into()),
            Message::Assistant(Reply {
                text: "previous reply".into(),
                ..Default::default()
            }),
            Message::User("keep scope".into()),
            reply("past"),
            Message::Tool {
                id: "past".into(),
                result: "irrelevant".repeat(35000),
            },
            Message::Assistant(Reply {
                text: "MR !72".into(),
                ..Default::default()
            }),
        ];
        let checkpoint: ContextCheckpoint = serde_json::from_value(
            serde_json::json!({"summary":"scoped handoff","covered":2,"fresh_from":1}),
        )
        .unwrap();
        let ctx = Context::new(Some(64000), Some(checkpoint), &history, 1);
        let prior = history.len();
        let mut msgs = vec![Message::System("instructions".into())];
        msgs.append(&mut history);
        msgs.extend([
            Message::User("Как там MR?".into()),
            reply("fresh"),
            Message::Tool {
                id: "fresh".into(),
                result: "open".into(),
            },
        ]);
        let view = ctx.review_status_view(&msgs, prior, &[]).unwrap();
        let serialized = serde_json::to_string(&view).unwrap();
        assert!(serialized.contains("scoped handoff") && serialized.contains("keep scope"));
        assert!(!serialized.contains("previous workspace") && !serialized.contains("irrelevant"));
        assert_eq!(
            serde_json::to_value(&view[view.len() - 3..]).unwrap(),
            serde_json::to_value(&msgs[prior + 1..]).unwrap()
        );
        assert_eq!(ctx.checkpoint().unwrap().covered_messages(&msgs[1..]), 2);
        let ctx = Context::new(Some(64000), None, &msgs[1..=prior], 0);
        msgs[prior + 1] = Message::User("Статус MR !17?".into());
        assert!(ctx.review_status_view(&msgs, prior, &[]).is_none());
        msgs[prior + 1] = Message::User("Как там MR?".into());
        msgs[prior] = Message::Assistant(Reply {
            text: "Read the tool receipt.".into(),
            ..Default::default()
        });
        assert!(ctx.review_status_view(&msgs, prior, &[]).is_none());
    }
}
