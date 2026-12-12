import CryptoKit
import Foundation
import Security
import Testing
@testable import KnoblerPhone

private let now: UInt64 = 1_800_000_000
private let digestHex = String(repeating: "ab", count: 32)

/// The real T28 verifier (`knobler-policy`) as a child process.
final class Verifier {
    private let process = Process()
    private let input = Pipe(), output = Pipe()
    init() throws {
        process.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.environment["T78_VERIFIER"]!)
        process.standardInput = input
        process.standardOutput = output
        try process.run()
    }
    deinit { process.terminate() }
    func ask(_ line: String) -> String {
        input.fileHandleForWriting.write(Data((line + "\n").utf8))
        var bytes = Data()
        while let byte = try? output.fileHandleForReading.read(upToCount: 1), let b = byte.first, b != 10 { bytes.append(b) }
        return String(decoding: bytes, as: UTF8.self)
    }
}

/// Pairs a software-key phone with the real verifier and returns the pieces a test needs.
private func paired(_ verifier: Verifier, gate: any BiometricGate = ScriptedGate(passes: true))
    throws -> (DevicePairing, ApprovalSigner, String)
{
    let store = InMemoryPairingStore()
    let pairing = DevicePairing(store: store, keys: SoftwareKeyStore())
    let offer = verifier.ask("offer \(now)").split(separator: " ").map(String.init)
    let device = try pairing.prepare(deviceID: "iphone-t78")
    let macPublic = Data(stride(from: 0, to: 64, by: 2).map {
        UInt8(offer[4][offer[4].index(offer[4].startIndex, offsetBy: $0)...].prefix(2), radix: 16)!
    })
    let pending = try pairing.begin(
        offer: PairingOffer(code: offer[1], codeExpiresAt: UInt64(offer[2])!, macID: offer[3], macPublic: macPublic),
        device: device, now: now)
    let r = pending.request
    let answer = verifier.ask("pair \(now) \(now + 3600) \(r.deviceID) \(r.devicePublic.hex) \(r.approvalPublic.hex) \(r.offer.code) \(r.offer.codeExpiresAt) \(r.signature.hex)")
    let confirmHex = String(answer.dropFirst("CONFIRM ".count))
    #expect(answer.hasPrefix("CONFIRM "))
    let confirm = Data(stride(from: 0, to: 128, by: 2).map {
        UInt8(confirmHex[confirmHex.index(confirmHex.startIndex, offsetBy: $0)...].prefix(2), radix: 16)!
    })
    try pairing.finish(pending, confirm: PairingConfirm(trustExpiresAt: now + 3600, signature: confirm),
                       addresses: [], projectID: "proj-t78", now: now)
    return (pairing, ApprovalSigner(pairing: pairing, gate: gate), r.deviceID)
}

private func verify(_ v: Verifier, _ s: ApprovalSignature, at time: UInt64, biometric: Bool = true,
                    expectDigest: String = digestHex, expectRev: UInt64 = 7, signature: String? = nil) -> String {
    v.ask("verify \(time) \(s.deviceID) \(s.planDigest.hex) \(s.revision) \(s.expiresAt) \(biometric ? 1 : 0) \(signature ?? s.signature.hex) \(expectDigest) \(expectRev)")
}

@Suite("Biometric-bound approvals (SEC-12)", .enabled(if: ProcessInfo.processInfo.environment["T78_VERIFIER"] != nil))
struct ApprovalTests {
    @Test("the Swift signature is accepted by the Rust verifier; a second presentation is a replay")
    func acceptedThenReplayed() async throws {
        let v = try Verifier()
        let (_, signer, _) = try paired(v)
        let s = try await signer.sign(planDigest: digestHex, revision: 7, reason: "t", now: now)
        #expect(verify(v, s, at: now) == "OK")
        let replay = verify(v, s, at: now + 1)
        #expect(replay == "ERR Replayed")
        print("T78 accepted: OK; replayed identical signature: \(replay)")
    }

    @Test("approval without a biometric signs nothing")
    func noBiometric() async throws {
        let v = try Verifier()
        let (pairing, _, _) = try paired(v, gate: ScriptedGate(passes: false))
        let signer = ApprovalSigner(pairing: pairing, gate: ScriptedGate(passes: false))
        await #expect(throws: ApprovalError.biometricFailed) {
            _ = try await signer.sign(planDigest: digestHex, revision: 7, reason: "t", now: now)
        }
        // A pairing is not destroyed by a failed Face ID.
        #expect(try pairing.record() != nil)
        // The verifier also refuses a proof that says no biometric, and one with no signature at all.
        let (_, signed, _) = try paired(v)
        let s = try await signed.sign(planDigest: digestHex, revision: 7, reason: "t", now: now)
        let flagged = verify(v, s, at: now, biometric: false)
        let unsigned = verify(v, s, at: now, signature: "none")
        #expect(flagged == "ERR BiometricRequired" && unsigned == "ERR Unsigned")
        print("T78 no biometric: signer throws biometricFailed; verifier: \(flagged); unsigned: \(unsigned)")
    }

    @Test("a signature over another digest, revision, device or an expired window is rejected")
    func bound() async throws {
        let v = try Verifier()
        let (_, signer, _) = try paired(v)
        let s = try await signer.sign(planDigest: digestHex, revision: 7, reason: "t", now: now)
        let otherDigest = verify(v, s, at: now, expectDigest: String(repeating: "cd", count: 32))
        let otherRev = verify(v, s, at: now, expectRev: 8)
        #expect(otherDigest == "ERR Stale" && otherRev == "ERR Stale")
        let late = verify(v, s, at: s.expiresAt)
        #expect(late == "ERR Expired")
        var flipped = s.signature; flipped[10] ^= 1
        let tampered = verify(v, s, at: now, signature: flipped.hex)
        #expect(tampered == "ERR BadSignature")
        print("T78 other digest: \(otherDigest); other revision: \(otherRev); expired: \(late); tampered: \(tampered)")
    }

    @Test("a revoked device cannot approve")
    func revoked() async throws {
        let v = try Verifier()
        let (_, signer, id) = try paired(v)
        #expect(v.ask("revoke \(now) \(id)") == "OK")
        let s = try await signer.sign(planDigest: digestHex, revision: 7, reason: "t", now: now)
        let answer = verify(v, s, at: now)
        #expect(answer == "ERR Revoked")
        print("T78 revoked device: \(answer)")
    }

    @Test("a lost approval key destroys the pairing: signing fails and re-pairing is required")
    func keyLoss() async throws {
        let v = try Verifier()
        let (pairing, _, _) = try paired(v)
        struct Gone: ApprovalKeyProvider {
            func key(for reference: Data, authenticated: BiometricProof) throws -> SecKey { throw ApprovalError.keyLost }
        }
        let signer = ApprovalSigner(pairing: pairing, gate: ScriptedGate(passes: true), provider: Gone())
        await #expect(throws: ApprovalError.keyLost) {
            _ = try await signer.sign(planDigest: digestHex, revision: 7, reason: "t", now: now)
        }
        #expect(try pairing.record() == nil)
        await #expect(throws: ApprovalError.notPaired) {
            _ = try await signer.sign(planDigest: digestHex, revision: 7, reason: "t", now: now)
        }
        #expect(throws: PairingError.notPaired) { try pairing.sign(Data(), now: now) }
        print("T78 key lost: keyLost, pairing record deleted, further signing: notPaired")
        // A transient failure keeps the pairing.
        struct Busy: ApprovalKeyProvider {
            func key(for reference: Data, authenticated: BiometricProof) throws -> SecKey { throw ApprovalError.keyUnavailable }
        }
        let (again, _, _) = try paired(v)
        await #expect(throws: ApprovalError.keyUnavailable) {
            _ = try await ApprovalSigner(pairing: again, gate: ScriptedGate(passes: true), provider: Busy())
                .sign(planDigest: digestHex, revision: 7, reason: "t", now: now)
        }
        #expect(try again.record() != nil)
    }

    @Test("lifetime is capped, bad digests and an unpaired phone sign nothing, bytes match the contract")
    func limits() async throws {
        let v = try Verifier()
        let (pairing, signer, id) = try paired(v)
        let s = try await signer.sign(planDigest: digestHex, revision: 7, reason: "t", now: now, lifetime: 100_000)
        #expect(s.expiresAt == now + ApprovalWire.maxLifetime)
        await #expect(throws: ApprovalError.badDigest) {
            _ = try await signer.sign(planDigest: "zz", revision: 1, reason: "t", now: now)
        }
        await #expect(throws: ApprovalError.notPaired) {
            _ = try await signer.sign(planDigest: digestHex, revision: 1, reason: "t", now: now + 3600)
        }
        let expected = Data("KNOBLER se-approval v1".utf8) + [0]
            + PairingWire.bigEndian(UInt64(32)) + Data(repeating: 0xab, count: 32)
            + PairingWire.bigEndian(UInt64(8)) + PairingWire.bigEndian(UInt64(7))
            + PairingWire.bigEndian(UInt64(8)) + PairingWire.bigEndian(now + 120)
            + PairingWire.bigEndian(UInt64(id.utf8.count)) + Data(id.utf8)
        #expect(ApprovalWire.message(planDigest: s.planDigest, revision: 7, expiresAt: now + 120, deviceID: id) == expected)
        let reference = try #require(try pairing.record()).approvalKey
        let publicX = try P256Wire.publicX(of: pairing.keys.load(reference))
        #expect(P256Wire.verify(s.signature, of: expected, x: publicX))
    }
}
