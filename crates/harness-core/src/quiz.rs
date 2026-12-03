use crate::{ToolSpec, chat_cards::line};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;

pub(crate) const TOOL: &str = "show_quiz";
const MAX_QUESTIONS: usize = 40;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    #[default]
    Quiz,
    Flashcards,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Quiz {
    title: String,
    #[serde(default)]
    mode: Mode,
    questions: Vec<Question>,
    pub(crate) complete: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Question {
    prompt: String,
    options: Vec<String>,
    correct_index: usize,
    explanation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    correct_feedback: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    incorrect_feedback: Option<String>,
}

pub(crate) fn spec() -> ToolSpec {
    let short = |limit| json!({"type":"string","minLength":1,"maxLength":limit});
    ToolSpec {
        name: TOOL,
        description: "Deliver factual practice questions as an interactive quiz or flashcards. Use five by default or the requested count. Write distinct plausible choices and a concise explanation. For preferences use ask_user. Mark complete when this card finishes the request.",
        schema: json!({"type":"object","additionalProperties":false,"required":["title","questions","complete"],"properties":{
            "title":short(160),"mode":{"type":"string","enum":["quiz","flashcards"],"default":"quiz"},
            "questions":{"type":"array","minItems":1,"maxItems":MAX_QUESTIONS,"items":{
                "type":"object","additionalProperties":false,"required":["prompt","options","correct_index","explanation"],
                "properties":{"prompt":short(600),"options":{"type":"array","minItems":2,"maxItems":8,"uniqueItems":true,"items":short(300)},
                "correct_index":{"type":"integer","minimum":0,"description":"Zero-based position of the only correct choice."},
                "explanation":short(800),"hint":short(350),"correct_feedback":short(100),"incorrect_feedback":short(100)}}},
            "complete":{"type":"boolean"}
        }}),
    }
}

pub(crate) fn parse(arguments: &str) -> Result<Quiz, String> {
    let quiz: Quiz = serde_json::from_str(arguments).map_err(
        |_| "Supply a title, questions with options, correct_index, explanation, and complete.",
    )?;
    if !line(&quiz.title, 160) || !(1..=MAX_QUESTIONS).contains(&quiz.questions.len()) {
        return Err(format!(
            "Use a short title and 1–{MAX_QUESTIONS} questions per card."
        ));
    }
    let normalized = |value: &str| {
        value
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let mut prompts = HashSet::new();
    for (i, q) in quiz.questions.iter().enumerate() {
        let mut choices = HashSet::new();
        if !line(&q.prompt, 600)
            || !prompts.insert(normalized(&q.prompt))
            || !(2..=8).contains(&q.options.len())
            || q.correct_index >= q.options.len()
            || !q
                .options
                .iter()
                .all(|v| line(v, 300) && choices.insert(normalized(v)))
            || !line(&q.explanation, 800)
            || !q.hint.as_deref().is_none_or(|v| line(v, 350))
            || ![&q.correct_feedback, &q.incorrect_feedback]
                .iter()
                .all(|v| v.as_deref().is_none_or(|s| line(s, 100)))
        {
            return Err(format!(
                "Check question {}. Use a distinct prompt, 2–8 distinct options, one in-range zero-based correct_index, and a brief explanation.",
                i + 1
            ));
        }
    }
    Ok(quiz)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_answer_key_and_defaults_the_mode() {
        let mut data = json!({"title":"Practice","questions":[{"prompt":"2 + 2?","options":["3","4"],"correct_index":1,"explanation":"Two pairs make four."}],"complete":true});
        let parsed = parse(&data.to_string()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap()["mode"], "quiz");
        data["questions"][0]["correct_index"] = json!(2);
        assert!(parse(&data.to_string()).is_err());
        data["questions"][0]["correct_index"] = json!(0);
        data["questions"][0]["options"] = json!([" A", "a "]);
        assert!(parse(&data.to_string()).is_err());
    }
}
