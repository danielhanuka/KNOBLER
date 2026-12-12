import Foundation
import LocalAuthentication
import Security

/// Evidence that the owner just passed Face ID or Touch ID. The Secure Enclave key reads it from `context`.
public struct BiometricProof: @unchecked Sendable {
    public let context: LAContext?
    public init(context: LAContext?) { self.context = context }
}

public protocol BiometricGate: Sendable {
    /// Throws `ApprovalError.biometricFailed` unless the owner passed a biometric check.
    func authenticate(reason: String) async throws -> BiometricProof
}

/// Face ID or Touch ID only. The device passcode is never accepted as a fallback, so a person who knows the
/// passcode but is not the enrolled owner cannot approve.
public struct LocalAuthenticationGate: BiometricGate {
    public init() {}

    public func authenticate(reason: String) async throws -> BiometricProof {
        let context = LAContext()
        context.localizedFallbackTitle = ""
        context.touchIDAuthenticationAllowableReuseDuration = 0
        var failure: NSError?
        guard context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &failure) else {
            throw ApprovalError.biometricFailed
        }
        do {
            guard try await context.evaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, localizedReason: reason)
            else { throw ApprovalError.biometricFailed }
        } catch {
            throw ApprovalError.biometricFailed
        }
        return BiometricProof(context: context)
    }
}

/// For tests and the simulator: a scripted outcome.
public struct ScriptedGate: BiometricGate {
    public let passes: Bool
    public init(passes: Bool) { self.passes = passes }
    public func authenticate(reason: String) async throws -> BiometricProof {
        guard passes else { throw ApprovalError.biometricFailed }
        return BiometricProof(context: nil)
    }
}

/// Key store for a paired phone: the channel key as before, and an approval key that only Face ID or Touch
/// ID can use. `.biometryCurrentSet` also invalidates the key when the enrolled fingers or face change, which
/// is the "key loss requires re-pairing" rule. Use it in place of `defaultDeviceKeyStore()`.
public struct BiometricDeviceKeyStore: DeviceKeyStore {
    private let base: any DeviceKeyStore

    public init(base: any DeviceKeyStore = defaultDeviceKeyStore()) { self.base = base }

    public func create(_ purpose: KeyPurpose) throws -> Data {
        #if os(iOS) && !targetEnvironment(simulator)
        guard purpose == .approval else { return try base.create(purpose) }
        guard let access = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, [.privateKeyUsage, .biometryCurrentSet], nil)
        else { throw PairingError.storage }
        let tag = Data("app.knobler.ios.approval.\(UUID().uuidString)".utf8)
        let attributes: [String: Any] = [
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrKeySizeInBits as String: 256,
            kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
            kSecPrivateKeyAttrs as String: [
                kSecAttrIsPermanent as String: true, kSecAttrApplicationTag as String: tag,
                kSecAttrAccessControl as String: access,
            ] as [String: Any],
        ]
        guard SecKeyCreateRandomKey(attributes as CFDictionary, nil) != nil else { throw PairingError.storage }
        return tag
        #else
        return try base.create(purpose)
        #endif
    }

    public func load(_ reference: Data) throws -> SecKey { try base.load(reference) }
    public func delete(_ reference: Data) { base.delete(reference) }
}
