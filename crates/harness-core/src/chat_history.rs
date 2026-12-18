use crate::{Host, ToolCall, ToolSpec, ToolStatus, tool_result::ToolFailure};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_util::sync::CancellationToken;

pub(crate) const SEARCH: &str = "search_chat_history";
pub(crate) const READ: &str = "read_chat_history";
pub(crate) const RECENT: &str = "list_recent_chats";

pub(crate) fn comparing_chats(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    [
        "compare",
        "reconcile",
        "сравни",
        "сопостав",
        "сверь",
        "противореч",
        "conflict",
    ]
    .iter()
    .any(|cue| lower.contains(cue))
        && [
            "both chats",
            "two chats",
            "different chats",
            "оба чата",
            "обоих чат",
            "двух чат",
            "два чата",
            "разных чат",
            "обе переписки",
            "both conversations",
        ]
        .iter()
        .any(|cue| lower.contains(cue))
}

// A pair is safe to follow automatically only when each chat has one user hit.
// Never resolve an ambiguous page by arbitrarily selecting the newest snippet.
#[derive(Default)]
pub(crate) struct Comparison {
    targets: Vec<Original>,
    attempted: bool,
}

struct Original {
    chat: String,
    message: String,
    call: ToolCall,
    title: Option<String>,
    excerpt: Option<String>,
}

impl Comparison {
    pub fn observe_search(&mut self, result: &str, id: &str) {
        if !self.targets.is_empty() {
            return;
        }
        let Ok(data) = serde_json::from_str::<serde_json::Value>(result) else {
            return;
        };
        let Some(hits) = data["matches"].as_array() else {
            return;
        };
        if !data["next_offset"].is_null() {
            return;
        }
        let users: Vec<_> = hits
            .iter()
            .filter(|h| h["message"]["author"] == "user")
            .collect();
        let [a, b] = users.as_slice() else { return };
        if a["message"]["chat_id"] == b["message"]["chat_id"]
            || hits.iter().any(|h| {
                !users
                    .iter()
                    .any(|u| h["message"]["chat_id"] == u["message"]["chat_id"])
            })
        {
            return;
        }
        let mut targets = Vec::new();
        for (index, hit) in users.into_iter().enumerate() {
            let Some(call) = original_call(hit, &format!("{id}-{index}")) else {
                return;
            };
            let m = &hit["message"];
            let (Some(chat), Some(message)) = (m["chat_id"].as_str(), m["message_id"].as_str())
            else {
                return;
            };
            targets.push(Original {
                chat: chat.into(),
                message: message.into(),
                call,
                title: None,
                excerpt: None,
            });
        }
        self.targets = targets;
    }

    pub fn observe_read(&mut self, result: &str) {
        let Ok(data) = serde_json::from_str::<serde_json::Value>(result) else {
            return;
        };
        let Some(hits) = data["matches"].as_array() else {
            return;
        };
        for source in &mut self.targets {
            if let Some(m) = hits.iter().map(|h| &h["message"]).find(|m| {
                m["author"] == "user"
                    && m["chat_id"] == source.chat
                    && m["message_id"] == source.message
            }) {
                // Only complete, short originals can be used as verbatim evidence.
                source.excerpt = m["text"].as_str().filter(|s| {
                    data["next_offset"].is_null() && s.len() <= 512
                        && !s.starts_with('…') && !s.ends_with('…')
                        && !s.contains(['\n', '\r', '?'])
                }).map(str::to_owned);
                // Titles are untrusted metadata, never Markdown or part of the URL.
                source.title = Some(
                    m["chat_title"]
                        .as_str()
                        .unwrap_or_default()
                        .chars()
                        .take(64)
                        .map(|c| {
                            if c.is_alphanumeric() || c == '-' {
                                c
                            } else {
                                ' '
                            }
                        })
                        .collect::<String>()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" "),
                );
            }
        }
    }

    pub fn pending(&self) -> bool {
        self.targets.iter().any(|s| s.title.is_none())
    }

    pub fn verified_pair(&self) -> bool {
        self.targets.len() == 2 && !self.pending()
    }

    pub fn fallback(&mut self) -> Vec<ToolCall> {
        if self.attempted || !self.pending() {
            return vec![];
        }
        self.attempted = true;
        self.targets
            .iter()
            .filter(|s| s.title.is_none())
            .map(|s| s.call.clone())
            .collect()
    }

    // A verbose paraphrase can add causes absent from the source. When both
    // short originals identify the change explicitly, use the primary evidence.
    fn quoted_change(&self, prompt: &str, answer: &str, ru: bool) -> Option<String> {
        let normalize = |text: &str| text.to_lowercase().replace(['‐', '‑', '‒', '–', '−'], "-");
        let q = normalize(prompt);
        if !["что изменилось", "what changed"]
            .iter()
            .any(|cue| q.contains(cue))
            || [
                "почему",
                "объясни",
                "подроб",
                "причин",
                "why",
                "explain",
                "detail",
                "reason",
                "перевед",
                "translate",
                "таблиц",
                "table",
                "json",
            ]
            .iter()
            .any(|cue| q.contains(cue))
            || q.matches('?').count() > 1
        {
            return None;
        }
        let [a, b] = self.targets.as_slice() else {
            return None;
        };
        let one = a.excerpt.as_deref()?;
        let two = b.excerpt.as_deref()?;
        // A shared issue key may precede the decision. Match only an explicit
        // standalone assertion, never "I did not approve" or a quoted proposal.
        let statement = |text: &str| {
            let lower = normalize(text);
            if let Some((key, body)) = lower.split_once(". ")
                && let Some((prefix, number)) = key.split_once('-')
                && !prefix.is_empty()
                && prefix.bytes().all(|c| c.is_ascii_alphabetic())
                && !number.is_empty()
                && number.bytes().all(|c| c.is_ascii_digit())
                && q.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_'))
                    .any(|token| token == key)
            {
                return (key.to_owned(), body.to_owned());
            }
            (String::new(), lower)
        };
        let (key, left) = statement(one);
        let (other, right) = statement(two);
        if key != other || (key.is_empty() && !(answer.contains(one) && answer.contains(two))) {
            return None;
        }
        let correction = |s: &str| {
            [
                "исправляю ",
                "отменяю предыдущее решение",
                "поправка:",
                "correction:",
                "i am correcting ",
                "this supersedes ",
            ]
            .iter()
            .any(|cue| s.starts_with(cue))
        };
        let approval = |s: &str| {
            [
                "утверждаю ",
                "согласовано ",
                "принимаю ",
                "i approve ",
                "approved: ",
            ]
            .iter()
            .any(|cue| s.starts_with(cue))
        };
        let (old, first, new, second) = if approval(&left) && correction(&right) {
            (a, one, b, two)
        } else if approval(&right) && correction(&left) {
            (b, two, a, one)
        } else {
            return None;
        };
        let line = |source: &Original, label: &str, text: &str| {
            let escaped = text
                .replace('\\', "\\\\")
                .replace('[', "\\[")
                .replace('<', "&lt;")
                .replace('`', "\\`")
                .replace('*', "\\*")
                .replace('_', "\\_");
            format!(
                "[{label}](chat-history://{}/{}): «{escaped}»",
                source.chat, source.message
            )
        };
        let (before, after) = if ru {
            ("Исходное решение", "Поправка")
        } else {
            ("Original decision", "Correction")
        };
        Some(format!(
            "{}\n\n{}",
            line(old, before, first),
            line(new, after, second)
        ))
    }

    pub fn add_requested_links(&self, prompt: &str, text: &mut String, ru: bool) -> bool {
        if self.pending() || !wants_links(prompt) {
            return false;
        }
        if let Some(quoted) = self.quoted_change(prompt, text, ru) {
            *text = quoted;
            return true;
        }
        let mut links = Vec::new();
        for (i, source) in self.targets.iter().enumerate() {
            let url = format!("chat-history://{}/{}", source.chat, source.message);
            if text.contains(&format!("]({url})")) {
                continue;
            }
            let title = source.title.as_deref().unwrap_or_default();
            let label = if title.is_empty() {
                if ru { "Чат" } else { "Chat" }
            } else {
                title
            };
            links.push(format!("[{} · {label}]({url})", i + 1));
        }
        if links.is_empty() {
            return false;
        }
        text.push_str("\n\n");
        text.push_str(&links.join(" · "));
        true
    }
}

pub(crate) fn requires_original(prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    [
        "check the original conversation",
        "verify the original",
        "what did i approve",
        "what did we decide",
        "did i approve",
        "проверь исходный чат",
        "проверь исходное сообщение",
        "что мы решили",
        "что я утвердил",
        "утвердил ли я",
        "какую дату утвердили",
        "что согласовали",
        "что мы согласовали",
        "what was agreed",
        "what did i correct",
        "what did i change my mind about",
        "что я исправил",
        "на чём остановились",
        "на чем остановились",
        "какое решение приняли",
    ]
    .iter()
    .any(|phrase| prompt.contains(phrase))
}

pub(crate) fn has_messages(result: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(result)
        .ok()
        .and_then(|value| {
            value["matches"]
                .as_array()
                .map(|matches| !matches.is_empty())
        })
        .unwrap_or(false)
}

#[derive(Default)]
pub(crate) struct EmptySearchLimit {
    first_empty: Option<String>,
    retried: bool,
    pub(crate) key_retry: Option<ToolCall>,
}

impl EmptySearchLimit {
    fn topic(call: &ToolCall) -> String {
        serde_json::from_str::<serde_json::Value>(&call.arguments).ok()
            .and_then(|args| args["query"].as_str().map(|query| {
                query.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
            })).unwrap_or_default()
    }

    // Spend the single reformulation on an explicit shared identifier rather
    // than another literal AND query over words from a paraphrased question.
    pub(crate) fn reserve_key_retry(&mut self, call: &ToolCall, prompt: &str) {
        if self.first_empty.is_none() || self.retried {
            return;
        }
        let Ok(mut args) = serde_json::from_str::<serde_json::Value>(&call.arguments) else {
            return;
        };
        if args["offset"].as_u64().unwrap_or_default() != 0 {
            return;
        }
        let normalize = |s: &str| s.to_ascii_lowercase().replace(['‐','‑','‒','–','−'], "-");
        let delimiter = |c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_');
        let question = normalize(prompt);
        let mut keys = question.split(delimiter).filter(|token| {
            token.split_once('-').is_some_and(|(prefix, number)| {
                prefix.len() >= 2 && prefix.as_bytes()[0].is_ascii_alphabetic()
                    && prefix.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    && !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit())
            })
        });
        let Some(key) = keys.next() else { return };
        let query = normalize(&Self::topic(call));
        if keys.any(|other| other != key) || query == key || !query.split(delimiter).any(|s| s == key) {
            return;
        }
        // Keep author, chat and date restrictions exactly as requested.
        args["query"] = json!(key.to_ascii_uppercase());
        self.key_retry = Some(ToolCall {
            name: SEARCH.into(), id: format!("{}-key",call.id), arguments: args.to_string(),
        });
    }

    pub(crate) fn check(&self, call: &ToolCall) -> Result<(), ToolFailure> {
        if self.key_retry.is_some() {
            return Err("A scoped retry by the requested issue key is pending.".into());
        }
        if self.retried {
            return Err("The history search and its one reformulation returned no matches. Stop searching and report that the accessible history did not confirm the requested fact.".into());
        }
        if let Some(first) = &self.first_empty {
            let topic = Self::topic(call);
            if topic.is_empty() || &topic == first {
                return Err("The first history search returned no matches. Use at most one different, nonempty topic supported by the conversation, or report no matches now.".into());
            }
        }
        Ok(())
    }

    pub(crate) fn observe(&mut self, call: &ToolCall, result: &str) {
        if has_messages(result) {
            *self = Self::default();
        } else if self.first_empty.is_some() {
            self.retried = true;
        } else {
            self.first_empty = Some(Self::topic(call));
        }
    }
}

#[cfg(test)]
#[test]
fn empty_search_allows_only_one_distinct_nonempty_retry() {
    let search = |query| ToolCall {
        id: "history".into(),
        name: SEARCH.into(),
        arguments: json!({"query":query}).to_string(),
    };
    let mut limit = EmptySearchLimit::default();
    let first = search("Латунный Фонарь 6382");
    let retry = search("Латунный Фонарь");
    let empty = r#"{"matches":[]}"#;
    limit.observe(&first, empty);
    assert!(limit.check(&search("")).is_err());
    assert!(limit.check(&search("латунный  фонарь 6382")).is_err());
    assert!(limit.check(&retry).is_ok());
    limit.observe(&retry, empty);
    assert!(limit.check(&search("6382")).is_err());
}

pub(crate) fn likely_original(result: &str, id: &str) -> Option<ToolCall> {
    let value: serde_json::Value = serde_json::from_str(result).ok()?;
    let hits = value["matches"].as_array()?;
    let hit = match hits.as_slice() {
        [one] => one,
        _ if value["next_offset"].is_null() => {
            // Search snippets are navigation hints only. Prefer a unique user
            // original over assistant paraphrases in the same conversation.
            let mut users = hits.iter().filter(|h| h["message"]["author"] == "user");
            let one = users.next()?;
            if users.next().is_some() || hits.iter().any(|h|
                h["message"]["chat_id"] != one["message"]["chat_id"]) {
                return None;
            }
            one
        }
        _ => return None,
    };
    original_call(hit, id)
}

fn original_call(hit: &serde_json::Value, id: &str) -> Option<ToolCall> {
    let message = &hit["message"];
    let chat_id = message["chat_id"].as_str().filter(|id| valid_id(id))?;
    let message_id = message["message_id"].as_str().filter(|id| valid_id(id))?;
    Some(ToolCall {
        id: format!("history-read-{id}"),
        name: READ.into(),
        arguments: json!({"chat_id":chat_id,"message_id":message_id,"match_offset":message["match_offset"]}).to_string(),
    })
}

// Only author-labelled originals can establish who made a proposal.
pub(crate) fn deferred_proposal(result: &str, russian: bool) -> Option<String> {
    let data: serde_json::Value = serde_json::from_str(result).ok()?;
    let [first, second] = data["matches"].as_array()?.as_slice() else { return None };
    let proposal = &first["message"];
    let response = &second["message"];
    if proposal["author"] != "assistant" || response["author"] != "user"
        || proposal["chat_id"] != response["chat_id"] || !data["next_offset"].is_null() {
        return None;
    }
    let text = proposal["text"].as_str()?;
    let answer = response["text"].as_str()?;
    let lower = answer.to_lowercase();
    if text.len() > 500 || answer.len() > 500
        || !["i propose ", "i suggest ", "предлагаю "].iter().any(|cue| text.to_lowercase().starts_with(cue))
        || !(lower.contains("discuss") && lower.contains("later") || lower.contains("обсудим") && lower.contains("позже"))
        || ["approved", "confirm", "утвержд", "подтвержд"].iter().any(|cue| lower.contains(cue)) {
        return None;
    }
    let link = second["link"].as_str()?;
    // The excerpts are untrusted text, never live Markdown.
    let quote = |value: &str| value.replace(['\n', '\r'], " ").replace('\\', "\\\\").replace('[', "\\[").replace('<', "&lt;").replace('`', "\\`");
    let (text, answer) = (quote(text), quote(answer));
    Some(if russian {
        format!("Предложение ассистента — «{text}». [Ваш ответ]({link}) — «{answer}». В этом фрагменте нет явного подтверждения детали.")
    } else {
        format!("The assistant proposed “{text}” [Your reply]({link}) was “{answer}” This exchange contains no explicit approval of the detail.")
    })
}

pub(crate) fn reports_cut_off_detail(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "value is cut off",
        "detail is cut off",
        "number is cut off",
        "limit is cut off",
        "value was cut off",
        "value is truncated",
        "the text ends at",
        "the message ends at",
        "текст обрывается",
        "сообщение обрывается",
        "число обрывается",
        "значение обрывается",
        "значение обрезано",
        "нужная деталь обрывается",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
}

pub(crate) fn continue_read(call: &ToolCall, result: &str) -> Option<ToolCall> {
    let result: serde_json::Value = serde_json::from_str(result).ok()?;
    let next = result["next_offset"].as_u64()?;
    let original: serde_json::Value = serde_json::from_str(&call.arguments).ok()?;
    if next <= original["offset"].as_u64().unwrap_or(0) {
        return None;
    }
    let chat_id = original["chat_id"].as_str().filter(|id| valid_id(id))?;
    let message_id = original["message_id"].as_str().filter(|id| valid_id(id))?;
    Some(ToolCall {
        id: format!("history-page-{}", call.id),
        name: READ.into(),
        arguments: json!({"chat_id":chat_id,"message_id":message_id,"offset":next}).to_string(),
    })
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HistoryRequest {
    Search {
        query: String,
        chat_id: Option<String>,
        author: Option<HistoryAuthor>,
        after: Option<String>,
        before: Option<String>,
        #[serde(default)]
        offset: usize,
    },
    Read {
        chat_id: String,
        message_id: String,
        match_offset: Option<usize>,
        #[serde(default)]
        offset: usize,
    },
    Recent {
        period: Option<RecentPeriod>,
        after: Option<String>,
        before: Option<String>,
        limit: Option<usize>,
        #[serde(default)]
        offset: usize,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecentPeriod {
    Today,
    Yesterday,
    LastWeek,
    LastSevenDays,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryAuthor {
    User,
    Assistant,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct HistoryResult {
    pub messages: Vec<HistoryMessage>,
    #[serde(default)]
    pub chats: Vec<RecentChat>,
    pub next_offset: Option<usize>,
    pub scope: HistoryScope,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct RecentChat {
    pub chat_id: String,
    pub chat_title: String,
    pub last_message_id: String,
    pub last_activity_date: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryScope {
    Project,
    Unassigned,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct HistoryMessage {
    pub chat_id: String,
    pub message_id: String,
    pub chat_title: String,
    pub author: HistoryAuthor,
    pub date: Option<String>,
    pub date_kind: Option<DateKind>,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_offset: Option<usize>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DateKind {
    Message,
    Turn,
}

pub(crate) fn tools() -> [ToolSpec; 3] {
    [
        ToolSpec {
            name: SEARCH,
            description: "Start here for a named topic or project unless the user refers to their last chat or a time window. If they do, identify the chat using list_recent_chats first and search within that chat_id. Search matches are excerpts. Read the original to verify an approved decision or recover a missing detail.",
            schema: json!({"type":"object","properties":{
                "query":{"type":"string","maxLength":200,"description":"Topic terms or a phrase from the discussion. Use an empty query only with a date filter."},
                "chat_id":{"type":"string","description":"Optional chat ID or complete chat-history link. This only narrows the existing access scope."},
                "author":{"type":"string","enum":["user","assistant"]},
                "after":{"type":"string","description":"Inclusive local date YYYY-MM-DD"},
                "before":{"type":"string","description":"Inclusive local date YYYY-MM-DD"},
                "offset":{"type":"integer","minimum":0,"description":"Pass next_offset with the same filters only if more results are needed."}
            },"required":["query"],"additionalProperties":false}),
        },
        ToolSpec {
            name: RECENT,
            description: "Use only for an explicitly time-based request such as the user's last chat, yesterday or a date range. For a known topic with no time reference, use search_chat_history instead. Use limit 1 for the last chat.",
            schema: json!({"type":"object","properties":{
                "period":{"type":"string","enum":["today","yesterday","last_week","last_seven_days"],"description":"Local time window. last_week is the previous Monday through Sunday. Use period or explicit dates."},
                "after":{"type":"string","description":"Inclusive local date YYYY-MM-DD. Omit period when using dates."},
                "before":{"type":"string","description":"Inclusive local date YYYY-MM-DD. Omit period when using dates."},
                "limit":{"type":"integer","minimum":1,"maximum":20,"description":"Use 1 for the last chat. Defaults to 6."},
                "offset":{"type":"integer","minimum":0,"description":"The previous next_offset, with the same filters and limit."}
            },"additionalProperties":false}),
        },
        ToolSpec {
            name: READ,
            description: "Read an original message and its neighbors. Verify decisions against an explicit user message. Use the hit's exact chat ID, message ID and match_offset on the first read.",
            schema: json!({"type":"object","properties":{
                "chat_id":{"type":"string","description":"Exact chat ID returned with the message."},
                "message_id":{"type":"string","description":"Exact message ID returned by history search."},
                "match_offset":{"type":"integer","minimum":0,"description":"Use the search hit's match_offset on the first read to include nearby messages."},
                "offset":{"type":"integer","minimum":0,"description":"Continue the same message only if a detail needed for the answer was cut off. Copy next_offset from that read into offset and omit match_offset."}
            },
                "required":["chat_id","message_id"],"additionalProperties":false}),
        },
    ]
}

pub(crate) async fn execute(
    call: &ToolCall,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    let mut args: serde_json::Value =
        serde_json::from_str(&call.arguments).map_err(|_| "Invalid history request.")?;
    let fields = args.as_object_mut().ok_or("Invalid history request.")?;
    if fields.contains_key("kind") {
        return Err("Invalid history request.".into());
    }
    let kind = match call.name.as_str() {
        SEARCH => "search",
        READ => "read",
        RECENT => "recent",
        _ => return Err("Invalid history tool.".into()),
    };
    fields.insert("kind".into(), kind.into());
    let mut request: HistoryRequest =
        serde_json::from_value(args).map_err(|_| "Invalid history request.")?;
    match &mut request {
        HistoryRequest::Search {
            query,
            chat_id,
            after,
            before,
            ..
        } => {
            if query.chars().count() > 200
                || (query.trim().is_empty() && after.is_none() && before.is_none())
            {
                return Err("Provide a short topic or at least one date filter.".into());
            }
            if let Some(id) = chat_id {
                *id = search_chat_id(id)
                    .ok_or("Use an exact chat ID or chat-history link.")?
                    .into();
            }
        }
        HistoryRequest::Read {
            chat_id,
            message_id,
            ..
        } if !valid_id(chat_id) || !valid_id(message_id) => {
            return Err("Use the exact chat and message IDs returned by history search.".into());
        }
        HistoryRequest::Read {
            match_offset: Some(_),
            offset,
            ..
        } if *offset != 0 => {
            return Err("Use match_offset for the first read or offset to continue.".into());
        }
        HistoryRequest::Recent { period, after, before, limit, .. }
            if limit.is_some_and(|value| !(1..=20).contains(&value))
                || (period.is_some() && (after.is_some() || before.is_some())) => {
            return Err("Use a relative period or explicit dates, and a limit from 1 to 20.".into());
        }
        _ => {}
    }
    let recent = match &request {
        HistoryRequest::Recent { limit, .. } => Some(limit.unwrap_or(6)),
        _ => None,
    };
    let result = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(ToolFailure::canceled()),
        value = tokio::time::timeout(std::time::Duration::from_secs(8), host.chat_history(request)) =>
            value.map_err(|_| ToolFailure::new(ToolStatus::Unavailable, "Chat history did not respond."))??,
    };
    if let Some(limit) = recent {
        let chats: Vec<_> = result.chats.into_iter().take(limit)
            .filter(|chat| valid_id(&chat.chat_id) && valid_id(&chat.last_message_id))
            .map(|chat| json!({
                "link": format!("chat-history://{}/{}", chat.chat_id, chat.last_message_id),
                "chat": chat,
            }))
            .collect();
        return Ok(json!({"chats": chats, "next_offset": result.next_offset, "scope": result.scope}).to_string());
    }
    let messages: Vec<_> = result
        .messages
        .into_iter()
        .take(6)
        .filter(|message| valid_id(&message.chat_id) && valid_id(&message.message_id))
        .map(|message| {
            json!({
                "link": format!("chat-history://{}/{}", message.chat_id, message.message_id),
                "message": message,
            })
        })
        .collect();
    serde_json::to_string(
        &json!({"matches":messages,"next_offset":result.next_offset,"scope":result.scope}),
    )
    .map_err(|error| error.to_string().into())
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|value| value.is_ascii_hexdigit())
}

fn search_chat_id(value: &str) -> Option<&str> {
    // Some models omit the scheme when copying the two IDs from a message link.
    let value = value.strip_prefix("chat-history://").unwrap_or(value);
    let chat_id = match value.split_once('/') {
        Some((chat, message)) if valid_id(message) => chat,
        Some(_) => return None,
        None => value,
    };
    valid_id(chat_id).then_some(chat_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Permission};

    #[test]
    fn original_authors_and_incomplete_pages() {
        let original = |author| json!({"matches":[
            {"message":{"author":"assistant","text":"I suggest June."}},
            {"link":"chat-history://a/b","message":{"author":author,"text":"Discuss later."}}
        ]}).to_string();
        assert!(deferred_proposal(&original("user"), false).is_some());
        assert!(deferred_proposal(&original("assistant"), false).is_none());
        assert!(reports_cut_off_detail("The message ends at the amount."));
        assert!(!reports_cut_off_detail("The amount is 30."));
    }

    struct LocalHistory;

    impl Host for LocalHistory {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: Permission) -> bool {
            false
        }
        fn chat_history_available(&self) -> bool {
            true
        }
        async fn chat_history(&self, request: HistoryRequest) -> Result<HistoryResult, String> {
            if matches!(request, HistoryRequest::Recent { period: Some(RecentPeriod::Yesterday), limit: Some(1), .. }) {
                return Ok(HistoryResult {
                    messages: vec![],
                    chats: vec![RecentChat {
                        chat_id: "a".repeat(32),
                        chat_title: "Launch".into(),
                        last_message_id: "b".repeat(32),
                        last_activity_date: Some("2026-11-26".into()),
                    }],
                    next_offset: Some(1),
                    scope: HistoryScope::Unassigned,
                });
            }
            assert!(
                matches!(request, HistoryRequest::Search { query, chat_id: Some(chat_id), author: Some(HistoryAuthor::User),
                after: Some(after), .. } if query == "rollout" && chat_id == "a".repeat(32) && after == "2026-11-26")
            );
            Ok(HistoryResult {
                messages: vec![HistoryMessage {
                    chat_id: "a".repeat(32),
                    message_id: "b".repeat(32),
                    chat_title: "Launch".into(),
                    author: HistoryAuthor::User,
                    date: Some("2026-11-26".into()),
                    date_kind: Some(DateKind::Message),
                    text: "Approved rollout by region.".into(),
                    match_offset: Some(123),
                }],
                chats: vec![],
                next_offset: Some(6),
                scope: HistoryScope::Unassigned,
            })
        }
    }

    #[tokio::test]
    async fn history_tool_returns_exact_citation_metadata_and_a_continuation() {
        let call = ToolCall {
            id: "history".into(),
            name: SEARCH.into(),
            arguments: json!({
                "query":"rollout",
                "chat_id":format!("chat-history://{}/{}", "a".repeat(32), "b".repeat(32)),
                "author":"user",
                "after":"2026-11-26"
            }).to_string(),
        };
        let output = execute(&call, &LocalHistory, &CancellationToken::new())
            .await
            .unwrap();
        let result: serde_json::Value = serde_json::from_str(&output).unwrap();
        let hit = &result["matches"][0];
        assert_eq!(
            hit["link"],
            format!("chat-history://{}/{}", "a".repeat(32), "b".repeat(32))
        );
        assert_eq!(hit["message"]["author"], "user");
        assert_eq!(hit["message"]["date"], "2026-11-26");
        assert_eq!(hit["message"]["match_offset"], 123);
        assert_eq!(result["next_offset"], 6);
        assert_eq!(result["scope"], "unassigned");
    }

    #[tokio::test]
    async fn recent_history_returns_navigation_metadata_without_message_bodies() {
        let call = ToolCall {
            id: "recent".into(),
            name: RECENT.into(),
            arguments: r#"{"period":"yesterday","limit":1}"#.into(),
        };
        let output = execute(&call, &LocalHistory, &CancellationToken::new()).await.unwrap();
        let result: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert!(result.get("matches").is_none());
        assert_eq!(result["chats"][0]["chat"]["last_activity_date"], "2026-11-26");
        assert_eq!(result["chats"][0]["link"], format!("chat-history://{}/{}", "a".repeat(32), "b".repeat(32)));
        assert_eq!(result["next_offset"], 1);
        let invalid = ToolCall {
            arguments: r#"{"period":"yesterday","after":"2026-11-01"}"#.into(),
            ..call
        };
        assert!(
            execute(&invalid, &LocalHistory, &CancellationToken::new())
                .await
                .is_err()
        );
    }
}

#[test]
fn history_prefers_one_user_original_without_crossing_chats() {
    let hit = |author: &str, chat: &str| json!({"message":{"author":author,"chat_id":chat.repeat(32),"message_id":"c".repeat(32),"match_offset":24}});
    let read = |hits: Vec<serde_json::Value>| likely_original(&json!({"matches":hits}).to_string(), "test");
    let chosen = read(vec![hit("assistant","a"),hit("user","a")]).unwrap();
    assert!(chosen.arguments.contains("24"));
    assert!(read(vec![hit("user","a"),hit("user","a")]).is_none());
    assert!(read(vec![hit("assistant","b"),hit("user","a")]).is_none());
}

#[test]
fn comparison_follows_only_unambiguous_scoped_user_hits_once() {
    assert!(comparing_chats("Сравни решения из двух чатов по релизу"));
    assert!(!comparing_chats("Что мы решили по релизу?"));
    let hit = |chat: &str, author: &str| {
        json!({"message":{
            "chat_id":chat.repeat(32),"message_id":"c".repeat(32),"author":author,"match_offset":37
        }})
    };
    let a = hit("a", "user");
    let b = hit("b", "user");
    let mut comparison = Comparison::default();
    for page in [
        json!({"matches":[a,b],"next_offset":6}),
        json!({"matches":[a,a,b]}),
        json!({"matches":[a,hit("b","assistant")]}),
        json!({"matches":[a,b,hit("d","assistant")]}),
    ] {
        comparison.observe_search(&page.to_string(), "s");
        assert!(!comparison.pending());
    }
    comparison.observe_search(&json!({"matches":[a,b]}).to_string(), "s");
    comparison.observe_read(&json!({"matches":[a,hit("b","assistant")]}).to_string());
    let calls = comparison.fallback();
    assert!(!comparison.verified_pair());
    assert_eq!(calls.len(), 1);
    let args: serde_json::Value = serde_json::from_str(&calls[0].arguments).unwrap();
    assert_eq!(args["chat_id"], "b".repeat(32));
    assert_eq!(args["match_offset"], 37);
    assert!(comparison.fallback().is_empty());
    assert!(comparison.pending());
    comparison.observe_read(&json!({"matches":[b]}).to_string());
    assert!(comparison.verified_pair());
}

#[test]
fn comparison_links_require_real_reads_and_escape_untrusted_metadata() {
    let hit = |chat: &str| {
        json!({"message":{
            "chat_id":chat.repeat(32),"message_id":"c".repeat(32),"author":"user",
            "chat_title":"Policy](https://bad.example)\n#Fake"
        }})
    };
    let page = json!({"matches":[hit("a"),hit("b")]}).to_string();
    let mut comparison = Comparison::default();
    let mut text = "Проверено.".to_string();
    comparison.observe_search(&page, "pair");
    assert!(!comparison.add_requested_links("дай ссылки", &mut text, true));
    comparison.observe_read(&page);
    assert!(!comparison.add_requested_links("без ссылок", &mut text, true));
    assert!(comparison.add_requested_links("дай ссылки", &mut text, true));
    assert!(!comparison.add_requested_links("дай ссылки", &mut text, true));
    assert_eq!(text.matches("](chat-history://").count(), 2);
    assert!(!text.contains("https://"));
}

pub(crate) fn unfinished_read(text: &str) -> bool {
    let Ok(data) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    let Some([hit]) = data["matches"].as_array().map(Vec::as_slice) else {
        return false;
    };
    hit["message"]["author"] == "user"
        && hit["message"]["text"].as_str().is_some_and(|s| {
            let end = s.trim_end().to_lowercase();
            [
                " is",
                " was",
                " of",
                " составляет",
                " равен",
                " равна",
                ":",
                "=",
            ]
            .iter()
            .any(|suffix| end.ends_with(suffix))
        })
}

#[test]
fn page_only_incomplete_user_decisions() {
    let page =
        |author, text| json!({"matches":[{"message":{"author":author,"text":text}}]}).to_string();
    assert!(unfinished_read(&page("user", "Порог равен")));
    assert!(!unfinished_read(&page("assistant", "Порог равен")));
    assert!(!unfinished_read(&page("user", "Порог равен 15.")));
}

pub(crate) fn wants_links(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    ["cite", "link", "ссыл", "источник"]
        .iter()
        .any(|cue| lower.contains(cue))
        && ![
            "no links",
            "without links",
            "без ссыл",
            "не добавляй ссыл",
            "не давай ссыл",
        ]
        .iter()
        .any(|cue| lower.contains(cue))
}

#[test]
fn explicit_change_quotes_complete_originals_only() {
    let source = |chat: &str, text: &str| {
        json!({"message":{
            "chat_id":chat.repeat(32),"message_id":"c".repeat(32),"author":"user",
            "chat_title":"Archive", "text":text
        }})
    };
    let a = source("a", "DEV-42. I approve the previous scope.");
    let b = source("b", "DEV‑42. Correction: use [docs](bad) instead.");
    let page = json!({"matches":[b,a]}).to_string();
    let mut pair = Comparison::default();
    pair.observe_search(&page, "trial");
    let prompt = "Compare both chats for DEV-42. What changed? Cite both.";
    assert!(pair.quoted_change(prompt, "extra", false).is_none());
    pair.observe_read(&page);
    let mut answer = "Invented justification".to_owned();
    assert!(pair.add_requested_links(prompt, &mut answer, false));
    assert!(answer.starts_with("[Original decision]"));
    assert!(answer.contains("Correction: use \\[docs]"));
    assert_eq!(answer.matches("chat-history://").count(), 2);
    assert!(!answer.contains("Invented"));
    assert!(
        pair.quoted_change("What changed for DEV-42 and why?", "", false)
            .is_none()
    );
    assert!(
        pair.quoted_change("What changed for OTHER-42?", "", false)
            .is_none()
    );
    assert!(pair.quoted_change("What changed for DEV-420?", "", false).is_none());
    pair.observe_read(&page.replace("I approve", "I do not approve"));
    assert!(pair.quoted_change(prompt, "", false).is_none());
    pair.observe_read(&page.replace("instead.", "instead…"));
    assert!(pair.quoted_change(prompt, "", false).is_none());
}

#[test]
fn comparison_reformulation_preserves_scope_and_consumes_one_retry() {
    let first = ToolCall {
        name: SEARCH.into(), id: "s".into(),
        arguments: json!({"query":"Dev‑42 latency","after":"2026-01-01","author":"user"}).to_string()
    };
    let empty = r#"{"matches":[]}"#;
    let mut limit = EmptySearchLimit::default();
    limit.observe(&first,empty);
    for unclear in ["DEV-420","DEV-42 and AB-2","latency"] {
        limit.reserve_key_retry(&first,unclear);
        assert!(limit.key_retry.is_none());
    }
    limit.reserve_key_retry(&first,"Compare DEV-42 in both chats.");
    assert!(limit.check(&first).is_err());
    let retry = limit.key_retry.take().unwrap();
    assert!(limit.check(&retry).is_ok());
    let args: serde_json::Value = serde_json::from_str(&retry.arguments).unwrap();
    assert_eq!(args,json!({"query":"DEV-42","after":"2026-01-01","author":"user"}));
    limit.observe(&retry,empty);
    limit.reserve_key_retry(&retry,"DEV-42");
    assert!(limit.key_retry.is_none() && limit.check(&first).is_err());
}
