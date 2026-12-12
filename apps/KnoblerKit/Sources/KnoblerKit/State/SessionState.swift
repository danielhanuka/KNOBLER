import Foundation

public struct ProjectRecord: Codable, Equatable, Identifiable, Sendable {
    public var id: ProjectId
    public var name: String
    public var root: String
    public var rev: Revision

    public init(id: ProjectId, name: String, root: String, rev: Revision) {
        self.id = id
        self.name = name
        self.root = root
        self.rev = rev
    }
}

public enum ChatMessageRole: String, Codable, Equatable, Sendable {
    case owner
    case manager
    case system
}

public struct ChatMessage: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var conversationId: String
    public var role: ChatMessageRole
    public var text: String
    public var at: String
    public var seq: SequenceNumber?
    public var causationOpId: OperationId?

    public init(
        id: String,
        conversationId: String,
        role: ChatMessageRole,
        text: String,
        at: String,
        seq: SequenceNumber? = nil,
        causationOpId: OperationId? = nil
    ) {
        self.id = id
        self.conversationId = conversationId
        self.role = role
        self.text = text
        self.at = at
        self.seq = seq
        self.causationOpId = causationOpId
    }
}

public struct ConversationRecord: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var projectId: ProjectId
    public var locale: String
    public var model: String
    public var createdAt: String
    public var messages: [ChatMessage]

    public init(
        id: String,
        projectId: ProjectId,
        locale: String = "he",
        model: String = "sim",
        createdAt: String,
        messages: [ChatMessage] = []
    ) {
        self.id = id
        self.projectId = projectId
        self.locale = locale
        self.model = model
        self.createdAt = createdAt
        self.messages = messages
    }
}

public struct PlanProposal: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var projectId: ProjectId
    public var state: TaskState
    public var rev: Revision
    public var approvedRev: Revision?
    public var paths: [String]
    public var specialists: [String]
    public var dependencies: [String: [String]]
    public var expectedEvidence: [String]
    public var budgetUSD: Int
    /// Digest of the exact plan revision shown to the owner and required by `plan.approve`.
    public var digest: String
    /// Labeled-row facts of the plan (T115): goal, executor, network, budget and the steps.
    public var goal: String
    public var executor: String
    /// Daemon wording for the network boundary and the budget, read from the plan text.
    public var networkText: String
    public var budgetText: String
    public var steps: [PlanStepInfo]

    public init(
        id: String,
        projectId: ProjectId,
        state: TaskState,
        rev: Revision,
        approvedRev: Revision? = nil,
        paths: [String] = [],
        specialists: [String] = [],
        dependencies: [String: [String]] = [:],
        expectedEvidence: [String] = [],
        budgetUSD: Int = 0,
        digest: String = "",
        goal: String = "",
        executor: String = "",
        networkText: String = "",
        budgetText: String = "",
        steps: [PlanStepInfo] = []
    ) {
        self.id = id
        self.projectId = projectId
        self.state = state
        self.rev = rev
        self.approvedRev = approvedRev
        self.paths = paths
        self.specialists = specialists
        self.dependencies = dependencies
        self.expectedEvidence = expectedEvidence
        self.budgetUSD = budgetUSD
        self.digest = digest
        self.goal = goal
        self.executor = executor
        self.networkText = networkText
        self.budgetText = budgetText
        self.steps = steps
    }

    private enum CodingKeys: String, CodingKey {
        case id, projectId, state, rev, approvedRev, paths, specialists, dependencies
        case expectedEvidence, budgetUSD, digest, goal, executor, networkText, budgetText, steps
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(String.self, forKey: .id)
        projectId = try container.decode(ProjectId.self, forKey: .projectId)
        state = try container.decode(TaskState.self, forKey: .state)
        rev = try container.decode(Revision.self, forKey: .rev)
        approvedRev = try container.decodeIfPresent(Revision.self, forKey: .approvedRev)
        paths = try container.decodeIfPresent([String].self, forKey: .paths) ?? []
        specialists = try container.decodeIfPresent([String].self, forKey: .specialists) ?? []
        dependencies = try container.decodeIfPresent([String: [String]].self, forKey: .dependencies) ?? [:]
        expectedEvidence = try container.decodeIfPresent([String].self, forKey: .expectedEvidence) ?? []
        budgetUSD = try container.decodeIfPresent(Int.self, forKey: .budgetUSD) ?? 0
        digest = try container.decodeIfPresent(String.self, forKey: .digest) ?? ""
        goal = try container.decodeIfPresent(String.self, forKey: .goal) ?? ""
        executor = try container.decodeIfPresent(String.self, forKey: .executor) ?? ""
        networkText = try container.decodeIfPresent(String.self, forKey: .networkText) ?? ""
        budgetText = try container.decodeIfPresent(String.self, forKey: .budgetText) ?? ""
        steps = try container.decodeIfPresent([PlanStepInfo].self, forKey: .steps) ?? []
    }
}

public struct PlanStepInfo: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var title: String

    public init(id: String, title: String) {
        self.id = id
        self.title = title
    }
}

/// One step of a started run as the owner sees it.
public enum StepProgressState: String, Codable, Equatable, Sendable {
    case running
    case done
    case failed
}

public struct StepProgress: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var state: StepProgressState
    public var reason: String?
    public var commit: String?

    public init(id: String, state: StepProgressState, reason: String? = nil, commit: String? = nil) {
        self.id = id
        self.state = state
        self.reason = reason
        self.commit = commit
    }
}

public struct StepRecord: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var entity: String
    public var worker: String
    public var worktree: String
    public var evidence: String
    public var seq: SequenceNumber

    public init(id: String, entity: String, worker: String, worktree: String, evidence: String, seq: SequenceNumber) {
        self.id = id
        self.entity = entity
        self.worker = worker
        self.worktree = worktree
        self.evidence = evidence
        self.seq = seq
    }
}

public struct DiffCheckResult: Codable, Equatable, Sendable {
    public var command: String
    public var exitCode: Int

    public init(command: String, exitCode: Int) {
        self.command = command
        self.exitCode = exitCode
    }
}

public struct DiffRecord: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var entity: String
    public var reviewer: String
    public var branch: String?
    public var unifiedDiff: String
    public var check: DiffCheckResult?
    public var seq: SequenceNumber

    public init(
        id: String,
        entity: String,
        reviewer: String,
        unifiedDiff: String,
        check: DiffCheckResult? = nil,
        seq: SequenceNumber,
        branch: String? = nil
    ) {
        self.id = id
        self.entity = entity
        self.branch = branch
        self.reviewer = reviewer
        self.unifiedDiff = unifiedDiff
        self.check = check
        self.seq = seq
    }
}

public struct RunRecord: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var projectId: ProjectId
    public var state: TaskState
    public var workPreserved: Bool
    public var steps: [StepRecord]
    public var diff: DiffRecord?
    /// Per-step state from `step.started` / `step.completed` / `step.failed`, in first-seen order.
    public var progress: [StepProgress]
    /// True until a `run.started` event names the run (steps may run before it, during approval).
    public var isImplicit: Bool
    public var planId: String?
    /// True once a newer revision of `planId` was proposed: the run belongs to an earlier revision,
    /// so the plan card must not show its state, steps or counter for the new proposal.
    public var isSuperseded: Bool

    public init(
        id: String,
        projectId: ProjectId,
        state: TaskState,
        workPreserved: Bool = false,
        steps: [StepRecord] = [],
        diff: DiffRecord? = nil,
        progress: [StepProgress] = [],
        isImplicit: Bool = false,
        planId: String? = nil,
        isSuperseded: Bool = false
    ) {
        self.isSuperseded = isSuperseded
        self.progress = progress
        self.isImplicit = isImplicit
        self.planId = planId
        self.id = id
        self.projectId = projectId
        self.state = state
        self.workPreserved = workPreserved
        self.steps = steps
        self.diff = diff
    }

    private enum CodingKeys: String, CodingKey {
        case id, projectId, state, workPreserved, steps, diff, progress, isImplicit, planId, isSuperseded
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        projectId = try c.decode(ProjectId.self, forKey: .projectId)
        state = try c.decode(TaskState.self, forKey: .state)
        workPreserved = try c.decodeIfPresent(Bool.self, forKey: .workPreserved) ?? false
        steps = try c.decodeIfPresent([StepRecord].self, forKey: .steps) ?? []
        diff = try c.decodeIfPresent(DiffRecord.self, forKey: .diff)
        progress = try c.decodeIfPresent([StepProgress].self, forKey: .progress) ?? []
        isImplicit = try c.decodeIfPresent(Bool.self, forKey: .isImplicit) ?? false
        planId = try c.decodeIfPresent(String.self, forKey: .planId)
        isSuperseded = try c.decodeIfPresent(Bool.self, forKey: .isSuperseded) ?? false
    }
}

/// The owner answered an Ask of a plan whose approval had already expired (the daemon refuses it
/// with a generic `policy_denied`). Kept apart from `lastError`, which any later event clears.
public struct ExpiredApprovalNotice: Codable, Equatable, Sendable {
    public var planId: String
    public var approvalId: String
    /// The plan's goal, so "propose again" re-proposes the same work.
    public var goal: String

    public init(planId: String, approvalId: String, goal: String = "") {
        self.planId = planId
        self.approvalId = approvalId
        self.goal = goal
    }
}

public struct PendingAsk: Equatable, Identifiable, Sendable {
    public let id: String
    public let summary: String
    public let runID: String
    public let stepID: String
    public let revision: Revision
}

public struct LocalizedKCPError: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var kind: ErrorKind
    public var currentRev: Revision?
    public var copy: HebrewErrorCopy

    public init(
        id: String = UUID().uuidString,
        kind: ErrorKind,
        currentRev: Revision? = nil,
        copy: HebrewErrorCopy? = nil
    ) {
        self.id = id
        self.kind = kind
        self.currentRev = currentRev
        self.copy = copy ?? HebrewCatalog.errorCopy(for: kind)
    }

    public init(from response: ErrorResponse) {
        self.init(
            id: response.id.isEmpty ? UUID().uuidString : response.id,
            kind: response.error.data.kind,
            currentRev: response.error.data.current_rev
        )
    }
}

/// Pure, deterministic client-side projection of the daemon's KCP event stream.
/// The daemon owns all state; `apply(_:)` folds committed events idempotently by `seq`.
public struct KnoblerSessionState: Codable, Equatable, Sendable {
    public var projects: [ProjectRecord]
    public var selectedProjectId: ProjectId?
    public var conversations: [ConversationRecord]
    public var selectedConversationId: String?
    public var proposals: [PlanProposal]
    public var runs: [RunRecord]
    public var history: [Event]
    public var lastSeq: SequenceNumber
    /// Highest observed revision, retained for legacy views. Commands use `revisionsByEntity`.
    public var currentRev: Revision
    /// The daemon's optimistic-concurrency cursor for each individual entity.
    public var revisionsByEntity: [String: Revision]
    public var lastError: LocalizedKCPError?
    /// Set when an Ask was refused because its plan approval expired; cleared by a new proposal.
    public var expiredApproval: ExpiredApprovalNotice?

    public init(
        projects: [ProjectRecord] = [],
        selectedProjectId: ProjectId? = nil,
        conversations: [ConversationRecord] = [],
        selectedConversationId: String? = nil,
        proposals: [PlanProposal] = [],
        runs: [RunRecord] = [],
        history: [Event] = [],
        lastSeq: SequenceNumber = 0,
        currentRev: Revision = 0,
        revisionsByEntity: [String: Revision] = [:],
        lastError: LocalizedKCPError? = nil,
        expiredApproval: ExpiredApprovalNotice? = nil
    ) {
        self.expiredApproval = expiredApproval
        self.projects = projects
        self.selectedProjectId = selectedProjectId
        self.conversations = conversations
        self.selectedConversationId = selectedConversationId
        self.proposals = proposals
        self.runs = runs
        self.history = history
        self.lastSeq = lastSeq
        self.currentRev = currentRev
        self.revisionsByEntity = revisionsByEntity
        self.lastError = lastError
    }

    private enum CodingKeys: String, CodingKey {
        case projects, selectedProjectId, conversations, selectedConversationId, proposals, runs
        case history, lastSeq, currentRev, revisionsByEntity, lastError, expiredApproval
    }

    /// Decodes pre-T102 session files and reconstructs entity cursors from their event history.
    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        projects = try container.decodeIfPresent([ProjectRecord].self, forKey: .projects) ?? []
        selectedProjectId = try container.decodeIfPresent(ProjectId.self, forKey: .selectedProjectId)
        conversations = try container.decodeIfPresent([ConversationRecord].self, forKey: .conversations) ?? []
        selectedConversationId = try container.decodeIfPresent(String.self, forKey: .selectedConversationId)
        proposals = try container.decodeIfPresent([PlanProposal].self, forKey: .proposals) ?? []
        runs = try container.decodeIfPresent([RunRecord].self, forKey: .runs) ?? []
        history = try container.decodeIfPresent([Event].self, forKey: .history) ?? []
        lastSeq = try container.decodeIfPresent(SequenceNumber.self, forKey: .lastSeq) ?? 0
        currentRev = try container.decodeIfPresent(Revision.self, forKey: .currentRev) ?? 0
        revisionsByEntity = try container.decodeIfPresent([String: Revision].self, forKey: .revisionsByEntity) ?? [:]
        lastError = try container.decodeIfPresent(LocalizedKCPError.self, forKey: .lastError)
        expiredApproval = try container.decodeIfPresent(ExpiredApprovalNotice.self, forKey: .expiredApproval)
        if revisionsByEntity.isEmpty {
            for event in history {
                revisionsByEntity[event.entity] = max(revisionsByEntity[event.entity] ?? 0, event.rev)
            }
            for project in projects {
                revisionsByEntity[project.id] = max(revisionsByEntity[project.id] ?? 0, project.rev)
            }
            for proposal in proposals {
                revisionsByEntity[proposal.id] = max(revisionsByEntity[proposal.id] ?? 0, proposal.rev)
            }
        }
    }

    public var activeProject: ProjectRecord? {
        guard let selectedProjectId else { return projects.first }
        return projects.first { $0.id == selectedProjectId }
    }

    public var activeConversation: ConversationRecord? {
        if let selectedConversationId,
           let match = conversations.first(where: { $0.id == selectedConversationId }) {
            return match
        }
        if let selectedProjectId {
            return conversations.last(where: { $0.projectId == selectedProjectId })
        }
        return conversations.last
    }

    public var latestProposal: PlanProposal? {
        if let selectedProjectId {
            return proposals.last(where: { $0.projectId == selectedProjectId })
        }
        return proposals.last
    }

    public var activeRun: RunRecord? {
        if let selectedProjectId {
            return runs.last(where: { $0.projectId == selectedProjectId })
        }
        return runs.last
    }

    public var planRun: RunRecord? {
        guard let plan = latestProposal else { return nil }
        // A revision that was only proposed has not run: the previous revision's run is not its state.
        guard plan.state != .proposed else { return nil }
        return runs.last(where: { $0.projectId == plan.projectId && $0.planId == plan.id && !$0.isSuperseded })
            ?? (usesLegacyProjectWideRevision || stoppedRun != nil ? activeRun.flatMap { $0.isSuperseded ? nil : $0 } : nil)
    }

    public var latestDiff: DiffRecord? {
        let projectId = selectedProjectId ?? activeProject?.id ?? activeRun?.projectId
        return runs.filter { $0.projectId == projectId }.compactMap(\.diff).max { $0.seq < $1.seq }
    }

    public var stoppedRun: RunRecord? {
        let projectId = selectedProjectId ?? activeProject?.id ?? activeRun?.projectId
        guard let event = history.last(where: {
            $0.project_id == projectId && ($0.kind == "run.stopped" || $0.kind == "run.resumed")
        }), event.kind == "run.stopped" else { return nil }
        return runs.last { $0.projectId == projectId && $0.id == event.entity }
    }

    public var pendingAsks: [PendingAsk] {
        let projectId = selectedProjectId ?? activeProject?.id
        var pending: [PendingAsk] = []
        for event in history where event.project_id == projectId {
            guard event.kind == "approval.requested" || event.kind == "approval.answered",
                  let payload = event.payload, let id = payload["approval_id"]?.stringValue else { continue }
            pending.removeAll { $0.id == id }
            if event.kind == "approval.requested" {
                pending.append(PendingAsk(id: id, summary: payload["summary"]?.stringValue ?? "",
                                          runID: payload["run"]?.stringValue ?? event.entity,
                                          stepID: payload["step"]?.stringValue ?? "", revision: event.rev))
            }
        }
        return pending
    }

    /// The daemon reports expiry as policy_denied. Match the Ask to the approval
    /// that dispatched it so a newer approval of the same plan cannot mask expiry.
    public func expiredApprovalNotice(forAsk askId: String, now: Date) -> ExpiredApprovalNotice? {
        guard let requested = history.last(where: {
            $0.kind == "approval.requested" && $0.payload?["approval_id"]?.stringValue == askId
                && (selectedProjectId == nil || $0.project_id == selectedProjectId)
        }), let planId = requested.payload?["plan_id"]?.stringValue ?? requested.payload?["run"]?.stringValue
        else { return nil }

        let planKey = requested.payload?["plan_key"]?.stringValue
        let approval = history.last { event in
            guard event.seq < requested.seq, event.project_id == requested.project_id,
                  event.kind == "plan.approved", event.entity == planId else { return false }
            guard let planKey, let revision = event.payload?["approved_rev"]?.uint64Value else { return true }
            return planKey == "\(planId)@\(revision)"
        }
        guard let approval, let expiry = approval.payload?["expires_at"]?.uint64Value,
              now.timeIntervalSince1970 >= Double(expiry) else { return nil }
        let proposal = history.last {
            $0.seq < approval.seq && $0.project_id == requested.project_id && $0.entity == planId
                && ($0.kind == "plan.proposed" || $0.kind == "plan.revised")
        }
        let goal = approval.payload?["goal"]?.stringValue ?? proposal?.payload?["goal"]?.stringValue ?? ""
        return ExpiredApprovalNotice(planId: planId, approvalId: askId, goal: goal)
    }

    /// The original T25 owner fixture models one project-wide revision. T99's real daemon uses
    /// per-entity revisions and identifies itself with `project.created`; keep the old fixture
    /// working without letting its compatibility mode leak into real daemon commands.
    public var usesLegacyProjectWideRevision: Bool {
        history.contains { $0.kind == "project.opened" }
            && !history.contains { $0.kind == "project.created" || $0.kind == "project.updated" }
    }

    public func expectedRevision(forEntity entity: String) -> Revision {
        usesLegacyProjectWideRevision ? currentRev : (revisionsByEntity[entity] ?? 0)
    }

    public mutating func recordCurrentRevision(_ revision: Revision, forEntity entity: String) {
        revisionsByEntity[entity] = max(revisionsByEntity[entity] ?? 0, revision)
        currentRev = max(currentRev, revision)
    }

    /// Records the owner's prompt after the daemon accepted `conversation.send` (preserving exact bytes).
    public mutating func recordAcceptedOwnerMessage(
        text: String,
        causationOpId: OperationId,
        at: String,
        conversationId requestedConversationId: String? = nil,
        projectId: ProjectId? = nil,
        model: String = "sim"
    ) {
        guard let conversationId = requestedConversationId ?? activeConversation?.id else { return }
        let index: Int
        if let existing = conversations.firstIndex(where: { $0.id == conversationId }) {
            index = existing
        } else {
            conversations.append(ConversationRecord(
                id: conversationId,
                projectId: projectId ?? activeProject?.id ?? "demo",
                model: model,
                createdAt: at
            ))
            index = conversations.count - 1
        }
        selectedConversationId = conversationId
        if conversations[index].messages.contains(where: { $0.role == .owner && $0.causationOpId == causationOpId }) {
            return
        }
        let message = ChatMessage(
            id: "owner-\(causationOpId)",
            conversationId: conversationId,
            role: .owner,
            text: text,
            at: at,
            seq: nil,
            causationOpId: causationOpId
        )
        // The daemon may deliver `conversation.answered` before the RPC response is processed.
        // Keep the accepted owner prompt before its answer regardless of that arrival order.
        if let answerIndex = conversations[index].messages.firstIndex(where: {
            $0.role == .manager
                && ($0.causationOpId == causationOpId || $0.causationOpId == "\(causationOpId):answered")
        }) {
            conversations[index].messages.insert(message, at: answerIndex)
        } else {
            conversations[index].messages.append(message)
        }
    }

    /// Drops everything projected from one project's event log, keeping the known-project list.
    /// Entity ids (`plan-1`, `conversation:plan-1`, `run-1`) are scoped per project by the daemon,
    /// so state from two projects must never be folded together: the caller replays from seq 0.
    mutating func resetProjectProjection() {
        self = KnoblerSessionState(projects: projects, selectedProjectId: selectedProjectId)
    }

    /// Folds a committed KCP `Event` into state. Deduplicates by `seq`.
    @discardableResult
    public mutating func apply(_ event: Event) -> Bool {
        if history.contains(where: { $0.seq == event.seq }) {
            return false
        }
        history.append(event)
        history.sort { $0.seq < $1.seq }
        lastSeq = max(lastSeq, event.seq)
        recordCurrentRevision(event.rev, forEntity: event.entity)
        lastError = nil

        let payload = event.payload ?? [:]

        switch event.kind {
        case "project.created", "project.opened", "project.updated":
            let name = payload["name"]?.stringValue ?? event.project_id
            let root = payload["root"]?.stringValue ?? ""
            let record = ProjectRecord(id: event.project_id, name: name, root: root, rev: event.rev)
            if let index = projects.firstIndex(where: { $0.id == event.project_id }) {
                projects[index] = record
            } else {
                projects.append(record)
            }
            selectedProjectId = event.project_id
            selectedConversationId = conversations.last(where: { $0.projectId == event.project_id })?.id

        case "conversation.created":
            let locale = payload["locale"]?.stringValue ?? "he"
            let model = payload["model"]?.stringValue ?? "sim"
            if !conversations.contains(where: { $0.id == event.entity }) {
                let record = ConversationRecord(
                    id: event.entity,
                    projectId: event.project_id,
                    locale: locale,
                    model: model,
                    createdAt: event.at,
                    messages: []
                )
                conversations.append(record)
            }
            selectedConversationId = event.entity

        case "conversation.answered":
            let text = payload["text"]?.stringValue ?? payload["presentation"]?.stringValue ?? ""
            let convIndex: Int
            if let existing = conversations.firstIndex(where: { $0.id == event.entity }) {
                convIndex = existing
            } else {
                conversations.append(ConversationRecord(id: event.entity, projectId: event.project_id, createdAt: event.at))
                convIndex = conversations.count - 1
            }
            selectedConversationId = event.entity
            let message = ChatMessage(
                id: "event-\(event.seq)",
                conversationId: event.entity,
                role: .manager,
                text: text,
                at: event.at,
                seq: event.seq,
                causationOpId: event.causation_op_id
            )
            conversations[convIndex].messages.append(message)

        case "plan.proposed":
            // `conversation.send` commits the exact owner prompt as `source_text`. Replaying
            // this event on a fresh client must restore both sides of the conversation (CORE-01),
            // not only the manager's separate `conversation.answered` event.
            if let sourceText = payload["source_text"]?.stringValue {
                recordAcceptedOwnerMessage(
                    text: sourceText,
                    causationOpId: event.causation_op_id,
                    at: event.at,
                    conversationId: "conversation:\(event.entity)",
                    projectId: event.project_id
                )
            }
            let state = payload["state"]?.stringValue.flatMap(TaskState.init(rawValue:)) ?? .proposed
            let paths = payload["paths"]?.arrayValue?.compactMap(\.stringValue) ?? []
            let specialists = payload["specialists"]?.arrayValue?.compactMap(\.stringValue) ?? []
            var dependencies: [String: [String]] = [:]
            if let depObj = payload["dependencies"]?.objectValue {
                for (key, value) in depObj {
                    dependencies[key] = value.arrayValue?.compactMap(\.stringValue) ?? []
                }
            }
            let evidence = payload["expected_evidence"]?.arrayValue?.compactMap(\.stringValue) ?? []
            let budget = payload["budget_usd"]?.intValue ?? 0
            let digest = payload["digest"]?.stringValue ?? payload["plan_digest"]?.stringValue ?? ""
            let planText = payload["presentation"]?.stringValue ?? payload["text"]?.stringValue ?? ""
            let planSteps: [PlanStepInfo] = (payload["steps"]?.arrayValue ?? []).compactMap { value in
                guard let object = value.objectValue, let id = object["id"]?.stringValue else { return nil }
                return PlanStepInfo(id: id, title: object["title"]?.stringValue ?? id)
            }
            let proposal = PlanProposal(
                id: event.entity,
                projectId: event.project_id,
                state: state,
                rev: event.rev,
                approvedRev: nil,
                paths: paths,
                specialists: specialists,
                dependencies: dependencies,
                expectedEvidence: evidence,
                budgetUSD: budget,
                digest: digest,
                goal: payload["goal"]?.stringValue ?? "",
                executor: payload["executor"]?.stringValue ?? "",
                networkText: Self.planLine("רשת", in: planText),
                budgetText: Self.planLine("תקציב", in: planText),
                steps: planSteps
            )
            if let index = proposals.firstIndex(where: { $0.id == event.entity }) {
                proposals[index] = proposal
            } else {
                proposals.append(proposal)
            }
            // The earlier revision's run stays in history (diff, Activity) but no longer speaks for this plan.
            for index in runs.indices where runs[index].projectId == event.project_id && runs[index].planId == event.entity {
                runs[index].isSuperseded = true
            }
            if expiredApproval?.planId == event.entity { expiredApproval = nil }

        case "plan.approved":
            let state = payload["state"]?.stringValue.flatMap(TaskState.init(rawValue:)) ?? .approved
            let approvedRev = payload["approved_rev"]?.uint64Value
            let digest = payload["digest"]?.stringValue ?? payload["plan_digest"]?.stringValue
            if let index = proposals.firstIndex(where: { $0.id == event.entity }) {
                proposals[index].state = state
                proposals[index].rev = event.rev
                proposals[index].approvedRev = approvedRev
                if let digest { proposals[index].digest = digest }
            } else {
                proposals.append(PlanProposal(
                    id: event.entity,
                    projectId: event.project_id,
                    state: state,
                    rev: event.rev,
                    approvedRev: approvedRev,
                    digest: digest ?? ""
                ))
            }

        case "plan.rejected":
            if let index = proposals.firstIndex(where: { $0.id == event.entity }) {
                proposals[index].state = .failed
                proposals[index].rev = event.rev
            }

        case "run.started":
            let state = payload["state"]?.stringValue.flatMap(TaskState.init(rawValue:)) ?? .running
            var run = runs.last(where: { $0.projectId == event.project_id && $0.id == event.entity })
                ?? RunRecord(id: event.entity, projectId: event.project_id, state: state)
            if let implicit = runs.lastIndex(where: { $0.projectId == event.project_id && $0.isImplicit }) {
                let previousDiff = run.diff
                run = runs.remove(at: implicit)
                run.diff = run.diff ?? previousDiff
            }
            if run.isSuperseded {
                // The same run entity starts again for a newer plan revision: nothing carries over
                // except the last diff, which stays viewable until the new run replaces it.
                let previousDiff = run.diff
                let current = proposals.last { $0.projectId == event.project_id && $0.state != .proposed }
                run = RunRecord(id: event.entity, projectId: event.project_id, state: state, planId: current?.id)
                run.diff = previousDiff
            }
            runs.removeAll { $0.projectId == event.project_id && $0.id == event.entity }
            run.id = event.entity
            run.isImplicit = false
            run.state = state
            run.workPreserved = false
            runs.append(run)
            recomputeRunState(at: runs.count - 1)

        case "step.started":
            let runIndex = ensureRunIndex(forProject: event.project_id, planId: payload["plan_id"]?.stringValue)
            setProgress(StepProgress(id: payload["step"]?.stringValue ?? event.entity, state: .running), run: runIndex)
            recomputeRunState(at: runIndex)

        case "step.failed":
            let runIndex = ensureRunIndex(forProject: event.project_id, planId: payload["plan_id"]?.stringValue)
            setProgress(
                StepProgress(
                    id: payload["step"]?.stringValue ?? event.entity,
                    state: .failed,
                    reason: payload["reason"]?.stringValue
                ),
                run: runIndex
            )
            recomputeRunState(at: runIndex)

        case "step.completed":
            let completedStepId = payload["step"]?.stringValue ?? event.entity
            // The approval journal can also report a terminal lane for the Ask.
            // Its event carries no commit and must leave the landed step intact.
            if payload["approval_id"] != nil && payload["commit"] == nil { break }
            let completedRun = ensureRunIndex(forProject: event.project_id, planId: payload["plan_id"]?.stringValue)
            setProgress(
                StepProgress(id: completedStepId, state: .done, commit: payload["commit"]?.stringValue),
                run: completedRun
            )
            let step = StepRecord(
                id: "step-\(event.seq)",
                entity: event.entity,
                worker: payload["worker"]?.stringValue ?? "worker",
                worktree: payload["worktree"]?.stringValue ?? "",
                evidence: payload["evidence"]?.stringValue ?? "",
                seq: event.seq
            )
            runs[completedRun].steps.append(step)
            let branch = payload["branch"]?.stringValue
            if let diff = payload["diff"]?.stringValue {
                runs[completedRun].diff = DiffRecord(
                    id: "diff-\(event.seq)", entity: event.entity, reviewer: step.worker,
                    unifiedDiff: diff, seq: event.seq, branch: branch
                )
            }
            if let branch, let commit = payload["commit"]?.stringValue,
               let conversation = conversations.lastIndex(where: {
                   $0.projectId == event.project_id && $0.id == "conversation:\(payload["plan_id"]?.stringValue ?? "")"
               }) ?? conversations.lastIndex(where: { $0.projectId == event.project_id }) {
                let title = proposals.first { $0.projectId == event.project_id && $0.id == payload["plan_id"]?.stringValue }?
                    .steps.first { $0.id == completedStepId }?.title ?? completedStepId
                conversations[conversation].messages.append(ChatMessage(
                    id: "event-\(event.seq)", conversationId: conversations[conversation].id,
                    role: .manager, text: "הצעד \(title) הושלם בענף \(branch) עם הקומיט \(commit).",
                    at: event.at, seq: event.seq, causationOpId: event.causation_op_id
                ))
            }
            recomputeRunState(at: completedRun)

        case "step.reviewed":
            let state = payload["state"]?.stringValue.flatMap(TaskState.init(rawValue:)) ?? .verifying
            let reviewer = payload["reviewer"]?.stringValue ?? "reviewer"
            let diffText = payload["diff"]?.stringValue ?? ""
            var checkResult: DiffCheckResult?
            if let checkObj = payload["check"]?.objectValue,
               let cmd = checkObj["command"]?.stringValue,
               let exitCode = checkObj["exit_code"]?.intValue {
                checkResult = DiffCheckResult(command: cmd, exitCode: exitCode)
            }
            let diffRecord = DiffRecord(
                id: "diff-\(event.seq)",
                entity: event.entity,
                reviewer: reviewer,
                unifiedDiff: diffText,
                check: checkResult,
                seq: event.seq
            )
            let runIndex = ensureRunIndex(forProject: event.project_id, planId: payload["plan_id"]?.stringValue)
            runs[runIndex].state = state
            runs[runIndex].diff = diffRecord

        case "run.stopped", "run.resumed":
            let stopped = event.kind == "run.stopped"
            let state: TaskState = stopped ? .stopped : .running
            let preserved = stopped && (payload["work_preserved"]?.boolValue ?? true)
            if let index = runs.lastIndex(where: { $0.projectId == event.project_id && $0.id == event.entity }) {
                runs[index].state = state
                runs[index].workPreserved = preserved
                if !stopped { recomputeRunState(at: index) }
            } else if let index = runs.lastIndex(where: { $0.projectId == event.project_id && $0.isImplicit }) {
                runs[index].id = event.entity
                runs[index].isImplicit = false
                runs[index].state = state
                runs[index].workPreserved = preserved
                if !stopped { recomputeRunState(at: index) }
            } else {
                runs.append(RunRecord(id: event.entity, projectId: event.project_id, state: state, workPreserved: preserved))
            }

        default:
            break
        }

        return true
    }

    private mutating func ensureRunIndex(forProject projectId: ProjectId, planId: String?) -> Int {
        if let index = runs.lastIndex(where: { $0.projectId == projectId }) {
            if !runs[index].isSuperseded && (planId == nil || runs[index].planId == planId ||
                (runs[index].planId == nil && runs[index].state == .running)) {
                runs[index].planId = planId ?? runs[index].planId
                return index
            }
        }
        runs.append(RunRecord(id: "run-implicit-\(projectId)", projectId: projectId, state: .running,
                              isImplicit: true, planId: planId))
        return runs.count - 1
    }

    private mutating func setProgress(_ progress: StepProgress, run index: Int) {
        if let existing = runs[index].progress.firstIndex(where: { $0.id == progress.id }) {
            runs[index].progress[existing] = progress
        } else {
            runs[index].progress.append(progress)
        }
    }

    /// `done` once every step of the project's plan has landed; `failed` once one step failed.
    private mutating func recomputeRunState(at index: Int) {
        guard runs[index].state == .running || runs[index].state == .done || runs[index].state == .failed else { return }
        let run = runs[index]
        if run.progress.contains(where: { $0.state == .failed }) {
            runs[index].state = .failed
            return
        }
        let planned = proposals.last(where: { $0.projectId == run.projectId && (run.planId == nil || $0.id == run.planId) })?.steps.map(\.id) ?? []
        let done = Set(run.progress.filter { $0.state == .done }.map(\.id))
        if !planned.isEmpty, planned.allSatisfy(done.contains) {
            runs[index].state = .done
        } else if run.state == .done {
            runs[index].state = .running
        }
    }

    /// The text after `label:` on the line of a plan presentation that starts with it.
    static func planLine(_ label: String, in text: String) -> String {
        for line in text.split(separator: "\n") where line.hasPrefix("\(label):") {
            return line.dropFirst(label.count + 1).trimmingCharacters(in: .whitespaces)
        }
        return ""
    }
}
