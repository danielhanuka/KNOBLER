import Foundation
import Testing
import KnoblerKit
@testable import KnoblerPhone

/// Scripted stand-in for the daemon's phone channel: counts connects, can fail, revoke or drop.
private final class FakeMac: @unchecked Sendable {
    private let lock = NSLock()
    private var _connects = 0
    private var _failures = 0
    private var _revoked = false
    private var _drop: (@Sendable () -> Void)?
    var connects: Int { lock.withLock { _connects } }
    func failNext(_ count: Int) { lock.withLock { _failures = count } }
    func revoke() { lock.withLock { _revoked = true } }
    func setDrop(_ drop: @escaping @Sendable () -> Void) { lock.withLock { _drop = drop } }
    /// The phone's connection dies, as after a lock or a Wi-Fi change.
    func dropConnection() { lock.withLock { _drop }?() }
    func nextConnect() -> (revoked: Bool, fail: Bool) {
        lock.withLock {
            _connects += 1
            if _revoked { return (true, true) }
            if _failures > 0 { _failures -= 1; return (false, true) }
            return (false, false)
        }
    }
}

private final class FakeTransport: KCPTransport, @unchecked Sendable {
    let messages: AsyncThrowingStream<KCPIncomingMessage, Error>
    private let continuation: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation
    private let mac: FakeMac
    private let pairing: DevicePairing
    private let onRevoked: @Sendable () async -> Void

    init(mac: FakeMac, pairing: DevicePairing, onRevoked: @escaping @Sendable () async -> Void) {
        var captured: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation!
        messages = AsyncThrowingStream { captured = $0 }
        continuation = captured
        self.mac = mac
        self.pairing = pairing
        self.onRevoked = onRevoked
    }

    func connect() async throws {
        let outcome = mac.nextConnect()
        if outcome.revoked {
            try? pairing.forget()
            await onRevoked()
            throw MacRefusal(kind: "device_revoked", nextSeq: nil)
        }
        if outcome.fail { throw MacChannelError.unreachable }
        let continuation = continuation
        mac.setDrop { continuation.finish(throwing: MacChannelError.closed) }
    }

    func disconnect() async { continuation.finish() }

    func send(_ command: Command) async throws {
        var result: JSONObject = [:]
        if command.method == "project.list" { result["projects"] = .array([]) }
        continuation.yield(.success(SuccessResponse(id: command.id, result: result)))
    }
}

private final class Sleeps: @unchecked Sendable {
    private let lock = NSLock()
    private var _delays: [Duration] = []
    var delays: [Duration] { lock.withLock { _delays } }
    func record(_ delay: Duration) { lock.withLock { _delays.append(delay) } }
}

private let policy = ReconnectPolicy(delays: [.seconds(1), .seconds(2), .seconds(4)])

@MainActor
private func pairedRuntime(mac: FakeMac, sleeps: Sleeps = Sleeps()) throws -> PhoneRuntime {
    let store = InMemoryPairingStore()
    let keys = SoftwareKeyStore()
    try store.save(PairingRecord(
        deviceID: "phone-1", channelKey: keys.create(.channel), approvalKey: keys.create(.approval),
        macID: "mac-1", macPublic: Data(count: 32), trustExpiresAt: 4_000_000_000, nextSeq: 1,
        addresses: ["127.0.0.1:1"], projectID: "p"))
    let pairing = DevicePairing(store: store, keys: keys)
    let state = FileManager.default.temporaryDirectory.appendingPathComponent("t121-\(UUID().uuidString).json")
    return PhoneRuntime(
        configuration: PhoneConfiguration(stateFileURL: state), pairing: pairing,
        reconnectPolicy: policy, sleeper: { sleeps.record($0) },
        transportFactory: { pairing, _, onRevoked in FakeTransport(mac: mac, pairing: pairing, onRevoked: onRevoked) })
}

@MainActor
private func waitUntil(_ condition: () -> Bool) async {
    for _ in 0..<200 where !condition() { try? await Task.sleep(for: .milliseconds(10)) }
}

@Suite("Phone reconnect (IOS-01)")
struct PhoneReconnectTests {
    @Test("a dropped paired connection comes back on the scene-active signal with no user action")
    @MainActor
    func reconnectsOnSceneActive() async throws {
        let mac = FakeMac()
        let runtime = try pairedRuntime(mac: mac)
        await runtime.connectIfConfigured()
        #expect(runtime.controller.isConnected && mac.connects == 1)

        mac.dropConnection()
        await waitUntil { !runtime.controller.isConnected }
        #expect(!runtime.controller.isConnected)

        await runtime.sceneBecameActive()
        #expect(runtime.controller.isConnected && !runtime.connectionFailed)
        #expect(mac.connects == 2)

        // Already connected: a further signal opens nothing.
        await runtime.sceneBecameActive()
        await runtime.networkPathReturned()
        #expect(mac.connects == 2)
    }

    @Test("retries are bounded by the backoff policy and the next signal starts a fresh round")
    @MainActor
    func boundedBackoff() async throws {
        let mac = FakeMac()
        let sleeps = Sleeps()
        let runtime = try pairedRuntime(mac: mac, sleeps: sleeps)
        mac.failNext(100)
        await runtime.sceneBecameActive()
        #expect(mac.connects == policy.maxAttempts)
        #expect(sleeps.delays == policy.delays)
        #expect(!runtime.controller.isConnected && runtime.connectionFailed)

        mac.failNext(0)
        await runtime.networkPathReturned()
        #expect(runtime.controller.isConnected && !runtime.connectionFailed)
        #expect(mac.connects == policy.maxAttempts + 1)
    }

    @Test("a revoked device does not retry, now or on later signals")
    @MainActor
    func revokedDoesNotRetry() async throws {
        let mac = FakeMac()
        let sleeps = Sleeps()
        let runtime = try pairedRuntime(mac: mac, sleeps: sleeps)
        mac.revoke()
        await runtime.sceneBecameActive()
        #expect(runtime.pairedMac == nil)
        #expect(runtime.pairingNotice == PhoneCopy.revoked)
        #expect(mac.connects == 1 && sleeps.delays.isEmpty)

        await runtime.sceneBecameActive()
        await runtime.networkPathReturned()
        #expect(mac.connects == 1 && sleeps.delays.isEmpty)
        #expect(!runtime.canReconnect)
    }

    @Test("a revocation found in the middle of a backoff round stops the round")
    @MainActor
    func revokedDuringBackoff() async throws {
        let mac = FakeMac()
        let sleeps = Sleeps()
        let runtime = try pairedRuntime(mac: mac, sleeps: sleeps)
        mac.failNext(1)
        // The first attempt fails; the Mac revokes while the phone waits.
        let revokeWhileWaiting = Task { @MainActor in
            await waitUntil { mac.connects == 1 }
            mac.revoke()
        }
        await runtime.sceneBecameActive()
        await revokeWhileWaiting.value
        #expect(runtime.pairedMac == nil)
        #expect(mac.connects == 2 && sleeps.delays == [.seconds(1)])
    }

    @Test("an unpaired phone with no endpoint never tries")
    @MainActor
    func unpairedNeverTries() async {
        let runtime = PhoneRuntime(
            configuration: PhoneConfiguration(stateFileURL: FileManager.default.temporaryDirectory.appendingPathComponent("t121-\(UUID().uuidString).json")),
            pairing: DevicePairing(store: InMemoryPairingStore(), keys: SoftwareKeyStore()))
        await runtime.sceneBecameActive()
        #expect(!runtime.canReconnect && !runtime.controller.isConnected)
    }
}

@Suite("Phone pairing form (IOS-01, HEB-01)")
struct PhonePairingFormTests {
    private let key = String(repeating: "ab", count: 32)

    @Test("an empty project field names the missing field in Hebrew and shows no command")
    func emptyProject() {
        for typed in ["", "   "] {
            let form = PhonePairingForm(project: typed, invitation: "{}", publicKey: key, isPairing: false)
            #expect(form.missingNotice == PhoneCopy.missingProject)
            #expect(form.command == nil && !form.canPair)
        }
        #expect(PhoneCopy.missingProject.unicodeScalars.contains { (0x0590...0x05FF).contains($0.value) })
        #expect(PhoneCopy.missingProject.contains("מזהה פרויקט"))
        #expect(PhoneCopy.announceCommand(project: "", publicKey: key) == nil)
    }

    @Test("the command holds the typed project id and never a placeholder")
    func commandHoldsProject() throws {
        let id = "knobler-test-project-3fc3c9441fde397"
        let form = PhonePairingForm(project: " \(id) ", invitation: "", publicKey: key, isPairing: false)
        let command = try #require(form.command)
        #expect(command == "kn device pair --project \(id) --device-public \(key)")
        #expect(!command.contains("PROJECT"))
        // Project is present, the invitation is the missing field.
        #expect(form.missingNotice == PhoneCopy.missingInvitation && !form.canPair)
        let spaced = try #require(PhoneCopy.announceCommand(project: "my project", publicKey: key))
        #expect(spaced.contains("--project 'my project' "))
    }

    @Test("a complete form allows pairing, except while pairing")
    func completeForm() {
        let form = PhonePairingForm(project: "p", invitation: "{}", publicKey: key, isPairing: false)
        #expect(form.missingNotice == nil && form.canPair)
        #expect(!PhonePairingForm(project: "p", invitation: "{}", publicKey: key, isPairing: true).canPair)
    }
}

@Suite("Phone Status title (IOS-01, HEB-01)")
struct PhoneTitleTests {
    @Test("tab titles are inline with an opaque bar, set on every tab")
    func inlineTitles() throws {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<4 { url.deleteLastPathComponent() }
        let text = try String(contentsOf: url.appendingPathComponent("Features/Phone/PhoneRootView.swift"), encoding: .utf8)
        #expect(text.components(separatedBy: ".phoneNavigationBar()").count - 1 == 3)
        #expect(text.contains(".navigationBarTitleDisplayMode(.inline)"))
        #expect(!text.contains("TitleDisplayMode(.large)") && !text.contains("TitleDisplayMode(.automatic)"))
    }
}
