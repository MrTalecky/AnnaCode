use reqwest::{Url, header};
use serde::Deserialize;
use serde_json::json;

use crate::{ToolStatus, tool_result::ToolFailure, transport};

use super::{Hit, SearchFailure};

pub(super) const ENDPOINT: &str = "https://api.tavily.com/search";
pub(super) const LABEL: &str = "Tavily";

pub(super) async fn search(endpoint: &Url, query: &str) -> Result<Vec<Hit>, SearchFailure> {
    let client = transport::client().map_err(|_| SearchFailure::temporary(LABEL))?;
    let response = client
        .post(endpoint.clone())
        .header("X-Tavily-Access-Mode", "keyless")
        .json(&json!({"query": query, "search_depth": "basic", "max_results": 5}))
        .send()
        .await
        .map_err(|_| SearchFailure::temporary(LABEL))?;
    let status = response.status();
    let retry_after = response
        .headers()
        .get(header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok());
    match status.as_u16() {
        429 => return Err(SearchFailure::rate_limited(LABEL, retry_after)),
        503 if retry_after.is_some() => return Err(SearchFailure::retry_later(LABEL, retry_after)),
        408 | 500..=599 => return Err(SearchFailure::temporary(LABEL)),
        401..=403 => {
            return Err(ToolFailure::new(
                ToolStatus::PermissionDenied,
                "Tavily denied anonymous search access.",
            )
            .into());
        }
        _ if !status.is_success() => {
            return Err(ToolFailure::from("Tavily rejected the search request.").into());
        }
        _ => {}
    }
    let body = transport::read_metadata(response)
        .await
        .and_then(|value| serde_json::from_value::<SearchResponse>(value).ok())
        .ok_or("Tavily returned an invalid search response.")?;
    Ok(body
        .results
        .into_iter()
        .map(|result| Hit {
            url: result.url,
            title: result.title,
            snippets: vec![result.content],
        })
        .collect())
}

#[derive(Deserialize)]
struct SearchResponse {
    results: Vec<SearchResult>,
}

#[derive(Deserialize)]
struct SearchResult {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    content: String,
}
