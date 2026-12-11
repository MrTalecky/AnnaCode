import AppKit
import WebKit

private func makeIcon(title: String, path: String) throws {
    let size = CGSize(width: 512, height: 512)
    let image = NSImage(size: size, flipped: false) { rect in
        let tile = NSBezierPath(roundedRect: rect.insetBy(dx: 30, dy: 30), xRadius: 100, yRadius: 100)
        NSGradient(
            starting: NSColor(srgbRed: 0.13, green: 0.35, blue: 0.80, alpha: 1),
            ending: NSColor(srgbRed: 0.25, green: 0.27, blue: 0.64, alpha: 1)
        )?.draw(in: tile, angle: -55)
        let letters = title.split(whereSeparator: \.isWhitespace).prefix(2)
            .compactMap(\.first).map(String.init).joined().uppercased()
        let label = NSAttributedString(string: letters, attributes: [
            .font: NSFont.systemFont(ofSize: 176, weight: .semibold),
            .foregroundColor: NSColor.white,
        ])
        let bounds = label.size()
        label.draw(at: CGPoint(x: (rect.width - bounds.width) / 2, y: (rect.height - bounds.height) / 2))
        return true
    }
    guard let tiff = image.tiffRepresentation,
          let bitmap = NSBitmapImageRep(data: tiff),
          let png = bitmap.representation(using: .png, properties: [:]) else {
        throw CocoaError(.fileWriteUnknown)
    }
    func length(_ number: Int) -> Data {
        var bigEndian = UInt32(number).bigEndian
        return withUnsafeBytes(of: &bigEndian) { Data($0) }
    }
    var icon = Data("icns".utf8)
    icon.append(length(16 + png.count))
    icon.append(Data("ic09".utf8))
    icon.append(length(8 + png.count))
    icon.append(png)
    try icon.write(to: URL(fileURLWithPath: path), options: .atomic)
}

final class ArtifactApp: NSObject, NSApplicationDelegate, WKNavigationDelegate, WKUIDelegate {
    private var window: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let title = Bundle.main.object(forInfoDictionaryKey: "CFBundleName") as? String ?? "AnnaCode App"
        let menu = NSMenu()
        let appMenu = NSMenuItem()
        menu.addItem(appMenu)
        let commands = NSMenu()
        commands.addItem(withTitle: "Quit \(title)", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        appMenu.submenu = commands
        NSApp.mainMenu = menu

        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        configuration.preferences.javaScriptCanOpenWindowsAutomatically = false
        configuration.userContentController.addUserScript(WKUserScript(
            source: """
            for (const type of ['dragover', 'drop']) {
                addEventListener(type, event => { event.preventDefault(); event.stopImmediatePropagation(); }, true);
            }
            for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'WebTransport']) {
                Object.defineProperty(globalThis, name, { value: undefined, configurable: false, writable: false });
            }
            """,
            injectionTime: .atDocumentStart,
            forMainFrameOnly: false
        ))
        let frame = NSRect(x: 0, y: 0, width: 900, height: 680)
        let browser = WKWebView(frame: frame, configuration: configuration)
        browser.navigationDelegate = self
        browser.uiDelegate = self

        let window = NSWindow(
            contentRect: frame,
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.title = title
        window.contentView = browser
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        self.window = window

        guard let url = Bundle.main.url(forResource: "artifact", withExtension: "html"),
              let html = try? String(contentsOf: url, encoding: .utf8) else {
            let alert = NSAlert()
            alert.messageText = "Couldn’t open this app"
            alert.informativeText = "The installed artifact is missing or unreadable."
            alert.runModal()
            NSApp.terminate(nil)
            return
        }

        // Register the network block before exposing generated HTML to WebKit.
        let rules = #"[{"trigger":{"url-filter":".*"},"action":{"type":"block"}},{"trigger":{"url-filter":"^data:"},"action":{"type":"ignore-previous-rules"}},{"trigger":{"url-filter":"^about:"},"action":{"type":"ignore-previous-rules"}}]"#
        WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "offline-artifact-v1", encodedContentRuleList: rules) { list, _ in
            DispatchQueue.main.async {
                guard let list else {
                    let alert = NSAlert()
                    alert.messageText = "Couldn’t start the offline preview"
                    alert.runModal()
                    NSApp.terminate(nil)
                    return
                }
                browser.configuration.userContentController.add(list)
                browser.loadHTMLString(html, baseURL: nil)
            }
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        let initialDocument = action.targetFrame?.isMainFrame == true
            && action.request.url?.absoluteString.split(separator: "#").first == "about:blank"
        decisionHandler(initialDocument ? .allow : .cancel)
    }

    func webView(_ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping ([URL]?) -> Void) {
        completionHandler(nil)
    }

    @available(macOS 12.0, *)
    func webView(_ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType, decisionHandler: @escaping (WKPermissionDecision) -> Void) {
        decisionHandler(.deny)
    }
}

if CommandLine.arguments.count == 4 && CommandLine.arguments[1] == "--icon" {
    do {
        try makeIcon(title: CommandLine.arguments[2], path: CommandLine.arguments[3])
    } catch {
        fputs("Could not create the app icon: \(error)\n", stderr)
        exit(1)
    }
} else {
    let application = NSApplication.shared
    application.setActivationPolicy(.regular)
    let delegate = ArtifactApp()
    application.delegate = delegate
    withExtendedLifetime(delegate) { application.run() }
}
