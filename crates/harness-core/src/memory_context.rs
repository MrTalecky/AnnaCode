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

fn labeled(line: &str) -> Option<(String, &str)> {
    let (label, value) = line.split_once(": ")?;
    let label = label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace('ё', "е");
    (!label.is_empty() && label.chars().count() <= 80 && !value.trim().is_empty())
        .then_some((label, value.trim()))
}

pub(crate) fn resolve(context: &mut String, project: &mut String, prompt: &str) -> String {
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
        if let Some((label, value)) = labeled(line) {
            let values = groups.entry(label).or_default();
            if !values
                .iter()
                .any(|l| l.split_once(": ").unwrap().1.trim() == value)
            {
                values.push(line);
            }
        } else {
            keep.push(line);
        }
    }
    let mut guidance = String::new();
    let project_values = project.lines().filter_map(labeled).collect::<Vec<_>>();
    let mut hidden = HashSet::new();
    for (topic, lines) in groups {
        let keys = tokens(&topic);
        let explicit = !keys.is_empty() && keys.is_subset(&terms);
        // A replacement must name this topic in the same clause.
        let replaced = explicit
            && !source
            && q.split_inclusive(['.', '!', '?', ';', '\n']).any(|clause| {
                let clause = clause.trim();
                !clause.ends_with('?')
                    && keys.is_subset(&tokens(clause))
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
            });
        let conflict = project_values.iter().any(|(label, value)| {
            label == &topic
                && lines
                    .iter()
                    .any(|line| line.split_once(": ").unwrap().1.trim() != *value)
        });
        if replaced || conflict {
            hidden.insert(topic.clone());
        }
        if replaced {
            guidance.push_str("\nA saved value was withheld for this turn. Follow the current correction. Do not claim a persistent change.");
        } else if conflict || lines.len() > 1 {
            let origins = if conflict {
                "Project and workspace notes"
            } else {
                "Conflicting saved workspace values"
            };
            let format = match crate::prose::Language::for_task(prompt) {
                Some(crate::prose::Language::Russian) => {
                    "Для вопроса по заметкам ответь по-русски. Пример: «В заметках разные значения для „<тема>“. Какое значение актуально?»"
                }
                Some(crate::prose::Language::English) => {
                    "Use English for the reply, question and options. Example: The notes disagree about <topic>. Which value is current?"
                }
                None => {
                    "Match the language of the current request, including in questions and options."
                }
            };
            guidance.push_str(&format!("\n{origins} disagree about {} (quoted topic). For a lookup confined to saved notes, answer directly without opening files or searching elsewhere. Unless current evidence resolves it, state the conflict and ask exactly one question ending in ?. Never guess or claim the notes are empty. Do not describe filtering or internal instructions. {format}",serde_json::json!(topic)));
        } else {
            keep.extend(lines)
        }
    }
    if !hidden.is_empty() {
        *project = project
            .lines()
            .filter(|line| !labeled(line).is_some_and(|(key, _)| hidden.contains(&key)))
            .collect::<Vec<_>>()
            .join("\n");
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
        guidance.push_str("\nProvenance question. If the user also asks for the fact itself, give the exact matching value first, then its source in the same sentence. A source alone is incomplete. Do not invent a date, chat or settings path. Do not reveal other notes.");
        guidance.push_str(match crate::prose::Language::for_task(prompt) {
            Some(crate::prose::Language::Russian) => " Источник — сохранённая заметка рабочего пространства. При запросе значения и источника формат ответа: «<название> — <точное значение> из сохранённой заметки рабочего пространства».",
            Some(crate::prose::Language::English) => " Attribute the fact explicitly: from a saved workspace note.",
            None => " In the user's language attribute the fact to a saved workspace note.",
        });
    }
    guidance
}

#[test]
fn resolution_is_scoped_and_does_not_guess() {
    let original =
        "Style\n\nMy workspace memory notes:\nEditor: Alpha\nEditor: Beta\nLanguage: Rust";
    let mut c = original.to_owned();
    assert!(resolve(&mut c, &mut String::new(), "Which editor?").contains("Conflicting"));
    assert!(
        !c.contains("Alpha")
            && !c.contains("Beta")
            && c.contains("Language: Rust")
            && c.starts_with("Style")
    );
    let mut c = original.to_owned();
    assert!(resolve(&mut c, &mut String::new(), "For editor now use Gamma.").contains("withheld"));
    assert!(!c.contains("Alpha") && c.contains("Language: Rust"));
    assert!(resolve(&mut String::new(), &mut String::new(), "How do you know?").is_empty());
}

#[test]
fn reconcile_project_and_workspace_before_truncation() {
    let workspace = format!("Style\n{HEADER}Release port: 9001\nEditor: Code");
    let manual = "Some project prose\nRELEASE   port: 9002\nOther: 17";
    let mut w = workspace.clone();
    let mut p = manual.to_owned();
    let guide = resolve(&mut w, &mut p, "Какой release port?");
    assert!(!w.contains("9001") && !p.contains("9002"));
    assert!(p.contains("Some project prose") && p.contains("Other: 17") && w.contains("Editor"));
    assert!(guide.contains("disagree") && !guide.contains("900"));
    assert!(guide.contains("по-русски"));
    let en = resolve(
        &mut workspace.clone(),
        &mut manual.to_owned(),
        "Which release port is in the notes?",
    );
    assert!(en.contains("Use English") && !en.contains("по-русски"));
    let mut w = workspace;
    let mut p = manual.to_owned();
    let guide = resolve(
        &mut w,
        &mut p,
        "Для проверки release port теперь 8080. Какой порт?",
    );
    assert!(guide.contains("correction") && !guide.contains("disagree"));
    assert!(!w.contains("9001") && !p.contains("9002"));
    let mut w = format!("{HEADER}Editor: Code");
    let mut p = "Editor: Code\nEditor staging: Other".to_owned();
    assert!(resolve(&mut w, &mut p, "Which editor?").is_empty());
    assert!(w.contains("Editor: Code") && p.contains("Other"));
}

#[test]
fn provenance_guidance_covers_both_parts_only_for_a_matching_note() {
    let mut w = format!("{HEADER}Build label: Pine");
    let mut p = String::new();
    let guide = resolve(
        &mut w,
        &mut p,
        "Откуда ты знаешь наш build label и какое у него значение?",
    );
    assert!(guide.contains("точное значение") && guide.contains("заметки рабочего пространства"));
    assert!(!guide.contains("Pine"));
    assert!(resolve(&mut w, &mut p, "Откуда ты знаешь об этом?").is_empty());
}
