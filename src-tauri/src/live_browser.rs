use serde::{Deserialize, Serialize};
use tauri::WebviewWindow;

pub(crate) const ARTIFACT_CSP: &str = "<!doctype html><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; form-action 'none'; base-uri 'none'\">";

#[derive(Deserialize)]
pub(crate) struct BrowserFrame {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Deserialize)]
pub(crate) struct BrowserSurface {
    id: String,
    initial_url: Option<String>,
    frame: BrowserFrame,
}

#[derive(Deserialize)]
pub(crate) struct InteractiveSurface {
    id: String,
    html: Option<String>,
    frame: BrowserFrame,
}

#[tauri::command]
pub(crate) async fn interactive_artifact_surface(
    window: WebviewWindow,
    surface: Option<InteractiveSurface>,
    close: Option<String>,
) -> Result<Option<BrowserStatus>, String> {
    #[cfg(target_os = "macos")]
    {
        if surface.as_ref().and_then(|surface| surface.html.as_ref())
            .is_some_and(|html| html.len() > harness_core::MAX_WEB_ARTIFACT_BYTES)
        {
            return Err("The interactive artifact is too large.".into());
        }
        use tauri::Manager;
        let app = window.app_handle().clone();
        native::on_main(&window, true, move |parent, browser| {
            if let Some(id) = close {
                return browser.perform(&id, BrowserAction::Close);
            }
            let (surface, html) = surface.map(|item| (
                Some(BrowserSurface { id: item.id, initial_url: None, frame: item.frame }),
                item.html,
            )).unwrap_or_default();
            browser.show(parent, surface, Some(app), html)
        }).await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, surface, close);
        Err("Interactive artifact preview is available on macOS.".into())
    }
}

#[tauri::command]
pub(crate) async fn design_snapshot(window: WebviewWindow, html: String) -> Result<String, String> {
    if html.len() > harness_core::MAX_WEB_ARTIFACT_BYTES {
        return Err("The app is too large to render.".into());
    }
    #[cfg(target_os = "macos")]
    return native::snapshot(&window, html).await;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err("Interactive editing requires macOS.".into())
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum BrowserAction {
    Navigate { url: String },
    Back,
    Forward,
    Reload,
    Stop,
    Close,
}

#[derive(Serialize)]
pub(crate) struct BrowserStatus {
    url: Option<String>,
    title: Option<String>,
    loading: bool,
    can_go_back: bool,
    can_go_forward: bool,
    error: Option<String>,
    new_tab_url: Option<String>,
}

#[tauri::command]
pub(crate) async fn live_browser_surface(
    window: WebviewWindow,
    surface: Option<BrowserSurface>,
) -> Result<Option<BrowserStatus>, String> {
    #[cfg(target_os = "macos")]
    {
        native::on_main(&window, false, move |parent, browser| {
            browser.show(parent, surface, None, None)
        })
        .await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, surface);
        Err("The live browser is available on macOS.".into())
    }
}

#[tauri::command]
pub(crate) async fn live_browser_action(
    window: WebviewWindow,
    id: String,
    action: BrowserAction,
) -> Result<Option<BrowserStatus>, String> {
    #[cfg(target_os = "macos")]
    {
        native::on_main(&window, false, move |_, browser| browser.perform(&id, action)).await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, id, action);
        Err("The live browser is available on macOS.".into())
    }
}

fn web_url(value: &str) -> Option<reqwest::Url> {
    if value.len() > 8192 {
        return None;
    }
    let url = reqwest::Url::parse(value).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use block2::DynBlock;
    use objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
        rc::{Allocated, Retained},
        runtime::ProtocolObject,
    };
    use objc2_app_kit::NSView;
    use objc2_foundation::{
        NSError, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest,
    };
    use objc2_web_kit::{
        WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
        WKNavigationType, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
    };
    use std::{cell::RefCell, collections::HashMap, time::Duration};

    fn save_canvas(app: tauri::AppHandle, data: String) {
        use base64::Engine;
        use tauri_plugin_dialog::DialogExt;
        use std::sync::atomic::{AtomicBool, Ordering};
        static SAVING: AtomicBool = AtomicBool::new(false);
        if SAVING.swap(true, Ordering::AcqRel) { return; }
        tauri::async_runtime::spawn_blocking(move || {
            // Validate and re-encode only pixels. Never accept a path from the page.
            let save = || -> Result<(), String> {
                let bytes = base64::engine::general_purpose::STANDARD.decode(data)
                    .map_err(|e| e.to_string())?;
                let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(8192);
                limits.max_image_height = Some(8192);
                limits.max_alloc = Some(96 << 20);
                reader.limits(limits);
                let image = reader.decode().map_err(|e| e.to_string())?;
                if let Some(file) = app.dialog().file().set_file_name("Drawing.png")
                    .add_filter("PNG", &["png"]).blocking_save_file() {
                    let path = file.into_path().map_err(|e| e.to_string())?;
                    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")) {
                        return Err("Choose a .png filename".into());
                    }
                    image.save_with_format(path, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                }
                Ok(())
            };
            if let Err(message) = save() {
                app.dialog().message(message).title("Could not save PNG").show(|_| {});
            }
            SAVING.store(false, Ordering::Release);
        });
    }

    thread_local! {
        static BROWSER: RefCell<Browser> = RefCell::new(Browser::default());
        static ARTIFACT: RefCell<Browser> = RefCell::new(Browser::default());
    }

    #[derive(Default)]
    struct NavigationState {
        app: Option<tauri::AppHandle>,
        error: RefCell<Option<String>>,
        new_tab: RefCell<Option<String>>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = NavigationState]
        struct PageNavigation;

        unsafe impl NSObjectProtocol for PageNavigation {}

        unsafe impl WKNavigationDelegate for PageNavigation {
            #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
            fn decide_policy(
                &self,
                view: &WKWebView,
                action: &WKNavigationAction,
                complete: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
            ) {
                let request = unsafe { action.request() };
                if let Some(app) = &self.ivars().app {
                    if !view.isHidden() && unsafe { action.shouldPerformDownload() }
                        && let Some(url) = request.URL().and_then(|u| u.absoluteString())
                        && url.length() <= 16 * 1024 * 1024
                        && let Some(data) = url.to_string().strip_prefix("data:image/png;base64,")
                    {
                        complete.call((WKNavigationActionPolicy::Cancel,));
                        save_canvas(app.clone(), data.to_owned());
                        return;
                    }
                    let allowed = unsafe { action.targetFrame() }.is_some()
                        && request.URL().and_then(|url| url.absoluteString())
                            .is_some_and(|url| matches!(url.to_string().split('#').next(), Some("about:blank")));
                    complete.call((if allowed { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel },));
                    return;
                }
                let url = request
                    .URL()
                    .and_then(|url| url.absoluteString())
                    .and_then(|url| web_url(&url.to_string()));
                let frame = unsafe { action.targetFrame() };
                if frame.is_none() {
                    if let Some(url) = url
                        && unsafe { action.navigationType() } == WKNavigationType::LinkActivated
                    {
                        self.ivars().new_tab.replace(Some(url.into()));
                    }
                    complete.call((WKNavigationActionPolicy::Cancel,));
                } else if url.is_some() {
                    if frame.is_some_and(|frame| unsafe { frame.isMainFrame() }) {
                        self.ivars().error.replace(None);
                    }
                    complete.call((WKNavigationActionPolicy::Allow,));
                } else {
                    complete.call((WKNavigationActionPolicy::Cancel,));
                }
            }

            #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
            fn failed_to_open(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
                self.record_error(error);
            }

            #[unsafe(method(webView:didFailNavigation:withError:))]
            fn failed_to_load(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
                self.record_error(error);
            }
        }
    );

    impl PageNavigation {
        fn new(thread: MainThreadMarker, app: Option<tauri::AppHandle>) -> Retained<Self> {
            let this: Allocated<Self> = Self::alloc(thread);
            let this = this.set_ivars(NavigationState { app, ..Default::default() });
            unsafe { msg_send![super(this), init] }
        }

        fn record_error(&self, error: &NSError) {
            // WebKit cancels its own navigation when the user stops or replaces a load.
            if error.code() != -999 {
                self.ivars()
                    .error
                    .replace(Some(error.localizedDescription().to_string()));
            }
        }
    }

    struct Tab {
        view: Retained<WKWebView>,
        navigation: Retained<PageNavigation>,
    }

    impl Tab {
        fn new(host_view: &NSView, frame: NSRect, app: Option<tauri::AppHandle>) -> Self {
            let thread = MainThreadMarker::new().expect("WebKit is hosted on the main thread");
            let configuration = unsafe { WKWebViewConfiguration::new(thread) };
            // Use an independent, in-memory website store with no Tauri scripts or handlers.
            let store = unsafe { WKWebsiteDataStore::nonPersistentDataStore(thread) };
            unsafe {
                configuration.setWebsiteDataStore(&store);
                configuration
                    .preferences()
                    .setJavaScriptCanOpenWindowsAutomatically(false);
            }
            let view = unsafe {
                WKWebView::initWithFrame_configuration(
                    WKWebView::alloc(thread),
                    frame,
                    &configuration,
                )
            };
            let navigation = PageNavigation::new(thread, app);
            unsafe { view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*navigation))) };
            host_view.addSubview(&view);
            Self { view, navigation }
        }

        fn load_artifact(&self, html: &str) {
            // The navigation delegate also rejects external navigations and popup requests.
            let page = NSString::from_str(&format!("{}{html}", super::ARTIFACT_CSP));
            unsafe { self.view.loadHTMLString_baseURL(&page, None) };
        }

        fn navigate(&self, value: &str) -> Result<(), String> {
            let url =
                web_url(value).ok_or("Enter an HTTP or HTTPS address without credentials.")?;
            let url = NSURL::URLWithString(&NSString::from_str(url.as_str()))
                .ok_or("WebKit could not open this address.")?;
            self.navigation.ivars().error.replace(None);
            unsafe { self.view.loadRequest(&NSURLRequest::requestWithURL(&url)) };
            Ok(())
        }

        fn status(&self) -> BrowserStatus {
            let view = &self.view;
            unsafe {
                BrowserStatus {
                    url: view
                        .URL()
                        .and_then(|url| url.absoluteString())
                        .and_then(|value| web_url(&value.to_string()))
                        .map(Into::into),
                    title: view
                        .title()
                        .map(|value| value.to_string().chars().take(180).collect()),
                    loading: view.isLoading(),
                    can_go_back: view.canGoBack(),
                    can_go_forward: view.canGoForward(),
                    error: self.navigation.ivars().error.borrow().clone(),
                    new_tab_url: self.navigation.ivars().new_tab.take(),
                }
            }
        }
    }

    impl Drop for Tab {
        fn drop(&mut self) {
            unsafe {
                self.view.setNavigationDelegate(None);
                self.view.stopLoading();
            }
            self.view.removeFromSuperview();
        }
    }

    #[derive(Default)]
    pub(super) struct Browser {
        tabs: HashMap<String, Tab>,
        visible: Option<String>,
    }

    impl Browser {
        pub(super) fn show(
            &mut self,
            parent: &WKWebView,
            surface: Option<BrowserSurface>,
            app: Option<tauri::AppHandle>,
            html: Option<String>,
        ) -> Result<Option<BrowserStatus>, String> {
            let host_view = unsafe { parent.superview() }
                .ok_or("The browser is not attached to its main window.")?;
            let frame = surface
                .as_ref()
                .and_then(|item| viewport(parent, &item.frame))
                .map(|rect| parent.convertRect_toView(rect, Some(&host_view)));
            let requested = surface
                .as_ref()
                .filter(|_| frame.is_some())
                .map(|item| item.id.as_str());
            if self.visible.as_deref() != requested
                && let Some(previous) = self.visible.take()
                && let Some(tab) = self.tabs.get(&previous)
            {
                tab.view.setHidden(true);
            }
            let (Some(surface), Some(frame)) = (surface, frame) else {
                return Ok(None);
            };
            if !super::super::valid_task_id(&surface.id) {
                return Err("Invalid browser tab.".into());
            }
            if !self.tabs.contains_key(&surface.id) {
                if self.tabs.len() >= 40 {
                    return Err("Close another browser tab first.".into());
                }
                let html_content = if app.is_some() { Some(html.as_deref().ok_or("The interactive artifact has no content.")?) } else { None };
                let tab = Tab::new(&host_view, frame, app);
                if let Some(app) = html_content {
                    tab.load_artifact(app);
                } else if let Some(url) = &surface.initial_url {
                    tab.navigate(url)?;
                }
                self.tabs.insert(surface.id.clone(), tab);
            }
            let tab = &self.tabs[&surface.id];
            if tab.view.frame() != frame {
                tab.view.setFrame(frame);
            }
            if self.visible.as_deref() != Some(surface.id.as_str()) {
                tab.view.setHidden(false);
            }
            self.visible = Some(surface.id);
            Ok(Some(tab.status()))
        }

        pub(super) fn perform(
            &mut self,
            id: &str,
            action: BrowserAction,
        ) -> Result<Option<BrowserStatus>, String> {
            if matches!(action, BrowserAction::Close) {
                self.tabs.remove(id);
                if self.visible.as_deref() == Some(id) {
                    self.visible = None;
                }
                return Ok(None);
            }
            if self.visible.as_deref() != Some(id) {
                return Err("Select this browser tab first.".into());
            }
            let tab = &self.tabs[id];
            match action {
                BrowserAction::Navigate { url } => tab.navigate(&url)?,
                BrowserAction::Back => {
                    unsafe { tab.view.goBack() };
                }
                BrowserAction::Forward => {
                    unsafe { tab.view.goForward() };
                }
                BrowserAction::Reload => {
                    unsafe { tab.view.reload() };
                }
                BrowserAction::Stop => unsafe { tab.view.stopLoading() },
                BrowserAction::Close => unreachable!(),
            }
            Ok(Some(tab.status()))
        }
    }

    fn viewport(parent: &WKWebView, frame: &BrowserFrame) -> Option<NSRect> {
        // The HTML viewport starts below the title bar in the enclosing WebKit view.
        let bounds = parent.safeAreaRect();
        let zoom = unsafe { parent.pageZoom() };
        let x = frame.x * zoom;
        let top = frame.y * zoom;
        let width = (frame.width * zoom).min(bounds.size.width - x);
        let height = (frame.height * zoom).min(bounds.size.height - top);
        if ![x, top, width, height]
            .iter()
            .all(|value| value.is_finite())
            || x < 0.0
            || top < 0.0
            || width < 4.0
            || height < 4.0
        {
            return None;
        }
        let y = if parent.isFlipped() {
            top
        } else {
            bounds.size.height - top - height
        };
        Some(NSRect::new(
            NSPoint::new(bounds.origin.x + x, bounds.origin.y + y),
            NSSize::new(width, height),
        ))
    }

    // Keep offscreen rendering separate from both the app and the visible Play surface.
    // Only inert, size-limited markup crosses the boundary. The editor sanitizes it again.
    thread_local! {
        static RENDERS: RefCell<HashMap<u64, Tab>> = RefCell::new(HashMap::new());
    }

    pub(super) async fn snapshot(window: &WebviewWindow, html: String) -> Result<String, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        use tauri::Manager;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let app = window.app_handle().clone();
        on_main(window, true, move |parent, _| {
            let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(1280., 900.));
            let tab = Tab::new(parent, frame, Some(app));
            tab.view.setHidden(true);
            tab.load_artifact(&html);
            RENDERS.with(|tabs| tabs.borrow_mut().insert(id, tab));
            Ok(())
        }).await?;
        let result = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                tokio::time::sleep(Duration::from_millis(180)).await;
                let (send, receive) = tokio::sync::oneshot::channel();
                on_main(window, true, move |_, _| RENDERS.with(|tabs| {
                    let tabs = tabs.borrow();
                    let tab = tabs.get(&id).ok_or("The render was closed.")?;
                    let send = RefCell::new(Some(send));
                    let done = block2::RcBlock::new(move |object: *mut objc2::runtime::AnyObject, error: *mut NSError| {
                        let Some(tx) = send.take() else { return };
                        let value = unsafe { object.as_ref() }.and_then(|o| o.downcast_ref::<NSString>());
                        let result = match value {
                            Some(s) if s.length() <= 2_000_000 => Ok(s.to_string()),
                            Some(_) => Err("Rendered document is too large.".to_owned()),
                            None if error.is_null() => Ok(String::new()),
                            None => Err("Could not read the app layout.".to_owned()),
                        };
                        let _ = tx.send(result);
                    });
                    let script = NSString::from_str(include_str!("design_snapshot.js"));
                    unsafe { tab.view.evaluateJavaScript_completionHandler(&script, Some(&done)) };
                    Ok(())
                })).await?;
                let markup = receive.await.map_err(|_| "Render cancelled.")??;
                if !markup.is_empty() { return Ok::<_, String>(markup); }
            }
        }).await;
        on_main(window, true, move |_, _| {
            RENDERS.with(|tabs| tabs.borrow_mut().remove(&id));
            Ok(())
        }).await?;
        result.map_err(|_| "No editable layout appeared. Try Play or ask for an HTML version.")?
    }

    pub(super) async fn on_main<T: Send + 'static>(
        window: &WebviewWindow,
        offline: bool,
        action: impl FnOnce(&WKWebView, &mut Browser) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (send, receive) = tokio::sync::oneshot::channel();
        window
            .with_webview(move |platform| {
                // The Tauri window owns this native view and dispatches onto its UI thread.
                let parent = unsafe { &*platform.inner().cast::<WKWebView>() };
                let surface = if offline { &ARTIFACT } else { &BROWSER };
                let result = surface.with(|browser| action(parent, &mut browser.borrow_mut()));
                let _ = send.send(result);
            })
            .map_err(|error| error.to_string())?;
        tokio::time::timeout(Duration::from_secs(5), receive)
            .await
            .map_err(|_| "The browser window did not respond.")?
            .map_err(|_| "The browser window closed.")?
    }
}

#[cfg(test)]
mod tests {
    use super::web_url;

    #[test]
    fn browser_addresses_keep_native_pages_away_from_app_protocols() {
        for value in ["https://example.com/a", "http://127.0.0.1:8080/"] {
            assert!(web_url(value).is_some());
        }
        for value in [
            "tauri://localhost",
            "file:///tmp/index.html",
            "javascript:void(0)",
            "https://name:pass@example.com/",
        ] {
            assert!(web_url(value).is_none());
        }
    }
}
