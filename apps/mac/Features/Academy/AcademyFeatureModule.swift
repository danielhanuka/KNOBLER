import AppKit
import SwiftUI
import WebKit
import KnoblerKit

public struct AcademyFeatureModule: KnoblerFeatureModule {
    public let id = "academy"
    public let titleHebrew = HebrewCatalog.UI.academy
    public let subtitleHebrew = AcademyCopy.subtitle
    public let systemImage = "graduationcap"
    public let shortcutDigit: Character? = nil
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = true
    public let availability: FeatureAvailability = .active
    public let store: AcademyStore

    @MainActor
    public init(store: AcademyStore? = nil) {
        self.store = store ?? AcademyStore()
    }

    /// Replaces the planned `academy` slot. The shared registry file is outside this task's paths.
    @MainActor
    public static func install(into registry: FeatureModuleRegistry) {
        registry.register(AcademyFeatureModule())
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(AcademyFeatureView(store: store, context: context))
    }
}

/// "Explain this" for any command, error or decision row in any module. Renders nothing when
/// learning mode is off or the event's concepts are mastered (the owner can still ask from the
/// Academy pane).
@MainActor
public struct ExplainThisButton: View {
    @ObservedObject var store: AcademyStore
    let event: AcademyEvent
    let open: () -> Void

    public init(store: AcademyStore, event: AcademyEvent, open: @escaping () -> Void = {}) {
        self.store = store
        self.event = event
        self.open = open
    }

    public var body: some View {
        if store.offersExplanation(for: event) {
            Button {
                store.explain(event, force: true)
                open()
            } label: {
                Label(AcademyCopy.explainThis, systemImage: "questionmark.bubble")
            }
            .buttonStyle(.borderless)
            .accessibilityLabel(AcademyCopy.explainThis)
        }
    }
}

@MainActor
public struct AcademyFeatureView: View {
    @ObservedObject private var store: AcademyStore
    @ObservedObject private var controller: ManagerController
    private let surfaceURL: URL?

    public init(store: AcademyStore, context: FeatureModuleContext) {
        self.store = store
        self.controller = context.controller
        // The Surface Kit bundle renders every lesson (bidi-safe DOM, byte-exact copy). Without it
        // the view falls back to native text with all bidi controls stripped.
        self.surfaceURL = context.surfaceBundleURL ?? SurfaceBundleLocator.locateIndexHTML()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label(HebrewCatalog.UI.academy, systemImage: "graduationcap").font(.title3.bold())
                Spacer()
                Toggle(AcademyCopy.learningMode, isOn: Binding(
                    get: { store.learningEnabled },
                    set: { store.setLearningEnabled($0) }
                ))
                .toggleStyle(.switch)
            }
            if store.learningEnabled {
                teaching
            } else {
                Text(AcademyCopy.learningOff).foregroundStyle(.secondary)
                Spacer()
            }
        }
        .padding(12)
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
        .onAppear { store.ingest(controller.state.history) }
        .onReceive(controller.$state) { store.ingest($0.history) }
    }

    private var teaching: some View {
        HSplitView {
            eventList.frame(minWidth: 220, idealWidth: 260)
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if let lesson = store.lesson { lessonView(lesson) }
                    if let status = store.statusHebrew { Text(status).font(.callout) }
                    progressView
                    exercisesView
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 8)
            }
            .frame(minWidth: 380)
        }
    }

    private var eventList: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label(AcademyCopy.events, systemImage: "list.bullet").font(.headline)
            if store.events.isEmpty {
                Text(AcademyCopy.noEvents).foregroundStyle(.secondary)
            }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 6) {
                    ForEach(store.events.reversed()) { event in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(event.kind.titleHebrew).font(.caption).foregroundStyle(.secondary)
                            Text(AcademyBidi.strip(event.text)).lineLimit(2)
                                .environment(\.layoutDirection, AcademyDirection.isHebrewFirst(event.text) ? .rightToLeft : .leftToRight)
                            Button(AcademyCopy.explainThis) { store.explain(event, force: true) }
                                .buttonStyle(.borderless)
                        }
                        .padding(6)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.secondary.opacity(0.08))
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                    }
                }
            }
        }
    }

    private func lessonView(_ lesson: AcademyLesson) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if let surfaceURL {
                AcademySurfaceView(indexHTMLURL: surfaceURL, lesson: store.surfaceLesson(lesson), depth: store.progress.depth)
                    .frame(minHeight: 320)
            } else {
                Text(AcademyCopy.surfaceMissing).font(.caption).foregroundStyle(.secondary)
                Text(AcademyCopy.citedEvent).font(.headline)
                Text(AcademyBidi.strip(lesson.eventText)).font(.body.monospaced()).textSelection(.enabled)
                    .environment(\.layoutDirection, .leftToRight)
                Picker("", selection: Binding(get: { store.progress.depth }, set: { store.setDepth($0) })) {
                    ForEach(AcademyDepth.allCases) { Text($0.titleHebrew).tag($0) }
                }
                .pickerStyle(.segmented)
                Text(store.plainLesson(lesson, at: store.progress.depth)).textSelection(.enabled)
                if !lesson.concepts.isEmpty {
                    Text("\(AcademyCopy.concepts): " + lesson.concepts.compactMap { AcademyGraph.concept($0)?.titleHebrew }.map(AcademyBidi.strip).joined(separator: ", "))
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
        }
    }

    private var progressView: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(AcademyCopy.progress).font(.headline)
            ForEach(AcademyGraph.concepts, id: \.id) { concept in
                let mastered = AcademyMastery.isMastered(store.progress, concept.id)
                let score = store.progress.states[concept.id]?.score ?? 0
                HStack {
                    Text(AcademyBidi.strip(concept.titleHebrew))
                    Spacer()
                    Text(mastered ? AcademyCopy.mastered : "\(AcademyCopy.learning) \(score)/\(AcademyMastery.masteredScore)")
                        .foregroundStyle(.secondary)
                }
            }
            let due = store.reviewDue().compactMap { AcademyGraph.concept($0)?.titleHebrew }.map(AcademyBidi.strip)
            Text(due.isEmpty ? AcademyCopy.noReview : "\(AcademyCopy.reviewDue): " + due.joined(separator: ", "))
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private var exercisesView: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(AcademyCopy.exercises).font(.headline)
            Text(AcademyCopy.sandboxNote).font(.caption).foregroundStyle(.secondary)
            ForEach(AcademyExercise.builtin) { exercise in
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        Text(AcademyBidi.strip(exercise.promptHebrew))
                        if store.progress.completedExercises.contains(exercise.id) {
                            Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
                        }
                    }
                    HStack {
                        TextField(AcademyCopy.answerPlaceholder, text: Binding(
                            get: { store.drafts[exercise.id] ?? "" }, set: { store.drafts[exercise.id] = $0 }))
                        Button(AcademyCopy.submitAnswer) {
                            do { try store.submit(exercise, answer: store.drafts[exercise.id] ?? "") }
                            catch let error as AcademyExerciseError { store.statusHebrew = error.messageHebrew }
                            catch { store.statusHebrew = AcademyCopy.errIO }
                        }
                    }
                }
            }
        }
    }
}

enum AcademyDirection {
    /// First strong character decides, so a Hebrew decision aligns right and a command stays left.
    static func isHebrewFirst(_ text: String) -> Bool {
        for scalar in AcademyBidi.strip(text).unicodeScalars {
            if (0x0590...0x05FF).contains(scalar.value) { return true }
            if scalar.properties.isAlphabetic { return false }
        }
        return false
    }
}

/// Offline `file://`-only WKWebView that mounts the T84/T96 Academy surface
/// (`window.knoblerSurface.academy`) for one lesson. Non-persistent data store, no network.
@MainActor
struct AcademySurfaceView: NSViewRepresentable {
    let indexHTMLURL: URL
    let lesson: [String: Any]
    let depth: AcademyDepth

    func makeCoordinator() -> AcademySurfaceCoordinator { AcademySurfaceCoordinator() }

    func makeNSView(context: Context) -> WKWebView {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        let webView = WKWebView(frame: .zero, configuration: configuration)
        webView.navigationDelegate = context.coordinator
        context.coordinator.webView = webView
        context.coordinator.pending = (lesson, depth)
        webView.loadFileURL(indexHTMLURL, allowingReadAccessTo: indexHTMLURL.deletingLastPathComponent())
        return webView
    }

    func updateNSView(_ webView: WKWebView, context: Context) {
        context.coordinator.update(lesson: lesson, depth: depth)
    }
}

@MainActor
final class AcademySurfaceCoordinator: NSObject, WKNavigationDelegate {
    weak var webView: WKWebView?
    var pending: ([String: Any], AcademyDepth)?
    private var loaded = false
    private var mountedKey: String?

    func update(lesson: [String: Any], depth: AcademyDepth) {
        pending = (lesson, depth)
        if loaded { mount() }
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        loaded = true
        mount()
    }

    func webView(
        _ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
        decisionHandler: @MainActor @escaping (WKNavigationActionPolicy) -> Void
    ) {
        decisionHandler(action.request.url?.isFileURL == true ? .allow : .cancel)
    }

    private func mount() {
        guard let webView, let (lesson, depth) = pending else { return }
        let key = "\(lesson["event_id"] ?? "")|\(depth.rawValue)"
        guard key != mountedKey else { return }
        mountedKey = key
        webView.callAsyncJavaScript(
            """
            if (window.__academy) { window.__academy.dispose(); }
            window.__academy = window.knoblerSurface.academy({ lesson: lesson, depth: depth });
            return "ready";
            """,
            arguments: ["lesson": lesson, "depth": depth.rawValue],
            in: nil, in: .page, completionHandler: nil)
    }
}
