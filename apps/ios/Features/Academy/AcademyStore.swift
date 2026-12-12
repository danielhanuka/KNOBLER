import Foundation
import SwiftUI
import KnoblerKit

public protocol AcademyPersistence: Sendable {
    func load() throws -> AcademyProgress?
    func save(_ progress: AcademyProgress) throws
}

/// Atomic JSON file under Application Support (or any directory the host chooses).
public struct FileAcademyPersistence: AcademyPersistence {
    public let url: URL
    public init(url: URL) { self.url = url }

    public static func defaultURL() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        return base.appendingPathComponent("Knobler", isDirectory: true).appendingPathComponent("academy-progress.json")
    }

    public func load() throws -> AcademyProgress? {
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        return try JSONDecoder().decode(AcademyProgress.self, from: Data(contentsOf: url))
    }

    /// Copies an unreadable progress file to `academy-progress.corrupt-<stamp>-<uuid>.json` and, only
    /// when the copy exists, removes the original so fresh progress can be written. Never deletes
    /// without a verified backup.
    func backupCorrupt(stamp: UInt64) -> Bool {
        let fm = FileManager.default
        let name = url.deletingPathExtension().lastPathComponent
        let backup = url.deletingLastPathComponent()
            .appendingPathComponent("\(name).corrupt-\(stamp)-\(UUID().uuidString).json")
        do {
            try fm.copyItem(at: url, to: backup)
            guard fm.fileExists(atPath: backup.path) else { return false }
            try fm.removeItem(at: url)
            return true
        } catch { return false }
    }

    public func save(_ progress: AcademyProgress) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .prettyPrinted]
        let data = try encoder.encode(progress)
        do {
            try data.write(to: url, options: .atomic)
        } catch {
            // Atomic replace needs a temp file next to a system temp directory; where that is
            // denied (agent sandboxes) fall back to a direct write rather than losing progress.
            try data.write(to: url)
        }
    }
}

public struct InMemoryAcademyPersistence: AcademyPersistence {
    private final class Box: @unchecked Sendable { var value: AcademyProgress? }
    private let box = Box()
    public init() {}
    public func load() throws -> AcademyProgress? { box.value }
    public func save(_ progress: AcademyProgress) throws { box.value = progress }
}

public enum AcademyEventMapper {
    /// Maps a daemon event to something the owner can ask about. Every event is explainable;
    /// the kind decides which label the lesson cites.
    public static func map(_ event: Event, fallbackNow: UInt64 = UInt64(Date().timeIntervalSince1970)) -> AcademyEvent {
        let kind = event.kind.lowercased()
        let payload = event.payload
        let diff = payload?["diff"]?.stringValue
        let text = payload?["text"]?.stringValue ?? payload?["command"]?.stringValue ?? diff ?? "\(event.kind) \(event.entity)"
        let type: AcademyEventKind
        if kind.contains("error") || kind.contains("fail") || kind.contains("denied") || kind.contains("blocked") {
            type = .error
        } else if diff != nil || kind.contains("diff") || kind.contains("patch") {
            type = .diff
        } else if kind.contains("plan") || kind.contains("approv") || kind.contains("decision") || kind.contains("policy") {
            type = .decision
        } else {
            type = .command
        }
        return AcademyEvent(id: "seq-\(event.seq)", kind: type, text: text, at: seconds(event.at) ?? fallbackNow)
    }

    private static func seconds(_ iso: String) -> UInt64? {
        let plain = ISO8601DateFormatter()
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        guard let date = plain.date(from: iso) ?? fractional.date(from: iso), date.timeIntervalSince1970 >= 0 else { return nil }
        return UInt64(date.timeIntervalSince1970)
    }
}

@MainActor
public final class AcademyStore: ObservableObject {
    @Published public private(set) var progress: AcademyProgress
    @Published public private(set) var events: [AcademyEvent] = []
    @Published public private(set) var lesson: AcademyLesson?
    @Published public var statusHebrew: String?
    /// True while a sync with the Mac runs (view state kept here: `@State` macros are unavailable under CLT builds).
    @Published public internal(set) var isSyncing = false
    /// Exercise answer drafts (view state kept here: `@State` macros are unavailable under CLT builds).
    @Published public var drafts: [String: String] = [:]

    private let persistence: any AcademyPersistence
    private let journalStore: any AcademyJournalPersistence
    /// Learning done on the phone that the Mac has not yet acknowledged (see AcademySync.swift).
    @Published public private(set) var pending: [AcademyOp] = []
    private let now: @Sendable () -> UInt64
    private let sandboxRoot: URL
    private var seenSequences = Set<UInt64>()

    public init(
        persistence: any AcademyPersistence = FileAcademyPersistence(url: FileAcademyPersistence.defaultURL()),
        journal: any AcademyJournalPersistence = FileAcademyJournal(url: FileAcademyJournal.defaultURL()),
        sandboxRoot: URL = FileManager.default.temporaryDirectory,
        now: @escaping @Sendable () -> UInt64 = { UInt64(Date().timeIntervalSince1970) }
    ) {
        self.persistence = persistence
        self.journalStore = journal
        self.pending = (try? journal.load()) ?? []
        self.sandboxRoot = sandboxRoot
        self.now = now
        var loaded = AcademyProgress()
        var notice: String?
        var block = false
        do {
            loaded = try persistence.load() ?? AcademyProgress()
        } catch {
            // Never discard what the owner earned: keep the unreadable file as a backup first.
            if let file = persistence as? FileAcademyPersistence {
                notice = file.backupCorrupt(stamp: now()) ? AcademyCopy.corruptProgress : AcademyCopy.corruptProgressNoBackup
                if notice == AcademyCopy.corruptProgressNoBackup { block = true }
            } else {
                notice = AcademyCopy.corruptProgress
            }
        }
        self.progress = loaded
        self.blockSaves = block
        self.statusHebrew = notice
    }

    private var blockSaves = false

    // MARK: Learning mode (ACA-03)

    public var learningEnabled: Bool { progress.learningEnabled }

    /// Off hides every teaching element and clears the open lesson; data stays on disk.
    public func setLearningEnabled(_ on: Bool) {
        journalAndApply(.learning(on: on, at: now()))
        if !on { lesson = nil; statusHebrew = nil }
        persist()
    }

    public func setDepth(_ depth: AcademyDepth) {
        journalAndApply(.depth(depth, at: now()))
        persist()
    }

    // MARK: Events and explain-this (ACA-01)

    public func ingest(_ history: [Event]) {
        for raw in history where !seenSequences.contains(raw.seq) {
            seenSequences.insert(raw.seq)
            add(AcademyEventMapper.map(raw, fallbackNow: now()))
        }
    }

    public func add(_ event: AcademyEvent) {
        if let index = events.firstIndex(where: { $0.id == event.id }) { events[index] = event } else { events.append(event) }
        if events.count > 200 { events.removeFirst(events.count - 200) }
    }

    /// The cited event and lesson text with every bidi control removed, for native `Text`.
    public func plainLesson(_ lesson: AcademyLesson, at depth: AcademyDepth) -> String {
        AcademyBidi.strip(lesson.text(at: depth))
    }

    /// The lesson in the daemon's `academy.*` payload shape that Surface Kit's `academy(...)` mounts.
    /// Depth bodies keep the run-time isolates; the surface turns them into `<bdi>` ranges.
    public func surfaceLesson(_ lesson: AcademyLesson) -> [String: Any] {
        ["event_id": lesson.eventID, "event_text": lesson.eventText, "concepts": lesson.concepts,
         "beginner": lesson.beginner, "practical": lesson.practical, "advanced": lesson.advanced,
         "surface": lesson.kind == .command ? "terminal" : (lesson.kind == .diff ? "diff" : "chat")]
    }

    public func isMastered(_ event: AcademyEvent) -> Bool {
        let ids = AcademyGraph.detect(event.text)
        return !ids.isEmpty && ids.allSatisfy { AcademyMastery.isMastered(progress, $0) }
    }

    /// Automatic offers (e.g. a badge on an event) are suppressed for mastered concepts.
    public func offersExplanation(for event: AcademyEvent) -> Bool {
        learningEnabled && !isMastered(event)
    }

    /// `force` is the owner's explicit "explain this" request; it works even for mastered concepts
    /// and counts as an `asked` signal, exactly like the daemon engine.
    @discardableResult
    public func explain(_ event: AcademyEvent, force: Bool) -> AcademyLesson? {
        guard learningEnabled else { return nil }
        if !force && isMastered(event) {
            statusHebrew = AcademyCopy.alreadyMastered
            return nil
        }
        let ids = AcademyGraph.detect(event.text)
        let result = AcademyGraph.generate(event, concepts: ids)
        let stamp = now()
        if force { for id in ids { journalAndApply(.evidence(concept: id, evidence: .asked, at: stamp)) } }
        journalAndApply(.explained(eventID: event.id, at: stamp))
        lesson = result
        statusHebrew = ids.isEmpty ? AcademyCopy.noConcept : nil
        persist()
        return result
    }

    public func closeLesson() { lesson = nil }

    /// The owner did something unaided (ran the command, fixed the error).
    public func recordUnaided(_ event: AcademyEvent) {
        let stamp = now()
        for id in AcademyGraph.detect(event.text) { journalAndApply(.evidence(concept: id, evidence: .unaided, at: stamp)) }
        persist()
    }

    public func reviewDue() -> [String] {
        learningEnabled ? AcademyMastery.due(progress, now: now()) : []
    }

    // MARK: Exercises

    @discardableResult
    public func submit(_ exercise: AcademyExercise, answer: String) throws -> Bool {
        guard learningEnabled else { throw AcademyExerciseError.learningOff }
        let ok = try AcademySandbox.run(exercise, answer: answer, root: sandboxRoot)
        let stamp = now()
        journalAndApply(.evidence(concept: exercise.concept, evidence: ok ? .exerciseRight : .exerciseWrong, at: stamp))
        if ok { journalAndApply(.exerciseDone(id: exercise.id, at: stamp)) }
        statusHebrew = ok ? AcademyCopy.exerciseRight : AcademyCopy.exerciseWrong
        persist()
        return ok
    }

    private func journalAndApply(_ op: AcademyOp) {
        op.apply(to: &progress)
        pending.append(op)
    }

    // MARK: Sync with the Mac (the daemon's progress is the reference)

    /// Pulls the Mac's progress and puts the phone's unacknowledged work on top of it, so the
    /// phone shows exactly what the Mac would show after receiving the same work.
    public func applyMacSnapshot(_ mac: AcademyProgress) {
        var next = mac
        for op in pending { op.apply(to: &next) }
        progress = next
        persist()
    }

    /// The Mac received the first `count` pending operations; they are now part of its progress.
    public func acknowledge(_ count: Int) {
        pending.removeFirst(min(max(0, count), pending.count))
        persist()
    }

    /// Mac side of the exchange (and tests): replay another device's operations.
    public func apply(ops: [AcademyOp]) {
        for op in ops { op.apply(to: &progress) }
        persist()
    }

    private func persist() {
        if blockSaves { return }
        do { try persistence.save(progress) } catch { statusHebrew = AcademyCopy.saveFailed }
        do { try journalStore.save(pending) } catch { statusHebrew = AcademyCopy.saveFailed }
    }
}
