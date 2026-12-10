import Foundation
import SwiftUI

/// Owns the active layout and the restorable session. Every mutation is written through to disk so a
/// quit at any moment (even a crash) reopens to the last recorded state.
@MainActor
public final class LayoutModel: ObservableObject {
    @Published public private(set) var state: RestorableState
    @Published public private(set) var noticeHebrew: String?
    @Published public var palettePresented = false

    private let store: LayoutStateStore
    private var scrollWriteTask: Task<Void, Never>?

    public init(store: LayoutStateStore = LayoutStateStore(fileURL: LayoutStateStore.defaultURL())) {
        self.store = store
        switch store.load() {
        case .fresh: state = RestorableState()
        case .loaded(let loaded): state = loaded
        case .recoveredFromCorruption:
            state = RestorableState()
            noticeHebrew = LayoutCopy.corruptState
        }
    }

    // MARK: Layouts

    public var activeLayout: LayoutDefinition { state.active }
    public var selectedModule: String { state.selectedModule }

    /// Modules to offer in the sidebar, preserving registry order.
    public func isModuleVisible(_ id: String) -> Bool {
        guard let allowed = state.active.visibleModules else { return true }
        return allowed.contains(id) || id == state.selectedModule
    }

    public func apply(preset: LayoutPreset) { apply(.builtIn(preset)) }

    public func apply(_ layout: LayoutDefinition) {
        state.active = layout
        state.selectedModule = layout.frontModule
        persist()
    }

    @discardableResult
    public func saveCurrentLayout(named rawName: String) -> LayoutDefinition {
        let trimmed = rawName.trimmingCharacters(in: .whitespacesAndNewlines)
        var layout = state.active
        layout.name = trimmed.isEmpty ? LayoutCopy.savedLayoutDefaultName : trimmed
        layout.preset = nil
        layout.frontModule = state.selectedModule
        if let index = state.saved.firstIndex(where: { $0.name == layout.name }) {
            state.saved[index] = layout
        } else {
            state.saved.append(layout)
        }
        state.active = layout
        persist()
        return layout
    }

    public func deleteSavedLayout(named name: String) {
        state.saved.removeAll { $0.name == name }
        persist()
    }

    public func setSidebarVisible(_ visible: Bool) {
        guard state.active.sidebarVisible != visible else { return }
        state.active.sidebarVisible = visible
        persist()
    }

    public func select(module id: String) {
        guard state.selectedModule != id else { return }
        state.selectedModule = id
        persist()
    }

    // MARK: Session (panes, files, terminals, scroll)

    public func session(_ project: String) -> ProjectSession { state.projects[project] ?? ProjectSession() }

    public func recordOpenFile(_ path: String, project: String) {
        var session = session(project)
        if !session.openFiles.contains(path) { session.openFiles.append(path) }
        session.activeFile = path
        state.projects[project] = session
        persist()
    }

    public func recordClosedFile(_ path: String, project: String) {
        var session = session(project)
        session.openFiles.removeAll { $0 == path }
        session.scroll[ScrollKey.file(path)] = nil
        if session.activeFile == path { session.activeFile = session.openFiles.last }
        state.projects[project] = session
        persist()
    }

    public func recordWorkspaceRoot(_ root: String, project: String) {
        var session = session(project)
        guard session.workspaceRoot != root else { return }
        session.workspaceRoot = root
        state.projects[project] = session
        persist()
    }

    public func recordActiveTerminal(_ id: String?, project: String) {
        var session = session(project)
        session.activeTerminal = id
        state.projects[project] = session
        persist()
    }

    /// Scroll events arrive at frame rate; the in-memory value updates at once, the disk write is coalesced.
    public func recordScroll(_ key: String, position: Double, project: String) {
        guard position.isFinite else { return }
        var session = session(project)
        let clamped = min(max(position, 0), 1_000_000_000)
        guard session.scroll[key] != clamped else { return }
        session.scroll[key] = clamped
        state.projects[project] = session
        scrollWriteTask?.cancel()
        scrollWriteTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 300_000_000)
            guard !Task.isCancelled else { return }
            self?.persist()
        }
    }

    public func scrollPosition(_ key: String, project: String) -> Double? { session(project).scroll[key] }

    /// Writes immediately. Called on quit so a pending coalesced scroll write is not lost.
    public func flush() {
        scrollWriteTask?.cancel()
        persist()
    }

    private func persist() {
        do { try store.save(state) } catch { /* disk full or read-only: the app keeps working in memory */ }
    }
}

/// Hands a palette action chosen outside the workspace pane to the pane once it is on screen.
@MainActor
final class WorkspacePaletteRelay: ObservableObject {
    static let shared = WorkspacePaletteRelay()
    @Published private(set) var pending: WorkspacePaletteAction?

    func request(_ action: WorkspacePaletteAction) { pending = action }

    func take() -> WorkspacePaletteAction? {
        defer { pending = nil }
        return pending
    }
}
