import AppKit
import SwiftUI
import WebKit
import KnoblerKit

/// Host bridge contract for T33 Surface Kit (`window.knoblerSurface` + `surface` script message handler).
@MainActor
public protocol SurfaceHostBridge: AnyObject {
    func configure(_ configuration: SurfaceHostConfiguration)
    func render(blocks: [SurfaceBlock])
    func receive(errorResponse: ErrorResponse)
    var onOutboundCommand: ((JSONObject) -> Void)? { get set }
}

/// Recording bridge used by tests to verify Surface Kit host messages without requiring WindowServer.
@MainActor
public final class RecordingSurfaceHostBridge: SurfaceHostBridge {
    public private(set) var lastConfiguration: SurfaceHostConfiguration?
    public private(set) var renderedHistory: [[SurfaceBlock]] = []
    public private(set) var receivedErrors: [ErrorResponse] = []
    public var onOutboundCommand: ((JSONObject) -> Void)?

    public init() {}

    public func configure(_ configuration: SurfaceHostConfiguration) {
        lastConfiguration = configuration
    }

    public func render(blocks: [SurfaceBlock]) {
        renderedHistory.append(blocks)
    }

    public func receive(errorResponse: ErrorResponse) {
        receivedErrors.append(errorResponse)
    }

    public func simulateOutboundCommand(_ command: JSONObject) {
        onOutboundCommand?(command)
    }
}

/// Locates the offline T33 Surface Kit HTML bundle without any network access.
public enum SurfaceBundleLocator {
    public static func locateIndexHTML(explicitDirectory: URL? = nil, currentDirectory: URL = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)) -> URL? {
        var candidates: [URL] = []
        if let explicitDirectory {
            candidates.append(explicitDirectory.appendingPathComponent("index.html"))
        }
        if let envDir = ProcessInfo.processInfo.environment["KNOBLER_SURFACE_DIR"], !envDir.isEmpty {
            candidates.append(URL(fileURLWithPath: envDir, isDirectory: true).appendingPathComponent("index.html"))
        }
        if let resourceURL = Bundle.main.resourceURL {
            candidates.append(resourceURL.appendingPathComponent("surface/index.html"))
        }
        candidates.append(currentDirectory.appendingPathComponent("web/surface/dist/index.html"))
        if let tmpDir = ProcessInfo.processInfo.environment["TMPDIR"], !tmpDir.isEmpty {
            candidates.append(URL(fileURLWithPath: tmpDir, isDirectory: true).appendingPathComponent("knobler-surface/index.html"))
        }
        candidates.append(URL(fileURLWithPath: "/private/tmp/knobler-surface/index.html"))

        for candidate in candidates {
            if FileManager.default.isReadableFile(atPath: candidate.path) {
                return candidate
            }
        }
        return nil
    }
}

/// Offline-only WKWebView host for T33 Surface Kit (`loadFileURL`, `callAsyncJavaScript`, `"surface"` handler).
@MainActor
public struct WKSurfaceHostView: NSViewRepresentable {
    public let indexHTMLURL: URL
    public let blocks: [SurfaceBlock]
    public let configuration: SurfaceHostConfiguration
    public let onOutboundCommand: ((JSONObject) -> Void)?
    /// A transcript: scroll to the newest block whenever blocks change or the view is resized.
    public let followsNewest: Bool

    public init(
        indexHTMLURL: URL,
        blocks: [SurfaceBlock],
        configuration: SurfaceHostConfiguration = SurfaceHostConfiguration(),
        followsNewest: Bool = false,
        onOutboundCommand: ((JSONObject) -> Void)? = nil
    ) {
        self.followsNewest = followsNewest
        self.indexHTMLURL = indexHTMLURL
        self.blocks = blocks
        self.configuration = configuration
        self.onOutboundCommand = onOutboundCommand
    }

    public func makeCoordinator() -> Coordinator {
        Coordinator(onOutboundCommand: onOutboundCommand)
    }

    /// The script that draws `blocks`. A transcript also scrolls to its end, and keeps doing so
    /// when the view is resized (for example when an Ask card appears below it).
    public static func renderScript(followsNewest: Bool) -> String {
        var script = "window.knoblerSurface?.render(blocks);"
        if followsNewest {
            script += """
             const end = () => window.scrollTo(0, Math.max(document.documentElement.scrollHeight, document.body.scrollHeight));
             end();
             if (!window.knoblerFollowsNewest) { window.knoblerFollowsNewest = true; window.addEventListener("resize", end); }
            """
        }
        return script
    }

    public func makeNSView(context: Context) -> WKWebView {
        let userContentController = WKUserContentController()
        userContentController.add(context.coordinator, name: "surface")

        let webConfig = WKWebViewConfiguration()
        webConfig.userContentController = userContentController
        webConfig.websiteDataStore = .nonPersistent()

        let webView = WKWebView(frame: .zero, configuration: webConfig)
        webView.navigationDelegate = context.coordinator
        context.coordinator.webView = webView
        context.coordinator.pendingConfiguration = configuration
        context.coordinator.pendingBlocks = blocks
        context.coordinator.followsNewest = followsNewest

        webView.loadFileURL(indexHTMLURL, allowingReadAccessTo: indexHTMLURL.deletingLastPathComponent())
        return webView
    }

    public func updateNSView(_ webView: WKWebView, context: Context) {
        context.coordinator.onOutboundCommand = onOutboundCommand
        context.coordinator.followsNewest = followsNewest
        context.coordinator.update(configuration: configuration, blocks: blocks)
    }

    public static func dismantleNSView(_ webView: WKWebView, coordinator: Coordinator) {
        webView.configuration.userContentController.removeScriptMessageHandler(forName: "surface")
        webView.navigationDelegate = nil
    }

    @MainActor
    public final class Coordinator: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
        weak var webView: WKWebView?
        var isLoaded = false
        var pendingConfiguration: SurfaceHostConfiguration?
        var pendingBlocks: [SurfaceBlock] = []
        var lastRenderedBlocks: [SurfaceBlock]?
        var lastAppliedConfiguration: SurfaceHostConfiguration?
        var onOutboundCommand: ((JSONObject) -> Void)?
        var followsNewest = false

        init(onOutboundCommand: ((JSONObject) -> Void)?) {
            self.onOutboundCommand = onOutboundCommand
        }

        public func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @MainActor @escaping (WKNavigationActionPolicy) -> Void
        ) {
            // Surface Kit has zero network access: allow only local file:// URLs.
            if let url = navigationAction.request.url, url.isFileURL {
                decisionHandler(.allow)
            } else {
                decisionHandler(.cancel)
            }
        }

        public func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            isLoaded = true
            flush()
        }

        public func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
            guard message.name == "surface" else { return }
            guard JSONSerialization.isValidJSONObject(message.body),
                  let data = try? JSONSerialization.data(withJSONObject: message.body),
                  let object = try? JSONDecoder().decode(JSONObject.self, from: data)
            else { return }
            onOutboundCommand?(object)
        }

        func update(configuration: SurfaceHostConfiguration, blocks: [SurfaceBlock]) {
            pendingConfiguration = configuration
            pendingBlocks = blocks
            if isLoaded {
                flush()
            }
        }

        private func flush() {
            guard let webView else { return }
            if let config = pendingConfiguration, config != lastAppliedConfiguration {
                lastAppliedConfiguration = config
                webView.callAsyncJavaScript(
                    "window.knoblerSurface?.configure(config);",
                    arguments: ["config": config.toDictionary()],
                    in: nil,
                    in: .page,
                    completionHandler: nil
                )
            }
            if pendingBlocks != lastRenderedBlocks {
                lastRenderedBlocks = pendingBlocks
                webView.callAsyncJavaScript(
                    WKSurfaceHostView.renderScript(followsNewest: followsNewest),
                    arguments: ["blocks": pendingBlocks.map { $0.toDictionary() }],
                    in: nil,
                    in: .page,
                    completionHandler: nil
                )
            }
        }
    }
}

/// Renders Surface Kit blocks through `WKSurfaceHostView` when the offline bundle exists,
/// and falls back cleanly to a native HEB-01-compliant renderer otherwise.
@MainActor
public struct SurfaceView: View {
    public let blocks: [SurfaceBlock]
    public let bundleURL: URL?
    public let bridge: (any SurfaceHostBridge)?
    public let configuration: SurfaceHostConfiguration
    public let emptyStateHebrew: String
    public let followsNewest: Bool

    public init(
        blocks: [SurfaceBlock],
        bundleURL: URL? = nil,
        bridge: (any SurfaceHostBridge)? = nil,
        configuration: SurfaceHostConfiguration = SurfaceHostConfiguration(),
        emptyStateHebrew: String,
        followsNewest: Bool = false
    ) {
        self.followsNewest = followsNewest
        self.blocks = blocks
        self.bundleURL = bundleURL
        self.bridge = bridge
        self.configuration = configuration
        self.emptyStateHebrew = emptyStateHebrew
    }

    public var body: some View {
        Group {
            if blocks.isEmpty {
                Text(emptyStateHebrew)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .padding(16)
            } else if let bundleURL {
                WKSurfaceHostView(indexHTMLURL: bundleURL, blocks: blocks, configuration: configuration,
                                  followsNewest: followsNewest)
            } else {
                NativeSurfaceFallbackView(blocks: blocks, followsNewest: followsNewest)
            }
        }
        .onAppear {
            bridge?.configure(configuration)
            bridge?.render(blocks: blocks)
        }
        .onChange(of: blocks) { _, updated in
            bridge?.render(blocks: updated)
        }
        .onChange(of: configuration) { _, updated in
            bridge?.configure(updated)
        }
    }
}

/// Native fallback surface renderer strictly observing `docs/HEBREW_UX.md`:
/// - code and diff blocks are always LTR and start-aligned
/// - chat blocks take direction from first strong character
/// - exact logical bytes are preserved with `.textSelection(.enabled)`
@MainActor
public struct NativeSurfaceFallbackView: View {
    public let blocks: [SurfaceBlock]
    public let followsNewest: Bool

    public init(blocks: [SurfaceBlock], followsNewest: Bool = false) {
        self.blocks = blocks
        self.followsNewest = followsNewest
    }

    /// The block a transcript scrolls to: the newest one.
    static func newestIndex(in blocks: [SurfaceBlock]) -> Int? { blocks.indices.last }

    public var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 10) {
                    ForEach(Array(blocks.enumerated()), id: \.offset) { index, block in
                        blockView(for: block).id(index)
                    }
                }
                .padding(12)
            }
            .onAppear { scrollToNewest(proxy) }
            .onChange(of: blocks) { _, _ in scrollToNewest(proxy) }
        }
    }

    private func scrollToNewest(_ proxy: ScrollViewProxy) {
        guard followsNewest, let index = Self.newestIndex(in: blocks) else { return }
        proxy.scrollTo(index, anchor: .bottom)
    }

    @ViewBuilder
    private func blockView(for block: SurfaceBlock) -> some View {
        switch block.surface {
        case .diff, .code:
            Text(block.logical)
                .font(.system(.body, design: .monospaced))
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(10)
                .background(Color(nsColor: .textBackgroundColor))
                .clipShape(RoundedRectangle(cornerRadius: 8))
                .environment(\.layoutDirection, .leftToRight)
        case .chat, .markdown, .list, .table:
            let direction = HebrewBidi.firstStrongDirection(of: block.logical)
            NativeBidiText(logical: block.logical, direction: direction, isolates: block.isolates)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(10)
                .background(Color(nsColor: .controlBackgroundColor))
                .clipShape(RoundedRectangle(cornerRadius: 8))
        }
    }
}
