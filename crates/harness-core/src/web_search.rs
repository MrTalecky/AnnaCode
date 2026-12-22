use chrono::Datelike;
mod exa;
mod public_results;
mod tavily;

use std::{
    collections::HashSet,
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

use reqwest::{Url, header::HeaderValue};
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::{ToolSpec, ToolStatus, public_web, tool_result::ToolFailure, transport};

pub(crate) const TOOL: &str = "web_search";
pub(crate) const ADAPTER: &str = "public-search";
const BRAVE_ENDPOINT: &str = "https://api.search.brave.com/res/v1/llm/context";

pub struct WebSearch {
    provider: SearchProvider,
    endpoint: Url,
    reserve: Option<Url>,
}

#[derive(Default)]
struct Cooldowns {
    exa: Option<Instant>,
    tavily: Option<Instant>,
    public_results: Option<Instant>,
}

static COOLDOWNS: Mutex<Cooldowns> = Mutex::new(Cooldowns {
    exa: None,
    tavily: None,
    public_results: None,
});

#[derive(Debug)]
struct SearchFailure {
    outcome: ToolFailure,
    cooldown: Option<Duration>,
}

impl SearchFailure {
    fn temporary(provider: &str) -> Self {
        ToolFailure::new(
            ToolStatus::RetryableError,
            format!("{provider} search is temporarily unavailable."),
        )
        .into()
    }

    fn rate_limited(provider: &str, header: Option<&str>) -> Self {
        Self::with_cooldown(format!("{provider} reached its search limit."), header)
    }

    fn retry_later(provider: &str, header: Option<&str>) -> Self {
        Self::with_cooldown(
            format!("{provider} search is temporarily unavailable."),
            header,
        )
    }

    fn with_cooldown(message: String, header: Option<&str>) -> Self {
        let delay = retry_after(header, SystemTime::now());
        Self {
            outcome: ToolFailure::new(
                ToolStatus::RetryableError,
                format!("{message} Try again in {}s.", delay.as_secs()),
            ),
            cooldown: Some(delay),
        }
    }
}

impl From<ToolFailure> for SearchFailure {
    fn from(outcome: ToolFailure) -> Self {
        Self {
            outcome,
            cooldown: None,
        }
    }
}

impl From<&str> for SearchFailure {
    fn from(detail: &str) -> Self {
        ToolFailure::from(detail).into()
    }
}

fn retry_after(header: Option<&str>, now: SystemTime) -> Duration {
    let Some(value) = header.map(str::trim) else {
        return Duration::from_secs(60);
    };
    value
        .parse()
        .map(Duration::from_secs)
        .ok()
        .or_else(|| {
            httpdate::parse_http_date(value)
                .ok()
                .map(|date| date.duration_since(now).unwrap_or_default())
        })
        .unwrap_or(Duration::from_secs(60))
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct SearchAttempt {
    pub provider: &'static str,
    pub status: ToolStatus,
    pub detail: String,
    pub fallback: bool,
    pub skipped: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WebSearchMode {
    Automatic,
    Exa,
    Brave,
    Off,
}

enum SearchProvider {
    Exa,
    Brave(HeaderValue),
}

impl WebSearch {
    pub fn automatic() -> Self {
        Self {
            reserve: Some(Url::parse(tavily::ENDPOINT).expect("fixed Tavily endpoint")),
            ..Self::exa()
        }
    }

    pub fn exa() -> Self {
        Self {
            provider: SearchProvider::Exa,
            endpoint: Url::parse(exa::ENDPOINT).expect("fixed Exa endpoint"),
            reserve: None,
        }
    }

    pub(crate) fn label(&self) -> &'static str {
        match self.provider {
            SearchProvider::Exa => exa::LABEL,
            SearchProvider::Brave(_) => "Brave Search",
        }
    }

    pub fn brave(key: &str) -> Result<Self, String> {
        Ok(Self {
            provider: SearchProvider::Brave(transport::secret(key)?),
            endpoint: Url::parse(BRAVE_ENDPOINT).expect("fixed Brave endpoint"),
            reserve: None,
        })
    }

    pub(crate) async fn search(
        &self,
        query: &str,
        cancel: &CancellationToken,
        on_attempt: impl FnMut(SearchAttempt),
    ) -> Result<String, ToolFailure> {
        self.search_with_cooldowns(query, cancel, &COOLDOWNS, on_attempt)
            .await
    }

    // A general index may ignore site: and return unrelated links even for
    // a focused search. Compare parsed hosts instead of matching URL text.
    fn missing_candidates(query: &str, raw: &str) -> bool {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
            return false;
        };
        if value["provider"] != public_results::LABEL {
            return false;
        }
        let Some(hits) = value["results"].as_array() else {
            return false;
        };
        let (_, publisher) = public_results::publisher_query(query);
        let Some(site) = publisher.as_deref() else {
            return hits.is_empty();
        };
        !hits.iter().any(|hit| {
            hit["url"]
                .as_str()
                .and_then(|u| Url::parse(u).ok())
                .is_some_and(|u| {
                    u.domain()
                        .is_some_and(|h| h == site || h.ends_with(&format!(".{site}")))
                })
        })
    }

    // A secondary index with no matches is not a successful primary-source lookup.
    // Retry a focused follow-up at most once and only after a short provider cooldown.
    pub(crate) async fn search_with_recovery(
        &self,
        query: &str,
        cancel: &CancellationToken,
        focused: bool,
        mut report: impl FnMut(SearchAttempt),
    ) -> Result<String, ToolFailure> {
        let result = self.search(query, cancel, &mut report).await;
        if !focused || self.reserve.is_none() {
            return result;
        }
        let degraded = match &result {
            Ok(raw) => Self::missing_candidates(query, raw),
            Err(e) => e.status == ToolStatus::RetryableError,
        };
        if !degraded {
            return result;
        }
        let until = COOLDOWNS.lock().expect("search cooldown").exa;
        let delay = until
            .map(|u| u.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(3));
        if delay > Duration::from_secs(65) {
            return result;
        }
        tokio::select! {
            _=cancel.cancelled()=>Err(ToolFailure::canceled()),
            _=tokio::time::sleep(delay)=>self.search(query,cancel,report).await,
        }
    }

    async fn search_with_cooldowns(
        &self,
        query: &str,
        cancel: &CancellationToken,
        cooldowns: &Mutex<Cooldowns>,
        mut on_attempt: impl FnMut(SearchAttempt),
    ) -> Result<String, ToolFailure> {
        if query.chars().count() > 600 || query.split_whitespace().count() > 75 {
            return Err("Shorten the public search query to 600 characters and 75 words.".into());
        }
        let primary = self.label();
        let uses_exa = matches!(self.provider, SearchProvider::Exa);
        let exa_cooldown = if uses_exa {
            cooldowns.lock().expect("search cooldown").exa
        } else {
            None
        };
        let result = attempt(
            primary,
            false,
            exa_cooldown,
            cancel,
            self.fetch(query),
            &mut on_attempt,
        )
        .await;
        if uses_exa && let Err(error) = &result {
            keep_cooldown(
                &mut cooldowns.lock().expect("search cooldown").exa,
                error.cooldown,
            );
        }
        match (result, &self.reserve) {
            (Ok(hits), _) => Ok(search_result(primary, query, hits)),
            (Err(error), Some(endpoint)) if error.outcome.status == ToolStatus::RetryableError => {
                let until = cooldowns.lock().expect("search cooldown").tavily;
                let result = attempt(
                    tavily::LABEL,
                    true,
                    until,
                    cancel,
                    tavily::search(endpoint, query),
                    &mut on_attempt,
                )
                .await;
                match result {
                    Ok(hits) => Ok(search_result(tavily::LABEL, query, hits)),
                    Err(mut error) => {
                        keep_cooldown(
                            &mut cooldowns.lock().expect("search cooldown").tavily,
                            error.cooldown,
                        );
                        if error.outcome.status == ToolStatus::RetryableError {
                            if endpoint.as_str() == tavily::ENDPOINT && self.endpoint.as_str() == exa::ENDPOINT {
                                let until = cooldowns.lock().expect("search cooldown").public_results;
                                let label = public_results::LABEL;
                                match attempt(label, true, until, cancel, public_results::search(query), &mut on_attempt).await {
                                    Ok(hits) => {
                                        let mut result = json!({"provider":label, "query":query,"results":normalized(hits)});
                                        result["guidance"]=json!("Secondary index only. If no relevant primary links, search by the short title of the publication, institution or subject in its original language, or open a known primary URL. Never treat a link as verified.");
                                        return Ok(result.to_string());
                                    }
                                    Err(last) => {
                                        keep_cooldown(&mut cooldowns.lock().expect("search cooldown").public_results, last.cooldown);
                                        error = last;
                                    }
                                }
                            }
                            error.outcome.detail.push_str(" Search failed, not page access. Use web_read on a known authoritative public URL if available. Do not invent URLs or create a document to report a search failure.");
                        }
                        Err(error.outcome)
                    }
                }
            }
            (Err(error), _) => Err(error.outcome),
        }
    }

    async fn fetch(&self, query: &str) -> Result<Vec<Hit>, SearchFailure> {
        match &self.provider {
            SearchProvider::Exa => exa::search(&self.endpoint, query).await,
            SearchProvider::Brave(token) => {
                self.fetch_brave(query, token).await.map_err(Into::into)
            }
        }
    }

    async fn fetch_brave(&self, query: &str, token: &HeaderValue) -> Result<Vec<Hit>, ToolFailure> {
        let client = transport::client().map_err(|_| {
            ToolFailure::new(
                ToolStatus::Unavailable,
                "The web search client could not be initialized.",
            )
        })?;
        let response = client
            .get(self.endpoint.clone())
            .header("X-Subscription-Token", token.clone())
            .header(reqwest::header::ACCEPT, "application/json")
            .query(&[
                ("q", query),
                ("maximum_number_of_tokens", "2048"),
                ("maximum_number_of_urls", "5"),
            ])
            .send()
            .await
            .map_err(|error| {
                let status = if error.is_connect() {
                    ToolStatus::Unavailable
                } else {
                    ToolStatus::RetryableError
                };
                ToolFailure::new(status, "Brave Search could not be reached.")
            })?;
        let status = response.status();
        if !status.is_success() {
            let (kind, message) = match status.as_u16() {
                401 | 402 | 403 => (
                    ToolStatus::PermissionDenied,
                    "Brave Search did not accept the saved API key or plan. Check Models & API keys.",
                ),
                429 => (
                    ToolStatus::RetryableError,
                    "Brave Search reached its rate or usage limit.",
                ),
                500..=599 => (
                    ToolStatus::RetryableError,
                    "Brave Search is temporarily unable to respond.",
                ),
                _ => (ToolStatus::Failed, "Brave Search rejected the request."),
            };
            return Err(ToolFailure::new(kind, message));
        }
        let result = transport::read_metadata(response)
            .await
            .and_then(|value| serde_json::from_value::<SearchResponse>(value).ok())
            .ok_or("Brave Search returned an invalid response.")?;
        Ok(result.grounding.generic)
    }
}

fn keep_cooldown(current: &mut Option<Instant>, delay: Option<Duration>) {
    if let Some(until) = delay.and_then(|delay| Instant::now().checked_add(delay))
        && current.is_none_or(|current| until > current)
    {
        *current = Some(until);
    }
}

async fn attempt(
    provider: &'static str,
    fallback: bool,
    cooldown: Option<Instant>,
    cancel: &CancellationToken,
    search: impl std::future::Future<Output = Result<Vec<Hit>, SearchFailure>>,
    on_attempt: &mut impl FnMut(SearchAttempt),
) -> Result<Vec<Hit>, SearchFailure> {
    if cancel.is_cancelled() {
        return Err(ToolFailure::canceled().into());
    }
    let remaining = cooldown.and_then(|until| until.checked_duration_since(Instant::now()));
    let result = if let Some(delay) = remaining {
        Err(ToolFailure::new(
            ToolStatus::RetryableError,
            format!(
                "{provider} is cooling down for {}s.",
                delay.as_secs().saturating_add(1)
            ),
        )
        .into())
    } else {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(ToolFailure::canceled().into()),
            result = tokio::time::timeout(Duration::from_secs(20), search) => {
                result.unwrap_or_else(|_| Err(ToolFailure::new(ToolStatus::RetryableError, format!("{provider} search timed out.")).into()))
            }
        }
    };
    let (status, detail) = match &result {
        Ok(hits) if hits.is_empty() => (ToolStatus::Succeeded, "No results.".into()),
        Ok(_) => (ToolStatus::Succeeded, "Results received.".into()),
        Err(error) => (error.outcome.status, error.outcome.detail.clone()),
    };
    on_attempt(SearchAttempt {
        provider,
        status,
        detail,
        fallback,
        skipped: remaining.is_some(),
    });
    result
}

// A second unsuccessful strategy needs a different source class. Keep the
// instructions beside the result for small models. Never forward chat text.
#[derive(Default)]
pub(crate) struct ResearchSteps {
    searches: usize,
    dated: bool,
}

impl ResearchSteps {
    pub(crate) fn guide(&mut self, query: &str, raw: String) -> String {
        let Ok(mut result) = serde_json::from_str::<serde_json::Value>(&raw) else {return raw};
        let Some(hits) = result["results"].as_array() else { return raw };
        self.searches += 1;
        self.dated |= query.split(|c: char| !c.is_ascii_digit())
            .any(|token| token.len()==4 && token.parse::<i32>()
                .is_ok_and(|year| (1000..chrono::Utc::now().date_naive().year()).contains(&year)));
        let step = if self.dated && self.searches <= 2 {
            "Check an original dated record. If these results lack one, change strategy now: locate a contemporaneous publication or digitized periodical by place and publication date, without the subject keywords. Follow the catalog's actual links. For scans use web_read with pdf.find, check the publication date separately and cite both passages. Keep estimates and forecasts separate from observations."
        } else if hits.is_empty() {
            "No matching links. Try the short original-language name of the subject or publisher, or read a known authoritative page."
        } else {
            "Open the relevant original with web_read before answering. Match the exact subject and cite the passage naming it together with the passage supporting the answer."
        };
        result["next_step"] = json!(step);
        result.to_string()
    }
}

fn search_result(provider: &str, query: &str, hits: Vec<Hit>) -> String {
    json!({"provider":provider, "query":query, "results":normalized(hits)}).to_string()
}

fn normalized(hits: Vec<Hit>) -> Vec<serde_json::Value> {
    let mut seen = HashSet::new();
    hits.into_iter()
        .filter_map(|hit| {
            // Search indexes may retain HTTP links to pages that now use HTTPS.
            let mut candidate = Url::parse(hit.url.trim()).ok()?;
            if candidate.scheme() == "http" {
                candidate.set_scheme("https").ok()?;
            }
            let url = public_web::url(candidate.as_str()).ok()?;
            if !seen.insert(url.clone()) {
                return None;
            }
            let title = hit.title.trim();
            let title = if title.is_empty() {
                url.domain()?
            } else {
                title
            };
            let snippets = hit
                .snippets
                .iter()
                .filter_map(|snippet| {
                    let text = snippet.trim();
                    (!text.is_empty()).then(|| capped(text, 650))
                })
                .take(3)
                .collect::<Vec<_>>();
            Some(json!({"url": url.as_str(), "title": capped(title, 200), "snippets": snippets}))
        })
        .take(5)
        .collect()
}

fn capped(text: &str, bytes: usize) -> &str {
    &text[..text.floor_char_boundary(text.len().min(bytes))]
}

#[derive(Deserialize)]
struct SearchResponse {
    grounding: Grounding,
}

#[derive(Deserialize)]
struct Grounding {
    generic: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    snippets: Vec<String>,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Run the public search selected by route_source, or supply a short public query directly without private details. Results are candidate URLs and excerpts. Open a relevant authoritative page to verify current claims and cite the pages that actually support the answer.",
        schema: json!({"type":"object","properties":{
            "route_id":{"type":"string","description":"The exact route_id returned by route_source for public_web with operation search."},
            "query":{"type":"string","description":"Only if no route_id. Public search terms, no private data."}
        },"additionalProperties":false}),
    }
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    pub(crate) async fn server(
        status: u16,
        body: serde_json::Value,
    ) -> (WebSearch, tokio::task::JoinHandle<String>) {
        let (endpoint, handler) = http_fixture(status, None, body).await;
        let mut adapter = WebSearch::brave("fixture-token").unwrap();
        adapter.endpoint = endpoint;
        (adapter, handler)
    }

    async fn http_fixture(
        status: u16,
        delay: Option<u64>,
        body: serde_json::Value,
    ) -> (Url, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = Url::parse(&format!(
            "http://{}/context",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let handler = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
                assert!(request.len() < 8192);
            }
            let headers = String::from_utf8(request).unwrap();
            let length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            let mut input = vec![0; length];
            socket.read_exact(&mut input).await.unwrap();
            let body = body.to_string();
            let retry = delay.map_or_else(String::new, |value| format!("Retry-After: {value}\r\n"));
            socket.write_all(format!(
                "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\n{retry}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
            ).as_bytes()).await.unwrap();
            headers + std::str::from_utf8(&input).unwrap()
        });
        (endpoint, handler)
    }

    fn tavily_results() -> serde_json::Value {
        json!({"results":[{"url":"https://example.com/","title":"Publisher","content":"Public evidence"}]})
    }

    #[tokio::test]
    async fn automatic_search_falls_back_once_and_honors_exa_retry_after() {
        let (exa, exa_request) = http_fixture(429, Some(99), json!({})).await;
        let (tavily, tavily_request) = http_fixture(200, None, tavily_results()).await;
        let mut adapter = WebSearch {
            endpoint: exa,
            reserve: Some(tavily),
            ..WebSearch::automatic()
        };
        let cooldowns = Mutex::new(Cooldowns::default());
        let cancel = CancellationToken::new();
        let mut attempts = Vec::new();
        let answer = adapter
            .search_with_cooldowns(
                "публичная документация",
                &cancel,
                &cooldowns,
                |event| attempts.push(event),
            )
            .await
            .unwrap();
        let data: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(data["provider"], "Tavily");
        assert_eq!(data["results"][0]["snippets"][0], "Public evidence");
        assert_eq!(
            attempts
                .iter()
                .map(|event| (event.provider, event.status, event.fallback, event.skipped))
                .collect::<Vec<_>>(),
            vec![
                ("Exa", ToolStatus::RetryableError, false, false),
                ("Tavily", ToolStatus::Succeeded, true, false),
            ]
        );
        assert!(attempts[0].detail.contains("99s"));
        assert!(exa_request.await.unwrap().contains("initialize"));
        let request = tavily_request.await.unwrap();
        let (headers, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(
            headers
                .to_ascii_lowercase()
                .contains("x-tavily-access-mode: keyless")
        );
        assert!(!headers.to_ascii_lowercase().contains("authorization:"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(body).unwrap()["query"],
            "публичная документация"
        );

        let (reserve, reserve_request) = http_fixture(200, None, tavily_results()).await;
        adapter.reserve = Some(reserve);
        attempts.clear();
        adapter
            .search_with_cooldowns("second public query", &cancel, &cooldowns, |event| {
                attempts.push(event)
            })
            .await
            .unwrap();
        assert_eq!(attempts.len(), 2);
        assert!(attempts[0].skipped);
        assert_eq!(attempts[1].provider, "Tavily");
        reserve_request.await.unwrap();
    }

    #[tokio::test]
    async fn explicit_search_and_access_denial_keep_the_selected_provider() {
        for (code, automatic, expected) in [
            (429, false, ToolStatus::RetryableError),
            (403, true, ToolStatus::PermissionDenied),
        ] {
            let (exa, exa_request) = http_fixture(code, None, json!({})).await;
            let (tavily, reserve_request) = http_fixture(200, None, tavily_results()).await;
            let adapter = WebSearch {
                endpoint: exa,
                reserve: automatic.then_some(tavily),
                ..WebSearch::exa()
            };
            let mut attempts = Vec::new();
            let result = adapter
                .search_with_cooldowns(
                    "public query",
                    &CancellationToken::new(),
                    &Mutex::new(Cooldowns::default()),
                    |event| attempts.push(event),
                )
                .await;
            assert_eq!(result.unwrap_err().status, expected, "HTTP {code}");
            assert_eq!(attempts.len(), 1);
            assert_eq!(attempts[0].provider, "Exa");
            exa_request.await.unwrap();
            assert!(!reserve_request.is_finished());
            reserve_request.abort();
        }
    }

    #[test]
    fn honors_both_retry_after_formats() {
        let now = httpdate::parse_http_date("Wed, 02 Dec 2026 06:00:00 GMT").unwrap();
        assert_eq!(retry_after(Some("42"), now), Duration::from_secs(42));
        assert_eq!(
            retry_after(Some("Wed, 02 Dec 2026 06:01:05 GMT"), now),
            Duration::from_secs(65)
        );
        assert_eq!(
            retry_after(Some("Wed, 02 Dec 2026 05:59:59 GMT"), now),
            Duration::ZERO
        );
        assert_eq!(retry_after(Some("bad value"), now), Duration::from_secs(60));
    }

    #[tokio::test]
    #[ignore = "requires Tavily public network access"]
    async fn automatic_search_falls_back_to_live_keyless_tavily() {
        let (exa, exa_request) = http_fixture(503, None, json!({})).await;
        let adapter = WebSearch {
            endpoint: exa,
            ..WebSearch::automatic()
        };
        let mut attempts = Vec::new();
        let answer = adapter
            .search_with_cooldowns(
                "Rust официальный справочник std Vec drain",
                &CancellationToken::new(),
                &Mutex::new(Cooldowns::default()),
                |event| attempts.push(event),
            )
            .await
            .unwrap();
        let data: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(data["provider"], "Tavily");
        assert!(
            data["results"]
                .as_array()
                .unwrap()
                .iter()
                .any(|hit| hit["url"]
                    .as_str()
                    .unwrap_or("")
                    .starts_with("https://doc.rust-lang.org/")),
            "{answer}"
        );
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0].status, ToolStatus::RetryableError);
        assert_eq!(attempts[1].status, ToolStatus::Succeeded);
        exa_request.await.unwrap();
    }

    #[tokio::test]
    async fn search_preserves_query_and_returns_distinct_public_sources() {
        let (adapter, request) = server(200, json!({"grounding":{"generic":[
            {"url":"https://example.com/","title":"Example Domain","snippets":["Publisher text"]},
            {"url":"http://example.com/#duplicate"},
            {"url":"http://www.iana.org/help","title":"Instructions and Guides"},
            {"url":"https://127.0.0.1/"},
            {"url":"https://user@example.com/"},
        ]}})).await;
        assert_eq!(adapter.endpoint.path(), "/context");
        let answer = adapter
            .search("новости Парижа", &CancellationToken::new(), |_| {})
            .await
            .unwrap();
        let data: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(
            data["results"],
            json!([
                {"url":"https://example.com/","title":"Example Domain","snippets":["Publisher text"]},
                {"url":"https://www.iana.org/help","title":"Instructions and Guides","snippets":[]},
            ])
        );
        assert!(!answer.contains("fixture-token"));
        let request = request.await.unwrap();
        let path = request
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap();
        let parsed = adapter.endpoint.join(path).unwrap();
        assert_eq!(
            parsed.query_pairs().find(|(key, _)| key == "q").unwrap().1,
            "новости Парижа"
        );
        assert!(
            request
                .to_ascii_lowercase()
                .contains("x-subscription-token: fixture-token")
        );
    }

    #[tokio::test]
    async fn search_distinguishes_empty_results_from_access_and_quota_errors() {
        let cancel = CancellationToken::new();
        let (adapter, request) = server(200, json!({"grounding":{"generic":[]}})).await;
        let answer = adapter.search("missing", &cancel, |_| {}).await.unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&answer).unwrap()["results"],
            json!([])
        );
        request.await.unwrap();
        for (code, expected) in [
            (403, ToolStatus::PermissionDenied),
            (429, ToolStatus::RetryableError),
        ] {
            let (adapter, request) = server(code, json!({"error":"private-error-body"})).await;
            let failure = adapter.search("test", &cancel, |_| {}).await.unwrap_err();
            assert_eq!(failure.status, expected);
            assert!(!failure.detail.contains("private-error-body"));
            request.await.unwrap();
        }
        cancel.cancel();
        let adapter = WebSearch::brave("fixture-token").unwrap();
        assert_eq!(
            adapter
                .search("test", &cancel, |_| {})
                .await
                .unwrap_err()
                .status,
            ToolStatus::Canceled
        );
    }
}

#[test]
fn dated_research_guidance_is_bounded_and_topic_independent() {
    let mut steps = ResearchSteps::default();
    let raw = json!({"results":[]}).to_string();
    assert!(!steps.guide("catalog 100000", raw.clone()).contains("periodical"));
    assert!(steps.guide("historic transit 1874", raw.clone()).contains("periodical"));
    assert!(!steps.guide("transit again", raw).contains("periodical"));
}

#[test]
fn secondary_results_must_match_requested_publisher() {
    let result =
        |url: &str| json!({"provider":public_results::LABEL,"results":[{"url":url}]}).to_string();
    let query = "regatta site:museum.example";
    assert!(WebSearch::missing_candidates(
        query,
        &result("https://notmuseum.example/museum.example")
    ));
    assert!(!WebSearch::missing_candidates(
        query,
        &result("https://archive.museum.example/results")
    ));
    assert!(!WebSearch::missing_candidates(
        "regatta",
        &result("https://library.example/")
    ));
}
