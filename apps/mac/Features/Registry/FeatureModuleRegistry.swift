import SwiftUI
import KnoblerKit

public enum FeaturePlacement: String, Equatable, Sendable {
    case primarySidebar
    case inspector
    case menuBar
}

public enum FeatureAvailability: Equatable, Sendable {
    case active
    case planned(taskID: String)

    public var isActive: Bool {
        if case .active = self { return true }
        return false
    }
}

@MainActor
public struct FeatureModuleContext {
    public let controller: ManagerController
    public let surfaceBundleURL: URL?
    public let surfaceBridge: (any SurfaceHostBridge)?
    public let surfaceConfiguration: SurfaceHostConfiguration
    public let selectModule: (String) -> Void
    /// Saved layouts and restorable pane state (T57). `nil` in tests that do not need restoration.
    public let layout: LayoutModel?

    public init(
        controller: ManagerController,
        surfaceBundleURL: URL? = nil,
        surfaceBridge: (any SurfaceHostBridge)? = nil,
        surfaceConfiguration: SurfaceHostConfiguration = SurfaceHostConfiguration(),
        selectModule: @escaping (String) -> Void,
        layout: LayoutModel? = nil
    ) {
        self.controller = controller
        self.surfaceBundleURL = surfaceBundleURL
        self.surfaceBridge = surfaceBridge
        self.surfaceConfiguration = surfaceConfiguration
        self.selectModule = selectModule
        self.layout = layout
    }
}

/// Extension point for every Mac feature module (A8: future tasks add files under `Features/<Name>/`
/// and register into `FeatureModuleRegistry` without editing shared manifests or switch statements).
public protocol KnoblerFeatureModule: Sendable {
    var id: String { get }
    var titleHebrew: String { get }
    var subtitleHebrew: String { get }
    var systemImage: String { get }
    var shortcutDigit: Character? { get }
    var placement: FeaturePlacement { get }
    var usesSurfaceKit: Bool { get }
    var availability: FeatureAvailability { get }

    @MainActor
    func makeView(context: FeatureModuleContext) -> AnyView
}

public struct PlannedFeatureModule: KnoblerFeatureModule {
    public let id: String
    public let titleHebrew: String
    public let subtitleHebrew: String
    public let systemImage: String
    public let shortcutDigit: Character?
    public let placement: FeaturePlacement
    public let usesSurfaceKit: Bool
    public let availability: FeatureAvailability

    public init(
        id: String,
        titleHebrew: String,
        subtitleHebrew: String,
        systemImage: String,
        shortcutDigit: Character? = nil,
        placement: FeaturePlacement = .primarySidebar,
        usesSurfaceKit: Bool = false,
        taskID: String
    ) {
        self.id = id
        self.titleHebrew = titleHebrew
        self.subtitleHebrew = subtitleHebrew
        self.systemImage = systemImage
        self.shortcutDigit = shortcutDigit
        self.placement = placement
        self.usesSurfaceKit = usesSurfaceKit
        self.availability = .planned(taskID: taskID)
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(
            VStack(alignment: .leading, spacing: 12) {
                Label(titleHebrew, systemImage: systemImage)
                    .font(.title2.bold())
                Text(subtitleHebrew)
                    .foregroundStyle(.secondary)
                if case .planned(let taskID) = availability {
                    HStack(spacing: 6) {
                        Text(HebrewCatalog.UI.moduleUnavailablePrefix)
                        Text(taskID)
                            .environment(\.layoutDirection, .leftToRight)
                            .font(.body.monospaced())
                    }
                    .foregroundStyle(.secondary)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .padding(24)
        )
    }
}

@MainActor
public final class FeatureModuleRegistry: ObservableObject {
    @Published public private(set) var modules: [any KnoblerFeatureModule] = []

    public init(modules: [any KnoblerFeatureModule] = []) {
        self.modules = modules
    }

    /// Registers a module, replacing any existing placeholder with the same `id` in place.
    public func register(_ module: any KnoblerFeatureModule) {
        if let index = modules.firstIndex(where: { $0.id == module.id }) {
            modules[index] = module
        } else {
            modules.append(module)
        }
    }

    public func module(for id: String) -> (any KnoblerFeatureModule)? {
        modules.first { $0.id == id }
    }

    public func moduleID(forShortcutDigit digit: Character) -> String? {
        modules.first { $0.shortcutDigit == digit }?.id
    }

    public var sidebarModules: [any KnoblerFeatureModule] {
        modules.filter { $0.placement == .primarySidebar }
    }

    public var activeModules: [any KnoblerFeatureModule] {
        modules.filter { $0.availability.isActive }
    }

    public static func defaultRegistry() -> FeatureModuleRegistry {
        let registry = FeatureModuleRegistry()
        // Active Phase 2 modules shipped by T17
        registry.register(ChatFeatureModule())
        registry.register(DiffFeatureModule())
        registry.register(HistoryFeatureModule())

        // Phase 4 modules landed before Xcode (T53 terminal, T54 workspace, T55 preview, T56 activity, T37 notify).
        registry.register(TerminalFeatureModule())
        WorkspaceFeatureModule.install(into: registry)
        registry.register(PreviewFeatureModule())
        registry.register(ControllerAttachedActivityModule())
        NotifyFeatureModule.install(into: registry)

        // Planned Mac feature module slots still waiting for their tasks (replaced dynamically as tasks land)
        registry.register(PlannedFeatureModule(
            id: "academy",
            titleHebrew: HebrewCatalog.UI.academy,
            subtitleHebrew: "אקדמיית למידה והתנסות מודרכת.",
            systemImage: "graduationcap",
            usesSurfaceKit: true,
            taskID: "T84"
        ))
        registry.register(PlannedFeatureModule(
            id: "voice",
            titleHebrew: HebrewCatalog.UI.voice,
            subtitleHebrew: "הכתבה קולית בעברית עם מונחים באנגלית.",
            systemImage: "mic",
            usesSurfaceKit: false,
            taskID: "T72"
        ))
        registry.register(PlannedFeatureModule(
            id: "specs",
            titleHebrew: HebrewCatalog.UI.specs,
            subtitleHebrew: "מפרטים, כללי מדיניות והחלטות מערכת.",
            systemImage: "doc.plaintext",
            usesSurfaceKit: true,
            taskID: "T54"
        ))
        return registry
    }
}
