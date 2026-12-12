import Foundation
import KnoblerKit

/// A refusal frame from the daemon: a stable kind and, for a replay, the sequence number it expects.
public struct MacRefusal: Error, Equatable, Sendable {
    public var kind: String
    public var nextSeq: UInt64?
}

/// What the daemon answered to one signed message.
struct MacReply {
    var response: KCPIncomingMessage
    var events: [Event]

    init(frame: Data) throws {
        let object = try JSONDecoder().decode(JSONObject.self, from: frame)
        if object["type"]?.stringValue == "refused", let kind = object["kind"]?.stringValue {
            throw MacRefusal(kind: kind, nextSeq: object["next_seq"]?.uint64Value)
        }
        guard object["type"]?.stringValue == "reply", let body = object["response"],
              let items = object["events"]?.arrayValue
        else { throw KCPTransportError.decodingFailed("phone frame") }
        response = try KCPIncomingMessage.decode(from: JSONEncoder().encode(body))
        events = try items.map { try JSONDecoder().decode(Event.self, from: JSONEncoder().encode($0)) }
    }
}

/// KCP over the paired device channel. The daemon pushes nothing to a phone: events arrive with replies, so
/// after `events.subscribe` the transport asks again on a timer and after every command. The interval stays
/// under the listener's 5 second idle limit.
public actor KCPPhoneTransport: KCPTransport {
    public nonisolated let messages: AsyncThrowingStream<KCPIncomingMessage, Error>
    private let continuation: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation

    private let pairing: DevicePairing
    private let pollInterval: Duration
    private let onRevoked: @Sendable () async -> Void
    private let clock: @Sendable () -> UInt64

    private var channel: MacChannel?
    private var lastUse = ContinuousClock.now
    private var closed = false
    private var subscription: Command?
    private var lastSeq: UInt64 = 0
    private var pollTask: Task<Void, Never>?
    private var tail: Task<Void, Never>?

    public init(
        pairing: DevicePairing, pollInterval: Duration = .seconds(2),
        clock: @escaping @Sendable () -> UInt64 = { UInt64(Date().timeIntervalSince1970) },
        onRevoked: @escaping @Sendable () async -> Void = {}
    ) {
        self.pairing = pairing
        self.pollInterval = pollInterval
        self.clock = clock
        self.onRevoked = onRevoked
        var captured: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation!
        messages = AsyncThrowingStream { captured = $0 }
        continuation = captured
    }

    public func connect() async throws {
        closed = false
        try await openChannel()
    }

    public func disconnect() async { shutDown(error: nil) }

    public func send(_ command: Command) async throws {
        let reply = try await serialized { try await self.exchange(command) }
        if command.method == "events.subscribe" {
            subscription = command
            lastSeq = max(lastSeq, command.params.from_seq ?? 0)
        }
        deliver(reply.events)
        continuation.yield(reply.response)
        if command.method != "events.subscribe" {
            // A command's events follow on the next request; a failure here does not undo the command.
            try? await poll()
        } else if pollTask == nil {
            startPolling()
        }
    }

    /// Reads what happened since the last delivered event.
    public func poll() async throws {
        guard var command = subscription, !closed else { return }
        command.id = "phone-poll"
        command.params.op_id = "phone-poll-\(UUID().uuidString)"
        command.params.from_seq = lastSeq
        let request = command
        let reply = try await serialized {
            var fresh = request
            fresh.params.from_seq = await self.lastSeq
            let reply = try await self.exchange(fresh)
            await self.deliver(reply.events)
            return reply
        }
        if case .error(let response) = reply.response { throw KCPClientError.rpcError(response) }
    }

    private func startPolling() {
        pollTask = Task { [weak self, pollInterval] in
            while !Task.isCancelled {
                try? await Task.sleep(for: pollInterval)
                guard let self, !Task.isCancelled else { return }
                do { try await self.poll() } catch {
                    await self.shutDown(error: error)
                    return
                }
            }
        }
    }

    private func deliver(_ events: [Event]) {
        for event in events where event.seq > lastSeq {
            lastSeq = event.seq
            continuation.yield(.event(event))
        }
    }

    /// One request on the wire at a time: the sequence number makes the order significant.
    private func serialized<T: Sendable>(_ body: @escaping @Sendable () async throws -> T) async throws -> T {
        let previous = tail
        let task = Task<T, Error> {
            await previous?.value
            return try await body()
        }
        tail = Task { _ = try? await task.value }
        return try await task.value
    }

    private func openChannel() async throws {
        channel?.close()
        channel = nil
        guard let record = try pairing.record() else { throw PairingError.notPaired }
        let identity = try pairing.identity(now: clock())
        var failure: Error = MacChannelError.unreachable
        for address in record.addresses {
            do {
                channel = try await MacChannel.open(address: address, identity: identity, macPublic: record.macPublic)
                lastUse = .now
                return
            } catch { failure = error }
        }
        throw failure
    }

    /// Signs, sends and reads one command. A message whose answer was lost is never sent again: its outcome
    /// is unknown and the owner decides. Only a refused sequence number is signed again, once.
    private func exchange(_ command: Command) async throws -> MacReply {
        guard !closed else { throw KCPTransportError.notConnected }
        let payload = try JSONEncoder().encode(command)
        var resynced = false
        while true {
            if channel == nil || lastUse.duration(to: .now) > .seconds(4) { try await openChannel() }
            guard let channel else { throw KCPTransportError.notConnected }
            let message = try pairing.sign(payload, now: clock())
            do {
                try await channel.writeFrame(message.bytes)
                let reply = try MacReply(frame: await channel.readFrame())
                lastUse = .now
                try pairing.acknowledge(message.sequence)
                return reply
            } catch let refusal as MacRefusal {
                channel.close()
                self.channel = nil
                if refusal.kind == "replayed", let next = refusal.nextSeq, next > message.sequence, !resynced {
                    resynced = true
                    try pairing.resync(next: next)
                    continue
                }
                if refusal.kind == "device_revoked" {
                    try pairing.forget()
                    shutDown(error: refusal)
                    await onRevoked()
                }
                throw refusal
            } catch {
                channel.close()
                self.channel = nil
                throw error
            }
        }
    }

    private func shutDown(error: Error?) {
        guard !closed else { return }
        closed = true
        pollTask?.cancel()
        pollTask = nil
        channel?.close()
        channel = nil
        if let error { continuation.finish(throwing: error) } else { continuation.finish() }
    }
}
