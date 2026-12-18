// Restrict language repair to visible Code prose. Never rewrite a tool payload.
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Language {
    Russian,
    English,
}

fn han(ch: char) -> bool {
    matches!(ch,'\u{3400}'..='\u{9fff}'|'\u{3040}'..='\u{30ff}'|'\u{ac00}'..='\u{d7af}')
}
fn cyr(ch: char) -> bool {
    matches!(ch, 'А'..='я' | 'ё' | 'Ё')
}

fn prose(text: &str) -> std::borrow::Cow<'_, str> {
    static LITERAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?ms)```.*?(?:```|\z)|~~~.*?(?:~~~|\z)|`[^`\n]*`|"[^"\n]*"|«[^»]*»|“[^”]*”|^\s*>[^\n]*|https?://\S+|\]\([^)]+\)"#).unwrap()
    });
    LITERAL.replace_all(text, " ")
}

impl Language {
    pub fn for_task(prompt: &str) -> Option<Self> {
        let lower = prompt.to_lowercase();
        if prompt.chars().any(han)
            || [
                "перевед",
                "перевод",
                "translate",
                "translation",
                "дословно",
                "verbatim",
                "китайск",
                "японск",
                "корейск",
                "chinese",
                "japanese",
                "korean",
                "bilingual",
                "двух язык",
                "на разных язык",
                "return only",
                "только код",
                "json only",
            ]
            .iter()
            .any(|w| lower.contains(w))
        {
            return None;
        }
        if lower.contains("на английском") || lower.contains("in english") {
            return Some(Self::English);
        }
        if lower.contains("на русском")
            || lower.contains("in russian")
            || lower.contains("по-русски")
        {
            return Some(Self::Russian);
        }
        if [
            "ответь на ",
            "пиши на ",
            "ответ на ",
            "write in ",
            "respond in ",
            "reply in ",
            "answer in ",
        ]
        .iter()
        .any(|w| lower.contains(w))
        {
            return None;
        }
        let visible = prose(prompt);
        if visible.chars().filter(|c| cyr(*c)).count() >= 3 {
            return Some(Self::Russian);
        }
        let english = visible
            .to_ascii_lowercase()
            .split_whitespace()
            .filter(|w| {
                matches!(
                    *w,
                    "which" | "what" | "the" | "and" | "this" | "please" | "then" | "with" | "file" | "test" | "tests"
                )
            })
            .count();
        (english >= 2).then_some(Self::English)
    }

    pub fn instruction(self) -> &'static str {
        match self {
            Self::Russian => {
                "Пиши пояснения, ход работы и итог по-русски. Не смешивай языки внутри фразы. Сохраняй код, пути, имена, команды и цитаты дословно."
            }
            Self::English => {
                "Use English consistently in progress and final prose. Preserve code, identifiers, paths, commands and quotes exactly."
            }
        }
    }

    pub fn drift(self, text: &str) -> bool {
        let visible = prose(text);
        if visible.chars().any(han) {
            return true;
        }
        let russian = visible.chars().filter(|c| cyr(*c)).count();
        let english = visible
            .split_whitespace()
            .filter(|word| word.len() > 1 && word.bytes().all(|b| b.is_ascii_lowercase()))
            .count();
        match self {
            Self::Russian => russian == 0 && english >= 5,
            Self::English => russian >= 16 && english == 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Language::*;
    #[test]
    fn protects_literals_and_explicit_languages() {
        assert!(Russian.drift("Проверяю файлы и找回设计决策 из переписки."));
        assert!(Russian.drift("I will now check the files in the workspace."));
        assert!(!Russian.drift("В `store.go` встречается «查找» и `回`.\n```go\n// 回\n```"));
        assert!(!Russian.drift("Проверил go test -race ./... и Docker."));
        assert_eq!(
            super::Language::for_task("Проверь код, ответь на английском"),
            Some(English)
        );
        assert_eq!(super::Language::for_task("Переведи на китайский"), None);
        assert_eq!(super::Language::for_task("Проверь файл 例子"), None);
    }
}
