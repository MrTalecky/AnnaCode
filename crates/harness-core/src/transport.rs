use reqwest::{Client, ClientBuilder, Response, header::HeaderValue};
use std::time::Duration;

fn client_builder() -> ClientBuilder {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(8))
}

pub(crate) fn client() -> Result<Client, String> {
    client_builder()
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|error| error.to_string())
}

pub(crate) fn streaming_client() -> Result<Client, String> {
    client_builder()
        .read_timeout(Duration::from_secs(180))
        .timeout(Duration::from_secs(15 * 60))
        .build()
        .map_err(|error| error.to_string())
}

pub(crate) fn stream_request_error(error: reqwest::Error) -> String {
    let title = if error.is_connect() {
        "Could not connect to the model provider."
    } else if error.is_timeout() {
        "The model provider timed out before responding."
    } else {
        "The request to the model provider failed."
    };
    format!("{title}\nTry again to continue.")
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
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        if error.is_timeout() {
            "The model response timed out.\nThe stream did not finish. Try again to continue."
        } else {
            "The model response was interrupted.\nThe connection closed before the response finished. Try again to continue."
        }
    })? {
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
        Err("The model response was interrupted.\nThe provider ended the stream without a completion marker. Try again to continue.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener};

    #[tokio::test]
    async fn stream_transport_distinguishes_timeout_from_truncated_body() {
        for stall in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut tail = [0; 4];
                while &tail != b"\r\n\r\n" {
                    tail.rotate_left(1);
                    tail[3] = socket.read_u8().await.unwrap();
                }
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: 1024\r\n\r\ndata: reasoning\n\n").await.unwrap();
                if stall { std::future::pending::<()>().await; }
            });
            let response = client_builder().read_timeout(Duration::from_millis(500)).build().unwrap()
                .get(&url).send().await.unwrap();
            let mut saw_reasoning = false;
            let error = read_stream(response, |line| {
                saw_reasoning |= line == b"data: reasoning";
                Ok(false)
            }).await.unwrap_err();
            assert!(saw_reasoning);
            assert!(error.starts_with(if stall { "The model response timed out." } else { "The model response was interrupted." }));
            assert!(!error.contains(&url));
            server.abort();
        }
    }
}
