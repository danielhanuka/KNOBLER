import AppKit
import WebKit

@MainActor
final class Probe: NSObject, WKNavigationDelegate {
    let webView = WKWebView(frame: NSRect(x: 0, y: 0, width: 800, height: 600))
    let script: String

    init(script: String) {
        self.script = script
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        webView.evaluateJavaScript(script) { result, error in
            if let error {
                FileHandle.standardError.write(Data("\(error)\n".utf8))
                exit(1)
            }
            guard let result = result as? String else { exit(1) }
            print(result)
            exit(0)
        }
    }
}

MainActor.assumeIsolated {
    let application = NSApplication.shared
    let page = URL(fileURLWithPath: CommandLine.arguments[1])
    let script = String(data: FileHandle.standardInput.readDataToEndOfFile(), encoding: .utf8)!
    let probe = Probe(script: script)
    probe.webView.navigationDelegate = probe
    probe.webView.loadFileURL(page, allowingReadAccessTo: page.deletingLastPathComponent())
    application.run()
}
