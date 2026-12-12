import Foundation
import KnoblerKit

/// Where the Activity module sends KCP commands. `KCPClient` conforms; tests and previews use a recorder.
public protocol ActivityCommandSending: Sendable {
    func sendActivityCommand(
        method: CommandMethod, projectId: ProjectId, expectedRev: Revision,
        step: String?, changes: JSONObject?, payload: JSONObject?
    ) async throws -> SuccessResponse
}

extension KCPClient: ActivityCommandSending {
    public func sendActivityCommand(
        method: CommandMethod, projectId: ProjectId, expectedRev: Revision,
        step: String?, changes: JSONObject?, payload: JSONObject?
    ) async throws -> SuccessResponse {
        try await sendCommand(method: method, projectId: projectId, expectedRev: expectedRev,
                              step: step, changes: changes, payload: payload)
    }
}

public struct ActivityForkChanges: Equatable, Sendable {
    public var instruction: String?
    public var provider: String?
    public var model: String?

    public init(instruction: String? = nil, provider: String? = nil, model: String? = nil) {
        self.instruction = instruction
        self.provider = provider
        self.model = model
    }

    public var isEmpty: Bool { instruction == nil && provider == nil && model == nil }

    var json: JSONObject {
        var object: JSONObject = [:]
        if let instruction { object["instruction"] = .string(instruction) }
        if let provider { object["provider"] = .string(provider) }
        if let model { object["model"] = .string(model) }
        return object
    }
}

public enum ActivityCommandError: Error, Equatable, Sendable {
    case noSender
    case noProject
    case unknownStep
    case emptyFork
}

/// One store behind every Activity view. Events enter through `ingest`; commands leave through the sender.
@MainActor
public final class ActivityStore: ObservableObject {
    @Published public private(set) var projection = ActivityProjection()
    @Published public var selectedRunID: String?
    /// Catalog copy for the last command failure. `lastError` is the Hebrew text the views show.
    @Published public private(set) var commandError: LocalizedKCPError?
    public private(set) var journal: [Event] = []
    private var sender: (any ActivityCommandSending)?
    /// The clock that decides whether an approval has expired. Replaceable in tests.
    var now: @Sendable () -> Date = { Date() }

    public init(sender: (any ActivityCommandSending)? = nil) {
        self.sender = sender
    }

    public func attach(sender: any ActivityCommandSending) {
        self.sender = sender
    }

    /// Merges events into the journal (deduplicated by `seq`) and rebuilds the projection.
    public func ingest(_ events: [Event]) {
        var known = Set(journal.map(\.seq))
        let fresh = events.filter { known.insert($0.seq).inserted }
        guard !fresh.isEmpty else { return }
        journal.append(contentsOf: fresh)
        journal.sort { $0.seq < $1.seq }
        projection = ActivityProjection(journal: journal)
        if selectedRunID == nil || projection.runs.contains(where: { $0.id == selectedRunID }) == false {
            selectedRunID = projection.runs.first?.id
        }
    }

    func showProject(_ projectID: ProjectId?, history: [Event]) {
        let events = history.filter { $0.project_id == projectID }
        if projection.projectID != projectID {
            journal = []
            projection = ActivityProjection()
            selectedRunID = nil
            commandError = nil
        }
        ingest(events)
    }

    /// Hebrew happened / preserved / next for `commandError`. Nil when the last command succeeded.
    public var lastError: String? { commandError?.copy.combinedText }

    public func clearError() { commandError = nil }

    /// Runs a command and keeps its Hebrew catalog message when it throws.
    public func perform(_ action: () async throws -> Void) async {
        do {
            try await action()
        } catch {
            if commandError == nil { commandError = Self.localized(error) }
        }
    }

    public func ingest(_ event: Event) { ingest([event]) }

    public func consume(_ stream: AsyncStream<Event>) async {
        for await event in stream { ingest(event) }
    }

    // MARK: Commands

    @discardableResult
    public func rewind(stepKey: String) async throws -> SuccessResponse {
        let step = try requireStep(stepKey)
        return try await send("run.rewind", step: step.stepID,
                              changes: nil, payload: ["run": .string(step.runID)])
    }

    @discardableResult
    public func fork(stepKey: String, changes: ActivityForkChanges) async throws -> SuccessResponse {
        guard !changes.isEmpty else { throw record(ActivityCommandError.emptyFork) }
        let step = try requireStep(stepKey)
        return try await send("run.fork", step: step.stepID,
                              changes: changes.json, payload: ["run": .string(step.runID)])
    }

    @discardableResult
    public func answerApproval(id: String, approve: Bool) async throws -> SuccessResponse {
        guard let approval = projection.approvals.first(where: { $0.id == id }) else {
            throw record(ActivityCommandError.unknownStep)
        }
        return try await send("approval.answer", step: approval.stepID, changes: nil, payload: [
            "approval_id": .string(id), "run": .string(approval.runID),
            "decision": .string(approve ? "approve" : "deny"),
        ])
    }

    private func requireStep(_ key: String) throws -> ActivityStep {
        guard let step = projection.step(key) else { throw record(ActivityCommandError.unknownStep) }
        return step
    }

    private func send(_ method: CommandMethod, step: String?, changes: JSONObject?, payload: JSONObject?) async throws -> SuccessResponse {
        guard let sender else { throw record(ActivityCommandError.noSender) }
        guard let project = projection.projectID else { throw record(ActivityCommandError.noProject) }
        commandError = nil
        do {
            return try await sender.sendActivityCommand(
                method: method, projectId: project, expectedRev: projection.lastRev,
                step: step, changes: changes, payload: payload)
        } catch {
            if method == "approval.answer", case KCPClientError.rpcError(let response) = error,
               response.error.data.kind == .policyDenied, payload?["decision"]?.stringValue == "approve",
               isApprovalExpired(payload?["approval_id"]?.stringValue) {
                // The daemon's refusal is a generic `policy_denied`; the journal says the approval ended.
                commandError = LocalizedKCPError(kind: .policyDenied, copy: HebrewCatalog.UI.approvalExpired)
                throw error
            }
            throw record(error)
        }
    }

    /// True when the plan an Ask belongs to was approved with an `expires_at` that has passed.
    func isApprovalExpired(_ approvalID: String?) -> Bool {
        guard let approvalID else { return false }
        var state = KnoblerSessionState()
        state.history = journal
        return state.expiredApprovalNotice(forAsk: approvalID, now: now()) != nil
    }

    @discardableResult
    private func record<E: Error>(_ error: E) -> E {
        commandError = Self.localized(error)
        return error
    }

    /// Maps a transport or command failure onto the Hebrew catalog. The surface never shows the English case name.
    private static func localized(_ error: Error) -> LocalizedKCPError {
        if let client = error as? KCPClientError {
            switch client {
            case .notConnected:
                return LocalizedKCPError(kind: .providerUnavailable)
            case .rpcError(let response):
                return LocalizedKCPError(from: response)
            case .transportError(_), .cancelled:
                return LocalizedKCPError(kind: .outcomeUnknown)
            }
        }
        if let command = error as? ActivityCommandError {
            switch command {
            case .noSender:
                return LocalizedKCPError(kind: .providerUnavailable)
            case .noProject, .unknownStep, .emptyFork:
                return LocalizedKCPError(kind: .invalid)
            }
        }
        return LocalizedKCPError(kind: .invalid)
    }
}
