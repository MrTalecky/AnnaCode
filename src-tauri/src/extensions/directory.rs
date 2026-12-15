use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Url};
use serde_json::json;
use std::{
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

pub(super) static VAULT: Mutex<()> = Mutex::new(());
static REFRESH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static PENDING: Mutex<Option<(String, CancellationToken)>> = Mutex::new(None);
const AGAIN: &str = "Authorization expired. Disconnect and connect again.";
struct Provider {
    name: &'static str,
    url: &'static str,
    scope: Option<&'static str>,
}
fn provider(id: &str) -> Result<Provider, String> {
    let (name, url, scope) = match id {
        "notion" => ("Notion", "https://mcp.notion.com/mcp", Some("default")),
        "linear" => ("Linear", "https://mcp.linear.app/mcp", Some("read")),
        "canva" => (
            "Canva",
            "https://mcp.canva.com/mcp",
            Some("profile:read design:meta:read design:content:read folder:read"),
        ),
        "github" => ("GitHub", "https://api.githubcopilot.com/mcp/", None),
        "gitlab" => ("GitLab", "https://gitlab.com/api/v4/mcp", None),
        "slack" => ("Slack", "https://mcp.slack.com/mcp", None),
        "figma" => ("Figma", "http://127.0.0.1:3845/mcp", None),
        "context7" => ("Context7", "https://mcp.context7.com/mcp", None),
        "deepwiki" => ("DeepWiki", "https://mcp.deepwiki.com/mcp", None),
        "openai-docs" => ("OpenAI Docs", "https://developers.openai.com/mcp", None),
        "cloudflare-docs" => (
            "Cloudflare Docs",
            "https://docs.mcp.cloudflare.com/mcp",
            None,
        ),
        _ => return Err("Unknown service.".into()),
    };
    Ok(Provider { name, url, scope })
}

pub(super) fn public_service(url: &str) -> Option<(&'static str, &'static str)> {
    ["context7", "deepwiki", "openai-docs", "cloudflare-docs"]
        .into_iter()
        .find_map(|id| {
            let p = provider(id).ok()?;
            (p.url == url).then_some((id, p.name))
        })
}

fn origin(p: &Provider) -> String {
    Url::parse(p.url).unwrap().origin().ascii_serialization()
}
fn client() -> Result<Client, String> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "Cannot initialize OAuth.".into())
}
async fn response(request: reqwest::RequestBuilder) -> Result<Value, String> {
    let result = request
        .send()
        .await
        .map_err(|_| "Cannot reach the authorization server.")?;
    if !result.status().is_success() {
        return Err(format!(
            "Authorization failed ({}). Check access and retry.",
            result.status().as_u16()
        ));
    }
    result
        .json()
        .await
        .map_err(|_| "Invalid authorization response.".into())
}
#[cfg(target_os = "macos")]
fn random() -> Result<String, String> {
    let mut data = [0u8; 32];
    getrandom::fill(&mut data).map_err(|_| "Cannot start sign-in.")?;
    Ok(URL_SAFE_NO_PAD.encode(data))
}
#[cfg(not(target_os = "macos"))]
fn random() -> Result<String, String> {
    Err("Sign-in requires macOS Keychain.".into())
}

fn code_from_request(request: &str, state: &str, port: u16) -> Option<Result<String, String>> {
    let mut lines = request.lines();
    let target = lines
        .next()?
        .strip_prefix("GET /callback?")?
        .strip_suffix(" HTTP/1.1")?;
    if !lines.any(|line| line.eq_ignore_ascii_case(&format!("Host: 127.0.0.1:{port}"))) {
        return None;
    }
    let uri = Url::parse(&format!("http://127.0.0.1:{port}/callback?{target}")).ok()?;
    let mut states = uri.query_pairs().filter(|(key, _)| key == "state");
    if states.next()?.1 != state || states.next().is_some() {
        return None;
    }
    if uri.query_pairs().any(|(key, _)| key == "error") {
        return Some(Err("Sign-in was declined.".into()));
    }
    let mut codes = uri
        .query_pairs()
        .filter(|(k, v)| k == "code" && !v.is_empty());
    let code = codes.next()?.1.into_owned();
    if codes.next().is_some() {
        return None;
    }
    Some(Ok(code))
}
async fn callback(listener: TcpListener, state: &str, port: u16) -> Result<String, String> {
    loop {
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|_| "Cannot receive sign-in.")?;
        let mut data = [0u8; 16384];
        let mut n = 0;
        let read = async {
            while n < data.len() {
                let k = stream.read(&mut data[n..]).await?;
                if k == 0 {
                    break;
                }
                n += k;
                if data[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    return Ok::<_, std::io::Error>(true);
                }
            }
            Ok(false)
        };
        if !matches!(
            tokio::time::timeout(Duration::from_secs(3), read).await,
            Ok(Ok(true))
        ) {
            continue;
        }
        let code = code_from_request(&String::from_utf8_lossy(&data[..n]), state, port);
        let status = if code.is_some() {
            "200 OK"
        } else {
            "400 Bad Request"
        };
        let _=stream.write_all(format!("HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: text/plain\r\n\r\nReturn to AnnaCode to check the connection.").as_bytes()).await;
        if let Some(result) = code {
            return result;
        }
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Serialize, Deserialize)]
struct Grant {
    client_id: String,
    access_token: String,
    refresh_token: Option<String>,
    expires: u64,
}
fn grant(data: Value, client_id: String, previous: Option<String>) -> Result<Grant, String> {
    let field = |key: &str| {
        data[key]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    if !field("token_type").is_some_and(|s| s.eq_ignore_ascii_case("bearer")) {
        return Err("Expected a bearer token.".into());
    }
    Ok(Grant {
        client_id,
        access_token: field("access_token").ok_or(AGAIN)?,
        refresh_token: field("refresh_token").or(previous),
        expires: now().saturating_add(data["expires_in"].as_u64().unwrap_or(3600)),
    })
}
async fn authorize(
    base: String,
    scope: &str,
    open: impl FnOnce(Url) -> Result<(), String>,
) -> Result<Grant, String> {
    let client = client()?;
    // Only these pinned issuers support public native clients. Never follow metadata to a different host.
    let meta =
        response(client.get(format!("{base}/.well-known/oauth-authorization-server"))).await?;
    for (key, suffix) in [
        ("issuer", ""),
        ("authorization_endpoint", "/authorize"),
        ("token_endpoint", "/token"),
        ("registration_endpoint", "/register"),
    ] {
        if meta[key] != format!("{base}{suffix}") {
            return Err("Provider sign-in settings changed. Update AnnaCode.".into());
        }
    }
    if !meta["code_challenge_methods_supported"]
        .as_array()
        .is_some_and(|a| a.contains(&json!("S256")))
    {
        return Err("This provider requires a different sign-in method.".into());
    }
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|_| "Cannot start local sign-in.")?;
    let port = listener
        .local_addr()
        .map_err(|_| "Cannot start local sign-in.")?
        .port();
    let redirect = format!("http://127.0.0.1:{port}/callback");
    let registered=response(client.post(format!("{base}/register")).json(&json!({
        "client_name":"AnnaCode","application_type":"native","redirect_uris":[redirect],
        "token_endpoint_auth_method":"none","grant_types":["authorization_code","refresh_token"],"response_types":["code"],"scope":scope
    }))).await?;
    let id = registered["client_id"]
        .as_str()
        .ok_or("Client registration failed.")?;
    let verifier = random()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random()?;
    let mut url = Url::parse(&format!("{base}/authorize")).unwrap();
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", id),
        ("redirect_uri", &redirect),
        ("scope", scope),
        ("resource", &base),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    open(url)?;
    let code = callback(listener, &state, port).await?;
    let tokens = response(client.post(format!("{base}/token")).form(&[
        ("grant_type", "authorization_code"),
        ("client_id", id),
        ("redirect_uri", &redirect),
        ("code", &code),
        ("code_verifier", &verifier),
        ("resource", &base),
    ]))
    .await?;
    grant(tokens, id.to_string(), None)
}

async fn bearer(root: PathBuf, id: String) -> Result<String, String> {
    let base = origin(&provider(&id)?);
    bearer_for(root, id, base).await
}

async fn bearer_for(root: PathBuf, id: String, base: String) -> Result<String, String> {
    let _guard = REFRESH.lock().await;
    let mut servers = install::read_servers(&root)?;
    let old: Grant =
        serde_json::from_value(servers[&id]["annaOAuth"].clone()).map_err(|_| AGAIN)?;
    if old.expires > now() + 60 {
        return Ok(old.access_token);
    }
    let refresh = old.refresh_token.as_deref().ok_or(AGAIN)?;
    let data = response(client()?.post(format!("{base}/token")).form(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
        ("client_id", &old.client_id),
        ("resource", &base),
    ]))
    .await
    .map_err(|_| AGAIN)?;
    let next = grant(data, old.client_id, old.refresh_token)?;
    // Uninstall and token rotation must never race to recreate a removed Keychain entry.
    let _vault = VAULT.lock().expect("MCP vault");
    if install::read_servers(&root)? != servers {
        return Err(AGAIN.into());
    }
    servers[&id]["annaOAuth"] = json!(next);
    install::save_servers(&root, &servers)?;
    Ok(next.access_token)
}
pub(super) fn bind(id: &str, root: &Path, transport: McpTransport) -> Result<McpTransport, String> {
    let p = provider(id)?;
    if p.scope.is_none() {
        return Ok(transport);
    }
    let McpTransport::Http { url, .. } = transport else {
        return Err(AGAIN.into());
    };
    if url != p.url {
        return Err(AGAIN.into());
    }
    let root = root.to_owned();
    let id = id.to_owned();
    Ok(McpTransport::OAuth {
        url,
        bearer: Box::new(move || Box::pin(bearer(root.clone(), id.clone()))),
    })
}

fn config(id: &str, p: &Provider, token: &str, host: &str) -> Result<Value, String> {
    let mut config = json!({"url":p.url});
    if id == "gitlab" && !host.trim().is_empty() {
        let url = Url::parse(host.trim()).map_err(|_| "Enter a GitLab HTTPS origin.")?;
        if url.scheme() != "https"
            || url.host().is_none()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Enter an HTTPS origin without a path or credentials.".into());
        }
        config["url"] = json!(format!("{}/api/v4/mcp", url.origin().ascii_serialization()));
    }
    if matches!(id, "github" | "gitlab" | "slack") {
        let token = token.trim();
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("Enter a valid token.".into());
        }
        config["headers"] = json!({"Authorization":format!("Bearer {token}")});
        if id == "github" {
            config["headers"]["X-MCP-Readonly"] = json!("true");
            config["headers"]["X-MCP-Toolsets"] = json!("repos,issues,pull_requests");
        }
    }
    Ok(config)
}
struct Pending;
impl Drop for Pending {
    fn drop(&mut self) {
        PENDING.lock().unwrap().take();
    }
}
#[tauri::command]
pub fn cancel_service(request: String) {
    if let Some((id, cancel)) = PENDING.lock().unwrap().as_ref()
        && *id == request
    {
        cancel.cancel();
    }
}
#[tauri::command]
pub async fn connect_service(
    state: State<'_, AppState>,
    service: String,
    token: String,
    host: String,
    request: String,
) -> Result<PluginView, String> {
    let p = provider(&service)?;
    let mut settings = config(&service, &p, &token, &host)?;
    let cancel = CancellationToken::new();
    let _guard = {
        let mut pending = PENDING.lock().unwrap();
        if pending.is_some() {
            return Err("Another connection is in progress.".into());
        }
        *pending = Some((request, cancel.clone()));
        Pending
    };
    let digest = format!("service:{service}");
    if state
        .store
        .lock()
        .unwrap()
        .plugins
        .iter()
        .any(|e| e.installed_digest.as_ref() == Some(&digest))
    {
        return Err("Already configured. Disconnect first to change accounts.".into());
    }
    let work = async {
        if let Some(scope) = p.scope {
            settings["annaOAuth"] = json!(
                authorize(origin(&p), scope, |url| tauri_plugin_opener::open_url(
                    url.as_str(),
                    None::<&str>
                )
                .map_err(|_| "Cannot open the browser.".to_string()))
                .await?
            );
        }
        install::service(&state, &service, p.name, settings, cancel.clone()).await
    };
    tokio::select! {
        biased;
        _=cancel.cancelled()=>Err("Connection cancelled.".into()),
        result=tokio::time::timeout(Duration::from_secs(240),work)=>result.map_err(|_|"Connection timed out. Please retry.".to_string())?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn browser_callback_and_concurrent_keychain_rotation() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let mut child = tokio::process::Command::new("python3")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/directory_oauth.py"
            ))
            .kill_on_drop(true)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let base = BufReader::new(child.stdout.take().unwrap())
            .lines()
            .next_line()
            .await
            .unwrap()
            .unwrap();
        let auth = authorize(base.clone(), "read", |url| {
            tokio::spawn(async move {
                reqwest::get(url).await.unwrap();
            });
            Ok(())
        });
        let grant = tokio::time::timeout(Duration::from_secs(10), auth)
            .await
            .unwrap()
            .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_owned();
        install::save_servers(&root, &json!({"linear":{"annaOAuth":grant}})).unwrap();
        let get = || bearer_for(root.clone(), "linear".to_owned(), base.clone());
        let (a, b) = tokio::join!(get(), get());
        let saved = install::read_servers(&root).unwrap();
        install::forget(&root).unwrap();
        assert_eq!(a.unwrap(), "second");
        assert_eq!(b.unwrap(), "second");
        assert_eq!(saved["linear"]["annaOAuth"]["refresh_token"], "next");
        assert!(get().await.is_err());
    }

    #[test]
    fn callbacks_only_accept_expected_state_and_host() {
        let request =
            |query: &str| format!("GET /callback?{query} HTTP/1.1\r\nHost: 127.0.0.1:4242\r\n\r\n");
        let good = request("state=x&code=abc%2B123");
        assert_eq!(
            code_from_request(&good, "x", 4242).unwrap().unwrap(),
            "abc+123"
        );
        assert!(code_from_request(&good, "other", 4242).is_none());
        assert!(code_from_request(&good, "x", 4343).is_none());
        assert!(code_from_request(&request("state=x&state=y&code=foo"), "x", 4242).is_none());
        assert!(
            code_from_request(&request("state=x&error=access_denied"), "x", 4242)
                .unwrap()
                .is_err()
        );
    }
    #[test]
    fn provider_credentials_are_scoped() {
        let p = provider("gitlab").unwrap();
        for host in [
            "http://host",
            "https://host/p",
            "https://user@host",
            "https://host?q",
        ] {
            assert!(config("gitlab", &p, "test", host).is_err());
        }
        assert_eq!(
            config("gitlab", &p, "test", "https://git.example.org/").unwrap()["url"],
            "https://git.example.org/api/v4/mcp"
        );
        assert_eq!(
            config("github", &provider("github").unwrap(), "test", "").unwrap()["headers"]["X-MCP-Readonly"],
            "true"
        );
        assert!(
            config("deepwiki", &provider("deepwiki").unwrap(), "test", "")
                .unwrap()
                .get("headers")
                .is_none()
        );
        let data = json!({"token_type":"Bearer","access_token":"new","expires_in":3600});
        assert_eq!(
            grant(data.clone(), "client".into(), Some("old".into()))
                .unwrap()
                .refresh_token
                .unwrap(),
            "old"
        );
        let mut rotated = data;
        rotated["refresh_token"] = json!("rotation");
        assert_eq!(
            grant(rotated, "client".into(), Some("old".into()))
                .unwrap()
                .refresh_token
                .unwrap(),
            "rotation"
        );
    }
    #[cfg(target_os = "macos")]
    #[tokio::test]
    #[ignore = "Public read-only service check"]
    async fn public_directory_connect() {
        let tmp = tempfile::tempdir().unwrap();
        let state = AppState::load(tmp.path().join("sessions.json")).unwrap();
        for id in ["context7", "deepwiki", "openai-docs", "cloudflare-docs"] {
            let p = provider(id).unwrap();
            let view = install::service(
                &state,
                id,
                p.name,
                config(id, &p, "", "").unwrap(),
                CancellationToken::new(),
            )
            .await
            .unwrap();
            assert!(view.enabled);
            assert_eq!(view.service.as_deref(), Some(id));
            remove_registered(&state, view.folder).unwrap();
            println!("{id} connected and removed");
        }
    }
}
