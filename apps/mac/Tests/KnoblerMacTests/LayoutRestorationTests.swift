import Foundation
import Testing
import KnoblerKit
@testable import KnoblerMac

@MainActor
private func tempStore() -> LayoutStateStore {
    let dir = URL(fileURLWithPath: ProcessInfo.processInfo.environment["TMPDIR"] ?? NSTemporaryDirectory()).appendingPathComponent("layout-\(UUID().uuidString)")
    return LayoutStateStore(fileURL: dir.appendingPathComponent("layout-state.json"))
}

@Suite("MAC-07 saved layouts and restoration")
@MainActor
struct LayoutRestorationTests {
    @Test("preset switch changes the offered panes and the front pane")
    func presetSwitch() {
        let model = LayoutModel(store: tempStore())
        #expect(model.activeLayout.preset == .beginner)
        #expect(!model.isModuleVisible("terminal"))
        model.apply(preset: .professional)
        #expect(model.activeLayout.preset == .professional)
        #expect(model.isModuleVisible("terminal"))
        #expect(model.selectedModule == "workspace")
        model.apply(preset: .beginner)
        #expect(model.selectedModule == "chat")
        #expect(!model.isModuleVisible("terminal"))
    }

    @Test("quit and reopen restores layout, panes, files, terminal and scroll positions")
    func quitAndReopen() {
        let store = tempStore()
        let first = LayoutModel(store: store)
        first.apply(preset: .professional)
        first.select(module: "terminal")
        first.recordWorkspaceRoot("/tmp/demo", project: "p1")
        first.recordOpenFile("src/a.rs", project: "p1")
        first.recordOpenFile("src/b.rs", project: "p1")
        first.recordActiveTerminal("t-2", project: "p1")
        first.recordScroll(ScrollKey.terminal("t-2"), position: 0.37, project: "p1")
        first.recordScroll(ScrollKey.file("src/b.rs"), position: 120, project: "p1")
        first.setSidebarVisible(false)
        first.saveCurrentLayout(named: "בדיקה")
        first.flush()

        let second = LayoutModel(store: store)
        #expect(second.state == first.state)
        #expect(second.activeLayout.preset == nil)
        #expect(second.activeLayout.sidebarVisible == false)
        #expect(second.selectedModule == "terminal")
        let session = second.session("p1")
        #expect(session.workspaceRoot == "/tmp/demo")
        #expect(session.openFiles == ["src/a.rs", "src/b.rs"])
        #expect(session.activeFile == "src/b.rs")
        #expect(session.activeTerminal == "t-2")
        #expect(second.scrollPosition(ScrollKey.terminal("t-2"), project: "p1") == 0.37)
        #expect(second.scrollPosition(ScrollKey.file("src/b.rs"), project: "p1") == 120)
        #expect(second.state.saved.map(\.name) == ["בדיקה"])
    }

    @Test("a corrupt state file is moved aside and the app opens in the beginner layout")
    func corruptFile() throws {
        let store = tempStore()
        try FileManager.default.createDirectory(
            at: store.fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("{not json".utf8).write(to: store.fileURL)
        let model = LayoutModel(store: store)
        #expect(model.noticeHebrew == LayoutCopy.corruptState)
        #expect(model.activeLayout.preset == .beginner)
        let siblings = try FileManager.default.contentsOfDirectory(atPath: store.fileURL.deletingLastPathComponent().path)
        #expect(siblings.contains { $0.hasPrefix("layout-state.corrupt-") })
    }

    @Test("saving a layout under an existing name replaces it; delete removes it")
    func savedLayouts() {
        let model = LayoutModel(store: tempStore())
        model.select(module: "diff")
        model.saveCurrentLayout(named: "א")
        model.select(module: "history")
        model.saveCurrentLayout(named: "א")
        #expect(model.state.saved.count == 1)
        #expect(model.state.saved[0].frontModule == "history")
        model.deleteSavedLayout(named: "א")
        #expect(model.state.saved.isEmpty)
    }

    @Test("closing a file drops its scroll position")
    func closeFile() {
        let model = LayoutModel(store: tempStore())
        model.recordOpenFile("x.swift", project: "p")
        model.recordScroll(ScrollKey.file("x.swift"), position: 5, project: "p")
        model.recordClosedFile("x.swift", project: "p")
        #expect(model.session("p").openFiles.isEmpty)
        #expect(model.scrollPosition(ScrollKey.file("x.swift"), project: "p") == nil)
    }

    @Test("layout copy is Hebrew chrome without bidi controls")
    func copyAudit() {
        let bad = LayoutCopy.audited.filter { $0.isEmpty || HebrewBidi.containsBidiControlCharacters($0) }
        #expect(bad.isEmpty)
    }
}

@Suite("MAC-08 command palette")
@MainActor
struct CommandPaletteTests {
    private func commands(_ log: Box) -> [PaletteCommand] {
        [
            PaletteCommand(id: "find", title: "חיפוש בפרויקט", keywords: "find in project search") { log.ran.append("find") },
            PaletteCommand(id: "stage", title: "הכנסת מקטע לאינדקס", keywords: "stage hunk git") { log.ran.append("stage") },
            PaletteCommand(id: "def", title: "מעבר להגדרה", keywords: "go to definition") { log.ran.append("def") },
        ]
    }
    final class Box { var ran: [String] = [] }

    @Test("Hebrew prefix, English keyword and subsequence all match; unrelated does not")
    func matching() {
        let box = Box()
        let list = commands(box)
        #expect(PaletteMatcher.filter(list, query: "חיפ").map(\.id) == ["find"])
        #expect(PaletteMatcher.filter(list, query: "STAGE").map(\.id) == ["stage"])
        #expect(PaletteMatcher.filter(list, query: "gtd").isEmpty == false)
        #expect(PaletteMatcher.filter(list, query: "zzzz").isEmpty)
        #expect(PaletteMatcher.filter(list, query: "").count == 3)
    }

    @Test("executing runs the highlighted command")
    func execute() {
        let box = Box()
        let model = CommandPaletteModel(commands: commands(box))
        model.query = "definition"
        #expect(model.execute())
        #expect(box.ran == ["def"])
        model.query = "nothing-matches"
        #expect(!model.execute())
    }

    @Test("runtime palette offers presets, navigation and every IDE action")
    func runtimePalette() {
        let runtime = KnoblerMacRuntime(persistence: InMemorySessionPersistence(), layout: LayoutModel(store: tempStore()))
        let ids = Set(runtime.paletteCommands().map(\.id))
        #expect(ids.isSuperset(of: ["preset.beginner", "preset.professional", "layout.save", "go.workspace"]))
        for action in WorkspacePaletteAction.allCases { #expect(ids.contains("workspace.\(action.rawValue)")) }
        let professional = runtime.paletteCommands().first { $0.id == "preset.professional" }
        professional?.run()
        #expect(runtime.layout.activeLayout.preset == .professional)
        #expect(runtime.controller.selectedModuleID == runtime.layout.selectedModule)
        #expect(runtime.controller.selectedModuleID == LayoutDefinition.builtIn(.professional).frontModule)
    }

    @Test("palette: Hebrew niqqud query matches, repeated saves keep separate layouts, NaN scroll is ignored")
    func hardening() throws {
        let runtime = KnoblerMacRuntime(persistence: InMemorySessionPersistence(), layout: LayoutModel(store: tempStore()))
        let hits = PaletteMatcher.filter(runtime.paletteCommands(), query: "מַקְצוֹעָנִים").map(\.id)
        #expect(hits.contains("preset.professional"))
        runtime.paletteCommands().first { $0.id == "layout.save" }?.run()
        runtime.paletteCommands().first { $0.id == "layout.save" }?.run()
        #expect(runtime.layout.state.saved.count == 2)
        runtime.layout.recordScroll("k", position: .nan, project: "p")
        #expect(runtime.layout.scrollPosition("k", project: "p") == nil)
    }
}
