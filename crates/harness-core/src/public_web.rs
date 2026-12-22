use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use reqwest::{Url, header};
use scraper::{ElementRef, Html};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::{web_pdf, ToolStatus, tool_result::ToolFailure};

const EVIDENCE_LIMIT: usize = 32 * 1024;
const HTML_DOWNLOAD_LIMIT: usize = 512 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SectionRequest {
    pub(crate) from: String,
    pub(crate) through: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct SectionScope {
    from: Heading,
    through: Heading,
    end_before: Option<Heading>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Heading {
    anchor: Option<String>,
    title: String,
    level: u8,
}

fn valid_anchor(anchor: &str) -> bool {
    !anchor.is_empty() && anchor.len() <= 120
        && !anchor.chars().any(|ch| ch.is_control() || ch.is_whitespace())
}


pub(crate) fn url(text: &str) -> Result<Url, ToolFailure> {
    let mut url = Url::parse(text).map_err(|_| "Enter a public HTTPS page URL.")?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !url
            .domain()
            .is_some_and(|host| host.trim_end_matches('.').contains('.'))
    {
        return Err(
            "Web reads require a public HTTPS hostname without credentials or a custom port."
                .into(),
        );
    }
    url.set_fragment(None);
    Ok(url)
}

#[cfg(test)]
tokio::task_local! {
    static FIXTURE_PAGES: std::collections::BTreeMap<String, String>;
}

#[cfg(test)]
pub(crate) async fn with_fixture_pages<T>(
    pages: std::collections::BTreeMap<String, String>,
    future: impl std::future::Future<Output = T>,
) -> T {
    FIXTURE_PAGES.scope(pages, future).await
}

pub(crate) async fn read(url: Url, cancel: &CancellationToken) -> Result<String, ToolFailure> {
    read_with_redirects(url, cancel, true, None, None, None).await
}

pub(crate) enum View {
    Pdf(web_pdf::Options),
    Links(u32),
    Find(String),
}

#[cfg(test)]
pub(crate) async fn read_view(url: Url, cancel: &CancellationToken, view: &View) -> Result<String, ToolFailure> {
    read_with_redirects(url, cancel, true, None, Some(view), None).await
}

pub(crate) async fn read_exact(url: Url, cancel: &CancellationToken) -> Result<String, ToolFailure> {
    read_with_redirects(url, cancel, false, None, None, None).await
}

pub(crate) async fn read_section(
    url: Url, cancel: &CancellationToken, section: &SectionRequest,
) -> Result<String, ToolFailure> {
    if !valid_anchor(&section.from) || section.through.as_deref().is_some_and(|id| !valid_anchor(id)) {
        return Err("Use exact heading anchors from the web reader's heading list.".into());
    }
    read_with_redirects(url, cancel, true, Some(section), None, None).await
}

// Keep only the most recent PDF in this turn. Never share bytes across users,
// turns or verification reads. Match the entire request URL including query.
#[derive(Default)]
pub(crate) struct TurnPdf(Option<(Url, Url, Vec<u8>)>);

impl TurnPdf {
    pub(crate) async fn read(&mut self, url: Url, cancel: &CancellationToken, view: Option<&View>) -> Result<String, ToolFailure> {
        read_with_redirects(url, cancel, true, None, view, Some(self)).await
    }
}

async fn read_with_redirects(
    url: Url, cancel: &CancellationToken, follow_redirects: bool, section: Option<&SectionRequest>, view: Option<&View>, cache: Option<&mut TurnPdf>,
) -> Result<String, ToolFailure> {
    #[cfg(test)]
    if let Ok(result) = FIXTURE_PAGES.try_with(|pages| pages.get(url.as_str()).cloned()) {
        if cancel.is_cancelled() {
            return Err(ToolFailure::canceled());
        }
        let page = result.ok_or_else(|| ToolFailure::new(ToolStatus::Unavailable, "No test page for this URL."))?;
        if page == "fixture:scan" {
            let bytes = tokio::fs::read(std::env::var_os("ANNA_REPLAY_ARCHIVE").unwrap()).await.unwrap();
            return web_pdf::extract(&url, &bytes, match view { Some(View::Pdf(opt)) => Some(opt), _ => None }).await;
        }
        if page.starts_with('<') {
            return page_evidence(&url, "text/html", &page, false, section, view);
        }
        if section.is_some() {
            return Err("The test page has no HTML headings.".into());
        }
        return Ok(page);
    }
    let seconds = if matches!(view, Some(View::Pdf(_))) || url.path().to_ascii_lowercase().ends_with(".pdf") { 180 } else { 60 };
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(ToolFailure::canceled()),
        result = tokio::time::timeout(Duration::from_secs(seconds), fetch(url, follow_redirects, section, view, cache)) => {
            result.map_err(|_| ToolFailure::new(ToolStatus::RetryableError, "The public page did not respond in time."))?
        },
    }
}

async fn public_client(page: &Url) -> Result<reqwest::Client, ToolFailure> {
    let host = page.domain().ok_or("Public hostname is missing.")?;
    let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host, 443))
        .await
        .map_err(|_| {
            ToolFailure::new(
                ToolStatus::Unavailable,
                "The public hostname could not be resolved.",
            )
        })?
        .collect();
    if addresses.is_empty()
        || addresses
            .iter()
            .any(|address| !public_address(address.ip()))
    {
        return Err(ToolFailure::new(
            ToolStatus::PermissionDenied,
            "The hostname does not resolve exclusively to public addresses.",
        ));
    }
    // Pin DNS for this hop. Every redirect is validated and resolved again.
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, &addresses)
        .build()
        .map_err(|_| {
            ToolFailure::new(
                ToolStatus::Unavailable,
                "The public web client could not be initialized.",
            )
        })?;
    Ok(client)
}

/// Fetch only a small raster icon from the source's own public origin.
pub async fn source_icon(host: &str) -> Option<String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let page = url(&format!("https://{host}/favicon.ico")).ok()?;
    if page.domain()? != host { return None; }
    tokio::time::timeout(Duration::from_secs(4), async {
        let mut response = public_client(&page).await.ok()?.get(page).send().await.ok()?;
        if !response.status().is_success() { return None; }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if data.len() + chunk.len() > 64 * 1024 { return None; }
            data.extend_from_slice(&chunk);
        }
        let mime = if data.starts_with(b"\x00\x00\x01\x00") { "image/x-icon" }
            else if data.starts_with(b"\x89PNG\r\n\x1a\n") { "image/png" }
            else { return None; };
        Some(format!("data:{mime};base64,{}", STANDARD.encode(data)))
    }).await.ok().flatten()
}

fn product_image_url(page: &Url, input: &str) -> Option<Url> {
    let document = Html::parse_document(input);
    let meta = |selector| {
        let selector = scraper::Selector::parse(selector).ok()?;
        document.select(&selector).next()?.value().attr("content")
    };
    if !meta("meta[property='og:type']").is_some_and(|kind| kind.trim().eq_ignore_ascii_case("product"))
        && meta("meta[property='product:price:amount']").is_none()
    {
        return None;
    }
    let candidate = page.join(meta("meta[property='og:image']")?.trim()).ok()?;
    let image = url(candidate.as_str()).ok()?;
    (page.origin() == image.origin()).then_some(image)
}

pub(crate) async fn product_thumbnail(image: &Url, cancel: &CancellationToken) -> Option<String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    let fetch = async {
        let mut response = public_client(image).await.ok()?.get(image.clone()).send().await.ok()?;
        if !response.status().is_success() {
            return None;
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if data.len() + chunk.len() > 96 * 1024 {
                return None;
            }
            data.extend_from_slice(&chunk);
        }
        let mime = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
            "image/jpeg"
        } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else {
            return None;
        };
        Some(format!("data:{mime};base64,{}", STANDARD.encode(data)))
    };
    tokio::select! {
        _ = cancel.cancelled() => None,
        result = tokio::time::timeout(Duration::from_secs(3), fetch) => result.ok().flatten(),
    }
}

async fn fetch(
    mut page: Url, follow_redirects: bool, section: Option<&SectionRequest>, view: Option<&View>, cache: Option<&mut TurnPdf>,
) -> Result<String, ToolFailure> {
    if let Some((request,source,bytes)) = cache.as_ref().and_then(|c|c.0.as_ref())
        && request == &page && matches!(view, None | Some(View::Pdf(_))) {
        return web_pdf::extract(source, bytes, match view { Some(View::Pdf(opt)) => Some(opt), _ => None }).await;
    }
    let request = page.clone();
    for _ in 0..5 {
        let client = public_client(&page).await?;
        let mut response = tokio::time::timeout(Duration::from_secs(15), client
            .get(page.clone())
            .header(header::ACCEPT, "text/html, text/plain, application/json, application/pdf, application/octet-stream")
            .send()).await
            .map_err(|_| ToolFailure::new(ToolStatus::RetryableError, "Timed out waiting for response headers."))?
            .map_err(|error| {
                let status = if error.is_connect() {
                    ToolStatus::Unavailable
                } else {
                    ToolStatus::Failed
                };
                ToolFailure::new(status, "The public page could not be downloaded.")
            })?;
        let status_code = response.status();
        if status_code.is_redirection() {
            if !follow_redirects {
                return Err("The exact verification URL redirected. The source write remains unresolved.".into());
            }
            let location = response
                .headers()
                .get(header::LOCATION)
                .and_then(|location| location.to_str().ok())
                .ok_or("The page sent an invalid redirect.")?;
            let next = page
                .join(location)
                .map_err(|_| "The page sent an invalid redirect.")?;
            page = url(next.as_str()).map_err(|_| {
                ToolFailure::new(
                    ToolStatus::PermissionDenied,
                    "The page redirected outside the public HTTPS route.",
                )
            })?;
            continue;
        }
        return document(&page, &mut response, section, view, cache.map(|c|(c, request))).await;
    }
    Err("The public page exceeded the redirect limit.".into())
}

async fn document(
    page: &Url, response: &mut reqwest::Response, section: Option<&SectionRequest>, view: Option<&View>, cache: Option<(&mut TurnPdf, Url)>,
) -> Result<String, ToolFailure> {
    let status = response.status();
    if matches!(status.as_u16(), 401 | 403 | 407) {
        return Err(ToolFailure::new(
            ToolStatus::PermissionDenied,
            "The page requires access that an anonymous request does not have.",
        ));
    }
    if status.as_u16() == 429 || status.is_server_error() {
        return Err(ToolFailure::new(
            ToolStatus::RetryableError,
            format!("The public page returned HTTP {}.", status.as_u16()),
        ));
    }
    if !status.is_success() {
        return Err(format!("The public page returned HTTP {}.", status.as_u16()).into());
    }
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let is_pdf = content_type == "application/pdf"
        || (matches!(content_type.as_str(), "application/octet-stream" | "") && page.path().to_ascii_lowercase().ends_with(".pdf"));
    if is_pdf && (section.is_some() || matches!(view, Some(View::Links(_) | View::Find(_)))) || !is_pdf && matches!(view, Some(View::Pdf(_))) {
        return Err("The requested section or PDF options do not match the response type.".into());
    }
    if !is_pdf && !matches!(
        content_type.as_str(),
        "text/plain" | "text/csv" | "text/html" | "application/json" | "application/xhtml+xml" | "text/markdown"
    ) {
        return Err(ToolFailure::new(
            ToolStatus::Unavailable,
            "The public web reader supports text, HTML, Markdown, PDF and JSON pages.",
        ));
    }
    let html = matches!(content_type.as_str(), "text/html" | "application/xhtml+xml");
    let download_limit = if is_pdf { web_pdf::MAX_BYTES } else if !html && matches!(view,Some(View::Find(_))) {
        8 * 1024 * 1024
    } else if html {
        HTML_DOWNLOAD_LIMIT
    } else {
        EVIDENCE_LIMIT
    };
    let mut bytes = Vec::new();
    let mut truncated = false;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "The public page response was interrupted.")?
    {
        let remaining = download_limit - bytes.len();
        bytes.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
        if chunk.len() > remaining {
            truncated = true;
            break;
        }
    }
    if is_pdf {
        if truncated { return Err("PDF exceeds the 32 MiB download limit.".into()); }
        let result = web_pdf::extract(page, &bytes, match view { Some(View::Pdf(opt)) => Some(opt), _ => None }).await;
        if result.is_ok() && let Some((cache, request)) = cache {
            cache.0 = Some((request, page.clone(), bytes));
        }
        return result;
    }
    page_evidence(page, &content_type, &String::from_utf8_lossy(&bytes), truncated, section, view)
}

fn page_evidence(
    page: &Url, content_type: &str, downloaded: &str, truncated: bool,
    section: Option<&SectionRequest>, view: Option<&View>,
) -> Result<String, ToolFailure> {
    let html = matches!(content_type, "text/html" | "application/xhtml+xml");
    if section.is_some() && (!html || truncated) {
        return Err("A scoped read requires a complete HTML download with identifiable headings.".into());
    }
    let mut scope = None;
    let mut headings = Vec::new();
    let mut links = Vec::new();
    let (content, evidence_truncated) = if let Some(View::Find(term)) = view {
        let visible;
        let text = if html {
            let document = Html::parse_document(downloaded);
            visible = visible_text_limit(content_root(&document), None, HTML_DOWNLOAD_LIMIT);
            &visible
        } else { downloaded };
        let re = regex::RegexBuilder::new(&regex::escape(term.trim())).case_insensitive(true)
            .build().map_err(|_| "Invalid literal search.")?;
        let Some(hit) = re.find(text) else {
            return Err(if truncated { "Not found in downloaded prefix. Source truncated." }
                else { "No matching text in this response." }.into());
        };
        let start = text.ceil_char_boundary(hit.start().saturating_sub(600));
        let end = text.floor_char_boundary((hit.end()+1600).min(text.len()));
        (text[start..end].to_owned(),start>0 || end<text.len())
    } else if html {
        let document = Html::parse_document(downloaded);
        if let Some(section) = section {
            let (body, selected) = section_evidence(&document, section)?;
            scope = Some(selected);
            bounded_text(body.trim())
        } else {
            headings = page_headings(content_root(&document))
                .filter_map(|(element, level)| {
                    element.value().id().filter(|id| valid_anchor(id))?;
                    Some(heading(element, level))
                }).take(80).collect();
            let mut seen = std::collections::HashSet::new();
            for a in content_root(&document).descendent_elements().filter(|a| a.value().name()=="a") {
                if hidden_element(a) || a.ancestors().filter_map(ElementRef::wrap).any(hidden_element) { continue; }
                let Some(href) = a.attr("href").filter(|h| !h.starts_with('#') && !h.is_empty()) else {continue};
                let Ok(link) = page.join(href) else {continue};
                if link.as_str().len()>400 || url(link.as_str()).is_err() || link.query().is_some()
                    || !seen.insert(link.to_string()) {continue;}
                let label = a.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                let pdf = link.path().to_ascii_lowercase().ends_with(".pdf");
                links.push((!pdf,json!({"url":link.as_str(),"title":label.chars().take(240).collect::<String>()})));

            }
            // Some catalog viewers expose the download only in embedded metadata.
            // Treat it solely as untrusted link candidates. Never execute page scripts.
            let pattern = regex::Regex::new(r#"(?i)"[a-z0-9_-]{1,48}"\s*:\s*"(https?://[^"?#\s\\]{1,380}\.pdf)""#).unwrap();
            for entry in pattern.captures_iter(downloaded) {
                let target = entry[1].strip_prefix("http://").map(|rest| format!("https://{rest}"))
                    .unwrap_or_else(||entry[1].to_owned());
                let Ok(link) = url(&target) else { continue };
                if seen.insert(link.to_string()) {
                    links.push((false,json!({"url":link.as_str(),"title":"PDF link in page metadata"})));
                }
            }
            html_evidence(&document)
        }
    } else if !truncated && let Some(summary) = nhl_game_statistics(page, downloaded) {
        (summary, false)
    } else {
        bounded_text(downloaded)
    };
    let mut reference = page.clone();
    if !reference.query().is_some_and(|q|q.strip_prefix("page=").is_some_and(|n|!n.is_empty() && n.len()<=5 && n.bytes().all(|b|b.is_ascii_digit()))) {
        reference.set_query(None);
    }
    let mut result = json!({
        "url": reference.as_str(),
        "content_type": content_type,
        "truncated": truncated || evidence_truncated,
        "product_image": if html && section.is_none() { product_image_url(page, downloaded).map(|url| url.to_string()) } else { None },
        "content": content
    });
    let index = match view { Some(View::Links(n)) => *n as usize, _ => 1 };
    let offset = index.saturating_sub(1).saturating_mul(20);
    if index == 0 || (index > 1 && offset >= links.len()) {
        return Err(format!("Invalid link_page. Found {} links, 20 per page.", links.len()).into());
    }
    if !links.is_empty() {
        result["link_count"] = json!(links.len());
        if index>1 { result["link_page"]=json!(index); }
        if links.len() > offset+20 { result["next_link_page"] = json!(index+1); }
        links.sort_by_key(|(other,l)| (*other, !l["title"].as_str().is_some_and(|s|s.chars().filter(char::is_ascii_digit).count()>=5)));
        result["links"] = json!(links.into_iter().skip(offset).take(20).map(|(_,link)|link).collect::<Vec<_>>());
    }
    if let Some(scope) = scope {
        result["section"] = json!(scope);
    } else if !truncated && !headings.is_empty() {
        result["headings"] = json!(headings);
    }
    Ok(result.to_string())
}

fn nhl_game_statistics(page: &Url, input: &str) -> Option<String> {
    if page.host_str()? != "api-web.nhle.com" {
        return None;
    }
    let id = page.path().strip_prefix("/v1/gamecenter/")?.strip_suffix("/right-rail")?;
    if id.len() != 10 || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let game: serde_json::Value = serde_json::from_str(input).ok()?;
    let rows = game["teamGameStats"].as_array()?;
    let mut summary = vec![format!("NHL GameCenter match {id}. Team statistics in home / away order.")];
    for row in rows.iter().take(20) {
        let Some(category) = row["category"].as_str().filter(|value| {
            value.len() <= 60 && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
        }) else { continue; };
        let value = |key| match &row[key] {
            serde_json::Value::Number(number) => Some(number.to_string()),
            serde_json::Value::String(text) if text.len() <= 32 && text.bytes().all(|byte|
                byte.is_ascii_digit() || matches!(byte, b'/' | b'.' | b'%' | b'-' | b':')) => Some(text.clone()),
            _ => None,
        };
        if let (Some(home), Some(away)) = (value("homeValue"), value("awayValue")) {
            summary.push(format!("{category}: home {home}; away {away}."));
        }
    }
    (summary.len() > 1).then(|| summary.join("\n"))
}

fn content_root(document: &Html) -> ElementRef<'_> {
    let root = document.root_element();
    root.descendent_elements().find(|element| {
        element.value().name() == "main" || element.value().attr("role") == Some("main")
    }).unwrap_or(root)
}

fn html_evidence(document: &Html) -> (String, bool) {
    let root = document.root_element();
    let title: String = root.descendent_elements()
        .find(|element| element.value().name() == "title")
        .map_or_else(String::new, |element| element.text().collect());
    let mut body = visible_text(content_root(document), None);
    if body.is_empty() {
        body = visible_text(root, None);
    }
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if !title.is_empty() && body.lines().next() != Some(title.as_str()) {
        body = format!("{title}\n\n{body}");
    }
    bounded_text(body.trim())
}

fn hidden_element(element: ElementRef<'_>) -> bool {
    let value = element.value();
    value.attr("hidden").is_some() || value.attr("aria-hidden") == Some("true")
        || matches!(value.name(), "head" | "script" | "style" | "noscript" | "template" | "svg" | "nav" | "footer")
}

fn page_headings(root: ElementRef<'_>) -> impl Iterator<Item = (ElementRef<'_>, u8)> {
    root.descendent_elements().filter_map(|element| {
        let name = element.value().name().as_bytes();
        let [b'h', level @ b'1'..=b'6'] = name else { return None };
        (!element.ancestors().filter_map(ElementRef::wrap).any(hidden_element)
            && !hidden_element(element)).then_some((element, level - b'0'))
    })
}

fn heading(element: ElementRef<'_>, level: u8) -> Heading {
    Heading {
        anchor: element.value().id().map(str::to_owned),
        title: visible_text(element, None).chars().take(160).collect(),
        level,
    }
}

fn section_evidence(
    document: &Html, section: &SectionRequest,
) -> Result<(String, SectionScope), ToolFailure> {
    let root = content_root(document);
    let headings: Vec<_> = page_headings(root).collect();
    let locate = |anchor: &str| {
        let mut matches = headings.iter().enumerate().filter(|(_, (el, _))| el.value().id() == Some(anchor));
        let (index, _) = matches.next()?;
        matches.next().is_none().then_some(index)
    };
    let first = locate(&section.from).ok_or("The starting heading is missing or ambiguous.")?;
    let last = locate(section.through.as_deref().unwrap_or(&section.from))
        .ok_or("The ending heading is missing or ambiguous.")?;
    let (start, level) = headings[first];
    let (finish, last_level) = headings[last];
    if first > last || level != last_level || headings[first..last].iter().any(|(_, rank)| *rank < level) {
        return Err("Select headings of the same level in page order, within one parent section.".into());
    }
    let end = headings[last + 1..].iter().copied().find(|(_, rank)| *rank <= level);
    let scope = SectionScope {
        from: heading(start, level),
        through: heading(finish, last_level),
        end_before: end.map(|(element, rank)| heading(element, rank)),
    };
    Ok((visible_text(root, Some((start, end.map(|(element, _)| element)))), scope))
}

fn visible_text(root: ElementRef<'_>, range: Option<(ElementRef<'_>, Option<ElementRef<'_>>)>) -> String {
    visible_text_limit(root, range, EVIDENCE_LIMIT)
}

fn visible_text_limit(root: ElementRef<'_>, range: Option<(ElementRef<'_>, Option<ElementRef<'_>>)>, limit: usize) -> String {
    let mut result = String::new();
    let mut previous_block = None;
    let mut trailing_space = false;
    let mut started = range.is_none();
    for node in root.descendants() {
        if let Some((start, end)) = range {
            if end.is_some_and(|heading| node.id() == heading.id()) {
                break;
            }
            started |= node.id() == start.id();
        }
        if !started {
            continue;
        }
        let Some(text) = node.value().as_text() else {
            continue;
        };
        let mut block = None;
        let mut hidden = false;
        for element in node.ancestors().filter_map(ElementRef::wrap) {
            if hidden_element(element) {
                hidden = true;
                break;
            }
            if block.is_none()
                && matches!(element.value().name(),
                    "address" | "article" | "blockquote" | "dd" | "div" | "dt"
                    | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "p" | "pre" | "td" | "th" | "tr")
            {
                block = Some(element.id());
            }
        }
        if hidden {
            continue;
        }
        let mut words = text.split_whitespace();
        if let Some(first) = words.next() {
            if !result.is_empty() {
                if block != previous_block {
                    result.push('\n');
                } else if trailing_space || text.starts_with(char::is_whitespace) {
                    result.push(' ');
                }
            }
            result.push_str(first);
            for word in words {
                result.push(' ');
                result.push_str(word);
            }
            previous_block = block;
        }
        trailing_space = text.ends_with(char::is_whitespace);
        if result.len() > limit {
            break;
        }
    }
    result
}

fn bounded_text(text: &str) -> (String, bool) {
    let end = text.floor_char_boundary(text.len().min(EVIDENCE_LIMIT));
    (text[..end].to_owned(), end != text.len())
}

fn public_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            a != 0
                && a < 224
                && !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_documentation()
                && !matches!(
                    (a, b, c),
                    (100, 64..=127, _) | (192, 0, 0) | (192, 88, 99) | (198, 18..=19, _)
                )
        }
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            (0x2000..=0x3fff).contains(&a)
                && !matches!((a, b), (0x2001, 0..=0x1ff | 0xdb8) | (0x2002 | 0x3fff, _))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nhl_game_statistics_remain_bound_to_the_exact_match_and_team_order() {
        let payload = r#"{"teamGameStats":[{"category":"sog","awayValue":35,"homeValue":25},{"category":"powerPlay","awayValue":"2/5","homeValue":"0/4"}]}"#;
        let endpoint = url("https://api-web.nhle.com/v1/gamecenter/2023020204/right-rail").unwrap();
        let stats = nhl_game_statistics(&endpoint, payload).unwrap();
        assert!(stats.contains("match 2023020204"));
        assert!(stats.contains("sog: home 25; away 35."));
        assert!(stats.contains("powerPlay: home 0/4; away 2/5."));
        assert!(nhl_game_statistics(&endpoint, "{}").is_none());
        let other = url("https://example.com/v1/gamecenter/2023020204/right-rail").unwrap();
        assert!(nhl_game_statistics(&other, payload).is_none());
    }

    #[test]
    fn product_preview_uses_only_same_origin_product_metadata() {
        let page = url("https://store.example/products/desk").unwrap();
        let image = |kind, image| product_image_url(&page, &format!(
            "<meta property='og:type' content='{kind}'><meta property='og:image' content='{image}'>"
        ));
        assert_eq!(image("product", "/thumb/desk.jpg").unwrap().as_str(),
            "https://store.example/thumb/desk.jpg");
        assert!(image("website", "/thumb/desk.jpg").is_none());
        assert!(image("product", "https://other.example/desk.jpg").is_none());
        assert!(image("product", "http://store.example/desk.jpg").is_none());
    }

    #[test]
    fn scoped_read_rejects_missing_ambiguous_or_crossed_boundaries() {
        let page = url("https://example.com/archive").unwrap();
        let html = "<main><h2 id='start'>Start</h2><h3 id='nested'>Nested</h3>\
                    <h2 id='duplicate'>A</h2><h2 id='duplicate'>B</h2>\
                    <h1>Separate catalog</h1><h2 id='end'>End</h2></main>";
        for (start, end) in [
            ("missing", None), ("duplicate", None), ("start", Some("nested")),
            ("end", Some("start")), ("start", Some("end")),
        ] {
            let section = SectionRequest { from: start.into(), through: end.map(str::to_owned) };
            assert!(page_evidence(&page, "text/html", html, false, Some(&section), None).is_err(), "{start} {end:?}");
        }
        let section = SectionRequest { from: "start".into(), through: None };
        assert!(page_evidence(&page, "text/html", html, true, Some(&section), None).is_err());
    }

    #[test]
    fn html_evidence_keeps_headings_and_text_after_large_markup() {
        let page = format!(
            "<title>Official registry</title><style>{}</style><nav>Repeated menu</nav>\
            <main><h1>Special-Use Names</h1><p>The name <strong>home</strong>.arpa is listed &amp; current.</p>\
            <table><tr><th>Domain</th><td>example.org</td></tr></table>\
            <script>Deprecated value</script><p hidden>Hidden value</p></main>",
            " ".repeat(48 * 1024)
        );
        let (text, truncated) = html_evidence(&Html::parse_document(&page));
        assert!(!truncated);
        assert_eq!(
            text,
            "Official registry\n\nSpecial-Use Names\nThe name home.arpa is listed & current.\nDomain\nexample.org"
        );
        let (bounded, truncated) =
            html_evidence(&Html::parse_document(&format!("<p>{}</p>", "字".repeat(EVIDENCE_LIMIT))));
        assert!(truncated);
        assert!(bounded.len() <= EVIDENCE_LIMIT);
    }

    #[test]
    fn public_reads_exclude_direct_addresses_and_private_dns_answers() {
        assert!(
            url("https://example.com/a?query=test#section")
                .unwrap()
                .fragment()
                .is_none()
        );
        for target in [
            "http://example.com",
            "https://127.0.0.1",
            "https://[::1]",
            "https://2130706433",
            "https://user@example.com",
            "https://example.com:8443",
            "https://localhost",
        ] {
            assert!(url(target).is_err(), "{target}");
        }
        for address in [
            "127.0.0.1",
            "10.1.1.1",
            "100.64.0.1",
            "169.254.169.254",
            "192.168.1.1",
            "198.18.0.1",
            "224.0.0.1",
            "::ffff:127.0.0.1",
            "fc00::1",
            "2002:7f00:1::",
            "2001:db8::1",
            "3fff::1",
        ] {
            assert!(!public_address(address.parse().unwrap()), "{address}");
        }
        assert!(public_address("8.8.8.8".parse().unwrap()));
        assert!(public_address("2606:4700::1111".parse().unwrap()));
    }

    #[tokio::test]
    #[ignore = "requires public HTTPS access and DNS"]
    async fn public_reader_resolves_connects_and_returns_page_evidence() {
        let target = url("https://example.com/").unwrap();
        let answer = read(target, &CancellationToken::new()).await.unwrap();
        let value: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(value["url"], "https://example.com/");
        assert!(
            value["content"]
                .as_str()
                .unwrap()
                .contains("Example Domain")
        );
    }
}
