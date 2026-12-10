import AppKit
import SwiftUI
import WebKit
import KnoblerKit

public struct PreviewFeatureModule: KnoblerFeatureModule {
    public let id = "preview"
    public let titleHebrew = HebrewCatalog.UI.preview
    public let subtitleHebrew = "תצוגה מקדימה חיה מבוססת WebKit עם עוגיות ופרופיל מבודדים."
    public let systemImage = "safari"
    public let shortcutDigit: Character? = "6"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = false
    public let availability: FeatureAvailability = .active

    public init() {}

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(PreviewFeatureView(context: context))
    }
}

@MainActor
public final class LivePreviewModel: ObservableObject {
    @Published public var address: String
    @Published public private(set) var documentURL: URL? {
        didSet { if documentURL != oldValue { watchDocument() } }
    }
    @Published public private(set) var reloadRevision: UInt64 = 0
    @Published public private(set) var isLoading = false
    @Published public private(set) var errorMessageHebrew: String?

    public let session: PreviewBrowserSession
    private var lastObservedSourceRevision: UInt64?
    private var fileWatcher: PreviewFileWatcher?

    public init(
        initialURL: URL? = nil,
        session: PreviewBrowserSession? = nil
    ) {
        self.session = session ?? PreviewBrowserSession()
        self.documentURL = initialURL.flatMap { Self.validatedURL(from: $0.absoluteString) }
        self.address = initialURL?.absoluteString ?? ""
        if initialURL != nil && documentURL == nil {
            errorMessageHebrew = "הכתובת אינה תקינה. מזינים כתובת HTTP, HTTPS או קובץ מקומי."
        }
        watchDocument() // `didSet` does not run during initialization.
    }

    /// Local files have no dev server to announce edits, so watch their folder.
    /// HTTP(S) previews reload on daemon revisions (and the dev server's own HMR).
    private func watchDocument() {
        fileWatcher?.stop()
        fileWatcher = nil
        guard let documentURL, documentURL.isFileURL else { return }
        fileWatcher = PreviewFileWatcher(directory: documentURL.deletingLastPathComponent()) { [weak self] in
            self?.requestReload()
        }
    }

    /// Accepts an explicit HTTP(S) or local-file URL. A host without a scheme is
    /// interpreted as HTTP, which is convenient for local development servers.
    public func openAddress() {
        let input = address.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !input.isEmpty else {
            errorMessageHebrew = "מזינים כתובת של שרת פיתוח כדי לפתוח תצוגה מקדימה."
            return
        }

        guard let url = Self.validatedURL(from: input) else {
            errorMessageHebrew = "הכתובת אינה תקינה. מזינים כתובת HTTP, HTTPS או קובץ מקומי."
            return
        }

        errorMessageHebrew = nil
        address = url.absoluteString
        if documentURL == url {
            requestReload()
        } else {
            documentURL = url
        }
    }

    public func open(url: URL) {
        address = url.absoluteString
        openAddress()
    }

    private static func validatedURL(from input: String) -> URL? {
        let normalizedInput = input.contains("://") ? input : "http://\(input)"
        guard let url = URL(string: normalizedInput),
              let scheme = url.scheme?.lowercased(),
              ["http", "https", "file"].contains(scheme),
              url.host != nil || url.isFileURL
        else { return nil }
        return url
    }

    public func requestReload() {
        guard documentURL != nil else { return }
        reloadRevision &+= 1
    }

    /// Called for the daemon/workspace revision. The first value establishes a
    /// baseline; every subsequent change reloads the current preview document.
    public func sourceRevisionDidChange(_ revision: UInt64) {
        if let lastObservedSourceRevision, lastObservedSourceRevision != revision {
            requestReload()
        }
        lastObservedSourceRevision = revision
    }

    fileprivate func navigationDidStart() {
        isLoading = true
        errorMessageHebrew = nil
    }

    fileprivate func navigationDidFinish() {
        isLoading = false
    }

    fileprivate func navigationDidFail() {
        isLoading = false
        errorMessageHebrew = "התצוגה המקדימה לא נטענה. הכתובת נשמרה. בדקו את הכתובת ואת שרת הפיתוח ונסו שוב."
    }
}

@MainActor
public struct PreviewFeatureView: View {
    @ObservedObject private var controller: ManagerController
    @StateObject private var model: LivePreviewModel

    public init(
        context: FeatureModuleContext,
        initialURL: URL? = nil,
        session: PreviewBrowserSession? = nil
    ) {
        self.controller = context.controller
        self._model = StateObject(
            wrappedValue: LivePreviewModel(initialURL: initialURL, session: session)
        )
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Label(HebrewCatalog.UI.preview, systemImage: "safari")
                    .font(.title2.bold())
                Spacer(minLength: 8)
                if model.isLoading {
                    ProgressView()
                        .controlSize(.small)
                        .accessibilityLabel("טוען תצוגה מקדימה")
                }
                Button {
                    model.requestReload()
                } label: {
                    Label("רענון", systemImage: "arrow.clockwise")
                }
                .keyboardShortcut("r", modifiers: .command)
                .disabled(model.documentURL == nil)
                .accessibilityLabel("רענון התצוגה המקדימה")
            }

            HStack(spacing: 8) {
                TextField("כתובת התצוגה המקדימה", text: $model.address)
                    .textFieldStyle(.roundedBorder)
                    .environment(\.layoutDirection, .leftToRight)
                    .accessibilityLabel("כתובת התצוגה המקדימה")
                    .onSubmit(model.openAddress)
                Button("פתיחה", action: model.openAddress)
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
            }

            Label("סביבה מבודדת — העוגיות והפרופיל אינם משותפים עם הדפדפן הראשי או עם פרופיל הבדיקה הזמני.", systemImage: "lock.shield")
                .font(.caption)
                .foregroundStyle(.secondary)

            if let errorMessageHebrew = model.errorMessageHebrew {
                Text(errorMessageHebrew)
                    .foregroundStyle(.red)
                    .accessibilityLabel(errorMessageHebrew)
            }

            if let documentURL = model.documentURL {
                PreviewWebView(
                    documentURL: documentURL,
                    reloadRevision: model.reloadRevision,
                    session: model.session,
                    onStart: model.navigationDidStart,
                    onFinish: model.navigationDidFinish,
                    onFailure: model.navigationDidFail
                )
                .id(model.session.id)
                // Web content sets its own direction; do not mirror the web view.
                .environment(\.layoutDirection, .leftToRight)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .accessibilityLabel("תוכן התצוגה המקדימה")
            } else {
                ContentUnavailableView {
                    Label("אין תצוגה מקדימה", systemImage: "safari")
                } description: {
                    Text("מזינים כתובת של שרת פיתוח כדי להציג תצוגה מקדימה חיה.")
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .padding(16)
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
        .onAppear {
            model.sourceRevisionDidChange(controller.state.currentRev)
        }
        .onChange(of: controller.state.currentRev) { _, newRevision in
            model.sourceRevisionDidChange(newRevision)
        }
    }
}

@MainActor
public struct PreviewWebView: NSViewRepresentable {
    public let documentURL: URL
    public let reloadRevision: UInt64
    public let session: PreviewBrowserSession
    public let onStart: () -> Void
    public let onFinish: () -> Void
    public let onFailure: () -> Void

    public init(
        documentURL: URL,
        reloadRevision: UInt64,
        session: PreviewBrowserSession,
        onStart: @escaping () -> Void = {},
        onFinish: @escaping () -> Void = {},
        onFailure: @escaping () -> Void = {}
    ) {
        self.documentURL = documentURL
        self.reloadRevision = reloadRevision
        self.session = session
        self.onStart = onStart
        self.onFinish = onFinish
        self.onFailure = onFailure
    }

    public func makeCoordinator() -> Coordinator {
        Coordinator(onStart: onStart, onFinish: onFinish, onFailure: onFailure)
    }

    public func makeNSView(context: Context) -> WKWebView {
        let webView = WKWebView(frame: .zero, configuration: session.makeWebViewConfiguration())
        webView.navigationDelegate = context.coordinator
        webView.allowsMagnification = true
        return webView
    }

    public func updateNSView(_ webView: WKWebView, context: Context) {
        context.coordinator.onStart = onStart
        context.coordinator.onFinish = onFinish
        context.coordinator.onFailure = onFailure
        context.coordinator.update(
            webView: webView,
            documentURL: documentURL,
            reloadRevision: reloadRevision
        )
    }

    public static func dismantleNSView(_ webView: WKWebView, coordinator: Coordinator) {
        webView.stopLoading()
        webView.navigationDelegate = nil
    }

    @MainActor
    public final class Coordinator: NSObject, WKNavigationDelegate {
        private var navigationState = PreviewNavigationState()
        private var lastLoadFailed = false
        fileprivate var onStart: () -> Void
        fileprivate var onFinish: () -> Void
        fileprivate var onFailure: () -> Void

        init(
            onStart: @escaping () -> Void,
            onFinish: @escaping () -> Void,
            onFailure: @escaping () -> Void
        ) {
            self.onStart = onStart
            self.onFinish = onFinish
            self.onFailure = onFailure
        }

        func update(
            webView: WKWebView,
            documentURL: URL,
            reloadRevision: UInt64
        ) {
            switch navigationState.action(
                documentURL: documentURL,
                reloadRevision: reloadRevision
            ) {
            case .none:
                break
            case .load(let url):
                load(url, in: webView)
            case .reload:
                // After a failed or not-yet-committed load, `reload` would drop the
                // notification or reload the previous page: request the document again.
                if lastLoadFailed || webView.url == nil, let url = navigationState.documentURL {
                    load(url, in: webView)
                } else {
                    // Bypass caches so changed assets are fetched again.
                    webView.reloadFromOrigin()
                }
            }
        }

        private func load(_ url: URL, in webView: WKWebView) {
            lastLoadFailed = false
            if url.isFileURL {
                webView.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())
            } else {
                webView.load(URLRequest(url: url))
            }
        }

        public func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
            onStart()
        }

        public func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            lastLoadFailed = false
            onFinish()
        }

        public func webView(
            _ webView: WKWebView,
            didFail navigation: WKNavigation!,
            withError error: Error
        ) {
            handleFailure(error)
        }

        public func webView(
            _ webView: WKWebView,
            didFailProvisionalNavigation navigation: WKNavigation!,
            withError error: Error
        ) {
            handleFailure(error)
        }

        /// A reload that supersedes an in-flight load reports "cancelled"; that is
        /// not a failure and must not show an error.
        func handleFailure(_ error: Error) {
            let error = error as NSError
            if error.domain == NSURLErrorDomain && error.code == NSURLErrorCancelled { return }
            lastLoadFailed = true
            onFailure()
        }

        public func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @MainActor @escaping (WKNavigationActionPolicy) -> Void
        ) {
            guard let scheme = navigationAction.request.url?.scheme?.lowercased(),
                  ["http", "https", "file", "about"].contains(scheme)
            else {
                decisionHandler(.cancel)
                return
            }
            decisionHandler(.allow)
        }
    }
}
