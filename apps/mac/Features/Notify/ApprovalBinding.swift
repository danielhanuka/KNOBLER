import CryptoKit
import Foundation
import KnoblerKit
import LocalAuthentication
import Security

/// Why a notification approval was refused. Matches the T28 pairing checks the client can apply
/// before `plan.approve` leaves the machine: biometric, signature, binding, replay, expiry.
enum ApprovalVerifyError: Error, Equatable {
    case biometricRequired
    case unsigned
    case badSignature
    case stale
    case replayed
    case expired
    case invalid
    case secureEnclaveUnavailable
}

/// High-risk approval bound to a plan digest, revision and exclusive expiry (SEC-12, T28 `ApprovalProof`).
struct ApprovalProof: Equatable {
    var planDigest: Data
    var revision: UInt64
    var expiresAt: UInt64
    var deviceId: String
    var biometric: Bool
    var signature: Data?
    /// P-256 Secure Enclave signature over the same canonical bytes. Apple's enclave has no Ed25519.
    var secureEnclaveSignature: Data?

    var commandPayload: JSONObject {
        var object: JSONObject = [
            "plan_digest": .string(ApprovalHex.encode(planDigest)),
            "revision": .number(ApprovalHex.decimal(revision)),
            "expires_at": .number(ApprovalHex.decimal(expiresAt)),
            "device_id": .string(deviceId),
            "biometric": .bool(biometric),
        ]
        if let signature {
            object["signature"] = .string(ApprovalHex.encode(signature))
        }
        if let secureEnclaveSignature {
            object["se_p256_signature"] = .string(ApprovalHex.encode(secureEnclaveSignature))
        }
        return object
    }
}

enum ApprovalHex {
    static func encode(_ data: Data) -> String {
        data.map { String(format: "%02x", $0) }.joined()
    }

    static func decode(_ text: String) -> Data? {
        let bytes = Array(text.utf8)
        guard bytes.count % 2 == 0, bytes.allSatisfy(\.isHexDigit) else { return nil }
        var out = Data(capacity: bytes.count / 2)
        var index = 0
        while index < bytes.count {
            guard let byte = UInt8(String(bytes: [bytes[index], bytes[index + 1]], encoding: .utf8) ?? "", radix: 16) else {
                return nil
            }
            out.append(byte)
            index += 2
        }
        return out
    }

    static func decimal(_ value: UInt64) -> Decimal {
        Decimal(string: String(value)) ?? 0
    }
}

private extension UInt8 {
    var isHexDigit: Bool {
        (self >= 48 && self <= 57) || (self >= 65 && self <= 70) || (self >= 97 && self <= 102)
    }
}

/// Canonical `KNOBLER se-approval v1` bytes. Layout matches `approval_bytes` in knobler-policy:
/// domain, a zero byte, then each field as an 8-byte big-endian length plus the field.
enum ApprovalCanonical {
    static let domain = Data("KNOBLER se-approval v1".utf8)

    static func message(planDigest: Data, revision: UInt64, expiresAt: UInt64, deviceId: String) -> Data {
        var out = Data()
        out.append(domain)
        out.append(0)
        appendField(planDigest, to: &out)
        appendField(bigEndian(revision), to: &out)
        appendField(bigEndian(expiresAt), to: &out)
        appendField(Data(deviceId.utf8), to: &out)
        return out
    }

    static func signatureIdentity(_ signature: Data) -> String {
        let digest = SHA256.hash(data: signature)
        return "se:" + digest.map { String(format: "%02x", $0) }.joined()
    }

    static func validDeviceId(_ id: String) -> Bool {
        let bytes = Array(id.utf8)
        guard (1...64).contains(bytes.count) else { return false }
        return bytes.allSatisfy { byte in
            (byte >= 48 && byte <= 57)
                || (byte >= 65 && byte <= 90)
                || (byte >= 97 && byte <= 122)
                || byte == 46 || byte == 95 || byte == 45
        }
    }

    private static func bigEndian(_ value: UInt64) -> Data {
        var be = value.bigEndian
        return withUnsafeBytes(of: &be) { Data($0) }
    }

    private static func appendField(_ field: Data, to out: inout Data) {
        var length = UInt64(field.count).bigEndian
        withUnsafeBytes(of: &length) { out.append(contentsOf: $0) }
        out.append(field)
    }
}

/// Digest the approval is bound to. A daemon-supplied `plan_digest` wins; otherwise the bytes
/// are a SHA-256 of the proposal identity the notification showed.
enum PlanDigest {
    static func derive(from event: Event) -> Data {
        if let hex = event.payload?["plan_digest"]?.stringValue,
           let data = ApprovalHex.decode(hex), data.count == 32 {
            return data
        }
        var material = Data("KNOBLER plan-digest v1".utf8)
        material.append(0)
        material.append(contentsOf: Data(event.project_id.utf8))
        material.append(0)
        material.append(contentsOf: Data(event.entity.utf8))
        material.append(0)
        var rev = event.rev.bigEndian
        withUnsafeBytes(of: &rev) { material.append(contentsOf: $0) }
        if let paths = event.payload?["paths"]?.arrayValue?.compactMap(\.stringValue) {
            for path in paths {
                material.append(contentsOf: Data(path.utf8))
                material.append(0)
            }
        }
        return Data(SHA256.hash(data: material))
    }
}

@MainActor
protocol BiometricEvaluating: AnyObject {
    func evaluate(reason: String) async -> Bool
    /// The context that just succeeded. Keychain and the Secure Enclave reuse it so they do not prompt again.
    var authenticationContext: LAContext? { get }
}

@MainActor
protocol ApprovalKeyProviding: AnyObject {
    var signCount: Int { get }
    func sign(message: Data, context: LAContext?) throws -> Data
    func isValidSignature(_ signature: Data, for message: Data) -> Bool
}

@MainActor
protocol SecureEnclaveSigning: AnyObject {
    var signCount: Int { get }
    func sign(message: Data, context: LAContext?) throws -> Data
}

/// Touch ID (or Face ID on a Touch Bar-less Mac that reports biometrics). Passcode is not accepted.
@MainActor
final class TouchIDBiometricGate: BiometricEvaluating {
    private(set) var authenticationContext: LAContext?

    func evaluate(reason: String) async -> Bool {
        let context = LAContext()
        context.localizedFallbackTitle = ""
        // Long enough for the Keychain read and the Secure Enclave signature that follow this prompt.
        context.touchIDAuthenticationAllowableReuseDuration = 10
        var error: NSError?
        guard context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &error) else {
            authenticationContext = nil
            return false
        }
        do {
            let ok = try await context.evaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, localizedReason: reason)
            authenticationContext = ok ? context : nil
            return ok
        } catch {
            authenticationContext = nil
            return false
        }
    }

    /// Non-interactive probe. Does not prompt.
    static func probe() -> String {
        let context = LAContext()
        var error: NSError?
        let ok = context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &error)
        let message = error.map { "\($0.domain) \($0.code)" } ?? "nil"
        return "canEvaluate=\(ok) biometryType=\(context.biometryType.rawValue) error=\(message)"
    }
}

/// Ed25519 approval key. The private key stays in the Keychain item and is read only while signing.
@MainActor
final class KeychainApprovalKey: ApprovalKeyProviding {
    private(set) var signCount = 0
    private var cached: Curve25519.Signing.PrivateKey?
    private let service = "app.knobler.mac.notify.approval"
    private let account = "ed25519-approval"

    func sign(message: Data, context: LAContext?) throws -> Data {
        // A missing context would make SecItemCopyMatching prompt or block. Fail closed instead.
        guard let context else { throw ApprovalVerifyError.biometricRequired }
        let key = try loadOrCreate(context: context)
        signCount += 1
        return try key.signature(for: message)
    }

    func isValidSignature(_ signature: Data, for message: Data) -> Bool {
        guard let cached else { return false }
        return cached.publicKey.isValidSignature(signature, for: message)
    }

    private func loadOrCreate(context: LAContext) throws -> Curve25519.Signing.PrivateKey {
        if let cached { return cached }
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
            kSecUseAuthenticationContext as String: context,
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        if status == errSecSuccess {
            guard let data = item as? Data, let key = try? Curve25519.Signing.PrivateKey(rawRepresentation: data) else {
                throw ApprovalVerifyError.invalid
            }
            cached = key
            return key
        }
        // Any other status (including an authentication failure) must not mint a second key.
        guard status == errSecItemNotFound else {
            throw ApprovalVerifyError.biometricRequired
        }
        let created = Curve25519.Signing.PrivateKey()
        let access = SecAccessControlCreateWithFlags(
            nil,
            kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
            .biometryCurrentSet,
            nil
        )
        var insert: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecValueData as String: created.rawRepresentation,
        ]
        if let access {
            insert[kSecAttrAccessControl as String] = access
        }
        let addStatus = SecItemAdd(insert as CFDictionary, nil)
        guard addStatus == errSecSuccess || addStatus == errSecDuplicateItem else {
            throw ApprovalVerifyError.invalid
        }
        cached = created
        return created
    }
}

/// P-256 key in the Secure Enclave. Used only after the biometric gate has succeeded.
/// The enclave signs the same canonical message; it cannot produce the Ed25519 proof T28 verifies.
@MainActor
final class AppleSecureEnclaveSigner: SecureEnclaveSigning {
    private(set) var signCount = 0
    private var key: SecureEnclave.P256.Signing.PrivateKey?

    static var isAvailable: Bool { SecureEnclave.isAvailable }

    func sign(message: Data, context: LAContext?) throws -> Data {
        guard let context else { throw ApprovalVerifyError.biometricRequired }
        guard SecureEnclave.isAvailable else { throw ApprovalVerifyError.secureEnclaveUnavailable }
        if let existing = key {
            key = try SecureEnclave.P256.Signing.PrivateKey(
                dataRepresentation: existing.dataRepresentation,
                authenticationContext: context
            )
        } else {
            let access = SecAccessControlCreateWithFlags(
                nil,
                kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
                [.privateKeyUsage, .biometryCurrentSet],
                nil
            )
            guard let access else { throw ApprovalVerifyError.secureEnclaveUnavailable }
            key = try SecureEnclave.P256.Signing.PrivateKey(
                compactRepresentable: true,
                accessControl: access,
                authenticationContext: context
            )
        }
        guard let key else { throw ApprovalVerifyError.secureEnclaveUnavailable }
        signCount += 1
        return try key.signature(for: message).rawRepresentation
    }
}

@MainActor
final class MemoryApprovalKey: ApprovalKeyProviding {
    private let key = Curve25519.Signing.PrivateKey()
    private(set) var signCount = 0

    func sign(message: Data, context: LAContext?) throws -> Data {
        signCount += 1
        return try key.signature(for: message)
    }

    func isValidSignature(_ signature: Data, for message: Data) -> Bool {
        key.publicKey.isValidSignature(signature, for: message)
    }
}

@MainActor
final class ScriptedBiometricGate: BiometricEvaluating {
    var allow: Bool
    private(set) var evaluations = 0
    /// Runs inside `evaluate`, before the result. Tests move the clock here to imitate a slow prompt.
    var duringEvaluation: (@MainActor () -> Void)?

    init(allow: Bool) {
        self.allow = allow
    }

    var authenticationContext: LAContext? { nil }

    func evaluate(reason: String) async -> Bool {
        evaluations += 1
        duringEvaluation?()
        return allow
    }
}

@MainActor
final class ScriptedEnclave: SecureEnclaveSigning {
    private(set) var signCount = 0
    var fail = false

    func sign(message: Data, context: LAContext?) throws -> Data {
        if fail { throw ApprovalVerifyError.secureEnclaveUnavailable }
        signCount += 1
        let digest = SHA256.hash(data: message)
        return Data(digest) + Data(digest)
    }
}

/// Signs and checks one device's approvals. The signing keys are not touched when `biometric` is false.
@MainActor
final class ApprovalSigner {
    let deviceId: String
    let keys: any ApprovalKeyProviding
    let enclave: any SecureEnclaveSigning
    private var seenSignatureIdentities: Set<String> = []

    init(deviceId: String, keys: any ApprovalKeyProviding, enclave: any SecureEnclaveSigning) {
        self.deviceId = deviceId
        self.keys = keys
        self.enclave = enclave
    }

    func sign(
        planDigest: Data,
        revision: UInt64,
        expiresAt: UInt64,
        now: UInt64,
        biometric: Bool,
        context: LAContext? = nil
    ) throws -> ApprovalProof {
        guard biometric else { throw ApprovalVerifyError.biometricRequired }
        guard now < expiresAt else { throw ApprovalVerifyError.expired }
        guard planDigest.count == 32, ApprovalCanonical.validDeviceId(deviceId) else {
            throw ApprovalVerifyError.invalid
        }
        let message = ApprovalCanonical.message(
            planDigest: planDigest,
            revision: revision,
            expiresAt: expiresAt,
            deviceId: deviceId
        )
        let secureEnclaveSignature = try enclave.sign(message: message, context: context)
        let signature = try keys.sign(message: message, context: context)
        return ApprovalProof(
            planDigest: planDigest,
            revision: revision,
            expiresAt: expiresAt,
            deviceId: deviceId,
            biometric: true,
            signature: signature,
            secureEnclaveSignature: secureEnclaveSignature
        )
    }

    /// Order matches `PairingRegistry::verify_approval`: biometric, signature, binding, replay, expiry.
    @discardableResult
    func verify(
        proof: ApprovalProof,
        expectedDigest: Data,
        expectedRevision: UInt64,
        now: UInt64
    ) -> Result<Void, ApprovalVerifyError> {
        if !proof.biometric {
            return .failure(.biometricRequired)
        }
        guard let signature = proof.signature, signature.count == 64 else {
            return .failure(.unsigned)
        }
        guard proof.planDigest.count == 32,
              expectedDigest.count == 32,
              ApprovalCanonical.validDeviceId(proof.deviceId) else {
            return .failure(.invalid)
        }
        let message = ApprovalCanonical.message(
            planDigest: proof.planDigest,
            revision: proof.revision,
            expiresAt: proof.expiresAt,
            deviceId: proof.deviceId
        )
        guard keys.isValidSignature(signature, for: message) else {
            return .failure(.badSignature)
        }
        if proof.planDigest != expectedDigest || proof.revision != expectedRevision {
            return .failure(.stale)
        }
        let identity = ApprovalCanonical.signatureIdentity(signature)
        if seenSignatureIdentities.contains(identity) {
            return .failure(.replayed)
        }
        if now >= proof.expiresAt {
            return .failure(.expired)
        }
        seenSignatureIdentities.insert(identity)
        return .success(())
    }
}
