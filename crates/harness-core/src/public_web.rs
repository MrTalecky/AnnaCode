use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use reqwest::{Url, header};
use scraper::{ElementRef, Html};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::{ToolStatus, tool_result::ToolFailure};

const EVIDENCE_LIMIT: usize = 32 * 1024;
const HTML_DOWNLOAD_LIMIT: usize = 512 * 1024;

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
    #[cfg(test)]
    if let Ok(result) = FIXTURE_PAGES.try_with(|pages| pages.get(url.as_str()).cloned()) {
        if cancel.is_cancelled() {
            return Err(ToolFailure::canceled());
        }
        return result.ok_or_else(|| ToolFailure::new(ToolStatus::Unavailable, "No test page for this URL."));
    }
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(ToolFailure::canceled()),
        result = tokio::time::timeout(Duration::from_secs(20), fetch(url)) => {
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

async fn fetch(mut page: Url) -> Result<String, ToolFailure> {
    for _ in 0..5 {
        let client = public_client(&page).await?;
        let mut response = client
            .get(page.clone())
            .header(header::ACCEPT, "text/html, text/plain, application/json")
            .send()
            .await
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
        return document(&page, &mut response).await;
    }
    Err("The public page exceeded the redirect limit.".into())
}

async fn document(page: &Url, response: &mut reqwest::Response) -> Result<String, ToolFailure> {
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
    if !matches!(
        content_type.as_str(),
        "text/plain" | "text/html" | "application/json" | "application/xhtml+xml" | "text/markdown"
    ) {
        return Err(ToolFailure::new(
            ToolStatus::Unavailable,
            "The public web reader supports text, HTML, Markdown and JSON pages.",
        ));
    }
    let html = matches!(content_type.as_str(), "text/html" | "application/xhtml+xml");
    let download_limit = if html {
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
    let downloaded = String::from_utf8_lossy(&bytes);
    let (content, evidence_truncated) = if html {
        html_evidence(&downloaded)
    } else {
        bounded_text(&downloaded)
    };
    let mut reference = page.clone();
    reference.set_query(None);
    Ok(json!({
        "url": reference.as_str(),
        "content_type": content_type,
        "truncated": truncated || evidence_truncated,
        "content": content
    })
    .to_string())
}

fn html_evidence(input: &str) -> (String, bool) {
    let document = Html::parse_document(input);
    let root = document.root_element();
    let title: String = root
        .descendent_elements()
        .find(|element| element.value().name() == "title")
        .map_or_else(String::new, |element| element.text().collect());
    let main = root.descendent_elements().find(|element| {
        element.value().name() == "main" || element.value().attr("role") == Some("main")
    });
    let mut body = main.map_or_else(String::new, visible_text);
    if body.is_empty() {
        body = visible_text(root);
    }
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if !title.is_empty() && body.lines().next() != Some(title.as_str()) {
        body = format!("{title}\n\n{body}");
    }
    bounded_text(body.trim())
}

fn visible_text(root: ElementRef<'_>) -> String {
    let mut result = String::new();
    let mut previous_block = None;
    let mut trailing_space = false;
    for node in root.descendants() {
        let Some(text) = node.value().as_text() else {
            continue;
        };
        let mut block = None;
        let mut hidden = false;
        for element in node.ancestors().filter_map(ElementRef::wrap) {
            let value = element.value();
            if value.attr("hidden").is_some()
                || value.attr("aria-hidden") == Some("true")
                || matches!(
                    value.name(),
                    "head"
                        | "script"
                        | "style"
                        | "noscript"
                        | "template"
                        | "svg"
                        | "nav"
                        | "footer"
                )
            {
                hidden = true;
                break;
            }
            if block.is_none()
                && matches!(
                    value.name(),
                    "address"
                        | "article"
                        | "blockquote"
                        | "dd"
                        | "div"
                        | "dt"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "li"
                        | "p"
                        | "pre"
                        | "td"
                        | "th"
                        | "tr"
                )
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
        if result.len() > EVIDENCE_LIMIT {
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
    fn html_evidence_keeps_headings_and_text_after_large_markup() {
        let page = format!(
            "<title>Official registry</title><style>{}</style><nav>Repeated menu</nav>\
            <main><h1>Special-Use Names</h1><p>The name <strong>home</strong>.arpa is listed &amp; current.</p>\
            <table><tr><th>Domain</th><td>example.org</td></tr></table>\
            <script>Deprecated value</script><p hidden>Hidden value</p></main>",
            " ".repeat(48 * 1024)
        );
        let (text, truncated) = html_evidence(&page);
        assert!(!truncated);
        assert_eq!(
            text,
            "Official registry\n\nSpecial-Use Names\nThe name home.arpa is listed & current.\nDomain\nexample.org"
        );
        let (bounded, truncated) =
            html_evidence(&format!("<p>{}</p>", "字".repeat(EVIDENCE_LIMIT)));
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
