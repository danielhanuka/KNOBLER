import Foundation
import Testing
import KnoblerKit
@testable import KnoblerPhone

/// Runs only when KNOBLERD_BIN names a built `knoblerd` (one that has D-17). The "Mac" is a local client on
/// the Unix socket; the phone is the app's own runtime over the daemon's mutual-TLS listener on loopback.
/// This is not a physical device or Secure Enclave test.
@Suite("Phone against the real daemon over TLS (IOS-01, IOS-02, SEC-06)",
       .enabled(if: ProcessInfo.processInfo.environment["KNOBLERD_BIN"] != nil))
struct RealDaemonTests {
    @Test("pair; same plan, diff and status; one dispatch from two approvals; STOP; revoke refuses")
    @MainActor
    func pairedPhone() async throws {
        let base = URL(fileURLWithPath: "/private/tmp/t19-\(UUID().uuidString.prefix(8))", isDirectory: true)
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
        try #require(git.terminationStatus == 0)

        let seed = Process()
        seed.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        seed.currentDirectoryURL = repo
        seed.arguments = [
            "-c", "user.name=Knobler", "-c", "user.email=knobler@localhost",
            "-c", "core.hooksPath=/dev/null", "commit", "--allow-empty",
            "--no-gpg-sign", "-qm", "Seed test repository"
        ]
        try seed.run()
        seed.waitUntilExit()
        try #require(seed.terminationStatus == 0)

        let daemon = Process()
        daemon.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.environment["KNOBLERD_BIN"]!)
        daemon.arguments = ["--root", home.path, "--port", "0", "--adapter", "sim:success", "--lan", "127.0.0.1:0"]
        let ready = Pipe()
        daemon.standardOutput = ready
        try daemon.run()
        defer { daemon.terminate(); daemon.waitUntilExit() }
        let socket = home.appendingPathComponent("daemon.sock").path
        for _ in 0..<100 where !FileManager.default.fileExists(atPath: socket) {
            try await Task.sleep(nanoseconds: 50_000_000)
        }
        #expect(!ready.fileHandleForReading.availableData.isEmpty)

        let mac = ManagerController()
        try await mac.connect(endpoint: .unixSocket(path: socket), projectId: "demo")
        try await mac.createOrOpenProject(at: repo)
        try await settle()
        let projectId = try #require(mac.state.projects.first?.id)
        mac.selectProject(projectId)
        try await mac.connect(endpoint: .unixSocket(path: socket), projectId: projectId)
        try await mac.sendMessage("אנא בדוק את הקובץ tests/demo.txt והצע תוכנית.")
        try await settle()

        // Pair: the phone's key is announced by the local owner, the invitation comes back as pasted text.
        let pairing = DevicePairing(store: InMemoryPairingStore(), keys: SoftwareKeyStore())
        let phone = PhoneRuntime(
            configuration: PhoneConfiguration(stateFileURL: base.appendingPathComponent("phone.json")),
            pairing: pairing, pollInterval: .milliseconds(300))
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
        #expect(!phone.connectionFailed && phone.controller.isConnected)
        try await settle()
        report("proposed", mac, phone.controller)
        expectSame(mac, phone.controller)
        #expect(phone.controller.state.latestProposal?.state == .proposed)

        // A captured frame sent again is refused (replay).
        let identity = try pairing.identity(now: now())
        await phone.controller.disconnect()
        let command = Command(id: "raw", method: "events.subscribe", params: CommandParams(
            op_id: "raw-1", project_id: projectId, expected_rev: 0, from_seq: 0))
        // A poll in flight when disconnect closed its channel may have used a sequence number whose answer the
        // phone never read (found on a slow CI runner: refused with next_seq one ahead). The transport resyncs
        // once in that case; this raw client does the same, so the replay below is tested from a known state.
        var raw = try await MacChannel.open(address: record.addresses[0], identity: identity, macPublic: record.macPublic)
        var frame = try pairing.sign(JSONEncoder().encode(command), now: now())
        try await raw.writeFrame(frame.bytes)
        do {
            _ = try MacReply(frame: await raw.readFrame())
        } catch let refusal as MacRefusal where refusal.kind == "replayed" && (refusal.nextSeq ?? 0) > frame.sequence {
            raw.close()
            try pairing.resync(next: refusal.nextSeq!)
            raw = try await MacChannel.open(address: record.addresses[0], identity: identity, macPublic: record.macPublic)
            frame = try pairing.sign(JSONEncoder().encode(command), now: now())
            try await raw.writeFrame(frame.bytes)
            _ = try MacReply(frame: await raw.readFrame())
        }
        try pairing.acknowledge(frame.sequence)
        try await raw.writeFrame(frame.bytes)
        let replayed = try await raw.readFrame()
        #expect(throws: MacRefusal(kind: "replayed", nextSeq: frame.sequence + 1)) { try MacReply(frame: replayed) }
        print("T19 replay: refused, next_seq=\(frame.sequence + 1)")
        raw.close()
        await phone.connectIfConfigured()
        try await settle()

        async let first: Result<Void, Error> = attempt { try await mac.approvePlan() }
        async let second: Result<Void, Error> = attempt { try await phone.controller.approvePlan() }
        let results = await [first, second]
        try await settle()
        print("T19 concurrent approve [mac, phone]:", results.map { result in
            if case .failure(let error) = result { return "refused \(kind(error))" }
            return "accepted"
        })
        #expect(results.filter { if case .success = $0 { return true } else { return false } }.count == 1)
        let refusals = results.compactMap { result -> String? in
            if case .failure(let error) = result { return kind(error) }
            return nil
        }
        #expect(refusals == ["stale_revision"])
        #expect(mac.state.history.filter { $0.kind == "plan.approved" }.count == 1)
        report("approved", mac, phone.controller)
        expectSame(mac, phone.controller)

        // Phone drops; the Mac runs; the phone reconnects and catches up.
        await phone.controller.disconnect()
        let started = await attempt { try await mac.startRun() }
        try await settle()
        print("T19 start:", started)
        await phone.connectIfConfigured()
        try await settle()
        report("after reconnect", mac, phone.controller)
        expectSame(mac, phone.controller)

        try await phone.controller.emergencyStop()
        try await settle()
        report("after phone STOP", mac, phone.controller)
        expectSame(mac, phone.controller)
        #expect(mac.state.activeRun?.state == .stopped)

        try await mac.resume()
        try await settle()

        // A second plan, approved by the phone alone.
        try await mac.sendMessage("אנא הצע תוכנית נוספת לאותו קובץ.")
        try await settle()
        try #require(phone.controller.state.latestProposal?.state == .proposed)
        try await phone.controller.approvePlan()
        try await settle()
        print("T19 phone-only approve: accepted")
        expectSame(mac, phone.controller)

        // A connection that is open when the owner revokes, with a correctly signed STOP ready to send.
        let held = try await MacChannel.open(
            address: record.addresses[0], identity: pairing.identity(now: now()), macPublic: record.macPublic)
        let stop = Command(id: "late", method: "run.stop", params: CommandParams(
            op_id: "late-stop", project_id: projectId, expected_rev: 0))
        let late = try pairing.sign(JSONEncoder().encode(stop), now: now())
        let heldIdentity = try pairing.identity(now: now())

        let revoked = try await mac.sendFeatureCommand(
            method: "device.revoke", projectId: projectId, expectedRev: 0,
            payload: ["device_id": .string(record.deviceID)])
        #expect(revoked.result["devices_revoked"]?.intValue == 1)
        let stopsBefore = mac.state.history.filter { $0.kind == "run.stopped" }.count
        try await held.writeFrame(late.bytes)
        let answer = try await held.readFrame()
        #expect(throws: MacRefusal(kind: "device_revoked")) { try MacReply(frame: answer) }
        print("T19 signed STOP after revoke: refused device_revoked")
        held.close()
        await #expect(throws: (any Error).self) {
            _ = try await MacChannel.open(
                address: record.addresses[0], identity: heldIdentity, macPublic: record.macPublic)
        }
        print("T19 new TLS connection with the revoked key: refused")
        // The running app learns it from its next request and destroys its keys.
        try await settle()
        let refused = await attempt { try await phone.controller.emergencyStop() }
        print("T19 STOP after revoke:", refused)
        #expect(throws: (any Error).self) { try refused.get() }
        #expect(phone.pairedMac == nil && phone.pairingNotice == PhoneCopy.revoked)
        #expect(try pairing.record() == nil)
        try await settle()
        #expect(mac.state.history.filter { $0.kind == "run.stopped" }.count == stopsBefore)
        #expect(!phone.controller.isConnected)
        await phone.controller.disconnect()
        await mac.disconnect()
    }

    private func now() -> UInt64 { UInt64(Date().timeIntervalSince1970) }

    private func settle() async throws { try await Task.sleep(nanoseconds: 1_000_000_000) }

    private func attempt(_ body: () async throws -> Void) async -> Result<Void, Error> {
        do { try await body(); return .success(()) } catch { return .failure(error) }
    }

    private func kind(_ error: Error) -> String {
        if case KCPClientError.rpcError(let response) = error { return response.error.data.kind.rawValue }
        return String(describing: error)
    }

    @MainActor
    private func report(_ stage: String, _ mac: ManagerController, _ phone: ManagerController) {
        for (name, c) in [("mac", mac), ("phone", phone)] {
            let plan = PhoneScreens.plan(state: c.state, isConnected: c.isConnected, isBusy: false)
            let status = PhoneScreens.status(state: c.state, isConnected: c.isConnected)
            print("T19 \(stage) \(name): planRev=\(c.state.latestProposal?.rev ?? 0) events=\(events(c).count) plan=\(plan.stateLabel ?? "-") rows=\(plan.rows.map(\.value)) diffLines=\(PhoneScreens.diff(state: c.state).lines.count) run=\(status.runStateLabel ?? "-")")
        }
    }

    /// The journal also records one `device.cursor` per phone message, which arrives at different moments.
    @MainActor
    private func events(_ c: ManagerController) -> [Event] {
        c.state.history.filter { !$0.kind.hasPrefix("device.") }
    }

    @MainActor
    private func expectSame(_ mac: ManagerController, _ phone: ManagerController) {
        let a = PhoneScreens.plan(state: mac.state, isConnected: true, isBusy: false)
        let b = PhoneScreens.plan(state: phone.state, isConnected: true, isBusy: false)
        #expect(a.rows == b.rows && a.stateLabel == b.stateLabel && a.canApprove == b.canApprove)
        #expect(mac.state.latestProposal?.rev == phone.state.latestProposal?.rev)
        #expect(mac.state.latestProposal?.digest == phone.state.latestProposal?.digest)
        #expect(PhoneScreens.diff(state: mac.state).lines == PhoneScreens.diff(state: phone.state).lines)
        let c = PhoneScreens.status(state: mac.state, isConnected: true)
        let d = PhoneScreens.status(state: phone.state, isConnected: true)
        #expect(c.runStateLabel == d.runStateLabel && c.stepCount == d.stepCount && c.projectName == d.projectName)
        #expect(events(mac) == events(phone))
    }
}
