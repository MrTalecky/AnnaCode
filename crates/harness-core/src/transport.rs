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

pub(crate) const FIRST: &str =
    "Timed out waiting for the first model event. Check the provider or increase First response.";
const IDLE: &str = "Model stream stalled after starting. Check saved progress before resuming.";

pub(crate) const UNFINISHED: &str = "The model did not finish a Code response within the progress window.";

// Socket traffic (including reasoning and heartbeats) can keep the idle
// timeout alive indefinitely. Limit only the current model round, never
// an executing tool, a permission dialog or the number of completed rounds.
pub(crate) async fn code_round<T>(
    limit: Option<Duration>,
    visible: &tokio::sync::Notify,
    response: impl std::future::Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let Some(window) = limit else { return response.await };
    tokio::pin!(response);
    loop {
        tokio::select! {
            result = &mut response => return result,
            _ = visible.notified() => continue,
            _ = tokio::time::sleep(window) => return Err(UNFINISHED.to_owned()),
        }
    }
}

#[tokio::test]
async fn busy_stream_without_a_finished_round_stops() {
    let busy = async {
        loop { tokio::task::yield_now().await; }
    };
    let visible = tokio::sync::Notify::new();
    let err = code_round::<()>(Some(Duration::from_millis(15)), &visible, busy).await.unwrap_err();
    assert_eq!(err, UNFINISHED);
    assert!(!timed_out(&err)); // Never trigger an automatic replay.
    assert_eq!(code_round(None, &visible, async { Ok(3) }).await, Ok(3));
}

// Slow probes are ordinary budgeted model calls. No command or group is restarted.
pub(crate) fn retry_delay(index: usize, stream_lost: bool, remaining: Option<Duration>) -> Duration {
    let fast: &[u64] = if stream_lost { &[1,4] } else { &[1,4,12,30] };
    let seconds = fast.get(index).copied().unwrap_or_else(|| {
        (60u64 << index.saturating_sub(fast.len()).min(3)).min(300)
    });
    Duration::from_secs(seconds).min(remaining.unwrap_or(Duration::MAX))
}

// Only failures before any model event can use the longer timeout policy.
// An idle stream or a stalled generation may have produced partial work.
pub(crate) fn before_first_event(error: &str) -> bool {
    error.starts_with(FIRST) || error.starts_with("The model provider timed out before responding.")
}

pub(crate) fn timed_out(error: &str) -> bool {
    [FIRST, IDLE, "The model response timed out.", "The model provider timed out"]
        .iter().any(|prefix| error.starts_with(prefix))
}

// Stable, low-cardinality diagnostics. Do not echo provider messages/URLs.
// Only explicit transient gateway responses. Authentication, quota,
// invalid requests and arbitrary provider body text must not trigger retries.
fn gateway_unavailable(error: &str) -> bool {
    ["Provider returned ", "Provider ", "Anthropic returned "].iter()
        .filter_map(|prefix|error.strip_prefix(prefix))
        .any(|rest|matches!(rest.split([' ','.',':']).next(),Some("408"|"500"|"502"|"503"|"504")))
}

pub fn interruption_kind(error: &str) -> &'static str {
    if error.starts_with(FIRST) { "first_event_timeout" }
    else if error.starts_with(IDLE) { "stream_idle" }
    else if error == UNFINISHED { "round_deadline" }
    else if invalid_frame(error) { "incomplete_response" }
    else if error.starts_with("Provider returned 4") || error.starts_with("Provider 4") {
        if gateway_unavailable(error) { "gateway_unavailable" } else { "provider_rejected" }
    }
    else if error.starts_with("Generation stopped:") { "generation_stopped" }
    else if error == "Provider stream reported an error." { "stream_error" }
    else if gateway_unavailable(error) { "gateway_unavailable" }
    else if error.starts_with("Could not connect") { "connect_failed" }
    else if error.starts_with("The model response was interrupted.") { "stream_interrupted" }
    else if timed_out(error) { "provider_timeout" }
    else { "request_failed" }
}

fn invalid_frame(error: &str) -> bool {
    error.starts_with("Invalid provider stream:") || error == "Provider returned incomplete tool calls."
}

pub(crate) fn interrupted(error: &str) -> bool {
    invalid_frame(error) || gateway_unavailable(error) || [
        FIRST,
        IDLE,
        "The model response timed out.",
        "The model response was interrupted.",
        "The model provider timed out",
        "Could not connect to the model provider.",
        "The request to the model provider failed.",
    ]
    .iter()
    .any(|prefix| error.starts_with(prefix))
}

pub(crate) async fn send(
    builder: reqwest::RequestBuilder,
    policy: crate::ModelPolicy,
) -> Result<(Response, tokio::time::Instant), String> {
    let first = tokio::time::Instant::now() + Duration::from_secs(policy.first_secs);
    let response = tokio::time::timeout_at(first, builder.send())
        .await
        .map_err(|_| FIRST.to_owned())?
        .map_err(stream_request_error)?;
    Ok((response, first))
}

pub(crate) fn streaming_client(policy: crate::ModelPolicy) -> Result<Client, String> {
    // Limit inactivity, not the lifetime of a stream that is still making progress.
    client_builder()
        .connect_timeout(Duration::from_secs(policy.connect_secs))
        .read_timeout(Duration::from_secs(policy.first_secs.max(policy.idle_secs)))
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

fn model_event(line: &[u8]) -> bool {
    let Some(data) = line.strip_prefix(b"data:") else {
        return false;
    };
    let data = data.trim_ascii();
    !data.is_empty()
        && !(data.windows(6).any(|s| s == br#""ping""#)
            && serde_json::from_slice::<serde_json::Value>(data).is_ok_and(|v| v["type"] == "ping"))
}

pub(crate) async fn read_stream(
    mut response: Response,
    mut deadline: tokio::time::Instant,
    idle_secs: u64,
    mut line: impl FnMut(&[u8]) -> Result<bool, String> + Send,
) -> Result<(), String> {
    let max_line = 1024 * 1024;
    let mut pending = Vec::new();
    let mut started = false;
    while let Some(chunk) = tokio::time::timeout_at(deadline, response.chunk()).await
        .map_err(|_| if started { IDLE } else { FIRST })?.map_err(|error| {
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
                if model_event(&pending) {
                    started = true;
                    deadline = tokio::time::Instant::now()+Duration::from_secs(idle_secs);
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
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[tokio::test]
    async fn first_event_idle_active_and_cancel_are_separate() {
        for case in ["first", "idle", "active", "cancel"] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut tail = [0; 4];
                while &tail != b"\r\n\r\n" {
                    tail.rotate_left(1);
                    tail[3] = socket.read_u8().await.unwrap();
                }
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n")
                    .await
                    .unwrap();
                if case != "first" {
                    socket.write_all(b"data: start\n\n").await.unwrap();
                }
                for _ in 0..6 {
                    tokio::time::sleep(Duration::from_millis(220)).await;
                    let data: &[u8] = if case == "active" {
                        b"data: more\n\n"
                    } else {
                        b": keepalive\n\ndata: {\"type\":\"ping\"}\n\n"
                    };
                    if socket.write_all(data).await.is_err() {
                        return;
                    }
                }
                let _ = socket.write_all(b"data: done\n\n").await;
            });
            let policy = crate::ModelPolicy {
                first_secs: 1,
                idle_secs: 1,
                ..Default::default()
            };
            let (response, deadline) = send(streaming_client(policy).unwrap().get(url), policy)
                .await
                .unwrap();
            let task = read_stream(response, deadline, 1, |line| Ok(line == b"data: done"));
            match case {
                "first" => assert_eq!(task.await.unwrap_err(), FIRST),
                "idle" => assert_eq!(task.await.unwrap_err(), IDLE),
                "cancel" => assert!(
                    tokio::time::timeout(Duration::from_millis(40), task)
                        .await
                        .is_err()
                ),
                _ => task.await.unwrap(),
            }
            server.abort();
        }
    }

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
                if stall {
                    std::future::pending::<()>().await;
                }
            });
            let response = client_builder()
                .read_timeout(Duration::from_millis(500))
                .build()
                .unwrap()
                .get(&url)
                .send()
                .await
                .unwrap();
            let mut saw_reasoning = false;
            let error = read_stream(
                response,
                tokio::time::Instant::now() + Duration::from_secs(4),
                4,
                |line| {
                    saw_reasoning |= line == b"data: reasoning";
                    Ok(false)
                },
            )
            .await
            .unwrap_err();
            assert!(saw_reasoning);
            assert!(error.starts_with(if stall {
                "The model response timed out."
            } else {
                "The model response was interrupted."
            }));
            assert!(!error.contains(&url));
            server.abort();
        }
    }
}

#[test]
fn interruptions_have_bounded_diagnostics() {
    for (error, kind) in [
        (FIRST, "first_event_timeout"),
        (IDLE, "stream_idle"),
        (UNFINISHED, "round_deadline"),
        ("Could not connect to the model provider. private", "connect_failed"),
        ("The model response was interrupted. private", "stream_interrupted"),
        ("The model provider timed out", "provider_timeout"),
        ("The request to the model provider failed. private", "request_failed"),
    ] {
        assert_eq!(interruption_kind(error), kind);
    }
}

// A generic send failure is ambiguous. Permit one generation retry only,
// never match provider body text, auth, quota or arbitrary validation errors.
pub(crate) fn retry_send(error: &str, attempts: usize) -> bool {
    if invalid_frame(error) || error.starts_with("The request to the model provider failed.") {
        return attempts == 0;
    }
    interrupted(error) && matches!(interruption_kind(error),
        "connect_failed" | "stream_interrupted" | "gateway_unavailable")
}

#[test]
fn retry_only_transport_or_explicit_transient_status() {
    for s in ["Provider returned 408.", "Provider 500: upstream", "Anthropic returned 503."] {
        assert!(retry_send(s, 0));
    }
    for s in ["Provider 401: Provider 500", "Provider returned 429.", "Provider 400: quota", "trial budget", "Provider 5000."] {
        assert!(!retry_send(s, 0));
    }
    assert!(retry_send("Provider returned incomplete tool calls.",0));
    assert!(!retry_send("Invalid provider stream: truncated",1));
    let ambiguous = "The request to the model provider failed.";
    assert!(retry_send(ambiguous, 0));
    assert!(!retry_send(ambiguous, 1));
}
