use std::{error::Error, time::Duration};

use reqwest::Url;
use rmcp::{
    ServiceExt,
    model::{CallToolRequestParams, PaginatedRequestParams},
    service::{ClientInitializeError, ServiceError},
    transport::{
        StreamableHttpClientTransport,
        streamable_http_client::{StreamableHttpClientTransportConfig, StreamableHttpError},
    },
};
use serde_json::json;

use crate::{ToolStatus, tool_result::ToolFailure};

use super::{Hit, SearchFailure};

const TOOL: &str = "web_search_exa";
pub(super) const LABEL: &str = "Exa";
pub(super) const ENDPOINT: &str = "https://mcp.exa.ai/mcp?tools=web_search_exa";

pub(super) async fn search(endpoint: &Url, query: &str) -> Result<Vec<Hit>, SearchFailure> {
    let client = mcp_http::Client::builder()
        .no_proxy()
        .redirect(mcp_http::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|error| failure(&error))?;
    let transport = StreamableHttpClientTransport::with_client(
        client,
        StreamableHttpClientTransportConfig::with_uri(endpoint.as_str()),
    );
    let service = ().serve(transport).await.map_err(|error| failure(&error))?;
    let tools = service
        .list_tools(Some(PaginatedRequestParams::default()))
        .await
        .map_err(|error| failure(&error))?;
    if !tools.tools.iter().any(|tool| tool.name == TOOL) {
        return Err("Exa did not offer public web search.".into());
    }
    let args = json!({
        "query": query,
        "numResults": 5,
        "objective": "Find authoritative public pages that answer the search query and return the most relevant passages.",
    });
    let result = service
        .call_tool(
            CallToolRequestParams::new(TOOL)
                .with_arguments(args.as_object().expect("fixed search arguments").clone()),
        )
        .await
        .map_err(|error| failure(&error))?;
    let mut hits = Vec::new();
    let mut observed = false;
    for block in result.content.iter().filter_map(|block| block.as_text()) {
        let lower = block.text.trim().to_ascii_lowercase();
        if result.is_error == Some(true) {
            if lower.contains("rate limit") || lower.contains("too many requests") {
                return Err(SearchFailure::rate_limited(LABEL, None));
            }
            return Err("Exa rejected the search request.".into());
        }
        let parsed = parse_results(&block.text);
        observed |= !parsed.is_empty()
            || lower.starts_with("no results found")
            || lower.starts_with("no search results");
        hits.extend(parsed);
    }
    if !observed {
        return Err("Exa returned no readable search results.".into());
    }
    Ok(hits)
}

fn parse_results(text: &str) -> Vec<Hit> {
    text.trim()
        .split("\n\n---\n\n")
        .filter_map(|entry| {
            let mut lines = entry.trim_start().lines();
            let title = lines.next()?.strip_prefix("Title:")?.trim();
            let url = lines.next()?.strip_prefix("URL:")?.trim();
            let excerpt = lines
                .find_map(|line| {
                    line.strip_prefix("Highlights:")
                        .or_else(|| line.strip_prefix("Text:"))
                })
                .map(|first| {
                    std::iter::once(first)
                        .chain(lines)
                        .collect::<Vec<_>>()
                        .join("\n")
                });
            Some(Hit {
                url: url.into(),
                title: if title == "N/A" {
                    String::new()
                } else {
                    title.into()
                },
                snippets: excerpt.into_iter().collect(),
            })
        })
        .collect()
}

fn failure(error: &(dyn Error + 'static)) -> SearchFailure {
    let mut cause = Some(error);
    while let Some(error) = cause {
        if let Some(ClientInitializeError::TransportError { error, .. }) =
            error.downcast_ref::<ClientInitializeError>()
        {
            cause = Some(error.error.as_ref());
            continue;
        }
        if matches!(
            error.downcast_ref::<ClientInitializeError>(),
            Some(ClientInitializeError::ConnectionClosed(_))
        ) || matches!(
            error.downcast_ref::<ServiceError>(),
            Some(ServiceError::TransportClosed | ServiceError::Timeout { .. })
        ) {
            return SearchFailure::temporary(LABEL);
        }
        if let Some(transport) = error.downcast_ref::<StreamableHttpError<mcp_http::Error>>() {
            match transport {
                StreamableHttpError::HttpStatus(details) => {
                    let delay = details.retry_after.as_deref();
                    match details.status {
                        429 => return SearchFailure::rate_limited(LABEL, delay),
                        503 if delay.is_some() => return SearchFailure::retry_later(LABEL, delay),
                        500..=599 => return SearchFailure::temporary(LABEL),
                        _ => {}
                    }
                }
                StreamableHttpError::Client(error) if error.is_connect() || error.is_timeout() => {
                    return SearchFailure::temporary(LABEL);
                }
                StreamableHttpError::Client(error)
                    if error
                        .status()
                        .is_some_and(|status| matches!(status.as_u16(), 401..=403)) =>
                {
                    return declined();
                }
                StreamableHttpError::AuthRequired(_)
                | StreamableHttpError::InsufficientScope(_) => {
                    return declined();
                }
                // rmcp prefixes unchallenged HTTP auth errors with their status.
                StreamableHttpError::UnexpectedServerResponse(message)
                    if [
                        "HTTP 401 ",
                        "HTTP 401:",
                        "HTTP 402 ",
                        "HTTP 402:",
                        "HTTP 403 ",
                        "HTTP 403:",
                    ]
                    .iter()
                    .any(|prefix| message.starts_with(prefix)) =>
                {
                    return declined();
                }
                StreamableHttpError::UnexpectedEndOfStream
                | StreamableHttpError::TransportChannelClosed => {
                    return SearchFailure::temporary(LABEL);
                }
                _ => {}
            }
        }
        cause = error.source();
    }
    ToolFailure::new(ToolStatus::Unavailable, "Exa public search is unavailable.").into()
}

fn declined() -> SearchFailure {
    ToolFailure::new(
        ToolStatus::PermissionDenied,
        "Exa denied anonymous search access.",
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_titles_urls_and_highlights_from_mcp_content() {
        let hits = parse_results(concat!(
            "Title: N/A\nURL: https://example.com/\nPublished: N/A\nAuthor: N/A\nHighlights:\nLead\n\n...\n\nMore text\n\n",
            "---\n\nTitle: Example site\nURL: https://example.org/\nHighlights:\nSecond",
        ));
        assert_eq!(hits.len(), 2);
        assert!(hits[0].title.is_empty());
        assert_eq!(hits[0].url, "https://example.com/");
        assert_eq!(hits[0].snippets[0].trim(), "Lead\n\n...\n\nMore text");
        assert_eq!(hits[1].title, "Example site");
        assert_eq!(hits[1].url, "https://example.org/");
    }
}
