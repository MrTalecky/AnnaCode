use std::fmt::Write as _;

use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use unicode_segmentation::UnicodeSegmentation;

const MAX_PASSAGES: usize = 160;
const MAX_PASSAGE_BYTES: usize = 480;
const MAX_RANGE: usize = 4;
pub(crate) const SUBMIT: &str = "submit_cited_answer";

const NO_EVIDENCE: &str = "[[NO_WEB_EVIDENCE]]";

#[derive(Default)]
pub(crate) struct WebEvidence {
    sources: Vec<Source>,
}

#[derive(PartialEq, Eq)]
struct Source {
    url: Url,
    passages: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WebCitation {
    pub marker: String,
    pub claim: String,
    pub excerpt: String,
    pub url: String,
    pub host: String,
}

pub(crate) struct CitedDraft {
    pub text: String,
    pub citations: Vec<WebCitation>,
}

impl CitedDraft {
    pub(crate) fn covers_pages(&self, pages: &[Url]) -> bool {
        pages.iter().all(|page| self.citations.iter().any(|citation| {
            crate::public_web::url(&citation.url).is_ok_and(|url| &url == page)
        }))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CitedAnswer {
    claims: Vec<CitedClaim>,
    limitation: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CitedClaim {
    text: String,
    passages: Vec<PassageRef>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PassageRef {
    source: usize,
    first: usize,
    last: Option<usize>,
}

pub(crate) fn answer_spec() -> crate::ToolSpec {
    crate::ToolSpec {
        name: SUBMIT,
        description: "Deliver a final web answer with verified passage references. Use one factual sentence per claim. For conflicting sources, include each source’s figure and the explanation as separate claims. Copy source and passage numbers from the numbered web reader output.",
        schema: json!({"type":"object","properties":{
            "claims":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"object","properties":{
                "text":{"type":"string","maxLength":500,"description":"One factual sentence in the user's language. Paraphrase it and omit URLs and citation markers."},
                "passages":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"object","properties":{
                    "source":{"type":"integer","minimum":1,"description":"Source number. For W2 use 2."},
                    "first":{"type":"integer","minimum":1,"description":"First cited passage number."},
                    "last":{"type":"integer","minimum":1,"description":"Optional final passage in the same source, within four passages."}
                },"required":["source","first"],"additionalProperties":false}}
            },"required":["text","passages"],"additionalProperties":false}},
            "limitation":{"type":"string","maxLength":300,"description":"Optional explicit gap if a requested fact or source could not be verified. Do not include an unsupported finding here."}
        },"required":["claims"],"additionalProperties":false}),
    }
}

impl WebEvidence {
    pub(crate) fn annotate_read(&mut self, result: String) -> String {
        let Ok(Value::Object(mut document)) = serde_json::from_str::<Value>(&result) else {
            return result;
        };
        let Some(url) = document
            .get("url")
            .and_then(Value::as_str)
            .and_then(|url| crate::public_web::url(url).ok())
        else {
            return result;
        };
        let Some(text) = document.get("content").and_then(Value::as_str) else {
            return result;
        };
        let mut fragments = passages(text);
        let numbered: Vec<_> = fragments.by_ref().take(MAX_PASSAGES).collect();
        if numbered.is_empty() {
            return result;
        }
        let truncated =
            fragments.next().is_some() || document.get("truncated") == Some(&Value::Bool(true));
        drop(fragments);
        let source = Source {
            url,
            passages: numbered,
        };
        let index = self
            .sources
            .iter()
            .position(|existing| existing == &source)
            .unwrap_or_else(|| {
                self.sources.push(source);
                self.sources.len() - 1
            });
        let tag = format!("W{}", index + 1);
        let content = self.sources[index]
            .passages
            .iter()
            .enumerate()
            .map(|(i, passage)| format!("[[{tag}:{}]] {passage}", i + 1))
            .collect::<Vec<_>>()
            .join("\n");
        document.insert("source".into(), Value::String(tag));
        document.insert("content".into(), Value::String(content));
        document.insert("truncated".into(), Value::Bool(truncated));
        Value::Object(document).to_string()
    }

    pub(crate) fn submit(&self, arguments: &str) -> Result<CitedDraft, &'static str> {
        let answer: CitedAnswer = serde_json::from_str(arguments).map_err(
            |_| "Supply factual claims with the source and passage numbers from web_read.",
        )?;
        if !(1..=16).contains(&answer.claims.len()) {
            return Err("Supply one to sixteen cited claims.");
        }
        let mut lines = Vec::new();
        for entry in answer.claims {
            let text = entry.text.trim();
            if text.is_empty()
                || text.chars().count() > 500
                || text.chars().any(char::is_control)
                || text.contains("[[W")
                || text.contains(NO_EVIDENCE)
                || !(1..=4).contains(&entry.passages.len())
            {
                return Err(
                    "Each claim needs one short line and one to four structured passage references.",
                );
            }
            let mut line = text.to_owned();
            for reference in entry.passages {
                let source = reference.source;
                let first = reference.first;
                match reference.last {
                    Some(last) => {
                        let _ = write!(line, " [[W{source}:{first}-{last}]]");
                    }
                    None => {
                        let _ = write!(line, " [[W{source}:{first}]]");
                    }
                }
            }
            lines.push(line);
        }
        let mut cited = self.render(&lines.join("\n\n"))?;
        if let Some(limitation) = answer.limitation {
            let limitation = limitation.trim();
            if limitation.chars().count() > 300
                || limitation.chars().any(char::is_control)
                || limitation.contains("[[")
                || self.validate_links(limitation)?
            {
                return Err("Describe the verification gap without citations or links.");
            }
            if !limitation.is_empty() {
                cited.text.push_str("\n\n");
                cited.text.push_str(limitation);
            }
        }
        Ok(cited)
    }

    pub(crate) fn citation_instruction(&self, russian: bool) -> Option<String> {
        let first = self.sources.first()?;
        let passage = first.passages.len().min(2);
        Some(if russian {
            format!(
                "Формат проверенного ответа: Короткий факт. [[W1:{passage}]] Ставь буквальный маркер сразу после факта на той же строке. Интерфейс сам превратит маркер в ссылку. Для сравнения страниц дай по одному предложению с цифрой и маркером для каждого источника. Причину расхождения дай отдельным предложением с маркерами из нужных фрагментов. Для каждого предложения бери номера из прочитанного текста. Убери повторный итог и отдельные строки со ссылками."
            )
        } else {
            format!(
                "Write concise factual sentences with a literal passage marker directly after each sentence, on the same line. Example of syntax only: Short claim. [[W1:{passage}]] Use the exact returned passage that supports the sentence. When comparing pages, give one cited sentence for each source’s figure and separately cite the passage that supports the explanation. The UI creates source links, so leave out raw URLs and separate reference lines."
            )
        })
    }

    pub(crate) fn render(&self, draft: &str) -> Result<CitedDraft, &'static str> {
        let has_links = self.validate_links(draft)?;
        if let Some((text, flag)) = draft.trim_end().rsplit_once('\n')
            && flag.trim() == NO_EVIDENCE
        {
            if text.trim().is_empty()
                || has_links
                || text.contains("[[W")
                || text.contains(NO_EVIDENCE)
            {
                return Err(
                    "The evidence gap marker must accompany an uncited explanation of the gap.",
                );
            }
            return Ok(CitedDraft {
                text: text.trim_end().into(),
                citations: Vec::new(),
            });
        }
        if draft.contains(NO_EVIDENCE) {
            return Err("Put the evidence gap marker on its own final line.");
        }

        let mut output = String::new();
        let mut citations = Vec::new();
        let mut tail = draft;
        let mut claim = "";
        while let Some((before, marker)) = tail.split_once("[[W") {
            let (id, after) = marker
                .split_once("]]")
                .ok_or("The citation marker is incomplete.")?;
            let (source_id, first, last) = parse_marker(id)
                .ok_or("Use an exact numbered passage marker such as [[W1:2]] or [[W1:2-3]].")?;
            let source = self
                .sources
                .get(source_id - 1)
                .ok_or("The citation names a page that was not read in this turn.")?;
            let excerpts = source
                .passages
                .get(first - 1..last)
                .ok_or("The citation names a passage that was not returned by the reader.")?;
            let same_claim =
                before.trim().is_empty() && !before.contains('\n') && !claim.is_empty();
            if !same_claim {
                claim = before.rsplit('\n').next().unwrap_or_default().trim();
                if claim.ends_with(':') || !claim.chars().any(char::is_alphanumeric) {
                    return Err(
                        "Place a citation on the same line immediately after the claim it supports.",
                    );
                }
            }

            output.push_str(before);
            if !output.ends_with(char::is_whitespace) {
                output.push(' ');
            }
            let host = source.url.host_str().unwrap_or("Source");
            let url = highlight_link(&source.url, excerpts);
            let range = if first == last {
                first.to_string()
            } else {
                format!("{first}–{last}")
            };
            let _ = write!(output, "[{host} · {range}](<{url}>)");
            let claim_text = claim.unicode_sentences().last().unwrap_or(claim);
            citations.push(WebCitation {
                marker: format!("W{id}"),
                claim: claim_text.chars().take(360).collect(),
                excerpt: excerpts.join("\n"),
                url,
                host: host.into(),
            });
            tail = after;
        }
        if !self.sources.is_empty() && citations.is_empty() {
            return Err(
                "The web reader returned passages. Cite the passage that supports the claim, or explicitly report the evidence gap.",
            );
        }
        output.push_str(tail);
        Ok(CitedDraft {
            text: output,
            citations,
        })
    }

    fn validate_links(&self, draft: &str) -> Result<bool, &'static str> {
        let mut has_links = false;
        for (start, _) in draft.match_indices("://") {
            let prefix = &draft.as_bytes()[..start];
            let scheme = if prefix
                .get(start.saturating_sub(5)..)
                .is_some_and(|text| text.eq_ignore_ascii_case(b"https"))
            {
                5
            } else if prefix
                .get(start.saturating_sub(4)..)
                .is_some_and(|text| text.eq_ignore_ascii_case(b"http"))
            {
                4
            } else {
                continue;
            };
            let raw = draft[start - scheme..]
                .split(|c: char| {
                    c.is_whitespace() || matches!(c, '<' | '>' | ')' | ']' | '"' | '\'' | '`')
                })
                .next()
                .unwrap_or_default();
            if !self.matches(raw) && !self.matches(raw.trim_end_matches(['.', ',', ';', '!'])) {
                return Err("A link in the answer was not verified by reading its source.");
            }
            has_links = true;
        }
        Ok(has_links)
    }

    fn matches(&self, text: &str) -> bool {
        Url::parse(text)
            .ok()
            .is_some_and(|url| self.sources.iter().any(|source| source.url == url))
    }
}

fn parse_marker(id: &str) -> Option<(usize, usize, usize)> {
    let (source, positions) = id.split_once(':')?;
    let (first, last) = positions.split_once('-').unwrap_or((positions, positions));
    let source = positive(source)?;
    let first = positive(first)?;
    let last = positive(last)?;
    (last.checked_sub(first)? < MAX_RANGE).then_some((source, first, last))
}

fn positive(s: &str) -> Option<usize> {
    if !s.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    s.parse::<usize>().ok().filter(|&value| value > 0)
}

fn passages(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines()
        .flat_map(|line| line.unicode_sentences())
        .flat_map(|sentence| {
            let mut rest = sentence.trim();
            std::iter::from_fn(move || {
                if rest.is_empty() {
                    return None;
                }
                let limit = rest.floor_char_boundary(MAX_PASSAGE_BYTES.min(rest.len()));
                let end = if limit < rest.len() {
                    rest[..limit]
                        .rfind(char::is_whitespace)
                        .filter(|&end| end > 0)
                        .unwrap_or(limit)
                } else {
                    limit
                };
                let fragment = rest[..end].split_whitespace().collect::<Vec<_>>().join(" ");
                rest = rest[end..].trim_start();
                Some(fragment)
            })
        })
}

fn highlight_link(url: &Url, excerpts: &[String]) -> String {
    let [single] = excerpts else {
        return text_fragment_url(
            url,
            &excerpts[0]
                .split_whitespace()
                .take(5)
                .collect::<Vec<_>>()
                .join(" "),
            Some(&end_words(excerpts.last().expect("range has passages"))),
        );
    };
    if single.len() <= 220 {
        text_fragment_url(url, single, None)
    } else {
        text_fragment_url(
            url,
            &single
                .split_whitespace()
                .take(5)
                .collect::<Vec<_>>()
                .join(" "),
            Some(&end_words(single)),
        )
    }
}

fn end_words(text: &str) -> String {
    let mut words = text.split_whitespace().rev().take(5).collect::<Vec<_>>();
    words.reverse();
    words.join(" ")
}

fn text_fragment_url(url: &Url, start: &str, end: Option<&str>) -> String {
    let mut link = url.to_string();
    link.push_str("#:~:text=");
    encode_term(&mut link, start);
    if let Some(end) = end {
        link.push(',');
        encode_term(&mut link, end);
    }
    link
}

fn encode_term(link: &mut String, term: &str) {
    for byte in term.bytes() {
        if byte.is_ascii_alphanumeric() {
            link.push(byte as char);
        } else {
            let _ = write!(link, "%{byte:02X}");
        }
    }
}

fn asks_to_stay_offline(text: &str) -> bool {
    [
        "без поиска",
        "без интернета",
        "не ищи",
        "do not search",
        "without search",
        "don't search",
        "do not open",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
}

pub(crate) fn asks_to_read_public_page(prompt: &str) -> bool {
    let text = prompt.to_lowercase();
    if asks_to_stay_offline(&text) {
        return false;
    }
    text.match_indices("https://").any(|(start, _)| {
        let prefix = text[..start]
            .trim_end()
            .trim_end_matches(['<', '"', '«', '('])
            .trim_end();
        [
            "проверь",
            "проверь по",
            "сравни",
            "сверь",
            "прочитай",
            "открой",
            "посмотри",
            "по ссылке",
            "официальную страницу",
            "verify",
            "verify at",
            "compare",
            "read",
            "check",
            "open",
            "at the link",
        ]
        .iter()
        .any(|phrase| prefix.ends_with(phrase))
    })
}

pub(crate) fn requested_public_pages(prompt: &str) -> Vec<Url> {
    if !asks_to_read_public_page(prompt) {
        return Vec::new();
    }
    let mut pages = Vec::new();
    for (start, _) in prompt
        .to_ascii_lowercase()
        .match_indices("https://")
        .take(8)
    {
        let raw = prompt[start..]
            .split(|c: char| {
                c.is_whitespace() || matches!(c, '<' | '>' | ')' | ']' | '"' | '\'' | '`' | '»')
            })
            .next()
            .unwrap_or_default();
        if let Ok(url) = crate::public_web::url(raw.trim_end_matches(['.', ',', ';', '!']))
            && !pages.contains(&url)
        {
            pages.push(url);
        }
        if pages.len() == 4 {
            break;
        }
    }
    pages
}

pub(crate) fn asks_for_discrepancy_explanation(prompt: &str) -> bool {
    let text = prompt.to_lowercase();
    ["explain the discrepancy", "why the figures differ", "why the numbers differ",
        "почему цифры отличаются", "почему данные расходятся", "объясни расхождение"]
        .iter().any(|phrase| text.contains(phrase))
}

pub(crate) fn requests_search_evidence(prompt: &str) -> bool {
    let text = prompt.to_lowercase();
    !asks_to_stay_offline(&text)
        && (asks_for_current_public_fact(prompt) || [
            "cite the", "cite each", "primary source", "official source", "official registry",
            "первоисточник", "официальный источник", "официальный реестр",
        ].iter().any(|phrase| text.contains(phrase)))
}

pub(crate) fn asks_for_current_public_fact(prompt: &str) -> bool {
    let text = prompt.to_lowercase();
    if asks_to_stay_offline(&text) {
        return false;
    }
    let upcoming_election = ["next election", "upcoming election", "предстоящих выборах", "следующие выборы"]
        .iter().any(|phrase| text.contains(phrase));
    let electoral_logistics = upcoming_election
        && (text.split_whitespace().any(|word| matches!(word, "where" | "when" | "где" | "когда"))
            || text.contains("what time ") || text.contains("во сколько "));
    // Hold explicit requests for fresh public evidence. The model still decides
    // what may be sent to a public service and which source to use.
    electoral_logistics || [
        "current price",
        "latest version",
        "who is the current",
        "who currently holds",
        "who is currently the",
        "current exchange rate",
        "актуальная цена",
        "последняя версия",
        "сколько сейчас стоит",
        "текущий курс",
        "кто сейчас возглавля",
        "кто сейчас президент",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn preflight_distinguishes_explicit_lookup_from_offline_and_local_work() {
        assert!(asks_to_read_public_page(
            "Проверь по https://example.com/notice, когда это началось."
        ));
        assert!(!asks_to_read_public_page(
            "Проверь, что README не содержит https://example.com/notice"
        ));
        assert!(!asks_to_read_public_page(
            "Без интернета: проверь по https://example.com/notice, что написано в цитате."
        ));
        assert!(asks_for_current_public_fact(
            "What is the current price of the service?"
        ));
        assert!(!asks_for_current_public_fact("What is a percentage?"));
        assert!(asks_for_current_public_fact("Где голосовать на предстоящих выборах в Берлине?"));
        assert!(!asks_for_current_public_fact("Translate upcoming election into Russian."));
        assert!(!asks_for_current_public_fact("Без интернета: переведи upcoming election"));
    }

    #[test]
    fn numbered_passages_are_bound_to_the_claim_and_opened_source() {
        let mut evidence = WebEvidence::default();
        for host in ["office.example", "register.example"] {
            let annotated = evidence.annotate_read(json!({
                "url": format!("https://{host}/notice"),
                "content": "April outlook. The estimate is 2.5 million. The update is due Monday.",
            }).to_string());
            assert!(annotated.contains("[[W"));
            assert!(annotated.contains("The estimate is 2.5 million."));
        }
        let checked = evidence
            .render("The estimate is 2.5 million. [[W1:2]][[W2:2-3]]")
            .unwrap();
        assert_eq!(checked.citations[0].excerpt, "The estimate is 2.5 million.");
        assert_eq!(checked.citations[0].claim, "The estimate is 2.5 million.");
        assert_eq!(checked.citations[1].claim, checked.citations[0].claim);
        assert!(
            checked.citations[1]
                .excerpt
                .ends_with("The update is due Monday.")
        );
        assert!(
            checked
                .text
                .contains("https://office.example/notice#:~:text=")
        );
        assert!(
            checked
                .text
                .contains("https://register.example/notice#:~:text=")
        );
        for draft in [
            "The estimate is 2.5 million.",
            "A claim with a page-only marker. [[W1]]",
            "A claim with fabricated evidence. [[W3:2]]",
            "A claim with a missing passage. [[W1:4]]",
            "A claim with a reversed range. [[W1:3-1]]",
            "A claim with an oversized range. [[W1:1-5]]",
            "A claim.\n[[W1:1]]",
            "A claim.\n→ Ссылка: [[W1:1]]",
            "[A claim](https://office.example/notice-other) [[W1:2]]",
            "A supported claim. [[W1:1]]\n[[NO_WEB_EVIDENCE]]",
        ] {
            assert!(evidence.render(draft).is_err(), "{draft}");
        }
        let gap = evidence
            .render("The numbers could not be verified.\n[[NO_WEB_EVIDENCE]]")
            .unwrap();
        assert_eq!(gap.text, "The numbers could not be verified.");
        assert!(gap.citations.is_empty());
    }

    #[test]
    fn changed_page_content_keeps_the_old_snapshot_and_text_links_encode_delimiters() {
        let mut evidence = WebEvidence::default();
        let same_page =
            |content| json!({"url":"https://office.example/notice","content":content}).to_string();
        evidence.annotate_read(same_page("The pre-order includes A, B & C."));
        assert!(
            evidence
                .annotate_read(same_page("The pre-order includes A, B & C."))
                .contains("[[W1:1]]")
        );
        assert!(
            evidence
                .annotate_read(same_page("The notice is now closed."))
                .contains("[[W2:1]]")
        );
        let checked = evidence
            .render("The first version had three items. [[W1:1]]")
            .unwrap();
        assert_eq!(
            checked.citations[0].excerpt,
            "The pre-order includes A, B & C."
        );
        assert!(
            checked.citations[0]
                .url
                .ends_with("The%20pre%2Dorder%20includes%20A%2C%20B%20%26%20C%2E")
        );
        assert_eq!(
            requested_public_pages(
                "Сравни https://office.example/notice и https://register.example/estimate."
            )
            .len(),
            2
        );
    }
}
