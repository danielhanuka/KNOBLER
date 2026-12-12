import AppKit
import Combine
import SwiftUI
import WebKit
import KnoblerKit

public struct WorkspaceFeatureModule: KnoblerFeatureModule {
    public let id = "workspace"
    public let titleHebrew = HebrewCatalog.UI.workspace
    public let subtitleHebrew = WorkspaceCopy.subtitle
    public let systemImage = "folder"
    public let shortcutDigit: Character? = "5"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = true
    public let availability: FeatureAvailability = .active

    public init() {}

    /// Replaces the planned `workspace` slot. The shared registry file is outside this task's paths.
    @MainActor
    public static func install(into registry: FeatureModuleRegistry) {
        registry.register(WorkspaceFeatureModule())
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(WorkspaceFeatureView(context: context).id(context.controller.state.selectedProjectId))
    }
}

@MainActor
final class WorkspaceFeatureViewModel: ObservableObject {
    let model: WorkspaceModel
    private(set) lazy var host = WorkspaceSurfaceHost(presentsWindow: false)
    let projectId: String
    private var didLoadSurface = false
    private var modelTicket: AnyCancellable?

    private let layout: LayoutModel?

    init(projectId: String, layout: LayoutModel? = nil) {
        self.projectId = projectId
        self.layout = layout
        model = WorkspaceModel(projectId: projectId)
        if let layout {
            let project = projectId
            model.onWorkspaceOpened = { root in layout.recordWorkspaceRoot(root, project: project) }
            model.onFileOpened = { path in layout.recordOpenFile(path, project: project) }
        }
        modelTicket = nil
        modelTicket = model.objectWillChange.sink { [weak self] _ in
            self?.objectWillChange.send()
        }
    }

    func loadSurface(bundleURL: URL?) {
        guard !didLoadSurface, let bundleURL else { return }
        didLoadSurface = true
        loadTask = Task {
            do {
                try await host.load(page: bundleURL)
            } catch {
                didLoadSurface = false
                model.report(WorkspaceFailure.from(error))
            }
        }
    }

    private var loadTask: Task<Void, Never>?
    private var scrollPoll: Task<Void, Never>?

    /// Samples the editor's scroll offset while a file is open so a quit keeps the reading position.
    private func startScrollCapture(path: String) {
        scrollPoll?.cancel()
        guard let layout else { return }
        let project = projectId
        scrollPoll = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 500_000_000)
                guard let self, !Task.isCancelled else { return }
                if let top = try? await self.host.editorScrollTop() {
                    layout.recordScroll(ScrollKey.file(path), position: top, project: project)
                }
            }
        }
    }

    func stopScrollCapture() { scrollPoll?.cancel() }

    /// Reopens the folder and the active file recorded before the last quit. Runs once per pane instance.
    private var didRestore = false
    private var restoreTask: Task<Void, Never>?

    /// Runs a palette action after any session restore has finished; failures reach the status line.
    func runPaletteAction(_ action: WorkspacePaletteAction) {
        Task {
            await restoreTask?.value
            do {
                try await model.perform(action)
                if action == .openReview { presentReview() }
            } catch let failure as WorkspaceFailure {
                model.report(failure)
            } catch {}
        }
    }

    @discardableResult
    func restoreSession(endpoint: KCPEndpoint?, projectRoot: String?) -> Task<Void, Never>? {
        guard !didRestore, model.root == nil, let endpoint else { return restoreTask }
        let session = layout?.session(projectId)
        guard let root = session?.workspaceRoot ?? projectRoot, !root.isEmpty else { return nil }
        didRestore = true
        restoreTask = Task {
            do {
                try await model.openWorkspace(root: URL(fileURLWithPath: root, isDirectory: true), endpoint: endpoint)
            } catch {
                didRestore = false
                return
            }
            try? await model.refreshGit()
            await loadTask?.value
            // Reopen every recorded file (so each is back in the tab strip), the active one last.
            let active = session?.activeFile
            for file in session?.openFiles ?? [] where file != active {
                if (try? model.openFile(file)) == nil { layout?.recordClosedFile(file, project: projectId) }
            }
            if let file = active {
                try? model.openFile(file)
                await presentEditorAndWait()
            }
            objectWillChange.send()
        }
        return restoreTask
    }

    /// Files recorded as open for this project, in tab order.
    var openFilePaths: [String] { layout?.session(projectId).openFiles ?? [] }

    /// Switches the editor to another open file.
    func switchToFile(_ path: String) {
        guard (try? model.openFile(path)) != nil else { return }
        presentEditor()
        objectWillChange.send()
    }

    func closeFile(_ path: String) {
        layout?.recordClosedFile(path, project: projectId)
        if let next = layout?.session(projectId).activeFile, model.openPath == path { switchToFile(next) }
        objectWillChange.send()
    }

    func presentEditor() { Task { await presentEditorAndWait() } }

    private func presentEditorAndWait() async {
        await loadTask?.value
        guard let path = model.openPath, let bytes = model.editorBytes else { return }
        do {
            try await host.openEditor(path: path, bytes: bytes, projectId: projectId, revision: model.daemon.revision)
        } catch {
            model.report(WorkspaceFailure.from(error))
            return
        }
        if let top = layout?.scrollPosition(ScrollKey.file(path), project: projectId) {
            try? await host.setEditorScrollTop(top)
        }
        startScrollCapture(path: path)
    }

    func presentReview() {
        guard let review = model.review, let json = try? review.surfaceJSON() else { return }
        Task { try? await host.mountReview(json: json, projectId: projectId, revision: 0) }
    }

    func saveFromEditor() {
        Task {
            guard let command = try? await host.saveEditor() else { return }
            try? await model.applySurfaceCommand(command)
        }
    }

    func rejectFromReview(hunkID: String, comment: String) {
        Task {
            guard let command = try? await host.rejectInReview(hunkID: hunkID, comment: comment) else { return }
            try? await model.applySurfaceCommand(command)
        }
    }
}

@MainActor
struct WorkspaceFeatureView: View {
    @StateObject private var screen: WorkspaceFeatureViewModel
    private let surfaceBundleURL: URL?
    private let projectRoot: String?
    private let isConnected: Bool

    init(context: FeatureModuleContext) {
        let projectId = context.controller.state.selectedProjectId ?? "demo"
        _screen = StateObject(wrappedValue: WorkspaceFeatureViewModel(projectId: projectId, layout: context.layout))
        surfaceBundleURL = context.surfaceBundleURL ?? SurfaceBundleLocator.locateIndexHTML()
        projectRoot = context.controller.state.activeProject?.root
        isConnected = context.controller.isConnected
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            toolbar
            if let status = screen.model.statusHebrew {
                Text(status)
                    .font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HSplitView {
                sidebar
                    .frame(minWidth: 220, idealWidth: 280)
                detail
                    .frame(minWidth: 420)
            }
        }
        .padding(12)
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
        .sheet(isPresented: palettePresented) {
            palette
        }
        .onAppear {
            screen.loadSurface(bundleURL: surfaceBundleURL)
            restoreProject()
            if let action = WorkspacePaletteRelay.shared.take() {
                screen.runPaletteAction(action)
            }
        }
        .onChange(of: projectRoot) { _, _ in restoreProject() }
        .onChange(of: isConnected) { _, _ in restoreProject() }
        .onDisappear { screen.stopScrollCapture() }
        .onReceive(WorkspacePaletteRelay.shared.$pending) { pending in
            guard pending != nil, let action = WorkspacePaletteRelay.shared.take() else { return }
            screen.runPaletteAction(action)
        }
    }

    private func restoreProject() {
        guard isConnected else { return }
        screen.restoreSession(
            endpoint: ServiceEndpoint.resolve(KnoblerMacAppConfiguration.fromProcess().endpoint),
            projectRoot: projectRoot
        )
    }

    private var toolbar: some View {
        HStack(spacing: 8) {
            Button(WorkspaceCopy.openFolder) { chooseFolder() }
            Button(WorkspaceCopy.palette) { screen.model.palettePresented = true }
                .keyboardShortcut("p", modifiers: [.command, .option])
            Button(WorkspaceCopy.search) { Task { try? await screen.model.perform(.findInProject) } }
            Button(WorkspaceCopy.review) {
                screen.model.reviewPresented = true
                screen.presentReview()
            }
            Spacer(minLength: 8)
        }
    }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(WorkspaceCopy.explorer).font(.headline)
            if !screen.model.relativeDirectory.isEmpty {
                Button(WorkspaceCopy.up) { Task { try? await screen.model.goUp() } }
                Text(screen.model.relativeDirectory)
                    .font(.caption.monospaced())
                    .environment(\.layoutDirection, .leftToRight)
            }
            if screen.model.root != nil, screen.model.entries.isEmpty {
                Text(WorkspaceCopy.emptyTree).foregroundStyle(.secondary)
            }
            List(screen.model.entries) { entry in
                Button {
                    Task {
                        if entry.isDirectory {
                            try? await screen.model.enter(entry.name)
                        } else {
                            let directory = screen.model.relativeDirectory
                            let relative = directory.isEmpty ? entry.name : directory + "/" + entry.name
                            try? screen.model.openFile(relative)
                            screen.presentEditor()
                        }
                    }
                } label: {
                    Label(entry.name, systemImage: entry.isDirectory ? "folder" : "doc.text")
                        .environment(\.layoutDirection, .leftToRight)
                }
                .buttonStyle(.plain)
            }
            .frame(minHeight: 140)

            Text(WorkspaceCopy.search).font(.headline)
            TextField(WorkspaceCopy.searchField, text: searchQuery)
                .textFieldStyle(.roundedBorder)
                .environment(\.layoutDirection, .rightToLeft)
            if screen.model.searchHits.isEmpty {
                Text(WorkspaceCopy.emptySearch).foregroundStyle(.secondary)
            } else {
                List(screen.model.searchHits) { hit in
                    Button {
                        screen.model.definitionPath = hit.path
                        screen.model.caretLine = UInt64(max(hit.line - 1, 0))
                        screen.model.caretCharacter = UInt64(max(hit.column, 0))
                        try? screen.model.openFile(hit.path)
                        screen.presentEditor()
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(hit.path).font(.caption.monospaced())
                            Text(hit.text).lineLimit(1).font(.body.monospaced())
                        }
                        .environment(\.layoutDirection, .leftToRight)
                    }
                    .buttonStyle(.plain)
                }
                .frame(minHeight: 80)
            }

            Text(WorkspaceCopy.git).font(.headline)
            if screen.model.gitFiles.isEmpty {
                Text(WorkspaceCopy.emptyGit).foregroundStyle(.secondary)
            } else {
                List(screen.model.gitFiles) { file in
                    Button {
                        screen.model.selectedGitPath = file.path
                        Task { try? await screen.model.loadHunks(path: file.path) }
                    } label: {
                        Text("\(file.staged)\(file.unstaged) \(file.path)")
                            .font(.body.monospaced())
                            .environment(\.layoutDirection, .leftToRight)
                    }
                    .buttonStyle(.plain)
                }
                .frame(minHeight: 80)
            }
            if !screen.model.gitHunks.isEmpty {
                ForEach(screen.model.gitHunks) { hunk in
                    Button("\(WorkspaceCopy.stageHunk) \(hunk.index)") {
                        screen.model.selectedHunkIndex = hunk.index
                        Task { try? await screen.model.perform(.stageHunk) }
                    }
                }
            }
            Text(WorkspaceCopy.diagnostics).font(.headline)
            if let note = screen.model.diagnosticsNote {
                Text(note).font(.callout)
            }
            ForEach(screen.model.diagnostics) { item in
                Text(item.message)
                    .font(.body.monospaced())
                    .environment(\.layoutDirection, .leftToRight)
            }
        }
    }

    private var detail: some View {
        VStack(alignment: .leading, spacing: 8) {
            if surfaceBundleURL == nil {
                Text(WorkspaceCopy.surfaceMissing)
            }
            if screen.openFilePaths.count > 1 {
                ScrollView(.horizontal) {
                    HStack(spacing: 6) {
                        ForEach(screen.openFilePaths, id: \.self) { path in
                            Button {
                                screen.switchToFile(path)
                            } label: {
                                Text((path as NSString).lastPathComponent)
                                    .font(.caption.monospaced())
                                    .environment(\.layoutDirection, .leftToRight)
                                    .fontWeight(path == screen.model.openPath ? .bold : .regular)
                            }
                            .buttonStyle(.bordered)
                        }
                    }
                }
            }
            WorkspaceWebView(host: screen.host)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            if let path = screen.model.openPath {
                HStack {
                    Text(path)
                        .font(.caption.monospaced())
                        .environment(\.layoutDirection, .leftToRight)
                    Spacer(minLength: 8)
                    Button(WorkspaceCopy.saved) { screen.saveFromEditor() }
                }
            }
            reviewChrome
        }
    }

    @ViewBuilder
    private var reviewChrome: some View {
        if let review = screen.model.review {
            Text(WorkspaceCopy.review).font(.headline)
            ForEach(review.groups) { group in
                VStack(alignment: .leading, spacing: 4) {
                    if let step = group.step {
                        HStack(spacing: 4) {
                            Text(WorkspaceCopy.step)
                            Text(step.id)
                                .font(.body.monospaced())
                                .environment(\.layoutDirection, .leftToRight)
                            Text(step.title)
                        }
                    } else {
                        Text(WorkspaceCopy.unassigned)
                    }
                    ForEach(group.hunks) { hunk in
                        HStack {
                            Text(hunk.path)
                                .font(.caption.monospaced())
                                .environment(\.layoutDirection, .leftToRight)
                            Button(WorkspaceCopy.gate) {
                                _ = screen.model.revealGate(for: hunk.id)
                            }
                            Button(WorkspaceCopy.reject) {
                                let comment = screen.model.reviewComment
                                screen.rejectFromReview(hunkID: hunk.id, comment: comment)
                            }
                        }
                    }
                }
            }
            TextField(WorkspaceCopy.comment, text: reviewComment)
                .textFieldStyle(.roundedBorder)
            if let gate = screen.model.openGateText {
                Text(WorkspaceCopy.gate).font(.subheadline)
                Text(gate)
                    .font(.body.monospaced())
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .environment(\.layoutDirection, .leftToRight)
            }
        } else {
            Text(WorkspaceCopy.emptyReview).foregroundStyle(.secondary)
        }
    }

    private var palette: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(WorkspaceCopy.palette).font(.title2.bold())
            ForEach(WorkspacePaletteAction.allCases) { action in
                Button(action.titleHebrew) {
                    Task { try? await screen.model.perform(action) }
                }
            }
            Button(HebrewCatalog.UI.dismissError) { screen.model.palettePresented = false }
        }
        .padding(20)
        .frame(minWidth: 360)
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
    }

    private var palettePresented: Binding<Bool> {
        Binding(get: { screen.model.palettePresented }, set: { screen.model.palettePresented = $0 })
    }

    private var searchQuery: Binding<String> {
        Binding(get: { screen.model.searchQuery }, set: { screen.model.searchQuery = $0 })
    }

    private var reviewComment: Binding<String> {
        Binding(get: { screen.model.reviewComment }, set: { screen.model.reviewComment = $0 })
    }

    private func chooseFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = WorkspaceCopy.openFolder
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let endpoint = ServiceEndpoint.resolve(KnoblerMacAppConfiguration.fromProcess().endpoint)
        Task {
            try? await screen.model.openWorkspace(root: url, endpoint: endpoint)
            try? await screen.model.refreshGit()
        }
    }
}

struct WorkspaceWebView: NSViewRepresentable {
    let host: WorkspaceSurfaceHost

    func makeNSView(context: Context) -> WKWebView {
        host.webView
    }

    func updateNSView(_ nsView: WKWebView, context: Context) {}
}
