import Foundation

/// Built-in presets (MAC-07). Beginner keeps the chat-first surface small; professional shows the IDE panes.
public enum LayoutPreset: String, Codable, CaseIterable, Sendable {
    case beginner
    case professional

    var titleHebrew: String {
        switch self {
        case .beginner: return LayoutCopy.beginnerPreset
        case .professional: return LayoutCopy.professionalPreset
        }
    }
}

/// One arrangement of the shell: which module panes are offered and which is in front.
public struct LayoutDefinition: Codable, Equatable, Sendable {
    public var name: String
    public var preset: LayoutPreset?
    public var sidebarVisible: Bool
    /// Module ids shown in the sidebar, in order. `nil` means every module.
    public var visibleModules: [String]?
    public var frontModule: String

    public init(name: String, preset: LayoutPreset? = nil, sidebarVisible: Bool = true,
                visibleModules: [String]? = nil, frontModule: String) {
        self.name = name
        self.preset = preset
        self.sidebarVisible = sidebarVisible
        self.visibleModules = visibleModules
        self.frontModule = frontModule
    }

    public static func builtIn(_ preset: LayoutPreset) -> LayoutDefinition {
        switch preset {
        case .beginner:
            return LayoutDefinition(
                name: preset.titleHebrew, preset: preset, sidebarVisible: true,
                visibleModules: ["chat", "diff", "history", "preview", "notify", "academy"],
                frontModule: "chat")
        case .professional:
            return LayoutDefinition(
                name: preset.titleHebrew, preset: preset, sidebarVisible: true,
                visibleModules: nil, frontModule: "workspace")
        }
    }
}

/// Per-project restorable workspace state.
public struct ProjectSession: Codable, Equatable, Sendable {
    public var openFiles: [String] = []
    public var activeFile: String?
    public var activeTerminal: String?
    public var workspaceRoot: String?
    /// Scroll offsets keyed by `scrollKey(...)`. Terminals store an absolute scrollback row, files a line.
    public var scroll: [String: Double] = [:]

    public init() {}
}

/// Everything written to disk. Versioned so a later task can migrate it.
public struct RestorableState: Codable, Equatable, Sendable {
    public static let currentVersion = 1
    public var version = RestorableState.currentVersion
    public var active: LayoutDefinition
    public var saved: [LayoutDefinition] = []
    public var selectedModule: String
    public var projects: [String: ProjectSession] = [:]

    public init(active: LayoutDefinition = .builtIn(.beginner)) {
        self.active = active
        self.selectedModule = active.frontModule
    }
}

public enum ScrollKey {
    public static func file(_ path: String) -> String { "file:\(path)" }
    public static func terminal(_ id: String) -> String { "terminal:\(id)" }
}

/// Atomic JSON persistence. A corrupt file is moved aside, never deleted.
public struct LayoutStateStore: Sendable {
    public let fileURL: URL

    public init(fileURL: URL) { self.fileURL = fileURL }

    public static func defaultURL() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSTemporaryDirectory())
        return base.appendingPathComponent("Knobler", isDirectory: true).appendingPathComponent("layout-state.json")
    }

    public enum LoadResult: Equatable {
        case fresh
        case loaded(RestorableState)
        case recoveredFromCorruption(movedTo: URL)
    }

    public func load() -> LoadResult {
        guard let data = try? Data(contentsOf: fileURL) else { return .fresh }
        if let state = try? JSONDecoder().decode(RestorableState.self, from: data) {
            return .loaded(state)
        }
        let aside = fileURL.deletingLastPathComponent()
            .appendingPathComponent("layout-state.corrupt-\(Int(Date().timeIntervalSince1970))-\(UUID().uuidString.prefix(8)).json")
        try? FileManager.default.moveItem(at: fileURL, to: aside)
        return .recoveredFromCorruption(movedTo: aside)
    }

    public func save(_ state: RestorableState) throws {
        try FileManager.default.createDirectory(
            at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .prettyPrinted]
        // Sibling temp file + rename: atomic on one volume, and it needs no write outside this folder.
        let temp = fileURL.appendingPathExtension("tmp-\(UUID().uuidString)")
        try encoder.encode(state).write(to: temp)
        if FileManager.default.fileExists(atPath: fileURL.path) {
            _ = try FileManager.default.replaceItemAt(fileURL, withItemAt: temp)
        } else {
            try FileManager.default.moveItem(at: temp, to: fileURL)
        }
    }
}
