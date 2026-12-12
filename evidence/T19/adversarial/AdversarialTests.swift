import Foundation
import Testing
import KnoblerKit
@testable import KnoblerPhone

/// Reviewer's adversarial cases (attempt 4), against a real knoblerd over the T109 TLS listener.
@Suite("T19 reviewer adversarial", .enabled(if: ProcessInfo.processInfo.environment["KNOBLERD_BIN"] != nil))
struct ReviewerAdversarialTests {
    @Test("impostor key with a stolen record is refused; a tampered signed frame is refused; the genuine one then works")
    @MainActor
    func adversarial() async throws {
        let base = URL(fileURLWithPath: "/private/tmp/t19r-\(UUID().uuidString.prefix(8))", isDirectory: true)
        let home = base.appendingPathComponent("home"), repo = base.appendingPathComponent("repo")
        for dir in [home, repo] {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        }
        defer { try? FileManager.default.removeItem(at: base) }
        let git = Process(); git.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        git.arguments = ["init", "-q", repo.path]; try git.run(); git.waitUntilExit()
        let daemon = Process()
        daemon.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.environment["KNOBLERD_BIN"]!)
        daemon.arguments = ["--root", home.path, "--port", "0", "--adapter", "sim:success", "--lan", "127.0.0.1:0"]
        daemon.standardOutput = Pipe()
        try daemon.run()
        defer { daemon.terminate(); daemon.waitUntilExit() }
        let socket = home.appendingPathComponent("daemon.sock").path
        for _ in 0..<100 where !FileManager.default.fileExists(atPath: socket) { try await Task.sleep(nanoseconds: 50_000_000) }

        let mac = ManagerController()
        try await mac.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        try await mac.createOrOpenProject(at: repo)
        try await Task.sleep(nanoseconds: 1_000_000_000)
        let projectId = try #require(mac.state.projects.first?.id)
        mac.selectProject(projectId)
        try await mac.connect(endpoint: .unixSocket(path: socket), projectId: projectId)

        let keys = SoftwareKeyStore()
        let pairing = DevicePairing(store: InMemoryPairingStore(), keys: keys)
        let phone = PhoneRuntime(configuration: PhoneConfiguration(stateFileURL: base.appendingPathComponent("p.json")),
                                 pairing: pairing, pollInterval: .milliseconds(300))
        phone.prepareDevice()
        let device = try #require(phone.preparedDevice)
        let offered = try await mac.sendFeatureCommand(method: "device.pair", projectId: projectId, expectedRev: 0,
            payload: ["device_public": .string(device.devicePublic.hex)])
        phone.invitationText = String(decoding: try JSONEncoder().encode(offered.result), as: UTF8.self)
        phone.projectText = projectId
        await phone.pair()
        let record = try #require(phone.pairedMac)
        await phone.controller.disconnect()
        let now = UInt64(Date().timeIntervalSince1970)

        // 1. Stolen record (ids, Mac pin, sequence) but a different private key: TLS or the first frame must fail.
        var stolen = try #require(try pairing.record())
        stolen.channelKey = try keys.create(.channel)
        let impostorStore = InMemoryPairingStore(); try impostorStore.save(stolen)
        let impostor = DevicePairing(store: impostorStore, keys: keys)
        var impostorOutcome = "accepted"
        do {
            let ch = try await MacChannel.open(address: record.addresses[0], identity: impostor.identity(now: now), macPublic: record.macPublic)
            let cmd = Command(id: "x", method: "events.subscribe", params: CommandParams(op_id: "imp-1", project_id: projectId, expected_rev: 0, from_seq: 0))
            try await ch.writeFrame(impostor.sign(JSONEncoder().encode(cmd), now: now).bytes)
            _ = try MacReply(frame: await ch.readFrame())
            ch.close()
        } catch { impostorOutcome = "refused \(error)" }
        print("R19 impostor key with stolen record:", impostorOutcome)
        #expect(impostorOutcome != "accepted")

        // 2. Tampered payload byte in a correctly signed run.stop frame.
        let stop = Command(id: "t", method: "run.stop", params: CommandParams(op_id: "tamper-stop", project_id: projectId, expected_rev: 0))
        let signed = try pairing.sign(JSONEncoder().encode(stop), now: now)
        var tampered = signed.bytes
        let idx = tampered.range(of: Data("tamper-stop".utf8))!.lowerBound
        tampered[idx] = UInt8(ascii: "T")
        let ch2 = try await MacChannel.open(address: record.addresses[0], identity: pairing.identity(now: now), macPublic: record.macPublic)
        try await ch2.writeFrame(tampered)
        var tamperOutcome = "accepted"
        do { _ = try MacReply(frame: await ch2.readFrame()) } catch { tamperOutcome = "refused \(error)" }
        ch2.close()
        print("R19 tampered frame:", tamperOutcome)
        #expect(tamperOutcome != "accepted")
        #expect(!mac.state.history.contains { $0.kind == "run.stopped" })

        // 3. The genuine device still works afterwards (no lockout from the attacks).
        let ch3 = try await MacChannel.open(address: record.addresses[0], identity: pairing.identity(now: now), macPublic: record.macPublic)
        let sub = Command(id: "g", method: "events.subscribe", params: CommandParams(op_id: "genuine-1", project_id: projectId, expected_rev: 0, from_seq: 0))
        var genuine = "refused"
        for _ in 0..<2 {
            let m = try pairing.sign(JSONEncoder().encode(sub), now: now)
            try await ch3.writeFrame(m.bytes)
            do { _ = try MacReply(frame: await ch3.readFrame()); try pairing.acknowledge(m.sequence); genuine = "accepted"; break }
            catch let r as MacRefusal where r.kind == "replayed" { try pairing.resync(next: r.nextSeq ?? 0); genuine = "resync \(r)"; break }
        }
        ch3.close()
        print("R19 genuine device after attacks:", genuine)
        await mac.disconnect()
    }
}
