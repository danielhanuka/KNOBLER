import SwiftUI
import KnoblerKit

public struct SpecsFeatureModule: KnoblerFeatureModule {
    public let id = "specs"
    public let titleHebrew = HebrewCatalog.UI.specs
    public let subtitleHebrew = SpecsCopy.subtitle
    public let systemImage = "doc.plaintext"
    public let shortcutDigit: Character? = "8"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = true
    public let availability: FeatureAvailability = .active
    public let store: SpecWorkspaceStore

    @MainActor
    public init(store: SpecWorkspaceStore? = nil) {
        self.store = store ?? SpecWorkspaceStore()
    }

    /// Replaces the planned `specs` slot. The shared registry file is outside this task's paths.
    @MainActor
    public static func install(into registry: FeatureModuleRegistry) {
        registry.register(SpecsFeatureModule())
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(SpecsFeatureView(store: store, context: context))
    }
}

@MainActor
public struct SpecsFeatureView: View {
    @ObservedObject private var store: SpecWorkspaceStore
    @ObservedObject private var controller: ManagerController
    private let context: FeatureModuleContext
    private let configuration = KnoblerMacAppConfiguration.fromProcess()

    public init(store: SpecWorkspaceStore, context: FeatureModuleContext) {
        self.store = store
        self.context = context
        self.controller = context.controller
    }

    public var body: some View {
        HSplitView {
            documentList
                .frame(minWidth: 180, idealWidth: 220)
            if let document = store.selected {
                editorPane(document)
                    .frame(minWidth: 420)
            } else {
                Text(SpecsCopy.noDocuments)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .padding(12)
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
        .onAppear { store.ingest(controller.state.history) }
        .onReceive(controller.$state) { store.ingest($0.history) }
    }

    private var documentList: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label(SpecsCopy.documents, systemImage: "doc.on.doc")
                .font(.headline)
            Button {
                store.newDocument()
            } label: {
                Label(SpecsCopy.newDocument, systemImage: "plus")
            }
            ForEach(store.documents) { document in
                Button {
                    store.select(document.id)
                } label: {
                    Text(document.title)
                        .lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(6)
                        .background(document.id == store.selectedID ? Color.accentColor.opacity(0.14) : .clear)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(document.id == store.selectedID ? .isSelected : [])
            }
            Spacer(minLength: 8)
        }
    }

    private func editorPane(_ document: SpecWorkspaceDocument) -> some View {
        let draft = Binding(get: { document.draft }, set: { store.setDraft($0) })
        let selection = Binding(get: { document.selection }, set: { document.selection = $0 })
        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Label(SpecsCopy.editor, systemImage: "pencil.and.outline")
                    .font(.title3.bold())
                Spacer(minLength: 8)
                Toggle(SpecsCopy.preview, isOn: $store.showPreview)
                    .toggleStyle(.switch)
            }

            if store.showPreview {
                preview(document)
            } else {
                CaretTextEditor(text: draft, selection: selection, label: SpecsCopy.editor)
                    .id(document.id)
                    .frame(maxWidth: .infinity, minHeight: 160, maxHeight: .infinity)
                DictationBar(session: store.dictation, text: draft, selection: selection)
            }

            if let status = store.statusHebrew {
                Text(status).font(.callout).textSelection(.enabled)
            }

            HStack(spacing: 8) {
                Button(SpecsCopy.submit) { run { try store.submitDraft() } }
                    .keyboardShortcut("s", modifiers: .command)
                Button(SpecsCopy.acceptAll) { run { try store.acceptAll() } }
                    .disabled(document.editor.changes.isEmpty)
                Button(SpecsCopy.rejectAll) { run { try store.rejectAll() } }
                    .disabled(document.editor.changes.isEmpty)
                Spacer(minLength: 8)
            }

            reviewPane(document)
        }
    }

    /// Runs a local review action and, when connected, tells the daemon.
    private func run(_ action: () throws -> Void) {
        do {
            try action()
        } catch {
            store.statusHebrew = SpecsFailure.from(error).text
            return
        }
        guard controller.isConnected, let endpoint = configuration.endpoint else {
            return
        }
        Task {
            await store.publish(
                controller: controller,
                endpoint: endpoint,
                defaultProjectId: configuration.defaultProjectId
            )
        }
    }

    /// Surface Kit renders the Markdown and any `mermaid` fence from one logical string.
    private func preview(_ document: SpecWorkspaceDocument) -> some View {
        SurfaceView(
            blocks: Self.previewBlocks(for: document.editor.workingText),
            bundleURL: context.surfaceBundleURL,
            bridge: context.surfaceBridge,
            configuration: context.surfaceConfiguration,
            emptyStateHebrew: SpecsCopy.emptyDocument
        )
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    public static func previewBlocks(for markdown: String) -> [SurfaceBlock] {
        guard !markdown.isEmpty else { return [] }
        return SpecDocumentParser.blocks(in: markdown).map { block in
            switch block.kind {
            case .prose:
                return SurfaceBlock(
                    surface: .markdown,
                    logical: block.text,
                    isolates: HebrewBidi.detectIsolationRanges(in: block.text)
                )
            case .fencedCode:
                if block.isMermaid {
                    return SurfaceBlock(surface: .markdown, logical: block.text, isolates: [])
                }
                return SurfaceBlock(surface: .code, logical: block.text, isolates: [])
            }
        }
    }

    private func reviewPane(_ document: SpecWorkspaceDocument) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Label(SpecsCopy.trackedChanges, systemImage: "arrow.2.squarepath")
                .font(.headline)
            if document.heldRevisionCount > 0 {
                Text(SpecsCopy.heldError.text).font(.callout)
            }
            if document.editor.changes.isEmpty {
                Text(SpecsCopy.noChanges).foregroundStyle(.secondary)
            } else {
                ScrollView {
                    Text(Self.inlineReview(document.editor.inlineSegments()))
                        .font(.body.monospaced())
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(maxHeight: 160)
                ScrollView {
                    ForEach(document.editor.changes) { change in
                        HStack(spacing: 8) {
                            Text("\(change.author.titleHebrew) · \(change.kind.titleHebrew)")
                                .font(.caption)
                            Text(change.replacement.isEmpty ? "(\(SpecsCopy.deleted))" : change.replacement)
                                .font(.caption.monospaced())
                                .lineLimit(1)
                            Spacer(minLength: 8)
                            Button(SpecsCopy.accept) { run { try store.accept(change.id) } }
                                .buttonStyle(.borderedProminent)
                            Button(SpecsCopy.reject) { run { try store.reject(change.id) } }
                                .buttonStyle(.bordered)
                        }
                    }
                }
                .frame(maxHeight: 140)
            }
        }
    }

    /// One flowing text: deletions struck through, insertions underlined, so the
    /// difference does not depend on colour alone (HEB-03).
    static func inlineReview(_ segments: [SpecInlineSegment]) -> AttributedString {
        var result = AttributedString()
        for segment in segments {
            var run = AttributedString(segment.text)
            switch segment.style {
            case .unchanged:
                break
            case .inserted:
                run.underlineStyle = .single
                run.foregroundColor = segment.author == .agent ? .blue : .green
            case .deleted:
                run.strikethroughStyle = .single
                run.foregroundColor = .red
            }
            result += run
        }
        return result
    }
}
