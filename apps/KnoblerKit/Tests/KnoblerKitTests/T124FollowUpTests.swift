import Foundation
import XCTest
@testable import KnoblerKit

@MainActor
final class T124FollowUpTests: XCTestCase {
    private let project = "knobler-test-project"
    private let goal = "הוסף ל-README שורה אחת בעברית"
    private let model = "ollama:qwen2.5-coder:7b"
    private let approvedAt: UInt64 = 1_796_911_314

    private func leadEvents(through sequence: UInt64 = .max) throws -> [Event] {
        let tests = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        let capture = tests.appendingPathComponent("Fixtures/t124-lead-events.json")
        return try JSONDecoder().decode([Event].self, from: Data(contentsOf: capture))
            .filter { $0.seq <= sequence }
    }

    private func event(_ seq: UInt64, _ entity: String, _ rev: UInt64, _ kind: String, _ payload: JSONObject = [:]) -> Event {
        makeEvent(seq: seq, project: project, entity: entity, rev: rev, kind: kind, op: "op-\(seq)", payload: payload)
    }

    private func proposed(_ seq: UInt64, rev: UInt64) -> Event {
        event(seq, "plan-1", rev, "plan.proposed", [
            "state": .string("proposed"), "digest": .string("d\(rev)"), "goal": .string(goal),
            "executor": .string(model), "source_text": .string(goal),
            "steps": .array([.object(["id": .string("S1"), "title": .string(goal)])]),
            "presentation": .string("תוכנית גרסה \(rev)\nמטרה: \(goal)\nמבצע: \(model)\nרשת: חסומה\nתקציב: 0 סנט"),
        ])
    }

    private func approved(_ seq: UInt64, rev: UInt64, minutes: UInt64 = 60) -> Event {
        event(seq, "plan-1", rev, "plan.approved", [
            "state": .string("approved"), "approved_rev": n(rev - 1), "approved_at": n(approvedAt),
            "expires_at": n(approvedAt + minutes * 60), "plan_id": .string("plan-1"), "dispatch_id": .string("dispatch-1"),
        ])
    }

    private func step(_ seq: UInt64, _ kind: String, _ payload: JSONObject = [:]) -> Event {
        var body: JSONObject = ["plan_id": .string("plan-1"), "step": .string("S1"), "worker": .string("ollama")]
        for (key, value) in payload { body[key] = value }
        return event(seq, "plan-1/S1", 1, kind, body)
    }

    /// Revision 1 approved and run: the step failed (`נכשל`, 0/1, a red step), the run was stopped and resumed.
    private func failedFirstRun() -> KnoblerSessionState {
        var state = KnoblerSessionState()
        let journal: [Event] = [
            event(1, project, 1, "project.created", ["root": .string("/repo"), "name": .string("knobler-test-project")]),
            proposed(2, rev: 1),
            approved(3, rev: 2),
            step(4, "step.started", ["state": .string("running")]),
            event(5, "run-1", 1, "run.started", ["state": .string("running")]),
            event(6, "run-1", 2, "run.stopped", ["state": .string("stopped"), "work_preserved": .bool(true)]),
            event(7, "run-1", 3, "run.resumed", ["state": .string("running")]),
            step(8, "step.failed", ["state": .string("failed"), "reason": .string("provider_unavailable")]),
        ]
        for item in journal { state.apply(item) }
        return state
    }

    // MARK: 1. a proposed revision shows no run state

    func testFailedRunIsShownForTheRevisionThatRan() {
        let state = failedFirstRun()
        XCTAssertEqual(state.planRun?.state, .failed)
        XCTAssertEqual(state.planRun?.progress.first?.state, .failed)
    }

    func testProposedRevisionAfterAFailedRunHasNoRunStateAndNeutralSteps() throws {
        var state = KnoblerSessionState()
        let replay = try leadEvents(through: 129)
        for item in replay.dropLast() { state.apply(item) }
        XCTAssertEqual(state.planRun?.state, .failed)
        XCTAssertEqual(state.planRun?.progress.map(\.state), [.failed])
        state.apply(try XCTUnwrap(replay.last))
        let plan = try XCTUnwrap(state.latestProposal)
        XCTAssertEqual(plan.state, .proposed)
        XCTAssertEqual(plan.rev, 5)
        // The card reads its run state, counter and step marks from `planRun`.
        XCTAssertNil(state.planRun, "no `נכשל`, no 0/1 for a revision that has not run")
        let stepRow = try XCTUnwrap(PlanRows.rows(for: plan).last)
        XCTAssertEqual(stepRow.values.compactMap(\.stepId), ["S1"])
        XCTAssertTrue(state.planRun?.progress.isEmpty ?? true, "steps carry no mark")
        XCTAssertTrue(state.runs.contains { $0.isSuperseded })
    }

    func testTheNewRevisionRunsFromScratchAfterApproval() {
        var state = failedFirstRun()
        state.apply(proposed(9, rev: 3))
        state.apply(approved(10, rev: 4))
        XCTAssertEqual(state.planRun?.progress.count ?? 0, 0, "approved, not started: still no step mark")
        state.apply(step(11, "step.started", ["state": .string("running")]))
        XCTAssertEqual(state.planRun?.state, .running)
        XCTAssertEqual(state.planRun?.progress.map(\.state), [.running])
        state.apply(step(12, "step.completed", ["state": .string("done"), "commit": .string("7d3abbf"), "branch": .string("knobler/integration")]))
        XCTAssertEqual(state.planRun?.state, .done)
        XCTAssertEqual(state.planRun?.progress.map(\.state), [.done])
    }

    func testRunStartedForTheNewRevisionDoesNotReuseTheOldRunState() {
        var state = failedFirstRun()
        state.apply(proposed(9, rev: 3))
        state.apply(approved(10, rev: 4))
        state.apply(event(11, "run-1", 4, "run.started", ["state": .string("running")]))
        XCTAssertEqual(state.planRun?.state, .running)
        XCTAssertTrue(state.planRun?.progress.isEmpty ?? false)
    }

    func testSupersededFlagSurvivesPersistence() throws {
        var state = failedFirstRun()
        state.apply(proposed(9, rev: 3))
        let decoded = try JSONDecoder().decode(KnoblerSessionState.self, from: JSONEncoder().encode(state))
        XCTAssertNil(decoded.planRun)
    }

    // MARK: 2. an expired approval says so

    /// A transport that refuses `approval.answer` the way the daemon refuses an Ask of an expired plan.
    private final class ExpiredTransport: KCPTransport, @unchecked Sendable {
        let stream: AsyncThrowingStream<KCPIncomingMessage, Error>
        let continuation: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation
        private let lock = NSLock()
        private var recorded: [Command] = []
        var commands: [Command] { lock.withLock { recorded } }
        var messages: AsyncThrowingStream<KCPIncomingMessage, Error> { stream }

        init() {
            var captured: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation!
            stream = AsyncThrowingStream { captured = $0 }
            continuation = captured
        }

        func connect() async throws {}
        func disconnect() async { continuation.finish() }
        func emit(_ event: Event) { continuation.yield(.event(event)) }

        func send(_ command: Command) async throws {
            lock.withLock { recorded.append(command) }
            switch command.method {
            case "approval.answer":
                continuation.yield(.error(ErrorResponse(
                    id: command.id,
                    error: RpcError(code: -32003, message: "policy_denied",
                                    data: ErrorData(kind: .policyDenied, current_rev: nil)))))
            case "conversation.send":
                let plan = command.params.payload?["plan_id"]?.stringValue ?? "plan-1"
                emit(makeEvent(seq: 200, project: command.params.project_id, entity: "conversation:\(plan)",
                               rev: 2, kind: "conversation.answered", op: command.params.op_id,
                               payload: ["presentation": .string("תוכנית חדשה")]))
                continuation.yield(.success(SuccessResponse(id: command.id, result: ["plan_id": .string(plan)])))
            default:
                continuation.yield(.success(SuccessResponse(id: command.id, result: [:])))
            }
        }
    }

    private func askJournal() -> [Event] {
        [
            event(1, project, 1, "project.created", ["root": .string("/repo"), "name": .string("knobler-test-project")]),
            proposed(2, rev: 1),
            approved(3, rev: 2, minutes: 60),
            step(4, "step.started", ["state": .string("running")]),
            event(5, "ask-1", 1, "step.queued", [
                "approval_id": .string("ask-1"), "run": .string("plan-1"), "step": .string("S1"),
                "plan_id": .string("plan-1"), "plan_key": .string("plan-1@1"),
            ]),
            event(6, "ask-1", 2, "approval.requested", [
                "approval_id": .string("ask-1"), "run": .string("plan-1"), "step": .string("S1"),
                "summary": .string("הצעד \u{2068}S1\u{2069} יעביר למודל תוכן מהפרויקט. לאשר?"),
                "plan_id": .string("plan-1"), "plan_key": .string("plan-1@1"),
            ]),
        ]
    }

    private func connectedController(clock: Date) async throws -> (ManagerController, ExpiredTransport) {
        let transport = ExpiredTransport()
        let controller = ManagerController()
        controller.now = { clock }
        try await controller.connect(client: KCPClient(transport: transport), projectId: project)
        for item in askJournal() { transport.emit(item) }
        for _ in 0..<200 where controller.state.pendingAsks.isEmpty { try await Task.sleep(nanoseconds: 5_000_000) }
        XCTAssertEqual(controller.state.pendingAsks.map(\.id), ["ask-1"])
        return (controller, transport)
    }

    func testApprovingAnAskOfAnExpiredApprovalSaysTheApprovalExpired() async throws {
        let journal = try leadEvents(through: 48)
        let approval = try XCTUnwrap(journal.last { $0.kind == "plan.approved" })
        let expires = try XCTUnwrap(approval.payload?["expires_at"]?.intValue)
        let goal = try XCTUnwrap(approval.payload?["goal"]?.stringValue)
        let ask = try XCTUnwrap(journal.last)
        let transport = ExpiredTransport()
        let controller = ManagerController()
        controller.now = { Date(timeIntervalSince1970: Double(expires + 1)) }
        try await controller.connect(client: KCPClient(transport: transport), projectId: ask.project_id)
        for item in journal { transport.emit(item) }
        for _ in 0..<200 where controller.state.lastSeq < ask.seq {
            try await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertEqual(controller.state.pendingAsks.map(\.id), [ask.entity])
        do {
            try await controller.answerAsk(id: ask.entity, approve: true)
            XCTFail("expected policy denial")
        } catch KCPClientError.rpcError(let response) {
            XCTAssertEqual(response.error.data.kind, .policyDenied)
        }
        XCTAssertEqual(transport.commands.last?.method, "approval.answer")
        XCTAssertNil(controller.state.lastError)
        let notice = try XCTUnwrap(controller.state.expiredApproval)
        XCTAssertEqual(notice.planId, approval.entity)
        XCTAssertEqual(notice.goal, goal)
        let copy = HebrewCatalog.UI.approvalExpired
        XCTAssertTrue(copy.happened.contains("תוקף האישור"))
        XCTAssertNotEqual(copy, HebrewCatalog.errorCopy(for: .policyDenied))
        XCTAssertFalse(HebrewBidi.containsBidiControlCharacters(copy.combinedText))

        try await controller.proposeAgainAfterExpiry()
        let proposal = try XCTUnwrap(transport.commands.last { $0.method == "conversation.send" })
        XCTAssertEqual(proposal.params.payload?["text"]?.stringValue, goal)
        XCTAssertEqual(proposal.params.payload?["plan_id"]?.stringValue, approval.entity)
        XCTAssertNil(controller.state.expiredApproval)
        await controller.disconnect()
    }

    func testAPolicyDenialBeforeExpiryKeepsTheGenericPolicyError() async throws {
        let beforeExpiry = Date(timeIntervalSince1970: Double(approvedAt + 60))
        let (controller, _) = try await connectedController(clock: beforeExpiry)
        do { try await controller.answerAsk(id: "ask-1", approve: true) } catch {}
        XCTAssertNil(controller.state.expiredApproval)
        XCTAssertEqual(controller.state.lastError?.kind, .policyDenied)
        XCTAssertEqual(controller.state.lastError?.copy, HebrewCatalog.errorCopy(for: .policyDenied))
        await controller.disconnect()
    }

    func testTheExpiredNoticeSurvivesLaterEventsAndAClearsOnANewProposal() async throws {
        let afterExpiry = Date(timeIntervalSince1970: Double(approvedAt + 3 * 3600))
        let (controller, transport) = try await connectedController(clock: afterExpiry)
        do { try await controller.answerAsk(id: "ask-1", approve: true) } catch {}
        // The daemon journals the answer and the failed step after refusing: `apply` clears `lastError`.
        transport.emit(event(7, "ask-1", 3, "approval.answered", ["approval_id": .string("ask-1"), "decision": .string("approve")]))
        transport.emit(step(8, "step.failed", ["state": .string("failed"), "reason": .string("policy_denied")]))
        for _ in 0..<200 where controller.state.lastSeq < 8 { try await Task.sleep(nanoseconds: 5_000_000) }
        XCTAssertNotNil(controller.state.expiredApproval)
        transport.emit(proposed(9, rev: 3))
        for _ in 0..<200 where controller.state.lastSeq < 9 { try await Task.sleep(nanoseconds: 5_000_000) }
        XCTAssertNil(controller.state.expiredApproval)
        await controller.disconnect()
    }

    // MARK: 3. LTR runs are isolated as a whole

    private func isolated(_ text: String) -> [String] {
        let bytes = Array(text.utf8)
        let ranges = HebrewBidi.detectIsolationRanges(in: text)
        XCTAssertTrue(HebrewBidi.validateIsolationRanges(ranges, in: text))
        return ranges.map { String(decoding: bytes[$0.start_utf8..<$0.end_utf8], as: UTF8.self) }
    }

    func testModelNamesAreOneIsolateNotFragments() {
        XCTAssertEqual(isolated("מבצע: ollama:qwen2.5-coder:7b"), ["ollama:qwen2.5-coder:7b"])
        XCTAssertEqual(isolated("המודל ollama:qwen2.5-coder:7b זמין."), ["ollama:qwen2.5-coder:7b"])
    }

    func testCommandsAndFlagsAreOneIsolate() {
        XCTAssertEqual(isolated("פקודת בדיקה: git diff --check"), ["git diff --check"])
        XCTAssertEqual(isolated("הריצו `cargo test -p knoblerd` ואז המשיכו"), ["cargo test -p knoblerd"])
    }

    func testPathsKeepTheirHebrewSegmentsAndListsSplitAtSeparators() {
        XCTAssertEqual(isolated("גבול כתיבה: README.md, greeting.py, test_greeting.py"),
                       ["README.md", "greeting.py", "test_greeting.py"])
        XCTAssertEqual(isolated("הקובץ docs/סיכום.md עודכן"), ["docs/סיכום.md"])
        XCTAssertEqual(isolated("ראו https://example.com/a?b=1 לפרטים"), ["https://example.com/a?b=1"])
    }

    func testPathIsolatesIncludeTrailingHyphensAndSpacesInFileNames() {
        XCTAssertEqual(isolated("פתחו /tmp/my-file- עכשיו"), ["/tmp/my-file-"])
        XCTAssertEqual(isolated("פתחו /tmp/קובץ חדש.txt עכשיו"), ["/tmp/קובץ חדש.txt"])
        XCTAssertEqual(isolated("פתחו /tmp/קובץ ראשון חדש.txt עכשיו"), ["/tmp/קובץ ראשון חדש.txt"])
        XCTAssertEqual(isolated("העתיקו /tmp/source אל /tmp/destination.txt"),
                       ["/tmp/source", "/tmp/destination.txt"])
    }

    func testNumericGitObjectIDsRetainTheEntireIdentifier() {
        let sha1 = "0123456789012345678901234567890123456789"
        let sha256 = sha1 + "012345678901234567890123"
        XCTAssertEqual(isolated("המזהה \(sha1) נשמר"), [sha1])
        XCTAssertEqual(isolated("המזהה \(sha256) נשמר"), [sha256])
        XCTAssertEqual(isolated("המזהה \(sha1)0 נשמר"), [])
    }

    func testPunctuationAroundARunStaysOutsideAndBracketsStayBalanced() {
        XCTAssertEqual(isolated("(חתימה 2e776fa182543c2a72b2891bb8783b4d6272abbadb5daa37e1ec47f89039357b)"),
                       ["2e776fa182543c2a72b2891bb8783b4d6272abbadb5daa37e1ec47f89039357b"])
        XCTAssertEqual(isolated("הפונקציה foo(bar) נקראת"), ["foo(bar)"])
        XCTAssertEqual(isolated("השתמשו ב-README עכשיו"), ["README"], "a Hebrew prefix hyphen is not part of the run")
        XCTAssertEqual(isolated("הוסף שורה בעברית"), [])
    }

    func testStepResultLineIsolatesBranchAndCommit() {
        let line = "הצעד S1 · \(goal) הושלם בענף knobler/integration עם הקומיט 7d3abbf2289a6b5033478f82f5c988dcaf5a70d8."
        XCTAssertEqual(isolated(line), ["S1", "README", "knobler/integration", "7d3abbf2289a6b5033478f82f5c988dcaf5a70d8"])
    }

    func testTranscriptBlocksCarryTheIsolatesAndNeverChangeTheBytes() throws {
        var state = KnoblerSessionState()
        let replay = try leadEvents()
        for item in replay { state.apply(item) }
        let blocks = SurfaceBlockBuilder.chatBlocks(from: state.activeConversation)
        let completion = try XCTUnwrap(replay.first { $0.kind == "step.completed" })
        let commit = try XCTUnwrap(completion.payload?["commit"]?.stringValue)
        let branch = try XCTUnwrap(completion.payload?["branch"]?.stringValue)
        let values = blocks.flatMap { block in
            let bytes = Array(block.logical.utf8)
            XCTAssertFalse(HebrewBidi.containsBidiControlCharacters(block.logical))
            return block.isolates.map { String(decoding: bytes[$0.start_utf8..<$0.end_utf8], as: UTF8.self) }
        }
        for token in [model, "git diff --check", "evidence/S1/REPORT.md", branch, commit] {
            XCTAssertTrue(values.contains(token), "missing LTR isolate for \(token)")
        }
    }
}
