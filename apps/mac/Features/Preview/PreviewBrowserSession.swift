import Foundation
import WebKit

/// The three browser contexts named by MAC-05. KNOBLER creates only the embedded
/// preview context; the other two remain external and are never discovered or opened.
public enum PreviewBrowserContext: String, CaseIterable, Equatable, Sendable {
    case embeddedPreview
    case ownerChrome
    case disposableTestProfile
}

/// Per-preview WebKit storage state.
///
/// Every session owns a new non-persistent website data store. It therefore cannot
/// read or write the owner's Chrome profile, KNOBLER's disposable test profile,
/// Surface Kit storage, or another preview's cookies.
@MainActor
public final class PreviewBrowserSession {
    public let context: PreviewBrowserContext = .embeddedPreview
    public let id: UUID
    public let websiteDataStore: WKWebsiteDataStore

    public init(id: UUID = UUID()) {
        self.id = id
        self.websiteDataStore = .nonPersistent()
    }

    /// Returns a configuration whose storage is scoped to this preview session.
    /// No default/shared WebKit website data store is consulted.
    public func makeWebViewConfiguration() -> WKWebViewConfiguration {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = websiteDataStore
        configuration.defaultWebpagePreferences.allowsContentJavaScript = true
        configuration.preferences.javaScriptCanOpenWindowsAutomatically = false
        return configuration
    }
}
