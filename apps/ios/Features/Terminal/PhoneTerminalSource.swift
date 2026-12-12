import Foundation
import KnoblerKit

public struct PhoneTerminalInfo: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    /// Absolute scrollback offset one past the newest byte.
    public let end: UInt64
    public let exit: Int?

    public init(id: String, title: String, end: UInt64, exit: Int?) {
        self.id = id
        self.title = title
        self.end = end
        self.exit = exit
    }
}

public struct PhoneTerminalChunk: Equatable, Sendable {
    public let text: String
    public let next: UInt64
    public let start: UInt64
    public let exit: Int?

    public init(text: String, next: UInt64, start: UInt64, exit: Int?) {
        self.text = text
        self.next = next
        self.start = start
        self.exit = exit
    }
}

/// The three daemon calls the phone terminal needs. A fake stands in for the daemon in tests.
public protocol PhoneTerminalSource: Sendable {
    func list() async throws -> [PhoneTerminalInfo]
    func read(id: String, from: UInt64, limit: Int) async throws -> PhoneTerminalChunk
    func write(id: String, text: String) async throws
}

public enum PhoneTerminalError: Error, Equatable, Sendable {
    case malformedReply(String)
}

/// `workspace.pty.*` over any KCP client: the Unix socket in development, the paired channel on the phone.
/// The daemon owns every PTY and its scrollback; dropping this object touches neither.
public struct KCPTerminalSource: PhoneTerminalSource {
    /// One command over an already connected KCP session: `(method, payload) -> result`.
    public typealias Send = @Sendable (String, JSONObject) async throws -> JSONObject
    private let send: Send

    public init(send: @escaping Send) {
        self.send = send
    }

    public init(client: KCPClient, projectId: ProjectId) {
        self.init { method, payload in
            try await client.sendCommand(method: method, projectId: projectId, expectedRev: 0, payload: payload).result
        }
    }

    /// The paired phone has one connection, owned by its `ManagerController`; the terminal shares it
    /// instead of opening a second client on the same transport.
    @MainActor
    public init(controller: ManagerController, projectId: ProjectId) {
        self.init { [weak controller] method, payload in
            guard let controller else { throw KCPClientError.notConnected }
            return try await controller.sendFeatureCommand(
                method: method, projectId: projectId, expectedRev: 0, payload: payload).result
        }
    }

    public func list() async throws -> [PhoneTerminalInfo] {
        let result = try await call("workspace.pty.list", [:])
        guard let items = result["terminals"]?.arrayValue else {
            throw PhoneTerminalError.malformedReply("workspace.pty.list")
        }
        return try items.map { item in
            guard let object = item.objectValue, let id = object["id"]?.stringValue,
                  let end = object["end"]?.uint64Value
            else { throw PhoneTerminalError.malformedReply("workspace.pty.list") }
            return PhoneTerminalInfo(
                id: id, title: object["title"]?.stringValue ?? "", end: end, exit: object["exit"]?.intValue)
        }
        // Daemon ids are `pty-N`; order by N.
        .sorted { $0.id.compare($1.id, options: .numeric) == .orderedAscending }
    }

    public func read(id: String, from: UInt64, limit: Int) async throws -> PhoneTerminalChunk {
        let result = try await call("workspace.pty.read", [
            "id": .string(id), "from": .number(Decimal(from)), "limit": .number(Decimal(limit)),
        ])
        guard let text = result["text"]?.stringValue, let next = result["next"]?.uint64Value,
              let start = result["start"]?.uint64Value
        else { throw PhoneTerminalError.malformedReply("workspace.pty.read") }
        return PhoneTerminalChunk(text: text, next: next, start: start, exit: result["exit"]?.intValue)
    }

    public func write(id: String, text: String) async throws {
        _ = try await call("workspace.pty.write", ["id": .string(id), "data": .string(text)])
    }

    private func call(_ method: String, _ payload: JSONObject) async throws -> JSONObject {
        try await send(method, payload)
    }
}
