import SwiftUI
import KnoblerKit

/// Launch configuration parsed from command-line flags or environment variables for independent Mac launches.
public struct KnoblerMacAppConfiguration: Equatable, Sendable {
    public var endpoint: KCPEndpoint?
    public var stateFileURL: URL
    public var surfaceDirectoryURL: URL?
    public var defaultProjectId: ProjectId

    public init(
        endpoint: KCPEndpoint? = nil,
        stateFileURL: URL = JSONFileSessionPersistence.defaultURL(),
        surfaceDirectoryURL: URL? = nil,
        defaultProjectId: ProjectId = "demo"
    ) {
        self.endpoint = endpoint
        self.stateFileURL = stateFileURL
        self.surfaceDirectoryURL = surfaceDirectoryURL
        self.defaultProjectId = defaultProjectId
    }

    public static func fromProcess(
        arguments: [String] = ProcessInfo.processInfo.arguments,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> KnoblerMacAppConfiguration {
        func flagValue(_ name: String) -> String? {
            guard let index = arguments.firstIndex(of: name), index + 1 < arguments.count else {
                return nil
            }
            return arguments[index + 1]
        }

        let unixPath = flagValue("--kcp-unix") ?? environment["KNOBLER_KCP_UNIX"]
        let wsString = flagValue("--kcp-ws") ?? environment["KNOBLER_KCP_WS"]
        let tokenFile = flagValue("--kcp-token-file") ?? environment["KNOBLER_KCP_TOKEN_FILE"]
        let statePath = flagValue("--state-file") ?? environment["KNOBLER_STATE_FILE"]
        let surfaceDir = flagValue("--surface-dir") ?? environment["KNOBLER_SURFACE_DIR"]
        let project = flagValue("--project") ?? environment["KNOBLER_PROJECT"] ?? "demo"

        var endpoint: KCPEndpoint?
        if let unixPath, !unixPath.isEmpty {
            endpoint = .unixSocket(path: unixPath)
        } else if let wsString, let wsURL = URL(string: wsString), let tokenFile, !tokenFile.isEmpty {
            endpoint = .webSocketWithTokenFile(url: wsURL, tokenFile: URL(fileURLWithPath: tokenFile))
        }

        let stateURL = statePath.map { URL(fileURLWithPath: $0) } ?? JSONFileSessionPersistence.defaultURL()
        let surfaceURL = surfaceDir.map { URL(fileURLWithPath: $0, isDirectory: true) }

        return KnoblerMacAppConfiguration(
            endpoint: endpoint,
            stateFileURL: stateURL,
            surfaceDirectoryURL: surfaceURL,
            defaultProjectId: project
        )
    }
}

/// Top-level observable runtime wiring `ManagerController`, `FeatureModuleRegistry`, and Surface Kit host.
@MainActor
public final class KnoblerMacRuntime: ObservableObject {
    public let configuration: KnoblerMacAppConfiguration
    public let controller: ManagerController
    public let registry: FeatureModuleRegistry
    public let surfaceBundleURL: URL?
    public let surfaceBridge: (any SurfaceHostBridge)?
    @Published public var surfaceConfiguration: SurfaceHostConfiguration
    @Published public var projectPickerError: HebrewErrorCopy?
    public let layout: LayoutModel
    /// The live runtime, so `applicationWillTerminate` can flush pending state.
    public private(set) static weak var current: KnoblerMacRuntime?

    public init(
        configuration: KnoblerMacAppConfiguration = KnoblerMacAppConfiguration(),
        registry: FeatureModuleRegistry? = nil,
        persistence: (any SessionPersistenceStore)? = nil,
        surfaceBridge: (any SurfaceHostBridge)? = nil,
        layout: LayoutModel? = nil
    ) {
        self.configuration = configuration
        let store = persistence ?? JSONFileSessionPersistence(fileURL: configuration.stateFileURL)
        self.controller = ManagerController(persistence: store)
        // Injected persistence means a test or preview: never touch the owner's real layout file then.
        let layoutFile = persistence == nil
            ? configuration.stateFileURL.deletingLastPathComponent().appendingPathComponent("layout-state.json")
            : URL(fileURLWithPath: ProcessInfo.processInfo.environment["TMPDIR"] ?? NSTemporaryDirectory()).appendingPathComponent("knobler-layout-\(UUID().uuidString).json")
        let layoutModel = layout ?? LayoutModel(store: LayoutStateStore(fileURL: layoutFile))
        self.layout = layoutModel
        // Full state restoration: reopen on the pane the owner left in front.
        self.controller.selectedModuleID = layoutModel.selectedModule
        self.registry = registry ?? FeatureModuleRegistry.defaultRegistry()
        self.surfaceBundleURL = SurfaceBundleLocator.locateIndexHTML(explicitDirectory: configuration.surfaceDirectoryURL)
        self.surfaceBridge = surfaceBridge
        self.surfaceConfiguration = SurfaceHostConfiguration(locale: "he", theme: "system", textScale: 1.0, reducedMotion: false)
        Self.current = self
        ServiceFeatureModule.install(into: self.registry)
        ServiceIntegration.startIfNeeded(controller: self.controller)
    }

    public func connectIfConfigured() async {
        let endpoint = ServiceEndpoint.resolve(configuration.endpoint)
        for attempt in 0..<5 {
            do {
                try await controller.connect(endpoint: endpoint, projectId: configuration.defaultProjectId)
                return
            } catch {
                if attempt == 4 { return }
                try? await Task.sleep(nanoseconds: 250_000_000)
            }
        }
    }

    /// Runs the system folder panel and sends the chosen root through T99 `project.create`.
    public func chooseProjectFolder() async {
        guard let root = ProjectFolderPanel.chooseProjectFolder() else { return }
        await openProjectFolder(root)
    }

    /// Opens a project from the daemon's list by its own identity and root.
    public func openListedProject(_ project: ProjectRecord) async {
        do {
            try await controller.openListedProject(project)
            projectPickerError = nil
        } catch {
            projectPickerError = controller.state.lastError?.copy
                ?? HebrewCatalog.errorCopy(for: .providerUnavailable)
        }
    }

    /// Also used when reopening a listed project, so every real folder follows the same root path.
    public func openProjectFolder(_ root: URL) async {
        do {
            try await controller.createOrOpenProject(at: root)
            projectPickerError = nil
        } catch {
            projectPickerError = controller.state.lastError?.copy
                ?? HebrewCatalog.errorCopy(for: .providerUnavailable)
        }
    }

    /// Palette entries: presets, saved layouts, module navigation and the workspace IDE actions.
    public func paletteCommands() -> [PaletteCommand] {
        var commands: [PaletteCommand] = []
        let layout = self.layout
        for preset in LayoutPreset.allCases {
            commands.append(PaletteCommand(
                id: "preset.\(preset.rawValue)",
                title: "\(LayoutCopy.switchPrefix): \(preset.titleHebrew)",
                keywords: "layout preset \(preset.rawValue)"
            ) { [controller] in
                layout.apply(preset: preset)
                controller.selectedModuleID = layout.selectedModule
            })
        }
        for saved in layout.state.saved {
            commands.append(PaletteCommand(
                id: "saved.\(saved.name)",
                title: "\(LayoutCopy.savedPrefix): \(saved.name)",
                keywords: "layout saved"
            ) { [controller] in
                layout.apply(saved)
                controller.selectedModuleID = layout.selectedModule
            })
        }
        commands.append(PaletteCommand(id: "layout.save", title: LayoutCopy.saveCurrent, keywords: "save layout") {
            let taken = Set(layout.state.saved.map(\.name))
            var index = 1
            while taken.contains(LayoutCopy.savedLayoutName(index: index)) { index += 1 }
            layout.saveCurrentLayout(named: LayoutCopy.savedLayoutName(index: index))
        })
        for saved in layout.state.saved {
            let name = saved.name
            commands.append(PaletteCommand(
                id: "delete.\(name)",
                title: "\(LayoutCopy.deleteLayout): \(name)",
                keywords: "delete layout"
            ) { layout.deleteSavedLayout(named: name) })
        }
        commands.append(PaletteCommand(id: "layout.sidebar", title: LayoutCopy.sidebarToggle, keywords: "sidebar") {
            layout.setSidebarVisible(!layout.activeLayout.sidebarVisible)
        })
        for module in registry.activeModules {
            let id = module.id
            commands.append(PaletteCommand(
                id: "go.\(id)",
                title: "\(LayoutCopy.goToPrefix) \(module.titleHebrew)",
                keywords: id
            ) { [controller] in
                controller.selectedModuleID = id
                layout.select(module: id)
            })
        }
        // IDE actions run inside the workspace pane: bring it to the front and let it pick the action up.
        for action in WorkspacePaletteAction.allCases {
            commands.append(PaletteCommand(
                id: "workspace.\(action.rawValue)",
                title: action.titleHebrew,
                keywords: "workspace \(action.rawValue)"
            ) { [controller] in
                controller.selectedModuleID = "workspace"
                layout.select(module: "workspace")
                WorkspacePaletteRelay.shared.request(action)
            })
        }
        return commands
    }

    /// Translates keyboard-only digit shortcuts (`1`..`9`) into registered module navigation.
    public func handleModuleShortcutDigit(_ digit: Character) async throws {
        if let targetID = registry.moduleID(forShortcutDigit: digit) {
            try await controller.perform(.selectModule(targetID))
            layout.select(module: targetID)
        }
    }

    public var projectCommandUnavailableReason: String? {
        if !controller.isConnected { return HebrewCatalog.UI.disconnected }
        if controller.isBusy { return HebrewCatalog.UI.waitForCommand }
        if controller.state.activeProject == nil { return HebrewCatalog.UI.noProjectSelected }
        return nil
    }

    public var newConversationUnavailableReason: String? {
        if let reason = projectCommandUnavailableReason { return reason }
        if controller.state.stoppedRun != nil { return HebrewCatalog.UI.runMustResume }
        if controller.state.activeConversation?.projectId == controller.state.activeProject?.id {
            return HebrewCatalog.UI.conversationAlreadyOpen
        }
        return nil
    }

    public var approvePlanUnavailableReason: String? {
        if let reason = projectCommandUnavailableReason { return reason }
        if controller.state.stoppedRun != nil { return HebrewCatalog.UI.runMustResume }
        if controller.state.latestProposal?.state != .proposed { return HebrewCatalog.UI.noPlanPendingApproval }
        return nil
    }

    public var runCommandTitle: String {
        controller.state.stoppedRun == nil ? HebrewCatalog.UI.startRun : HebrewCatalog.UI.resume
    }

    public var runCommandUnavailableReason: String? {
        if let reason = projectCommandUnavailableReason { return reason }
        if controller.state.stoppedRun != nil { return nil }
        guard controller.state.latestProposal?.state == .approved else {
            return HebrewCatalog.UI.runNeedsApproval
        }
        if let run = controller.state.planRun, !run.isImplicit {
            if run.state == .running { return HebrewCatalog.UI.runAlreadyRunning }
            if run.state == .done { return HebrewCatalog.UI.runAlreadyDone }
        }
        return nil
    }

    public func performNewConversationCommand() async throws {
        guard newConversationUnavailableReason == nil else { return }
        controller.selectedModuleID = "chat"
        try await controller.perform(.createConversation)
        try await controller.perform(.focusComposer)
    }

    public func performRunCommand() async throws {
        guard runCommandUnavailableReason == nil else { return }
        controller.selectedModuleID = "chat"
        if controller.state.stoppedRun != nil {
            try await controller.resume()
        } else {
            try await controller.perform(.startRun)
        }
    }
}

/// Native RTL SwiftUI shell (`NavigationSplitView` mirrors automatically in `.rightToLeft`).
@MainActor
public struct MainShellView: View {
    @ObservedObject public var runtime: KnoblerMacRuntime
    @ObservedObject private var controller: ManagerController
    @ObservedObject private var registry: FeatureModuleRegistry
    @ObservedObject private var layout: LayoutModel

    public init(runtime: KnoblerMacRuntime) {
        self.runtime = runtime
        self.layout = runtime.layout
        self.controller = runtime.controller
        self.registry = runtime.registry
    }

    private var columnVisibility: Binding<NavigationSplitViewVisibility> {
        Binding(
            get: { layout.activeLayout.sidebarVisible ? .all : .detailOnly },
            set: { layout.setSidebarVisible($0 != .detailOnly) }
        )
    }

    public var body: some View {
        NavigationSplitView(columnVisibility: columnVisibility) {
            sidebar
        } detail: {
            VStack(spacing: 0) {
                if let notice = layout.noticeHebrew {
                    Text(notice)
                        .font(.callout)
                        .padding(8)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.yellow.opacity(0.2))
                }
                detailPane
            }
            // The chat pane's wrapping, fixed-height native cards (plan, Asks, banner) are measured at
            // degenerate widths when SwiftUI asks for the minimum size, which made the whole split view
            // ~1900 pt tall inside a screen-clamped window. The pane declares no minimum of its own, so
            // the window (KnoblerApp's minHeight) decides, and the toolbar safe area still applies.
            .frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)
        }
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                Button(HebrewCatalog.UI.proposePlan) {
                    Task { try? await controller.perform(.proposePlan) }
                }
                .disabled(runtime.projectCommandUnavailableReason != nil)
                .help(runtime.projectCommandUnavailableReason ?? HebrewCatalog.UI.proposePlan)

                Button(HebrewCatalog.UI.approve) {
                    Task { try? await controller.perform(.approvePlan) }
                }
                .disabled(runtime.approvePlanUnavailableReason != nil)
                .help(runtime.approvePlanUnavailableReason ?? HebrewCatalog.UI.approve)

                Button(runtime.runCommandTitle) {
                    Task { try? await runtime.performRunCommand() }
                }
                .disabled(runtime.runCommandUnavailableReason != nil)
                .help(runtime.runCommandUnavailableReason ?? runtime.runCommandTitle)

                Button(role: .destructive) {
                    Task { try? await controller.perform(.emergencyStop) }
                } label: {
                    Label(HebrewCatalog.UI.stopFirstUse, systemImage: "stop.circle.fill")
                }
                .tint(.red)
                .disabled(!controller.isConnected)
            }
        }
        .sheet(isPresented: $controller.isProjectPickerPresented) {
            ProjectPickerSheet(
                projects: controller.daemonProjects,
                selectedProjectId: controller.state.selectedProjectId,
                onOpen: { project in
                    Task { await runtime.openListedProject(project) }
                },
                onChooseFolder: {
                    Task { await runtime.chooseProjectFolder() }
                },
                errorCopy: runtime.projectPickerError,
                onCancel: {
                    runtime.projectPickerError = nil
                    controller.isProjectPickerPresented = false
                }
            )
            .environment(\.layoutDirection, .rightToLeft)
            .environment(\.locale, Locale(identifier: "he"))
        }
        .sheet(isPresented: $layout.palettePresented) {
            CommandPaletteSheet(commands: runtime.paletteCommands()) {
                layout.palettePresented = false
            }
        }
        .onChange(of: controller.selectedModuleID) { _, id in layout.select(module: id) }
        .onChange(of: layout.selectedModule) { _, id in
            if controller.selectedModuleID != id { controller.selectedModuleID = id }
        }
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
        .task {
            await runtime.connectIfConfigured()
        }
    }

    private var sidebar: some View {
        List(selection: $controller.selectedModuleID) {
            Section(HebrewCatalog.UI.projects) {
                if let active = controller.state.activeProject {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(active.name).font(.headline)
                        if !active.root.isEmpty {
                            Text(active.root)
                                .font(.caption.monospaced())
                                .foregroundStyle(.secondary)
                                .environment(\.layoutDirection, .leftToRight)
                        }
                    }
                } else {
                    Text(HebrewCatalog.UI.noProjectSelected)
                        .foregroundStyle(.secondary)
                }

                Button {
                    runtime.projectPickerError = nil
                    Task { try? await controller.perform(.openProjectPicker) }
                } label: {
                    Label(HebrewCatalog.UI.selectProject, systemImage: "folder.badge.plus")
                }

                Button {
                    Task { try? await runtime.performNewConversationCommand() }
                } label: {
                    Label(HebrewCatalog.UI.newConversation, systemImage: "plus.bubble")
                }
                .disabled(runtime.newConversationUnavailableReason != nil)
                .help(runtime.newConversationUnavailableReason ?? HebrewCatalog.UI.newConversation)
            }

            Section(HebrewCatalog.UI.modulesSection) {
                ForEach(registry.sidebarModules.filter { layout.isModuleVisible($0.id) }, id: \.id) { module in
                    HStack(spacing: 8) {
                        Label(module.titleHebrew, systemImage: module.systemImage)
                        Spacer(minLength: 4)
                        if case .planned(let taskID) = module.availability {
                            Text(taskID)
                                .font(.caption2.monospaced())
                                .foregroundStyle(.secondary)
                                .environment(\.layoutDirection, .leftToRight)
                        }
                    }
                    .tag(module.id)
                }
            }

            Section(HebrewCatalog.UI.statusSection) {
                HStack(spacing: 8) {
                    Circle()
                        .fill(controller.isConnected ? Color.green : Color.secondary)
                        .frame(width: 8, height: 8)
                    Text(controller.isConnected ? HebrewCatalog.UI.connected : HebrewCatalog.UI.disconnected)
                        .font(.subheadline)
                }
                if !controller.isConnected {
                    Button(HebrewCatalog.UI.reconnect) {
                        Task { await runtime.connectIfConfigured() }
                    }
                }
            }
        }
        .navigationTitle(HebrewCatalog.UI.appTitle)
        .frame(minWidth: 230)
    }

    @ViewBuilder
    private var detailPane: some View {
        let context = FeatureModuleContext(
            controller: controller,
            surfaceBundleURL: runtime.surfaceBundleURL,
            surfaceBridge: runtime.surfaceBridge,
            surfaceConfiguration: runtime.surfaceConfiguration,
            selectModule: { moduleID in
                controller.selectedModuleID = moduleID
            },
            layout: layout
        )
        if let activeModule = registry.module(for: controller.selectedModuleID) {
            activeModule.makeView(context: context)
        } else {
            Text(HebrewCatalog.UI.noProjectSelected)
                .foregroundStyle(.secondary)
        }
    }
}

/// Picks a project the daemon lists, or a folder. There is no free-text identifier: an id typed
/// by hand cannot name a project the daemon knows.
@MainActor
public struct ProjectPickerSheet: View {
    public let projects: [ProjectRecord]
    public let selectedProjectId: ProjectId?
    public let onOpen: (ProjectRecord) -> Void
    public let onChooseFolder: () -> Void
    public let errorCopy: HebrewErrorCopy?
    public let onCancel: () -> Void

    public init(
        projects: [ProjectRecord],
        selectedProjectId: ProjectId?,
        onOpen: @escaping (ProjectRecord) -> Void,
        onChooseFolder: @escaping () -> Void,
        errorCopy: HebrewErrorCopy? = nil,
        onCancel: @escaping () -> Void
    ) {
        self.projects = projects
        self.selectedProjectId = selectedProjectId
        self.onOpen = onOpen
        self.onChooseFolder = onChooseFolder
        self.errorCopy = errorCopy
        self.onCancel = onCancel
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(HebrewCatalog.UI.selectProject)
                .font(.title3.bold())

            Button(action: onChooseFolder) {
                Label(HebrewCatalog.UI.chooseProjectFolder, systemImage: "folder")
            }
            .buttonStyle(.borderedProminent)
            .keyboardShortcut(.defaultAction)
            .accessibilityHint(HebrewCatalog.UI.chooseProjectFolderMessage)

            if let errorCopy {
                VStack(alignment: .leading, spacing: 4) {
                    Text(errorCopy.happened).font(.headline)
                    Text(errorCopy.preserved).font(.subheadline)
                    Text(errorCopy.next).font(.subheadline).foregroundStyle(.secondary)
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.red.opacity(0.12))
                .clipShape(RoundedRectangle(cornerRadius: 8))
                .accessibilityElement(children: .combine)
            }

            Text(HebrewCatalog.UI.projectsFromDaemon)
                .font(.headline)
            if projects.isEmpty {
                Text(HebrewCatalog.UI.noProjectsYet)
                    .foregroundStyle(.secondary)
            } else {
                List(projects) { project in
                    Button {
                        onOpen(project)
                    } label: {
                        HStack {
                            Text(project.name)
                                .fontWeight(project.id == selectedProjectId ? .bold : .regular)
                            Spacer()
                            Text(project.root)
                                .font(.caption.monospaced())
                                .foregroundStyle(.secondary)
                                .environment(\.layoutDirection, .leftToRight)
                                .lineLimit(1)
                                .truncationMode(.head)
                        }
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(project.name)
                }
                .frame(minHeight: 120)
            }

            HStack {
                Spacer()
                Button(HebrewCatalog.UI.dismissError, action: onCancel)
                    .keyboardShortcut(.cancelAction)
            }
        }
        .padding(20)
        .frame(minWidth: 420)
    }
}
