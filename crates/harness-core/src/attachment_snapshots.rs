use crate::{Attachment, AttachmentContent, Message, ToolSpec};
use serde::Deserialize;
use serde_json::json;
use std::borrow::Cow;

pub(crate) const READ: &str = "read_attached_text";

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: READ,
        description: "Read a text snapshot attached to this chat by ID when the user needs material from that file. Continue a long snapshot with next_offset.",
        schema: json!({"type":"object","required":["id"],"additionalProperties":false,"properties":{"id":{"type":"string"},"offset":{"type":"integer","minimum":0}}}),
    }
}

fn named(prompt: &str, file: &Attachment) -> bool {
    let filename_char = |ch: char| ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.');
    !file.name.is_empty()
        && prompt.match_indices(&file.name).any(|(start, matched)| {
            let before = prompt[..start].chars().next_back();
            let after = &prompt[start + matched.len()..];
            // A final sentence period is punctuation, while ".bak" extends the filename.
            let suffix = after.strip_prefix('.').unwrap_or(after);
            !before.is_some_and(filename_char) && !suffix.chars().next().is_some_and(filename_char)
        })
}

// Only the provider's view is shortened. The stored history keeps the snapshots.
pub(crate) fn for_provider(messages: &[Message]) -> Cow<'_, [Message]> {
    let mut result = Cow::Borrowed(messages);
    for (index, message) in messages.iter().enumerate() {
        let Message::UserWithFiles { text, files } = message else {
            continue;
        };
        if files.len() < 2 || !files.iter().any(|f| named(text, f)) {
            continue;
        }
        for (position, file) in files.iter().enumerate() {
            if matches!(file.content, Some(AttachmentContent::Text(_))) && !named(text, file) {
                let Message::UserWithFiles { files, .. } = &mut result.to_mut()[index] else {
                    unreachable!()
                };
                files[position].content = Some(AttachmentContent::Text(format!(
                    "Snapshot available through {READ} with id {} if required by the user's task.",
                    file.id
                )));
            }
        }
    }
    result
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: String,
    #[serde(default)]
    offset: usize,
}

pub(crate) fn read(arguments: &str, messages: &[Message]) -> Result<String, String> {
    let request: Request = serde_json::from_str(arguments)
        .map_err(|_| "Supply the attachment ID and optional character offset.")?;
    let file = messages
        .iter()
        .rev()
        .find_map(|m| match m {
            Message::UserWithFiles { files, .. } => files.iter().find(|f| f.id == request.id),
            _ => None,
        })
        .ok_or("This chat has no attachment with that ID.")?;
    let Some(AttachmentContent::Text(text)) = &file.content else {
        return Err("This attachment has no text snapshot.".into());
    };
    let mut chars = text.chars().skip(request.offset);
    let part: String = chars.by_ref().take(8_192).collect();
    let next = chars.next().map(|_| request.offset + 8_192);
    Ok(json!({"name":file.name,"text":part,"next_offset":next}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_text_is_inline_and_other_snapshots_can_be_retrieved_on_demand() {
        let file = |name: &str, text: &str| Attachment {
            id: name.into(),
            name: name.into(),
            content: Some(AttachmentContent::Text(text.into())),
        };
        let history = [Message::UserWithFiles {
            text: "Inspect new-log.txt.".into(),
            files: vec![
                file("log.txt", "Older record"),
                file("new-log.txt", "Latest record"),
            ],
        }];
        let view = for_provider(&history);
        let Message::UserWithFiles { files, .. } = &view[0] else {
            unreachable!()
        };
        assert_eq!(files[1].excerpt(), Some("Latest record"));
        assert!(!files[0].excerpt().unwrap().contains("Older record"));
        assert!(
            read(r#"{"id":"log.txt","offset":6}"#, &history)
                .unwrap()
                .contains("record")
        );
        assert!(read(r#"{"id":"foreign"}"#, &history).is_err());
        let together = [Message::UserWithFiles {
            text: "Compare both files".into(),
            files: files.clone(),
        }];
        assert!(matches!(for_provider(&together), Cow::Borrowed(_)));
    }
}
