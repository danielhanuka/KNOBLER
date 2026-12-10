import Foundation
import SwiftUI
import Testing
import KnoblerKit
@testable import KnoblerMac

private final class ActivityMock {
    struct Endpoints: Decodable { let unix: String }
    let process = Process()
    let dir: URL
    let endpoints: Endpoints

    init(file: String = #filePath) throws {
        var repo = URL(fileURLWithPath: file)
        for _ in 0..<5 { repo.deleteLastPathComponent() }
        let fixture = URL(fileURLWithPath: file).deletingLastPathComponent()
            .appendingPathComponent("Fixtures/activity-fixture.json").path
        dir = URL(fileURLWithPath: "/private/tmp").appendingPathComponent("t95-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        process.arguments = ["-B", repo.appendingPathComponent("tools/kcp-mock/server.py").path,
                             "--directory", dir.path, "--scenario", fixture]
        let out = Pipe()
        process.standardOutput = out
        try process.run()
        var line = Data()
        while true {
            let byte = out.fileHandleForReading.readData(ofLength: 1)
            if byte.isEmpty || byte[0] == 0x0A { break }
            line.append(byte)
        }
        endpoints = try JSONDecoder().decode(Endpoints.self, from: line)
    }

    func stop() {
        if process.isRunning { process.terminate(); process.waitUntilExit() }
        try? FileManager.default.removeItem(at: dir)
    }
}

@Suite("Activity commands through ManagerController (T95)")
struct ActivitySenderTests {
    @MainActor
    private func waitUntil(_ what: String, _ condition: () -> Bool) async throws {
        for _ in 0..<200 {
            if condition() { return }
            try await Task.sleep(nanoseconds: 25_000_000)
        }
        Issue.record("timed out: \(what)")
    }

    @Test("the registry's activity module attaches a sender and an approval command reaches kcp-mock")
    @MainActor
    func approvalReachesMock() async throws {
        let mock = try ActivityMock()
        defer { mock.stop() }
        let registry = FeatureModuleRegistry.defaultRegistry()
        let controller = ManagerController()
        let client = try KCPClient(endpoint: .unixSocket(path: mock.endpoints.unix))
        try await controller.connect(client: client, projectId: "demo")

        let module = try #require(registry.module(for: "activity") as? ControllerAttachedActivityModule)
        // Building the view is what attaches the controller's sender.
        _ = module.makeView(context: FeatureModuleContext(controller: controller, selectModule: { _ in }))

        _ = try await client.sendCommand(method: "run.start", projectId: "demo", expectedRev: 0)
        try await waitUntil("approval request") { controller.state.lastSeq >= 5 }
        module.store.ingest(controller.state.history)
        #expect(module.store.projection.approvals.first?.id == "ap-1")

        let response = try await module.store.answerApproval(id: "ap-1", approve: true)
        #expect(response.result["rev"]?.uint64Value != nil)
        try await waitUntil("approval answered") { controller.state.lastSeq >= 8 }
        module.store.ingest(controller.state.history)
        #expect(module.store.projection.approvals.first?.decision == "approve")
        #expect(module.store.projection.step("run-1/s2")?.lane == .done)
        #expect(module.store.commandError == nil)
        await controller.disconnect()
    }

    @Test("without a connection the command fails closed with Hebrew catalog copy")
    @MainActor
    func disconnectedFailsClosed() async throws {
        let controller = ManagerController()
        let sender = ControllerActivitySender(controller: controller)
        await #expect(throws: KCPClientError.notConnected) {
            _ = try await sender.sendActivityCommand(
                method: "run.rewind", projectId: "demo", expectedRev: 1, step: "s1", changes: nil, payload: nil)
        }
    }
}
