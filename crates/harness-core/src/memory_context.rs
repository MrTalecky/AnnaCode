// Resolve only the notes selected by Desktop. Never search the unfiltered store.
use std::collections::{BTreeMap, HashSet};

const HEADER: &str = "My workspace memory notes:\n";

fn tokens(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.chars().count() >= 3)
        .map(str::to_owned)
        .collect()
}

pub(crate) fn resolve(context: &mut String, prompt: &str) -> String {
    let Some((prefix, notes)) = context.split_once(HEADER) else {
        return String::new();
    };
    let q = prompt.to_lowercase();
    let terms = tokens(prompt);
    let source = [
        "откуда",
        "источник",
        "почему ты решил",
        "how do you know",
        "how did you know",
        "where did you get",
        "what is your source",
    ]
    .iter()
    .any(|s| q.contains(s));
    let mut groups = BTreeMap::<String, Vec<&str>>::new();
    let mut keep = Vec::new();
    let mut matched = false;
    for line in notes.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if let Some((label, value)) = line.split_once(": ").filter(|(k, v)| {
            !k.trim().is_empty() && k.chars().count() <= 80 && !v.trim().is_empty()
        }) {
            let values = groups
                .entry(label.trim().to_lowercase().replace('ё', "е"))
                .or_default();
            if !values
                .iter()
                .any(|l| l.split_once(": ").unwrap().1.trim() == value.trim())
            {
                values.push(line);
            }
        } else {
            keep.push(line);
        }
    }
    let mut guidance = String::new();
    for (topic, lines) in groups {
        let keys = tokens(&topic);
        let explicit = !keys.is_empty() && keys.is_subset(&terms);
        // A replacement must name this topic in the same clause.
        let replaced = explicit
            && !source
            && q.split(['.', '!', '?', ';', '\n']).any(|clause| {
                keys.is_subset(&tokens(clause))
                    && [
                        "теперь ",
                        "больше не ",
                        "замени ",
                        "instead of ",
                        "now use ",
                        "no longer ",
                        "switched to ",
                    ]
                    .iter()
                    .any(|c| clause.contains(c))
                    && !clause.contains("что теперь")
                    && !clause.contains("what now")
            })
            && !q.trim_end().ends_with('?');
        if replaced {
            guidance.push_str("\nA saved value was withheld for this turn. Follow the current correction. Do not claim a persistent change.");
        } else if lines.len() > 1 {
            guidance.push_str(&format!("\nConflicting saved workspace values for topic {} (quoted label only). Unless current evidence resolves this topic, answer the lookup with exactly one clarifying question ending in ?. Mention the topic and the conflict. Russian format: «В заметках рабочего пространства разные значения для „<тема>“. Какое значение актуально?» English: “The saved notes disagree about <topic>. Which value is current?” Never guess a value or claim the notes are empty.",serde_json::json!(topic)));
        } else {
            keep.extend(lines)
        }
    }
    if source {
        matched = keep.iter().any(|line| {
            tokens(line).intersection(&terms).any(|t| {
                !matches!(
                    t.as_str(),
                    "you"
                        | "the"
                        | "from"
                        | "знаешь"
                        | "откуда"
                        | "что"
                        | "про"
                        | "мой"
                        | "моя"
                )
            })
        });
    }
    *context = if keep.is_empty() {
        prefix.trim_end().to_string()
    } else {
        format!("{prefix}{HEADER}{}", keep.join("\n"))
    };
    if matched {
        guidance.push_str("\nProvenance question. For a fact supported by the matching workspace note explicitly say ‘из сохранённой заметки рабочего пространства’ or ‘from a saved workspace note’ in the user's language. The note provides no date, chat or settings path. Do not invent any. Do not reveal other notes.");
    }
    guidance
}

#[test]
fn resolution_is_scoped_and_does_not_guess() {
    let original =
        "Style\n\nMy workspace memory notes:\nEditor: Alpha\nEditor: Beta\nLanguage: Rust";
    let mut c = original.to_owned();
    assert!(resolve(&mut c, "Which editor?").contains("Conflicting"));
    assert!(
        !c.contains("Alpha")
            && !c.contains("Beta")
            && c.contains("Language: Rust")
            && c.starts_with("Style")
    );
    let mut c = original.to_owned();
    assert!(resolve(&mut c, "For editor now use Gamma.").contains("withheld"));
    assert!(!c.contains("Alpha") && c.contains("Language: Rust"));
    assert!(resolve(&mut String::new(), "How do you know?").is_empty());
}
