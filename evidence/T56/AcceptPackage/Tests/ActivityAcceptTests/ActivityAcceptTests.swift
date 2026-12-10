import Foundation
import SwiftUI
import Testing
import KnoblerKit
import KnoblerMac

private func repoRoot(_ file: String = #filePath) -> URL {
    var url = URL(fileURLWithPath: file)
    for _ in 0..<6 { url = url.deletingLastPathComponent() }   // file, ActivityAcceptTests, Tests, AcceptPackage, T56, evidence
    return url
}

private final class MockServer {
    struct Endpoints: Decodable { let unix: String }
    let process = Process()
    let dir: URL
    let endpoints: Endpoints

    init() throws {
        dir = URL(fileURLWithPath: "/private/tmp/act-\(UUID().uuidString.prefix(8))", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let root = repoRoot()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        process.arguments = ["-B", root.appendingPathComponent("tools/kcp-mock/server.py").path, "--directory", dir.path,
                             "--scenario", root.appendingPathComponent("evidence/T56/activity-fixture.json").path]
        let pipe = Pipe()
        process.standardOutput = pipe
        try process.run()
        var line = Data()
        while true {
            let byte = pipe.fileHandleForReading.readData(ofLength: 1)
            if byte.isEmpty || byte[0] == 0x0A { break }
            line.append(byte)
        }
        endpoints = try JSONDecoder().decode(Endpoints.self, from: line)
    }

    func stop() {
        if process.isRunning { process.terminate(); process.waitUntilExit() }
        try? FileManager.default.removeItem(at: dir)
    }
}

/// Delegates to the real KCPClient and records every command the Activity module emits.
private final class RecordingSender: ActivityCommandSending, @unchecked Sendable {
    struct Sent: Equatable { let method: String; let rev: Revision; let step: String?; let changes: JSONObject? }
    let client: KCPClient
    private let lock = NSLock()
    private var _sent: [Sent] = []
    var sent: [Sent] { lock.lock(); defer { lock.unlock() }; return _sent }
    private func record(_ item: Sent) { lock.lock(); _sent.append(item); lock.unlock() }
    init(client: KCPClient) { self.client = client }
    func sendActivityCommand(method: CommandMethod, projectId: ProjectId, expectedRev: Revision, step: String?,
                             changes: JSONObject?, payload: JSONObject?) async throws -> SuccessResponse {
        record(Sent(method: method, rev: expectedRev, step: step, changes: changes))
        return try await client.sendActivityCommand(method: method, projectId: projectId, expectedRev: expectedRev,
                                                    step: step, changes: changes, payload: payload)
    }
}

@MainActor
private func waitUntil(_ what: String, timeout: Double = 5, _ condition: () -> Bool) async throws {
    let deadline = Date().addingTimeInterval(timeout)
    while !condition() {
        if Date() > deadline { throw KCPClientError.transportError("timeout waiting for \(what)") }
        try await Task.sleep(nanoseconds: 20_000_000)
    }
}

private func showsHebrew(_ text: String?) -> Bool {
    text?.unicodeScalars.contains { (0x0590...0x05FF).contains($0.value) } == true
}

/// The lane of one step as each of the four views would show it.
@MainActor
private func lanes(of key: String, in store: ActivityStore) -> [String: ActivityLane] {
    let p = store.projection
    let run = key.split(separator: "/").first.map(String.init) ?? ""
    var result: [String: ActivityLane] = [:]
    if let s = p.steps(inRun: run).first(where: { $0.key == key }) { result["activity"] = s.lane }
    if let n = p.dag(forRun: run).first(where: { $0.key == key }) { result["dag"] = n.lane }
    if let c = p.kanban().first(where: { $0.steps.contains { $0.key == key } }) { result["kanban"] = c.lane }
    if let t = p.timeline.first(where: { $0.key == key }) { result["timeline"] = t.lane }
    if let a = p.step(key)?.approvalID, p.pendingApprovals.contains(where: { $0.id == a }) { result["approvals"] = .needsApproval }
    return result
}

@Suite("T56 Activity (MAC-06, CORE-12)")
struct ActivityAcceptTests {
    private func event(_ seq: UInt64, _ kind: String, _ payload: JSONObject, entity: String = "task-1") -> Event {
        Event(seq: seq, project_id: "demo", entity: entity, rev: seq, kind: kind, at: "2026-12-06T00:00:00Z",
              causation_op_id: "op-\(seq)", prev_hash: "", payload: payload)
    }

    @Test("a step moves through all views consistently, event by event")
    @MainActor
    func stepMovesConsistently() {
        let store = ActivityStore()
        let k = "run-1/s1"
        store.ingest(event(1, "run.started", ["run": .string("run-1")]))
        store.ingest(event(2, "step.queued", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        #expect(Set(lanes(of: k, in: store).values) == [.queued])
        #expect(lanes(of: k, in: store).keys.sorted() == ["activity", "dag", "kanban", "timeline"])

        store.ingest(event(3, "step.started", ["run": .string("run-1"), "step": .string("s1")]))
        #expect(Set(lanes(of: k, in: store).values) == [.running])

        store.ingest(event(4, "approval.requested", ["run": .string("run-1"), "step": .string("s1"), "approval_id": .string("a"), "summary": .string("x")]))
        let gated = lanes(of: k, in: store)
        #expect(Set(gated.values) == [.needsApproval])
        #expect(gated.keys.sorted() == ["activity", "approvals", "dag", "kanban", "timeline"])

        store.ingest(event(5, "approval.answered", ["approval_id": .string("a"), "decision": .string("approve")]))
        store.ingest(event(6, "step.completed", ["run": .string("run-1"), "step": .string("s1"), "tokens": .number(10), "quota_share": .number(Decimal(string: "0.25")!)]))
        let done = lanes(of: k, in: store)
        #expect(Set(done.values) == [.done])
        #expect(done["approvals"] == nil)
        #expect(store.projection.step(k)?.tokens == 10)
    }

    @Test("replay, duplicates and out-of-order delivery converge on the same state")
    @MainActor
    func deterministicProjection() {
        let evs = [
            event(1, "run.started", ["run": .string("run-1")]),
            event(2, "step.started", ["run": .string("run-1"), "step": .string("s1")]),
            event(3, "step.completed", ["run": .string("run-1"), "step": .string("s1")]),
        ]
        let ordered = ActivityStore(); ordered.ingest(evs)
        let shuffled = ActivityStore(); shuffled.ingest([evs[2]]); shuffled.ingest([evs[0], evs[1], evs[2], evs[0]])
        #expect(ordered.projection == shuffled.projection)
    }

    @Test("one event stream over kcp-mock drives the views; rewind and fork emit KCP commands; the fork appears beside the original")
    @MainActor
    func rewindAndForkAgainstMock() async throws {
        let mock = try MockServer()
        defer { mock.stop() }
        let client = try KCPClient(endpoint: .unixSocket(path: mock.endpoints.unix))
        try await client.connect()
        let sender = RecordingSender(client: client)
        let store = ActivityStore(sender: sender)
        let consumer = Task { await store.consume(client.events) }
        defer { consumer.cancel() }

        _ = try await client.subscribe(projectId: "demo", expectedRev: 0, fromSeq: 0)
        _ = try await client.sendCommand(method: "run.start", projectId: "demo", expectedRev: 0)
        try await waitUntil("approval request") { store.projection.lastSeq == 5 }

        // The gated step is the same step in every view.
        let gated = lanes(of: "run-1/s2", in: store)
        #expect(gated.keys.sorted() == ["activity", "approvals", "dag", "kanban", "timeline"])
        #expect(Set(gated.values) == [.needsApproval])
        #expect(store.projection.step("run-1/s1")?.provider == "claude")
        #expect(store.projection.step("run-1/s2")?.dependsOn == ["s1"])

        _ = try await store.answerApproval(id: "ap-1", approve: true)
        try await waitUntil("step s2 done") { store.projection.lastSeq == 8 }
        let s2 = try #require(store.projection.step("run-1/s2"))
        #expect(Set(lanes(of: "run-1/s2", in: store).values) == [.done])
        #expect(s2.tokens == 3400 && s2.rework == 1 && s2.quotaShare > 0.10 && s2.quotaShare < 0.12)
        #expect(s2.durationMs == 2100 && s2.provider == "codex")

        // Rewind from the timeline row of s1.
        _ = try await store.rewind(stepKey: "run-1/s1")
        try await waitUntil("rewind event") { store.projection.lastSeq == 9 }
        let rewind = try #require(store.projection.runs.first?.rewinds.first)
        #expect(rewind.reproduced)   // tree hash at the rewind equals the one recorded at the step
        #expect(Set(lanes(of: "run-1/s2", in: store).values) == [.rewound])
        #expect(store.projection.step("run-1/s1")?.lane == .done)

        // Fork from the same row with another provider and model.
        let before = store.projection.steps(inRun: "run-1")
        _ = try await store.fork(stepKey: "run-1/s1", changes: ActivityForkChanges(provider: "claude", model: "sonnet"))
        try await waitUntil("fork events") { store.projection.lastSeq == 11 }
        #expect(store.projection.runs.map(\.id) == ["run-1", "run-2"])
        #expect(store.projection.runs[1].parentRunID == "run-1")
        #expect(store.projection.runs[1].forkedFromStep == "s1")
        #expect(store.projection.steps(inRun: "run-1") == before)    // original run intact
        #expect(store.projection.step("run-2/s1")?.inherited == true)
        #expect(Set(lanes(of: "run-2/s2", in: store).values) == [.running])
        #expect(store.projection.step("run-2/s2")?.model == "sonnet")

        // The exact KCP commands emitted, with the revision they were based on.
        let methods = sender.sent.map { "\($0.method)@\($0.rev)" }
        #expect(methods == ["approval.answer@5", "run.rewind@8", "run.fork@9"])
        #expect(sender.sent[1].step == "s1")
        #expect(sender.sent[2].step == "s1")
        #expect(sender.sent[2].changes == ["provider": .string("claude"), "model": .string("sonnet")])

        // Views construct from the same store without a daemon controller.
        for tab in ActivityTab.allCases {
            _ = NSHostingView(rootView: ActivityTabContent(store: store, tab: tab) { _ in })
        }
        await client.disconnect()
    }

    @Test("commands fail closed without a sender or with an empty fork")
    @MainActor
    func failClosed() async {
        let store = ActivityStore()
        store.ingest(event(1, "step.started", ["run": .string("run-1"), "step": .string("s1")]))
        await #expect(throws: ActivityCommandError.noSender) { try await store.rewind(stepKey: "run-1/s1") }
        #expect(showsHebrew(store.lastError))
        await #expect(throws: ActivityCommandError.emptyFork) { try await store.fork(stepKey: "run-1/s1", changes: ActivityForkChanges()) }
        #expect(showsHebrew(store.lastError))
        await #expect(throws: ActivityCommandError.unknownStep) { try await store.rewind(stepKey: "run-9/none") }
        #expect(showsHebrew(store.lastError))
    }

    @Test("a step event during a pending approval keeps one lane, and a later answer does not drop a completion")
    @MainActor
    func stepEventDuringApprovalStaysOneLane() {
        let store = ActivityStore()
        let key = "run-1/s1"
        store.ingest(event(1, "step.started", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        store.ingest(event(2, "approval.requested", [
            "run": .string("run-1"), "step": .string("s1"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        store.ingest(event(3, "step.completed", [
            "run": .string("run-1"), "step": .string("s1"), "tokens": .number(10),
        ]))
        #expect(Set(lanes(of: key, in: store).values) == [.done])
        #expect(lanes(of: key, in: store)["approvals"] == nil)
        store.ingest(event(4, "approval.answered", ["approval_id": .string("ap"), "decision": .string("approve")]))
        #expect(Set(lanes(of: key, in: store).values) == [.done])
        #expect(store.projection.step(key)?.tokens == 10)
        #expect(lanes(of: key, in: store)["approvals"] == nil)
    }

    @Test("after rewind, a later step.started moves that step out of rewound in every view")
    @MainActor
    func rewoundStepAcceptsLaterEvents() {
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
        store.ingest(event(5, "step.started", [
            "run": .string("run-1"), "step": .string("s2"), "provider": .string("codex"),
        ]))
        #expect(Set(lanes(of: "run-1/s2", in: store).values) == [.running])
        #expect(store.projection.step("run-1/s2")?.provider == "codex")
        #expect(store.projection.step("run-1/s1")?.lane == .done)
    }

    @Test("a fork keeps one row, and a later step event on that row is the only lane")
    @MainActor
    func forkKeepsOneRow() {
        let parent = event(1, "step.completed", [
            "run": .string("run-1"), "step": .string("s1"), "title": .string("Plan"), "provider": .string("claude"),
        ])
        let started = event(2, "step.started", [
            "run": .string("run-2"), "step": .string("s1"), "title": .string("Plan"), "provider": .string("codex"),
        ])
        let forked = event(3, "run.forked", [
            "run": .string("run-2"), "task": .string("task-1"), "parent_run": .string("run-1"), "from_step": .string("s1"),
        ])
        let forward = ActivityStore()
        forward.ingest([parent, started, forked])
        let backward = ActivityStore()
        backward.ingest([forked, parent, started])
        #expect(backward.projection == forward.projection)
        #expect(forward.projection.steps.filter { $0.key == "run-2/s1" }.count == 1)
        #expect(forward.projection.step("run-2/s1")?.inherited == true)
        #expect(Set(lanes(of: "run-2/s1", in: forward).values) == [.done])
        #expect(forward.projection.steps(inRun: "run-1").map(\.key) == ["run-1/s1"])

        let rerun = ActivityStore()
        rerun.ingest([
            parent,
            event(2, "run.forked", [
                "run": .string("run-2"), "task": .string("task-1"), "parent_run": .string("run-1"), "from_step": .string("s1"),
            ]),
            event(3, "step.started", [
                "run": .string("run-2"), "step": .string("s1"), "provider": .string("codex"),
            ]),
        ])
        #expect(rerun.projection.steps.filter { $0.key == "run-2/s1" }.count == 1)
        #expect(rerun.projection.step("run-2/s1")?.inherited == false)
        #expect(Set(lanes(of: "run-2/s1", in: rerun).values) == [.running])
        #expect(rerun.projection.step("run-2/s1")?.provider == "codex")
    }

    @Test("rewinding onto a rewound step restores that step in every view and keeps later steps")
    @MainActor
    func rewindCutMovesForward() {
        let store = ActivityStore()
        store.ingest(event(1, "run.started", ["run": .string("run-1"), "task": .string("task-1")]))
        store.ingest(event(2, "step.completed", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan"), "tree_hash": .string("tree-s1")]))
        store.ingest(event(3, "step.started", ["run": .string("run-1"), "step": .string("s2"), "title": .string("Implement")]))
        store.ingest(event(4, "approval.requested", [
            "run": .string("run-1"), "step": .string("s2"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        store.ingest(event(5, "step.started", ["run": .string("run-1"), "step": .string("s3"), "title": .string("Test")]))
        store.ingest(event(6, "run.rewound", [
            "run": .string("run-1"), "step": .string("s1"),
            "expected_tree_hash": .string("tree-s1"), "tree_hash": .string("tree-s1"),
        ]))
        #expect(Set(lanes(of: "run-1/s2", in: store).values) == [.rewound])
        #expect(lanes(of: "run-1/s2", in: store)["approvals"] == nil)
        #expect(Set(lanes(of: "run-1/s3", in: store).values) == [.rewound])
        #expect(store.projection.steps.map(\.key).count == 3)

        store.ingest(event(7, "approval.answered", ["approval_id": .string("ap"), "decision": .string("approve")]))
        #expect(Set(lanes(of: "run-1/s2", in: store).values) == [.rewound])

        store.ingest(event(8, "run.rewound", [
            "run": .string("run-1"), "step": .string("s2"),
            "expected_tree_hash": .string("tree-s2"), "tree_hash": .string("tree-s2"),
        ]))
        #expect(Set(lanes(of: "run-1/s1", in: store).values) == [.done])
        #expect(Set(lanes(of: "run-1/s2", in: store).values) == [.running])
        #expect(lanes(of: "run-1/s2", in: store)["approvals"] == nil)
        #expect(Set(lanes(of: "run-1/s3", in: store).values) == [.rewound])
        #expect(store.projection.steps.map(\.key) == ["run-1/s1", "run-1/s2", "run-1/s3"])
        #expect(store.projection.runs.first?.rewinds.count == 2)

        // The same cut, when the approval is still unanswered, restores needsApproval in every view.
        let unanswered = ActivityStore()
        unanswered.ingest(event(1, "step.completed", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        unanswered.ingest(event(2, "step.started", ["run": .string("run-1"), "step": .string("s2"), "title": .string("Implement")]))
        unanswered.ingest(event(3, "approval.requested", [
            "run": .string("run-1"), "step": .string("s2"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        unanswered.ingest(event(4, "run.rewound", [
            "run": .string("run-1"), "step": .string("s1"),
            "expected_tree_hash": .string("tree-s1"), "tree_hash": .string("tree-s1"),
        ]))
        #expect(Set(lanes(of: "run-1/s2", in: unanswered).values) == [.rewound])
        unanswered.ingest(event(5, "run.rewound", [
            "run": .string("run-1"), "step": .string("s2"),
            "expected_tree_hash": .string("tree-s2"), "tree_hash": .string("tree-s2"),
        ]))
        let restored = lanes(of: "run-1/s2", in: unanswered)
        #expect(Set(restored.values) == [.needsApproval])
        #expect(restored["approvals"] == .needsApproval)
        #expect(unanswered.projection.step("run-1/s1")?.lane == .done)
    }

    @Test("step.failed and step.reworked during a pending approval stay on one lane")
    @MainActor
    func failedAndReworkedStayOneLane() {
        let failed = ActivityStore()
        failed.ingest(event(1, "step.started", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        failed.ingest(event(2, "approval.requested", [
            "run": .string("run-1"), "step": .string("s1"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        failed.ingest(event(3, "step.failed", ["run": .string("run-1"), "step": .string("s1")]))
        #expect(Set(lanes(of: "run-1/s1", in: failed).values) == [.failed])
        #expect(lanes(of: "run-1/s1", in: failed)["approvals"] == nil)

        let reworked = ActivityStore()
        reworked.ingest(event(1, "step.started", ["run": .string("run-1"), "step": .string("s1"), "title": .string("Plan")]))
        reworked.ingest(event(2, "approval.requested", [
            "run": .string("run-1"), "step": .string("s1"), "approval_id": .string("ap"), "summary": .string("write"),
        ]))
        reworked.ingest(event(3, "step.reworked", ["run": .string("run-1"), "step": .string("s1"), "rework": .number(2)]))
        #expect(Set(lanes(of: "run-1/s1", in: reworked).values) == [.running])
        #expect(lanes(of: "run-1/s1", in: reworked)["approvals"] == nil)
        #expect(reworked.projection.step("run-1/s1")?.rework == 2)
    }

    @Test("module metadata is Hebrew, active, and free of bidi control characters")
    @MainActor
    func moduleMetadata() {
        let module = ActivityFeatureModule()
        #expect(module.availability == .active && module.id == "activity")
        for text in [module.titleHebrew, module.subtitleHebrew] + ActivityLane.allCases.map(ActivityStrings.lane) {
            #expect(!text.isEmpty && !HebrewBidi.containsBidiControlCharacters(text))
        }
    }
}
