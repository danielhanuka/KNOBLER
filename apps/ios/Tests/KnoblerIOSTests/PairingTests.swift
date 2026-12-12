import CryptoKit
import Foundation
import Security
import Testing
@testable import KnoblerPhone

private let now: UInt64 = 1_800_000_000

private func software() -> DevicePairing {
    DevicePairing(store: InMemoryPairingStore(), keys: SoftwareKeyStore())
}

@Suite("Phone pairing (SEC-06)")
struct PairingTests {
    @Test("a confirmation not signed by the offered Mac stores nothing")
    func forgedConfirm() throws {
        let pairing = software()
        let mac = P256.Signing.PrivateKey()
        let offer = PairingOffer(
            code: "c", codeExpiresAt: now + 60, macID: "mac-1",
            macPublic: Data(mac.publicKey.x963Representation.dropFirst().prefix(32)))
        let device = try pairing.prepare(deviceID: "phone-1")
        let pending = try pairing.begin(offer: offer, device: device, now: now)
        #expect(pending.request.signature.count == 64 && device.devicePublic != device.approvalPublic)
        let forged = PairingConfirm(
            trustExpiresAt: now + 100,
            signature: try P256.Signing.PrivateKey().signature(for: Data("x".utf8)).rawRepresentation)
        #expect(throws: PairingError.badSignature) {
            try pairing.finish(pending, confirm: forged, addresses: [], projectID: "p", now: now)
        }
        #expect(try pairing.record() == nil)
        #expect(throws: PairingError.notPaired) { try pairing.sign(Data(), now: now) }
        #expect(throws: PairingError.codeExpired) { try pairing.begin(offer: offer, device: device, now: now + 60) }
    }

    @Test("trust expiry stops signing; the sequence number never moves back")
    func expiryAndSequence() throws {
        let store = InMemoryPairingStore()
        let keys = SoftwareKeyStore()
        let pairing = DevicePairing(store: store, keys: keys)
        try store.save(PairingRecord(
            deviceID: "phone-1", channelKey: keys.create(.channel), approvalKey: keys.create(.approval),
            macID: "mac-1", macPublic: Data(count: 32), trustExpiresAt: now + 10, nextSeq: 1,
            addresses: [], projectID: "p"))
        let first = try pairing.sign(Data(), now: now)
        #expect(first.sequence == 1)
        try pairing.acknowledge(1)
        try pairing.resync(next: 1)
        #expect(try pairing.sign(Data(), now: now).sequence == 2)
        #expect(throws: PairingError.trustExpired) { try pairing.sign(Data(), now: now + 10) }
    }

    @Test("the certificate carries the channel key and forms a TLS identity")
    func certificate() throws {
        let keys = SoftwareKeyStore()
        let key = try keys.load(keys.create(.channel))
        let identity = try DeviceCertificate.identity(key: key, deviceID: "phone-1", notAfter: now + 100)
        var certificate: SecCertificate?
        #expect(SecIdentityCopyCertificate(identity, &certificate) == errSecSuccess)
        let public_ = try #require(certificate.flatMap(SecCertificateCopyKey))
        #expect(try P256Wire.x(of: public_) == P256Wire.publicX(of: key))
    }

    @Test("an invitation is read from the kn output; public addresses are refused")
    func invitation() throws {
        let mac = String(repeating: "ab", count: 32)
        let text = "{\"addresses\":[\"192.168.1.7:4733\"],\"code\":\"c0\",\"code_expires_at\":1800000060,\"mac_id\":\"knobler-mac\",\"mac_public\":\"\(mac)\"}\n\nקוד התאמה"
        let invitation = try PairingInvitation(text: text)
        #expect(invitation.addresses == ["192.168.1.7:4733"] && invitation.offer.macPublic.count == 32)
        #expect(throws: PairingError.invalid) { try PairingInvitation(text: "{}") }
        for address in ["10.0.0.1:1", "172.16.0.1:1", "192.168.0.1:1", "169.254.1.1:1", "127.0.0.1:1", "[fe80::1]:1"] {
            #expect(throws: Never.self) { try MacChannel.endpoint(address) }
        }
        for address in ["8.8.8.8:443", "100.64.0.1:1", "172.32.0.1:1", "0.0.0.0:1", "example.com:1"] {
            #expect(throws: MacChannelError.offLAN) { try MacChannel.endpoint(address) }
        }
    }
}
