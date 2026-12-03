use reqwest::{Client, Response, header::HeaderValue};
use std::time::Duration;

pub(crate) fn client() -> Result<Client, String> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|error| error.to_string())
}

pub(crate) fn secret(value: &str) -> Result<HeaderValue, String> {
    let mut value = HeaderValue::from_str(value).map_err(|_| "The API key is invalid.")?;
    value.set_sensitive(true);
    Ok(value)
}

pub(crate) async fn read_metadata(mut response: Response) -> Option<serde_json::Value> {
    if !response.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}

pub(crate) async fn read_stream(
    mut response: Response,
    mut line: impl FnMut(&[u8]) -> Result<bool, String> + Send,
) -> Result<(), String> {
    let max_line = 1024 * 1024;
    let mut pending = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        for part in chunk.split_inclusive(|byte| *byte == b'\n') {
            if pending.len() + part.len() > max_line {
                return Err("Provider sent an oversized stream event.".into());
            }
            if let Some(part) = part.strip_suffix(b"\n") {
                pending.extend_from_slice(part);
                if line(&pending)? {
                    return Ok(());
                }
                pending.clear();
            } else {
                pending.extend_from_slice(part);
            }
        }
    }
    if line(&pending)? {
        Ok(())
    } else {
        Err("Provider ended the stream without a completion marker.".into())
    }
}
