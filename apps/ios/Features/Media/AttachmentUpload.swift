import CryptoKit
import Foundation
import KnoblerKit

public enum AttachmentError: Error, Equatable, Sendable {
    case tooLarge, hashMismatch, unreadable, stalled
}

/// A refusal of one chunk: the daemon names the offset it holds so the phone continues from there.
public struct OffsetRefusal: Error, Equatable, Sendable { public var expected: UInt64 }

/// A file or image chosen on the phone, already copied to a private temp file.
public struct AttachmentSource: Equatable, Sendable {
    public var name: String
    public var mime: String
    public var url: URL
    public var size: UInt64
    public init(name: String, mime: String, url: URL, size: UInt64) {
        self.name = name; self.mime = mime; self.url = url; self.size = size
    }

    public init(name: String, mime: String, url: URL) throws {
        guard let size = (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? NSNumber)?.uint64Value
        else { throw AttachmentError.unreadable }
        self.init(name: name, mime: mime, url: url, size: size)
    }
}

/// The daemon side of a resumable upload (`Uploads` in crates/knoblerd/src/media): declare hash and size,
/// append at explicit offsets, finish. Implemented over KCP for a paired Mac and in memory for tests.
public protocol AttachmentChannel: Sendable {
    /// Opens or resumes; returns the offset to continue from.
    func begin(hash: String, size: UInt64, name: String, mime: String) async throws -> UInt64
    /// Appends at `offset`; returns the new staged length. Throws `OffsetRefusal` when out of step.
    func append(hash: String, offset: UInt64, chunk: Data) async throws -> UInt64
    /// Verifies and stores. Returns the id of the stored attachment (its hash) and its journal sequence.
    func finish(hash: String, opId: String) async throws -> AttachmentReceipt
}

public struct AttachmentReceipt: Equatable, Sendable {
    public var hash: String
    public var seq: UInt64?
    public init(hash: String, seq: UInt64?) { self.hash = hash; self.seq = seq }
}

public enum AttachmentHash {
    public static let maxAttachment: UInt64 = 256 * 1024 * 1024

    /// Streams the file; never holds more than one chunk.
    public static func sha256Hex(of url: URL, chunk: Int = 256 * 1024) throws -> String {
        guard let handle = try? FileHandle(forReadingFrom: url) else { throw AttachmentError.unreadable }
        defer { try? handle.close() }
        var hasher = SHA256()
        while let data = try? handle.read(upToCount: chunk), !data.isEmpty { hasher.update(data: data) }
        return hex(hasher.finalize())
    }

    public static func hex(_ digest: SHA256.Digest) -> String { digest.map { String(format: "%02x", $0) }.joined() }
    public static func hex(of data: Data) -> String { hex(SHA256.hash(data: data)) }
}

/// Sends one file with resume. The hash is computed on the phone before anything leaves it, and the receipt is
/// accepted only if the daemon names the same hash.
public struct AttachmentUploader: Sendable {
    /// Under the phone listener's 64 KiB frame limit even after base64 and the signed envelope.
    public static let chunkSize = 32 * 1024

    public let channel: any AttachmentChannel
    public let chunkSize: Int

    public init(channel: any AttachmentChannel, chunkSize: Int = AttachmentUploader.chunkSize) {
        self.channel = channel
        self.chunkSize = chunkSize
    }

    public func upload(
        _ source: AttachmentSource, opId: String = UUID().uuidString,
        progress: @Sendable (UInt64) -> Void = { _ in }
    ) async throws -> AttachmentReceipt {
        guard source.size <= AttachmentHash.maxAttachment else { throw AttachmentError.tooLarge }
        let hash = try AttachmentHash.sha256Hex(of: source.url)
        var offset = try await channel.begin(hash: hash, size: source.size, name: source.name, mime: source.mime)
        guard let handle = try? FileHandle(forReadingFrom: source.url) else { throw AttachmentError.unreadable }
        defer { try? handle.close() }
        var resyncs = 0
        while offset < source.size {
            try handle.seek(toOffset: offset)
            guard let chunk = try handle.read(upToCount: chunkSize), !chunk.isEmpty else { throw AttachmentError.unreadable }
            do {
                let next = try await channel.append(hash: hash, offset: offset, chunk: chunk)
                // A daemon that does not advance would loop this forever.
                guard next > offset, next <= source.size else { throw AttachmentError.stalled }
                offset = next
                progress(offset)
            } catch let refusal as OffsetRefusal {
                // The daemon holds a different amount (an earlier answer was lost): continue from its offset.
                resyncs += 1
                guard resyncs <= 3, refusal.expected <= source.size else { throw AttachmentError.stalled }
                offset = refusal.expected
            }
        }
        let receipt = try await channel.finish(hash: hash, opId: opId)
        guard receipt.hash == hash else { throw AttachmentError.hashMismatch }
        return receipt
    }
}

/// KCP binding: `attachment.begin`, `attachment.append`, `attachment.finish` as signed commands. Chunks travel
/// base64 in `payload.data`. The daemon exposes these methods in a later task; see REPORT.md.
public struct KCPAttachmentChannel: AttachmentChannel {
    public typealias Send = @Sendable (_ method: String, _ payload: JSONObject) async throws -> JSONObject
    private let send: Send

    private let taskId: String?

    public init(taskId: String? = nil, send: @escaping Send) { self.taskId = taskId; self.send = send }

    /// `taskId` names the task the file belongs to; the daemon attaches the stored file to it on `finish`.
    public init(controller: ManagerController, projectId: ProjectId, taskId: String? = nil) {
        self.taskId = taskId
        self.send = { [weak controller] method, payload in
            guard let controller else { throw KCPClientError.notConnected }
            return try await controller.sendFeatureCommand(
                method: method, projectId: projectId, expectedRev: 0, payload: payload).result
        }
    }

    public func begin(hash: String, size: UInt64, name: String, mime: String) async throws -> UInt64 {
        let result = try await send("attachment.begin", [
            "hash": .string(hash), "size": .number(Decimal(size)), "name": .string(name), "mime": .string(mime),
        ])
        return result["offset"]?.uint64Value ?? 0
    }

    public func append(hash: String, offset: UInt64, chunk: Data) async throws -> UInt64 {
        let result = try await send("attachment.append", [
            "hash": .string(hash), "offset": .number(Decimal(offset)), "data": .string(chunk.base64EncodedString()),
        ])
        if let expected = result["expected_offset"]?.uint64Value { throw OffsetRefusal(expected: expected) }
        guard let next = result["offset"]?.uint64Value else { throw AttachmentError.stalled }
        return next
    }

    public func finish(hash: String, opId: String) async throws -> AttachmentReceipt {
        var payload: JSONObject = ["hash": .string(hash), "finish_op_id": .string(opId)]
        if let taskId { payload["task_id"] = .string(taskId) }
        let result = try await send("attachment.finish", payload)
        guard let stored = result["hash"]?.stringValue else { throw AttachmentError.hashMismatch }
        return AttachmentReceipt(hash: stored, seq: result["seq"]?.uint64Value)
    }
}
