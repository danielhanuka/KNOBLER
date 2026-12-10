import Foundation

public typealias OperationId = String
public typealias ProjectId = String
public typealias SessionRef = String
public typealias SnapshotRef = String
public typealias Revision = UInt64
public typealias SequenceNumber = UInt64
public typealias SchemaVersion = String
public typealias CommandMethod = String

public enum ErrorKind: String, Codable, CaseIterable, Sendable {
    case staleRevision = "stale_revision"
    case notAuthorized = "not_authorized"
    case policyDenied = "policy_denied"
    case budgetBlocked = "budget_blocked"
    case quotaExhausted = "quota_exhausted"
    case outcomeUnknown = "outcome_unknown"
    case providerUnavailable = "provider_unavailable"
    case snapshotRequired = "snapshot_required"
    case invalid = "invalid"
}

public enum TaskState: String, Codable, CaseIterable, Sendable {
    case proposed = "proposed"
    case approved = "approved"
    case running = "running"
    case verifying = "verifying"
    case done = "done"
    case failed = "failed"
    case stopped = "stopped"
    case outcomeUnknown = "outcome_unknown"
}

public struct CommandParams: Codable, Equatable, Sendable {
    public var op_id: OperationId
    public var project_id: ProjectId
    public var expected_rev: Revision
    public var schema: SchemaVersion
    public var step: String?
    public var changes: JSONObject?
    public var from_seq: SequenceNumber?
    public var payload: JSONObject?

    public init(
        op_id: OperationId,
        project_id: ProjectId,
        expected_rev: Revision,
        schema: SchemaVersion = KnoblerKit.kcpSchemaVersion,
        step: String? = nil,
        changes: JSONObject? = nil,
        from_seq: SequenceNumber? = nil,
        payload: JSONObject? = nil
    ) {
        self.op_id = op_id
        self.project_id = project_id
        self.expected_rev = expected_rev
        self.schema = schema
        self.step = step
        self.changes = changes
        self.from_seq = from_seq
        self.payload = payload
    }
}

public struct Command: Codable, Equatable, Sendable {
    public var jsonrpc: String
    public var id: String
    public var method: CommandMethod
    public var params: CommandParams

    public init(
        jsonrpc: String = "2.0",
        id: String,
        method: CommandMethod,
        params: CommandParams
    ) {
        self.jsonrpc = jsonrpc
        self.id = id
        self.method = method
        self.params = params
    }
}

public struct Event: Codable, Equatable, Sendable, Identifiable {
    public var seq: SequenceNumber
    public var project_id: ProjectId
    public var entity: String
    public var rev: Revision
    public var kind: String
    public var at: String
    public var causation_op_id: OperationId
    public var prev_hash: String
    public var payload: JSONObject?

    public var id: SequenceNumber { seq }

    public init(
        seq: SequenceNumber,
        project_id: ProjectId,
        entity: String,
        rev: Revision,
        kind: String,
        at: String,
        causation_op_id: OperationId,
        prev_hash: String,
        payload: JSONObject? = nil
    ) {
        self.seq = seq
        self.project_id = project_id
        self.entity = entity
        self.rev = rev
        self.kind = kind
        self.at = at
        self.causation_op_id = causation_op_id
        self.prev_hash = prev_hash
        self.payload = payload
    }
}

public struct ErrorData: Codable, Equatable, Sendable {
    public var kind: ErrorKind
    public var current_rev: Revision?

    public init(kind: ErrorKind, current_rev: Revision? = nil) {
        self.kind = kind
        self.current_rev = current_rev
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let rawKind = try container.decode(String.self, forKey: .kind)
        self.kind = ErrorKind(rawValue: rawKind) ?? .invalid
        self.current_rev = try container.decodeIfPresent(Revision.self, forKey: .current_rev)
    }

    private enum CodingKeys: String, CodingKey {
        case kind
        case current_rev
    }
}

public struct RpcError: Codable, Equatable, Sendable {
    public var code: Int64
    public var message: String
    public var data: ErrorData

    public init(code: Int64, message: String, data: ErrorData) {
        self.code = code
        self.message = message
        self.data = data
    }
}

public struct ErrorResponse: Codable, Equatable, Sendable, Error {
    public var jsonrpc: String
    public var id: String
    public var error: RpcError

    public init(jsonrpc: String = "2.0", id: String, error: RpcError) {
        self.jsonrpc = jsonrpc
        self.id = id
        self.error = error
    }
}

public struct SuccessResponse: Codable, Equatable, Sendable {
    public var jsonrpc: String
    public var id: String
    public var result: JSONObject

    public init(jsonrpc: String = "2.0", id: String, result: JSONObject) {
        self.jsonrpc = jsonrpc
        self.id = id
        self.result = result
    }
}

/// Discriminated wire message received from a KCP daemon or `kcp-mock`.
public enum KCPIncomingMessage: Equatable, Sendable {
    case success(SuccessResponse)
    case error(ErrorResponse)
    case event(Event)

    public static func decode(from data: Data) throws -> KCPIncomingMessage {
        let decoder = JSONDecoder()
        let rawObject = try decoder.decode(JSONObject.self, from: data)
        if rawObject["jsonrpc"] != nil {
            if rawObject["error"] != nil {
                return .error(try decoder.decode(ErrorResponse.self, from: data))
            }
            if rawObject["result"] != nil {
                return .success(try decoder.decode(SuccessResponse.self, from: data))
            }
        }
        return .event(try decoder.decode(Event.self, from: data))
    }
}
