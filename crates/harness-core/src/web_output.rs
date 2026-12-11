use crate::{Event, Host, Message, ToolCall, ToolStatus, Workspace};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Publication {
    Pending,
    Ready,
    Declined,
}

impl Publication {
    pub(crate) fn observe(&mut self, call: &ToolCall, status: ToolStatus) {
        let output_path = |key| {
            serde_json::from_str::<serde_json::Value>(&call.arguments)
                .ok()
                .and_then(|values| values.get(key)?.as_str().map(str::to_ascii_lowercase))
                .is_some_and(|path| path.ends_with(".html") || path.ends_with(".htm"))
        };
        let publishes = match call.name.as_str() {
            crate::preview::START | crate::web_artifact::TOOL => true,
            "write_artifact" => output_path("name"),
            "present_artifact" => output_path("path"),
            _ => false,
        };
        if !publishes {
            return;
        }
        *self = match status {
            ToolStatus::Succeeded => Self::Ready,
            ToolStatus::PermissionDenied => Self::Declined,
            _ => return,
        };
    }

    pub(crate) fn message(self, prompt: &str) -> Option<String> {
        match (self, russian(prompt)) {
            (Self::Ready, true) => Some("Предпросмотр сайта готов.".into()),
            (Self::Ready, false) => Some("The site preview is ready.".into()),
            (Self::Declined, true) => {
                Some("Предпросмотр не открыт. Разрешение на публикацию было отклонено.".into())
            }
            (Self::Declined, false) => {
                Some("The preview was not opened because permission was declined.".into())
            }
            (Self::Pending, _) => None,
        }
    }
}

fn source_requested(prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    [
        "source code",
        "code only",
        "html only",
        "html source",
        "исходный код",
        "исходный html",
        "только код",
        "только html",
        "html-код",
        "код в чат",
        "без предпросмотра",
        "without a preview",
    ]
    .iter()
    .any(|phrase| prompt.contains(phrase))
}

pub(crate) fn show_existing(prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    !source_requested(&prompt)
        && !creates_site(&prompt)
        && !["http://", "https://"]
            .iter()
            .any(|scheme| prompt.contains(scheme))
        && [
            "покажи сайт",
            "покажи страницу",
            "открой сайт",
            "открой браузер",
            "открой предпросмотр",
            "show the site",
            "show the page",
            "open the site",
            "open the preview",
        ]
        .iter()
        .any(|phrase| prompt.contains(phrase))
}

pub fn wants_web_preview(prompt: &str, history: &[Message], design: bool) -> bool {
    if source_requested(prompt) {
        return false;
    }
    if design || creates_site(prompt) || show_existing(prompt) {
        return true;
    }
    let continuation = prompt.trim().to_lowercase();
    let continuation = continuation.trim_end_matches(['.', '!', '?', ' ']);
    let follows_design = [
        "решай сам",
        "на твой вкус",
        "давай",
        "продолжай",
        "делай",
        "говори по-русски",
        "говори по -русски",
        "по-русски",
        "you decide",
        "go ahead",
        "continue",
        "use your judgment",
    ]
    .contains(&continuation);
    follows_design
        && history
            .iter()
            .rev()
            .filter_map(|message| match message {
                Message::User(text) | Message::UserWithFiles { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .take(5)
            .take_while(|text| !source_requested(text))
            .any(creates_site)
}

fn creates_site(prompt: &str) -> bool {
    let prompt = prompt.trim().to_lowercase();
    if source_requested(&prompt) {
        return false;
    }
    let website = [
        "сайт",
        "лендинг",
        "веб-страниц",
        "веб-приложен",
        "website",
        "landing page",
        "web page",
        "web app",
        "prototype",
    ]
    .iter()
    .any(|word| prompt.contains(word));
    let create = [
        "сдела",
        "созда",
        "нарису",
        "спроектиру",
        "разработа",
        "сверста",
        "собер",
        "create",
        "build",
        "make",
        "sketch",
        "refine",
    ]
    .iter()
    .any(|word| prompt.contains(word));
    let specification = [
        "дизайн сайта",
        "макет сайта",
        "прототип сайта",
        "design a website",
        "design a landing page",
        "design a web page",
        "website design",
    ]
    .iter()
    .any(|prefix| prompt.starts_with(prefix));
    website && (create || specification)
}

pub(crate) fn document(text: &str) -> Option<&str> {
    let lower = text.to_ascii_lowercase();
    let html = lower.find("<html").filter(|start| {
        lower
            .as_bytes()
            .get(start + 5)
            .is_some_and(|byte| matches!(byte, b'>' | b' ' | b'\t' | b'\r' | b'\n'))
    })?;
    let tail = &lower[html..];
    let end = html + tail.find("</html>")? + "</html>".len();
    let start = lower[..html]
        .rfind("<!doctype html")
        .filter(|start| {
            lower[*start..html]
                .split_once('>')
                .is_some_and(|(_, gap)| gap.trim().is_empty())
        })
        .unwrap_or(html);
    Some(&text[start..end])
}

pub(crate) fn contains_markup_draft(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "<!doctype html",
        "```html",
        "```css",
        "```js",
        "```javascript",
        "<html>",
        "<html ",
        "<body>",
        "<style>",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

pub(crate) fn record_draft(source: &str, error: Option<String>, host: &impl Host) {
    let end = source.floor_char_boundary(source.len().min(64 * 1024));
    host.emit(Event::PreviewDraft {
        source: source[..end].to_owned(),
        error,
    });
}

pub(crate) fn incomplete(prompt: &str, source: &str, host: &impl Host) -> String {
    let (message, detail) = if russian(prompt) {
        (
            "Не удалось открыть предпросмотр. Модель вернула незавершённый HTML.",
            "Для предпросмотра нужна полная HTML-страница.",
        )
    } else {
        (
            "The preview could not open because the model returned incomplete HTML.",
            "A complete HTML page is required for preview.",
        )
    };
    record_draft(source, Some(detail.into()), host);
    message.into()
}

fn russian(prompt: &str) -> bool {
    prompt
        .chars()
        .any(|character| matches!(character, '\u{0400}'..='\u{04ff}'))
}

pub(crate) fn previous_document(history: &[Message]) -> Option<&str> {
    history.iter().rev().find_map(|message| match message {
        Message::Assistant(reply) => document(&reply.text),
        _ => None,
    })
}

pub(crate) fn stage(
    workspace: &Workspace,
    turn: &str,
    text: &str,
    prompt: &str,
    host: &impl Host,
) -> String {
    let path = format!("site-{turn}.html");
    let result = workspace.write_artifact(&path, text, host);
    let russian = russian(prompt);
    let error = result.err();
    record_draft(text, error.clone(), host);
    if error.is_none() {
        host.emit(Event::ChatArtifactAvailable { path });
    }
    match (error, russian) {
        (None, true) => {
            "Предпросмотр сайта готов. Исходник можно открыть во вкладке Source.".into()
        }
        (None, false) => "The site preview is ready. Open Source to see the HTML.".into(),
        (Some(error), true) => format!("Не удалось сохранить предпросмотр сайта. {error}"),
        (Some(error), false) => format!("Could not save the site preview. {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_intent_preserves_explicit_source_and_handles_short_followups() {
        let history = [Message::User("сделай мне дизайн сайта для метро".into())];
        assert!(wants_web_preview(
            "сделай мне дизайн сайта для метро",
            &[],
            false
        ));
        assert!(wants_web_preview("решай сам ", &history, false));
        assert!(show_existing("открой браузер и покажи сайт"));
        assert!(!show_existing(
            "открой браузер https://example.com и покажи сайт"
        ));
        assert!(!wants_web_preview(
            "как поменять дизайн сайта",
            &history,
            false
        ));
        assert!(!wants_web_preview(
            "покажи исходный код сайта",
            &history,
            true
        ));
        assert!(!wants_web_preview("объясни архитектуру", &history, false));
    }

    #[test]
    fn extracts_complete_html_from_markdown_or_plain_text() {
        let html = "<!DOCTYPE html>\n<html lang=\"ru\"><body>Метро</body></html>";
        let markdown = format!("Готово.\n\n```html\n{html}\n```\n\nМожно открыть.");
        assert_eq!(document(&markdown), Some(html));
        assert_eq!(document(html), Some(html));
        assert_eq!(document("<html><body>draft"), None);
        assert_eq!(document("<html-example>sample</html>"), None);
    }

    #[tokio::test]
    async fn streamed_site_gets_a_preview_and_can_be_reopened_from_history() {
        use crate::{Extensions, Provider, Reply, ToolSpec, TurnInput, run_session};
        use std::sync::{
            Mutex,
            atomic::{AtomicUsize, Ordering},
        };
        use tokio_util::sync::CancellationToken;

        const HTML: &str = "<!doctype html><html lang=\"ru\"><body><h1>Метро</h1></body></html>";

        struct TextModel(AtomicUsize);
        impl Provider for TextModel {
            async fn complete(
                &self,
                _: &[Message],
                tools: &[ToolSpec],
                mut emit: impl FnMut(&str) + Send,
            ) -> Result<Reply, String> {
                assert!(tools.is_empty(), "Chat only must stay tool-free");
                self.0.fetch_add(1, Ordering::Relaxed);
                let before = "Вот первый вариант:\n\n```html\n";
                emit(before);
                emit("<!doctype");
                emit(&HTML["<!doctype".len()..]);
                Ok(Reply {
                    text: format!("{before}{HTML}\n```"),
                    ..Reply::default()
                })
            }
        }

        #[derive(Default)]
        struct Events(Mutex<Vec<Event>>);
        impl Host for Events {
            fn emit(&self, event: Event) {
                self.0.lock().unwrap().push(event);
            }
            async fn approve(&self, _: crate::Permission) -> bool {
                panic!("An isolated chat preview does not edit the project");
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(temp.path()).unwrap();
        let provider = TextModel(AtomicUsize::new(0));
        let events = Events::default();
        let extensions = || Extensions {
            artifact_workspace: Some(workspace.clone()),
            chat_only: true,
            ..Extensions::default()
        };
        let request = |id: &str, prompt: &str| TurnInput {
            id: id.into(),
            prompt: prompt.into(),
            plan: false,
        };
        let history = [Message::User("сделай мне дизайн сайта для метро".into())];
        let created = run_session(
            &provider,
            None,
            &history,
            request("first", "решай сам"),
            &events,
            CancellationToken::new(),
            extensions(),
        )
        .await
        .unwrap();
        let reopened = run_session(
            &provider,
            None,
            &created.messages,
            request("second", "открой браузер и покажи сайт"),
            &events,
            CancellationToken::new(),
            extensions(),
        )
        .await
        .unwrap();
        assert_eq!(provider.0.load(Ordering::Relaxed), 1);
        assert!(
            matches!(reopened.messages.last(), Some(Message::Assistant(reply)) if reply.text.contains("Предпросмотр сайта готов"))
        );

        let events = events.0.lock().unwrap();
        let files = events
            .iter()
            .filter_map(|event| match event {
                Event::ChatArtifactAvailable { path } => Some(path.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(files, ["site-first.html", "site-second.html"]);
        for name in files {
            let path = workspace.artifact_file(std::path::Path::new(name)).unwrap();
            assert_eq!(std::fs::read_to_string(path).unwrap(), HTML);
        }
        let visible = events
            .iter()
            .filter_map(|event| match event {
                Event::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(visible.len(), 2);
        assert!(
            visible
                .iter()
                .all(|text| text.starts_with("Предпросмотр сайта готов"))
        );
        assert!(events.iter().any(
            |event| matches!(event, Event::PreviewDraft { source, error: None } if source == HTML)
        ));
    }
}
