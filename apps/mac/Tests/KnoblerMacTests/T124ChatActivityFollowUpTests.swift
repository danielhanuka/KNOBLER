import AppKit
import Foundation
import SwiftUI
import XCTest
import KnoblerKit
@testable import KnoblerMac

enum T124LeadReplay {
    static func events(through sequence: UInt64 = .max) throws -> [Event] {
        let apps = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
        let capture = apps.appendingPathComponent("KnoblerKit/Tests/Fixtures/t124-lead-events.json")
        return try JSONDecoder().decode([Event].self, from: Data(contentsOf: capture))
            .filter { $0.seq <= sequence }
    }
}

final class T124ChatActivityFollowUpTests: XCTestCase {
    static let project = "knobler-test-project"
    static let approvedAt: UInt64 = 1_796_911_314

    static func ev(_ seq: UInt64, _ entity: String, _ rev: UInt64, _ kind: String, _ payload: JSONObject = [:]) -> Event {
        Event(seq: seq, project_id: project, entity: entity, rev: rev, kind: kind,
              at: "2026-12-10T17:00:00Z", causation_op_id: "op-\(seq)",
              prev_hash: String(repeating: "0", count: 64), payload: payload)
    }

    static func num(_ value: UInt64) -> JSONValue { .number(Decimal(value)) }

    static func plan(_ seq: UInt64, rev: UInt64) -> Event {
        ev(seq, "plan-1", rev, "plan.proposed", [
            "state": .string("proposed"), "goal": .string("הוסף שורה"),
            "steps": .array([.object(["id": .string("S1"), "title": .string("הוסף שורה")])]),
        ])
    }

    static func approved(_ seq: UInt64, rev: UInt64) -> Event {
        ev(seq, "plan-1", rev, "plan.approved", [
            "state": .string("approved"), "approved_at": num(approvedAt), "expires_at": num(approvedAt + 3600),
            "plan_id": .string("plan-1"),
        ])
    }

    static func step(_ seq: UInt64, _ kind: String, _ extra: JSONObject = [:]) -> Event {
        var payload: JSONObject = ["plan_id": .string("plan-1"), "step": .string("S1"), "worker": .string("ollama")]
        for (key, value) in extra { payload[key] = value }
        return ev(seq, "plan-1/S1", 1, kind, payload)
    }

    // MARK: 4. Activity: no finished or superseded run reads as running

    /// The journal of the lead's session: approve, the step asks, STOP, resume, answer, step lands.
    static let finishedJournal: [Event] = [
        ev(1, project, 1, "project.created", ["root": .string("/repo"), "name": .string("p")]),
        plan(2, rev: 1),
        approved(3, rev: 2),
        step(4, "step.started", ["state": .string("running")]),
        ev(5, "run-1", 1, "run.started", ["state": .string("running")]),
        ev(6, "ask-1", 1, "approval.requested", [
            "approval_id": .string("ask-1"), "run": .string("plan-1"), "step": .string("S1"),
            "plan_id": .string("plan-1"), "summary": .string("לאשר?"),
        ]),
        ev(7, "run-1", 2, "run.stopped", ["state": .string("stopped"), "work_preserved": .bool(true)]),
        ev(8, "run-1", 3, "run.resumed", ["state": .string("running")]),
        ev(9, "ask-1", 2, "approval.answered", ["approval_id": .string("ask-1"), "decision": .string("approve")]),
        step(10, "step.completed", ["state": .string("done"), "commit": .string("7d3abbf"), "branch": .string("knobler/integration")]),
    ]

    func testNoRunningRowAfterCompletion() throws {
        let projection = ActivityProjection(journal: try T124LeadReplay.events())
        XCTAssertEqual(projection.runs.first { $0.id == "plan-2" }?.state, "done")
        XCTAssertFalse(projection.runs.contains { $0.state == "running" })
        XCTAssertTrue(projection.steps(inLane: .running).isEmpty)
    }

    func testStopAndResume() throws {
        let stopped = ActivityProjection(journal: try T124LeadReplay.events(through: 90))
        XCTAssertEqual(stopped.runs.first { $0.id == "plan-2" }?.state, "stopped")
        let resumed = ActivityProjection(journal: try T124LeadReplay.events(through: 112))
        XCTAssertEqual(resumed.runs.first { $0.id == "plan-2" }?.state, "running")
    }

    func testControlCompletionAndNewProposalRetireAnUnfinishedPlan() {
        let running = Self.finishedJournal.filter { $0.seq <= 5 }
        let completed = ActivityProjection(journal: running + [
            Self.ev(6, "run-1", 2, "run.completed"),
        ])
        XCTAssertEqual(completed.runs.first { $0.id == "plan-1" }?.state, "done")
        let superseded = ActivityProjection(journal: running + [Self.plan(6, rev: 3)])
        XCTAssertFalse(superseded.runs.contains { $0.state == "running" })
    }

    /// a failed step leaves one failed run, not a failed row beside a running run-1
    func testFailedRun() {
        let journal = Array(Self.finishedJournal.prefix(8)) + [
            Self.step(9, "step.failed", ["state": .string("failed"), "reason": .string("provider_unavailable")]),
        ]
        let projection = ActivityProjection(journal: journal)
        XCTAssertTrue(projection.runs.map(\.id) == ["plan-1"])
        XCTAssertTrue(projection.runs.first?.state == "failed")
    }

    /// a run entity with no steps anywhere keeps its own state; run.completed finishes it
    func testControlRunAloneAndCompletion() {
        let started = ActivityProjection(journal: [Self.ev(1, "run-1", 1, "run.started", ["state": .string("running")])])
        XCTAssertTrue(started.runs.map(\.state) == ["running"])
        let completed = ActivityProjection(journal: [
            Self.ev(1, "run-1", 1, "run.started", ["state": .string("running")]),
            Self.ev(2, "run-1", 2, "run.completed"),
        ])
        XCTAssertTrue(completed.runs.map(\.state) == ["done"])
    }

    /// the fold is replay-stable: reversed and duplicated delivery give the same projection
    func testReplayStable() {
        let canonical = ActivityProjection(journal: Self.finishedJournal)
        XCTAssertTrue(ActivityProjection(journal: Self.finishedJournal.reversed()) == canonical)
        XCTAssertTrue(ActivityProjection(journal: Self.finishedJournal + Self.finishedJournal) == canonical)
    }

    // MARK: 2 (Activity). the expired approval

    private struct DeniedSender: ActivityCommandSending {
        func sendActivityCommand(method: CommandMethod, projectId: ProjectId, expectedRev: Revision,
                                 step: String?, changes: JSONObject?, payload: JSONObject?) async throws -> SuccessResponse {
            throw KCPClientError.rpcError(ErrorResponse(id: "x", error: RpcError(
                code: -32003, message: "policy_denied", data: ErrorData(kind: .policyDenied, current_rev: nil))))
        }
    }

    @MainActor
    private func askStore(now: Date) -> ActivityStore {
        let store = ActivityStore(sender: DeniedSender())
        store.now = { now }
        store.ingest(Array(Self.finishedJournal.prefix(6)))
        return store
    }

    /// Activity's Approve on an expired approval shows the specific Hebrew notice
    @MainActor
    func testActivityExpiredApproval() async {
        let store = askStore(now: Date(timeIntervalSince1970: Double(Self.approvedAt + 7200)))
        await store.perform { _ = try await store.answerApproval(id: "ask-1", approve: true) }
        XCTAssertTrue(store.commandError?.copy == HebrewCatalog.UI.approvalExpired)
    }

    /// Activity keeps the generic policy error while the approval is still valid
    @MainActor
    func testActivityPolicyDeniedBeforeExpiry() async {
        let store = askStore(now: Date(timeIntervalSince1970: Double(Self.approvedAt + 60)))
        await store.perform { _ = try await store.answerApproval(id: "ask-1", approve: true) }
        XCTAssertTrue(store.commandError?.copy == HebrewCatalog.errorCopy(for: .policyDenied))
    }

    // MARK: 3. transcript direction and scrolling

    /// the native transcript marks the whole model name and command as one left-to-right run
    @MainActor
    func testNativeTextCarriesOneLTRRunPerIdentifier() {
        let logical = "מבצע: ollama:qwen2.5-coder:7b\nפקודת בדיקה: git diff --check"
        let attributed = NativeBidiText.attributedText(logical, direction: .rtl)
        var runs: [String] = []
        let ns = logical as NSString
        attributed.enumerateAttribute(.writingDirection, in: NSRange(location: 0, length: ns.length)) { value, range, _ in
            if value != nil { runs.append(ns.substring(with: range)) }
        }
        XCTAssertTrue(runs == ["ollama:qwen2.5-coder:7b", "git diff --check"])
        XCTAssertTrue(attributed.string == logical, "the bytes are untouched")
    }

    /// a transcript scrolls to its newest line when blocks change; other surfaces do not
    @MainActor
    func testTranscriptScrollsToNewest() throws {
        let chat = WKSurfaceHostView.renderScript(followsNewest: true)
        XCTAssertTrue(chat.contains("window.knoblerSurface?.render(blocks);"))
        XCTAssertTrue(chat.contains("window.scrollTo(0, "))
        XCTAssertTrue(chat.contains("addEventListener(\"resize\""), "stays at the end when an Ask card shrinks the transcript")
        let diff = WKSurfaceHostView.renderScript(followsNewest: false)
        XCTAssertTrue(diff == "window.knoblerSurface?.render(blocks);")
        let journal = try T124LeadReplay.events(through: 137)
        var state = KnoblerSessionState()
        for event in journal.dropLast() { state.apply(event) }
        let before = SurfaceBlockBuilder.chatBlocks(from: state.activeConversation)
        state.apply(try XCTUnwrap(journal.last))
        let blocks = SurfaceBlockBuilder.chatBlocks(from: state.activeConversation)
        let index = try XCTUnwrap(NativeSurfaceFallbackView.newestIndex(in: blocks))
        XCTAssertEqual(index, before.count)
        XCTAssertTrue(blocks[index].logical.contains("knobler/integration"))
        XCTAssertTrue(NativeSurfaceFallbackView.newestIndex(in: []) == nil)
    }

}
