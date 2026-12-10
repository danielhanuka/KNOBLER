import Foundation
import AppKit
import KnoblerKit
import WebKit

public struct AcademyAcceptanceReport: Sendable {
    public var text: String
    public var passed: Bool
    public var failedClauses: [String]
}

/// Self-contained acceptance for ACA-01 / ACA-03 on the Mac: no daemon, no network, no WebKit.
/// Progress is written to a temporary directory and read back by a second store instance.
public enum AcademyAcceptance {
    struct Failure: Error, CustomStringConvertible { let description: String }

    @MainActor
    public static func run() -> AcademyAcceptanceReport {
        var lines = ["T85 academy acceptance (ACA-01, ACA-03)"]
        var failed: [String] = []
        func clause(_ name: String, _ body: () throws -> String) {
            do { lines.append("CLAUSE PASS: \(name)"); lines.append(try body()) }
            catch {
                lines.removeLast()
                lines.append("CLAUSE FAIL: \(name)")
                lines.append(String(describing: error))
                failed.append(name)
            }
        }
        func need(_ ok: Bool, _ what: String) throws { if !ok { throw Failure(description: what) } }

        let tmpBase = ProcessInfo.processInfo.environment["TMPDIR"].map { URL(fileURLWithPath: $0, isDirectory: true) }
            ?? FileManager.default.temporaryDirectory
        let dir = tmpBase.appendingPathComponent("academy-acc-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let file = FileAcademyPersistence(url: dir.appendingPathComponent("progress.json"))
        // The exercise sandbox refuses any root inside a real repository; agent TMPDIRs can be inside one.
        let sandboxBase = AcademySandbox.isInsideRepository(tmpBase) ? URL(fileURLWithPath: "/private/tmp", isDirectory: true) : tmpBase
        let sandboxRoot = sandboxBase.appendingPathComponent("academy-sbx-\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: sandboxRoot, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: sandboxRoot) }
        let clock = Clock()
        func makeStore() -> AcademyStore {
            AcademyStore(persistence: file, sandboxRoot: sandboxRoot, now: { clock.now })
        }

        let events = [
            AcademyEvent(id: "evt-cmd", kind: .command, text: "git commit -m \"תיקון\" src/main.rs", at: 1),
            AcademyEvent(id: "evt-err", kind: .error, text: "error[E0308]: mismatched types in build", at: 2),
            AcademyEvent(id: "evt-dec", kind: .decision, text: "approve plan: sandbox policy denied network", at: 3),
            AcademyEvent(id: "evt-diff", kind: .diff, text: "diff --git a/lib.rs b/lib.rs", at: 4),
        ]

        clause("every command, error, decision and diff offers three depths citing the actual event") {
            let store = makeStore()
            var detail: [String] = []
            for event in events {
                guard let lesson = store.explain(event, force: true) else { throw Failure(description: "no lesson for \(event.id)") }
                for depth in AcademyDepth.allCases {
                    let body = lesson.text(at: depth)
                    try need(body.contains(event.id), "\(event.id) \(depth.rawValue) lacks event id")
                    try need(body.contains(event.text.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ")),
                             "\(event.id) \(depth.rawValue) lacks event text")
                    try need(body.contains(event.kind.titleHebrew), "\(event.id) lacks kind label")
                    try need(body.unicodeScalars.contains { (0x05D0...0x05EA).contains($0.value) }, "no Hebrew in \(depth.rawValue)")
                }
                try need(Set([lesson.beginner, lesson.practical, lesson.advanced]).count == 3, "depths identical for \(event.id)")
                detail.append("\(event.id): concepts=\(lesson.concepts)")
            }
            return detail.joined(separator: "\n")
        }

        clause("Hebrew sandbox exercise completes and is removed afterwards") {
            let store = makeStore()
            let git = AcademyExercise.builtin.first { $0.id == "git-readme" }!
            try need(git.promptHebrew.unicodeScalars.contains { (0x05D0...0x05EA).contains($0.value) }, "prompt not Hebrew")
            let wrong = try store.submit(git, answer: "hello")
            try need(!wrong, "wrong answer accepted")
            let right = try store.submit(git, answer: "first commit")
            try need(right, "right answer rejected")
            try need(store.statusHebrew == AcademyCopy.exerciseRight, "status not Hebrew success")
            let leftovers = (try? FileManager.default.contentsOfDirectory(atPath: sandboxRoot.path)) ?? ["?"]
            try need(leftovers.isEmpty, "sandbox not cleaned: \(leftovers)")
            return "wrong=false right=true status=\(store.statusHebrew ?? "nil") sandboxLeftovers=\(leftovers.count)"
        }

        clause("progress persists across a new store instance") {
            let second = makeStore()
            try need(second.progress.completedExercises == ["git-readme"], "exercise lost: \(second.progress.completedExercises)")
            try need((second.progress.states["git"]?.score ?? 0) > 0, "git score lost")
            try need(second.progress.explainedEventIDs.count == events.count, "explained ids lost")
            return "completed=\(second.progress.completedExercises) git=\(second.progress.states["git"]!) explained=\(second.progress.explainedEventIDs.count)"
        }

        clause("mastered concepts stop being explained by default; owner can still ask") {
            let store = makeStore()
            let event = AcademyEvent(id: "evt-m", kind: .command, text: "git merge feature", at: 9)
            for _ in 0..<3 { _ = try store.submit(AcademyExercise.builtin.first { $0.id == "git-readme" }!, answer: "commit") }
            for _ in 0..<2 { _ = try store.submit(AcademyExercise.builtin.first { $0.id == "shell-exit-code" }!, answer: "0") }
            try need(AcademyMastery.isMastered(store.progress, "git"), "git not mastered: \(store.progress.states["git"]!)")
            try need(store.isMastered(event), "event not mastered")
            try need(!store.offersExplanation(for: event), "offer still shown")
            try need(store.explain(event, force: false) == nil, "auto explanation shown for mastered concept")
            try need(store.explain(event, force: true) != nil, "forced explanation refused")
            return "auto=nil forced=lesson git=\(store.progress.states["git"]!)"
        }

        clause("learning mode off hides all teaching, keeps data, and persists the switch") {
            let store = makeStore()
            let before = store.progress.states
            store.setLearningEnabled(false)
            try need(store.lesson == nil, "lesson still open")
            try need(store.explain(events[0], force: true) == nil, "explain works while off")
            try need(!store.offersExplanation(for: events[1]), "offer shown while off")
            try need(store.reviewDue().isEmpty, "review offered while off")
            do { _ = try store.submit(AcademyExercise.builtin[0], answer: "commit"); throw Failure(description: "exercise ran while off") }
            catch let error as AcademyExerciseError { try need(error == .learningOff, "wrong error \(error)") }
            try need(store.progress.states == before, "data changed while off")
            let reopened = makeStore()
            try need(!reopened.learningEnabled, "switch not persisted")
            try need(reopened.progress.states == before, "data lost")
            reopened.setLearningEnabled(true)
            try need(makeStore().learningEnabled, "switch back on not persisted")
            return "off: lesson=nil explain=nil offer=false review=[] exercise=learningOff; data kept; switch persisted"
        }

        clause("spaced review offers weak concepts only when due") {
            var progress = AcademyProgress()
            AcademyMastery.record(&progress, concept: "git", evidence: .exerciseWrong, now: 0)
            try need(AcademyMastery.due(progress, now: 0).isEmpty, "due immediately")
            let due = AcademyMastery.due(progress, now: AcademyMastery.day)
            try need(due == ["git"], "not due after a day: \(due)")
            return "due after 1 day: \(due)"
        }

        clause("Hebrew chrome has no bidi controls and the module installs into the registry") {
            let copy = [AcademyCopy.subtitle, AcademyCopy.learningMode, AcademyCopy.learningOff, AcademyCopy.explainThis,
                        AcademyCopy.sandboxNote, AcademyCopy.alreadyMastered, AcademyCopy.exerciseRight, AcademyCopy.exerciseWrong]
            try need(!copy.contains { HebrewBidi.containsBidiControlCharacters($0) }, "bidi control in source copy")
            let registry = FeatureModuleRegistry.defaultRegistry()
            let before = registry.module(for: "academy")?.availability
            AcademyFeatureModule.install(into: registry)
            let after = registry.module(for: "academy")?.availability
            try need(after == .active, "not active: \(String(describing: after))")
            let runtime = KnoblerMacRuntime(registry: registry, persistence: InMemorySessionPersistence())
            let context = FeatureModuleContext(controller: runtime.controller, selectModule: { _ in })
            _ = registry.module(for: "academy")?.makeView(context: context)
            return "availability \(String(describing: before)) -> \(String(describing: after)); view constructed"
        }

        clause("sandbox refuses repositories, bad ids and bad file names; errors are reported truthfully") {
            let repo = dir.appendingPathComponent("repo", isDirectory: true)
            try FileManager.default.createDirectory(at: repo.appendingPathComponent(".git"), withIntermediateDirectories: true)
            let base = AcademyExercise.builtin[0]
            func expect(_ ex: AcademyExercise, root: URL, _ err: AcademyExerciseError) throws {
                do { _ = try AcademySandbox.run(ex, answer: "commit", root: root); throw Failure(description: "accepted \(ex.id)/\(ex.expectFile)") }
                catch let e as AcademyExerciseError { if e != err { throw Failure(description: "got \(e), wanted \(err)") } }
            }
            try expect(base, root: repo, .insideRepository)
            try expect(base, root: repo.appendingPathComponent("sub"), .insideRepository)
            try expect(base, root: repo.appendingPathComponent("sub/nested/deeper"), .insideRepository)
            let link = dir.appendingPathComponent("link-to-repo")
            try FileManager.default.createSymbolicLink(at: link, withDestinationURL: repo)
            try expect(base, root: link.appendingPathComponent("via-symlink"), .insideRepository)
            let created = (try? FileManager.default.contentsOfDirectory(atPath: repo.path).sorted()) ?? []
            try need(created == [".git"], "refused root mutated the repository: \(created)")
            try expect(AcademyExercise(id: "../../escaped", concept: "git", promptHebrew: "", expectFile: "a.txt", expectContains: "x"), root: sandboxRoot, .invalidExercise)
            for bad in ["", ".", "..", "sub\\file", "a/b", AcademySandbox.marker] {
                try expect(AcademyExercise(id: "ok", concept: "git", promptHebrew: "", expectFile: bad, expectContains: "x"), root: sandboxRoot, .invalidExercise)
            }
            try need(!(AcademyExerciseError.insideRepository.messageHebrew == AcademyCopy.learningOff), "error reported as learning off")
            let all: [AcademyExerciseError] = [.unsafePath, .invalidExercise, .insideRepository, .io("x")]
            try need(Set(all.map(\.messageHebrew)).count == 4 && !all.contains { $0.messageHebrew == AcademyCopy.learningOff }, "messages collide")
            let store = AcademyStore(persistence: InMemoryAcademyPersistence(), sandboxRoot: repo, now: { 1 })
            do { _ = try store.submit(base, answer: "commit"); throw Failure(description: "submit ran inside repo") }
            catch let e as AcademyExerciseError { try need(e == .insideRepository, "store error \(e)") }
            return "repo/sub/bad id/bad names refused; messages distinct and not learningOff"
        }

        clause("corrupt progress is backed up, never silently overwritten; duplicate events collapse") {
            let url = dir.appendingPathComponent("corrupt.json")
            try Data("{not json".utf8).write(to: url)
            let store = AcademyStore(persistence: FileAcademyPersistence(url: url), sandboxRoot: sandboxRoot, now: { 7 })
            try need(store.statusHebrew == AcademyCopy.corruptProgress, "no Hebrew notice: \(store.statusHebrew ?? "nil")")
            let backups = try FileManager.default.contentsOfDirectory(atPath: dir.path).filter { $0.hasPrefix("corrupt.corrupt-7-") }
            try need(backups.count == 1, "backups=\(backups)")
            let kept = try String(contentsOf: dir.appendingPathComponent(backups[0]), encoding: .utf8)
            try need(kept == "{not json", "backup altered")
            store.setDepth(.advanced)
            try need(FileAcademyPersistence(url: url).loadOrNil()?.depth == .advanced, "fresh progress not written")
            let e = AcademyEvent(id: "dup", kind: .command, text: "ls ", at: 1)
            store.add(e); store.add(e)
            try need(store.events.count == 1, "duplicate kept")
            return "backup=\(backups[0]) kept bytes; events=\(store.events.count)"
        }

        clause("native fallback text carries no bidi controls even for hostile events") {
            let store = makeStore()
            let hostile = AcademyEvent(id: "evt-h", kind: .error, text: "error \u{202E}txt.exe denied", at: 1)
            let lesson = store.explain(hostile, force: true)!
            for depth in AcademyDepth.allCases {
                let text = store.plainLesson(lesson, at: depth)
                try need(!HebrewBidi.containsBidiControlCharacters(text), "bidi in \(depth.rawValue)")
                try need(text.contains("txt.exe"), "event text lost")
            }
            try need(AcademyDirection.isHebrewFirst("החלטה: לאשר"), "hebrew not detected")
            try need(!AcademyDirection.isHebrewFirst("git commit"), "latin detected as hebrew")
            try need(!(AcademyCopy.sandboxNote + AcademyCopy.alreadyMastered).contains("\u{060C}"), "arabic comma")
            return "stripped; direction by first strong"
        }

        lines.append(failed.isEmpty ? "RESULT pass" : "RESULT fail")
        return AcademyAcceptanceReport(text: lines.joined(separator: "\n"), passed: failed.isEmpty, failedClauses: failed)
    }

    /// Real WebKit check of the embedded Surface Kit Academy view: three depths, depth switching,
    /// bidi-free DOM text and a hostile cited event. Needs a Mac with WebKit; the bundle comes from
    /// `SurfaceBundleLocator` (`node web/surface/build.mjs --emit`).
    @MainActor
    public static func runSurface() async -> AcademyAcceptanceReport {
        var lines = ["T85 academy surface acceptance (ACA-01, WebKit)"]
        func finish(_ pass: Bool, _ detail: String) -> AcademyAcceptanceReport {
            lines.append(detail); lines.append(pass ? "RESULT pass" : "RESULT fail")
            return AcademyAcceptanceReport(text: lines.joined(separator: "\n"), passed: pass, failedClauses: pass ? [] : ["surface"])
        }
        guard let url = SurfaceBundleLocator.locateIndexHTML() else { return finish(false, "bundle not found") }
        let host = AcademySurfaceProbe()
        do {
            try await host.load(url)
            let store = AcademyStore(persistence: InMemoryAcademyPersistence(), sandboxRoot: FileManager.default.temporaryDirectory, now: { 1 })
            let event = AcademyEvent(id: "evt-s", kind: .error, text: "error[E0308]: \u{202E}mismatched types", at: 1)
            let lesson = store.explain(event, force: true)!
            let json = try JSONSerialization.data(withJSONObject: store.surfaceLesson(lesson))
            let raw = try await host.eval("""
            window.__a = window.knoblerSurface.academy({ lesson: JSON.parse(payload), depth: "beginner" });
            const out = [];
            for (const d of ["beginner", "practical", "advanced"]) {
              window.__a.show(d);
              const el = document.querySelector(".surface-academy");
              out.push({ d, depth: el.dataset.depth, text: el.textContent });
            }
            return JSON.stringify({ out, tabs: document.querySelectorAll('[role=tab]').length });
            """, ["payload": String(decoding: json, as: UTF8.self)])
            struct Out: Decodable { struct Item: Decodable { var d: String; var depth: String; var text: String }; var out: [Item]; var tabs: Int }
            let result = try JSONDecoder().decode(Out.self, from: Data(raw.utf8))
            guard result.tabs == 3 else { return finish(false, "tabs=\(result.tabs)") }
            for item in result.out {
                guard item.d == item.depth else { return finish(false, "depth switch failed \(item.d)") }
                guard !HebrewBidi.containsBidiControlCharacters(item.text) else { return finish(false, "bidi control in DOM for \(item.d)") }
                guard item.text.contains("evt-s"), item.text.contains("mismatched types") else { return finish(false, "event not cited in \(item.d)") }
            }
            return finish(true, "WebKit: 3 tabs, depth switch ok, DOM free of bidi controls, event cited (\(url.path))")
        } catch { return finish(false, "error: \(error)") }
    }

    private final class Clock: @unchecked Sendable { var now: UInt64 = 1_000_000 }
}

extension FileAcademyPersistence {
    func loadOrNil() -> AcademyProgress? { try? load() ?? nil }
}

@MainActor
final class AcademySurfaceProbe: NSObject, WKNavigationDelegate {
    let webView = WKWebView(frame: NSRect(x: 0, y: 0, width: 700, height: 600), configuration: {
        let c = WKWebViewConfiguration(); c.websiteDataStore = .nonPersistent(); return c
    }())
    private var continuation: CheckedContinuation<Void, Error>?

    func load(_ url: URL) async throws {
        webView.navigationDelegate = self
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<Void, Error>) in
            continuation = c
            webView.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())
        }
    }
    func eval(_ body: String, _ args: [String: Any]) async throws -> String {
        guard let value = try await webView.callAsyncJavaScript(body, arguments: args, in: nil, contentWorld: .page) as? String else {
            throw AcademyAcceptance.Failure(description: "no string result")
        }
        return value
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { continuation?.resume(); continuation = nil }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { continuation?.resume(throwing: error); continuation = nil }
}
