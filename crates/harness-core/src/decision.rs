use crate::{Message, OutputChoice, ToolSpec};
use serde::{Deserialize, Serialize};
use serde_json::json;

pub(crate) const ASK_USER: &str = "ask_user";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Decision {
    pub id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<OutputChoice>,
    #[serde(flatten)]
    pub question: Question,
}

impl Decision {
    pub fn skip_prompt(&self) -> Result<&'static str, &'static str> {
        if !self.question.can_skip {
            return Err("This question needs an answer before work can continue.");
        }
        Ok(if self.question.prompt.chars().any(|ch| matches!(ch, 'А'..='я' | 'ё' | 'Ё')) {
            "Пропусти этот выбор. Используй обратимый вариант по умолчанию, назови допущение и остановись перед действием, которое требует моего решения."
        } else {
            "Skip this choice. Use a reversible default, state your assumption, and pause before any action that still needs my decision."
        })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Question {
    #[serde(alias = "question_text")]
    prompt: String,
    options: Vec<OptionDescription>,
    recommendation: usize,
    suggested_reply: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    can_skip: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct OptionDescription {
    label: String,
    detail: String,
}

#[derive(Deserialize)]
struct QuestionArguments {
    #[serde(flatten)]
    question: Question,
    preference_quote: Option<String>,
}

impl Question {
    pub(crate) fn require_answer(&mut self) {
        self.can_skip = false;
    }

    pub(crate) fn parse(arguments: &str, history: &[Message]) -> Result<Self, String> {
        let Ok(QuestionArguments {
            mut question,
            preference_quote,
        }) = serde_json::from_str(arguments)
        else {
            return Err("Supply a prompt, two to four options with label and detail, and a zero-based recommendation.".into());
        };
        question.prompt = question.prompt.trim().into();
        for option in &mut question.options {
            option.label = option.label.trim().into();
            option.detail = option.detail.trim().into();
        }
        if !fits(&question.prompt, 400)
            || !(2..=4).contains(&question.options.len())
            || question.recommendation >= question.options.len()
            || question
                .options
                .iter()
                .any(|option| !fits(&option.label, 80) || !fits(&option.detail, 280))
        {
            return Err("Use a short prompt, two to four concise options, and a recommendation within that list.".into());
        }
        let grounded = preference_quote
            .as_deref()
            .map(str::trim)
            .is_some_and(|quote| {
                (3..=240).contains(&quote.chars().count())
                    && history.iter().any(
                        |message| matches!(message, Message::User(text) | Message::UserWithFiles { text, .. } if text.contains(quote)),
                    )
            });
        question.suggested_reply = question
            .suggested_reply
            .filter(|_| grounded)
            .map(|reply| reply.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|reply| fits(reply, 240));
        Ok(question)
    }

    pub(crate) fn as_message(&self, preface: &str) -> String {
        let mut lines = vec![self.prompt.clone()];
        for (index, option) in self.options.iter().enumerate() {
            let marker = if index == self.recommendation {
                " (recommended)"
            } else {
                ""
            };
            lines.push(format!(
                "{}. {}{marker}: {}",
                index + 1,
                option.label,
                option.detail
            ));
        }
        let question = lines.join("\n");
        if preface.trim().is_empty() {
            question
        } else {
            format!("{}\n\n{question}", preface.trim_end())
        }
    }
}

fn fits(value: &str, max: usize) -> bool {
    !value.is_empty() && value.chars().count() <= max
}

pub(crate) fn user_reserves_choice(prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    prompt.split_inclusive(['.', '!', '?', '\n']).any(|clause| {
        let clause = clause.trim().trim_end_matches(['.', '!']);
        if clause.ends_with('?') || clause.contains(['"', '«', '»', '`']) {
            return false;
        }
        let explicit = [
            "должен выбрать я",
            "должна выбрать я",
            "выбор за мной",
            "выбор оставь за мной",
            "the choice is mine",
            "the decision is mine",
            "leave the choice to me",
        ];
        explicit.iter().any(|phrase| clause.ends_with(phrase))
    })
}

pub(crate) fn tool_spec() -> ToolSpec {
    ToolSpec {
        name: ASK_USER,
        description: "Pause for a user-reserved or costly choice, a missing source for a deliverable, or an unavailable requested destination. Ask in the user's language and offer actionable options. Ground any suggested reply in their words.",
        schema: json!({
            "type": "object",
            "properties": {
                "question_text": { "type": "string", "minLength": 1, "maxLength": 400, "description": "One self-contained question ending with a question mark. Put any background in the preceding message and aim for one short sentence." },
                "options": {
                    "type": "array", "minItems": 2, "maxItems": 4,
                    "items": {
                        "type": "object",
                        "properties": {
                            "label": { "type": "string", "minLength": 1, "maxLength": 80, "description": "A short, distinct option title." },
                            "detail": { "type": "string", "minLength": 1, "maxLength": 280, "description": "One short sentence with the practical consequence of this choice." }
                        },
                        "required": ["label", "detail"], "additionalProperties": false
                    }
                },
                "recommendation": { "type": "integer", "minimum": 0, "maximum": 3, "description": "Zero-based index of your recommendation." },
                "can_skip": { "type": "boolean", "description": "Allow a default only for a reversible preference. Omit for reserved choices or authorization." },
                "suggested_reply": { "type": "string", "description": "First-person draft, at most 240 characters, grounded in preference_quote." },
                "preference_quote": { "type": "string", "description": "Verbatim user text supporting suggested_reply." }
            },
            "required": ["question_text", "options", "recommendation"],
            "additionalProperties": false
        }),
    }
}
