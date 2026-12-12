import Foundation

// Phone <-> Mac progress sync (T86). The phone runs the same Academy engine as the Mac
// (`apps/mac/Features/Academy`, a mirror of T83) and the same `AcademyProgress` JSON schema.
// Every change the owner makes on the phone is recorded as an operation with its own
// timestamp. A snapshot of the Mac's progress is the base; unacknowledged phone operations
// are replayed on top of it, so both devices converge on the same progress whatever the
// order of the exchange. Until the daemon serves `academy.*`, a transport supplies the
// snapshot (`AcademyProgressSource`); the daemon stays the authority once it does.

/// One owner action. Replaying the same operations on the same base gives the same progress.
public enum AcademyOp: Codable, Equatable, Sendable {
    case evidence(concept: String, evidence: AcademyEvidence, at: UInt64)
    case explained(eventID: String, at: UInt64)
    case exerciseDone(id: String, at: UInt64)
    case learning(on: Bool, at: UInt64)
    case depth(AcademyDepth, at: UInt64)

    public func apply(to progress: inout AcademyProgress) {
        switch self {
        case let .evidence(concept, evidence, at):
            AcademyMastery.record(&progress, concept: concept, evidence: evidence, now: at)
        case let .explained(eventID, _):
            if !progress.explainedEventIDs.contains(eventID) { progress.explainedEventIDs.append(eventID) }
        case let .exerciseDone(id, _):
            if !progress.completedExercises.contains(id) { progress.completedExercises.append(id) }
        case let .learning(on, _):
            progress.learningEnabled = on
        case let .depth(depth, _):
            progress.depth = depth
        }
    }
}

public protocol AcademyJournalPersistence: Sendable {
    func load() throws -> [AcademyOp]
    func save(_ ops: [AcademyOp]) throws
}

public struct FileAcademyJournal: AcademyJournalPersistence {
    public let url: URL
    public init(url: URL) { self.url = url }

    public static func defaultURL() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        return base.appendingPathComponent("Knobler", isDirectory: true).appendingPathComponent("academy-pending.json")
    }

    public func load() throws -> [AcademyOp] {
        guard FileManager.default.fileExists(atPath: url.path) else { return [] }
        return try JSONDecoder().decode([AcademyOp].self, from: Data(contentsOf: url))
    }

    public func save(_ ops: [AcademyOp]) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let data = try JSONEncoder().encode(ops)
        do { try data.write(to: url, options: .atomic) } catch { try data.write(to: url) }
    }
}

public struct InMemoryAcademyJournal: AcademyJournalPersistence {
    private final class Box: @unchecked Sendable { var value: [AcademyOp] = [] }
    private let box = Box()
    public init() {}
    public func load() throws -> [AcademyOp] { box.value }
    public func save(_ ops: [AcademyOp]) throws { box.value = ops }
}

/// The Mac's side of the exchange: current progress out, phone operations in.
public protocol AcademyProgressSource: Sendable {
    func fetchProgress() async throws -> AcademyProgress
    /// Returns how many of `ops` (from the start) the Mac has durably applied.
    func push(_ ops: [AcademyOp]) async throws -> Int
}

public enum AcademySyncOutcome: Equatable, Sendable {
    case synced(pushed: Int)
    case unreachable
}

extension AcademyStore {
    /// Pushes first so the snapshot already contains the phone's work, then pulls.
    /// A failure keeps every operation; nothing the owner learned is lost.
    @discardableResult
    public func sync(with source: any AcademyProgressSource) async -> AcademySyncOutcome {
        guard !isSyncing else { return .unreachable }
        isSyncing = true
        defer { isSyncing = false }
        do {
            let batch = pending
            let accepted = batch.isEmpty ? 0 : try await source.push(batch)
            acknowledge(accepted)
            applyMacSnapshot(try await source.fetchProgress())
            statusHebrew = nil
            return .synced(pushed: accepted)
        } catch {
            statusHebrew = AcademyCopy.syncUnreachable
            return .unreachable
        }
    }
}
