import AppKit
import WebKit

@MainActor
final class SurfaceHost: NSObject, NSApplicationDelegate, WKNavigationDelegate {
    private let url: URL
    private var window: NSWindow?

    init(url: URL) {
        self.url = url
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        let bounds = NSRect(x: 0, y: 0, width: 1000, height: 800)
        let webView = WKWebView(frame: bounds, configuration: configuration)
        webView.isInspectable = true
        webView.navigationDelegate = self
        let window = NSWindow(
            contentRect: bounds,
            styleMask: [.titled, .closable, .resizable, .miniaturizable],
            backing: .buffered,
            defer: false
        )
        window.title = "בדיקת עורך — T34"
        window.contentView = webView
        self.window = window
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        webView.load(URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData))
    }

    func webView(
        _ webView: WKWebView,
        decidePolicyFor navigationAction: WKNavigationAction,
        decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void
    ) {
        let destination = navigationAction.request.url
        decisionHandler(destination?.scheme == url.scheme &&
            destination?.host == url.host && destination?.port == url.port ? .allow : .cancel)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }
}

let port = CommandLine.arguments.dropFirst().first.flatMap(UInt16.init) ?? 8340
let url = URL(string: "http://127.0.0.1:\(port)/")!
let app = NSApplication.shared
let host = SurfaceHost(url: url)
app.setActivationPolicy(.regular)
app.delegate = host
app.run()
