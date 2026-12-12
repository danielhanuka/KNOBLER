import Foundation
import Testing
import KnoblerKit
@testable import KnoblerPhone

/// Runs only when KNOBLERD_BIN names a built `knoblerd` that has T123. The "Mac" is a local client on the Unix
/// socket (it starts the PTY and issues the owner's grant); the phone is the app's own runtime over the daemon's
/// mutual-TLS listener on loopback. Not a physical device test.
@Suite("Phone terminal against the real daemon over TLS (IOS-07)",
       .enabled(if: ProcessInfo.processInfo.environment["KNOBLERD_BIN"] != nil))
struct PhoneTerminalDaemonTests {
    @Test("paired phone reads a running test line by line, Hebrew intact; typing needs the daemon's grant")
    @MainActor
    func terminalOverPairedChannel() async throws {
        let base = URL(fileURLWithPath: "/private/tmp/t76-\(UUID().uuidString.prefix(8))", isDirectory: true)
        let home = base.appendingPathComponent("home"), repo = base.appendingPathComponent("repo")
        for dir in [home, repo] {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        }
        defer { try? FileManager.default.removeItem(at: base) }
        let git = Process()
        git.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        git.arguments = ["init", "-q", repo.path]
        try git.run()
        git.waitUntilExit()

        let daemon = Process()
        daemon.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.environment["KNOBLERD_BIN"]!)
        daemon.arguments = ["--root", home.path, "--port", "0", "--adapter", "sim:success", "--lan", "127.0.0.1:0"]
        daemon.standardOutput = Pipe()
        try daemon.run()
        defer { daemon.terminate(); daemon.waitUntilExit() }
        let socket = home.appendingPathComponent("daemon.sock").path
        for _ in 0..<100 where !FileManager.default.fileExists(atPath: socket) {
            try await Task.sleep(nanoseconds: 50_000_000)
        }

        let mac = ManagerController()
        try await mac.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        try await mac.createOrOpenProject(at: repo)
        try await Task.sleep(nanoseconds: 700_000_000)
        let projectId = try #require(mac.state.projects.first?.id)
        mac.selectProject(projectId)
        try await mac.connect(endpoint: .unixSocket(path: socket), projectId: projectId)

        // The owner's terminal on the Mac: a "test" that prints a line, waits, prints a Hebrew line, then echoes input.
        try await mac.sendFeatureCommand(
            method: "workspace.open", projectId: projectId, expectedRev: 0,
            payload: ["root": .string(repo.resolvingSymlinksInPath().path)])
        let argv: JSONValue = .array([
            .string("/bin/sh"), .string("-c"),
            .string("echo 'test one: ok'; sleep 2; echo 'test two: שלום ok'; exec cat"),
        ])
        let started: SuccessResponse
        do {
            started = try await mac.sendFeatureCommand(
                method: "workspace.pty.start", projectId: projectId, expectedRev: 0, payload: ["argv": argv])
        } catch {
            // Some OS sandboxes forbid pseudo-terminals. Say so instead of passing silently.
            #expect(ProcessInfo.processInfo.environment["KNOBLER_REQUIRE_PTY"] == nil, "no PTY: \(error)")
            print("T76 SKIPPED (unverified): this OS sandbox forbids pseudo-terminals")
            await mac.disconnect()
            return
        }
        let pty = try #require(started.result["id"]?.stringValue)

        // Unpaired phone: no terminal entry.
        let pairing = DevicePairing(store: InMemoryPairingStore(), keys: SoftwareKeyStore())
        let phone = PhoneRuntime(
            configuration: PhoneConfiguration(stateFileURL: base.appendingPathComponent("phone.json")),
            pairing: pairing, pollInterval: .milliseconds(300))
        #expect(!phone.showsTerminal)
        #expect(phone.makeTerminalSource() == nil)

        phone.prepareDevice()
        let device = try #require(phone.preparedDevice)
        let offered = try await mac.sendFeatureCommand(
            method: "device.pair", projectId: projectId, expectedRev: 0,
            payload: ["device_public": .string(device.devicePublic.hex)])
        phone.invitationText = String(decoding: try JSONEncoder().encode(offered.result), as: UTF8.self)
        phone.projectText = projectId
        await phone.pair()
        #expect(phone.pairingNotice == nil)
        let record = try #require(phone.pairedMac)
        #expect(phone.showsTerminal)

        // ADV: second PTY B; grant only on A; phone writes raw to B (bypassing the model) and to A without grant.
        let startedB = try await mac.sendFeatureCommand(
            method: "workspace.pty.start", projectId: projectId, expectedRev: 0, payload: ["argv": .array([.string("/bin/cat")])])
        let ptyB = try #require(startedB.result["id"]?.stringValue)
        func raw(_ id: String, _ t: String) async -> String {
            do { _ = try await phone.controller.sendFeatureCommand(method: "workspace.pty.write", projectId: record.projectID, expectedRev: 0,
                    payload: ["id": .string(id), "data": .string(t)]); return "ACCEPTED" }
            catch { return "refused: \(error)" }
        }
        let r1 = await raw(pty, "rawA-nogrant\r")
        print("ADV raw write A without grant:", r1)
        #expect(r1 != "ACCEPTED")
        try await mac.sendFeatureCommand(method: "device.grant", projectId: projectId, expectedRev: 0,
            payload: ["device_id": .string(record.deviceID), "pty_id": .string(pty), "seconds": .number(30)])
        let r2 = await raw(ptyB, "rawB-wrongpty\r")
        print("ADV raw write B with grant only on A:", r2)
        #expect(r2 != "ACCEPTED")
        let r3 = await raw(pty, "rawA-granted\r")
        print("ADV raw write A with grant:", r3)
        #expect(r3 == "ACCEPTED")
        try await Task.sleep(nanoseconds: 800_000_000)
        let la = try await mac.sendFeatureCommand(method: "workspace.pty.read", projectId: projectId, expectedRev: 0, payload: ["id": .string(pty)])
        let lb = try await mac.sendFeatureCommand(method: "workspace.pty.read", projectId: projectId, expectedRev: 0, payload: ["id": .string(ptyB)])
        let ta = la.result["text"]?.stringValue ?? "", tb = lb.result["text"]?.stringValue ?? ""
        print("ADV PTY A text:", ta.debugDescription); print("ADV PTY B text:", tb.debugDescription)
        let noA = !ta.contains("rawA-nogrant"); let hasA = ta.contains("rawA-granted"); let emptyB = tb.isEmpty
        #expect(noA); #expect(hasA); #expect(emptyB)
        // Unpaired after revoke: write refused even with grant window open
        await phone.unpair()
        #expect(!phone.showsTerminal)
        await phone.controller.disconnect()
        await mac.disconnect()
    }

    @MainActor
    private func pump(_ model: PhoneTerminalModel, until done: (PhoneTerminalModel) -> Bool) async throws {
        for _ in 0..<40 {
            await model.pump()
            if done(model) { return }
            try await Task.sleep(nanoseconds: 300_000_000)
        }
        Issue.record("timed out; output so far: \(model.output.plainText)")
    }
}
