import Foundation
import XCTest
@testable import KnoblerKit

/// T115: the owner scenario against a real `knoblerd` (sim provider), driven through
/// `ManagerController` exactly as the Mac app drives it: list projects on launch, open a folder
/// or a listed project, pick a model, send from the composer, read the plan rows, approve, start,
/// watch step progress to done, relaunch and find everything restored.
/// Needs a built daemon: `KNOBLERD_BIN=/path/to/knoblerd` (or `cargo build -p knoblerd`).
/// Approval runs real steps under host confinement (`sandbox-exec`); where that cannot be applied
/// (an agent sandbox) the run half is skipped and reported as unverified, never passed.
@MainActor
final class RealDaemonOwnerScenarioTests: XCTestCase {
    private let goal = "להוסיף בדיקות ולעדכן את התיעוד"
    private var daemon: Process?
    private var dir: URL!
    private var socket: String { dir.appendingPathComponent("d/daemon.sock").path }
    private var repo: URL { dir.appendingPathComponent("repo", isDirectory: true) }
    private var endpoint: KCPEndpoint { .unixSocket(path: socket) }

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

    private func run(_ tool: String, _ args: [String], in cwd: URL) throws -> Int32 {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: tool)
        p.arguments = args
        p.currentDirectoryURL = cwd
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try p.run()
        p.waitUntilExit()
        return p.terminationStatus
    }

    private func makeRepo(_ url: URL) throws {
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        try "# פרויקט בדיקה\n".write(to: url.appendingPathComponent("README.md"), atomically: false, encoding: .utf8)
        XCTAssertEqual(try run("/usr/bin/git", ["init", "-q"], in: url), 0)
        XCTAssertEqual(try run("/usr/bin/git", ["add", "."], in: url), 0)
        XCTAssertEqual(try run("/usr/bin/git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid",
                                                "commit", "-q", "-m", "init"], in: url), 0)
    }

    /// Whether the host can apply `sandbox-exec`, which the daemon needs to run a step.
    private var canConfine: Bool {
        (try? run("/usr/bin/sandbox-exec", ["-p", "(version 1)(allow default)", "/usr/bin/true"], in: dir)) == 0
    }

    private func startDaemon() async throws {
        guard let bin = daemonBinary() else {
            throw XCTSkip("knoblerd not built: set KNOBLERD_BIN or run `cargo build -p knoblerd`")
        }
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

    override func setUp() async throws {
        let tempBase = ProcessInfo.processInfo.environment["KNOBLER_TEST_TMP"] ?? NSTemporaryDirectory()
        dir = URL(fileURLWithPath: tempBase, isDirectory: true)
            .appendingPathComponent("t115-\(UUID().uuidString.prefix(8))", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try makeRepo(repo)
        try await startDaemon()
    }

    override func tearDown() async throws {
        daemon?.terminate()
        daemon?.waitUntilExit()
        if let dir { try? FileManager.default.removeItem(at: dir) }
    }

    private func persistence(_ name: String = "state.json") -> JSONFileSessionPersistence {
        JSONFileSessionPersistence(fileURL: dir.appendingPathComponent(name))
    }

    private func waitUntil(_ what: String, timeout: Double = 15, _ condition: () -> Bool) async throws {
        let deadline = Date().addingTimeInterval(timeout)
        while !condition() {
            if Date() > deadline { XCTFail("timed out waiting for \(what)"); return }
            try await Task.sleep(nanoseconds: 20_000_000)
        }
    }

    // MARK: - Fresh client, open folder, new conversation, send, plan rows, picker

    func testFreshClientOpensFolderStartsConversationAndShowsPlanRows() async throws {
        let c = ManagerController(persistence: persistence())
        try await c.connect(endpoint: endpoint)
        XCTAssertNil(c.state.lastError, "a fresh connect shows no error")
        XCTAssertEqual(c.daemonProjects, [], "a fresh daemon lists no project")
        XCTAssertNil(c.state.activeProject)

        // The picker lists what the daemon offers, not a hard-coded `sim`.
        let raw = try KCPClient(endpoint: endpoint)
        try await raw.connect()
        let offer = try await raw.listModels()
        // An adapter that needs a model name is offered as `adapter:model` (installed models).
        XCTAssertEqual(c.availableSessionModels.map { $0.split(separator: ":").first.map(String.init) ?? $0 }
            .reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }, offer.models)
        XCTAssertTrue(c.availableSessionModels.contains("sim"))
        let options = try await raw.sendCommand(method: "local.adapter.options", projectId: "-", expectedRev: 0)
        for adapter in options.result["adapters"]?.arrayValue ?? [] {
            let id = try XCTUnwrap(adapter.objectValue?["id"]?.stringValue)
            XCTAssertTrue(c.availableSessionModels.contains { $0 == id || $0.hasPrefix(id + ":") }, "eligible adapter \(id) is offered")
        }
        await raw.disconnect()

        // Open by folder.
        try await c.createOrOpenProject(at: repo)
        let projectId = try XCTUnwrap(c.state.activeProject?.id)
        XCTAssertEqual(c.daemonProjects.map(\.id), [projectId], "the list follows the daemon")

        // First message creates the conversation (conversation.create) and sends it.
        c.draftMessage = goal
        try await c.sendDraftMessage()
        XCTAssertNil(c.state.lastError, "no policy error on the first message")
        XCTAssertEqual(c.state.activeConversation?.projectId, projectId)
        XCTAssertEqual(c.state.activeConversation?.messages.first?.text, goal)

        let proposal = try XCTUnwrap(c.state.latestProposal)
        XCTAssertEqual(proposal.state, .proposed)
        XCTAssertTrue(proposal.goal.contains("להוסיף בדיקות"), "goal row: \(proposal.goal)")
        XCTAssertFalse(proposal.executor.isEmpty, "executor row")
        XCTAssertFalse(proposal.networkText.isEmpty, "network row")
        XCTAssertFalse(proposal.budgetText.isEmpty, "budget row")
        XCTAssertFalse(proposal.paths.isEmpty, "write boundary row")
        XCTAssertFalse(proposal.steps.isEmpty, "step rows")
        let rows = PlanRows.rows(for: proposal)
        XCTAssertEqual(rows.map(\.label), [
            HebrewCatalog.UI.planGoal, HebrewCatalog.UI.planExecutor, HebrewCatalog.UI.planWriteBoundary,
            HebrewCatalog.UI.planNetwork, HebrewCatalog.UI.planBudget, HebrewCatalog.UI.planSteps,
        ])
        await c.disconnect()
    }

    func testPickerStoresChoiceInDaemonAndRejectsIneligibleAdapter() async throws {
        let c = ManagerController(persistence: persistence())
        try await c.connect(endpoint: endpoint)
        // `sim` is the default; an adapter the daemon does not offer is refused and not kept.
        do {
            try await c.chooseSessionModel("not-an-adapter")
            XCTFail("an adapter the daemon does not offer was accepted")
        } catch KCPClientError.rpcError {
            XCTAssertEqual(c.selectedSessionModel, "sim", "a refused choice does not stick")
        }
        // A restart-visible choice: any eligible non-sim adapter is stored and offered back.
        if let adapter = c.availableSessionModels.first(where: { $0 != "sim" && !$0.contains(":") }) {
            do { try await c.chooseSessionModel(adapter) } catch {
                XCTFail("choose \(adapter) among \(c.availableSessionModels): \(error) \(String(describing: c.state.lastError))")
            }
            let other = ManagerController(persistence: InMemorySessionPersistence())
            try await other.connect(endpoint: endpoint)
            XCTAssertEqual(other.selectedSessionModel, adapter, "the daemon stored the choice")
            await other.disconnect()
        }
        await c.disconnect()
    }

    /// Review D1: the picker never shows a model the daemon did not store.
    func testPickerNeverShowsSimWhileDaemonStoresAnotherChoice() async throws {
        let c = ManagerController(persistence: persistence())
        try await c.connect(endpoint: endpoint)
        guard let choice = c.availableSessionModels.first(where: { $0 != "sim" }) else {
            throw XCTSkip("no eligible non-sim adapter on this host")
        }
        try await c.chooseSessionModel(choice)
        XCTAssertFalse(c.availableSessionModels.contains("sim"), "sim cannot be re-selected in the daemon")
        try await c.chooseSessionModel("sim")
        XCTAssertEqual(c.selectedSessionModel, choice, "choosing sim is not accepted while another is stored")
        let other = ManagerController(persistence: InMemorySessionPersistence())
        try await other.connect(endpoint: endpoint)
        XCTAssertEqual(other.selectedSessionModel, choice)
        XCTAssertFalse(other.availableSessionModels.contains("sim"))
        await other.disconnect()
        await c.disconnect()
    }

    /// Review attempt 3, D1: a stale offer on client A must not accept `sim` after client B stored a choice.
    func testStaleClientCannotSelectSimAfterAnotherClientStoredChoice() async throws {
        let a = ManagerController(persistence: InMemorySessionPersistence())
        try await a.connect(endpoint: endpoint)
        guard let choice = a.availableSessionModels.first(where: { $0 != "sim" }), a.availableSessionModels.contains("sim") else {
            throw XCTSkip("needs an eligible non-sim adapter and nothing stored yet")
        }
        let b = ManagerController(persistence: InMemorySessionPersistence())
        try await b.connect(endpoint: endpoint)
        try await b.chooseSessionModel(choice)
        try await a.chooseSessionModel("sim")
        XCTAssertEqual(a.selectedSessionModel, choice, "client A shows the model the daemon stores")
        await a.disconnect()
        await b.disconnect()
    }

    // MARK: - Relaunch, listed projects, errors

    func testRelaunchRestoresProjectConversationAndPlanWithoutStaleError() async throws {
        let store = persistence()
        let first = ManagerController(persistence: store)
        try await first.connect(endpoint: endpoint)
        try await first.createOrOpenProject(at: repo)
        first.draftMessage = goal
        try await first.sendDraftMessage()
        let digest = first.state.latestProposal?.digest ?? ""
        let projectId = try XCTUnwrap(first.state.activeProject?.id)
        await first.disconnect()

        // The persisted file carries an old error; a relaunch must not show it.
        var stale = try XCTUnwrap(try store.load())
        stale.lastError = LocalizedKCPError(kind: .policyDenied)
        try store.save(stale)

        let relaunched = ManagerController(persistence: store)
        XCTAssertNil(relaunched.state.lastError, "a stale error is not restored")
        try await relaunched.connect(endpoint: endpoint)
        XCTAssertNil(relaunched.state.lastError)
        XCTAssertEqual(relaunched.daemonProjects.map(\.id), [projectId])
        XCTAssertEqual(relaunched.state.activeProject?.id, projectId)
        XCTAssertEqual(relaunched.state.activeConversation?.messages.first?.text, goal)
        XCTAssertEqual(relaunched.state.latestProposal?.digest, digest)
        await relaunched.disconnect()

        // A brand-new client (no local file) sees the same project in the daemon's list and opens it.
        let fresh = ManagerController(persistence: InMemorySessionPersistence())
        try await fresh.connect(endpoint: endpoint)
        XCTAssertNil(fresh.state.activeProject, "listing is not opening")
        let listed = try XCTUnwrap(fresh.daemonProjects.first)
        try await fresh.openListedProject(listed)
        XCTAssertEqual(fresh.state.activeProject?.id, projectId)
        XCTAssertEqual(fresh.state.activeConversation?.messages.first?.text, goal)
        XCTAssertEqual(fresh.state.latestProposal?.digest, digest)
        XCTAssertNil(fresh.state.lastError)
        await fresh.disconnect()
    }

    func testPersistedSelectionUnknownToDaemonIsDroppedWithoutAnError() async throws {
        let store = persistence()
        try store.save(KnoblerSessionState(selectedProjectId: "demo"))
        let c = ManagerController(persistence: store)
        try await c.connect(endpoint: endpoint)
        XCTAssertNil(c.state.lastError)
        XCTAssertNil(c.state.selectedProjectId)
        await c.disconnect()
    }

    func testStopAndResumeReplayAcrossClients() async throws {
        let store = persistence()
        let controller = ManagerController(persistence: store)
        try await controller.connect(endpoint: endpoint)
        try await controller.createOrOpenProject(at: repo)
        try await controller.startRun()
        try await controller.emergencyStop()
        XCTAssertEqual(controller.state.stoppedRun?.id, "run-1")
        XCTAssertEqual(controller.state.stoppedRun?.workPreserved, true)
        await controller.disconnect()

        let relaunched = ManagerController(persistence: store)
        try await relaunched.connect(endpoint: endpoint)
        XCTAssertEqual(relaunched.state.stoppedRun?.id, "run-1")
        try await relaunched.resume()
        XCTAssertNil(relaunched.state.stoppedRun)
        XCTAssertEqual(relaunched.state.activeRun?.state, .running)
        XCTAssertEqual(relaunched.state.history.last(where: { $0.kind == "run.resumed" })?.entity, "run-1")
        await relaunched.disconnect()
    }

    // MARK: - Approve, start, progress, done (needs host confinement)

    func testApproveStartProgressDoneAndRelaunchRestoresTheRun() async throws {
        guard canConfine else {
            throw XCTSkip("unverified here: sandbox-exec cannot be applied inside this sandbox; the lead reruns outside it")
        }
        let store = persistence()
        let c = ManagerController(persistence: store)
        try await c.connect(endpoint: endpoint)
        try await c.createOrOpenProject(at: repo)
        c.draftMessage = goal
        try await c.sendDraftMessage()
        let plan = try XCTUnwrap(c.state.latestProposal)
        try await c.emergencyStop()
        XCTAssertNotNil(c.state.stoppedRun)
        try await c.resume()
        XCTAssertNil(c.state.stoppedRun)
        try await c.approvePlan()
        XCTAssertEqual(c.state.latestProposal?.state, .approved)
        try await c.startRun()
        try await waitUntil("run done") { c.state.activeRun?.state == .done }
        let run = try XCTUnwrap(c.state.activeRun)
        XCTAssertEqual(Set(run.progress.filter { $0.state == .done }.map(\.id)), Set(plan.steps.map(\.id)))
        XCTAssertFalse(run.progress.contains { $0.commit == nil && $0.state == .done }, "each done step names its commit")
        XCTAssertEqual(c.state.planRun?.state, .done)
        let diff = try XCTUnwrap(c.state.latestDiff)
        XCTAssertEqual(diff.branch, "knobler/integration")
        XCTAssertFalse(diff.unifiedDiff.isEmpty)
        XCTAssertEqual(c.currentDiffSurfaceBlocks.first?.logical, diff.unifiedDiff)
        let commit = try XCTUnwrap(run.progress.last?.commit)
        let block = try XCTUnwrap(c.currentChatSurfaceBlocks.last)
        let bytes = Array(block.logical.utf8)
        let isolated = block.isolates.map { String(decoding: bytes[$0.start_utf8..<$0.end_utf8], as: UTF8.self) }
        XCTAssertTrue(isolated.contains("knobler/integration"))
        XCTAssertTrue(isolated.contains(commit))
        XCTAssertNil(c.state.lastError)
        await c.disconnect()

        let relaunched = ManagerController(persistence: store)
        try await relaunched.connect(endpoint: endpoint)
        XCTAssertEqual(relaunched.state.activeProject?.id, c.state.activeProject?.id)
        XCTAssertEqual(relaunched.state.activeConversation?.messages.first?.text, goal)
        XCTAssertEqual(relaunched.state.activeRun?.state, .done)
        XCTAssertEqual(relaunched.state.latestDiff, diff)
        XCTAssertEqual(relaunched.currentChatSurfaceBlocks.last, block)
        XCTAssertNil(relaunched.state.lastError)
        await relaunched.disconnect()
    }
}
