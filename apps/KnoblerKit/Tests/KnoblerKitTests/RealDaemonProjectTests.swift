import Foundation
import XCTest
@testable import KnoblerKit

/// T108: create / reopen-from-same-client / reopen-from-fresh-client against a real `knoblerd`
/// (sim provider). Each flow must end with the project active and its plan revision shown.
/// Needs a built daemon: `KNOBLERD_BIN=/path/to/knoblerd`, or `cargo build -p knoblerd`
/// (found at `<repo>/target/debug/knoblerd` or `$CARGO_TARGET_DIR/debug/knoblerd`).
@MainActor
final class RealDaemonProjectTests: XCTestCase {
    private let goal = "להוסיף בדיקות ולעדכן את התיעוד"
    private var daemon: Process?
    private var dir: URL!
    private var socket: String { dir.appendingPathComponent("d/daemon.sock").path }
    private var repo: URL { dir.appendingPathComponent("repo", isDirectory: true) }

    private func daemonBinary() -> String? {
        let env = ProcessInfo.processInfo.environment
        var candidates: [String] = []
        if let bin = env["KNOBLERD_BIN"] { candidates.append(bin) }
        if let target = env["CARGO_TARGET_DIR"] { candidates.append(target + "/debug/knoblerd") }
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<8 {
            url.deleteLastPathComponent()
            candidates.append(url.appendingPathComponent("target/debug/knoblerd").path)
        }
        return candidates.first { FileManager.default.isExecutableFile(atPath: $0) }
    }

    private func run(_ tool: String, _ args: [String], in cwd: URL) throws {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: tool)
        p.arguments = args
        p.currentDirectoryURL = cwd
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try p.run()
        p.waitUntilExit()
        XCTAssertEqual(p.terminationStatus, 0, "\(tool) \(args)")
    }

    override func setUp() async throws {
        guard let bin = daemonBinary() else {
            throw XCTSkip("knoblerd not built: set KNOBLERD_BIN or run `cargo build -p knoblerd`")
        }
        let tempBase = ProcessInfo.processInfo.environment["KNOBLER_TEST_TMP"] ?? NSTemporaryDirectory()
        let base = URL(fileURLWithPath: tempBase, isDirectory: true)
            .appendingPathComponent("t108-real-\(UUID().uuidString.prefix(8))", isDirectory: true)
        dir = base
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: dir.appendingPathComponent("plain"), withIntermediateDirectories: true)
        try "# פרויקט בדיקה\n".write(to: repo.appendingPathComponent("README.md"), atomically: false, encoding: .utf8)
        try run("/usr/bin/git", ["init", "-q"], in: repo)
        try run("/usr/bin/git", ["add", "."], in: repo)
        try run("/usr/bin/git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "-m", "init"], in: repo)

        let p = Process()
        p.executableURL = URL(fileURLWithPath: bin)
        p.arguments = ["--root", dir.appendingPathComponent("d").path, "--port", "0"]
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try p.run()
        daemon = p
        for _ in 0..<200 where !FileManager.default.fileExists(atPath: socket) {
            try await Task.sleep(nanoseconds: 50_000_000)
        }
        XCTAssertTrue(FileManager.default.fileExists(atPath: socket), "daemon socket never appeared")
    }

    override func tearDown() async throws {
        daemon?.terminate()
        daemon?.waitUntilExit()
        if let dir { try? FileManager.default.removeItem(at: dir) }
    }

    /// The path as the daemon reports it (`fs::canonicalize`). Foundation's
    /// `resolvingSymlinksInPath()` is not that: it drops the `/private` prefix, so it differs
    /// for anything under the default macOS temporary directory.
    private func canonicalPath(_ url: URL) throws -> String {
        let resolved = try XCTUnwrap(realpath(url.path, nil), "realpath \(url.path)")
        defer { free(resolved) }
        return String(cString: resolved)
    }

    private func assertActive(_ c: ManagerController, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertNotNil(c.state.activeProject, file: file, line: line)
        XCTAssertEqual(c.state.activeProject?.root, try? canonicalPath(repo), file: file, line: line)
    }

    private func newController(_ file: String) -> (ManagerController, JSONFileSessionPersistence) {
        let persistence = JSONFileSessionPersistence(fileURL: dir.appendingPathComponent(file))
        return (ManagerController(persistence: persistence), persistence)
    }

    private func waitForReplay(_ controller: ManagerController) async throws {
        // KCP subscription replay is asynchronous; wait for the committed projection rather than
        // assuming that the subscribe RPC response is a replay-completion marker.
        for _ in 0..<200 {
            if controller.state.latestProposal?.rev == 2
                && controller.state.activeConversation?.messages.count == 3 {
                return
            }
            try await Task.sleep(nanoseconds: 10_000_000)
        }
    }

    private func assertOwnerFlow(
        _ controller: ManagerController,
        digest: String,
        file: StaticString = #filePath,
        line: UInt = #line
    ) {
        XCTAssertEqual(controller.state.latestProposal?.rev, 2, "approved plan revision shown", file: file, line: line)
        XCTAssertEqual(controller.state.latestProposal?.state, .approved, file: file, line: line)
        XCTAssertEqual(controller.state.latestProposal?.digest, digest, file: file, line: line)
        let messages = controller.state.activeConversation?.messages ?? []
        // Three lines by design (T120 item 3): owner goal, manager plan, manager step-result line
        // added by `step.completed`. The plan approval runs its step, so the result line follows.
        XCTAssertEqual(messages.count, 3, file: file, line: line)
        XCTAssertEqual(messages.first?.text, goal, "owner Hebrew bytes and order", file: file, line: line)
        XCTAssertEqual(messages.first?.role, .owner, file: file, line: line)
        XCTAssertTrue(messages.count > 1 && messages[1].text.contains("להוסיף בדיקות"), "Hebrew manager plan", file: file, line: line)
        XCTAssertTrue(messages.last?.role == .manager && messages.last?.text.contains("הושלם בענף") == true, "manager step result line", file: file, line: line)
        let blocks = controller.currentChatSurfaceBlocks
        XCTAssertEqual(blocks.count, 3, file: file, line: line)
        XCTAssertTrue(blocks.first?.logical.contains(goal) == true, file: file, line: line)
        for block in blocks {
            XCTAssertFalse(HebrewBidi.containsBidiControlCharacters(block.logical), file: file, line: line)
            XCTAssertTrue(HebrewBidi.validateIsolationRanges(block.isolates, in: block.logical), file: file, line: line)
        }
        XCTAssertNil(controller.state.lastError, file: file, line: line)
    }

    /// Approval runs a real step under host confinement; an agent sandbox cannot apply it (T114).
    private func requireConfinement() throws {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/sandbox-exec")
        p.arguments = ["-p", "(version 1)(allow default)", "/usr/bin/true"]
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try? p.run()
        p.waitUntilExit()
        if p.terminationStatus != 0 {
            throw XCTSkip("unverified here: sandbox-exec cannot be applied, so plan.approve cannot run its step; rerun outside the agent sandbox")
        }
    }

    func testCreateThenReopenSameClientThenFreshClient() async throws {
        try requireConfinement()
        // 1. create
        let (first, persistence) = newController("a.json")
        try await first.connect(endpoint: .unixSocket(path: socket), projectId: repo.path)
        first.isProjectPickerPresented = true
        try await first.createOrOpenProject(at: repo)
        assertActive(first)
        XCTAssertFalse(first.isProjectPickerPresented)
        first.draftMessage = goal
        try await first.sendDraftMessage()
        XCTAssertEqual(first.state.latestProposal?.rev, 1, "plan revision shown after create")
        let digest = first.state.latestProposal?.digest ?? ""
        XCTAssertFalse(digest.isEmpty)
        try await first.approvePlan()
        assertActive(first)
        try await waitForReplay(first)
        assertOwnerFlow(first, digest: digest)

        // 2. reopen from the same client (same session, same persisted state)
        let seqsBefore = Set(first.state.history.map(\.seq))
        try await first.createOrOpenProject(at: repo)
        assertActive(first)
        assertOwnerFlow(first, digest: digest)
        let seqsAfter = first.state.history.map(\.seq)
        XCTAssertEqual(seqsAfter.count, Set(seqsAfter).count, "idempotent reopen must not duplicate an event seq")
        XCTAssertTrue(seqsBefore.isSubset(of: Set(seqsAfter)), "reopen must keep every event already shown")
        await first.disconnect()

        // 2b. relaunch with the persisted state
        let relaunched = ManagerController(persistence: persistence)
        try await relaunched.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        try await relaunched.createOrOpenProject(at: repo)
        assertActive(relaunched)
        assertOwnerFlow(relaunched, digest: digest)
        XCTAssertEqual(relaunched.state.expectedRevision(forEntity: "plan-1"), 2)
        await relaunched.disconnect()

        // 3. fresh client: no local state at all; everything must come from the daemon.
        let fresh = ManagerController(persistence: InMemorySessionPersistence())
        XCTAssertNil(fresh.state.activeProject)
        try await fresh.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        fresh.isProjectPickerPresented = true
        try await fresh.createOrOpenProject(at: repo)
        assertActive(fresh)
        try await waitForReplay(fresh)
        assertOwnerFlow(fresh, digest: digest)
        XCTAssertFalse(fresh.isProjectPickerPresented)
        XCTAssertEqual(fresh.state.projects.count, 1)
        XCTAssertEqual(fresh.state.expectedRevision(forEntity: "plan-1"), 2)
        await fresh.disconnect()
    }

    /// Every project's first plan is `plan-1` / `conversation:plan-1`, so switching projects must
    /// rebuild the projection from the daemon instead of folding one project over another.
    func testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat() async throws {
        try requireConfinement()
        let other = dir.appendingPathComponent("repo-b", isDirectory: true)
        try FileManager.default.createDirectory(at: other, withIntermediateDirectories: true)
        try "b\n".write(to: other.appendingPathComponent("README.md"), atomically: false, encoding: .utf8)
        try run("/usr/bin/git", ["init", "-q"], in: other)
        try run("/usr/bin/git", ["add", "."], in: other)
        try run("/usr/bin/git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "-m", "init"], in: other)
        let otherGoal = "לתקן את סקריפט ההתקנה"

        func assertShows(_ c: ManagerController, _ text: String, rev: Revision, line: UInt = #line) {
            // The approved project has goal + plan + step-result line; the unapproved one goal + plan.
            let expectedMessages = rev == 2 ? 3 : 2
            XCTAssertEqual(c.state.latestProposal?.rev, rev, "plan revision", line: line)
            let messages = c.state.activeConversation?.messages ?? []
            XCTAssertEqual(messages.count, expectedMessages, "only this project's chat", line: line)
            XCTAssertEqual(messages.first?.text, text, line: line)
            XCTAssertEqual(Set(c.state.history.map(\.project_id)), [c.state.activeProject?.id ?? ""], line: line)
            XCTAssertNil(c.state.lastError, line: line)
        }

        let (client, _) = newController("two.json")
        try await client.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        try await client.createOrOpenProject(at: repo)
        client.draftMessage = goal
        try await client.sendDraftMessage()
        try await client.approvePlan()
        try await waitForReplay(client)
        assertShows(client, goal, rev: 2)

        try await client.createOrOpenProject(at: other)
        XCTAssertNil(client.state.latestProposal, "a new project has no plan")
        XCTAssertNil(client.state.activeConversation)
        client.draftMessage = otherGoal
        try await client.sendDraftMessage()
        assertShows(client, otherGoal, rev: 1)

        try await client.createOrOpenProject(at: repo)
        try await waitForReplay(client)
        assertShows(client, goal, rev: 2)
        try await client.createOrOpenProject(at: other)
        assertShows(client, otherGoal, rev: 1)
        await client.disconnect()

        let fresh = ManagerController(persistence: InMemorySessionPersistence())
        try await fresh.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        try await fresh.createOrOpenProject(at: repo)
        try await waitForReplay(fresh)
        assertShows(fresh, goal, rev: 2)
        try await fresh.createOrOpenProject(at: other)
        assertShows(fresh, otherGoal, rev: 1)
        try await fresh.createOrOpenProject(at: repo)
        try await waitForReplay(fresh)
        assertShows(fresh, goal, rev: 2)
        XCTAssertEqual(fresh.state.projects.count, 2)
        await fresh.disconnect()
    }

    /// A symlink to a repository is the same project: the daemon's canonical root is shown.
    func testOpenThroughSymlinkShowsCanonicalRootAndSameProject() async throws {
        let link = dir.appendingPathComponent("link", isDirectory: false)
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: repo)

        let (client, _) = newController("link.json")
        try await client.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        try await client.createOrOpenProject(at: link)
        assertActive(client)
        let projectId = try XCTUnwrap(client.state.activeProject?.id)
        client.draftMessage = goal
        try await client.sendDraftMessage()
        XCTAssertEqual(client.state.latestProposal?.rev, 1)

        try await client.createOrOpenProject(at: repo)
        assertActive(client)
        XCTAssertEqual(client.state.activeProject?.id, projectId)
        XCTAssertEqual(client.state.latestProposal?.rev, 1)
        XCTAssertEqual(client.state.projects.count, 1)
        await client.disconnect()

        let fresh = ManagerController(persistence: InMemorySessionPersistence())
        try await fresh.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        try await fresh.createOrOpenProject(at: link)
        assertActive(fresh)
        XCTAssertEqual(fresh.state.activeProject?.id, projectId)
        XCTAssertEqual(fresh.state.latestProposal?.rev, 1, "plan revision shown")
        XCTAssertNil(fresh.state.lastError)
        await fresh.disconnect()
    }

    func testNonGitFolderIsRejectedWithHebrewError() async throws {
        let (c, _) = newController("b.json")
        try await c.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        c.isProjectPickerPresented = true
        do {
            try await c.createOrOpenProject(at: dir.appendingPathComponent("plain", isDirectory: true))
            XCTFail("daemon accepted a non-repository folder")
        } catch KCPClientError.rpcError(let response) {
            XCTAssertEqual(response.error.data.kind, .invalid)
        }
        XCTAssertEqual(c.state.lastError?.copy, HebrewCatalog.UI.notGitRepository)
        XCTAssertTrue(c.isProjectPickerPresented)
        await c.disconnect()
    }
}
