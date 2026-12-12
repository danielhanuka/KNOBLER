import Foundation
import Security

/// A minimal self-signed X.509 v3 certificate over the channel key. The daemon pins the key and consults no
/// authority, so the certificate only has to carry the public key and parse. `SecIdentityCreate` pairs it
/// with the private key without storing either, which also works for a Secure Enclave key.
enum DeviceCertificate {
    static func identity(key: SecKey, deviceID: String, notAfter: UInt64) throws -> SecIdentity {
        let der = try certificate(key: key, deviceID: deviceID, notAfter: notAfter)
        guard let certificate = SecCertificateCreateWithData(nil, der as CFData),
              let identity = SecIdentityCreate(nil, certificate, key)
        else { throw PairingError.storage }
        return identity
    }

    static func certificate(key: SecKey, deviceID: String, notAfter: UInt64) throws -> Data {
        guard let publicKey = SecKeyCopyPublicKey(key),
              let point = SecKeyCopyExternalRepresentation(publicKey, nil) as Data?, point.count == 65
        else { throw PairingError.storage }
        let signatureAlgorithm = sequence(oid([0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02]))
        let name = sequence(tlv(0x31, sequence(oid([0x55, 0x04, 0x03]) + tlv(0x0C, Data(deviceID.utf8)))))
        let spki = sequence(
            sequence(oid([0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01]) + oid([0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07]))
                + bitString(point))
        let alternativeName = sequence(tlv(0x82, Data("\(deviceID).pairing.knobler.local".utf8)))
        let extensions = tlv(0xA3, sequence(sequence(oid([0x55, 0x1D, 0x11]) + tlv(0x04, alternativeName))))
        var serial = [UInt8](repeating: 0, count: 8)
        guard SecRandomCopyBytes(kSecRandomDefault, serial.count, &serial) == errSecSuccess else { throw PairingError.storage }
        serial[0] = serial[0] & 0x3F | 0x40
        let body = sequence(
            tlv(0xA0, tlv(0x02, Data([2]))) + tlv(0x02, Data(serial)) + signatureAlgorithm + name
                + sequence(time(1_704_067_200) + time(notAfter)) + name + spki + extensions)
        return sequence(body + signatureAlgorithm + bitString(try P256Wire.derSignature(body, with: key)))
    }

    private static func tlv(_ tag: UInt8, _ content: Data) -> Data {
        var out = Data([tag])
        if content.count < 0x80 {
            out.append(UInt8(content.count))
        } else if content.count < 0x100 {
            out.append(contentsOf: [0x81, UInt8(content.count)])
        } else {
            out.append(contentsOf: [0x82, UInt8(content.count >> 8), UInt8(content.count & 0xFF)])
        }
        return out + content
    }

    private static func sequence(_ content: Data) -> Data { tlv(0x30, content) }
    private static func oid(_ bytes: [UInt8]) -> Data { tlv(0x06, Data(bytes)) }
    private static func bitString(_ content: Data) -> Data { tlv(0x03, Data([0]) + content) }

    /// UTCTime until 2049, GeneralizedTime from 2050, as RFC 5280 requires.
    private static func time(_ seconds: UInt64) -> Data {
        var stamp = time_t(min(seconds, 253_402_300_799))
        var parts = tm()
        gmtime_r(&stamp, &parts)
        let year = Int(parts.tm_year) + 1900
        let rest = String(format: "%02d%02d%02d%02d%02dZ", parts.tm_mon + 1, parts.tm_mday, parts.tm_hour, parts.tm_min, parts.tm_sec)
        return year < 2050
            ? tlv(0x17, Data((String(format: "%02d", year % 100) + rest).utf8))
            : tlv(0x18, Data((String(year) + rest).utf8))
    }
}
