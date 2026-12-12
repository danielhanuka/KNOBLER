import Combine
import Foundation

/// Keyboard-only navigation & workflow commands (layout-independent: works with Hebrew or English layout active).
public enum KeyboardCommand: Equatable, Sendable {
    case selectModule(String)
    case openProjectPicker
    case openProject(ProjectId)
    case createConversation
    case focusComposer
    case sendDraftMessage
    case proposePlan
    case approvePlan
    case rejectPlan(reason: String)
    case startRun
    case emergencyStop
    case openHistory
    case openDiff
    case dismissError
}

/// Main-actor state controller shared by Mac and iPhone clients.
/// Sends KCP commands and updates views strictly from committed events and persisted projections.
@MainActor
public final class ManagerController: ObservableObject {
    @Published public private(set) var state: KnoblerSessionState
    @Published public private(set) var isConnected: Bool = false
    @Published public private(set) var isBusy: Bool = false
    @Published public var draftMessage: String = ""
    @Published public var historySearchQuery: String = ""
    @Published public var selectedModuleID: String = "chat"
    @Published public var isProjectPickerPresented: Bool = false
    @Published public var composerFocusNonce: Int = 0
    /// Model used for a newly created conversation. T101 can replace the eligible list without
    /// changing the chat view; the existing T99 owner flow uses the local `sim` adapter.
    @Published public var selectedSessionModel: String = "sim"
    @Published public var availableSessionModels: [String] = ["sim"]
    /// Every project the daemon lists (T114 `project.list`), refreshed on connect and after a change.
    @Published public private(set) var daemonProjects: [ProjectRecord] = []

    /// Names of the models an eligible adapter can serve (a bare `ollama` is refused by the
    /// daemon, which needs `ollama:<model>`). Replaceable in tests; best effort, never an error.
    public var modelDiscovery: @Sendable (_ adapter: String) async -> [String] = LocalModelDiscovery.installedModels

    private let persistence: any SessionPersistenceStore
    private var client: KCPClient?
    private var eventPumpTask: Task<Void, Never>?
    /// Set once the projection was rebuilt for one project; late events of another are dropped.
    private var boundProjectId: ProjectId?
    private var revisionWaiters: [(entity: String?, target: Revision, continuation: CheckedContinuation<Void, Never>)] = []
    private var answerWaiters: [(conversationId: String, opId: OperationId, continuation: CheckedContinuation<Void, Never>)] = []

    /// The clock that decides whether an approval has expired. Replaceable in tests.
    public var now: @Sendable () -> Date = { Date() }

    public init(persistence: any SessionPersistenceStore = InMemorySessionPersistence()) {
        self.persistence = persistence
        if let loaded = try? persistence.load() {
            self.state = loaded
        } else {
            self.state = KnoblerSessionState()
        }
        // An error is about one command in one session. A dismissed or stale one is never restored.
        self.state.lastError = nil
    }

    // MARK: - Connection & Sync

    public func connect(endpoint: KCPEndpoint, projectId: ProjectId = "demo") async throws {
        let newClient = try KCPClient(endpoint: endpoint)
        try await connect(client: newClient, projectId: projectId)
    }

    public func connect(client newClient: KCPClient, projectId: ProjectId = "demo") async throws {
        await disconnect()
        try await newClient.connect()
        self.client = newClient
        self.isConnected = true

        self.eventPumpTask = Task { [weak self] in
            guard let self else { return }
            for await event in newClient.events {
                self.handleIncomingEvent(event)
            }
            self.handleStreamEnded()
        }

        state.lastError = nil
        // The daemon owns the project list (CORE-01). A daemon without `project.list` (an older
        // mock) falls back to the persisted selection and the caller's project id.
        let listed = try? await newClient.listProjects()
        await refreshModels()
        if let listed {
            daemonProjects = listed
            let known = Set(listed.map(\.id))
            if let selected = state.selectedProjectId, known.contains(selected) {
                // Relaunch: rebuild the project's plan, run and conversation from the daemon.
                do {
                    try await rebuildProjectFromDaemon(projectId: selected)
                } catch let error as KCPClientError {
                    recordClientError(error, entity: selected)
                    throw error
                }
            } else {
                if state.selectedProjectId != nil { state.resetProjectProjection(); state.selectedProjectId = nil }
                persistSilently()
            }
            return
        }

        // Subscribe from last persisted sequence number so relaunched clients catch up without gaps.
        let subscribedProjectId = state.selectedProjectId ?? projectId
        do {
            _ = try await newClient.subscribe(
                projectId: subscribedProjectId,
                expectedRev: state.expectedRevision(forEntity: subscribedProjectId),
                fromSeq: state.lastSeq
            )
        } catch let error as KCPClientError {
            recordClientError(error, entity: subscribedProjectId)
            throw error
        }
    }

    /// Re-reads the daemon's project list (the sheet shows it).
    public func refreshProjects() async {
        guard let client, let listed = try? await client.listProjects() else { return }
        daemonProjects = listed
    }

    /// Reads the eligible adapters and the stored choice; the picker offers exactly those.
    public func refreshModels() async {
        guard let client, let offer = try? await client.listModels() else { return }
        var offered: [String] = []
        for entry in offer.models {
            if entry.contains(":") || entry == "sim" { offered.append(entry); continue }
            let named = await modelDiscovery(entry)
            offered.append(contentsOf: named.isEmpty ? [entry] : named.map { "\(entry):\($0)" })
        }
        let models = offered.reduce(into: [String]()) { if !$1.isEmpty, !$0.contains($1) { $0.append($1) } }
        // The picker shows what the daemon stores. The daemon cannot go back to `sim` once it
        // stores another choice (`local.adapter.select` has no clear), so `sim` is offered only
        // while nothing is stored, and the stored choice is always listed and selected.
        if let stored = offer.selectedLabel {
            availableSessionModels = [stored] + models.filter { $0 != "sim" && $0 != stored }
            selectedSessionModel = stored
        } else {
            availableSessionModels = models
            selectedSessionModel = models.contains("sim") ? "sim" : (models.first ?? "sim")
        }
    }

    /// Picks a model and stores the choice in the daemon, so a relaunch or another client sees it.
    public func chooseSessionModel(_ model: String) async throws {
        // `sim` is not a daemon adapter: it is only the default while nothing is stored.
        // Re-read the daemon first: another client may have stored a choice since we connected.
        if model == "sim" {
            await refreshModels()
            guard availableSessionModels.contains("sim") else { return }
        }
        let previous = selectedSessionModel
        selectedSessionModel = model
        guard let client, model != "sim" else { return }
        let (adapter, name) = model.split(separator: ":", maxSplits: 1).map(String.init).enumerated()
            .reduce(into: ("", Optional<String>.none)) { acc, item in
                if item.offset == 0 { acc.0 = item.element } else { acc.1 = item.element }
            }
        var payload: JSONObject = ["adapter": .string(adapter)]
        if let name { payload["model"] = .string(name) }
        do {
            _ = try await client.sendCommand(
                method: "local.adapter.select", projectId: state.selectedProjectId ?? "-",
                expectedRev: 0, payload: payload)
        } catch let error as KCPClientError {
            selectedSessionModel = previous
            recordClientError(error)
            throw error
        }
        availableSessionModels.removeAll { $0 == "sim" }
    }

    public func disconnect() async {
        eventPumpTask?.cancel()
        eventPumpTask = nil
        if let client {
            await client.disconnect()
        }
        client = nil
        boundProjectId = nil
        isConnected = false
        releaseAllWaiters()
    }

    public func reloadPersistedState() throws {
        if let loaded = try persistence.load() {
            self.state = loaded
        }
    }

    // MARK: - Keyboard-Only Dispatcher (MAC-01)

    public func perform(_ command: KeyboardCommand) async throws {
        switch command {
        case .selectModule(let moduleID):
            selectedModuleID = moduleID
        case .openProjectPicker:
            isProjectPickerPresented = true
        case .openProject(let projectId):
            isProjectPickerPresented = false
            try await openProject(projectId: projectId)
        case .createConversation:
            try await createConversation(model: selectedSessionModel)
        case .focusComposer:
            selectedModuleID = "chat"
            composerFocusNonce += 1
        case .sendDraftMessage:
            try await sendDraftMessage()
        case .proposePlan:
            try await proposePlan()
        case .approvePlan:
            try await approvePlan()
        case .rejectPlan(let reason):
            try await rejectPlan(reason: reason)
        case .startRun:
            try await startRun()
        case .emergencyStop:
            try await emergencyStop()
        case .openHistory:
            selectedModuleID = "history"
        case .openDiff:
            selectedModuleID = "diff"
        case .dismissError:
            state.lastError = nil
            state.expiredApproval = nil
            persistSilently()
        }
    }

    // MARK: - Owner Workflow Commands

    public func selectProject(_ projectId: ProjectId) {
        state.selectedProjectId = projectId
        persistSilently()
    }

    public func openProject(projectId: ProjectId) async throws {
        boundProjectId = nil
        try await runMutatingCommand(entity: projectId) { client in
            try await client.openProject(
                projectId: projectId,
                expectedRev: state.expectedRevision(forEntity: projectId)
            )
        }
    }

    /// Opens a project the daemon lists, by its own id and root (never by a typed identifier).
    public func openListedProject(_ project: ProjectRecord) async throws {
        guard let client else { throw KCPClientError.notConnected }
        isBusy = true
        defer { isBusy = false }
        do {
            _ = try await client.openProject(projectId: project.id, expectedRev: 0)
            try await rebuildProjectFromDaemon(projectId: project.id)
            isProjectPickerPresented = false
            await refreshProjects()
        } catch let error as KCPClientError {
            recordClientError(error, entity: project.id)
            throw error
        }
    }

    /// Registers a folder selected in the native Mac panel. The canonical root seeds a stable
    /// project identity, so choosing the same folder after relaunch retries the same idempotent
    /// `project.create` operation instead of inventing a second project.
    public func createOrOpenProject(at rootURL: URL, name: String? = nil) async throws {
        let root = rootURL.standardizedFileURL.resolvingSymlinksInPath()
        let rootPath = root.path
        let projectId = stableProjectId(for: root)
        let projectName = name ?? root.lastPathComponent
        guard let client else { throw KCPClientError.notConnected }
        isBusy = true
        defer { isBusy = false }
        do {
            _ = try await client.createProject(
                projectId: projectId,
                root: rootPath,
                name: projectName,
                opId: "project-create:\(rootPath)"
            )
            // The daemon owns all state (CORE-01). An idempotent replay emits no event, and
            // local state may be empty or belong to another project, so always rebuild.
            try await rebuildProjectFromDaemon(projectId: projectId)
            isProjectPickerPresented = false
            await refreshProjects()
        } catch let error as KCPClientError {
            recordClientError(error, entity: projectId)
            if case .rpcError(let response) = error, response.error.data.kind == .invalid {
                state.lastError = LocalizedKCPError(
                    kind: .invalid,
                    currentRev: response.error.data.current_rev,
                    copy: HebrewCatalog.UI.notGitRepository
                )
                persistSilently()
            }
            throw error
        }
    }

    /// Reads the project from the daemon (`project.get`), then replaces the local projection with
    /// a replay of that project's event log from sequence 0.
    private func rebuildProjectFromDaemon(projectId: ProjectId) async throws {
        guard let client else { throw KCPClientError.notConnected }
        let response = try await client.sendCommand(method: "project.get", projectId: projectId, expectedRev: 0)
        boundProjectId = projectId
        state.resetProjectProjection()
        if let projectValue = response.result["project"] {
            let data = try JSONEncoder().encode(projectValue)
            state.apply(try JSONDecoder().decode(Event.self, from: data))
            // This is the project's newest event, not a replay position: a relaunch that
            // interrupts the replay must not resume after events it never received.
            state.lastSeq = 0
        }
        state.selectedProjectId = projectId
        persistSilently()
        _ = try await client.subscribe(projectId: projectId, expectedRev: 0, fromSeq: 0)
        // KCP v0 has no replay-completion marker. Wait until no event has arrived for longer
        // than the daemon's 50 ms delivery cycle (bounded; later events still apply live).
        var seen = state.history.count
        var quiet = 0
        for _ in 0..<200 where quiet < 8 {
            try? await Task.sleep(nanoseconds: 25_000_000)
            if state.history.count == seen { quiet += 1 } else { quiet = 0; seen = state.history.count }
        }
    }

    public func createConversation(locale: String = "he", model: String = "sim") async throws {
        let projectId = state.selectedProjectId ?? state.projects.first?.id ?? "demo"
        try await runMutatingCommand { client in
            try await client.createConversation(
                projectId: projectId,
                expectedRev: state.expectedRevision(forEntity: projectId),
                locale: locale,
                model: model
            )
        }
    }

    public func sendDraftMessage() async throws {
        let text = draftMessage
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        try await sendMessage(text)
        draftMessage = ""
    }

    public func sendMessage(_ text: String) async throws {
        // The plan revision, rather than the project revision, controls conversation.send.
        try await sendMessage(text, planId: state.latestProposal?.id ?? "plan-1")
    }

    private func sendMessage(_ text: String, planId: String) async throws {
        let projectId = state.selectedProjectId ?? state.projects.first?.id ?? "demo"
        guard let client else {
            throw KCPClientError.notConnected
        }
        // The first message of a project opens its conversation with the chosen model.
        if state.activeConversation == nil || state.activeConversation?.projectId != projectId {
            await refreshModels()
            try await createConversation(model: selectedSessionModel)
        }
        isBusy = true
        defer { isBusy = false }
        let opId = await client.nextOperationId(prefix: "msg")
        do {
            let response = try await client.sendConversationMessage(
                projectId: projectId,
                expectedRev: state.expectedRevision(forEntity: planId),
                text: text,
                planId: planId,
                opId: opId
            )
            let answeredPlanId = response.result["plan_id"]?.stringValue ?? planId
            let conversationId = state.activeConversation?.id ?? "conversation:\(answeredPlanId)"
            let timestamp = ISO8601DateFormatter().string(from: Date())
            state.recordAcceptedOwnerMessage(
                text: text,
                causationOpId: opId,
                at: timestamp,
                conversationId: conversationId,
                projectId: projectId,
                model: selectedSessionModel
            )
            persistSilently()
            if let targetRev = response.result["rev"]?.uint64Value {
                await waitForRevision(targetRev, entity: answeredPlanId)
            }
            await waitForAnswer(conversationId: conversationId, opId: opId)
        } catch let error as KCPClientError {
            recordClientError(error, entity: planId)
            throw error
        }
    }

    public func proposePlan(summary: String? = nil) async throws {
        let projectId = state.selectedProjectId ?? state.projects.first?.id ?? "demo"
        let planId = state.latestProposal?.id ?? "plan-1"
        try await runMutatingCommand(entity: planId) { client in
            try await client.proposePlan(
                projectId: projectId,
                expectedRev: state.expectedRevision(forEntity: planId),
                summary: summary,
                planId: planId
            )
        }
    }

    public func approvePlan() async throws {
        let projectId = state.selectedProjectId ?? state.projects.first?.id ?? "demo"
        guard let proposal = state.latestProposal else { return }
        try await runMutatingCommand(entity: proposal.id) { client in
            try await client.approvePlan(
                projectId: projectId,
                expectedRev: state.expectedRevision(forEntity: proposal.id),
                planId: proposal.id,
                digest: proposal.digest
            )
        }
    }

    public func rejectPlan(reason: String) async throws {
        let projectId = state.selectedProjectId ?? state.projects.first?.id ?? "demo"
        guard let proposal = state.latestProposal else { return }
        try await runMutatingCommand(entity: proposal.id) { client in
            try await client.rejectPlan(
                projectId: projectId,
                expectedRev: state.expectedRevision(forEntity: proposal.id),
                reason: reason,
                planId: proposal.id
            )
        }
    }

    public func startRun() async throws {
        let projectId = state.selectedProjectId ?? state.projects.first?.id ?? "demo"
        let runId = runEntityId
        try await runMutatingCommand(entity: runId) { client in
            try await client.startRun(
                projectId: projectId,
                expectedRev: state.expectedRevision(forEntity: runId)
            )
        }
    }

    public func emergencyStop() async throws {
        let projectId = state.selectedProjectId ?? state.projects.first?.id ?? "demo"
        let runId = runEntityId
        try await runMutatingCommand(entity: runId) { client in
            try await client.stopRun(
                projectId: projectId,
                expectedRev: state.expectedRevision(forEntity: runId)
            )
        }
    }

    public func resume() async throws {
        guard let run = state.stoppedRun else { return }
        let revision = state.history.last {
            $0.project_id == run.projectId && $0.entity == run.id && $0.kind == "run.stopped"
        }?.rev ?? 0
        try await runMutatingCommand(entity: run.id) { client in
            try await client.sendCommand(method: "run.resume", projectId: run.projectId, expectedRev: revision,
                                         payload: ["run_id": .string(run.id)])
        }
    }

    public func answerAsk(id: String, approve: Bool) async throws {
        guard let project = state.selectedProjectId ?? state.activeProject?.id,
              let ask = state.pendingAsks.first(where: { $0.id == id }) else { return }
        do {
            try await runMutatingCommand(entity: ask.id) { client in
                try await client.sendCommand(method: "approval.answer", projectId: project, expectedRev: ask.revision,
                                             payload: ["approval_id": .string(id),
                                                       "decision": .string(approve ? "approve" : "deny")])
            }
        } catch let error as KCPClientError {
            // The daemon refuses an Ask of an expired plan approval with a generic `policy_denied`.
            // The owner is told what happened and offered a new proposal instead.
            if approve, case .rpcError(let response) = error, response.error.data.kind == .policyDenied,
               let notice = state.expiredApprovalNotice(forAsk: id, now: now()) {
                state.lastError = nil
                state.expiredApproval = notice
                persistSilently()
            }
            throw error
        }
    }

    /// Proposes the plan again after its approval expired, with the same goal (a new revision).
    public func proposeAgainAfterExpiry() async throws {
        guard let notice = state.expiredApproval else { return }
        try await sendMessage(notice.goal, planId: notice.planId)
        state.expiredApproval = nil
        persistSilently()
    }

    /// The daemon's run entity: steps that ran during approval sit in an implicit run until
    /// `run.started` names it `run-1`.
    private var runEntityId: String {
        if let run = state.activeRun, !run.isImplicit { return run.id }
        return "run-1"
    }

    // MARK: - Derived Views & Search

    public var filteredHistory: [Event] {
        guard !historySearchQuery.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return state.history
        }
        return state.history.filter { event in
            if HebrewBidi.searchMatches(query: historySearchQuery, in: event.kind) ||
                HebrewBidi.searchMatches(query: historySearchQuery, in: event.entity) {
                return true
            }
            if let text = event.payload?["text"]?.stringValue,
               HebrewBidi.searchMatches(query: historySearchQuery, in: text) {
                return true
            }
            if let diff = event.payload?["diff"]?.stringValue,
               HebrewBidi.searchMatches(query: historySearchQuery, in: diff) {
                return true
            }
            return false
        }
    }

    public var currentChatSurfaceBlocks: [SurfaceBlock] {
        var blocks = SurfaceBlockBuilder.chatBlocks(from: state.activeConversation)
        if let err = state.lastError {
            blocks.append(SurfaceBlockBuilder.errorBlock(for: err))
        }
        return blocks
    }

    public var currentDiffSurfaceBlocks: [SurfaceBlock] {
        SurfaceBlockBuilder.diffBlocks(from: state.latestDiff)
    }

    // MARK: - Command sender for feature modules

    /// Sends one KCP command over the controller's connection. Feature modules (Activity) use this
    /// instead of owning a second client. Fails closed with `notConnected` when no daemon is attached.
    @discardableResult
    public func sendFeatureCommand(
        method: CommandMethod,
        projectId: ProjectId,
        expectedRev: Revision,
        step: String? = nil,
        changes: JSONObject? = nil,
        payload: JSONObject? = nil
    ) async throws -> SuccessResponse {
        guard let client else { throw KCPClientError.notConnected }
        return try await client.sendCommand(
            method: method, projectId: projectId, expectedRev: expectedRev,
            step: step, changes: changes, payload: payload)
    }

    // MARK: - Internal helpers

    /// ASCII-safe for the daemon registry while remaining stable across relaunch. FNV-1a is an
    /// identity aid, not a security primitive; the canonical root remains authoritative payload.
    private func stableProjectId(for root: URL) -> String {
        var hash: UInt64 = 14_695_981_039_346_656_037
        for byte in root.path.utf8 {
            hash ^= UInt64(byte)
            hash &*= 1_099_511_628_211
        }
        let allowed = root.lastPathComponent.map { character -> Character in
            character.isASCII && (character.isLetter || character.isNumber || character == "-" || character == "_")
                ? character : "-"
        }
        let prefix = String(String(allowed).prefix(48)).trimmingCharacters(in: CharacterSet(charactersIn: "-"))
        return "\(prefix.isEmpty ? "project" : prefix)-\(String(hash, radix: 16))"
    }

    private func runMutatingCommand(
        entity: String? = nil,
        _ operation: (KCPClient) async throws -> SuccessResponse
    ) async throws {
        guard let client else {
            throw KCPClientError.notConnected
        }
        isBusy = true
        defer { isBusy = false }
        do {
            let response = try await operation(client)
            if let targetRev = response.result["rev"]?.uint64Value {
                await waitForRevision(targetRev, entity: entity)
            }
        } catch let error as KCPClientError {
            recordClientError(error, entity: entity)
            throw error
        }
    }

    private func handleIncomingEvent(_ event: Event) {
        if let boundProjectId, event.project_id != boundProjectId { return }
        if state.apply(event) {
            persistSilently()
            notifyWaitersIfReached()
            notifyAnswerWaitersIfReached()
        }
    }

    private func handleStreamEnded() {
        isConnected = false
        releaseAllWaiters()
    }

    private func recordClientError(_ error: KCPClientError, entity: String? = nil) {
        switch error {
        case .rpcError(let response):
            state.lastError = LocalizedKCPError(from: response)
            if let currentRev = response.error.data.current_rev {
                if let entity {
                    state.recordCurrentRevision(currentRev, forEntity: entity)
                } else {
                    state.currentRev = max(state.currentRev, currentRev)
                }
            }
        case .notConnected, .transportError:
            state.lastError = LocalizedKCPError(kind: .providerUnavailable)
        case .cancelled:
            break
        }
        persistSilently()
    }

    private func persistSilently() {
        try? persistence.save(state)
    }

    private func waitForRevision(_ target: Revision, entity: String? = nil) async {
        if let entity {
            if state.expectedRevision(forEntity: entity) >= target { return }
        } else if state.currentRev >= target {
            return
        }
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            revisionWaiters.append((entity: entity, target: target, continuation: continuation))
            Task { [weak self] in
                try? await Task.sleep(nanoseconds: 2_000_000_000)
                self?.expireWaiter(entity: entity, target: target)
            }
        }
    }

    private func notifyWaitersIfReached() {
        var remaining: [(entity: String?, target: Revision, continuation: CheckedContinuation<Void, Never>)] = []
        for waiter in revisionWaiters {
            let reached: Bool
            if let entity = waiter.entity {
                reached = state.expectedRevision(forEntity: entity) >= waiter.target
            } else {
                reached = state.currentRev >= waiter.target
            }
            if reached {
                waiter.continuation.resume()
            } else {
                remaining.append(waiter)
            }
        }
        revisionWaiters = remaining
    }

    private func expireWaiter(entity: String?, target: Revision) {
        guard let index = revisionWaiters.firstIndex(where: { $0.entity == entity && $0.target == target }) else { return }
        let waiter = revisionWaiters.remove(at: index)
        waiter.continuation.resume()
    }

    private func hasAnswer(conversationId: String, opId: OperationId) -> Bool {
        state.conversations.first(where: { $0.id == conversationId })?.messages.contains(where: {
            $0.role == .manager
                && ($0.causationOpId == opId || $0.causationOpId == "\(opId):answered")
        }) ?? false
    }

    private func waitForAnswer(conversationId: String, opId: OperationId) async {
        if hasAnswer(conversationId: conversationId, opId: opId) { return }
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            answerWaiters.append((conversationId: conversationId, opId: opId, continuation: continuation))
            Task { [weak self] in
                try? await Task.sleep(nanoseconds: 2_000_000_000)
                self?.expireAnswerWaiter(conversationId: conversationId, opId: opId)
            }
        }
    }

    private func notifyAnswerWaitersIfReached() {
        var remaining: [(conversationId: String, opId: OperationId, continuation: CheckedContinuation<Void, Never>)] = []
        for waiter in answerWaiters {
            if hasAnswer(conversationId: waiter.conversationId, opId: waiter.opId) {
                waiter.continuation.resume()
            } else {
                remaining.append(waiter)
            }
        }
        answerWaiters = remaining
    }

    private func expireAnswerWaiter(conversationId: String, opId: OperationId) {
        guard let index = answerWaiters.firstIndex(where: {
            $0.conversationId == conversationId && $0.opId == opId
        }) else { return }
        answerWaiters.remove(at: index).continuation.resume()
    }

    private func releaseAllWaiters() {
        let waiters = revisionWaiters
        revisionWaiters.removeAll()
        for waiter in waiters {
            waiter.continuation.resume()
        }
        let answers = answerWaiters
        answerWaiters.removeAll()
        for waiter in answers {
            waiter.continuation.resume()
        }
    }
}
