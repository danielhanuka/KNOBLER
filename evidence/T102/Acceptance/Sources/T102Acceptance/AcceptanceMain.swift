import Darwin
import Foundation
#if canImport(KnoblerKit)
import KnoblerKit
#endif

private let hebrewGoal = "להוסיף בדיקות ולעדכן את התיעוד"
private let planDigest = "c2c6f8f402d039ae6b2e4d7ab6752a5593d0ab320c8047a7dd959a9b05f8edbf"
private let planPresentation = "תוכנית גרסה 1\nמטרה: להוסיף בדיקות ולעדכן את התיעוד"

private struct HarnessFailure: Error, CustomStringConvertible {
    let description: String
}

private func expect(_ condition: @autoclosure () -> Bool, _ message: String) throws {
    if !condition() { throw HarnessFailure(description: message) }
}

private func n(_ value: UInt64) -> JSONValue { .number(Decimal(value)) }

private func makeEvent(
    seq: UInt64,
    project: String,
    entity: String,
    rev: UInt64,
    kind: String,
    op: String,
    payload: JSONObject = [:]
) -> Event {
    Event(
        seq: seq,
        project_id: project,
        entity: entity,
        rev: rev,
        kind: kind,
        at: "2026-12-09T00:00:00Z",
        causation_op_id: op,
        prev_hash: String(repeating: "0", count: 64),
        payload: payload
    )
}

/// T99-shaped in-memory transport: project and plan revisions advance independently.
private final class ScriptedTransport: KCPTransport, @unchecked Sendable {
    private let lock = NSLock()
    private var recorded: [Command] = []
    private let stream: AsyncThrowingStream<KCPIncomingMessage, Error>
    private let continuation: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation

    init() {
        var captured: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation!
        stream = AsyncThrowingStream { continuation in captured = continuation }
        continuation = captured
    }

    var messages: AsyncThrowingStream<KCPIncomingMessage, Error> { stream }
    var commands: [Command] { lock.withLock { recorded } }

    func connect() async throws {}
    func disconnect() async { continuation.finish() }

    func emit(_ event: Event) {
        continuation.yield(.event(event))
    }

    private func error(_ command: Command, kind: ErrorKind, currentRev: UInt64? = nil) {
        let code: Int64 = kind == .staleRevision ? -32001 : (kind == .policyDenied ? -32003 : -32602)
        continuation.yield(.error(ErrorResponse(
            id: command.id,
            error: RpcError(
                code: code,
                message: kind.rawValue,
                data: ErrorData(kind: kind, current_rev: currentRev)
            )
        )))
    }

    func send(_ command: Command) async throws {
        lock.withLock { recorded.append(command) }
        let project = command.params.project_id
        switch command.method {
        case "events.subscribe":
            continuation.yield(.success(SuccessResponse(id: command.id, result: [:])))

        case "project.create":
            let root = command.params.payload?["root"]?.stringValue ?? ""
            if root.hasSuffix("/plain") {
                error(command, kind: .invalid)
                return
            }
            let name = command.params.payload?["name"]?.stringValue ?? "disposable"
            continuation.yield(.success(SuccessResponse(id: command.id, result: ["rev": n(1), "seq": n(1)])))
            emit(makeEvent(
                seq: 1,
                project: project,
                entity: project,
                rev: 1,
                kind: "project.created",
                op: command.params.op_id,
                payload: ["root": .string(root), "name": .string(name)]
            ))

        case "conversation.send":
            guard command.params.expected_rev == 0 else {
                error(command, kind: .staleRevision, currentRev: 0)
                return
            }
            let plan = command.params.payload?["plan_id"]?.stringValue ?? "plan-1"
            let result: JSONObject = [
                "rev": n(1), "seq": n(3), "plan_id": .string(plan),
                "state": .string("proposed"), "digest": .string(planDigest),
                "presentation": .string(planPresentation),
            ]
            continuation.yield(.success(SuccessResponse(id: command.id, result: result)))
            let proposal: JSONObject = [
                "state": .string("proposed"), "digest": .string(planDigest),
                "plan_digest": .string(planDigest), "paths": .array([.string("Tests/demo.swift")]),
                "expected_evidence": .array([.string("swift test")]), "budget_usd": .number(0),
            ]
            emit(makeEvent(seq: 3, project: project, entity: plan, rev: 1, kind: "plan.proposed", op: command.params.op_id, payload: proposal))
            emit(makeEvent(
                seq: 4,
                project: project,
                entity: "conversation:\(plan)",
                rev: 1,
                kind: "conversation.answered",
                op: "\(command.params.op_id):answered",
                payload: ["plan_id": .string(plan), "digest": .string(planDigest), "presentation": .string(planPresentation)]
            ))

        case "plan.approve":
            let plan = command.params.payload?["plan_id"]?.stringValue ?? "plan-1"
            guard command.params.expected_rev == 1 else {
                error(command, kind: .staleRevision, currentRev: 1)
                return
            }
            guard command.params.payload?["digest"]?.stringValue == planDigest else {
                error(command, kind: .policyDenied)
                return
            }
            continuation.yield(.success(SuccessResponse(id: command.id, result: [
                "rev": n(2), "seq": n(5), "plan_id": .string(plan), "state": .string("approved"),
            ])))
            emit(makeEvent(
                seq: 5,
                project: project,
                entity: plan,
                rev: 2,
                kind: "plan.approved",
                op: command.params.op_id,
                payload: ["state": .string("approved"), "approved_rev": n(1), "digest": .string(planDigest)]
            ))

        default:
            error(command, kind: .invalid)
        }
    }
}

@MainActor
private func verifyProjectionAndPersistence(
    _ controller: ManagerController,
    persistence: any SessionPersistenceStore,
    expectedDigest: String,
    expectedPresentation: String
) async throws {
    let proposal = controller.state.latestProposal
    try expect(proposal?.rev == 1, "proposal revision 1 was not projected")
    try expect(proposal?.digest == expectedDigest && !expectedDigest.isEmpty, "proposal digest was not projected")
    let messages = controller.state.activeConversation?.messages ?? []
    try expect(messages.count == 2, "expected owner and Hebrew manager messages, got \(messages.count)")
    try expect(messages.first?.text == hebrewGoal, "owner Hebrew bytes changed or message order is wrong")
    try expect(
        messages.last?.text == expectedPresentation && expectedPresentation.contains("להוסיף בדיקות"),
        "plan presentation was not rendered as the Hebrew answer"
    )
    try expect(controller.state.lastError == nil, "owner flow produced \(String(describing: controller.state.lastError))")
    let blocks = controller.currentChatSurfaceBlocks
    try expect(blocks.count == 2, "Surface Kit did not receive both chat messages")
    for block in blocks {
        try expect(!HebrewBidi.containsBidiControlCharacters(block.logical), "bidi rendering aid leaked into logical chat bytes")
        try expect(HebrewBidi.validateIsolationRanges(block.isolates, in: block.logical), "invalid chat isolation ranges")
    }
    try expect(blocks.first?.logical.contains(hebrewGoal) == true, "Surface Kit changed the Hebrew goal bytes")
    print("PASS Hebrew logical bytes and Surface Kit isolation ranges")

    print("PASS Hebrew answer and proposal revision: rev=1 digest=\(expectedDigest)")
    try await controller.approvePlan()
    try expect(controller.state.latestProposal?.state == .approved, "plan was not approved")
    try expect(controller.state.lastError == nil, "approval produced stale_revision or policy_denied")
    print("PASS approval: state=approved expected_rev=1 digest=\(expectedDigest)")

    let relaunched = ManagerController(persistence: persistence)
    try expect(relaunched.state.activeConversation?.messages.count == 2, "conversation did not survive relaunch")
    try expect(relaunched.state.latestProposal?.state == .approved, "approval did not survive relaunch")
    try expect(relaunched.state.expectedRevision(forEntity: "plan-1") == 2, "entity revision did not survive relaunch")
    print("PASS relaunch: messages=2 plan_rev=2")
}

@MainActor
private func runScripted() async throws {
    let scratchBase = ProcessInfo.processInfo.environment["T102_SCRATCH"] ?? NSTemporaryDirectory()
    let scratch = URL(fileURLWithPath: scratchBase, isDirectory: true)
        .appendingPathComponent("t102-scripted-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: scratch, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: scratch) }

    let persistence = JSONFileSessionPersistence(fileURL: scratch.appendingPathComponent("session.json"))
    let transport = ScriptedTransport()
    let client = KCPClient(transport: transport)
    let controller = ManagerController(persistence: persistence)
    let root = scratch.appendingPathComponent("repo", isDirectory: true)
    try await controller.connect(client: client, projectId: root.path)
    controller.isProjectPickerPresented = true
    try await controller.createOrOpenProject(at: root, name: "disposable")
    try expect(!controller.isProjectPickerPresented, "successful project.create did not close the picker")
    try expect(controller.state.activeProject?.root == root.path, "project.create root was not preserved")

    // Advance an unrelated entity. The subsequent new plan must still use expected_rev zero.
    transport.emit(makeEvent(
        seq: 2,
        project: root.path,
        entity: root.path,
        rev: 4,
        kind: "project.updated",
        op: "other-client",
        payload: ["root": .string(root.path), "name": .string("disposable")]
    ))
    for _ in 0..<100 {
        if controller.state.currentRev == 4 { break }
        await Task.yield()
    }
    try expect(controller.state.currentRev == 4, "fixture did not advance the aggregate revision")
    try expect(controller.state.expectedRevision(forEntity: "plan-1") == 0, "new plan inherited project revision")

    controller.draftMessage = hebrewGoal
    try await controller.sendDraftMessage()
    let sent = transport.commands.first { $0.method == "conversation.send" }
    try expect(sent?.params.expected_rev == 0, "conversation.send did not use plan revision zero")
    print("PASS project.create root and per-entity send: project_rev=4 conversation.send expected_rev=0")
    try await verifyProjectionAndPersistence(
        controller,
        persistence: persistence,
        expectedDigest: planDigest,
        expectedPresentation: planPresentation
    )
    await controller.disconnect()

    let rejected = ManagerController(persistence: InMemorySessionPersistence())
    let rejectedTransport = ScriptedTransport()
    try await rejected.connect(client: KCPClient(transport: rejectedTransport), projectId: "demo")
    rejected.isProjectPickerPresented = true
    do {
        try await rejected.createOrOpenProject(at: scratch.appendingPathComponent("plain", isDirectory: true))
        throw HarnessFailure(description: "non-repository folder was accepted")
    } catch let error as KCPClientError {
        guard case .rpcError(let response) = error else { throw error }
        try expect(response.error.data.kind == .invalid, "unexpected non-repository error")
    }
    try expect(rejected.state.lastError?.copy.happened == HebrewCatalog.UI.notGitRepository.happened, "non-repository error is not the specific Hebrew copy")
    try expect(rejected.isProjectPickerPresented, "non-repository failure closed the picker")
    print("PASS non-Git folder: \(HebrewCatalog.UI.notGitRepository.happened)")
    await rejected.disconnect()
    print("T102 SCRIPTED ACCEPTANCE PASS")
}

@MainActor
private func runReal(socket: String, repository: String, plain: String, stateFile: String) async throws {
    let persistence = JSONFileSessionPersistence(fileURL: URL(fileURLWithPath: stateFile))
    let controller = ManagerController(persistence: persistence)
    try await controller.connect(endpoint: .unixSocket(path: socket), projectId: repository)
    controller.isProjectPickerPresented = true
    try await controller.createOrOpenProject(at: URL(fileURLWithPath: repository, isDirectory: true))
    try expect(controller.state.activeProject?.root == repository, "real daemon registered a different root")
    print("PASS real project.create root=\(repository)")

    controller.draftMessage = hebrewGoal
    try await controller.sendDraftMessage()
    let sendRevision = controller.state.latestProposal?.rev
    try expect(sendRevision == 1, "real proposal revision is \(String(describing: sendRevision)), not 1")
    let actualDigest = controller.state.latestProposal?.digest ?? ""
    let actualPresentation = controller.state.activeConversation?.messages.last?.text ?? ""
    try await verifyProjectionAndPersistence(
        controller,
        persistence: persistence,
        expectedDigest: actualDigest,
        expectedPresentation: actualPresentation
    )
    await controller.disconnect()

    let reopened = ManagerController(persistence: persistence)
    try await reopened.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
    reopened.isProjectPickerPresented = true
    let historyCount = reopened.state.history.count
    try await reopened.createOrOpenProject(at: URL(fileURLWithPath: repository, isDirectory: true))
    try expect(reopened.state.activeProject?.root == repository, "same-folder reopen selected the wrong project")
    try expect(reopened.state.history.count == historyCount, "same-folder idempotent retry appended a duplicate project")
    try expect(reopened.state.activeConversation?.messages.count == 2, "same-folder reopen lost the conversation")
    print("PASS real same-folder reopen after relaunch: no duplicate project, conversation preserved")
    await reopened.disconnect()

    let rejected = ManagerController(persistence: InMemorySessionPersistence())
    try await rejected.connect(endpoint: .unixSocket(path: socket), projectId: plain)
    rejected.isProjectPickerPresented = true
    do {
        try await rejected.createOrOpenProject(at: URL(fileURLWithPath: plain, isDirectory: true))
        throw HarnessFailure(description: "real daemon accepted a non-repository folder")
    } catch let error as KCPClientError {
        guard case .rpcError(let response) = error else { throw error }
        try expect(response.error.data.kind == .invalid, "real non-repository error was \(response.error.data.kind.rawValue)")
    }
    try expect(rejected.state.lastError?.copy.happened == HebrewCatalog.UI.notGitRepository.happened, "real non-repository failure lacked Hebrew copy")
    print("PASS real non-Git folder: \(HebrewCatalog.UI.notGitRepository.happened)")
    await rejected.disconnect()
    print("T102 REAL DAEMON ACCEPTANCE PASS")
}

@MainActor
private func runLegacy(socket: String, stateFile: String) async throws {
    let persistence = JSONFileSessionPersistence(fileURL: URL(fileURLWithPath: stateFile))
    let controller = ManagerController(persistence: persistence)
    try await controller.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
    try await controller.perform(.openProjectPicker)
    try await controller.perform(.openProject("demo"))
    try await controller.perform(.createConversation)
    try await controller.perform(.focusComposer)
    controller.draftMessage = hebrewGoal
    try await controller.perform(.sendDraftMessage)
    try await controller.perform(.proposePlan)
    try await controller.perform(.approvePlan)
    try await controller.perform(.startRun)
    try await controller.perform(.openDiff)
    try expect(controller.currentDiffSurfaceBlocks.first?.surface == .diff, "keyboard diff navigation regressed")
    try await controller.perform(.openHistory)
    try expect(controller.selectedModuleID == "history", "keyboard history navigation regressed")
    controller.historySearchQuery = "בדיקה"
    try expect(controller.filteredHistory.contains { $0.kind == "conversation.answered" }, "Hebrew history search regressed")
    controller.historySearchQuery = ""
    try await controller.perform(.emergencyStop)
    try expect(controller.state.currentRev == 10, "legacy mock revision regressed")
    try expect(controller.state.lastSeq == 10, "legacy mock sequence regressed")
    try expect(controller.state.activeRun?.state == .stopped, "legacy STOP regressed")
    try expect(controller.state.activeConversation?.messages.count == 2, "legacy chat regressed")
    try expect(controller.state.latestProposal?.state == .approved, "legacy approval regressed")
    try expect(controller.state.lastError == nil, "legacy flow produced an error")
    await controller.disconnect()
    let relaunched = ManagerController(persistence: persistence)
    try expect(relaunched.state.history.count == 10, "legacy history did not survive relaunch")
    try expect(relaunched.state.activeConversation?.messages.count == 2, "legacy conversation did not survive relaunch")
    print("T102 LEGACY KEYBOARD OWNER PASS rev=10 seq=10 messages=2 diff=1 history=10 STOP=stopped")
}

@main
private struct AcceptanceMain {
    @MainActor
    static func main() async {
        do {
            let arguments = Array(ProcessInfo.processInfo.arguments.dropFirst())
            if arguments.first == "real" {
                guard arguments.count == 5 else {
                    throw HarnessFailure(description: "real mode: T102Acceptance real SOCKET REPOSITORY PLAIN STATE_FILE")
                }
                try await runReal(socket: arguments[1], repository: arguments[2], plain: arguments[3], stateFile: arguments[4])
            } else if arguments.first == "legacy" {
                guard arguments.count == 3 else {
                    throw HarnessFailure(description: "legacy mode: T102Acceptance legacy SOCKET STATE_FILE")
                }
                try await runLegacy(socket: arguments[1], stateFile: arguments[2])
            } else {
                try await runScripted()
            }
        } catch {
            print("T102 ACCEPTANCE FAIL: \(error)")
            Darwin.exit(1)
        }
    }
}
