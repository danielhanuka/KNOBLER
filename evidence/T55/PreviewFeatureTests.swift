import Foundation
import Testing
import WebKit
import KnoblerKit
@testable import KnoblerMac

@MainActor
private final class RecordingPreviewWebView: WKWebView {
    private(set) var loadedURLs: [URL] = []
    private(set) var reloadCallCount = 0
    private var recordingURL: URL?

    override var url: URL? { recordingURL }

    override func load(_ request: URLRequest) -> WKNavigation? {
        if let requestURL = request.url {
            recordingURL = requestURL
            loadedURLs.append(requestURL)
        }
        return nil
    }

    override func loadFileURL(_ URL: URL, allowingReadAccessTo readAccessURL: URL) -> WKNavigation? {
        recordingURL = URL
        loadedURLs.append(URL)
        return nil
    }

    override func reloadFromOrigin() -> WKNavigation? {
        reloadCallCount += 1
        return nil
    }
}

@MainActor
private func allCookies(in store: WKWebsiteDataStore) async -> [HTTPCookie] {
    await withCheckedContinuation { continuation in
        store.httpCookieStore.getAllCookies { cookies in
            continuation.resume(returning: cookies)
        }
    }
}

@MainActor
private func setCookie(_ cookie: HTTPCookie, in store: WKWebsiteDataStore) async {
    await withCheckedContinuation { continuation in
        store.httpCookieStore.setCookie(cookie) {
            continuation.resume()
        }
    }
}

@Suite("T55 Embedded WebKit Preview")
struct PreviewFeatureTests {
    @Test("Active Preview module replaces its planned registry slot and constructs its native view")
    @MainActor
    func activeModuleRegistration() {
        let registry = FeatureModuleRegistry.defaultRegistry()
        registry.register(PreviewFeatureModule())
        let module = registry.module(for: "preview")
        #expect(module?.availability == .active)
        #expect(module?.shortcutDigit == "6")
        #expect(module?.usesSurfaceKit == false)
        #expect(registry.moduleID(forShortcutDigit: "6") == "preview")

        let runtime = KnoblerMacRuntime(persistence: InMemorySessionPersistence())
        let context = FeatureModuleContext(controller: runtime.controller, selectModule: { _ in })
        _ = module?.makeView(context: context)
    }

    @Test("Source changes call WKWebView.reloadFromOrigin exactly once without duplicate SwiftUI loads")
    @MainActor
    func sourceChangeReloadsWebView() {
        let url = URL(string: "http://127.0.0.1:3000/")!
        let session = PreviewBrowserSession()
        let model = LivePreviewModel(initialURL: url, session: session)
        let representable = PreviewWebView(
            documentURL: url,
            reloadRevision: model.reloadRevision,
            session: session
        )
        let coordinator = representable.makeCoordinator()
        let webView = RecordingPreviewWebView(
            frame: .zero,
            configuration: session.makeWebViewConfiguration()
        )

        model.sourceRevisionDidChange(10) // Initial observation is a baseline.
        coordinator.update(webView: webView, documentURL: url, reloadRevision: model.reloadRevision)
        #expect(webView.loadedURLs == [url])
        #expect(webView.reloadCallCount == 0)
        #expect(model.reloadRevision == 0)

        coordinator.update(webView: webView, documentURL: url, reloadRevision: model.reloadRevision)
        #expect(webView.loadedURLs == [url], "An unchanged SwiftUI update must not navigate again")

        model.sourceRevisionDidChange(11)
        #expect(model.reloadRevision == 1)
        coordinator.update(webView: webView, documentURL: url, reloadRevision: model.reloadRevision)
        #expect(webView.reloadCallCount == 1)
        #expect(webView.loadedURLs == [url])

        coordinator.update(webView: webView, documentURL: url, reloadRevision: model.reloadRevision)
        model.sourceRevisionDidChange(11) // Duplicate events do not reload.
        #expect(model.reloadRevision == 1)
        #expect(webView.reloadCallCount == 1)

        model.sourceRevisionDidChange(12)
        coordinator.update(webView: webView, documentURL: url, reloadRevision: model.reloadRevision)
        #expect(webView.reloadCallCount == 2)
    }

    @Test("Embedded, owner, and disposable-test cookie stores share no cookies or profile storage")
    @MainActor
    func threeContextsShareNoCookiesOrProfile() async {
        let embeddedSession = PreviewBrowserSession()
        let configuration = embeddedSession.makeWebViewConfiguration()
        #expect(configuration.websiteDataStore === embeddedSession.websiteDataStore)
        #expect(!embeddedSession.websiteDataStore.isPersistent)
        #expect(PreviewBrowserContext.allCases.count == 3)

        // External contexts are clean in-memory probes. The test never opens, reads,
        // or modifies the real Chrome profile or KNOBLER's disposable test profile.
        let stores: [(PreviewBrowserContext, WKWebsiteDataStore)] = [
            (.embeddedPreview, embeddedSession.websiteDataStore),
            (.ownerChrome, .nonPersistent()),
            (.disposableTestProfile, .nonPersistent()),
        ]

        #expect(stores[0].1 !== stores[1].1)
        #expect(stores[0].1 !== stores[2].1)
        #expect(stores[1].1 !== stores[2].1)
        #expect(stores.allSatisfy { !$0.1.isPersistent })
        for (_, store) in stores {
            #expect(await allCookies(in: store).isEmpty)
        }

        for (context, store) in stores {
            let cookie = HTTPCookie(properties: [
                .domain: "preview-isolation.invalid",
                .path: "/",
                .name: "knobler_context",
                .value: context.rawValue,
            ])!
            await setCookie(cookie, in: store)
        }

        for (expectedContext, store) in stores {
            let cookies = await allCookies(in: store)
            #expect(cookies.count == 1)
            #expect(cookies.first?.name == "knobler_context")
            #expect(cookies.first?.value == expectedContext.rawValue)
            for (otherContext, _) in stores where otherContext != expectedContext {
                #expect(!cookies.contains { $0.value == otherContext.rawValue })
            }
        }

        let secondPreview = PreviewBrowserSession()
        #expect(secondPreview.id != embeddedSession.id)
        #expect(secondPreview.websiteDataStore !== embeddedSession.websiteDataStore)
        #expect(await allCookies(in: secondPreview.websiteDataStore).isEmpty)
    }
}
