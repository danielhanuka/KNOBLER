import Foundation
import Testing
import KnoblerKit
import KnoblerMac

/// Reviewer probe for T56. Expectations are the task Accept, not the implementer's suite.
@Suite("T56 review probe")
struct ReviewProbeTests {
    private func event(_ seq: UInt64, _ kind: String, _ payload: JSONObject, entity: String = "task-1") -> Event {
        Event(seq: seq, project_id: "demo", entity: entity, rev: seq, kind: kind, at: "2026-12-06T00:00:00Z",
              causation_op_id: "op-\(seq)", prev_hash: "", payload: payload)
    }

    /// Lane each view reads for one step. Approvals is included only while that step has a pending approval,
    /// matching the approvals center (it lists `pendingApprovals`, not `step.lane`).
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

    @Test("control: answering an approval then reworking the step keeps one lane")
    @MainActor
    func answerThenReworkAgrees() {
        let store = ActivityStore()
        let key = "run-1/s1"
        store.ingest(event(1, "run.started", ["run": .string("run-1"), "task": .string("task-1")]))
        store.ingest(event(2, "step.started", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        store.ingest(event(3, "approval.requested", [
            "run": .string("run-1"), "step": .string("s1"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        store.ingest(event(4, "approval.answered", ["approval_id": .string("ap"), "decision": .string("approve")]))
        store.ingest(event(5, "step.reworked", ["run": .string("run-1"), "step": .string("s1"), "rework": .number(1)]))
        let lanes = viewLanes(key, store)
        #expect(Set(lanes.values) == ["running"])
        #expect(lanes["approvals"] == nil)
        #expect(store.projection.step(key)?.rework == 1)
    }

    @Test("a step.completed while the approval is still pending must not split the views")
    @MainActor
    func completedWhilePendingSplitsViews() {
        let store = ActivityStore()
        let key = "run-1/s1"
        store.ingest(event(1, "run.started", ["run": .string("run-1"), "task": .string("task-1")]))
        store.ingest(event(2, "step.started", [
            "run": .string("run-1"), "step": .string("s1"), "title": .string("Plan"),
            "provider": .string("codex"), "model": .string("gpt"),
        ]))
        store.ingest(event(3, "approval.requested", [
            "run": .string("run-1"), "step": .string("s1"), "approval_id": .string("ap"), "summary": .string("write src/lib.rs"),
        ]))
        store.ingest(event(4, "step.completed", [
            "run": .string("run-1"), "step": .string("s1"),
            "tokens": .number(3400), "quota_share": .number(Decimal(string: "0.11")!),
            "duration_ms": .number(2100), "tree_hash": .string("tree-s1"),
        ]))
        let lanes = viewLanes(key, store)
        let snapshot = lanes.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: ",")
        #expect(Set(lanes.values).count == 1)
        #expect(snapshot == "activity=done,dag=done,kanban=done,timeline=done")
    }

    @Test("a step.reworked while the approval is still pending must not split the views")
    @MainActor
    func reworkedWhilePendingSplitsViews() {
        let store = ActivityStore()
        let key = "run-1/s2"
        store.ingest(event(1, "run.started", ["run": .string("run-1"), "task": .string("task-1")]))
        store.ingest(event(2, "step.started", ["run": .string("run-1"), "step": .string("s2"), "title": .string("Implement"), "deps": .array([.string("s1")])]))
        store.ingest(event(3, "approval.requested", [
            "run": .string("run-1"), "step": .string("s2"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        store.ingest(event(4, "step.reworked", ["run": .string("run-1"), "step": .string("s2"), "rework": .number(1)]))
        let lanes = viewLanes(key, store)
        let snapshot = lanes.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: ",")
        #expect(Set(lanes.values) == ["needsApproval"] || Set(lanes.values) == ["running"])
        #expect(Set(lanes.values).count == 1, "views split: \(snapshot)")
    }

    @Test("after rewind, a later step.started moves that step out of rewound in every view")
    @MainActor
    func rewoundStepMovesAgain() {
        let store = ActivityStore()
        store.ingest(event(1, "run.started", ["run": .string("run-1"), "task": .string("task-1")]))
        store.ingest(event(2, "step.completed", [
            "run": .string("run-1"), "step": .string("s1"), "title": .string("Plan"), "tree_hash": .string("tree-s1"),
        ]))
        store.ingest(event(3, "step.started", ["run": .string("run-1"), "step": .string("s2"), "title": .string("Implement")]))
        store.ingest(event(4, "run.rewound", [
            "run": .string("run-1"), "step": .string("s1"),
            "expected_tree_hash": .string("tree-s1"), "tree_hash": .string("tree-s1"),
        ]))
        #expect(store.projection.step("run-1/s2")?.lane == .rewound)
        #expect(store.projection.steps.map(\.key).contains("run-1/s2"))
        store.ingest(event(5, "step.started", ["run": .string("run-1"), "step": .string("s2"), "title": .string("Implement")]))
        let lanes = viewLanes("run-1/s2", store)
        let snapshot = lanes.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: ",")
        #expect(snapshot == "activity=running,dag=running,kanban=running,timeline=running")
    }

    @Test("rewind.reproduced does not consult the tree hash stored on the step")
    @MainActor
    func reproducedIgnoresRecordedHash() {
        let store = ActivityStore()
        store.ingest(event(1, "run.started", ["run": .string("run-1")]))
        store.ingest(event(2, "step.completed", [
            "run": .string("run-1"), "step": .string("s1"), "tree_hash": .string("tree-recorded"),
        ]))
        store.ingest(event(3, "run.rewound", [
            "run": .string("run-1"), "step": .string("s1"),
            "expected_tree_hash": .string("tree-other"), "tree_hash": .string("tree-other"),
        ]))
        let rewind = store.projection.runs.first?.rewinds.first
        #expect(rewind?.reproduced == true)
        #expect(store.projection.step("run-1/s1")?.treeHash == "tree-recorded")
        #expect(rewind?.treeHash != store.projection.step("run-1/s1")?.treeHash)
    }

    private final class Recorder: ActivityCommandSending, @unchecked Sendable {
        var methods: [String] = []
        var step: String?
        var changes: JSONObject?
        var payload: JSONObject?
        var rev: Revision = 0
        func sendActivityCommand(
            method: CommandMethod, projectId: ProjectId, expectedRev: Revision,
            step: String?, changes: JSONObject?, payload: JSONObject?
        ) async throws -> SuccessResponse {
            methods.append(method)
            self.step = step
            self.changes = changes
            self.payload = payload
            self.rev = expectedRev
            return SuccessResponse(id: "probe", result: [:])
        }
    }

    @Test("rewind and fork commands carry the step, and the forked run appears beside an intact original")
    @MainActor
    func forkBesideOriginal() async throws {
        let recorder = Recorder()
        let store = ActivityStore(sender: recorder)
        store.ingest(event(1, "run.started", ["run": .string("run-1"), "task": .string("task-1"), "state": .string("running")]))
        store.ingest(event(2, "step.completed", [
            "run": .string("run-1"), "step": .string("s1"), "title": .string("Plan"),
            "provider": .string("claude"), "model": .string("opus"),
            "tokens": .number(12), "quota_share": .number(Decimal(string: "0.02")!),
            "duration_ms": .number(40), "tree_hash": .string("tree-s1"),
        ]))
        store.ingest(event(3, "step.started", [
            "run": .string("run-1"), "step": .string("s2"), "title": .string("Implement"),
            "deps": .array([.string("s1")]),
        ]))
        let before = store.projection.steps(inRun: "run-1")
        _ = try await store.rewind(stepKey: "run-1/s1")
        _ = try await store.fork(stepKey: "run-1/s2", changes: ActivityForkChanges(instruction: "נסה אחרת"))
        #expect(recorder.methods == ["run.rewind", "run.fork"])
        #expect(recorder.step == "s2")
        #expect(recorder.rev == 3)
        #expect(recorder.payload?["run"] == .string("run-1"))
        #expect(recorder.changes == ["instruction": .string("נסה אחרת")])
        store.ingest(event(4, "run.forked", [
            "run": .string("run-2"), "task": .string("task-1"), "parent_run": .string("run-1"),
            "from_step": .string("s2"), "state": .string("running"),
        ]))
        store.ingest(event(5, "step.started", [
            "run": .string("run-2"), "step": .string("s3"), "title": .string("Implement"),
            "provider": .string("claude"), "model": .string("sonnet"), "deps": .array([.string("s2")]),
        ]))
        #expect(store.projection.runs.map(\.id) == ["run-1", "run-2"])
        #expect(store.projection.runs[1].parentRunID == "run-1")
        #expect(store.projection.steps(inRun: "run-1") == before)
        #expect(store.projection.step("run-2/s2")?.inherited == true)
        #expect(store.projection.step("run-2/s1") == nil)
        let forked = viewLanes("run-2/s3", store)
        #expect(Set(forked.values) == ["running"])
    }

    @Test("deny keeps the step in one lane and clears the approvals center")
    @MainActor
    func denyAgrees() {
        let store = ActivityStore()
        let key = "run-1/s1"
        store.ingest(event(1, "step.started", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        store.ingest(event(2, "approval.requested", [
            "run": .string("run-1"), "step": .string("s1"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        store.ingest(event(3, "approval.answered", ["approval_id": .string("ap"), "decision": .string("deny")]))
        let lanes = viewLanes(key, store)
        #expect(Set(lanes.values) == ["failed"])
        #expect(lanes["approvals"] == nil)
    }
}
