import CryptoKit
import Foundation
import Security

// Phone side of the pairing protocol in `crates/knobler-policy/src/pairing` (T28, P-256 since D-17). The
// byte layouts must match `codec.rs` exactly. The transport is in `MacChannel` and `PhoneTransport`.

public enum PairingError: Error, Equatable, Sendable {
    case invalid, codeExpired, badSignature, notPaired, trustExpired, storage
}

enum PairingWire {
    static func canonical(_ domain: String, _ fields: [Data]) -> Data {
        var out = Data(domain.utf8)
        out.append(0)
        for field in fields {
            out.append(bigEndian(UInt64(field.count)))
            out.append(field)
        }
        return out
    }

    static func bigEndian<T: FixedWidthInteger>(_ value: T) -> Data {
        withUnsafeBytes(of: value.bigEndian) { Data($0) }
    }

    static func codeHash(_ code: String) -> Data {
        Data(SHA256.hash(data: Data("KNOBLER pairing-code v1\0\(code)".utf8)))
    }

    static func validID(_ id: String) -> Bool {
        (1...64).contains(id.utf8.count)
            && id.utf8.allSatisfy { c in
                (48...57).contains(c) || (65...90).contains(c) || (97...122).contains(c)
                    || c == UInt8(ascii: ".") || c == UInt8(ascii: "_") || c == UInt8(ascii: "-")
            }
    }
}

/// What the Mac shows the owner. The code is single-use and short-lived.
public struct PairingOffer: Equatable, Sendable {
    public var code: String
    public var codeExpiresAt: UInt64
    public var macID: String
    public var macPublic: Data

    public init(code: String, codeExpiresAt: UInt64, macID: String, macPublic: Data) {
        self.code = code
        self.codeExpiresAt = codeExpiresAt
        self.macID = macID
        self.macPublic = macPublic
    }
}

public struct PairingRequest: Equatable, Sendable {
    public var deviceID: String
    public var devicePublic: Data
    /// Public half of the approval key. T78 supplies it from the Secure Enclave.
    public var approvalPublic: Data
    public var offer: PairingOffer
    public var signature: Data
}

public struct PairingConfirm: Equatable, Sendable {
    public var trustExpiresAt: UInt64
    public var signature: Data

    public init(trustExpiresAt: UInt64, signature: Data) {
        self.trustExpiresAt = trustExpiresAt
        self.signature = signature
    }
}

/// Everything the phone keeps about its pair. It holds device keys and no provider secret.
public struct PairingRecord: Codable, Equatable, Sendable {
    public var deviceID: String
    var channelKey: Data
    var approvalKey: Data
    public var macID: String
    public var macPublic: Data
    public var trustExpiresAt: UInt64
    public var nextSeq: UInt64
    /// `host:port` listeners named by the Mac's offer.
    public var addresses: [String]
    public var projectID: String
}

public protocol PairingStore {
    func load() throws -> PairingRecord?
    func save(_ record: PairingRecord) throws
    func delete() throws
}

public final class InMemoryPairingStore: PairingStore {
    private var record: PairingRecord?
    public init() {}
    public func load() throws -> PairingRecord? { record }
    public func save(_ record: PairingRecord) throws { self.record = record }
    public func delete() throws { record = nil }
}

/// One generic-password item, readable only while this device is unlocked and never synced or restored
/// to another device.
public struct KeychainPairingStore: PairingStore {
    private let service: String

    public init(service: String = "app.knobler.ios.pairing") { self.service = service }

    private var query: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service,
         kSecAttrAccount as String: "device"]
    }

    public func load() throws -> PairingRecord? {
        var request = query
        request[kSecReturnData as String] = true
        var item: CFTypeRef?
        let status = SecItemCopyMatching(request as CFDictionary, &item)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = item as? Data else { throw PairingError.storage }
        return try JSONDecoder().decode(PairingRecord.self, from: data)
    }

    public func save(_ record: PairingRecord) throws {
        let data = try JSONEncoder().encode(record)
        var status = SecItemUpdate(query as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if status == errSecItemNotFound {
            var item = query
            item[kSecValueData as String] = data
            item[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
            status = SecItemAdd(item as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw PairingError.storage }
    }

    public func delete() throws {
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw PairingError.storage }
    }
}

/// The two keys generated before the Mac issues a code, because the owner announces the channel key with
/// `kn device pair --device-public`.
public struct PreparedDevice: Sendable {
    public let deviceID: String
    public let devicePublic: Data
    public let approvalPublic: Data
    let channelKey: Data
    let approvalKey: Data
}

/// A pairing in progress: nothing is stored until the Mac's confirmation verifies.
public struct PendingPairing: Sendable {
    public let request: PairingRequest
    let prepared: PreparedDevice
}

/// One signed request and the sequence number it carries.
public struct SignedMessage: Sendable {
    public let bytes: Data
    public let sequence: UInt64
}

public struct DevicePairing: @unchecked Sendable {
    private let store: any PairingStore
    public let keys: any DeviceKeyStore

    public init(store: any PairingStore, keys: any DeviceKeyStore = defaultDeviceKeyStore()) {
        self.store = store
        self.keys = keys
    }

    public func record() throws -> PairingRecord? { try store.load() }

    public func prepare(deviceID: String) throws -> PreparedDevice {
        guard PairingWire.validID(deviceID) else { throw PairingError.invalid }
        let channel = try keys.create(.channel)
        let approval = try keys.create(.approval)
        return PreparedDevice(
            deviceID: deviceID,
            devicePublic: try P256Wire.publicX(of: keys.load(channel)),
            approvalPublic: try P256Wire.publicX(of: keys.load(approval)),
            channelKey: channel, approvalKey: approval)
    }

    public func begin(offer: PairingOffer, device: PreparedDevice, now: UInt64) throws -> PendingPairing {
        guard PairingWire.validID(offer.macID), device.deviceID != offer.macID, offer.macPublic.count == 32,
              device.approvalPublic != device.devicePublic
        else { throw PairingError.invalid }
        guard now < offer.codeExpiresAt else { throw PairingError.codeExpired }
        let signed = PairingWire.canonical("KNOBLER pair-request v1", [
            Data(device.deviceID.utf8), device.devicePublic, device.approvalPublic, Data(offer.code.utf8),
            PairingWire.bigEndian(offer.codeExpiresAt), Data(offer.macID.utf8), offer.macPublic,
        ])
        let request = PairingRequest(
            deviceID: device.deviceID, devicePublic: device.devicePublic, approvalPublic: device.approvalPublic,
            offer: offer, signature: try P256Wire.signature(signed, with: keys.load(device.channelKey)))
        return PendingPairing(request: request, prepared: device)
    }

    /// Stores the pair only if the Mac named in the offer signed exactly what this phone sent.
    public func finish(
        _ pending: PendingPairing, confirm: PairingConfirm, addresses: [String], projectID: String, now: UInt64
    ) throws {
        let request = pending.request
        let offer = request.offer
        let signed = PairingWire.canonical("KNOBLER pair-confirm v1", [
            PairingWire.codeHash(offer.code), PairingWire.bigEndian(confirm.trustExpiresAt),
            Data(request.deviceID.utf8), request.devicePublic, request.approvalPublic,
            Data(offer.macID.utf8), offer.macPublic,
        ])
        guard P256Wire.verify(confirm.signature, of: signed, x: offer.macPublic) else { throw PairingError.badSignature }
        guard now < confirm.trustExpiresAt else { throw PairingError.trustExpired }
        try store.save(PairingRecord(
            deviceID: request.deviceID, channelKey: pending.prepared.channelKey,
            approvalKey: pending.prepared.approvalKey, macID: offer.macID, macPublic: offer.macPublic,
            trustExpiresAt: confirm.trustExpiresAt, nextSeq: 1, addresses: addresses, projectID: projectID))
    }

    /// The TLS client identity of the paired device.
    func identity(now: UInt64) throws -> SecIdentity {
        let record = try live(now: now)
        return try DeviceCertificate.identity(
            key: keys.load(record.channelKey), deviceID: record.deviceID, notAfter: record.trustExpiresAt)
    }

    /// Signs the next request in `KDM1` form. The daemon accepts only `seq == next_seq`; the counter moves
    /// on `acknowledge` or on the daemon's `resync` hint, so a lost message does not strand the pair.
    public func sign(_ payload: Data, now: UInt64) throws -> SignedMessage {
        let record = try live(now: now)
        guard payload.count <= 64 * 1024 else { throw PairingError.invalid }
        let signed = PairingWire.canonical("KNOBLER device-msg v1", [
            Data(record.deviceID.utf8), Data(record.macID.utf8),
            PairingWire.bigEndian(record.nextSeq), PairingWire.bigEndian(now), payload,
        ])
        var out = Data("KDM1".utf8)
        for id in [record.deviceID, record.macID] {
            out.append(UInt8(id.utf8.count))
            out.append(Data(id.utf8))
        }
        out.append(PairingWire.bigEndian(record.nextSeq))
        out.append(PairingWire.bigEndian(now))
        out.append(PairingWire.bigEndian(UInt32(payload.count)))
        out.append(payload)
        out.append(try P256Wire.signature(signed, with: keys.load(record.channelKey)))
        return SignedMessage(bytes: out, sequence: record.nextSeq)
    }

    public func acknowledge(_ sequence: UInt64) throws { try resync(next: sequence + 1) }

    /// The counter never moves backwards.
    public func resync(next: UInt64) throws {
        guard var record = try store.load(), next > record.nextSeq else { return }
        record.nextSeq = next
        try store.save(record)
    }

    /// The daemon said this device is revoked, or the owner unpaired: destroy the keys and the record.
    public func forget() throws {
        if let record = try store.load() {
            keys.delete(record.channelKey)
            keys.delete(record.approvalKey)
        }
        try store.delete()
    }

    private func live(now: UInt64) throws -> PairingRecord {
        guard let record = try store.load() else { throw PairingError.notPaired }
        guard now < record.trustExpiresAt else { throw PairingError.trustExpired }
        return record
    }
}
