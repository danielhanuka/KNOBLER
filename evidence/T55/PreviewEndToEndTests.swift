import AppKit
import Foundation
import SwiftUI
import Testing
import WebKit
import KnoblerKit
@testable import KnoblerMac

// Real WebKit, real SwiftUI view, real files, real kcp-mock daemon and a loopback HTTP server.

private let evidenceDirectory = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
private let repoRoot = evidenceDirectory.deletingLastPathComponent().deletingLastPathComponent()

/// A Python helper that prints one line when ready.
private final class Helper {
    let process = Process()
    let firstLine: String

    init(script: URL, arguments: [String] = []) throws {
        process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        process.arguments = ["-B", script.path] + arguments
        let pipe = Pipe()
        process.standardOutput = pipe
        try process.run()
        var line = Data()
        while true {
            let byte = pipe.fileHandleForReading.readData(ofLength: 1)
            if byte.isEmpty || byte[0] == 0x0A { break }
            line.append(byte)
        }
        firstLine = String(decoding: line, as: UTF8.self)
    }

    deinit { process.terminate() }
}

private func scratchDirectory() throws -> URL {
    let base = ProcessInfo.processInfo.environment["TMPDIR"] ?? "/private/tmp"
    let directory = URL(fileURLWithPath: base, isDirectory: true)
        .appendingPathComponent("t55-\(UUID().uuidString.prefix(8))", isDirectory: true)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    return directory
}

@MainActor
private func host(_ view: PreviewFeatureView) -> NSWindow {
    _ = NSApplication.shared
    let window = NSWindow(
        contentRect: NSRect(x: -4000, y: -4000, width: 800, height: 600),
        styleMask: [.titled], backing: .buffered, defer: false
    )
    window.isReleasedWhenClosed = false
    window.contentView = NSHostingView(rootView: view)
    window.orderFrontRegardless()
    return window
}

@MainActor
private func findWebView(in view: NSView?) -> WKWebView? {
    guard let view else { return nil }
    if let webView = view as? WKWebView { return webView }
    return view.subviews.lazy.compactMap { findWebView(in: $0) }.first
}

@MainActor
private func waitForTitle(_ title: String, in window: NSWindow, seconds: Double = 15) async -> String? {
    let deadline = Date().addingTimeInterval(seconds)
    var last: String?
    while Date() < deadline {
        last = findWebView(in: window.contentView)?.title
        if last == title { return last }
        try? await Task.sleep(for: .milliseconds(50))
    }
    return last
}

@MainActor
private func load(_ url: URL, in webView: WKWebView, expecting prefix: String) async -> String {
    webView.load(URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData))
    for _ in 0..<300 {
        if !webView.isLoading, webView.url == url, let title = webView.title, title.hasPrefix(prefix) {
            return title
        }
        try? await Task.sleep(for: .milliseconds(50))
    }
    return "timeout"
}

@Suite("T55 Preview end to end", .serialized)
struct PreviewEndToEndTests {
    @Test("Editing an asset of a local page reloads the hosted preview")
    @MainActor
    func fileEditReloads() async throws {
        let directory = try scratchDirectory()
        defer { try? FileManager.default.removeItem(at: directory) }
        let assets = directory.appendingPathComponent("assets", isDirectory: true)
        try FileManager.default.createDirectory(at: assets, withIntermediateDirectories: true)
        let script = assets.appendingPathComponent("app.js")
        let page = directory.appendingPathComponent("index.html")
        try "document.title = 'before'".write(to: script, atomically: false, encoding: .utf8)
        try "<!doctype html><title>empty</title><script src=\"assets/app.js\"></script>"
            .write(to: page, atomically: false, encoding: .utf8)

        let controller = ManagerController(persistence: InMemorySessionPersistence())
        let window = host(PreviewFeatureView(
            context: FeatureModuleContext(controller: controller, selectModule: { _ in }),
            initialURL: page
        ))
        defer { window.close() }
        #expect(await waitForTitle("before", in: window) == "before")

        try await Task.sleep(for: .milliseconds(500))
        try "document.title = 'after'".write(to: script, atomically: false, encoding: .utf8)
        #expect(await waitForTitle("after", in: window) == "after")
        #expect(controller.state.currentRev == 0, "No daemon event was involved")
    }

    @Test("A committed daemon event reloads the hosted HTTP preview; no event, no reload")
    @MainActor
    func daemonRevisionReloads() async throws {
        let server = try Helper(script: evidenceDirectory.appendingPathComponent("preview_server.py"))
        let url = try #require(URL(string: "http://127.0.0.1:\(server.firstLine)/count"))
        // Unix socket paths are short: keep the mock directory name small.
        let directory = try scratchDirectory()
        defer { try? FileManager.default.removeItem(at: directory) }
        let mock = try Helper(
            script: repoRoot.appendingPathComponent("tools/kcp-mock/server.py"),
            arguments: ["--directory", directory.path]
        )
        struct Endpoints: Decodable { let unix: String }
        let endpoints = try JSONDecoder().decode(Endpoints.self, from: Data(mock.firstLine.utf8))

        let controller = ManagerController(persistence: InMemorySessionPersistence())
        try await controller.connect(endpoint: .unixSocket(path: endpoints.unix))
        let window = host(PreviewFeatureView(
            context: FeatureModuleContext(controller: controller, selectModule: { _ in }),
            initialURL: url
        ))
        defer { window.close() }
        #expect(await waitForTitle("count-1", in: window) == "count-1")

        try await Task.sleep(for: .seconds(1))
        #expect(findWebView(in: window.contentView)?.title == "count-1", "Idle preview must not reload")

        let before = controller.state.currentRev
        try await controller.perform(.openProject("demo"))
        #expect(controller.state.currentRev > before)
        #expect(await waitForTitle("count-2", in: window) == "count-2")
        await controller.disconnect()
    }

    @Test("Cookies set in one context are never sent by another, as seen by the server")
    @MainActor
    func cookiesAreNotSentAcrossContexts() async throws {
        let server = try Helper(script: evidenceDirectory.appendingPathComponent("preview_server.py"))
        let base = "http://127.0.0.1:\(server.firstLine)"
        let set = try #require(URL(string: "\(base)/set?preview"))
        let echo = try #require(URL(string: "\(base)/echo"))

        _ = NSApplication.shared
        func webView(_ configuration: WKWebViewConfiguration) -> WKWebView {
            WKWebView(frame: NSRect(x: 0, y: 0, width: 200, height: 200), configuration: configuration)
        }
        // Stand-ins for the owner's browser and the disposable test profile: separate
        // WebKit stores. Real Chrome is not launched (see REPORT.md).
        func standIn() -> WKWebViewConfiguration {
            let configuration = WKWebViewConfiguration()
            configuration.websiteDataStore = .nonPersistent()
            return configuration
        }
        let preview = webView(PreviewBrowserSession().makeWebViewConfiguration())
        let owner = webView(standIn())
        let disposable = webView(standIn())

        #expect(await load(set, in: preview, expecting: "set") == "set")
        #expect(await load(echo, in: preview, expecting: "sent") == "sent[probe=preview]")
        #expect(await load(echo, in: owner, expecting: "sent") == "sent[]")
        #expect(await load(echo, in: disposable, expecting: "sent") == "sent[]")

        let ownerSet = try #require(URL(string: "\(base)/set?owner"))
        let disposableSet = try #require(URL(string: "\(base)/set?disposable"))
        #expect(await load(ownerSet, in: owner, expecting: "set") == "set")
        #expect(await load(disposableSet, in: disposable, expecting: "set") == "set")
        #expect(await load(echo, in: preview, expecting: "sent") == "sent[probe=preview]")
        #expect(await load(echo, in: owner, expecting: "sent") == "sent[probe=owner]")
        #expect(await load(echo, in: disposable, expecting: "sent") == "sent[probe=disposable]")

        let secondPreview = webView(PreviewBrowserSession().makeWebViewConfiguration())
        #expect(await load(echo, in: secondPreview, expecting: "sent") == "sent[]")
    }
}
