import Foundation
import KnoblerKit

/// One lane per step. Every Activity view (activity list, DAG, approvals, Kanban, timeline) renders this
/// single value, so a step can never appear in different states in different views (MAC-06).
public enum ActivityLane: String, CaseIterable, Sendable, Equatable {
    case queued
    case running
    case needsApproval
    case done
    case failed
    /// A step beyond a rewind point. It is kept as history; nothing is deleted (CORE-12).
    case rewound
}

public struct ActivityStep: Identifiable, Equatable, Sendable {
    public var id: String { key }
    /// `<run>/<step>`: unique across runs, so a fork never collides with its original.
    public let key: String
    public let runID: String
    public let stepID: String
    public var taskID: String
    public var title: String
    public var provider: String
    public var model: String
    public var dependsOn: [String]
    public var lane: ActivityLane
    public var startedSeq: SequenceNumber
    public var lastSeq: SequenceNumber
    public var startedAt: String
    public var finishedAt: String?
    public var durationMs: Int?
    public var tokens: Int
    /// Share of the provider quota window, 0...1.
    public var quotaShare: Double
    public var rework: Int
    public var treeHash: String?
    public var approvalID: String?
    public var inherited: Bool
    /// Lane and approval saved the first time a rewind marked this step. A later rewind whose cut
    /// moves forward restores them, so the step returns to one lane in every view.
    var preRewindLane: ActivityLane? = nil
    var preRewindApprovalID: String? = nil
}

public struct ActivityApproval: Identifiable, Equatable, Sendable {
    public let id: String
    public let runID: String
    public let stepID: String
    public var summary: String
    public var decision: String?
    public var requestedSeq: SequenceNumber
    public var isPending: Bool { decision == nil }
}

public struct ActivityRewind: Equatable, Sendable {
    public let runID: String
    public let stepID: String
    public let seq: SequenceNumber
    public let expectedTreeHash: String?
    public let treeHash: String?
    public var reproduced: Bool { expectedTreeHash != nil && expectedTreeHash == treeHash }
}

public struct ActivityRun: Identifiable, Equatable, Sendable {
    public let id: String
    public var taskID: String
    public var state: String
    public var parentRunID: String?
    public var forkedFromStep: String?
    public var startedSeq: SequenceNumber
    public var rewinds: [ActivityRewind]
}

public struct ActivityDAGNode: Equatable, Sendable {
    public let key: String
    public let level: Int
    public let lane: ActivityLane
    public let dependsOn: [String]
}

public struct ActivityTotals: Equatable, Sendable {
    public var tokens = 0
    public var quotaShare = 0.0
    public var rework = 0
}

/// Deterministic projection of the KCP event journal. Rebuilt from the sorted, deduplicated journal, so replay,
/// duplicate delivery and out-of-order delivery all converge on the same state.
public struct ActivityProjection: Equatable, Sendable {
    public private(set) var runs: [ActivityRun] = []
    public private(set) var steps: [ActivityStep] = []
    public private(set) var approvals: [ActivityApproval] = []
    public private(set) var lastSeq: SequenceNumber = 0
    public private(set) var lastRev: Revision = 0
    public private(set) var projectID: ProjectId?

    private var plannedSteps: [String: Set<String>] = [:]
    private var proposalSeqs: [String: SequenceNumber] = [:]
    private var latestPlanID: String?
    private var controlTargets: [String: ControlTarget] = [:]

    private struct ControlTarget: Equatable, Sendable {
        let planID: String
        let proposalSeq: SequenceNumber
        let eventSeq: SequenceNumber
    }

    public init() {}

    public init(journal: [Event]) {
        var seen = Set<SequenceNumber>()
        for event in journal.sorted(by: { $0.seq < $1.seq }) where seen.insert(event.seq).inserted {
            apply(event)
        }
        foldControlRuns()
    }

    /// The daemon's attempt entity controls execution while plan steps carry the progress.
    /// Once both exist, display the plan row. Bind control events to the proposal that was
    /// current at the time so a late fold cannot stop or complete the next revision.
    private mutating func foldControlRuns() {
        let withSteps = Set(steps.map(\.runID))
        let control = runs.filter { handle in
            guard !withSteps.contains(handle.id), handle.parentRunID == nil, handle.rewinds.isEmpty else {
                return false
            }
            if let target = controlTargets[handle.id] {
                return withSteps.contains(target.planID)
            }
            // The default attempt can be started before the project's first proposal.
            return handle.id == "run-1" && withSteps.contains { proposalSeqs[$0] != nil }
        }.sorted { (controlTargets[$0.id]?.eventSeq ?? 0) < (controlTargets[$1.id]?.eventSeq ?? 0) }
        for handle in control {
            guard let target = controlTargets[handle.id],
                  proposalSeqs[target.planID] == target.proposalSeq,
                  let index = runs.firstIndex(where: { $0.id == target.planID }) else { continue }
            switch handle.state {
            case "done", "failed":
                if target.eventSeq >= runs[index].startedSeq {
                    runs[index].state = handle.state
                }
            case "stopped" where runs[index].state == "running":
                runs[index].state = "stopped"
            case "running" where runs[index].state == "stopped":
                runs[index].state = "running"
            default:
                break
            }
        }
        let folded = Set(control.map(\.id))
        runs.removeAll { folded.contains($0.id) }
    }

    // MARK: Views of the single step list

    public func steps(inRun runID: String) -> [ActivityStep] {
        steps.filter { $0.runID == runID }
    }

    public func steps(inLane lane: ActivityLane) -> [ActivityStep] {
        steps.filter { $0.lane == lane }
    }

    public func step(_ key: String) -> ActivityStep? {
        steps.first { $0.key == key }
    }

    /// Unanswered approvals whose step is still in `needsApproval`. The center reads this list,
    /// so it cannot show a step that the activity list, DAG, Kanban or timeline already moved on.
    public var pendingApprovals: [ActivityApproval] {
        approvals.filter { approval in
            approval.isPending && step("\(approval.runID)/\(approval.stepID)")?.lane == .needsApproval
        }
    }

    public var timeline: [ActivityStep] {
        steps.sorted { ($0.startedSeq, $0.key) < ($1.startedSeq, $1.key) }
    }

    public func kanban() -> [(lane: ActivityLane, steps: [ActivityStep])] {
        ActivityLane.allCases.map { ($0, steps(inLane: $0)) }
    }

    public func totals(forRun runID: String) -> ActivityTotals {
        steps(inRun: runID).reduce(into: ActivityTotals()) {
            $0.tokens += $1.tokens
            $0.quotaShare += $1.quotaShare
            $0.rework += $1.rework
        }
    }

    public func dag(forRun runID: String) -> [ActivityDAGNode] {
        let runSteps = steps(inRun: runID)
        let byStep = Dictionary(uniqueKeysWithValues: runSteps.map { ($0.stepID, $0) })
        var levels: [String: Int] = [:]
        func level(of stepID: String, visiting: Set<String>) -> Int {
            if let cached = levels[stepID] { return cached }
            guard let step = byStep[stepID], !visiting.contains(stepID) else { return 0 }
            let value = step.dependsOn.filter { byStep[$0] != nil }
                .map { level(of: $0, visiting: visiting.union([stepID])) + 1 }
                .max() ?? 0
            levels[stepID] = value
            return value
        }
        return runSteps.map { step in
            ActivityDAGNode(key: step.key, level: level(of: step.stepID, visiting: []), lane: step.lane,
                            dependsOn: step.dependsOn.map { "\(runID)/\($0)" })
        }
    }

    // MARK: Reducer

    private mutating func apply(_ event: Event) {
        lastSeq = max(lastSeq, event.seq)
        lastRev = max(lastRev, event.rev)
        projectID = projectID ?? event.project_id
        let p = event.payload ?? [:]
        switch event.kind {
        case "plan.proposed":
            latestPlanID = event.entity
            proposalSeqs[event.entity] = event.seq
            if let index = runs.firstIndex(where: { $0.id == event.entity }),
               runs[index].state == "running" || runs[index].state == "stopped" {
                runs[index].state = "superseded"
            }
            plannedSteps[event.entity] = Set(p["steps"]?.arrayValue?.compactMap {
                $0.objectValue?["id"]?.stringValue
            } ?? [])
        case "run.forked":
            let runID = p["run"]?.stringValue ?? event.entity
            upsertRun(runID, event: event, payload: p)
            if let parent = p["parent_run"]?.stringValue, let fromStep = p["from_step"]?.stringValue,
               let source = step("\(parent)/\(fromStep)") {
                // The fork starts from the snapshot at the chosen step: that step is inherited, not re-run.
                // One row per run/step, including when a step event for the new run arrived first.
                let copy = ActivityStep(
                    key: "\(runID)/\(fromStep)", runID: runID, stepID: fromStep, taskID: source.taskID,
                    title: source.title, provider: source.provider, model: source.model,
                    dependsOn: source.dependsOn, lane: .done, startedSeq: event.seq, lastSeq: event.seq,
                    startedAt: event.at, finishedAt: event.at, durationMs: 0, tokens: 0, quotaShare: 0,
                    rework: 0, treeHash: source.treeHash, approvalID: nil, inherited: true)
                if let index = steps.firstIndex(where: { $0.key == copy.key }) {
                    steps[index] = copy
                } else {
                    steps.append(copy)
                }
            }
        case "run.rewound":
            let runID = p["run"]?.stringValue ?? event.entity
            guard let stepID = p["step"]?.stringValue else { break }
            // Only a known step is a cut. A missing step must not mark the whole run rewound.
            if let cut = step("\(runID)/\(stepID)")?.startedSeq {
                for index in steps.indices where steps[index].runID == runID {
                    if steps[index].startedSeq > cut {
                        if steps[index].lane != .rewound {
                            steps[index].preRewindLane = steps[index].lane
                            steps[index].preRewindApprovalID = steps[index].approvalID
                        }
                        steps[index].lane = .rewound
                        steps[index].lastSeq = event.seq
                        steps[index].approvalID = nil
                    } else if steps[index].lane == .rewound, let previous = steps[index].preRewindLane {
                        // The cut moved forward onto this step. Put it back on the lane it had.
                        steps[index].lane = previous
                        steps[index].approvalID = steps[index].preRewindApprovalID
                        steps[index].preRewindLane = nil
                        steps[index].preRewindApprovalID = nil
                        steps[index].lastSeq = event.seq
                    }
                }
            }
            let rewind = ActivityRewind(runID: runID, stepID: stepID, seq: event.seq,
                                        expectedTreeHash: p["expected_tree_hash"]?.stringValue,
                                        treeHash: p["tree_hash"]?.stringValue)
            if let index = runs.firstIndex(where: { $0.id == runID }) {
                runs[index].rewinds.append(rewind)
            }
        case "run.started", "run.stopped", "run.resumed", "run.finished", "run.completed", "run.failed":
            let runID = p["run"]?.stringValue ?? event.entity
            let previousTarget = controlTargets[runID]
            let planID = p["plan_id"]?.stringValue ?? latestPlanID
            let proposalSeq = planID.flatMap { proposalSeqs[$0] }
            let fallback: String
            switch event.kind {
            case "run.started", "run.resumed": fallback = "running"
            case "run.failed": fallback = "failed"
            case "run.finished", "run.completed": fallback = "done"
            default: fallback = "stopped"
            }
            if event.kind == "run.stopped" || event.kind == "run.resumed",
               previousTarget?.proposalSeq == proposalSeq,
               let priorState = runs.first(where: { $0.id == runID })?.state,
               priorState == "done" || priorState == "failed" {
                break
            }
            var status = p
            status["state"] = p["state"] ?? .string(fallback)
            upsertRun(runID, event: event, payload: status)
            if (fallback == "done" || fallback == "failed"), p["plan_id"] == nil,
               let previousTarget {
                controlTargets[runID] = ControlTarget(planID: previousTarget.planID,
                                                      proposalSeq: previousTarget.proposalSeq, eventSeq: event.seq)
            } else if let planID, let proposalSeq, runID != planID {
                controlTargets[runID] = ControlTarget(planID: planID, proposalSeq: proposalSeq, eventSeq: event.seq)
            }
        case "step.started":
            upsertStep(event, payload: p, lane: .running)
        case "step.queued":
            upsertStep(event, payload: p, lane: .queued)
        case "step.completed":
            upsertStep(event, payload: p, lane: .done)
        case "step.failed":
            upsertStep(event, payload: p, lane: .failed)
        case "step.reworked":
            upsertStep(event, payload: p, lane: .running)
        case "approval.requested":
            guard let id = p["approval_id"]?.stringValue else { break }
            let runID = p["run"]?.stringValue ?? event.entity
            let stepID = p["step"]?.stringValue ?? ""
            if let existing = approvals.firstIndex(where: { $0.id == id }) {
                approvals[existing].decision = nil
                if let summary = p["summary"]?.stringValue, !summary.isEmpty {
                    approvals[existing].summary = summary
                }
            } else {
                approvals.append(ActivityApproval(id: id, runID: runID, stepID: stepID,
                                                  summary: p["summary"]?.stringValue ?? "",
                                                  decision: nil, requestedSeq: event.seq))
            }
            setLane(of: "\(runID)/\(stepID)", to: .needsApproval, seq: event.seq, approvalID: id)
        case "approval.answered":
            guard let id = p["approval_id"]?.stringValue,
                  let index = approvals.firstIndex(where: { $0.id == id }) else { break }
            let decision = p["decision"]?.stringValue ?? "approve"
            approvals[index].decision = decision
            let key = "\(approvals[index].runID)/\(approvals[index].stepID)"
            // A step event that already moved the lane (completed, failed, reworked) is the
            // later fact. Answering must not put that step back on running or failed.
            if step(key)?.lane == .needsApproval {
                setLane(of: key, to: decision == "approve" ? .running : .failed, seq: event.seq, approvalID: nil)
            } else if let stepIndex = steps.firstIndex(where: { $0.key == key }) {
                steps[stepIndex].approvalID = nil
                steps[stepIndex].lastSeq = event.seq
                // The step is rewound, so the answer cannot show yet. Remember it for when the cut moves back.
                if steps[stepIndex].preRewindLane == .needsApproval {
                    steps[stepIndex].preRewindLane = decision == "approve" ? .running : .failed
                    steps[stepIndex].preRewindApprovalID = nil
                }
            }
        default:
            break
        }
    }

    private mutating func upsertRun(_ runID: String, event: Event, payload p: JSONObject) {
        let parent = p["parent_run"]?.stringValue
        if let index = runs.firstIndex(where: { $0.id == runID }) {
            runs[index].state = p["state"]?.stringValue ?? runs[index].state
            return
        }
        runs.append(ActivityRun(id: runID, taskID: p["task"]?.stringValue ?? event.entity,
                                state: p["state"]?.stringValue ?? "running", parentRunID: parent,
                                forkedFromStep: p["from_step"]?.stringValue, startedSeq: event.seq, rewinds: []))
    }

    private mutating func setLane(of key: String, to lane: ActivityLane, seq: SequenceNumber, approvalID: String?) {
        guard let index = steps.firstIndex(where: { $0.key == key }) else { return }
        steps[index].lane = lane
        steps[index].lastSeq = seq
        steps[index].approvalID = approvalID
    }

    private mutating func upsertStep(_ event: Event, payload p: JSONObject, lane: ActivityLane) {
        let runID = p["run"]?.stringValue ?? p["plan_id"]?.stringValue
            ?? runs.last?.id ?? event.entity
        let worker = p["worker"]?.stringValue
        let stepID = p["step"]?.stringValue ?? (worker.map { "\(event.entity)/\($0)" } ?? event.entity)
        let key = "\(runID)/\(stepID)"
        let proposalSeq = proposalSeqs[runID] ?? 0
        if runs.first(where: { $0.id == runID }) == nil {
            runs.append(ActivityRun(id: runID, taskID: p["task"]?.stringValue ?? runID, state: "running",
                                    parentRunID: nil, forkedFromStep: nil, startedSeq: event.seq, rewinds: []))
        } else if let index = runs.firstIndex(where: { $0.id == runID && $0.startedSeq < proposalSeq }) {
            guard lane == .running || lane == .queued else { return }
            runs[index].startedSeq = event.seq
            runs[index].state = "running"
        }
        let deps = p["deps"]?.arrayValue?.compactMap(\.stringValue)
        let tokens = p["tokens"]?.intValue
        let share = p["quota_share"]?.doubleValue
        let existing = steps.firstIndex(where: { $0.key == key })
        if let index = existing, steps[index].startedSeq >= proposalSeq {
            // A later step event is the new lane, including after rewind or an inherited fork snapshot.
            steps[index].lane = lane
            steps[index].preRewindLane = nil
            steps[index].preRewindApprovalID = nil
            steps[index].inherited = false
            if lane != .needsApproval { steps[index].approvalID = nil }
            steps[index].lastSeq = event.seq
            steps[index].provider = p["provider"]?.stringValue ?? steps[index].provider
            steps[index].model = p["model"]?.stringValue ?? steps[index].model
            steps[index].title = p["title"]?.stringValue ?? steps[index].title
            steps[index].dependsOn = deps ?? steps[index].dependsOn
            steps[index].tokens = tokens ?? steps[index].tokens
            steps[index].quotaShare = share ?? steps[index].quotaShare
            steps[index].durationMs = p["duration_ms"]?.intValue ?? steps[index].durationMs
            steps[index].treeHash = p["tree_hash"]?.stringValue ?? steps[index].treeHash
            if event.kind == "step.reworked" {
                steps[index].rework = p["rework"]?.intValue ?? steps[index].rework + 1
            } else if let rework = p["rework"]?.intValue {
                steps[index].rework = rework
            }
            if lane == .done || lane == .failed { steps[index].finishedAt = event.at }
        } else {
            if let index = existing { steps.remove(at: index) }
            steps.append(ActivityStep(
                key: key, runID: runID, stepID: stepID, taskID: p["task"]?.stringValue ?? runID,
                title: p["title"]?.stringValue ?? worker ?? stepID,
                provider: p["provider"]?.stringValue ?? worker ?? "",
                model: p["model"]?.stringValue ?? "",
                dependsOn: deps ?? [], lane: lane, startedSeq: event.seq, lastSeq: event.seq,
                startedAt: event.at, finishedAt: (lane == .done || lane == .failed) ? event.at : nil,
                durationMs: p["duration_ms"]?.intValue, tokens: tokens ?? 0, quotaShare: share ?? 0,
                rework: p["rework"]?.intValue ?? 0, treeHash: p["tree_hash"]?.stringValue,
                approvalID: nil, inherited: false))
        }
        if let expected = plannedSteps[runID], !expected.isEmpty,
           let index = runs.firstIndex(where: { $0.id == runID && $0.state != "stopped" }) {
            let planSteps = steps.filter {
                $0.runID == runID && $0.startedSeq >= proposalSeq && expected.contains($0.stepID)
            }
            if planSteps.contains(where: { $0.lane == .failed }) {
                runs[index].state = "failed"
            } else if Set(planSteps.filter { $0.lane == .done }.map(\.stepID)) == expected {
                runs[index].state = "done"
            } else {
                runs[index].state = "running"
            }
        }
    }
}

extension JSONValue {
    var doubleValue: Double? {
        if case .number(let value) = self { return NSDecimalNumber(decimal: value).doubleValue }
        return nil
    }
}
