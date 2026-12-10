import Foundation
import KnoblerKit

/// One daemon-owned PTY as reported by `workspace.pty.list`.
public struct DaemonTerminal: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    /// Absolute scrollback offset one past the newest byte.
    public let end: UInt64
    public let exit: Int?
}

public struct DaemonTerminalChunk: Equatable, Sendable {
    public let text: String
    /// Offset to pass as `from` next time.
    public let next: UInt64
    /// Oldest offset the daemon still holds.
    public let start: UInt64
    public let exit: Int?
}

public enum DaemonTerminalError: Error, Equatable, Sendable {
    case malformedReply(String)
}

/// Typed calls for the daemon's `workspace.*` terminal methods. The daemon owns
/// every PTY and its scrollback; dropping this client touches neither.
public struct DaemonTerminalClient: Sendable {
    /// Below the daemon's 64 KiB limit for one write.
    public static let maxWriteBytes = 48 * 1024

    private let client: KCPClient
    public let projectId: ProjectId

    public init(client: KCPClient, projectId: ProjectId) {
        self.client = client
        self.projectId = projectId
    }

    public func connect() async throws { try await client.connect() }

    public func disconnect() async { await client.disconnect() }

    /// Binds the project to a directory. A *different* root replaces the daemon's
    /// workspace and ends its terminals, so call this only when none is open.
    public func openWorkspace(root: String) async throws {
        _ = try await call("workspace.open", ["root": .string(root)])
    }

    public func list() async throws -> [DaemonTerminal] {
        let result = try await call("workspace.pty.list", [:])
        guard let items = result["terminals"]?.arrayValue else {
            throw DaemonTerminalError.malformedReply("workspace.pty.list")
        }
        return try items.map { item in
            guard let object = item.objectValue,
                  let id = object["id"]?.stringValue,
                  let end = object["end"]?.uint64Value
            else { throw DaemonTerminalError.malformedReply("workspace.pty.list") }
            return DaemonTerminal(
                id: id,
                title: object["title"]?.stringValue ?? "",
                end: end,
                exit: object["exit"]?.intValue
            )
        }
        // The daemon's ids are `pty-N`; order them by N, not as text.
        .sorted { $0.id.compare($1.id, options: .numeric) == .orderedAscending }
    }

    /// Starts `argv`, or the daemon user's shell when `argv` is empty.
    public func start(argv: [String] = [], rows: Int, cols: Int) async throws -> String {
        let result = try await call("workspace.pty.start", [
            "argv": .array(argv.map(JSONValue.string)),
            "rows": .number(Decimal(rows)),
            "cols": .number(Decimal(cols)),
        ])
        guard let id = result["id"]?.stringValue else {
            throw DaemonTerminalError.malformedReply("workspace.pty.start")
        }
        return id
    }

    public func read(id: String, from: UInt64) async throws -> DaemonTerminalChunk {
        let result = try await call("workspace.pty.read", [
            "id": .string(id),
            "from": .number(Decimal(from)),
        ])
        guard let text = result["text"]?.stringValue,
              let next = result["next"]?.uint64Value,
              let start = result["start"]?.uint64Value
        else { throw DaemonTerminalError.malformedReply("workspace.pty.read") }
        return DaemonTerminalChunk(text: text, next: next, start: start, exit: result["exit"]?.intValue)
    }

    public func write(id: String, text: String) async throws {
        for piece in Self.split(text, maxBytes: Self.maxWriteBytes) {
            _ = try await call("workspace.pty.write", ["id": .string(id), "data": .string(piece)])
        }
    }

    public func resize(id: String, rows: Int, cols: Int) async throws {
        _ = try await call("workspace.pty.resize", [
            "id": .string(id),
            "rows": .number(Decimal(rows)),
            "cols": .number(Decimal(cols)),
        ])
    }

    /// Ends the process and discards its scrollback. Only on an explicit owner action.
    public func close(id: String) async throws {
        _ = try await call("workspace.pty.close", ["id": .string(id)])
    }

    /// Splits on Unicode scalar boundaries; joining the pieces gives `text` byte for byte.
    public static func split(_ text: String, maxBytes: Int) -> [String] {
        guard text.utf8.count > maxBytes else { return text.isEmpty ? [] : [text] }
        var pieces: [String] = []
        var piece = String.UnicodeScalarView()
        var size = 0
        for scalar in text.unicodeScalars {
            let width = scalar.utf8.count
            if size + width > maxBytes, size > 0 {
                pieces.append(String(piece))
                piece = String.UnicodeScalarView()
                size = 0
            }
            piece.append(scalar)
            size += width
        }
        if size > 0 { pieces.append(String(piece)) }
        return pieces
    }

    private func call(_ method: String, _ payload: JSONObject) async throws -> JSONObject {
        try await client.sendCommand(
            method: method,
            projectId: projectId,
            expectedRev: 0,
            payload: payload
        ).result
    }
}
