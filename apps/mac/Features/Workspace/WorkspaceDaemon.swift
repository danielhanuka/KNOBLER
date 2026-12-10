import Foundation
import KnoblerKit

struct WorkspaceEntry: Equatable, Identifiable {
    var name: String
    var isDirectory: Bool
    var size: UInt64
    var id: String { name }
}

struct WorkspaceSearchHit: Equatable, Identifiable {
    var path: String
    var line: Int
    var column: Int
    var text: String
    var id: String { "\(path):\(line):\(column):\(text)" }
}

struct WorkspaceGitFile: Equatable, Identifiable {
    var path: String
    var staged: String
    var unstaged: String
    var id: String { path }
}

struct WorkspaceGitHunk: Equatable, Identifiable {
    var index: Int
    var header: String
    var text: String
    var id: Int { index }
}

struct WorkspaceLocation: Equatable {
    var path: String
    var line: UInt64
    var character: UInt64
    var source: String
}

struct WorkspaceDiagnostic: Equatable, Identifiable {
    var message: String
    var id: String { message }
}

/// KCP session for `workspace.*`. Method arguments travel in `payload`, which is what the daemon reads.
@MainActor
final class WorkspaceDaemonClient {
    private var client: KCPClient?
    let projectId: String
    private(set) var revision: UInt64

    init(projectId: String, revision: UInt64 = 0) {
        self.projectId = projectId
        self.revision = revision
    }

    var isConnected: Bool { client != nil }

    func connect(_ endpoint: KCPEndpoint) async throws {
        if let client {
            await client.disconnect()
            self.client = nil
        }
        let next = try KCPClient(endpoint: endpoint)
        try await next.connect()
        client = next
    }

    func disconnect() async {
        if let client {
            await client.disconnect()
        }
        client = nil
    }

    @discardableResult
    func call(method: String, step: String? = nil, payload: JSONObject = [:]) async throws -> JSONObject {
        guard let client else { throw KCPClientError.notConnected }
        let response = try await client.sendCommand(
            method: method,
            projectId: projectId,
            expectedRev: revision,
            step: step,
            payload: payload.isEmpty ? nil : payload
        )
        if let rev = response.result["rev"]?.uint64Value {
            revision = rev
        }
        return response.result
    }
}
