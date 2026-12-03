use std::{collections::HashSet, time::Duration};

use futures_util::future::join_all;
use reqwest::{Client, Response, StatusCode, Url, header};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::{ChatCard, Event, Host, ToolCall, ToolSpec, ToolStatus, tool_result::ToolFailure};

pub(crate) const TOOL: &str = "search_images";
pub(crate) const SOURCE: &str = "Wikimedia Commons";
const ENDPOINT: &str = "https://commons.wikimedia.org/w/api.php";
const USER_AGENT: &str = "AnnieCode/0.1 (https://github.com/MrTalecky/AnnieCode)";
const DEADLINE: Duration = Duration::from_secs(12);
const MAX_THUMBNAIL: usize = 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
pub struct ImageGallery {
    #[serde(skip_serializing_if = "Option::is_none")]
    intro: Option<String>,
    groups: Vec<ImageGroup>,
}

#[derive(Clone, Debug, Serialize)]
struct ImageGroup {
    label: String,
    items: Vec<ImageItem>,
}

#[derive(Clone, Debug, Serialize)]
struct ImageItem {
    title: String,
    source_url: String,
    thumbnail_url: String,
    width: u32,
    height: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    license: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    subjects: Vec<Subject>,
    intro: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Subject {
    query: String,
    label: Option<String>,
}

impl Request {
    fn parse(arguments: &str) -> Result<Self, ToolFailure> {
        let request: Self = serde_json::from_str(arguments)
            .map_err(|_| "Supply subjects with short public image queries.")?;
        let mut unique = HashSet::new();
        if !(1..=3).contains(&request.subjects.len())
            || request
                .intro
                .as_deref()
                .is_some_and(|text| !text.trim().is_empty() && !short_line(text, 220))
            || request.subjects.iter().any(|subject| {
                !short_line(&subject.query, 100)
                    || !unique.insert(subject.query.trim().to_lowercase())
                    || subject
                        .label
                        .as_deref()
                        .is_some_and(|text| !short_line(text, 90))
            })
        {
            return Err(
                "Supply one to three distinct public subjects with short search queries.".into(),
            );
        }
        Ok(request)
    }
}

fn short_line(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Search Wikimedia Commons and show one inline gallery of sourced pictures. Search for real subjects when seeing them helps. Give all groups together. For a request about appearance, call first and omit intro; for supporting pictures supply a brief intro. Continue the answer after the gallery.",
        schema: json!({"type":"object","properties":{
            "subjects":{"type":"array","minItems":1,"maxItems":3,"items":{"type":"object","properties":{
                "query":{"type":"string","maxLength":100,"description":"A short public search query that identifies the real subject. No private information."},
                "label":{"type":"string","maxLength":90,"description":"Short group heading in the user's language when grouping several subjects."}
            },"required":["query"],"additionalProperties":false}},
            "intro":{"type":"string","maxLength":220,"description":"Optional sentence shown directly before all images. Omit when the image itself is the requested answer."}
        },"required":["subjects"],"additionalProperties":false}),
    }
}

#[derive(Default)]
pub(crate) struct TurnImages {
    input: String,
    pub(crate) attempts: u8,
    pub(crate) displayed: bool,
    pub(crate) prompted: bool,
}

impl TurnImages {
    pub(crate) fn next_input(&mut self, input: &str) {
        if self.input != input {
            *self = Self {
                input: input.into(),
                ..Self::default()
            };
        }
    }

    pub(crate) async fn execute(
        &mut self,
        call: &ToolCall,
        image_first: bool,
        host: &impl Host,
        cancel: &CancellationToken,
    ) -> Result<String, ToolFailure> {
        if self.displayed {
            return Err(
                "The image gallery is already visible. Continue the answer after it.".into(),
            );
        }
        if self.attempts >= 2 {
            return Err("The image search was already retried. Answer with what you found.".into());
        }
        let request = Request::parse(&call.arguments)?;
        self.attempts += 1;
        host.emit(Event::SourceRouted {
            decision: crate::RouteDecision {
                source: crate::routing::Source::PublicWeb,
                operation: crate::Operation::Search,
                capability: Some(crate::CapabilityKind::Web),
                label: Some(SOURCE.into()),
                access: crate::routing::RouteAccess::Available,
                reason: "The agent selected an image search for a public subject.".into(),
            },
        });
        let (gallery, warnings) = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ToolFailure::canceled()),
            result = search(request, image_first) => result?,
        };
        let groups: Vec<_> = gallery.groups.iter().map(|group| json!({
            "subject": group.label,
            "images": group.items.iter().map(|item| json!({
                "title": item.title, "source_url": item.source_url, "width": item.width, "height": item.height,
            })).collect::<Vec<_>>(),
        })).collect();
        let next = if groups.is_empty() {
            if self.attempts == 1 {
                "No gallery was shown. Try one shorter search using the exact English or scientific name of the subject."
            } else {
                "No gallery was shown. State that matching images were not found and answer what you can."
            }
        } else {
            self.displayed = true;
            host.emit(Event::ChatCard {
                card: ChatCard::Images(gallery),
                caption: None,
            });
            "Give the actual description, comparison, or guide now. The gallery already displays the image titles and sources."
        };
        Ok(json!({
            "provider": SOURCE, "groups": groups, "missing": warnings,
            "next": next,
        })
        .to_string())
    }
}

async fn search(
    request: Request,
    image_first: bool,
) -> Result<(ImageGallery, Vec<String>), ToolFailure> {
    let client = crate::transport::client().map_err(ToolFailure::from)?;
    let results = join_all(
        request
            .subjects
            .iter()
            .map(|subject| search_subject(&client, &subject.query)),
    )
    .await;
    assemble_gallery(request, results, image_first)
}

fn assemble_gallery(
    request: Request,
    results: Vec<Result<Vec<ImageItem>, ToolFailure>>,
    image_first: bool,
) -> Result<(ImageGallery, Vec<String>), ToolFailure> {
    let mut groups = Vec::new();
    let mut warnings = Vec::new();
    let mut failure = None;
    let mut shown = HashSet::new();
    for (subject, result) in request.subjects.into_iter().zip(results) {
        let label = subject.label.unwrap_or(subject.query);
        match result {
            Ok(items) => {
                let items: Vec<_> = items
                    .into_iter()
                    .filter(|item| shown.insert(item.source_url.clone()))
                    .take(3)
                    .collect();
                if items.is_empty() {
                    warnings.push(format!(
                        "{label}: no additional images with source links found."
                    ));
                } else {
                    groups.push(ImageGroup { label, items });
                }
            }
            Err(error) => {
                warnings.push(format!("{label}: image retrieval failed."));
                failure.get_or_insert(error);
            }
        }
    }
    if groups.is_empty()
        && let Some(error) = failure
    {
        return Err(error);
    }
    let intro = if image_first {
        None
    } else {
        request.intro.filter(|text| !text.trim().is_empty())
    };
    Ok((ImageGallery { intro, groups }, warnings))
}

async fn search_subject(client: &Client, query: &str) -> Result<Vec<ImageItem>, ToolFailure> {
    let response = client
        .get(ENDPOINT)
        .header(header::USER_AGENT, USER_AGENT)
        .timeout(DEADLINE)
        .query(&[
            ("action", "query"),
            ("format", "json"),
            ("formatversion", "2"),
            ("generator", "search"),
            ("gsrnamespace", "6"),
            ("gsrsearch", query.trim()),
            ("gsrlimit", "8"),
            ("prop", "imageinfo"),
            ("iiprop", "url|size|mime|extmetadata"),
            ("iiurlwidth", "330"),
            ("iiextmetadatafilter", "Artist|LicenseShortName"),
        ])
        .send()
        .await
        .map_err(network_error)?;
    let body = checked(response)?;
    let payload: Value = crate::transport::read_metadata(body)
        .await
        .ok_or("Could not read the image search results.")?;
    if payload.get("error").is_some() {
        return Err(ToolFailure::new(
            ToolStatus::Unavailable,
            "Wikimedia Commons could not complete the image search.",
        ));
    }
    Ok(extract_images(&payload))
}

fn extract_images(payload: &Value) -> Vec<ImageItem> {
    let Some(pages) = payload["query"]["pages"].as_array() else {
        return Vec::new();
    };
    let mut ranked: Vec<_> = pages.iter().collect();
    ranked.sort_by_key(|page| page["index"].as_u64().unwrap_or(u64::MAX));
    ranked
        .into_iter()
        .filter_map(|page| {
            let info = &page["imageinfo"][0];
            if !matches!(
                info["mime"].as_str(),
                Some("image/jpeg" | "image/png" | "image/webp")
            ) {
                return None;
            }
            let source = commons_url(info["descriptionurl"].as_str()?)?;
            if source.host_str()? != "commons.wikimedia.org"
                || !source.path().starts_with("/wiki/File:")
            {
                return None;
            }
            let thumbnail_url = thumbnail_url(info["thumburl"].as_str()?)?.to_string();
            let width = dimension(info, "thumbwidth", "width")?;
            let height = dimension(info, "thumbheight", "height")?;
            let title = page["title"].as_str()?.strip_prefix("File:")?;
            let title = title.rsplit_once('.').map_or(title, |(name, _)| name);
            let title = plain_text(title, 144)?;
            let metadata = &info["extmetadata"];
            Some(ImageItem {
                title,
                source_url: source.to_string(),
                thumbnail_url,
                width,
                height,
                author: metadata["Artist"]["value"]
                    .as_str()
                    .and_then(|text| plain_text(text, 150)),
                license: metadata["LicenseShortName"]["value"]
                    .as_str()
                    .and_then(|text| plain_text(text, 60)),
            })
        })
        .collect()
}

fn dimension(info: &Value, thumbnail: &str, original: &str) -> Option<u32> {
    u32::try_from(
        info[thumbnail]
            .as_u64()
            .or_else(|| info[original].as_u64())?,
    )
    .ok()
    .filter(|value| (1..=30_000).contains(value))
}

fn plain_text(text: &str, limit: usize) -> Option<String> {
    let fragment = scraper::Html::parse_fragment(text);
    let joined = fragment.root_element().text().collect::<Vec<_>>().join(" ");
    let text: String = joined
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect();
    (!text.is_empty()).then_some(text)
}

fn commons_url(text: &str) -> Option<Url> {
    let mut url = crate::public_web::url(text).ok()?;
    url.set_query(None);
    Some(url)
}

fn thumbnail_url(text: &str) -> Option<Url> {
    let url = commons_url(text)?;
    (matches!(
        url.host_str()?,
        "thumb.wikimedia.org" | "upload.wikimedia.org"
    ) && url.path().starts_with("/wikipedia/commons/thumb/")
        && url.path().len() <= 2048)
        .then_some(url)
}

pub async fn load_commons_thumbnail(text: &str) -> Result<(String, Vec<u8>), String> {
    let url = thumbnail_url(text).ok_or("The preview is outside the Wikimedia image service.")?;
    let response = crate::transport::client()?
        .get(url)
        .header(header::USER_AGENT, USER_AGENT)
        .timeout(DEADLINE)
        .send()
        .await
        .map_err(|_| "The image preview could not be loaded.")?;
    let mut response = checked(response).map_err(|failure| failure.detail)?;
    let mime = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|header| header.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_owned();
    if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
        return Err("The source did not return a supported preview image.".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "The image preview was interrupted.")?
    {
        if bytes.len() + chunk.len() > MAX_THUMBNAIL {
            return Err("The image preview is too large.".into());
        }
        bytes.extend(chunk);
    }
    if !has_raster_signature(&mime, &bytes) {
        return Err("The image preview is invalid.".into());
    }
    Ok((mime, bytes))
}

fn has_raster_signature(mime: &str, bytes: &[u8]) -> bool {
    match mime {
        "image/jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => false,
    }
}

fn network_error(error: reqwest::Error) -> ToolFailure {
    let status = if error.is_timeout() {
        ToolStatus::RetryableError
    } else {
        ToolStatus::Unavailable
    };
    ToolFailure::new(status, "The Wikimedia image service could not be reached.")
}

fn checked(response: Response) -> Result<Response, ToolFailure> {
    let status = response.status();
    if status.is_success() {
        Ok(response)
    } else {
        let outcome = if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
            ToolStatus::RetryableError
        } else {
            ToolStatus::Unavailable
        };
        Err(ToolFailure::new(
            outcome,
            format!("Wikimedia returned HTTP {}.", status.as_u16()),
        ))
    }
}

pub(crate) fn requested_offline(prompt: &str) -> bool {
    let text = prompt.to_lowercase();
    [
        "без интернета",
        "без веб-поиска",
        "не ищи в интернете",
        "without web search",
        "without internet",
        "do not search the web",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
}

pub(crate) fn image_first(prompt: &str) -> bool {
    let text = prompt.trim_start().to_lowercase();
    requests_image_search(prompt)
        || ["как выглядит ", "как выглядят "]
            .iter()
            .any(|prefix| text.starts_with(prefix))
        || (text.starts_with("what does ") && text.contains(" look like"))
}

pub(crate) fn requests_image_search(prompt: &str) -> bool {
    let text = prompt.trim_start().to_lowercase();
    [
        "найди фото ",
        "найди фотограф",
        "найди изображение ",
        "подбери фото ",
        "покажи фото ",
        "покажи фотограф",
        "show me a photo of ",
        "show me photos of ",
        "find a photo of ",
        "find photos of ",
        "find an image of ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(name: &str, index: u32) -> Value {
        json!({
            "title": format!("File:{name}.jpg"),
            "index": index,
            "imageinfo": [{
                "descriptionurl": format!("https://commons.wikimedia.org/wiki/File:{name}.jpg"),
                "thumburl": format!("https://thumb.wikimedia.org/wikipedia/commons/thumb/a/ab/{name}.jpg/330px-{name}.jpg?utm_source=commons"),
                "mime": "image/jpeg",
                "thumbwidth": 330,
                "thumbheight": 220,
                "extmetadata": {
                    "Artist":{"value":"<a href='https://invalid.example/'>Alice &amp; Bob</a>"},
                    "LicenseShortName":{"value":"CC BY-SA 4.0"},
                },
            }],
        })
    }

    #[test]
    fn search_keeps_ranked_raster_previews_with_their_source_and_credit() {
        let mut wrong_host = page("Other", 1);
        wrong_host["imageinfo"][0]["thumburl"] =
            json!("https://other.example/wikipedia/commons/thumb/unsafe.jpg");
        let mut wrong_format = page("Vector", 1);
        wrong_format["imageinfo"][0]["mime"] = json!("image/svg+xml");
        let images = extract_images(
            &json!({"query":{"pages":[page("Second", 3), wrong_host, wrong_format, page("First", 2)]}}),
        );
        assert_eq!(
            images
                .iter()
                .map(|item| item.title.as_str())
                .collect::<Vec<_>>(),
            ["First", "Second"]
        );
        assert_eq!(images[0].author.as_deref(), Some("Alice & Bob"));
        assert_eq!(images[0].license.as_deref(), Some("CC BY-SA 4.0"));
        assert_eq!((images[0].width, images[0].height), (330, 220));
        assert!(images[0].source_url.ends_with("/wiki/File:First.jpg"));
        assert!(!images[0].thumbnail_url.contains('?'));
    }

    #[test]
    fn groups_keep_query_order_and_omit_repeated_images_and_image_first_intro() {
        let request = Request::parse(r#"{"intro":"Here are the places.","subjects":[
            {"query":"Seoul park","label":"First stop"},{"query":"Busan market","label":"Second stop"},
            {"query":"Jeju beach","label":"Third stop"}]}"#).unwrap();
        let parse = |pages: &[Value]| extract_images(&json!({"query":{"pages":pages}}));
        let (gallery, warnings) = assemble_gallery(
            request,
            vec![
                Ok(parse(&[page("Park", 1)])),
                Ok(parse(&[page("Park", 1), page("Market", 2)])),
                Ok(Vec::new()),
            ],
            true,
        )
        .unwrap();
        assert_eq!(
            gallery
                .groups
                .iter()
                .map(|group| group.label.as_str())
                .collect::<Vec<_>>(),
            ["First stop", "Second stop"]
        );
        assert_eq!(gallery.groups[1].items[0].title, "Market");
        assert!(gallery.intro.is_none());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].starts_with("Third stop"));

        let request =
            Request::parse(r#"{"intro":"A short lead-in.","subjects":[{"query":"Maple leaf"}]}"#)
                .unwrap();
        let (gallery, _) =
            assemble_gallery(request, vec![Ok(parse(&[page("Leaf", 1)]))], false).unwrap();
        assert_eq!(gallery.intro.as_deref(), Some("A short lead-in."));
    }

    #[test]
    fn thumbnail_loading_only_accepts_commons_paths_and_raster_signatures() {
        for url in [
            "https://thumb.wikimedia.org.evil.example/wikipedia/commons/thumb/photo.jpg",
            "https://alice@thumb.wikimedia.org/wikipedia/commons/thumb/photo.jpg",
            "https://thumb.wikimedia.org/wikipedia/commons/original.jpg",
            "http://thumb.wikimedia.org/wikipedia/commons/thumb/photo.jpg",
        ] {
            assert!(thumbnail_url(url).is_none());
        }
        assert!(has_raster_signature("image/jpeg", b"\xff\xd8\xffimage"));
        assert!(!has_raster_signature("image/png", b"<svg></svg>"));
    }
}
