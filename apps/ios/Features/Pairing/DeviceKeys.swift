import CryptoKit
import Foundation
import Security

// The phone's two P-256 keys (D-17): one authenticates the TLS channel and signs messages, the other is the
// approval key whose public half is `se_public`. A `reference` is what the pairing record stores.

public enum KeyPurpose: Sendable { case channel, approval }

public protocol DeviceKeyStore: Sendable {
    func create(_ purpose: KeyPurpose) throws -> Data
    func load(_ reference: Data) throws -> SecKey
    func delete(_ reference: Data)
}

/// Software keys for the simulator and the host tests. The reference holds the private key itself, so it is
/// only as protected as the pairing record that stores it.
public struct SoftwareKeyStore: DeviceKeyStore {
    public init() {}

    private static let attributes: [String: Any] = [
        kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
        kSecAttrKeySizeInBits as String: 256,
    ]

    public func create(_ purpose: KeyPurpose) throws -> Data {
        guard let key = SecKeyCreateRandomKey(Self.attributes as CFDictionary, nil),
              let data = SecKeyCopyExternalRepresentation(key, nil) as Data?
        else { throw PairingError.storage }
        return data
    }

    public func load(_ reference: Data) throws -> SecKey {
        var attributes = Self.attributes
        attributes[kSecAttrKeyClass as String] = kSecAttrKeyClassPrivate
        guard let key = SecKeyCreateWithData(reference as CFData, attributes as CFDictionary, nil)
        else { throw PairingError.storage }
        return key
    }

    public func delete(_ reference: Data) {}
}

/// Non-exportable Secure Enclave keys. The approval key additionally requires Face ID or the passcode.
public struct SecureEnclaveKeyStore: DeviceKeyStore {
    public init() {}

    public func create(_ purpose: KeyPurpose) throws -> Data {
        let flags: SecAccessControlCreateFlags =
            purpose == .approval ? [.privateKeyUsage, .userPresence] : [.privateKeyUsage]
        guard let access = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, flags, nil)
        else { throw PairingError.storage }
        let tag = Data("app.knobler.ios.key.\(UUID().uuidString)".utf8)
        let attributes: [String: Any] = [
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrKeySizeInBits as String: 256,
            kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
            kSecPrivateKeyAttrs as String: [
                kSecAttrIsPermanent as String: true,
                kSecAttrApplicationTag as String: tag,
                kSecAttrAccessControl as String: access,
            ] as [String: Any],
        ]
        guard SecKeyCreateRandomKey(attributes as CFDictionary, nil) != nil else { throw PairingError.storage }
        return tag
    }

    private func query(_ reference: Data) -> [String: Any] {
        [kSecClass as String: kSecClassKey, kSecAttrApplicationTag as String: reference,
         kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom]
    }

    public func load(_ reference: Data) throws -> SecKey {
        var request = query(reference)
        request[kSecReturnRef as String] = true
        var item: CFTypeRef?
        guard SecItemCopyMatching(request as CFDictionary, &item) == errSecSuccess, let item,
              CFGetTypeID(item) == SecKeyGetTypeID()
        else { throw PairingError.storage }
        return item as! SecKey
    }

    public func delete(_ reference: Data) { SecItemDelete(query(reference) as CFDictionary) }
}

/// The platform default: the Secure Enclave on a physical iPhone, software keys elsewhere.
public func defaultDeviceKeyStore() -> any DeviceKeyStore {
    #if os(iOS) && !targetEnvironment(simulator)
    SecureEnclaveKeyStore()
    #else
    SoftwareKeyStore()
    #endif
}

/// The wire formats of `knobler-policy/pairing`: a public key is the 32-byte x-coordinate, a signature is
/// the 64-byte `r || s`.
enum P256Wire {
    static func publicX(of key: SecKey) throws -> Data {
        guard let publicKey = SecKeyCopyPublicKey(key) else { throw PairingError.storage }
        return try x(of: publicKey)
    }

    static func x(of publicKey: SecKey) throws -> Data {
        guard let point = SecKeyCopyExternalRepresentation(publicKey, nil) as Data?,
              point.count == 65, point.first == 4
        else { throw PairingError.invalid }
        return Data(point.dropFirst().prefix(32))
    }

    static func derSignature(_ message: Data, with key: SecKey) throws -> Data {
        guard let signature = SecKeyCreateSignature(
            key, .ecdsaSignatureMessageX962SHA256, message as CFData, nil) as Data?
        else { throw PairingError.storage }
        return signature
    }

    static func signature(_ message: Data, with key: SecKey) throws -> Data {
        try P256.Signing.ECDSASignature(derRepresentation: derSignature(message, with: key)).rawRepresentation
    }

    /// Only x travels, so both points with that x are tried.
    static func verify(_ signature: Data, of message: Data, x: Data) -> Bool {
        guard x.count == 32,
              let parsed = try? P256.Signing.ECDSASignature(rawRepresentation: signature) else { return false }
        return [UInt8(2), 3].contains { prefix in
            guard let key = try? P256.Signing.PublicKey(compressedRepresentation: Data([prefix]) + x) else { return false }
            return key.isValidSignature(parsed, for: message)
        }
    }
}
