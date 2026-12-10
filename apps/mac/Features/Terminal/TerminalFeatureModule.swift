import KnoblerKit
import SwiftUI

/// The native terminal pane (MAC-04).
public struct TerminalFeatureModule: KnoblerFeatureModule {
    public let id = "terminal"
    public let titleHebrew = HebrewCatalog.UI.terminalFirstUse
    public let subtitleHebrew = "מסוף מקומי מובנה להרצת פקודות ובדיקות."
    public let systemImage = "terminal"
    public let shortcutDigit: Character? = "4"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = false
    public let availability: FeatureAvailability = .active

    private let endpoint: KCPEndpoint?

    public init(endpoint: KCPEndpoint? = ServiceEndpoint.resolve(KnoblerMacAppConfiguration.fromProcess().endpoint)) {
        self.endpoint = endpoint
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        #if canImport(SwiftTerm)
        // The daemon serves `workspace.*` on its local socket only.
        guard case .unixSocket = endpoint, let endpoint else {
            return notice(TerminalStrings.noLocalDaemon)
        }
        let state = context.controller.state
        let project = state.selectedProjectId ?? KnoblerMacAppConfiguration.fromProcess().defaultProjectId
        return AnyView(
            TerminalPane(endpoint: endpoint, projectId: project, root: state.activeProject?.root ?? "", layout: context.layout)
                .id(project)
        )
        #else
        return notice(TerminalStrings.engineMissing)
        #endif
    }

    @MainActor
    private func notice(_ text: String) -> AnyView {
        AnyView(
            Text(text)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .padding(24)
        )
    }
}

#if canImport(SwiftTerm)
/// Pane-local UI state. Kept in an object (not `@State`/`@AppStorage`) so the
/// pane builds with the Command Line Tools, which lack the SwiftUI macro plugin.
@MainActor
final class TerminalPaneState: ObservableObject {
    @Published var rootDraft: String
    @Published var confirmingEnd = false
    private let key: String
    private let layout: LayoutModel?
    private let projectId: ProjectId

    init(projectId: ProjectId, root: String, layout: LayoutModel?) {
        key = "terminal.last.\(projectId)"
        rootDraft = root
        self.layout = layout
        self.projectId = projectId
    }

    var lastTerminal: String {
        get { layout?.session(projectId).activeTerminal ?? UserDefaults.standard.string(forKey: key) ?? "" }
        set {
            UserDefaults.standard.set(newValue, forKey: key)
            layout?.recordActiveTerminal(newValue, project: projectId)
        }
    }
}

@MainActor
struct TerminalPane: View {
    @StateObject private var model: TerminalSessionModel
    @StateObject private var pane: TerminalPaneState

    init(endpoint: KCPEndpoint, projectId: ProjectId, root: String, layout: LayoutModel? = nil) {
        let session = TerminalSessionModel(endpoint: endpoint, projectId: projectId)
        if let layout {
            // Scroll positions survive quit: remembered per terminal, applied after the replay.
            session.scrollMemory = TerminalScrollMemory(
                load: { layout.scrollPosition(ScrollKey.terminal($0), project: projectId) },
                save: { layout.recordScroll(ScrollKey.terminal($0), position: $1, project: projectId) })
        }
        _model = StateObject(wrappedValue: session)
        _pane = StateObject(wrappedValue: TerminalPaneState(projectId: projectId, root: root, layout: layout))

    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            header
            if let error = model.errorText {
                HStack(spacing: 8) {
                    Text(error).foregroundStyle(.red).textSelection(.enabled)
                    Button(TerminalStrings.reconnect) { Task { await reopen() } }
                }
            }
            if let notice = model.noticeText {
                Text(notice).foregroundStyle(.orange)
            }
            if let code = model.exitCode {
                HStack(spacing: 6) {
                    Text("\(TerminalStrings.exited):")
                    Text(String(code)).font(.body.monospaced()).environment(\.layoutDirection, .leftToRight)
                }
                .foregroundStyle(.secondary)
            }
            content
        }
        .padding(16)
        .task { await reopen() }
        .onDisappear {
            let model = model
            Task { await model.detach() }
        }
        .onChange(of: model.activeID) { _, id in
            if let id { pane.lastTerminal = id }
        }
    }

    private var header: some View {
        HStack(spacing: 8) {
            Label(HebrewCatalog.UI.terminalFirstUse, systemImage: "terminal").font(.title2.bold())
            Spacer(minLength: 8)
            if !model.terminals.isEmpty {
                Picker(TerminalStrings.picker, selection: Binding(get: { model.activeID }, set: { model.select($0) })) {
                    ForEach(model.terminals) { terminal in
                        Text(verbatim: "\(terminal.id)  \(terminal.title)").tag(Optional(terminal.id))
                    }
                }
                .frame(maxWidth: 320)
            }
            Button(TerminalStrings.newTerminal) { Task { await model.newTerminal() } }
                .keyboardShortcut("t", modifiers: .command)
                .disabled(!model.isOpen)
            Button(TerminalStrings.endProcess, role: .destructive) { pane.confirmingEnd = true }
                .disabled(model.activeID == nil)
                .confirmationDialog(TerminalStrings.endProcessQuestion, isPresented: $pane.confirmingEnd) {
                    Button(TerminalStrings.endProcess, role: .destructive) { Task { await model.closeActive() } }
                    Button(TerminalStrings.cancel, role: .cancel) {}
                }
        }
    }

    @ViewBuilder
    private var content: some View {
        if model.needsRoot {
            HStack(spacing: 8) {
                TextField(TerminalStrings.rootField, text: $pane.rootDraft)
                    .textFieldStyle(.roundedBorder)
                    .environment(\.layoutDirection, .leftToRight)
                    .onSubmit { Task { await reopen() } }
                Button(TerminalStrings.openRoot) { Task { await reopen() } }
            }
            Spacer()
        } else if let id = model.activeID, model.isOpen {
            TerminalScreenRepresentable(model: model)
                .id(id)
                .environment(\.layoutDirection, .leftToRight)
                .accessibilityLabel(HebrewCatalog.UI.terminalFirstUse)
        } else {
            Text(TerminalStrings.empty)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }

    private func reopen() async {
        await model.open(root: pane.rootDraft, preferred: pane.lastTerminal)
    }
}
#endif
