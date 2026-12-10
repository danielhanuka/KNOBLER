import Foundation
import XCTest
@testable import KnoblerKit

// Ported from the T102 acceptance harness (evidence/T102/Acceptance) into a SwiftPM test target.
// Scripted tests run anywhere. Real-daemon tests need a built `knoblerd`: set KNOBLERD_BIN, or
// build it with `cargo build -p knoblerd` so `target/debug/knoblerd` exists in the repo root.

let hebrewGoal = "להוסיף בדיקות ולעדכן את התיעוד"
let planDigest = "c2c6f8f402d039ae6b2e4d7ab6752a5593d0ab320c8047a7dd959a9b05f8edbf"
let planPresentation = "תוכנית גרסה 1\nמטרה: להוסיף בדיקות ולעדכן את התיעוד"

func n(_ value: UInt64) -> JSONValue { .number(Decimal(value)) }

func makeEvent(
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
final class ScriptedTransport: KCPTransport, @unchecked Sendable {
    let lock = NSLock()
    var recorded: [Command] = []
    let stream: AsyncThrowingStream<KCPIncomingMessage, Error>
    let continuation: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation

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

    func error(_ command: Command, kind: ErrorKind, currentRev: UInt64? = nil) {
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

        case "project.get":
            guard let create = recorded.last(where: {
                $0.method == "project.create" && $0.params.project_id == project
            }) else {
                error(command, kind: .invalid)
                return
            }
            let root = create.params.payload?["root"]?.stringValue ?? ""
            let name = create.params.payload?["name"]?.stringValue ?? "disposable"
            let projectEvent = makeEvent(
                seq: 1, project: project, entity: project, rev: 1,
                kind: "project.created", op: create.params.op_id,
                payload: ["root": .string(root), "name": .string(name)]
            )
            let data = try JSONEncoder().encode(projectEvent)
            let value = try JSONDecoder().decode(JSONValue.self, from: data)
            continuation.yield(.success(SuccessResponse(id: command.id, result: ["project": value])))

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

        case "conversation.create":
            // Like T114: opens the conversation without an event of its own in this script.
            continuation.yield(.success(SuccessResponse(id: command.id, result: [
                "rev": n(1), "seq": n(2), "conversation_id": .string("conversation:plan-1"),
                "plan_id": .string("plan-1"),
            ])))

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
                "source_text": .string(hebrewGoal),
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
final class ScriptedProjectFlowTests: XCTestCase {
    private func scratch() throws -> URL {
        let tempBase = ProcessInfo.processInfo.environment["KNOBLER_TEST_TMP"] ?? NSTemporaryDirectory()
        let url = URL(fileURLWithPath: tempBase, isDirectory: true)
            .appendingPathComponent("t108-scripted-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: url) }
        return url
    }

    func testCreateProjectThenPerEntityRevisionAndHebrewProposal() async throws {
        let dir = try scratch()
        let persistence = JSONFileSessionPersistence(fileURL: dir.appendingPathComponent("session.json"))
        let transport = ScriptedTransport()
        let controller = ManagerController(persistence: persistence)
        let root = dir.appendingPathComponent("repo", isDirectory: true)
        try await controller.connect(client: KCPClient(transport: transport), projectId: root.path)
        controller.isProjectPickerPresented = true
        try await controller.createOrOpenProject(at: root, name: "disposable")
        XCTAssertFalse(controller.isProjectPickerPresented)
        XCTAssertEqual(controller.state.activeProject?.root, root.path)

        let projectId = try XCTUnwrap(controller.state.selectedProjectId)
        transport.emit(makeEvent(seq: 2, project: projectId, entity: projectId, rev: 4, kind: "project.updated",
                                 op: "other-client", payload: ["root": .string(root.path), "name": .string("disposable")]))
        for _ in 0..<100 where controller.state.currentRev != 4 { await Task.yield() }
        XCTAssertEqual(controller.state.currentRev, 4)
        XCTAssertEqual(controller.state.expectedRevision(forEntity: "plan-1"), 0)

        controller.draftMessage = hebrewGoal
        try await controller.sendDraftMessage()
        XCTAssertEqual(transport.commands.first { $0.method == "conversation.send" }?.params.expected_rev, 0)
        XCTAssertEqual(controller.state.latestProposal?.rev, 1)
        XCTAssertEqual(controller.state.latestProposal?.digest, planDigest)
        let messages = controller.state.activeConversation?.messages ?? []
        XCTAssertEqual(messages.count, 2)
        XCTAssertEqual(messages.first?.text, hebrewGoal)
        XCTAssertEqual(messages.last?.text, planPresentation)
        let blocks = controller.currentChatSurfaceBlocks
        XCTAssertEqual(blocks.count, 2)
        XCTAssertTrue(blocks.first?.logical.contains(hebrewGoal) == true)
        for block in blocks {
            XCTAssertFalse(HebrewBidi.containsBidiControlCharacters(block.logical))
            XCTAssertTrue(HebrewBidi.validateIsolationRanges(block.isolates, in: block.logical))
        }
        try await controller.approvePlan()
        XCTAssertEqual(controller.state.latestProposal?.state, .approved)
        XCTAssertNil(controller.state.lastError)

        let relaunched = ManagerController(persistence: persistence)
        XCTAssertEqual(relaunched.state.activeConversation?.messages.count, 2)
        XCTAssertEqual(relaunched.state.latestProposal?.state, .approved)
        XCTAssertEqual(relaunched.state.expectedRevision(forEntity: "plan-1"), 2)
        await controller.disconnect()
    }

    func testFreshReplayRestoresOwnerPromptFromCommittedSourceText() {
        var state = KnoblerSessionState()
        state.apply(makeEvent(
            seq: 1, project: "project-1", entity: "project-1", rev: 1,
            kind: "project.created", op: "create",
            payload: ["root": .string("/repo"), "name": .string("disposable")]
        ))
        state.apply(makeEvent(
            seq: 2, project: "project-1", entity: "plan-1", rev: 1,
            kind: "plan.proposed", op: "message-1",
            payload: [
                "state": .string("proposed"), "digest": .string(planDigest),
                "source_text": .string(hebrewGoal),
            ]
        ))
        state.apply(makeEvent(
            seq: 3, project: "project-1", entity: "conversation:plan-1", rev: 1,
            kind: "conversation.answered", op: "message-1:answered",
            payload: ["presentation": .string(planPresentation)]
        ))
        let messages = state.activeConversation?.messages ?? []
        XCTAssertEqual(messages.count, 2)
        XCTAssertEqual(messages.first?.role, .owner)
        XCTAssertEqual(messages.first?.text, hebrewGoal)
        XCTAssertEqual(messages.last?.role, .manager)
        XCTAssertEqual(messages.last?.text, planPresentation)
    }

    func testNonGitFolderShowsHebrewErrorAndKeepsPickerOpen() async throws {
        let dir = try scratch()
        let controller = ManagerController(persistence: InMemorySessionPersistence())
        try await controller.connect(client: KCPClient(transport: ScriptedTransport()), projectId: "demo")
        controller.isProjectPickerPresented = true
        do {
            try await controller.createOrOpenProject(at: dir.appendingPathComponent("plain", isDirectory: true))
            XCTFail("non-repository folder was accepted")
        } catch KCPClientError.rpcError(let response) {
            XCTAssertEqual(response.error.data.kind, .invalid)
        }
        XCTAssertEqual(controller.state.lastError?.copy, HebrewCatalog.UI.notGitRepository)
        XCTAssertTrue(controller.isProjectPickerPresented)
        await controller.disconnect()
    }
}
