import Foundation
import Testing
import KnoblerKit
import KnoblerMac

/// Second-pass reviewer probe. Expectations are one lane per step, not the implementer's suite.
@Suite("T56 review probe 2")
struct ReviewProbe2Tests {
    private func event(_ seq: UInt64, _ kind: String, _ payload: JSONObject, entity: String = "task-1") -> Event {
        Event(seq: seq, project_id: "demo", entity: entity, rev: seq, kind: kind, at: "2026-12-06T00:00:00Z",
              causation_op_id: "op-\(seq)", prev_hash: "", payload: payload)
    }

    /// What each view reads. Approvals is present only while that step is still in `pendingApprovals`,
    /// which is the list `ActivityApprovalsView` renders.
    @MainActor
    private func viewLanes(_ key: String, _ store: ActivityStore) -> [String: String] {
        let projection = store.projection
        let run = key.split(separator: "/").first.map(String.init) ?? ""
        var result: [String: String] = [:]
        if let step = projection.steps(inRun: run).first(where: { $0.key == key }) {
            result["activity"] = step.lane.rawValue
        }
        if let node = projection.dag(forRun: run).first(where: { $0.key == key }) {
            result["dag"] = node.lane.rawValue
        }
        if let column = projection.kanban().first(where: { $0.steps.contains { $0.key == key } }) {
            result["kanban"] = column.lane.rawValue
        }
        if let row = projection.timeline.first(where: { $0.key == key }) {
            result["timeline"] = row.lane.rawValue
        }
        if projection.pendingApprovals.contains(where: { "\($0.runID)/\($0.stepID)" == key }) {
            result["approvals"] = "needsApproval"
        }
        return result
    }

    private func snapshot(_ lanes: [String: String]) -> String {
        lanes.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: ",")
    }

    @Test("step.failed while an approval is still pending keeps one lane")
    @MainActor
    func failedWhilePending() {
        let store = ActivityStore()
        let key = "run-1/s1"
        store.ingest(event(1, "run.started", ["run": .string("run-1"), "task": .string("task-1")]))
        store.ingest(event(2, "step.started", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        store.ingest(event(3, "approval.requested", [
            "run": .string("run-1"), "step": .string("s1"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        store.ingest(event(4, "step.failed", ["run": .string("run-1"), "step": .string("s1")]))
        let lanes = viewLanes(key, store)
        let text = snapshot(lanes)
        #expect(Set(lanes.values).count == 1, "views split: \(text)")
    }

    @Test("a completed step and a still-pending sibling stay on their own lanes")
    @MainActor
    func siblingStaysPut() {
        let store = ActivityStore()
        store.ingest(event(1, "run.started", ["run": .string("run-1"), "task": .string("task-1")]))
        store.ingest(event(2, "step.completed", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        store.ingest(event(3, "step.started", ["run": .string("run-1"), "step": .string("s2"), "title": .string("Implement")]))
        store.ingest(event(4, "approval.requested", [
            "run": .string("run-1"), "step": .string("s2"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        let done = viewLanes("run-1/s1", store)
        let gated = viewLanes("run-1/s2", store)
        #expect(Set(done.values) == ["done"])
        #expect(done["approvals"] == nil)
        #expect(Set(gated.values) == ["needsApproval"])
        #expect(gated["approvals"] == "needsApproval")
    }

    @Test("answering after step.completed leaves every view on one lane")
    @MainActor
    func answerAfterComplete() {
        let store = ActivityStore()
        let key = "run-1/s1"
        store.ingest(event(1, "step.started", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        store.ingest(event(2, "approval.requested", [
            "run": .string("run-1"), "step": .string("s1"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        store.ingest(event(3, "step.completed", [
            "run": .string("run-1"), "step": .string("s1"), "tokens": .number(10),
        ]))
        let mid = viewLanes(key, store)
        #expect(Set(mid.values).count == 1, "mid-stream split: \(snapshot(mid))")
        store.ingest(event(4, "approval.answered", ["approval_id": .string("ap"), "decision": .string("approve")]))
        let end = viewLanes(key, store)
        #expect(Set(end.values).count == 1, "after answer: \(snapshot(end))")
        #expect(end["approvals"] == nil)
    }

    private final class ThrowingSender: ActivityCommandSending, @unchecked Sendable {
        func sendActivityCommand(
            method: CommandMethod, projectId: ProjectId, expectedRev: Revision,
            step: String?, changes: JSONObject?, payload: JSONObject?
        ) async throws -> SuccessResponse {
            throw KCPClientError.notConnected
        }
    }

    @Test("a failed rewind shows Hebrew error text")
    @MainActor
    func rewindErrorIsHebrew() async {
        let store = ActivityStore(sender: ThrowingSender())
        store.ingest(event(1, "step.started", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        await #expect(throws: KCPClientError.notConnected) {
            try await store.rewind(stepKey: "run-1/s1")
        }
        let shown = store.lastError ?? ""
        let hebrew = shown.unicodeScalars.contains { (0x0590...0x05FF).contains($0.value) }
        #expect(hebrew, "shown error: \(shown)")
    }
}
