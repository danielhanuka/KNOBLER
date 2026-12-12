import Foundation
import KnoblerKit

public struct AcademyAcceptanceReport: Sendable {
    public var text: String
    public var passed: Bool
    public var failedClauses: [String]
}

/// Self-contained acceptance for T86 (ACA-01, "lesson progress matches the Mac"). No daemon, no
/// network, no UI. The "Mac" is a second `AcademyStore` running the Mac engine's schema and rules.
public enum AcademyAcceptance {
    struct Failure: Error, CustomStringConvertible { let description: String }
    private final class Clock: @unchecked Sendable { var now: UInt64 = 1_000_000 }

    /// A Mac peer that fails on demand.
    private final class FakeMac: AcademyProgressSource, @unchecked Sendable {
        let store: AcademyStore
        var reachable = true
        init(_ store: AcademyStore) { self.store = store }
        func fetchProgress() async throws -> AcademyProgress {
            guard reachable else { throw Failure(description: "offline") }
            return await MainActor.run { store.progress }
        }
        func push(_ ops: [AcademyOp]) async throws -> Int {
            guard reachable else { throw Failure(description: "offline") }
            await MainActor.run { store.apply(ops: ops) }
            return ops.count
        }
    }

    @MainActor
    public static func run() async -> AcademyAcceptanceReport {
        var lines = ["T86 academy acceptance (ACA-01, progress matches the Mac)"]
        var failed: [String] = []
        func clause(_ name: String, _ body: () async throws -> String) async {
            do { let d = try await body(); lines.append("CLAUSE PASS: \(name)"); lines.append(d) }
            catch { lines.append("CLAUSE FAIL: \(name)"); lines.append(String(describing: error)); failed.append(name) }
        }
        func need(_ ok: Bool, _ what: String) throws { if !ok { throw Failure(description: what) } }

        let base = URL(fileURLWithPath: "/private/tmp", isDirectory: true)
            .appendingPathComponent("academy-ios-acc-\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: base) }
        let clock = Clock()
        func memStore() -> AcademyStore {
            AcademyStore(persistence: InMemoryAcademyPersistence(), journal: InMemoryAcademyJournal(),
                         sandboxRoot: base.appendingPathComponent("sbx"), now: { clock.now })
        }
        let events = [
            AcademyEvent(id: "evt-cmd", kind: .command, text: "git commit -m \"תיקון\" src/main.rs", at: 1),
            AcademyEvent(id: "evt-err", kind: .error, text: "error[E0308]: mismatched types in build", at: 2),
            AcademyEvent(id: "evt-dec", kind: .decision, text: "approve plan: sandbox policy denied network", at: 3),
            AcademyEvent(id: "evt-diff", kind: .diff, text: "diff --git a/lib.rs b/lib.rs", at: 4),
        ]

        await clause("every command, error, decision and diff offers three depths citing the actual event") {
            let store = memStore()
            var detail: [String] = []
            for event in events {
                guard let lesson = store.explain(event, force: true) else { throw Failure(description: "no lesson for \(event.id)") }
                var bodies = Set<String>()
                for depth in AcademyDepth.allCases {
                    let body = AcademyBidi.strip(lesson.text(at: depth))
                    try need(body.contains(event.id), "\(depth) lacks id \(event.id)")
                    try need(body.contains(event.text.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ")),
                             "\(depth) lacks event text")
                    try need(body.unicodeScalars.contains { (0x590...0x5FF).contains($0.value) }, "\(depth) not Hebrew")
                    bodies.insert(body)
                }
                try need(bodies.count == 3, "depths are not distinct for \(event.id)")
                detail.append("\(event.id): 3 distinct Hebrew depths citing id and text; concepts=\(lesson.concepts)")
            }
            return detail.joined(separator: "\n")
        }

        await clause("a progress file written by the Mac decodes on the phone and keeps its values") {
            // Exactly the shape `FileAcademyPersistence` writes on the Mac (sorted keys).
            let macJSON = """
            {"completedExercises":["git-readme"],"depth":"practical","explainedEventIDs":["seq-4","seq-9"],
             "learningEnabled":true,"states":{"git":{"boxIndex":2,"nextReview":1345600,"score":3}},"version":1}
            """
            let decoded = try JSONDecoder().decode(AcademyProgress.self, from: Data(macJSON.utf8))
            try need(decoded.depth == .practical && decoded.states["git"]?.score == 3
                     && decoded.completedExercises == ["git-readme"] && decoded.explainedEventIDs == ["seq-4", "seq-9"], "fields differ")
            let again = try JSONDecoder().decode(AcademyProgress.self, from: JSONEncoder().encode(decoded))
            try need(again == decoded, "round trip differs")
            return "decoded git score=3 box=2, depth=practical, 1 exercise, 2 explained events; round trip equal"
        }

        await clause("phone work done offline reaches the Mac and both show identical progress") {
            let mac = memStore(), phone = memStore()
            let peer = FakeMac(mac)
            clock.now = 2_000_000
            phone.explain(events[0], force: true)          // asks about a git command
            phone.recordUnaided(events[1])                 // fixed a build error alone
            phone.setDepth(.advanced)
            let ex = AcademyExercise.builtin[0]
            try need(try phone.submit(ex, answer: "commit") == true, "exercise should pass")
            try need(phone.pending.count >= 5, "operations were not journalled: \(phone.pending.count)")
            try need(mac.progress != phone.progress, "Mac should not know yet")
            // Mac moves on meanwhile (another lesson on the Mac itself).
            clock.now = 2_100_000
            mac.explain(events[2], force: true)
            let outcome = await phone.sync(with: peer)
            if case .synced(let n) = outcome { try need(n >= 5, "pushed \(n)") } else { throw Failure(description: "unreachable") }
            try need(phone.pending.isEmpty, "pending should be acknowledged")
            try need(phone.progress == mac.progress, "progress differs after sync:\nphone=\(phone.progress)\nmac=\(mac.progress)")
            try need(phone.progress.completedExercises == [ex.id], "exercise lost")
            try need(phone.progress.explainedEventIDs.sorted() == ["evt-cmd", "evt-dec"], "explained: \(phone.progress.explainedEventIDs)")
            let gitScore = phone.progress.states["git"]?.score
            return "after sync phone == mac; git score=\(gitScore.map(String.init) ?? "nil"), completed=\(phone.progress.completedExercises), explained=\(phone.progress.explainedEventIDs.sorted()), pending=\(phone.pending.count)"
        }

        await clause("an unreachable Mac loses nothing; a later sync converges; a repeat sync changes nothing") {
            let mac = memStore(), phone = memStore()
            let peer = FakeMac(mac)
            clock.now = 3_000_000
            phone.explain(events[3], force: true)
            peer.reachable = false
            let down = await phone.sync(with: peer)
            try need(down == .unreachable, "should report unreachable")
            try need(phone.pending.count > 0 && phone.progress.explainedEventIDs == ["evt-diff"], "work lost")
            try need(phone.statusHebrew?.contains("יסונכרן") == true, "no Hebrew explanation")
            peer.reachable = true
            _ = await phone.sync(with: peer)
            let first = phone.progress
            _ = await phone.sync(with: peer)
            try need(phone.progress == first && phone.progress == mac.progress && phone.pending.isEmpty, "not converged/idempotent")
            return "unreachable kept \(1) explained event and its ops; second sync equal to Mac; third sync idempotent"
        }

        await clause("progress and unsent work survive a restart of the app") {
            let file = FileAcademyPersistence(url: base.appendingPathComponent("p/progress.json"))
            let journal = FileAcademyJournal(url: base.appendingPathComponent("p/pending.json"))
            clock.now = 4_000_000
            let a = AcademyStore(persistence: file, journal: journal, sandboxRoot: base.appendingPathComponent("sbx"), now: { clock.now })
            a.explain(events[1], force: true)
            let b = AcademyStore(persistence: file, journal: journal, sandboxRoot: base.appendingPathComponent("sbx"), now: { clock.now })
            try need(b.progress == a.progress && b.pending == a.pending && !b.pending.isEmpty, "state lost on restart")
            return "second store instance has equal progress and \(b.pending.count) pending ops"
        }

        await clause("learning mode off hides every lesson and offer, keeps data, and the setting syncs") {
            let mac = memStore(), phone = memStore()
            clock.now = 5_000_000
            phone.explain(events[0], force: true)
            phone.setLearningEnabled(false)
            try need(phone.lesson == nil && phone.explain(events[0], force: true) == nil
                     && !phone.offersExplanation(for: events[0]) && phone.reviewDue().isEmpty, "teaching still visible")
            try need(!phone.progress.states.isEmpty, "data discarded")
            _ = await phone.sync(with: FakeMac(mac))
            try need(mac.learningEnabled == false && mac.progress == phone.progress, "setting did not reach the Mac")
            return "off: no lesson, no offer, no review; data kept; Mac now off too"
        }

        let ok = failed.isEmpty
        lines.append(ok ? "RESULT pass" : "RESULT fail: \(failed)")
        return AcademyAcceptanceReport(text: lines.joined(separator: "\n"), passed: ok, failedClauses: failed)
    }
}
