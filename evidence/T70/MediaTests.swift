import CryptoKit
import Foundation
import Testing
import KnoblerKit
@testable import KnoblerPhone

/// In-memory twin of the daemon's `Uploads` (crates/knoblerd/src/media/mod.rs): same offset, overrun and
/// hash-verification rules, so the phone logic is tested against the real protocol shape.
private actor LoopbackDaemon: AttachmentChannel {
    var staged: [String: Data] = [:]
    var sizes: [String: UInt64] = [:]
    var stored: [String: Data] = [:]
    var dropAnswerOnce = false
    var corrupt = false

    func setDropAnswerOnce() { dropAnswerOnce = true }
    func setCorrupt() { corrupt = true }

    func begin(hash: String, size: UInt64, name: String, mime: String) async throws -> UInt64 {
        if sizes[hash] != size { sizes[hash] = size; staged[hash] = Data() }
        return UInt64(staged[hash]?.count ?? 0)
    }

    func append(hash: String, offset: UInt64, chunk: Data) async throws -> UInt64 {
        let have = UInt64(staged[hash]?.count ?? 0)
        guard offset == have else { throw OffsetRefusal(expected: have) }
        staged[hash, default: Data()].append(corrupt ? Data(repeating: 0, count: chunk.count) : chunk)
        let now = UInt64(staged[hash]!.count)
        if dropAnswerOnce { dropAnswerOnce = false; throw OffsetRefusal(expected: now) } // answer lost; bytes kept
        return now
    }

    func finish(hash: String, opId: String) async throws -> AttachmentReceipt {
        guard let data = staged[hash], UInt64(data.count) == sizes[hash] else { throw AttachmentError.stalled }
        guard AttachmentHash.hex(of: data) == hash else { staged[hash] = nil; throw AttachmentError.hashMismatch }
        stored[hash] = data
        staged[hash] = nil
        return AttachmentReceipt(hash: hash, seq: 7)
    }

    func storedBytes(_ hash: String) -> Data? { stored[hash] }
}

private let scratch = URL(fileURLWithPath: ProcessInfo.processInfo.environment["TMPDIR"] ?? NSTemporaryDirectory())

private func temp(_ bytes: Data) throws -> URL {
    let url = scratch.appendingPathComponent("media-\(UUID().uuidString)")
    try bytes.write(to: url)
    return url
}

private func pattern(_ n: Int) -> Data { Data((0..<n).map { UInt8(truncatingIfNeeded: $0 &* 31 &+ 7) }) }

private actor CallLog {
    var all: [(String, JSONObject)] = []
    func add(_ method: String, _ payload: JSONObject) { all.append((method, payload)) }
}

@Suite struct MediaTests {
    @Test func fileAppearsInTaskWithMatchingHash() async throws {
        let bytes = pattern(100_000)
        let url = try temp(bytes)
        defer { try? FileManager.default.removeItem(at: url) }
        let daemon = LoopbackDaemon()
        let source = try AttachmentSource(name: "report.bin", mime: "application/octet-stream", url: url)
        let receipt = try await AttachmentUploader(channel: daemon, chunkSize: 8192).upload(source)
        let expected = AttachmentHash.hex(of: bytes)
        #expect(receipt.hash == expected)
        #expect(await daemon.storedBytes(expected) == bytes)
        // Independent check with the system tool, not our own code.
        let shasum = Process()
        shasum.executableURL = URL(fileURLWithPath: "/usr/bin/shasum")
        shasum.arguments = ["-a", "256", url.path]
        let pipe = Pipe()
        shasum.standardOutput = pipe
        try shasum.run(); shasum.waitUntilExit()
        let out = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        #expect(out.hasPrefix(expected))
    }

    @Test @MainActor func imageSentThroughModelAppearsWithHash() async throws {
        let jpeg = Data([0xFF, 0xD8, 0xFF, 0xE0]) + pattern(70_000) + Data([0xFF, 0xD9])
        let daemon = LoopbackDaemon()
        let model = AttachmentModel(channel: daemon, scratch: scratch)
        await model.send(imageData: jpeg, name: "camera.jpg")
        let hash = AttachmentHash.hex(of: jpeg)
        #expect(model.sent.map(\.hash) == [hash])
        #expect(model.notice == nil)
        #expect(await daemon.storedBytes(hash) == jpeg)
    }

    @Test func interruptedUploadResumesFromDaemonOffset() async throws {
        let bytes = pattern(50_000)
        let url = try temp(bytes)
        defer { try? FileManager.default.removeItem(at: url) }
        let daemon = LoopbackDaemon()
        await daemon.setDropAnswerOnce()
        let source = try AttachmentSource(name: "a", mime: "x/y", url: url)
        let receipt = try await AttachmentUploader(channel: daemon, chunkSize: 10_000).upload(source)
        #expect(await daemon.storedBytes(receipt.hash) == bytes)
    }

    @Test func secondSessionContinuesFromStagedBytes() async throws {
        let bytes = pattern(30_000)
        let url = try temp(bytes)
        defer { try? FileManager.default.removeItem(at: url) }
        let daemon = LoopbackDaemon()
        let hash = AttachmentHash.hex(of: bytes)
        _ = try await daemon.begin(hash: hash, size: 30_000, name: "a", mime: "x")
        _ = try await daemon.append(hash: hash, offset: 0, chunk: bytes.prefix(12_000))
        let source = try AttachmentSource(name: "a", mime: "x", url: url)
        let first = FirstProgress()
        _ = try await AttachmentUploader(channel: daemon, chunkSize: 5_000).upload(source) { first.note($0) }
        #expect(first.value == 17_000) // started after the 12 000 already staged
        #expect(await daemon.storedBytes(hash) == bytes)
    }

    @Test func corruptedTransferIsRefusedAndNotStored() async throws {
        let bytes = pattern(9_000)
        let url = try temp(bytes)
        defer { try? FileManager.default.removeItem(at: url) }
        let daemon = LoopbackDaemon()
        await daemon.setCorrupt()
        let source = try AttachmentSource(name: "a", mime: "x", url: url)
        await #expect(throws: AttachmentError.hashMismatch) {
            _ = try await AttachmentUploader(channel: daemon, chunkSize: 4_000).upload(source)
        }
        #expect(await daemon.storedBytes(AttachmentHash.hex(of: bytes)) == nil)
    }

    @Test func receiptWithAnotherHashIsRejected() async throws {
        struct Liar: AttachmentChannel {
            func begin(hash: String, size: UInt64, name: String, mime: String) async throws -> UInt64 { size }
            func append(hash: String, offset: UInt64, chunk: Data) async throws -> UInt64 { 0 }
            func finish(hash: String, opId: String) async throws -> AttachmentReceipt { .init(hash: "00", seq: 1) }
        }
        let url = try temp(pattern(10))
        defer { try? FileManager.default.removeItem(at: url) }
        await #expect(throws: AttachmentError.hashMismatch) {
            _ = try await AttachmentUploader(channel: Liar()).upload(try AttachmentSource(name: "a", mime: "x", url: url))
        }
    }

    @Test func emptyFileUploads() async throws {
        let url = try temp(Data())
        defer { try? FileManager.default.removeItem(at: url) }
        let receipt = try await AttachmentUploader(channel: LoopbackDaemon())
            .upload(try AttachmentSource(name: "e", mime: "x", url: url))
        #expect(receipt.hash == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
    }

    @Test func kcpChannelWireShapeAndFrameBudget() async throws {
        let calls = CallLog()
        let channel = KCPAttachmentChannel { method, payload in
            await calls.add(method, payload)
            switch method {
            case "attachment.begin": return ["offset": .number(0)]
            case "attachment.append":
                let raw = Data(base64Encoded: payload["data"]?.stringValue ?? "")?.count ?? 0
                return ["offset": .number(Decimal(raw))]
            default: return ["hash": payload["hash"] ?? .null, "seq": .number(3)]
            }
        }
        let big = pattern(AttachmentUploader.chunkSize)
        let url = try temp(big)
        defer { try? FileManager.default.removeItem(at: url) }
        let receipt = try await AttachmentUploader(channel: channel).upload(try AttachmentSource(name: "n", mime: "m", url: url))
        #expect(receipt.hash == AttachmentHash.hex(of: big) && receipt.seq == 3)
        let sent = await calls.all
        #expect(sent.map(\.0) == ["attachment.begin", "attachment.append", "attachment.finish"])
        let data = try #require(sent[1].1["data"]?.stringValue)
        #expect(Data(base64Encoded: data) == big)
        #expect(data.utf8.count + 1024 < 64 * 1024)
        #expect(sent[1].1["offset"]?.uint64Value == 0)
    }

    @Test func diffParserNumbersLines() {
        let diff = """
        diff --git a/src/a.txt b/src/a.txt
        index 1..2 100644
        --- a/src/a.txt
        +++ b/src/a.txt
        @@ -3,2 +3,3 @@
         keep
        -old
        +new
        +extra
        """
        let files = DiffParser.parse(diff)
        #expect(files.count == 1)
        #expect(files[0].path == "src/a.txt")
        #expect(files[0].added == 2 && files[0].removed == 1)
        let removed = files[0].lines.first { $0.kind == .removed }
        #expect(removed?.oldLine == 4 && removed?.text == "old")
        #expect(files[0].lines.last?.newLine == 5)
        #expect(DiffParser.parse("").isEmpty)
    }

    @Test func diffKeepsDashedContentAndPathsWithB() {
        let diff = """
        diff --git a/lib/sub/x.sql b/lib/sub/x.sql
        --- a/lib/sub/x.sql
        +++ b/lib/sub/x.sql
        @@ -1,2 +1,2 @@
        --- comment
        +++i
         tail
        diff --git a/n.txt b/n.txt
        new file mode 100644
        --- /dev/null
        +++ b/n.txt
        @@ -0,0 +1 @@
        +hello
        """
        let files = DiffParser.parse(diff)
        #expect(files.map(\.path) == ["lib/sub/x.sql", "n.txt"])
        #expect(files[0].removed == 1 && files[0].added == 1)
        #expect(files[0].lines.first { $0.kind == .removed }?.text == "-- comment")
        #expect(files[1].added == 1)
    }

    @Test func plainUnifiedDiffSplitsFilesAndNamesNewOnes() {
        let diff = """
        --- a/one.txt
        +++ b/one.txt
        @@ -1 +1 @@
        -a
        +b
        --- /dev/null
        +++ b/two.txt
        @@ -0,0 +1 @@
        +c
        """
        let files = DiffParser.parse(diff)
        #expect(files.map(\.path) == ["one.txt", "two.txt"])
        #expect(files.map(\.added) == [1, 1])
    }

    @Test func daemonThatDoesNotAdvanceStallsInsteadOfLooping() async throws {
        struct Stuck: AttachmentChannel {
            func begin(hash: String, size: UInt64, name: String, mime: String) async throws -> UInt64 { 0 }
            func append(hash: String, offset: UInt64, chunk: Data) async throws -> UInt64 { offset }
            func finish(hash: String, opId: String) async throws -> AttachmentReceipt { .init(hash: hash, seq: nil) }
        }
        let url = try temp(pattern(100))
        defer { try? FileManager.default.removeItem(at: url) }
        await #expect(throws: AttachmentError.stalled) {
            _ = try await AttachmentUploader(channel: Stuck()).upload(try AttachmentSource(name: "a", mime: "x", url: url))
        }
    }

    @Test @MainActor func sameFileSentTwiceIsListedOnce() async throws {
        let model = AttachmentModel(channel: LoopbackDaemon(), scratch: scratch)
        await model.send(imageData: pattern(500), name: "a.jpg")
        await model.send(imageData: pattern(500), name: "b.jpg")
        #expect(model.sent.count == 1 && model.notice == nil)
    }

    @Test func finishNamesTheTask() async throws {
        let calls = CallLog()
        let channel = KCPAttachmentChannel(taskId: "T9") { method, payload in
            await calls.add(method, payload)
            return method == "attachment.finish" ? ["hash": payload["hash"] ?? .null] : ["offset": .number(0)]
        }
        _ = try await channel.finish(hash: "ab", opId: "op")
        #expect(await calls.all.last?.1["task_id"]?.stringValue == "T9")
    }

    @Test func liveEventsNewestFirstAndBounded() {
        let events = (1...250).map {
            Event(seq: UInt64($0), project_id: "p", entity: "e", rev: 1, kind: "attachment.stored", at: "t",
                  causation_op_id: "o", prev_hash: "h", payload: nil)
        }
        let rows = LiveEvents.rows(events)
        #expect(rows.count == LiveEvents.limit)
        #expect(rows.first?.id == 250)
        #expect(rows.first?.title == "קובץ נשמר במשימה")
    }
}

private final class FirstProgress: @unchecked Sendable {
    private let lock = NSLock()
    private var first: UInt64?
    func note(_ v: UInt64) { lock.withLock { first = first ?? v } }
    var value: UInt64? { lock.withLock { first } }
}
