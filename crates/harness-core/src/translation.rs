use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::LazyLock;

use crate::ToolSpec;

pub(crate) const TOOL: &str = "show_translation";
pub(crate) const HINT: &str = "Use for translating a particular phrase, message or a few lines into another language. Answer single-word lookups and grammar questions in text; use the document workflow for files.";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Translation {
    source_language: String,
    target_language: String,
    source_lang: Option<String>,
    target_lang: String,
    source_text: String,
    translation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pronunciation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    pub(crate) complete: bool,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Translate a supplied short passage. Show the source verbatim and one translation in the intended register. Put romanization and any useful note about tone, politeness or region in separate fields. The card delivers these to the user; continue only for other requested work. For a single word, grammar explanation, file, or an explicit request for plain text only, use the requested format.",
        schema: json!({"type":"object","properties":{
            "source_language":{"type":"string","maxLength":80,"description":"Source language name in the user's language."},
            "target_language":{"type":"string","maxLength":80,"description":"Target language name in the user's language."},
            "source_lang":{"type":"string","maxLength":64,"description":"Source language tag if known, e.g. en."},
            "target_lang":{"type":"string","maxLength":64,"description":"Target language tag, e.g. ja or es-MX."},
            "source_text":{"type":"string","maxLength":2000,"description":"Copy exactly the text to translate, character for character. Keep line breaks and punctuation as supplied. Exclude enclosing quotation marks from the request. Do not add a final period."},
            "translation":{"type":"string","maxLength":3000,"description":"Only the translated passage, including its line breaks."},
            "pronunciation":{"type":"string","maxLength":5000,"description":"Romanize the entire translation when written in a non-Latin script. Omit for Latin script."},
            "note":{"type":"string","maxLength":360,"description":"Optional brief note about register or regional usage in the user's language. Omit for routine translations. Include a specific distinction only when it helps. Do not restate the translation."},
            "complete":{"type":"boolean","description":"True if the card completes the user's whole request; false if another part still needs an answer."}
        },"required":["source_language","target_language","target_lang","source_text","translation","complete"],"additionalProperties":false}),
    }
}

// Script properties exclude punctuation, digits and combining accents from the decision.
static NON_LATIN_LETTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\p{L}&&[^\p{Latin}\p{Common}\p{Inherited}]]").expect("valid script expression")
});
static LATIN_LETTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{L}&&\p{Latin}]").expect("valid Latin expression"));

// For writing systems with word separators, a dictionary lookup belongs in the reply.
static SINGLE_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[\p{Latin}\p{Greek}\p{Cyrillic}][\p{Latin}\p{Greek}\p{Cyrillic}\p{M}'’\-]*$")
        .expect("valid word expression")
});

fn source_excerpt<'a>(prompt: &'a str, proposed: &str) -> Option<&'a str> {
    let terminal = &['.', '!', '?', '…', '。', '！', '？'][..];
    let matches =
        |text: &str| text.trim_end_matches(terminal) == proposed.trim_end_matches(terminal);
    for (open, close) in [('«', '»'), ('“', '”'), ('"', '"'), ('「', '」'), ('‘', '’')]
    {
        let mut remaining = prompt;
        while let Some((_, after_open)) = remaining.split_once(open) {
            let Some((quoted, after_close)) = after_open.split_once(close) else {
                break;
            };
            if matches(quoted) {
                return Some(quoted);
            }
            remaining = after_close;
        }
    }
    let (_, passage) = prompt.split_once(':')?;
    Some(passage.trim()).filter(|text| matches(text))
}

pub(crate) fn parse(arguments: &str, prompt: &str) -> Result<Translation, String> {
    let mut card: Translation = serde_json::from_str(arguments)
        .map_err(|_| "Supply the original passage, translation, both language names, target_lang and complete.")?;
    let passage = |s: &str, limit| {
        !s.trim().is_empty()
            && s.chars().count() <= limit
            && !s
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
    };
    let tag = |s: &str| s.len() <= 64 && s.parse::<icu_locale_core::Locale>().is_ok();
    if !crate::chat_cards::line(&card.source_language, 80)
        || !crate::chat_cards::line(&card.target_language, 80)
        || !tag(&card.target_lang)
        || !card.source_lang.as_deref().is_none_or(tag)
        || !passage(&card.source_text, 2000)
        || !passage(&card.translation, 3000)
        || !card
            .note
            .as_deref()
            .is_none_or(|s| crate::chat_cards::line(s, 360))
    {
        return Err("Use valid language tags, short passages and an optional concise note.".into());
    }
    if let Some(original) =
        source_excerpt(prompt, &card.source_text).filter(|text| passage(text, 2000))
    {
        card.source_text = original.to_owned();
    }
    if SINGLE_WORD.is_match(card.source_text.trim().trim_end_matches(['.', '?', '!'])) {
        return Err("For an isolated word, give the translation directly in chat. Do not call this tool again.".into());
    }
    if card
        .pronunciation
        .as_deref()
        .is_some_and(|reading| reading.trim() == card.translation.trim())
        && !NON_LATIN_LETTER.is_match(&card.translation)
    {
        card.pronunciation = None;
    }
    if let Some(text) = &card.pronunciation {
        if !passage(text, 5000) || !LATIN_LETTER.is_match(text) || NON_LATIN_LETTER.is_match(text) {
            return Err("Put the pronunciation in Latin script in its own field.".into());
        }
    } else if NON_LATIN_LETTER.is_match(&card.translation) {
        return Err("Include a Latin-script pronunciation for this translation.".into());
    }
    Ok(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_punctuation_from_the_supplied_passage() {
        assert_eq!(
            source_excerpt("How do I say «thank you»?", "thank you."),
            Some("thank you")
        );
        assert_eq!(
            source_excerpt("Translate: See you tomorrow!", "See you tomorrow"),
            Some("See you tomorrow!")
        );
        assert_eq!(source_excerpt("Translate «see you soon».", "Call me"), None);
        assert!(SINGLE_WORD.is_match("кошка"));
        assert!(!SINGLE_WORD.is_match("明日会いましょう"));
    }

    #[test]
    fn validates_script_and_preserves_passage_and_note() {
        let mut data = json!({"source_language":"English","target_language":"Russian","source_lang":"en","target_lang":"ru",
            "source_text":"Thank you!\nSee you soon.","translation":"Спасибо!\nДо встречи.","complete":true});
        assert!(parse(&data.to_string(), "").is_err());
        data["pronunciation"] = json!("Спасибо! До встречи.");
        assert!(parse(&data.to_string(), "").is_err());
        data["pronunciation"] = json!("Spasibo! Do vstrechi.");
        data["note"] = json!("This is a friendly farewell.");
        let encoded = serde_json::to_value(parse(&data.to_string(), "").unwrap()).unwrap();
        assert_eq!(encoded["source_text"], data["source_text"]);
        assert_eq!(encoded["note"], data["note"]);
        assert!(
            serde_json::from_value::<Translation>(encoded)
                .unwrap()
                .complete
        );
        data.as_object_mut().unwrap().remove("pronunciation");
        data["target_lang"] = json!("es-MX");
        data["translation"] = json!("¡Gracias!\nHasta pronto.");
        data["pronunciation"] = data["translation"].clone();
        assert!(
            parse(&data.to_string(), "")
                .unwrap()
                .pronunciation
                .is_none()
        );
        data["target_lang"] = json!("not a language tag");
        assert!(parse(&data.to_string(), "").is_err());
    }
}
