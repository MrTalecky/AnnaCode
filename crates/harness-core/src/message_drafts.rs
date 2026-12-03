use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{ChatCard, Event, Host, ToolCall, ToolSpec, VisualCaption};

pub(crate) const TOOL: &str = "show_message_drafts";

pub(crate) fn explicitly_requested(prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    [
        "покажи черновик карточкой",
        "покажи варианты карточкой",
        "в виде карточки",
        "as a card",
        "in a draft card",
    ]
    .iter()
    .any(|phrase| prompt.contains(phrase))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Drafts {
    title: String,
    channel: Channel,
    variants: Vec<Variant>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Channel {
    Email,
    Slack,
    Sms,
    Other,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Variant {
    label: Option<String>,
    subject: Option<String>,
    body: String,
    tradeoff: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Presentation {
    title: String,
    channel: Channel,
    variants: Vec<Variant>,
    framing: Option<String>,
    complete: bool,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Present copyable message drafts in chat. For one clear goal, show one draft. For high stakes or competing goals, offer two or three strategies with different outcomes. State each trade-off. This only displays drafts. Do not repeat their text in chat.",
        schema: json!({"type":"object","properties":{
            "title":{"type":"string","maxLength":120},
            "channel":{"type":"string","enum":["email","slack","sms","other"]},
            "variants":{"type":"array","minItems":1,"maxItems":3,"items":{"type":"object","properties":{
                "label":{"type":"string","maxLength":80,"description":"Strategy name, required for multiple variants."},
                "subject":{"type":"string","maxLength":160,"description":"Subject line, required for email."},
                "body":{"type":"string","minLength":1,"maxLength":6000,"description":"Complete message body ready to copy. Put an email subject only in the subject field."},
                "tradeoff":{"type":"string","maxLength":300,"description":"Outcome and compromise of the strategy, required for multiple variants."}
            },"required":["body"],"additionalProperties":false}},
            "framing":{"type":"string","maxLength":280,"description":"Optional one or two short sentences to help choose or customize. Do not repeat draft text."},
            "complete":{"type":"boolean","description":"True if all requested work is delivered by this card. False if work remains."}
        },"required":["title","channel","variants","complete"],"additionalProperties":false}),
    }
}

pub(crate) fn show(
    call: &ToolCall,
    host: &impl Host,
    single: bool,
) -> Result<(String, bool), String> {
    let Presentation {
        title,
        channel,
        mut variants,
        framing,
        complete,
    } = serde_json::from_str(&call.arguments).map_err(|_| "Supply valid draft card fields.")?;
    if channel == Channel::Email {
        for variant in &mut variants {
            if let Some(subject) = &variant.subject
                && let Some(body) = without_duplicate_subject(&variant.body, subject)
            {
                variant.body = body.to_owned();
            }
        }
    }
    let multiple = variants.len() > 1;
    let short = |text: &str, max| {
        !text.trim().is_empty() && !text.contains(['\n', '\r']) && text.chars().count() <= max
    };
    let optional =
        |text: &Option<String>, max| text.as_deref().is_none_or(|value| short(value, max));
    if single && multiple {
        return Err(
            "The user requested one message. Provide exactly one ready-to-use draft.".into(),
        );
    }
    if !short(&title, 120)
        || !(1..=3).contains(&variants.len())
        || !optional(&framing, 280)
        || variants.iter().enumerate().any(|(index, variant)| {
            variant.body.trim().is_empty()
                || variant.body.chars().count() > 6000
                || !optional(&variant.label, 80)
                || !optional(&variant.subject, 160)
                || !optional(&variant.tradeoff, 300)
                || (channel == Channel::Email && variant.subject.is_none())
                || (multiple && (variant.label.is_none() || variant.tradeoff.is_none()))
                || variants[..index]
                    .iter()
                    .any(|other| other.body.trim() == variant.body.trim())
        })
    {
        return Err("Provide one to three distinct drafts, a subject for email, and a label and trade-off for each strategy when giving multiple approaches.".into());
    }
    let caption = framing
        .filter(|text| {
            !variants
                .iter()
                .any(|variant| variant.body.trim() == text.trim())
        })
        .map(VisualCaption::takeaway);
    host.emit(Event::ChatCard {
        card: ChatCard::Drafts(Drafts {
            title,
            channel,
            variants,
        }),
        caption,
    });
    Ok(("The copyable drafts are visible in chat. Continue only with unfinished work. Do not repeat the drafts.".into(), complete))
}

fn without_duplicate_subject<'a>(body: &'a str, subject: &str) -> Option<&'a str> {
    let (header, rest) = body.trim_start().split_once('\n')?;
    let (label, value) = header.split_once(':')?;
    (matches!(label.trim().to_lowercase().as_str(), "subject" | "тема")
        && value.trim() == subject.trim())
    .then(|| rest.trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Permission;

    struct CardHost;

    impl Host for CardHost {
        fn emit(&self, _: Event) {
            panic!("an invalid draft should not render");
        }

        async fn approve(&self, _: Permission) -> bool {
            false
        }
    }

    #[test]
    fn removes_only_the_exact_subject_at_the_start_of_an_email_body() {
        assert_eq!(
            without_duplicate_subject("Тема: Встреча\r\n\r\nДобрый день.", "Встреча"),
            Some("Добрый день.")
        );
        assert_eq!(
            without_duplicate_subject("Subject: Budget\nContent", "Meeting"),
            None
        );
    }

    #[test]
    fn rejects_multiple_drafts_when_one_was_requested() {
        let call = ToolCall {
            id: "draft".into(),
            name: TOOL.into(),
            arguments: json!({
                "title": "Meeting", "channel": "email", "complete": true,
                "variants": [
                    {"label": "Agree", "subject": "Meeting", "body": "I agree.", "tradeoff": "Proceed today."},
                    {"label": "Delay", "subject": "Meeting", "body": "May we wait?", "tradeoff": "Recheck first."}
                ],
            }).to_string(),
        };
        assert!(show(&call, &CardHost, true).is_err());
    }
}
