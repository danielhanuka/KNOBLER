import Foundation
import Network
import Security

public enum MacChannelError: Error, Equatable, Sendable {
    case offLAN, unreachable, closed, tooLarge
}

/// One mutual TLS 1.3 connection to the daemon's phone listener: u32-length frames, after both sides write
/// and read the `KOK1` marker. The Mac is accepted only if its certificate carries the paired key.
final class MacChannel: @unchecked Sendable {
    private static let marker = Data("KOK1".utf8)
    private static let maxFrame = 64 * 1024 + 256
    private static let timeout: TimeInterval = 5

    private let connection: NWConnection
    private let queue = DispatchQueue(label: "app.knobler.ios.mac-channel")

    private init(connection: NWConnection) { self.connection = connection }

    deinit { connection.cancel() }

    /// Splits `host:port` or `[v6]:port` and refuses anything outside the local network (SEC-06).
    static func endpoint(_ address: String) throws -> (NWEndpoint.Host, NWEndpoint.Port) {
        guard let colon = address.lastIndex(of: ":"), let number = UInt16(address[address.index(after: colon)...]),
              let port = NWEndpoint.Port(rawValue: number)
        else { throw MacChannelError.unreachable }
        let host = String(address[..<colon]).trimmingCharacters(in: CharacterSet(charactersIn: "[]"))
        guard isApprovedLAN(host) else { throw MacChannelError.offLAN }
        return (NWEndpoint.Host(host), port)
    }

    static func isApprovedLAN(_ host: String) -> Bool {
        if let v4 = IPv4Address(host) {
            let b = [UInt8](v4.rawValue)
            return b[0] == 127 || b[0] == 10 || (b[0] == 172 && (16...31).contains(b[1]))
                || (b[0] == 192 && b[1] == 168) || (b[0] == 169 && b[1] == 254)
        }
        if let v6 = IPv6Address(host) {
            let b = [UInt8](v6.rawValue)
            return v6 == IPv6Address.loopback || b[0] & 0xFE == 0xFC || (b[0] == 0xFE && b[1] & 0xC0 == 0x80)
        }
        return false
    }

    static func open(address: String, identity: SecIdentity, macPublic: Data) async throws -> MacChannel {
        let (host, port) = try endpoint(address)
        guard let local = sec_identity_create(identity) else { throw MacChannelError.unreachable }
        let tls = NWProtocolTLS.Options()
        let options = tls.securityProtocolOptions
        sec_protocol_options_set_min_tls_protocol_version(options, .TLSv13)
        sec_protocol_options_set_max_tls_protocol_version(options, .TLSv13)
        sec_protocol_options_set_local_identity(options, local)
        let queue = DispatchQueue(label: "app.knobler.ios.mac-channel.verify")
        sec_protocol_options_set_verify_block(options, { _, trust, complete in
            let secTrust = sec_trust_copy_ref(trust).takeRetainedValue()
            guard let chain = SecTrustCopyCertificateChain(secTrust) as? [SecCertificate], chain.count == 1,
                  let key = SecCertificateCopyKey(chain[0]), let x = try? P256Wire.x(of: key)
            else { return complete(false) }
            complete(x == macPublic)
        }, queue)
        let parameters = NWParameters(tls: tls)
        parameters.preferNoProxies = true
        let channel = MacChannel(connection: NWConnection(host: host, port: port, using: parameters))
        try await channel.start()
        try await channel.send(marker)
        guard try await channel.receive(marker.count) == marker else {
            channel.close()
            throw MacChannelError.closed
        }
        return channel
    }

    func close() { connection.cancel() }

    func writeFrame(_ body: Data) async throws {
        guard body.count <= Self.maxFrame else { throw MacChannelError.tooLarge }
        try await send(PairingWire.bigEndian(UInt32(body.count)) + body)
    }

    func readFrame() async throws -> Data {
        let length = try await receive(4).reduce(0) { $0 << 8 | Int($1) }
        guard length > 0, length <= Self.maxFrame else { throw MacChannelError.tooLarge }
        return try await receive(length)
    }

    /// Runs one Network.framework operation; a stall cancels the connection, which fails the operation.
    private func bounded<T: Sendable>(
        _ operation: (@escaping @Sendable (Result<T, MacChannelError>) -> Void) -> Void
    ) async throws -> T {
        let watchdog = DispatchWorkItem { [connection] in connection.cancel() }
        queue.asyncAfter(deadline: .now() + Self.timeout, execute: watchdog)
        defer { watchdog.cancel() }
        return try await withCheckedThrowingContinuation { continuation in
            operation { continuation.resume(with: $0) }
        }
    }

    private func start() async throws {
        let once = Once()
        do {
            let _: Bool = try await bounded { done in
                connection.stateUpdateHandler = { state in
                    switch state {
                    case .ready: if once.claim() { done(.success(true)) }
                    case .waiting, .failed, .cancelled:
                        if once.claim() { done(.failure(.unreachable)) }
                    default: break
                    }
                }
                connection.start(queue: queue)
            }
        } catch {
            close()
            throw error
        }
    }

    private func send(_ data: Data) async throws {
        let _: Bool = try await bounded { done in
            connection.send(content: data, completion: .contentProcessed { error in
                done(error == nil ? .success(true) : .failure(.closed))
            })
        }
    }

    private func receive(_ count: Int) async throws -> Data {
        try await bounded { done in
            connection.receive(minimumIncompleteLength: count, maximumLength: count) { data, _, _, _ in
                if let data, data.count == count { done(.success(data)) } else { done(.failure(.closed)) }
            }
        }
    }

    private final class Once: @unchecked Sendable {
        private let lock = NSLock()
        private var used = false
        func claim() -> Bool {
            lock.withLock {
                if used { return false }
                used = true
                return true
            }
        }
    }
}
