import Foundation
import XCTest
@testable import KnoblerKit

/// Reviewer attempt-3 probe: two clients, CORE-01. Client A lists models while nothing is stored
/// (so `sim` is offered); client B then stores another adapter; A picks `sim`.
@MainActor
final class Review3ProbeTests: XCTestCase {
    var daemon: Process?
    var dir: URL!
    var endpoint: KCPEndpoint { .unixSocket(path: dir.appendingPathComponent("d/daemon.sock").path) }
    override func setUp() async throws {
        dir = URL(fileURLWithPath: ProcessInfo.processInfo.environment["KNOBLER_TEST_TMP"]!).appendingPathComponent("p3-\(UUID().uuidString.prefix(6))")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let p = Process(); p.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.environment["KNOBLERD_BIN"]!)
        p.arguments = ["--root", dir.appendingPathComponent("d").path, "--port", "0"]
        p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice
        try p.run(); daemon = p
        for _ in 0..<200 where !FileManager.default.fileExists(atPath: dir.appendingPathComponent("d/daemon.sock").path) { try await Task.sleep(nanoseconds: 50_000_000) }
    }
    override func tearDown() async throws { daemon?.terminate(); daemon?.waitUntilExit() }

    func testSecondClientChoiceThenFirstClientPicksSim() async throws {
        let a = ManagerController(persistence: InMemorySessionPersistence())
        try await a.connect(endpoint: endpoint)
        let b = ManagerController(persistence: InMemorySessionPersistence())
        try await b.connect(endpoint: endpoint)
        guard let other = b.availableSessionModels.first(where: { $0 != "sim" }) else { throw XCTSkip("no non-sim adapter") }
        try await b.chooseSessionModel(other)
        print("PROBE3 A offered:", a.availableSessionModels)
        try await a.chooseSessionModel("sim")
        let c = ManagerController(persistence: InMemorySessionPersistence())
        try await c.connect(endpoint: endpoint)
        print("PROBE3 A shows:", a.selectedSessionModel, "daemon stores:", c.selectedSessionModel)
        XCTAssertEqual(a.selectedSessionModel, c.selectedSessionModel, "client A shows a model the daemon does not store")
        await a.disconnect(); await b.disconnect(); await c.disconnect()
    }
}
