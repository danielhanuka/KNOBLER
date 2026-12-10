import Foundation

public struct ModelOffer: Equatable, Sendable {
    public var models: [String]
    public var selectedAdapter: String?
    public var selectedModel: String?

    /// The stored choice written the way `conversation.create` takes it (`adapter` or `adapter:model`).
    public var selectedLabel: String? {
        guard let adapter = selectedAdapter else { return nil }
        guard let model = selectedModel else { return adapter }
        return "\(adapter):\(model)"
    }
}

public enum KCPClientError: Error, Equatable, Sendable {
    case notConnected
    case rpcError(ErrorResponse)
    case transportError(String)
    case cancelled
}

/// Actor managing a KCP JSON-RPC 2.0 session: idempotent `op_id` commands, response correlation,
/// and live/replayed `Event` streaming.
public actor KCPClient {
    private let transport: any KCPTransport
    private var readerTask: Task<Void, Never>?
    private var connected = false
    private var nextRequestCounter: UInt64 = 0
    private var pendingResponses: [String: CheckedContinuation<Result<SuccessResponse, ErrorResponse>, Error>] = [:]

    private let eventStreamStorage: AsyncStream<Event>
    private let eventContinuation: AsyncStream<Event>.Continuation

    public nonisolated var events: AsyncStream<Event> { eventStreamStorage }

    public init(transport: any KCPTransport) {
        self.transport = transport
        var captured: AsyncStream<Event>.Continuation!
        self.eventStreamStorage = AsyncStream { continuation in
            captured = continuation
        }
        self.eventContinuation = captured
    }

    public init(endpoint: KCPEndpoint) throws {
        let transport = try endpoint.makeTransport()
        self.init(transport: transport)
    }

    public var isConnected: Bool { connected }

    public func connect() async throws {
        guard !connected else { return }
        try await transport.connect()
        connected = true
        readerTask = Task { [weak self] in
            await self?.consumeMessages()
        }
    }

    public func disconnect() async {
        connected = false
        readerTask?.cancel()
        readerTask = nil
        await transport.disconnect()
        failAllPending(with: KCPClientError.cancelled)
        eventContinuation.finish()
    }

    public func nextOperationId(prefix: String = "mac") -> OperationId {
        nextRequestCounter += 1
        return "\(prefix)-\(nextRequestCounter)-\(UUID().uuidString.prefix(8))"
    }

    @discardableResult
    public func sendCommand(
        method: CommandMethod,
        projectId: ProjectId,
        expectedRev: Revision,
        opId: OperationId? = nil,
        step: String? = nil,
        changes: JSONObject? = nil,
        fromSeq: SequenceNumber? = nil,
        payload: JSONObject? = nil
    ) async throws -> SuccessResponse {
        guard connected else {
            throw KCPClientError.notConnected
        }
        let operationId = opId ?? nextOperationId()
        nextRequestCounter += 1
        let requestId = "req-\(nextRequestCounter)"
        let command = Command(
            jsonrpc: "2.0",
            id: requestId,
            method: method,
            params: CommandParams(
                op_id: operationId,
                project_id: projectId,
                expected_rev: expectedRev,
                schema: KnoblerKit.kcpSchemaVersion,
                step: step,
                changes: changes,
                from_seq: fromSeq,
                payload: payload
            )
        )

        let outcome: Result<SuccessResponse, ErrorResponse> = try await withCheckedThrowingContinuation { continuation in
            pendingResponses[requestId] = continuation
            Task {
                do {
                    try await self.transport.send(command)
                } catch {
                    self.failPending(requestId: requestId, with: KCPClientError.transportError(String(describing: error)))
                }
            }
        }

        switch outcome {
        case .success(let response):
            return response
        case .failure(let errorResponse):
            throw KCPClientError.rpcError(errorResponse)
        }
    }

    // MARK: - Typed v0 Command Helpers

    @discardableResult
    public func subscribe(projectId: ProjectId, expectedRev: Revision, fromSeq: SequenceNumber, opId: OperationId? = nil) async throws -> SuccessResponse {
        try await sendCommand(
            method: "events.subscribe",
            projectId: projectId,
            expectedRev: expectedRev,
            opId: opId,
            fromSeq: fromSeq
        )
    }

    @discardableResult
    public func createProject(
        projectId: ProjectId,
        root: String,
        name: String,
        opId: OperationId? = nil
    ) async throws -> SuccessResponse {
        try await sendCommand(
            method: "project.create",
            projectId: projectId,
            expectedRev: 0,
            opId: opId,
            payload: ["root": .string(root), "name": .string(name)]
        )
    }

    /// T114 `project.list`: every project the daemon knows, for a client that starts empty.
    public func listProjects(opId: OperationId? = nil) async throws -> [ProjectRecord] {
        let response = try await sendCommand(method: "project.list", projectId: "-", expectedRev: 0, opId: opId)
        return (response.result["projects"]?.arrayValue ?? []).compactMap { value in
            guard let object = value.objectValue, let id = object["project_id"]?.stringValue else { return nil }
            return ProjectRecord(
                id: id,
                name: object["name"]?.stringValue ?? id,
                root: object["root"]?.stringValue ?? "",
                rev: object["rev"]?.uint64Value ?? 0
            )
        }
    }

    /// T114 `conversation.models`: the eligible adapters and the stored choice.
    public func listModels(projectId: ProjectId = "-", opId: OperationId? = nil) async throws -> ModelOffer {
        let response = try await sendCommand(method: "conversation.models", projectId: projectId, expectedRev: 0, opId: opId)
        let models = (response.result["models"]?.arrayValue ?? []).compactMap(\.stringValue)
        return ModelOffer(
            models: models.isEmpty ? ["sim"] : models,
            selectedAdapter: response.result["selected_adapter"]?.stringValue,
            selectedModel: response.result["selected_model"]?.stringValue
        )
    }

    @discardableResult
    public func openProject(projectId: ProjectId, expectedRev: Revision, opId: OperationId? = nil) async throws -> SuccessResponse {
        try await sendCommand(
            method: "project.open",
            projectId: projectId,
            expectedRev: expectedRev,
            opId: opId
        )
    }

    @discardableResult
    public func createConversation(
        projectId: ProjectId,
        expectedRev: Revision,
        locale: String = "he",
        model: String = "sim",
        opId: OperationId? = nil
    ) async throws -> SuccessResponse {
        try await sendCommand(
            method: "conversation.create",
            projectId: projectId,
            expectedRev: expectedRev,
            opId: opId,
            payload: ["locale": .string(locale), "model": .string(model)]
        )
    }

    @discardableResult
    public func sendConversationMessage(
        projectId: ProjectId,
        expectedRev: Revision,
        text: String,
        planId: String? = nil,
        opId: OperationId? = nil
    ) async throws -> SuccessResponse {
        var payload: JSONObject = ["text": .string(text)]
        if let planId { payload["plan_id"] = .string(planId) }
        return try await sendCommand(
            method: "conversation.send",
            projectId: projectId,
            expectedRev: expectedRev,
            opId: opId,
            payload: payload
        )
    }

    @discardableResult
    public func proposePlan(
        projectId: ProjectId,
        expectedRev: Revision,
        summary: String? = nil,
        planId: String? = nil,
        opId: OperationId? = nil
    ) async throws -> SuccessResponse {
        var payload: JSONObject = [:]
        if let summary { payload["summary"] = .string(summary) }
        if let planId { payload["plan_id"] = .string(planId) }
        return try await sendCommand(
            method: "plan.propose",
            projectId: projectId,
            expectedRev: expectedRev,
            opId: opId,
            payload: payload.isEmpty ? nil : payload
        )
    }

    @discardableResult
    public func approvePlan(
        projectId: ProjectId,
        expectedRev: Revision,
        planId: String = "plan-1",
        digest: String,
        opId: OperationId? = nil
    ) async throws -> SuccessResponse {
        let payload: JSONObject = ["plan_id": .string(planId), "digest": .string(digest)]
        return try await sendCommand(
            method: "plan.approve",
            projectId: projectId,
            expectedRev: expectedRev,
            opId: opId,
            payload: payload
        )
    }

    @discardableResult
    public func rejectPlan(
        projectId: ProjectId,
        expectedRev: Revision,
        reason: String,
        planId: String = "plan-1",
        opId: OperationId? = nil
    ) async throws -> SuccessResponse {
        try await sendCommand(
            method: "plan.reject",
            projectId: projectId,
            expectedRev: expectedRev,
            opId: opId,
            payload: ["reason": .string(reason), "plan_id": .string(planId)]
        )
    }

    @discardableResult
    public func startRun(projectId: ProjectId, expectedRev: Revision, opId: OperationId? = nil) async throws -> SuccessResponse {
        try await sendCommand(
            method: "run.start",
            projectId: projectId,
            expectedRev: expectedRev,
            opId: opId
        )
    }

    @discardableResult
    public func stopRun(projectId: ProjectId, expectedRev: Revision, opId: OperationId? = nil) async throws -> SuccessResponse {
        try await sendCommand(
            method: "run.stop",
            projectId: projectId,
            expectedRev: expectedRev,
            opId: opId
        )
    }

    // MARK: - Internal stream pump

    private func consumeMessages() async {
        do {
            for try await message in transport.messages {
                switch message {
                case .success(let response):
                    if let continuation = pendingResponses.removeValue(forKey: response.id) {
                        continuation.resume(returning: .success(response))
                    }
                case .error(let errorResponse):
                    if let continuation = pendingResponses.removeValue(forKey: errorResponse.id) {
                        continuation.resume(returning: .failure(errorResponse))
                    }
                case .event(let event):
                    eventContinuation.yield(event)
                }
            }
            connected = false
            failAllPending(with: KCPClientError.transportError("Connection closed"))
            eventContinuation.finish()
        } catch {
            connected = false
            failAllPending(with: KCPClientError.transportError(String(describing: error)))
            eventContinuation.finish()
        }
    }

    private func failPending(requestId: String, with error: Error) {
        if let continuation = pendingResponses.removeValue(forKey: requestId) {
            continuation.resume(throwing: error)
        }
    }

    private func failAllPending(with error: Error) {
        let all = pendingResponses
        pendingResponses.removeAll()
        for (_, continuation) in all {
            continuation.resume(throwing: error)
        }
    }
}
