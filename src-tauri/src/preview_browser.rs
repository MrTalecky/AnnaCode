use std::{path::PathBuf, process::Stdio, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{SinkExt, StreamExt};
use harness_core::{PreviewViewport, executable_path};
use reqwest::Url;
use serde_json::{Value, json};
use tokio::{net::TcpStream, process::Command, time::sleep};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::Message};

use crate::dev_preview::{ManagedChild, local_http};

type Frame = (PreviewViewport, Vec<u8>);
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(super) async fn capture(url: &Url) -> Result<Vec<Frame>, String> {
    tokio::time::timeout(Duration::from_secs(30), capture_pages(url))
        .await
        .map_err(|_| "The browser check timed out.".to_owned())?
}

async fn capture_pages(url: &Url) -> Result<Vec<Frame>, String> {
    let mut session = BrowserSession::open(url, false).await?;
    let mut frames = Vec::new();
    for (device, width, height, mobile) in
        [("desktop", 1365, 900, false), ("mobile", 390, 844, true)]
    {
        frames.push(
            session
                .browser
                .frame(url, device, width, height, mobile)
                .await?,
        );
    }
    session.close().await;
    Ok(frames)
}

pub(super) struct BrowserSession {
    pub(super) browser: Browser,
    child: ManagedChild,
    _profile: tempfile::TempDir,
    _proxy: Option<ClosedProxy>,
}

impl BrowserSession {
    pub(super) async fn open(url: &Url, scoped: bool) -> Result<Self, String> {
        let binary = browser_binary().ok_or(
        "Install Chrome or Chromium to run browser checks. The live preview is still available.",
    )?;
        let profile = tempfile::tempdir().map_err(|error| error.to_string())?;
        let mut profile_arg = std::ffi::OsString::from("--user-data-dir=");
        profile_arg.push(profile.path());
        let mut command = Command::new(binary);
        command
            .args([
                "--headless",
                "--remote-debugging-address=127.0.0.1",
                "--remote-debugging-port=0",
                "--disable-background-networking",
                "--disable-extensions",
                "--no-first-run",
                "--no-default-browser-check",
                "about:blank",
            ])
            .arg(profile_arg)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let proxy = if scoped {
            let port = url.port().ok_or("Missing local preview port.")?;
            let (proxy, proxy_port) = ClosedProxy::start().await?;
            command.args([
                format!("--proxy-server=http://127.0.0.1:{proxy_port}"),
                format!("--proxy-bypass-list=<-loopback>;127.0.0.1:{port}"),
                "--disable-quic".into(),
                "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".into(),
            ]);
            Some(proxy)
        } else {
            None
        };
        let mut child = ManagedChild::spawn(command).map_err(|error| error.to_string())?;
        let port_file = profile.path().join("DevToolsActivePort");
        let port = loop {
            if let Ok(value) = tokio::fs::read_to_string(&port_file).await
                && let Some(port) = value
                    .lines()
                    .next()
                    .and_then(|line| line.parse::<u16>().ok())
            {
                break port;
            }
            if let Some(status) = child
                .process
                .try_wait()
                .map_err(|error| error.to_string())?
            {
                return Err(format!(
                    "Chrome exited before the browser check could start ({status})."
                ));
            }
            sleep(Duration::from_millis(50)).await;
        };
        let targets: Vec<Value> = local_http()?
            .get(format!("http://127.0.0.1:{port}/json/list"))
            .send()
            .await
            .map_err(|error| error.to_string())?
            .json()
            .await
            .map_err(|error| error.to_string())?;
        let endpoint = targets
            .iter()
            .filter(|target| target["type"] == "page")
            .filter_map(|target| Url::parse(target["webSocketDebuggerUrl"].as_str()?).ok())
            .find(|url| {
                url.scheme() == "ws"
                    && url.host_str() == Some("127.0.0.1")
                    && url.port() == Some(port)
                    && url.path().starts_with("/devtools/page/")
            })
            .ok_or("Chrome did not expose a local preview target.")?;
        let (socket, _) = tokio_tungstenite::connect_async(endpoint.as_str())
            .await
            .map_err(|error| error.to_string())?;
        let mut browser = Browser {
            socket,
            id: 0,
            origin: url.origin().ascii_serialization(),
            errors: Vec::new(),
            blocked: 0,
            blocked_destination: None,
            status: None,
            main_frame: String::new(),
        };
        for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
            browser.call(method, json!({})).await?;
        }
        browser.main_frame =
            browser.call("Page.getFrameTree", json!({})).await?["frameTree"]["frame"]["id"]
                .as_str()
                .ok_or("Chrome did not initialize a main frame.")?
                .into();
        browser
            .call("Network.setBypassServiceWorker", json!({"bypass":true}))
            .await?;
        browser
            .call(
                "Fetch.enable",
                json!({"patterns":[{"urlPattern":"*","requestStage":"Request"}]}),
            )
            .await?;
        Ok(Self {
            browser,
            child,
            _profile: profile,
            _proxy: proxy,
        })
    }

    pub(super) async fn close(mut self) {
        self.child.stop().await;
    }
}

struct ClosedProxy(tokio::task::JoinHandle<()>);

impl ClosedProxy {
    async fn start() -> Result<(Self, u16), String> {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|error| error.to_string())?;
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        // Chromium has one bypass entry for the approved preview port. Other connections
        // reach this local proxy, which closes them without forwarding anything.
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                drop(stream);
            }
        });
        Ok((Self(task), port))
    }
}

impl Drop for ClosedProxy {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn browser_binary() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    for name in ["Google Chrome", "Chromium", "Google Chrome Canary"] {
        for base in [
            Some(PathBuf::from("/Applications")),
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications")),
        ]
        .into_iter()
        .flatten()
        {
            let path = base.join(format!("{name}.app/Contents/MacOS/{name}"));
            if path.is_file() {
                return Some(path);
            }
        }
    }
    #[cfg(windows)]
    for base in ["LOCALAPPDATA", "PROGRAMFILES", "PROGRAMFILES(X86)"] {
        if let Some(path) = std::env::var_os(base) {
            let path = PathBuf::from(path).join("Google/Chrome/Application/chrome.exe");
            if path.is_file() {
                return Some(path);
            }
        }
    }
    ["google-chrome", "chromium", "chromium-browser", "chrome"]
        .into_iter()
        .find_map(|name| which::which_in(name, Some(executable_path()), ".").ok())
}

pub(super) struct Browser {
    socket: Socket,
    id: u64,
    pub(super) origin: String,
    pub(super) errors: Vec<String>,
    pub(super) blocked: u32,
    pub(super) blocked_destination: Option<String>,
    pub(super) status: Option<u16>,
    main_frame: String,
}

impl Browser {
    async fn send(&mut self, method: &str, params: Value) -> Result<u64, String> {
        self.id += 1;
        self.socket
            .send(Message::Text(
                json!({"id":self.id,"method":method,"params":params})
                    .to_string()
                    .into(),
            ))
            .await
            .map_err(|error| error.to_string())?;
        Ok(self.id)
    }

    pub(super) async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.send(method, params).await?;
        loop {
            let value = self.receive().await?;
            if value["id"].as_u64() == Some(id) {
                if let Some(error) = value["error"]["message"].as_str() {
                    return Err(format!("{method}: {error}"));
                }
                return Ok(value["result"].clone());
            }
            self.event(&value).await?;
        }
    }

    async fn receive(&mut self) -> Result<Value, String> {
        while let Some(message) = self.socket.next().await {
            if let Message::Text(message) = message.map_err(|error| error.to_string())? {
                return serde_json::from_str(&message).map_err(|error| error.to_string());
            }
        }
        Err("Chrome disconnected during the browser check.".into())
    }

    async fn event(&mut self, value: &Value) -> Result<(), String> {
        let params = &value["params"];
        match value["method"].as_str().unwrap_or_default() {
            "Fetch.requestPaused" => {
                let url = params["request"]["url"]
                    .as_str()
                    .and_then(|url| Url::parse(url).ok());
                let document = params["resourceType"] == "Document";
                let allowed = url.as_ref().is_some_and(|url| {
                    url.origin().ascii_serialization() == self.origin
                        || (!document && matches!(url.scheme(), "data" | "blob"))
                });
                let request = &params["requestId"];
                if allowed {
                    self.send("Fetch.continueRequest", json!({"requestId":request}))
                        .await?;
                } else {
                    self.blocked = self.blocked.saturating_add(1);
                    let changes_state = params["request"]["method"].as_str()
                        .is_some_and(|method| !matches!(method, "GET" | "HEAD" | "OPTIONS"));
                    if (document && params["frameId"] == self.main_frame) || changes_state {
                        self.blocked_destination = Some(url.map_or_else(
                            || "an unsupported destination".into(),
                            |url| url.origin().ascii_serialization(),
                        ));
                    }
                    self.send(
                        "Fetch.failRequest",
                        json!({"requestId":request,"errorReason":"BlockedByClient"}),
                    )
                    .await?;
                }
            }
            "Network.responseReceived"
                if params["type"] == "Document" && params["frameId"] == self.main_frame =>
            {
                let response = &params["response"];
                if self.status.is_none()
                    && response["url"]
                        .as_str()
                        .and_then(|url| Url::parse(url).ok())
                        .is_some_and(|url| url.origin().ascii_serialization() == self.origin)
                {
                    self.status = response["status"]
                        .as_u64()
                        .and_then(|status| u16::try_from(status).ok());
                }
            }
            "Runtime.exceptionThrown" => {
                let details = &params["exceptionDetails"];
                if let Some(message) = details["exception"]["description"]
                    .as_str()
                    .or_else(|| details["text"].as_str())
                {
                    self.record_error(message);
                }
            }
            "Runtime.consoleAPICalled" if params["type"] == "error" => {
                let messages = params["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(6)
                    .filter_map(|arg| {
                        arg["value"]
                            .as_str()
                            .or_else(|| arg["description"].as_str())
                    })
                    .map(|message| message.chars().take(300).collect::<String>())
                    .collect::<Vec<_>>()
                    .join(" ");
                self.record_error(&messages);
            }
            "Page.javascriptDialogOpening" => {
                self.send("Page.handleJavaScriptDialog", json!({"accept":false}))
                    .await?;
            }
            _ => {}
        }
        Ok(())
    }

    fn record_error(&mut self, message: &str) {
        if !message.is_empty() && self.errors.len() < 12 {
            let message = message.chars().take(320).collect();
            if !self.errors.contains(&message) {
                self.errors.push(message);
            }
        }
    }

    pub(super) async fn emulate(
        &mut self,
        width: u32,
        height: u32,
        mobile: bool,
    ) -> Result<(), String> {
        self.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width":width,"height":height,"deviceScaleFactor":1,"mobile":mobile,
            }),
        )
        .await?;
        self.call(
            "Emulation.setTouchEmulationEnabled",
            json!({"enabled":mobile}),
        )
        .await?;
        Ok(())
    }

    pub(super) async fn navigate(&mut self, url: &Url) -> Result<(), String> {
        self.errors.clear();
        self.blocked = 0;
        self.status = None;
        let navigation = self
            .call("Page.navigate", json!({"url":url.as_str()}))
            .await?;
        if let Some(error) = navigation["errorText"].as_str() {
            return Err(format!("The preview could not load in Chrome ({error})."));
        }
        let origin = self.origin.clone();
        loop {
            let state = self
                .evaluate("[location.origin,document.readyState]")
                .await?;
            if state[0].as_str() == Some(&origin) && state[1] != "loading" {
                break;
            }
            sleep(Duration::from_millis(90)).await;
        }
        self.settle(Duration::from_millis(300)).await
    }

    pub(super) async fn settle(&mut self, duration: Duration) -> Result<(), String> {
        // Drain paused requests while the browser is waiting for the page to render.
        let until = tokio::time::Instant::now() + duration;
        while let Ok(message) = tokio::time::timeout_at(until, self.receive()).await {
            self.event(&message?).await?;
        }
        Ok(())
    }

    pub(super) async fn screenshot(&mut self) -> Result<Vec<u8>, String> {
        let screenshot = self
            .call(
                "Page.captureScreenshot",
                json!({"format":"png","fromSurface":true,"captureBeyondViewport":false}),
            )
            .await?;
        STANDARD
            .decode(
                screenshot["data"]
                    .as_str()
                    .ok_or("Chrome returned no screenshot.")?,
            )
            .map_err(|error| error.to_string())
    }

    async fn frame(
        &mut self,
        url: &Url,
        device: &str,
        width: u32,
        height: u32,
        mobile: bool,
    ) -> Result<Frame, String> {
        self.call("Page.navigate", json!({"url":"about:blank"}))
            .await?;
        self.emulate(width, height, mobile).await?;
        self.navigate(url).await?;
        let layout = self.evaluate(LAYOUT_PROBE).await?;
        let png = self.screenshot().await?;
        Ok((
            PreviewViewport {
                device: device.into(),
                width,
                height,
                layout_width: layout["width"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or("Chrome returned no layout width.")?,
                content_width: layout["content"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or("Chrome returned no content width.")?,
                title: layout["title"].as_str().unwrap_or_default().into(),
                heading: layout["heading"].as_str().unwrap_or_default().into(),
                http_status: self.status,
                overflow_elements: layout["overflow"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|value| value.as_str().map(str::to_owned))
                    .collect(),
                errors: self.errors.clone(),
                blocked_requests: self.blocked,
                screenshot: String::new(),
            },
            png,
        ))
    }

    pub(super) async fn evaluate(&mut self, expression: &str) -> Result<Value, String> {
        let response = self
            .call(
                "Runtime.evaluate",
                json!({"expression":expression,"returnByValue":true}),
            )
            .await?;
        Ok(response["result"]["value"].clone())
    }
}

const LAYOUT_PROBE: &str = r#"(() => {
    const width = document.documentElement.clientWidth;
    const overflow = [];
    for (const element of (document.body?.querySelectorAll('*') ?? [])) {
        const rect = element.getBoundingClientRect();
        if (rect.width && rect.height && rect.right > width + 1 && getComputedStyle(element).visibility === 'visible') {
            const name = element.tagName.toLowerCase() + (element.id ? '#' + element.id : '');
            if (!overflow.includes(name)) overflow.push(name.slice(0, 100));
            if (overflow.length === 8) break;
        }
    }
    return {
        width,
        content: document.documentElement.scrollWidth,
        title: document.title.trim().slice(0, 160),
        heading: (document.querySelector('h1')?.textContent ?? '').trim().slice(0, 240),
        overflow
    };
})()"#;
