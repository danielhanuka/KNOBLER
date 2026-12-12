import Foundation
import KnoblerKit
import Testing
@testable import KnoblerMac

@MainActor
struct WorkspaceProjectRootTests {
    @Test("Workspace lists the selected project's root on first open through the daemon")
    func workspaceOpensProjectRoot() async throws {
        let daemon = try MacTestDaemon()
        let project = URL(fileURLWithPath: daemon.project, isDirectory: true)
        let readme = Data("# שלום\r\n".utf8)
        try readme.write(to: project.appendingPathComponent("README.md"))
        try FileManager.default.createDirectory(
            at: project.appendingPathComponent("src"), withIntermediateDirectories: false
        )

        let layout = LayoutModel(store: LayoutStateStore(fileURL: daemon.root.appendingPathComponent("layout.json")))
        let workspace = WorkspaceFeatureViewModel(projectId: "p1", layout: layout)
        await workspace.restoreSession(endpoint: .unixSocket(path: daemon.socket), projectRoot: project.path)?.value

        #expect(workspace.model.statusHebrew == nil)
        #expect(workspace.model.root?.resolvingSymlinksInPath() == project.resolvingSymlinksInPath())
        #expect(layout.session("p1").workspaceRoot == workspace.model.root?.path)
        #expect(workspace.model.relativeDirectory.isEmpty)
        #expect(Set(workspace.model.entries.map(\.name)) == ["README.md", "src"])
        #expect(workspace.model.entries.first(where: { $0.name == "src" })?.isDirectory == true)
        try workspace.model.openFile("README.md")
        #expect(workspace.model.editorBytes == readme)
        await workspace.model.daemon.disconnect()
    }
}
