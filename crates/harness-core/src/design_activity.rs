//! Transient, display-only hints. No tool dispatch, drafts or saved trace items.
use crate::Event;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Activity {
    inputs: BTreeMap<u64, Input>,
    pending: Option<(&'static str, String, bool)>,
    last: Option<(&'static str, String, Instant)>,
}

#[derive(Default)]
struct Input {
    key: String,
    quoted: bool,
    escape: bool,
    value: bool,
    source: bool,
    has_revision: bool,
    markup: Markup,
}

impl Activity {
    pub fn arguments(&mut self, index: u64, name: &str, part: &str) -> Option<Event> {
        let field = match name {
            "build_web_artifact" => "source",
            "write_artifact" => "content",
            "replace_text" => "after",
            _ => return None,
        };
        let input = self.inputs.entry(index).or_default();
        // Follow only the designated JSON string, never the old text of a replacement.
        for c in part.chars() {
            if !input.quoted {
                match c {
                    '"' => {
                        input.quoted = true;
                        input.has_revision |= input.value && input.key == "revision";
                        input.source = input.value && input.key == field;
                        if !input.value {
                            input.key.clear();
                        }
                    }
                    ':' => input.value = true,
                    ',' => input.value = false,
                    _ => {}
                }
            } else if input.escape {
                input.escape = false;
                if input.source {
                    input
                        .markup
                        .push(if matches!(c, 'n' | 'r' | 't') { ' ' } else { c });
                }
            } else if c == '\\' {
                input.escape = true;
            } else if c == '"' {
                input.quoted = false;
            } else if input.source {
                input.markup.push(c);
            } else if !input.value && input.key.len() < 32 {
                input.key.push(c);
            }
        }
        if let Some((kind, label)) = input.markup.hint() {
            let refining =
                name == "replace_text" || (name == "build_web_artifact" && input.has_revision);
            self.pending = Some((kind, label, refining));
        }
        self.event()
    }

    pub fn html(&mut self, text: &str) -> Option<Event> {
        let markup = &mut self.inputs.entry(u64::MAX).or_default().markup;
        for c in text.chars() {
            markup.push(c);
        }
        if let Some((kind, label)) = markup.hint() {
            self.pending = Some((kind, label, false));
        }
        self.event()
    }

    fn event(&mut self) -> Option<Event> {
        // Keep only the newest element during a burst, with no trailing timer
        // that could outlive the stream.
        if self.pending.is_none()
            || self
                .last
                .as_ref()
                .is_some_and(|(_, _, at)| at.elapsed() < Duration::from_millis(480))
        {
            return None;
        }
        let (kind, label, refining) = self.pending.take()?;
        if self
            .last
            .as_ref()
            .is_some_and(|(k, l, _)| *k == kind && *l == label)
        {
            return None;
        }
        self.last = Some((kind, label.clone(), Instant::now()));
        Some(Event::DesignActivity {
            kind,
            label,
            refining,
        })
    }
}

#[derive(Default)]
struct Markup {
    tag: Option<String>,
    hidden: Option<String>,
    kind: Option<&'static str>,
    text: String,
    pending: Option<(&'static str, String)>,
}

impl Markup {
    fn push(&mut self, c: char) {
        if c == '<' {
            self.tag = Some(String::new());
        } else if let Some(tag) = &mut self.tag {
            if c != '>' {
                if tag.len() < 256 {
                    tag.push(c);
                }
                return;
            }
            let tag = self.tag.take().unwrap();
            let name = tag
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if let Some(hidden) = &self.hidden {
                if name.strip_prefix('/') == Some(hidden) {
                    self.hidden = None;
                }
                return;
            }
            match name.as_str() {
                "script" | "style" | "svg" => self.hidden = Some(name),
                "html" | "body" | "main" => self.pending = Some(("layout", String::new())),
                "nav" | "footer" | "header" | "form" | "table" => {
                    let kind = match name.as_str() {
                        "nav" => "navigation",
                        "footer" => "footer",
                        "header" => "header",
                        "form" => "form",
                        _ => "table",
                    };
                    self.pending = Some((kind, String::new()));
                }
                "h1" | "h2" | "h3" | "h4" | "button" | "label" | "a" => {
                    self.text.clear();
                    self.kind = Some(match name.as_str() {
                        "button" => "button",
                        "label" => "field",
                        "a" => "link",
                        _ => "section",
                    });
                }
                "/h1" | "/h2" | "/h3" | "/h4" | "/button" | "/label" | "/a" => {
                    if let Some(kind) = self.kind.take() {
                        let label = self.text.split_whitespace().collect::<Vec<_>>().join(" ");
                        if !label.is_empty()
                            && !label.contains(['{', '}'])
                            && label.chars().count() <= 64
                        {
                            self.pending = Some((
                                kind,
                                label
                                    .replace("&amp;", "&")
                                    .replace("&quot;", "\"")
                                    .replace("&#39;", "'"),
                            ));
                        }
                    }
                }
                _ => {}
            }
        } else if self.hidden.is_none() && self.kind.is_some() && self.text.len() < 280 {
            self.text.push(c);
        }
    }

    fn hint(&mut self) -> Option<(&'static str, String)> {
        self.pending.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hints_only_from_new_markup_across_chunks() {
        let mut a = Activity::default();
        assert!(
            a.arguments(1, "read_file", r#"{"content":"<nav>"}"#)
                .is_none()
        );
        assert!(
            a.arguments(
                1,
                "replace_text",
                r#"{"before":"<footer>","after":"<button class=\"cta\">A &amp; "#
            )
            .is_none()
        );
        assert!(
            a.arguments(
                2,
                "write_artifact",
                r#"{"content":"<style>button{color:red}</style><script>'<a>skip</a>'</script>"}"#
            )
            .is_none()
        );
        assert!(matches!(a.arguments(1, "replace_text", r#"B</button>"}"#),
            Some(Event::DesignActivity {kind:"button", label, refining:true}) if label == "A & B"));
        assert!(a.html("<nav>").is_none());
        a.last.as_mut().unwrap().2 -= Duration::from_secs(1);
        assert!(matches!(
            a.html(" "),
            Some(Event::DesignActivity {
                kind: "navigation",
                ..
            })
        ));
        assert!(matches!(Activity::default().html("<header><h2>Цвета</h2>"),
            Some(Event::DesignActivity {kind:"section", label, ..}) if label == "Цвета"));
    }

    #[tokio::test]
    async fn streamed_markup_is_design_only_and_cannot_dispatch_a_partial_call() {
        use crate::{
            Extensions, Host, Message, Permission, Provider, ProviderDelta, Reply, ToolSpec,
            TurnInput,
        };
        use std::sync::Mutex;
        use tokio_util::sync::CancellationToken;

        #[derive(Default)]
        struct Stream(Mutex<Vec<Event>>);
        impl Host for Stream {
            fn emit(&self, event: Event) {
                self.0.lock().unwrap().push(event);
            }
            async fn approve(&self, _: Permission) -> bool {
                panic!("no command expected")
            }
        }
        impl Provider for Stream {
            async fn complete(
                &self,
                _: &[Message],
                _: &[ToolSpec],
                _: impl FnMut(&str) + Send,
            ) -> Result<Reply, String> {
                panic!("expected streaming")
            }

            async fn complete_streaming(
                &self,
                _: &[Message],
                _: &[ToolSpec],
                mut emit: impl FnMut(ProviderDelta<'_>) + Send,
            ) -> Result<Reply, String> {
                for part in [r#"{"revision":"old","source":"<but"#, "ton>Next</button>"] {
                    emit(ProviderDelta::ToolInput {
                        index: 0,
                        name: crate::web_artifact::TOOL,
                        part,
                    });
                }
                Ok(Reply {
                    text: "The draft was discarded.".into(),
                    ..Reply::default()
                })
            }
        }
        for design in [false, true] {
            let stream = Stream::default();
            let turn = crate::run_session(
                &stream,
                None,
                &[],
                TurnInput {
                    id: "sample".into(),
                    prompt: "Describe this page.".into(),
                    plan: false,
                },
                &stream,
                CancellationToken::new(),
                Extensions {
                    design,
                    context_window: Some(64_000),
                    ..Extensions::default()
                },
            )
            .await
            .unwrap();
            let events = stream.0.lock().unwrap();
            assert_eq!(events.iter().any(|e| matches!(e, Event::DesignActivity {kind:"button", label, refining: true} if label == "Next")), design);
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e, Event::ToolStarted { .. }))
            );
            assert!(
                !turn
                    .messages
                    .iter()
                    .any(|m| matches!(m, Message::Tool { .. }))
            );
        }
    }
}
