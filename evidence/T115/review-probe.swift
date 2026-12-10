import Foundation
import XCTest
@testable import KnoblerKit

@MainActor
final class ReviewerProbeTests: XCTestCase {
    var daemon: Process?
    var dir: URL!
    var endpoint: KCPEndpoint { .unixSocket(path: dir.appendingPathComponent("d/daemon.sock").path) }
    override func setUp() async throws {
        dir = URL(fileURLWithPath: ProcessInfo.processInfo.environment["KNOBLER_TEST_TMP"]!).appendingPathComponent("probe-\(UUID().uuidString.prefix(6))")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let p = Process(); p.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.environment["KNOBLERD_BIN"]!)
        p.arguments = ["--root", dir.appendingPathComponent("d").path, "--port", "0"]
        p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice
        try p.run(); daemon = p
        for _ in 0..<200 where !FileManager.default.fileExists(atPath: dir.appendingPathComponent("d/daemon.sock").path) { try await Task.sleep(nanoseconds: 50_000_000) }
    }
    override func tearDown() async throws { daemon?.terminate(); daemon?.waitUntilExit() }

    func testSwitchBackToSimIsStoredInDaemon() async throws {
        let c = ManagerController(persistence: InMemorySessionPersistence())
        try await c.connect(endpoint: endpoint)
        print("PROBE offered:", c.availableSessionModels, "selected:", c.selectedSessionModel)
        guard let other = c.availableSessionModels.first(where: { $0 != "sim" }) else { throw XCTSkip("no non-sim adapter") }
        try await c.chooseSessionModel(other)
        print("PROBE after choosing \(other):", c.selectedSessionModel)
        try await c.chooseSessionModel("sim")
        print("PROBE after choosing sim:", c.selectedSessionModel)
        let fresh = ManagerController(persistence: InMemorySessionPersistence())
        try await fresh.connect(endpoint: endpoint)
        print("PROBE fresh client selected:", fresh.selectedSessionModel)
        XCTAssertEqual(fresh.selectedSessionModel, "sim", "the owner's switch back to sim was not stored in the daemon")
        await fresh.disconnect(); await c.disconnect()
    }

    func testPickerShowsSimButExecutorIsStoredAdapter() async throws {
        let repo = dir.appendingPathComponent("repo")
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        try "x\n".write(to: repo.appendingPathComponent("README.md"), atomically: false, encoding: .utf8)
        for a in [["init","-q"],["add","."],["-c","user.name=t","-c","user.email=t@e.invalid","commit","-q","-m","i"]] {
            let g = Process(); g.executableURL = URL(fileURLWithPath: "/usr/bin/git"); g.arguments = a; g.currentDirectoryURL = repo; try g.run(); g.waitUntilExit()
        }
        let c = ManagerController(persistence: InMemorySessionPersistence())
        try await c.connect(endpoint: endpoint)
        guard let other = c.availableSessionModels.first(where: { $0 != "sim" }) else { throw XCTSkip("no non-sim adapter") }
        try await c.chooseSessionModel(other)
        try await c.chooseSessionModel("sim")
        try await c.createOrOpenProject(at: repo)
        c.draftMessage = "להוסיף בדיקות"
        try await c.sendDraftMessage()
        print("PROBE picker shows:", c.selectedSessionModel, "plan executor:", c.state.latestProposal?.executor ?? "nil")
        await c.disconnect()
    }
}
