use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{ToolSpec, web_evidence::WebEvidence};

pub(crate) const TOOL: &str = "show_link_collection";

#[derive(Clone, Debug, Serialize)]
pub struct Collection {
    title: String,
    links: Vec<Link>,
}

#[derive(Clone, Debug, Serialize)]
struct Link {
    title: String,
    source: String,
    url: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    title: String,
    links: Vec<Reference>,
    complete: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    title: String,
    source: usize,
}

pub(super) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Show a collection when verified external links are the requested deliverable. Open each source first with web_read. Copy its W number (W2 means 2). Use accurate readable titles. Never supply guessed URLs. Use ordinary citations for incidental links.",
        schema: json!({"type":"object","properties":{
            "title":{"type":"string","maxLength":120},
            "links":{"type":"array","minItems":1,"maxItems":6,"items":{"type":"object","properties":{
                "title":{"type":"string","maxLength":120},
                "source":{"type":"integer","minimum":1}
            },"required":["title","source"],"additionalProperties":false}},
            "complete":{"type":"boolean"}
        },"required":["title","links","complete"],"additionalProperties":false}),
    }
}

pub(super) fn parse(value: Value, evidence: &WebEvidence) -> Result<(Collection, bool), String> {
    let input: Input = serde_json::from_value(value).map_err(|_| "Supply the collection title, linked source numbers and complete flag.")?;
    if !super::line(&input.title, 120) || !(1..=6).contains(&input.links.len()) {
        return Err("Supply a title and one to six links.".into());
    }
    let mut seen = HashSet::new();
    let links = input.links.into_iter().map(|reference| {
        if !super::line(&reference.title, 120) {
            return Err("Give every link a short, readable title.");
        }
        let url = evidence.opened_url(reference.source).ok_or("Open each link with web_read first and use the returned W number.")?;
        if !seen.insert(url) {
            return Err("List each opened URL only once.");
        }
        Ok(Link { title: reference.title, source: url.host_str().unwrap_or_default().into(), url: url.to_string() })
    }).collect::<Result<Vec<_>, _>>()?;
    Ok((Collection { title: input.title, links }, input.complete))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_opened_unique_urls_can_be_delivered() {
        let mut evidence = WebEvidence::default();
        evidence.annotate_read(json!({"url":"https://docs.example.org/guide","content":"A readable guide."}).to_string());
        let data = |links| json!({"title":"Guides","links":links,"complete":true});
        let (card, complete) = parse(data(json!([{"title":"Guide","source":1}])), &evidence).unwrap();
        assert!(complete);
        assert_eq!(card.links[0].url, "https://docs.example.org/guide");
        assert_eq!(card.links[0].source, "docs.example.org");
        assert!(parse(data(json!([{"title":"Missing","source":2}])), &evidence).is_err());
        assert!(parse(data(json!([{"title":"A","source":1},{"title":"B","source":1}])), &evidence).is_err());
        assert!(parse(data(json!([{"title":"Fake","source":1,"url":"https://fake.example.org"}])), &evidence).is_err());
    }
}
