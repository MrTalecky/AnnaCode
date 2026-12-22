// Bibliography discovery only. Never cite a URL just because another page links to it.
use super::{Hit, SearchFailure, Url, public_web, transport};
use serde_json::Value;
use std::collections::HashSet;

pub(super) const LABEL: &str = "Wikipedia references";

pub(super) async fn search(query: &str) -> Result<Vec<Hit>, SearchFailure> {
    let unavailable = || SearchFailure::temporary(LABEL);
    let lang = if query
        .chars()
        .any(|ch| matches!(ch,'а'..='я'|'А'..='Я'|'ё'|'Ё'))
    {
        "ru"
    } else {
        "en"
    };
    // MediaWiki indexes article text. Apply a publisher constraint to its
    // external references before ranking or deduplicating candidates.
    let (topic, _) = publisher_query(query);
    if topic.is_empty() {
        return Ok(Vec::new());
    }
    let response = transport::client()
        .map_err(|_| unavailable())?
        .get(format!("https://{lang}.wikipedia.org/w/api.php"))
        .header(
            "User-Agent",
            "AnnaCode/0.1 (https://github.com/MrTalecky/AnnaCode)",
        )
        .query(&[
            ("action", "query"),
            ("generator", "search"),
            ("gsrsearch", topic.as_str()),
            ("gsrlimit", "3"),
            ("prop", "extlinks|info"),
            ("inprop", "url"),
            ("ellimit", "100"),
            ("format", "json"),
            ("formatversion", "2"),
        ])
        .send()
        .await
        .map_err(|_| unavailable())?;
    if response.status().as_u16() == 429 {
        return Err(SearchFailure::rate_limited(
            LABEL,
            response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()),
        ));
    }
    let body = transport::read_metadata(response)
        .await
        .ok_or_else(unavailable)?;
    if body.get("error").is_some() {
        return Err(unavailable());
    }
    Ok(candidates(&body, query))
}

pub(super) fn publisher_query(query: &str) -> (String, Option<String>) {
    let mut publisher = None;
    let mut terms = Vec::new();
    for token in query.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        if let Some(domain) = lower.strip_prefix("site:")
            && domain.contains('.')
            && domain.split('.').all(|label| {
                !label.is_empty()
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            publisher.get_or_insert_with(|| domain.to_owned());
        } else {
            terms.push(token);
        }
    }
    (terms.join(" "), publisher)
}

fn candidates(body: &Value, query: &str) -> Vec<Hit> {
    let mut pages = body["query"]["pages"]
        .as_array()
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    pages.sort_by_key(|page| page["index"].as_u64().unwrap_or(u64::MAX));
    let mut external = Vec::new();
    let mut indexes = Vec::new();
    let query = query.to_lowercase();
    let (query, publisher) = publisher_query(&query);
    let words = |s: &str| {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|s| s.chars().count() >= 2)
            .map(|w| w.chars().take(5).collect::<String>())
            .collect::<HashSet<_>>()
    };
    let terms = words(&query);
    for (index, page) in pages.into_iter().enumerate() {
        let Some(title) = page["title"].as_str() else {
            continue;
        };
        // A broad article matching only one word of a long question does not
        // make its unrelated outbound links useful research candidates.
        let title_terms = words(&title.to_lowercase());
        let matches = terms.intersection(&title_terms).count();
        let relevant = matches >= 2 || (matches > 0 && terms.len() <= 2);
        if publisher.is_none()
            && relevant
            && let Some(url) = page["fullurl"].as_str()
        {
            indexes.push(Hit {
                url: url.into(),
                title: format!("Bibliography: {title}"),
                snippets: vec![],
            });
        }
        for item in page["extlinks"].as_array().into_iter().flatten() {
            let Some(mut url) = item["url"].as_str().and_then(|s| Url::parse(s).ok()) else {
                continue;
            };
            if url.scheme() == "http" {
                let _ = url.set_scheme("https");
            }
            let Ok(url) = public_web::url(url.as_str()) else {
                continue;
            };
            if url.as_str().len() > 400 || url.query().is_some() {
                continue;
            }
            if let Some(domain) = publisher.as_deref()
                && !url
                    .domain()
                    .is_some_and(|host| host == domain || host.ends_with(&format!(".{domain}")))
            {
                continue;
            }
            let path = url.as_str().to_lowercase();
            let overlap = query
                .split_whitespace()
                .filter(|w| w.len() >= 3 && path.contains(w))
                .take(5)
                .count();
            if !relevant && overlap == 0 {
                continue;
            }
            let score = matches * 3
                + overlap * 3
                + usize::from(path.ends_with(".pdf"))
                + (2 - index.min(2));
            external.push((std::cmp::Reverse(score), url, title));
        }
    }
    external.sort_by_key(|row| row.0);
    let mut domains = HashSet::new();
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for (_, url, title) in external {
        let domain = url.domain().unwrap_or_default();
        if !seen.insert(url.clone()) || (publisher.is_none() && !domains.insert(domain.to_owned()))
        {
            continue;
        }
        hits.push(Hit{url:url.to_string(),title:format!("{domain} — referenced by {title}"),
            snippets:vec!["Unverified external link. Check relevance, date and authorship with web_read before citing.".into()]});
        if hits.len() == 4 {
            break;
        }
    }
    if let Some(index) = indexes.into_iter().next() {
        hits.push(index);
    }
    hits
}

#[test]
fn bibliography_exposes_distinct_public_leads_without_secrets() {
    let body = serde_json::json!({"query":{"pages":[{"title":"Topic","fullurl":"https://example.org/index","extlinks":[
        {"url":"http://archive.example.org/a"},{"url":"https://archive.example.org/1980.pdf"},
        {"url":"https://secret.example.org/a?token=x"},{"url":"file:///tmp/test"},{"url":"http://localhost/x"}]}]}});
    let hits = candidates(&body, "Topic 1980");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].url, "https://archive.example.org/1980.pdf");
    assert!(candidates(&body, "Topic another thing").is_empty());
    assert!(candidates(&Value::Null, "").is_empty());
}

#[test]
fn publisher_scope_applies_before_bibliography_truncation() {
    let body = serde_json::json!({"query":{"pages":[{"title":"History 1980","fullurl":"https://index.example/article","extlinks":[
        {"url":"https://notmuseum.example/history/1980.pdf"},{"url":"https://museum.example/issue"},
        {"url":"https://museum.example/issue"},{"url":"https://museum.example/record"},{"url":"https://archives.museum.example/notice"}]}]}});
    for query in [
        "History 1980 site:museum.example",
        "site:museum.example History 1980",
        "History SITE:Museum.example 1980",
    ] {
        assert_eq!(publisher_query(query).0, "History 1980");
        let hits = candidates(&body, query);
        assert_eq!(hits.len(), 3);
        assert!(
            hits.iter()
                .all(|h| !h.url.contains("notmuseum") && !h.url.contains("index.example"))
        );
    }
}
