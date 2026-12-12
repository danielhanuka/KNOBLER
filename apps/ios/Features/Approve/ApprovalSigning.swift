import CryptoKit
import Foundation
import Security

// SEC-12 on the phone: a plan approval is a P-256 signature by the Secure Enclave approval key (`se_public`
// of the pairing) over the plan digest, plan revision, expiry and device id, made only after Face ID or
// Touch ID. The byte layout must match `approval_bytes` in `crates/knobler-policy/src/pairing/codec.rs`.

public enum ApprovalError: Error, Equatable, Sendable {
    /// Face ID / Touch ID was refused, cancelled, unavailable or not enrolled. Nothing was signed.
    case biometricFailed
    /// The plan digest is not 32 bytes of hex, so there is nothing the owner could have seen.
    case badDigest
    /// The phone is not paired, or trust has expired.
    case notPaired
    /// The approval key is gone or no longer usable (key deleted, biometric set changed). Only a new
    /// pairing creates a new key; the old pairing record has been destroyed.
    case keyLost
    /// The key could not be used for a reason that does not prove it is lost (device locked, storage busy).
    case keyUnavailable
}

/// What the daemon verifies. `biometric` is informational: the proof of Face ID is that the Secure Enclave
/// key signed at all, because the key's access control demands it.
public struct ApprovalSignature: Equatable, Sendable {
    public let planDigest: Data
    public let revision: UInt64
    public let expiresAt: UInt64
    public let deviceID: String
    /// 64-byte `r || s`.
    public let signature: Data
}

public enum ApprovalWire {
    /// Longest an approval may stay valid. The daemon should refuse anything longer.
    public static let maxLifetime: UInt64 = 120
    public static let defaultLifetime: UInt64 = 60

    /// `KNOBLER se-approval v1`: digest, revision, expiry, device id.
    public static func message(planDigest: Data, revision: UInt64, expiresAt: UInt64, deviceID: String) -> Data {
        PairingWire.canonical("KNOBLER se-approval v1", [
            planDigest, PairingWire.bigEndian(revision), PairingWire.bigEndian(expiresAt), Data(deviceID.utf8),
        ])
    }

    public static func digestBytes(_ hex: String) -> Data? {
        guard hex.utf8.count == 64, hex.utf8.allSatisfy({ $0.isASCIIHexDigit }) else { return nil }
        var out = Data()
        var index = hex.startIndex
        while index < hex.endIndex {
            let next = hex.index(index, offsetBy: 2)
            out.append(UInt8(hex[index..<next], radix: 16)!)
            index = next
        }
        return out
    }
}

private extension UInt8 {
    var isASCIIHexDigit: Bool { (48...57).contains(self) || (65...70).contains(self) || (97...102).contains(self) }
}

/// Finds the approval private key. Separate from `DeviceKeyStore.load` so that "this key is gone" is told
/// apart from "the device is locked right now": only the first destroys the pairing.
public protocol ApprovalKeyProvider: Sendable {
    func key(for reference: Data, authenticated: BiometricProof) throws -> SecKey
}

public struct DefaultApprovalKeyProvider: ApprovalKeyProvider {
    private let store: any DeviceKeyStore
    public init(store: any DeviceKeyStore) { self.store = store }

    public func key(for reference: Data, authenticated: BiometricProof) throws -> SecKey {
        #if os(iOS) && !targetEnvironment(simulator)
        // Secure Enclave reference: an application tag. The authenticated context lets the key sign once.
        var query: [String: Any] = [
            kSecClass as String: kSecClassKey, kSecAttrApplicationTag as String: reference,
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom, kSecReturnRef as String: true,
        ]
        if let context = authenticated.context { query[kSecUseAuthenticationContext as String] = context }
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        switch status {
        case errSecSuccess:
            guard let item, CFGetTypeID(item) == SecKeyGetTypeID() else { throw ApprovalError.keyLost }
            return item as! SecKey
        case errSecItemNotFound, errSecAuthFailed: throw ApprovalError.keyLost
        default: throw ApprovalError.keyUnavailable
        }
        #else
        do { return try store.load(reference) } catch { throw ApprovalError.keyLost }
        #endif
    }
}

/// Signs approvals. It holds no key material: the key comes from the pairing record on every call.
public struct ApprovalSigner: @unchecked Sendable {
    private let pairing: DevicePairing
    private let gate: any BiometricGate
    private let provider: any ApprovalKeyProvider

    public init(pairing: DevicePairing, gate: any BiometricGate, provider: (any ApprovalKeyProvider)? = nil) {
        self.pairing = pairing
        self.gate = gate
        self.provider = provider ?? DefaultApprovalKeyProvider(store: pairing.keys)
    }

    /// Face ID first, then the signature. If the biometric step fails nothing is signed and nothing is
    /// destroyed. If the key is lost the pairing is destroyed, so the owner must pair again.
    public func sign(
        planDigest: String, revision: UInt64, reason: String, now: UInt64,
        lifetime: UInt64 = ApprovalWire.defaultLifetime
    ) async throws -> ApprovalSignature {
        guard let digest = ApprovalWire.digestBytes(planDigest) else { throw ApprovalError.badDigest }
        guard let record = try? pairing.record(), now < record.trustExpiresAt else { throw ApprovalError.notPaired }
        let proof = try await gate.authenticate(reason: reason)
        do {
            let key = try provider.key(for: record.approvalKey, authenticated: proof)
            let expires = now + min(max(lifetime, 1), ApprovalWire.maxLifetime)
            let message = ApprovalWire.message(
                planDigest: digest, revision: revision, expiresAt: expires, deviceID: record.deviceID)
            guard let der = SecKeyCreateSignature(
                key, .ecdsaSignatureMessageX962SHA256, message as CFData, nil) as Data?,
                let raw = try? P256.Signing.ECDSASignature(derRepresentation: der).rawRepresentation
            else { throw ApprovalError.keyLost }
            return ApprovalSignature(
                planDigest: digest, revision: revision, expiresAt: expires, deviceID: record.deviceID, signature: raw)
        } catch ApprovalError.keyLost {
            try? pairing.forget()
            throw ApprovalError.keyLost
        }
    }
}
