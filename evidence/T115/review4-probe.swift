import Foundation
import XCTest
@testable import KnoblerKit

/// T115: the owner scenario against a real `knoblerd` (sim provider), driven through
/// `ManagerController` exactly as the Mac app drives it: list projects on launch, open a folder
/// or a listed project, pick a model, send from the composer, read the plan rows, approve, start,
/// watch step progress to done, relaunch and find everything restored.
/// Needs a built daemon: `KNOBLERD_BIN=/path/to/knoblerd` (or `cargo build -p knoblerd`).
/// Approval runs real steps under host confinement (`sandbox-exec`); where that cannot be applied
/// (an agent sandbox) the run half is skipped and reported as unverified, never passed.
@MainActor
final class Review4ProbeTests: XCTestCase {
    private let goal = "להוסיף בדיקות ולעדכן את התיעוד"
    private var daemon: Process?
    private var dir: URL!
    private var socket: String { dir.appendingPathComponent("d/daemon.sock").path }
    private var repo: URL { dir.appendingPathComponent("repo", isDirectory: true) }
    private var endpoint: KCPEndpoint { .unixSocket(path: socket) }

    private func daemonBinary() -> String? {
        let env = ProcessInfo.processInfo.environment
        var candidates: [String] = []
        if let bin = env["KNOBLERD_BIN"] { candidates.append(bin) }
        if let target = env["CARGO_TARGET_DIR"] { candidates.append(target + "/debug/knoblerd") }
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<8 {
            url.deleteLastPathComponent()
            candidates.append(url.appendingPathComponent("target/debug/knoblerd").path)
        }
        return candidates.first { FileManager.default.isExecutableFile(atPath: $0) }
    }

    private func run(_ tool: String, _ args: [String], in cwd: URL) throws -> Int32 {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: tool)
        p.arguments = args
        p.currentDirectoryURL = cwd
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try p.run()
        p.waitUntilExit()
        return p.terminationStatus
    }

    private func makeRepo(_ url: URL) throws {
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        try "# פרויקט בדיקה\n".write(to: url.appendingPathComponent("README.md"), atomically: false, encoding: .utf8)
        XCTAssertEqual(try run("/usr/bin/git", ["init", "-q"], in: url), 0)
        XCTAssertEqual(try run("/usr/bin/git", ["add", "."], in: url), 0)
        XCTAssertEqual(try run("/usr/bin/git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid",
                                                "commit", "-q", "-m", "init"], in: url), 0)
    }

    /// Whether the host can apply `sandbox-exec`, which the daemon needs to run a step.
    private var canConfine: Bool {
        (try? run("/usr/bin/sandbox-exec", ["-n", "no-network", "/usr/bin/true"], in: dir)) == 0
    }

    private func startDaemon() async throws {
        guard let bin = daemonBinary() else {
            throw XCTSkip("knoblerd not built: set KNOBLERD_BIN or run `cargo build -p knoblerd`")
        }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: bin)
        p.arguments = ["--root", dir.appendingPathComponent("d").path, "--port", "0"]
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try p.run()
        daemon = p
        for _ in 0..<200 where !FileManager.default.fileExists(atPath: socket) {
            try await Task.sleep(nanoseconds: 50_000_000)
        }
        XCTAssertTrue(FileManager.default.fileExists(atPath: socket), "daemon socket never appeared")
    }

    override func setUp() async throws {
        let tempBase = ProcessInfo.processInfo.environment["KNOBLER_TEST_TMP"] ?? NSTemporaryDirectory()
        dir = URL(fileURLWithPath: tempBase, isDirectory: true)
            .appendingPathComponent("t115-\(UUID().uuidString.prefix(8))", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try makeRepo(repo)
        try await startDaemon()
    }

    override func tearDown() async throws {
        daemon?.terminate()
        daemon?.waitUntilExit()
        if let dir { try? FileManager.default.removeItem(at: dir) }
    }

    private func persistence(_ name: String = "state.json") -> JSONFileSessionPersistence {
        JSONFileSessionPersistence(fileURL: dir.appendingPathComponent(name))
    }

    private func waitUntil(_ what: String, timeout: Double = 15, _ condition: () -> Bool) async throws {
        let deadline = Date().addingTimeInterval(timeout)
        while !condition() {
            if Date() > deadline { XCTFail("timed out waiting for \(what)"); return }
            try await Task.sleep(nanoseconds: 20_000_000)
        }
    }


    func testStaleClientSendsFirstMessageAfterOtherClientStoredChoice() async throws {
        let a = ManagerController(persistence: InMemorySessionPersistence())
        try await a.connect(endpoint: endpoint)
        let b = ManagerController(persistence: InMemorySessionPersistence())
        try await b.connect(endpoint: endpoint)
        guard let other = b.availableSessionModels.first(where: { $0 != "sim" }) else { throw XCTSkip("no non-sim adapter") }
        try await b.chooseSessionModel(other)
        try await a.createOrOpenProject(at: repo)
        a.draftMessage = goal
        do { try await a.sendDraftMessage() } catch { print("PROBE4 send error:", error) }
        let c = ManagerController(persistence: InMemorySessionPersistence())
        try await c.connect(endpoint: endpoint)
        print("PROBE4 A picker:", a.selectedSessionModel, "A conv model:", a.state.activeConversation?.model ?? "nil",
              "plan executor:", a.state.latestProposal?.executor ?? "nil", "daemon stores:", c.selectedSessionModel,
              "A error:", String(describing: a.state.lastError))
        await a.disconnect(); await b.disconnect(); await c.disconnect()
    }
}
