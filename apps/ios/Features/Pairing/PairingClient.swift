import Foundation
import KnoblerKit

/// The Mac's answer to `device.pair` (what `kn device pair` prints), pasted into the phone.
public struct PairingInvitation: Equatable, Sendable {
    public var offer: PairingOffer
    public var addresses: [String]

    public init(text: String) throws {
        guard let line = text.split(whereSeparator: \.isNewline).first(where: { $0.contains("{") }),
              var object = try? JSONDecoder().decode(JSONObject.self, from: Data(line.utf8))
        else { throw PairingError.invalid }
        if let result = object["result"]?.objectValue { object = result }
        guard let code = object["code"]?.stringValue,
              let expires = object["code_expires_at"]?.uint64Value,
              let macID = object["mac_id"]?.stringValue,
              let macPublic = object["mac_public"]?.stringValue.flatMap(Data.init(hex:)), macPublic.count == 32,
              let addresses = object["addresses"]?.arrayValue?.compactMap(\.stringValue), !addresses.isEmpty
        else { throw PairingError.invalid }
        offer = PairingOffer(code: code, codeExpiresAt: expires, macID: macID, macPublic: macPublic)
        self.addresses = addresses
    }
}

extension Data {
    var hex: String { map { String(format: "%02x", $0) }.joined() }

    init?(hex: String) {
        let digits = Array(hex.utf8)
        guard digits.count % 2 == 0 else { return nil }
        var out = Data()
        for index in stride(from: 0, to: digits.count, by: 2) {
            guard let byte = UInt8(String(decoding: digits[index...index + 1], as: UTF8.self), radix: 16) else { return nil }
            out.append(byte)
        }
        self = out
    }
}

extension DevicePairing {
    /// Pairs over TLS with the Mac that issued the invitation. The phone's channel key must already have
    /// been announced to that Mac.
    public func pair(
        invitation: PairingInvitation, device: PreparedDevice, projectID: String, now: UInt64
    ) async throws {
        let pending = try begin(offer: invitation.offer, device: device, now: now)
        let identity = try DeviceCertificate.identity(
            key: keys.load(device.channelKey), deviceID: device.deviceID, notAfter: now + 90 * 24 * 60 * 60)
        var channel: MacChannel?
        var reached: Error = MacChannelError.unreachable
        for address in invitation.addresses {
            do {
                channel = try await MacChannel.open(
                    address: address, identity: identity, macPublic: invitation.offer.macPublic)
                break
            } catch { reached = error }
        }
        guard let channel else { throw reached }
        defer { channel.close() }

        let request = pending.request
        let body: JSONObject = [
            "type": .string("pair.request"), "device_id": .string(request.deviceID),
            "device_public": .string(request.devicePublic.hex), "se_public": .string(request.approvalPublic.hex),
            "code": .string(request.offer.code),
            "code_expires_at": .number(Decimal(request.offer.codeExpiresAt)),
            "mac_id": .string(request.offer.macID), "mac_public": .string(request.offer.macPublic.hex),
            "signature": .string(request.signature.hex),
        ]
        try await channel.writeFrame(JSONEncoder().encode(body))
        let answer = try JSONDecoder().decode(JSONObject.self, from: await channel.readFrame())
        if answer["type"]?.stringValue == "refused", let kind = answer["kind"]?.stringValue {
            throw MacRefusal(kind: kind)
        }
        guard answer["type"]?.stringValue == "pair.confirm",
              let trust = answer["trust_expires_at"]?.uint64Value,
              let signature = answer["signature"]?.stringValue.flatMap(Data.init(hex:))
        else { throw PairingError.invalid }
        try finish(
            pending, confirm: PairingConfirm(trustExpiresAt: trust, signature: signature),
            addresses: invitation.addresses, projectID: projectID, now: now)
    }
}
