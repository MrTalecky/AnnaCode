use std::{
    net::{IpAddr, SocketAddr},
    time::{Duration, Instant},
};

use reqwest::Url;
use serde_json::{Value, json};
use tokio::{
    net::{TcpStream, lookup_host},
    time::timeout,
};

use crate::tool_result::ToolFailure;

const STAGE_TIMEOUT: Duration = Duration::from_secs(3);

fn endpoint(text: &str) -> Option<Url> {
    let url = Url::parse(text).ok()?;
    if !matches!(url.scheme(), "http" | "https" | "tcp")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port_or_known_default().is_none_or(|port| port == 0)
        || url.scheme() == "tcp" && !matches!(url.path(), "" | "/")
    {
        return None;
    }
    Some(url)
}

pub(crate) fn is_reachability_request(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    [
        "проверь доступность",
        "отвечает ли",
        "доступен ли сервис",
        "check reachability",
        "is the service reachable",
        "check if the service responds",
        "check if the endpoint responds",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
        && ["http://", "https://", "tcp://"]
            .iter()
            .any(|scheme| lower.contains(scheme))
}

pub(crate) fn requested_endpoint(text: &str, user_prompt: &str) -> Result<Url, ToolFailure> {
    let target = endpoint(text).ok_or("Use an explicit HTTP, HTTPS, or tcp://host:port endpoint without credentials, query, or fragment.")?;
    // Only the most recent user message can name a destination. Tool output and history cannot.
    let requested = user_prompt.split_whitespace().any(|token| {
        let unwrapped = token.trim_matches([
            '`', '"', '\'', '«', '»', '<', '>', '(', ')', '[', ']', ',', ';',
        ]);
        endpoint(token).as_ref() == Some(&target) || endpoint(unwrapped).as_ref() == Some(&target)
    });
    requested.then_some(target).ok_or("The endpoint must appear explicitly in the current request. Ask the user for its URL if it is missing.".into())
}

fn eligible_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !v4.is_unspecified() && !v4.is_multicast() && !v4.is_broadcast() && !v4.is_link_local()
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return eligible_address(IpAddr::V4(mapped));
            }
            !v6.is_unspecified() && !v6.is_multicast() && !v6.is_unicast_link_local()
        }
    }
}

pub(crate) async fn probe(target: Url) -> Value {
    let started = Instant::now();
    let host = target
        .host_str()
        .expect("validated host")
        .trim_matches(['[', ']']);
    let port = target.port_or_known_default().expect("validated port");
    let (addresses, dns) = if let Ok(ip) = host.parse::<IpAddr>() {
        (vec![SocketAddr::new(ip, port)], "literal_ip")
    } else {
        match timeout(STAGE_TIMEOUT, lookup_host((host, port))).await {
            Ok(Ok(found)) => (found.take(16).collect(), "resolved"),
            Ok(Err(_)) => return json!({"dns":"failed","tcp":"not_tested","http":"not_tested"}),
            Err(_) => return json!({"dns":"timed_out","tcp":"not_tested","http":"not_tested"}),
        }
    };
    if addresses.is_empty() {
        return json!({"dns":"no_addresses","tcp":"not_tested","http":"not_tested"});
    }
    if addresses
        .iter()
        .any(|address| !eligible_address(address.ip()))
    {
        return json!({"dns":dns,"tcp":"address_not_supported","http":"not_tested"});
    }
    let stream = match timeout(STAGE_TIMEOUT, TcpStream::connect(&addresses[..])).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(error)) => {
            return json!({"dns":dns,"tcp":match error.kind() {
            std::io::ErrorKind::ConnectionRefused => "refused",
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            _ => "failed",
        },"http":"not_tested"});
        }
        Err(_) => return json!({"dns":dns,"tcp":"timed_out","http":"not_tested"}),
    };
    if target.scheme() == "tcp" {
        return json!({"dns":dns,"tcp":"connected","http":"not_requested","elapsed_ms":started.elapsed().as_millis()});
    }
    let Ok(peer) = stream.peer_addr() else {
        return json!({"dns":dns,"tcp":"connected","http":"peer_unavailable"});
    };
    drop(stream);
    // Keep host and TLS verification intact while using exactly the address that passed TCP.
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, &[peer])
        .timeout(STAGE_TIMEOUT)
        .build();
    let Ok(client) = client else {
        return json!({"dns":dns,"tcp":"connected","http":"client_unavailable"});
    };
    let https = target.scheme() == "https";
    let result = match client.head(target).send().await {
        Ok(response) => json!({"state":"responded","status_code":response.status().as_u16()}),
        Err(error) if error.is_timeout() => json!({"state":"timed_out"}),
        Err(error) if https && error.is_connect() => json!({"state":"connection_or_tls_failed"}),
        Err(_) => json!({"state":"request_failed"}),
    };
    json!({"dns":dns,"tcp":"connected","http":result,"elapsed_ms":started.elapsed().as_millis(),
        "interpretation":"An HTTP status confirms a response to HEAD. Redirects were not followed and application health was not inferred."})
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[test]
    fn rejects_other_endpoints_and_credentials() {
        let url = "https://example.test:7443/health";
        assert!(requested_endpoint(url, &format!("Check `{url}`")).is_ok());
        assert!(
            requested_endpoint("https://example.test:7443/admin", &format!("Check {url}."))
                .is_err()
        );
        assert!(
            requested_endpoint(
                "https://example.test:7443/health?token=private",
                "Check https://example.test:7443/health?token=private"
            )
            .is_err()
        );
        assert!(
            requested_endpoint(
                "https://user@example.test/health",
                "Check https://user@example.test/health"
            )
            .is_err()
        );
        assert!(requested_endpoint("tcp://127.0.0.1:6379", "Check tcp://127.0.0.1:6379").is_ok());
        assert!(
            requested_endpoint(
                "https://example.test/health",
                "https://example.test/health."
            )
            .is_err()
        );
        assert!(requested_endpoint("http://[::1]:8080", "Check http://[::1]:8080").is_ok());
        assert!(!eligible_address("169.254.169.254".parse().unwrap()));
    }

    #[tokio::test]
    async fn uses_head_without_forwarding_redirects() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/health", listener.local_addr().unwrap());
        let next = other.local_addr().unwrap();
        let fixture = async {
            let (mut tcp, _) = listener.accept().await.unwrap();
            let mut first = Vec::new();
            tcp.read_to_end(&mut first).await.unwrap();
            assert!(first.is_empty());
            let (mut http, _) = listener.accept().await.unwrap();
            let mut data = [0; 4096];
            let length = http.read(&mut data).await.unwrap();
            assert!(String::from_utf8_lossy(&data[..length]).starts_with("HEAD /health "));
            http.write_all(format!("HTTP/1.1 302 Found\r\nLocation: http://{next}/private\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
        };
        let (report, ()) = tokio::join!(probe(endpoint(&url).unwrap()), fixture);
        assert_eq!(report["tcp"], "connected");
        assert_eq!(report["http"]["status_code"], 302);
        assert!(
            timeout(Duration::from_millis(100), other.accept())
                .await
                .is_err()
        );
    }
}
