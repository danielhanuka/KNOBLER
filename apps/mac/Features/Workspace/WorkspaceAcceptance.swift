import AppKit
import Foundation
import ObjectiveC
import KnoblerKit

public struct WorkspaceAcceptanceReport: Sendable {
    public var text: String
    public var passed: Bool
    public var failedClauses: [String]
}

public enum WorkspaceAcceptance {
    @MainActor
    public static func run() async -> WorkspaceAcceptanceReport {
        let app = NSApplication.shared
        if app.activationPolicy() == .prohibited {
            app.setActivationPolicy(.accessory)
        }
        var clauses: [(name: String, result: String, detail: String)] = []
        func emit(_ name: String, _ result: String, _ detail: String) {
            clauses.append((name, result, detail))
        }
        func syncClause(_ name: String, _ body: () throws -> String) {
            do {
                emit(name, "pass", try body())
            } catch {
                emit(name, "fail", String(describing: error))
            }
        }
        func asyncClause(_ name: String, _ body: () async throws -> String) async {
            do {
                emit(name, "pass", try await body())
            } catch {
                emit(name, "fail", String(describing: error))
            }
        }

        syncClause("registry install replaces the planned workspace slot") {
            try registryClause()
        }

        let scratch = URL(fileURLWithPath: "/tmp/t54-run-\(ProcessInfo.processInfo.processIdentifier)", isDirectory: true)
        let repo = scratch.appendingPathComponent("repo", isDirectory: true)
        let daemonRoot = scratch.appendingPathComponent("daemon", isDirectory: true)
        let inboxURL = scratch.appendingPathComponent("worker-inbox.jsonl")
        try? FileManager.default.removeItem(at: scratch)
        do {
            try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        } catch {
            emit("scratch directory", "fail", String(describing: error))
            return WorkspaceAcceptanceReport(
                text: "T54 acceptance\nscratch \(scratch.path)\nCLAUSE FAIL: scratch directory\n\(error)\nRESULT fail",
                passed: false,
                failedClauses: ["scratch directory"]
            )
        }

        syncClause("paths stay inside the opened root") {
            _ = try WorkspacePaths.resolve(root: repo, relative: "edit/מעורב.txt")
            do {
                _ = try WorkspacePaths.resolve(root: repo, relative: "../outside")
                return "escape was accepted"
            } catch {
                return "refused ../outside"
            }
        }
        if clauses.last?.detail == "escape was accepted" {
            clauses[clauses.count - 1].result = "fail"
        }

        var daemon: RunningDaemon?
        var surfacePage: URL?
        syncClause("surface bundle") {
            let page = try buildSurface()
            surfacePage = page
            return page.path
        }

        await asyncClause("daemon workspace") {
            let binary = try knoblerdBinary()
            let running = try startDaemon(binary: binary, root: daemonRoot)
            daemon = running
            return "\(binary.path) socket \(running.socketPath)"
        }

        let model = WorkspaceModel(projectId: "t54")
        model.inbox = WorkspaceWorkerInbox(url: inboxURL)
        let mixed = Data("\u{feff}abc שלום def\r\nשורה שנייה with `git diff`\r\n".utf8)
        let edited = Data("\u{feff}עוד abc שלום def\r\nשורה שנייה with `git diff`\r\n".utf8)
        let comment = "החזירו את הברכה לפונקציה, not a literal"

        if let daemon {
            let endpoint = KCPEndpoint.unixSocket(path: daemon.socketPath)
            await asyncClause("explore a real repo") {
                try prepareRepo(repo, mixed: mixed)
                try await model.openWorkspace(root: repo, endpoint: endpoint)
                let rootNames = model.entries.map(\.name).sorted()
                guard rootNames.contains("edit"), rootNames.contains("notes"), rootNames.contains("lib.txt"), rootNames.contains("f.txt") else {
                    throw WorkspaceFailure(happened: "הסייר לא הראה את קבצי המאגר.", preserved: "המאגר לא נמחק.", next: "מרעננים את העץ.", kind: "tree")
                }
                try await model.enter("edit")
                let nested = model.entries.map(\.name)
                guard nested.contains("מעורב.txt") else {
                    throw WorkspaceFailure(happened: "הסייר לא נכנס לתיקייה.", preserved: "המאגר לא נמחק.", next: "פותחים את התיקייה שוב.", kind: "tree")
                }
                try await model.goUp()
                return "root \(rootNames.joined(separator: ",")) edit \(nested.joined(separator: ",")) opened \(model.root?.path ?? "")"
            }

            await asyncClause("palette find-in-project") {
                model.searchQuery = "סימן ייחודי"
                try await model.perform(.findInProject)
                guard let hit = model.searchHits.first(where: { $0.path == "marker.txt" }) else {
                    throw WorkspaceFailure(happened: "החיפוש לא מצא את הקובץ.", preserved: "המאגר לא נמחק.", next: "מריצים את החיפוש שוב.", kind: "search")
                }
                return "\(hit.path):\(hit.line):\(hit.column) \(hit.text)"
            }

            await asyncClause("palette go-to-definition") {
                model.definitionPath = "lib.txt"
                model.caretLine = 4
                model.caretCharacter = 0
                try await model.perform(.goToDefinition)
                guard let found = model.definition else {
                    throw WorkspaceFailure(happened: "לא התקבלה הגדרה.", preserved: "הקובץ נשאר במקום.", next: "מנסים שוב על השם.", kind: "definition")
                }
                guard found.path == "lib.txt", found.line == 0, found.character == 5, found.source == "lexical" else {
                    throw WorkspaceFailure(happened: "ההגדרה לא הצביעה על func greet.", preserved: "הקובץ לא נמחק.", next: "בודקים את מיקום הסמן.", kind: "definition")
                }
                return "\(found.path):\(found.line):\(found.character) \(found.source)"
            }

            await asyncClause("palette stage hunk") {
                try await model.refreshGit()
                model.selectedGitPath = "f.txt"
                model.selectedHunkIndex = 0
                try await model.loadHunks(path: "f.txt", staged: false)
                let before = model.gitHunks.count
                try await model.perform(.stageHunk)
                try await model.loadHunks(path: "f.txt", staged: true)
                let staged = model.gitHunks.count
                try await model.loadHunks(path: "f.txt", staged: false)
                let unstaged = model.gitHunks.count
                guard before == 2, staged == 1, unstaged == 1 else {
                    throw WorkspaceFailure(happened: "המקטע לא נכנס לאינדקס לבד.", preserved: "שאר השינויים נשארו.", next: "מרעננים את מצב Git.", kind: "git")
                }
                return "before \(before) staged \(staged) unstaged \(unstaged)"
            }
        }

        await asyncClause("edit a mixed Hebrew and English file") {
            guard let page = surfacePage else {
                throw WorkspaceFailure(happened: "אין ערכת תצוגה.", preserved: "הקובץ לא נערך.", next: "בונים את ערכת התצוגה.", kind: "surface")
            }
            let host = WorkspaceSurfaceHost()
            try await host.load(page: page)
            let probe = try await host.probeMixedFile()
            try assertProbe(probe)
            let relative = "edit/מעורב.txt"
            try await host.openEditor(path: relative, bytes: mixed, projectId: "t54", revision: 0)
            let saved = try await host.saveEditor()
            try await model.applySurfaceCommand(saved)
            let untouched = try Data(contentsOf: repo.appendingPathComponent("edit/מעורב.txt"))
            guard untouched == mixed else {
                throw WorkspaceFailure(happened: "שמירה בלי עריכה שינתה בתים.", preserved: "המקור ידוע.", next: "שומרים שוב בלי שינוי.", kind: "bytes")
            }
            try await host.insertAtStart("עוד ")
            let changed = try await host.saveEditor()
            try await model.applySurfaceCommand(changed)
            let after = try Data(contentsOf: repo.appendingPathComponent("edit/מעורב.txt"))
            guard after == edited else {
                throw WorkspaceFailure(happened: "העריכה לא שמרה את הבתים המעורבים.", preserved: "השמירה הקודמת נשארה אם ההחלפה נכשלה.", next: "פותחים את הקובץ ומשווים בתים.", kind: "bytes")
            }
            return "caret \(probe.walk.count) selection \(probe.selectionText) copy \(probe.copied == probe.copyExpected) gap \(model.fileWriteDaemonKind ?? "accepted")"
        }

        await asyncClause("review an agent diff and return the rejection") {
            guard let page = surfacePage else {
                throw WorkspaceFailure(happened: "אין ערכת תצוגה.", preserved: "הסקירה לא נשלחה.", next: "בונים את ערכת התצוגה.", kind: "surface")
            }
            let outputs = try gateOutputs(repo: repo)
            try agentEdit(repo)
            let diff = try git(repo, ["diff", "--no-ext-diff", "--no-color", "-U3", "--", "lib.txt", "notes/סיכום.md"])
            let s1 = ReviewStep(
                id: "s1",
                title: "עדכון הסיכום",
                workerID: "worker-s1",
                gate: ReviewGate(id: "g1", name: "lint", outputRef: "gate/s1/lint")
            )
            let s2 = ReviewStep(
                id: "s2",
                title: "Greeting",
                workerID: "worker-s2",
                gate: ReviewGate(id: "g2", name: "test", outputRef: "gate/s2/test")
            )
            let review = AgentDiffReview.fromGitDiff(
                diff,
                steps: [s1, s2],
                pathSteps: ["notes/סיכום.md": "s1", "lib.txt": "s2"],
                gateOutputs: outputs
            )
            guard review.hunks.contains(where: { $0.id == "notes/סיכום.md#0" }),
                  review.hunks.contains(where: { $0.id == "lib.txt#0" }) else {
                throw WorkspaceFailure(happened: "ההשוואה מהמאגר לא כללה את שני המקטעים.", preserved: "הקבצים נשארו.", next: "מריצים git diff שוב.", kind: "review")
            }
            model.loadReview(review)
            for hunk in review.hunks {
                let shown = model.revealGate(for: hunk.id)
                let ref = review.gateRef(for: hunk)
                guard let ref, shown == outputs[ref], shown?.isEmpty == false else {
                    throw WorkspaceFailure(happened: "המקטע לא פתח את פלט הבדיקה שלו.", preserved: "ההחלטה לא נשלחה.", next: "לוחצים שוב על פלט הבדיקה.", kind: "gate")
                }
            }
            let host = WorkspaceSurfaceHost()
            try await host.load(page: page)
            try await host.mountReview(json: review.surfaceJSON(), projectId: "t54", revision: 0)
            let groups = try await host.reviewGroupSteps()
            guard groups == ["s1", "s2"] else {
                throw WorkspaceFailure(happened: "המקטעים לא קובצו לפי שלב.", preserved: "ההחלטה לא נשלחה.", next: "טוענים את הסקירה מחדש.", kind: "review")
            }
            let panels = try await host.openEveryHunkGate()
            for hunk in review.hunks {
                let ref = review.gateRef(for: hunk) ?? ""
                guard panels[hunk.id] == outputs[ref] else {
                    throw WorkspaceFailure(happened: "התצוגה לא פתחה את פלט הבדיקה של המקטע.", preserved: "ההחלטה לא נשלחה.", next: "לוחצים על פלט הבדיקה במקטע.", kind: "gate")
                }
            }
            let worker = try startWorker(inbox: inboxURL, hunkID: "lib.txt#0")
            let command = try await host.rejectInReview(hunkID: "lib.txt#0", comment: comment)
            let params = command["params"]?.objectValue ?? [:]
            guard command["method"]?.stringValue == "step.review_decide",
                  Wire.string(params, "decision") == "reject",
                  Wire.string(params, "comment") == comment,
                  Wire.string(params, "hunk_id") == "lib.txt#0",
                  Wire.string(params, "step") == "s2" else {
                worker.terminate()
                throw WorkspaceFailure(happened: "פקודת הדחייה לא כללה את ההערה.", preserved: "הקבצים לא שונו.", next: "שולחים דחייה עם הערה.", kind: "review")
            }
            try await model.applySurfaceCommand(command)
            let returned = try waitWorker(worker)
            guard returned == comment else {
                throw WorkspaceFailure(happened: "העובד לא קיבל את הערת הדחייה.", preserved: "ההערה נשארה בפקודה.", next: "שולחים את הדחייה שוב.", kind: "worker")
            }
            return "groups \(groups.joined(separator: ",")) worker \(returned) daemon \(model.reviewDaemonKind ?? "accepted")"
        }

        if daemon != nil {
            await asyncClause("language diagnostics") {
                let file = repo.appendingPathComponent("bad.c")
                try "int main( {\n".write(to: file, atomically: false, encoding: .utf8)
                try await model.configureLanguageServer(ext: "c", command: ["/usr/bin/clangd"])
                try await model.loadDiagnostics(path: "bad.c")
                if model.diagnostics.isEmpty {
                    try await model.loadDiagnostics(path: "bad.c")
                }
                guard let first = model.diagnostics.first else {
                    throw WorkspaceFailure(
                        happened: "אבחון השפה לא החזיר ממצא.",
                        preserved: "הקובץ bad.c נשאר.",
                        next: "בודקים ש־clangd זמין ומריצים שוב.",
                        kind: model.diagnosticsNote ?? "empty"
                    )
                }
                return first.message
            }
        }

        daemon?.stop()

        syncClause("Hebrew chrome has no bidi controls") {
            let bad = WorkspaceCopy.audited.filter { $0.isEmpty || HebrewBidi.containsBidiControlCharacters($0) }
            guard bad.isEmpty else {
                throw WorkspaceFailure(happened: "מחרוזת ממשק אינה תקינה.", preserved: "שאר המחרוזות נשארו.", next: "מתקנים את הנוסח.", kind: "hebrew")
            }
            return "\(WorkspaceCopy.audited.count) strings"
        }

        let failed = clauses.filter { $0.result == "fail" }.map(\.name)
        var lines = ["T54 acceptance", "scratch \(scratch.path)"]
        for clause in clauses {
            lines.append("CLAUSE \(clause.result.uppercased()): \(clause.name)")
            lines.append(clause.detail)
        }
        lines.append(failed.isEmpty ? "RESULT pass" : "RESULT fail")
        return WorkspaceAcceptanceReport(
            text: lines.joined(separator: "\n"),
            passed: failed.isEmpty,
            failedClauses: failed
        )
    }

    @MainActor
    private static func registryClause() throws -> String {
        let registry = FeatureModuleRegistry.defaultRegistry()
        let before = registry.module(for: "workspace")?.availability
        let order = registry.modules.map(\.id)
        WorkspaceFeatureModule.install(into: registry)
        let module = registry.module(for: "workspace")
        let runtime = KnoblerMacRuntime(registry: registry, persistence: InMemorySessionPersistence())
        let context = FeatureModuleContext(controller: runtime.controller, selectModule: { _ in })
        _ = module?.makeView(context: context)
        guard before == .planned(taskID: "T54"),
              module?.availability == .active,
              module?.usesSurfaceKit == true,
              registry.modules.map(\.id) == order,
              registry.moduleID(forShortcutDigit: "5") == "workspace" else {
            throw WorkspaceFailure(happened: "המודול לא החליף את המשבצת המתוכננת.", preserved: "שאר המודולים נשארו.", next: "רושמים את מודול סביבת העבודה.", kind: "registry")
        }
        return "installed in place shortcut 5"
    }

    @MainActor
    private static func assertProbe(_ probe: EditorProbeReport) throws {
        let positions = probe.walk.map(\.x)
        let heads = probe.walk.map(\.head)
        guard probe.unedited,
              probe.styled == "flex",
              positions.allSatisfy({ $0 != nil }),
              positions.compactMap({ $0 }) == positions.compactMap({ $0 }).sorted(),
              zip(heads, heads.dropFirst()).contains(where: { $0 > $1 }),
              heads.last == probe.lineLength,
              probe.selectionFrom == 0,
              probe.selectionTo == 8,
              probe.selectionText == "abc שלום",
              probe.copyHasData,
              probe.copied == probe.copyExpected,
              probe.copiedLines == "abc שלום def\nשורה שנייה with `git diff`",
              probe.pasted == probe.pastedExpected else {
            let copyMatch = probe.copied == probe.copyExpected
            let linesMatch = probe.copiedLines == "abc שלום def\nשורה שנייה with `git diff`"
            let pasteMatch = probe.pasted == probe.pastedExpected
            throw WorkspaceFailure(
                happened: "הסמן, הבחירה או הלוח לא שמרו על הסדר הלוגי.",
                preserved: "הקובץ על הדיסק לא הוחלף בבדיקה הזו.",
                next: "פותחים את הקובץ המעורב ובודקים שוב.",
                kind: "editor unedited=\(probe.unedited) styled=\(probe.styled) heads=\(heads) xs=\(positions) sel=\(probe.selectionFrom)..\(probe.selectionTo) \(probe.selectionText) copy=\(copyMatch) lines=\(linesMatch) paste=\(pasteMatch)"
            )
        }
    }

}

private struct RunningDaemon {
    var process: Process
    var socketPath: String

    func stop() {
        if process.isRunning {
            process.terminate()
            process.waitUntilExit()
        }
    }
}

private func knoblerdBinary() throws -> URL {
    let candidates = [
        URL(fileURLWithPath: "/tmp/t54-target/debug/knoblerd"),
        URL(fileURLWithPath: "target/debug/knoblerd"),
    ]
    if let found = candidates.first(where: { FileManager.default.isExecutableFile(atPath: $0.path) }) {
        return found
    }
    throw WorkspaceFailure(
        happened: "קובץ השירות knoblerd לא נמצא.",
        preserved: "המאגר לא נפתח.",
        next: "בונים את knoblerd ומריצים שוב.",
        kind: "daemon"
    )
}

private func startDaemon(binary: URL, root: URL) throws -> RunningDaemon {
    try? FileManager.default.removeItem(at: root)
    let process = Process()
    process.executableURL = binary
    process.arguments = ["--root", root.path, "--port", "0"]
    let output = Pipe()
    let errors = Pipe()
    process.standardOutput = output
    process.standardError = errors
    try process.run()
    let handle = output.fileHandleForReading
    var data = Data()
    let deadline = Date().addingTimeInterval(20)
    while !data.contains(0x0A) && Date() < deadline {
        if !process.isRunning { break }
        let available = handle.availableData
        if available.isEmpty { break }
        data.append(available)
    }
    guard let line = String(data: data, encoding: .utf8)?.split(separator: "\n").first,
          let object = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any],
          let socket = object["socket"] as? String else {
        let stderr = String(data: errors.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
        let stdout = String(data: data, encoding: .utf8) ?? ""
        process.terminate()
        throw WorkspaceFailure(
            happened: "השירות המקומי לא עלה.",
            preserved: "המאגר לא נפתח.",
            next: "בודקים את פלט השירות ומפעילים שוב.",
            kind: "stdout \(stdout) stderr \(stderr)"
        )
    }
    return RunningDaemon(process: process, socketPath: socket)
}

private func buildSurface() throws -> URL {
    let root = try repositoryRoot()
    let script = root.appendingPathComponent("web/surface/build.mjs")
    let output = try run(
        URL(fileURLWithPath: "/usr/bin/env"),
        ["node", script.path, "--emit"],
        cwd: root,
        env: ["TMPDIR": "/tmp"]
    )
    if let range = output.range(of: "Built offline bundle in ") {
        let path = output[range.upperBound...].trimmingCharacters(in: .whitespacesAndNewlines)
        let page = URL(fileURLWithPath: path).appendingPathComponent("index.html")
        if let copied = copySurfacePage(page) { return copied }
    }
    let dist = root.appendingPathComponent("web/surface/dist/index.html")
    if let copied = copySurfacePage(dist) { return copied }
    if let located = SurfaceBundleLocator.locateIndexHTML(currentDirectory: root), let copied = copySurfacePage(located) {
        return copied
    }
    throw WorkspaceFailure(
        happened: "בניית ערכת התצוגה נכשלה.",
        preserved: "העורך לא נפתח.",
        next: "מריצים את בניית ערכת התצוגה ופותחים את index.html.",
        kind: "surface"
    )
}

private func copySurfacePage(_ page: URL) -> URL? {
    guard FileManager.default.isReadableFile(atPath: page.path) else { return nil }
    let directory = URL(fileURLWithPath: "/tmp/t54-surface", isDirectory: true)
    let copy = directory.appendingPathComponent("index.html")
    do {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try? FileManager.default.removeItem(at: copy)
        try FileManager.default.copyItem(at: page, to: copy)
        return copy
    } catch {
        return page
    }
}

private func repositoryRoot() throws -> URL {
    var url = URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true)
    for _ in 0..<8 {
        if FileManager.default.fileExists(atPath: url.appendingPathComponent("web/surface/build.mjs").path) {
            return url
        }
        url.deleteLastPathComponent()
    }
    throw WorkspaceFailure(
        happened: "שורש המאגר לא נמצא.",
        preserved: "שום קובץ לא נבנה.",
        next: "מריצים מתוך תיקיית KNOBLER.",
        kind: "root"
    )
}

private func prepareRepo(_ repo: URL, mixed: Data) throws {
    try FileManager.default.createDirectory(at: repo.appendingPathComponent("edit"), withIntermediateDirectories: true)
    try FileManager.default.createDirectory(at: repo.appendingPathComponent("notes"), withIntermediateDirectories: true)
    try mixed.write(to: repo.appendingPathComponent("edit/מעורב.txt"))
    let notes = "שורה ראשונה\nשורה שנייה with git diff\nשורה שלישית\n"
    try notes.write(to: repo.appendingPathComponent("notes/סיכום.md"), atomically: false, encoding: .utf8)
    let lib = "func greet() {\n  return 1\n}\n\ngreet()\n"
    try lib.write(to: repo.appendingPathComponent("lib.txt"), atomically: false, encoding: .utf8)
    let marker = "סימן ייחודי T54\n"
    try marker.write(to: repo.appendingPathComponent("marker.txt"), atomically: false, encoding: .utf8)
    let base = (1...30).map { "line \($0)\n" }.joined()
    try base.write(to: repo.appendingPathComponent("f.txt"), atomically: false, encoding: .utf8)
    _ = try git(repo, ["init", "-q"])
    _ = try git(repo, ["add", "."])
    _ = try git(repo, ["commit", "-q", "-m", "init"])
    let edited = base.replacingOccurrences(of: "line 2\n", with: "LINE 2\n").replacingOccurrences(of: "line 28\n", with: "LINE 28\n")
    try edited.write(to: repo.appendingPathComponent("f.txt"), atomically: false, encoding: .utf8)
}

private func agentEdit(_ repo: URL) throws {
    let notes = "שורה ראשונה\nשורה שנייה (עודכן) with git diff\nשורה שלישית\n"
    try notes.write(to: repo.appendingPathComponent("notes/סיכום.md"), atomically: false, encoding: .utf8)
    let lib = "func greet() {\n  return 1\n}\n\ngreet()\n// note from the agent\n"
    try lib.write(to: repo.appendingPathComponent("lib.txt"), atomically: false, encoding: .utf8)
}

private func gateOutputs(repo: URL) throws -> [String: String] {
    let python = URL(fileURLWithPath: "/usr/bin/python3")
    let lint = try run(python, ["-c", "print('lint: notes ok')\nprint('בדיקת סגנון עברה')"], cwd: repo, env: ["PYTHONIOENCODING": "utf-8"])
    let test = try run(python, ["-c", "print('running 1 test')\nprint('test greet ... ok')"], cwd: repo, env: ["PYTHONIOENCODING": "utf-8"])
    return ["gate/s1/lint": lint, "gate/s2/test": test]
}

@discardableResult
private func git(_ repo: URL, _ args: [String]) throws -> String {
    var env = ProcessInfo.processInfo.environment
    env["GIT_CONFIG_GLOBAL"] = "/dev/null"
    env["GIT_CONFIG_SYSTEM"] = "/dev/null"
    let arguments = ["-C", repo.path, "-c", "user.name=T54", "-c", "user.email=t54@example.invalid", "-c", "core.quotepath=off", "-c", "core.autocrlf=false"] + args
    return try run(URL(fileURLWithPath: "/usr/bin/git"), arguments, cwd: repo, env: env)
}

private func run(_ executable: URL, _ arguments: [String], cwd: URL, env: [String: String]?) throws -> String {
    let process = Process()
    process.executableURL = executable
    process.arguments = arguments
    process.currentDirectoryURL = cwd
    if let env {
        var full = ProcessInfo.processInfo.environment
        for (key, value) in env { full[key] = value }
        process.environment = full
    }
    let output = Pipe()
    let errors = Pipe()
    process.standardOutput = output
    process.standardError = errors
    try process.run()
    process.waitUntilExit()
    let text = String(data: output.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
    if process.terminationStatus != 0 {
        let stderr = String(data: errors.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
        throw WorkspaceFailure(
            happened: "פקודה נכשלה: \(executable.lastPathComponent).",
            preserved: "הקבצים שנשמרו נשארו.",
            next: "בודקים את הפלט ומריצים שוב.",
            kind: stderr.isEmpty ? text : stderr
        )
    }
    return text
}

private func startWorker(inbox: URL, hunkID: String) throws -> Process {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
    process.arguments = ["-c", workerSource, inbox.path, hunkID]
    var env = ProcessInfo.processInfo.environment
    env["PYTHONIOENCODING"] = "utf-8"
    process.environment = env
    let output = Pipe()
    process.standardOutput = output
    process.standardError = Pipe()
    process.qualityOfService = .userInitiated
    try process.run()
    objc_setAssociatedObject(process, &workerOutputKey, output, .OBJC_ASSOCIATION_RETAIN)
    return process
}

private func waitWorker(_ process: Process) throws -> String {
    let deadline = Date().addingTimeInterval(15)
    while process.isRunning && Date() < deadline {
        RunLoop.current.run(mode: .default, before: Date().addingTimeInterval(0.05))
    }
    if process.isRunning {
        process.terminate()
        throw WorkspaceFailure(
            happened: "העובד לא קרא את ההערה בזמן.",
            preserved: "שורת הדחייה נשארה בקובץ הדואר.",
            next: "בודקים את קובץ הדואר של העובד.",
            kind: "worker"
        )
    }
    let pipe = objc_getAssociatedObject(process, &workerOutputKey) as? Pipe
    let text = String(data: pipe?.fileHandleForReading.readDataToEndOfFile() ?? Data(), encoding: .utf8) ?? ""
    guard process.terminationStatus == 0 else {
        throw WorkspaceFailure(
            happened: "העובד יצא בלי ההערה.",
            preserved: "שורת הדחייה נשארה בקובץ הדואר.",
            next: "שולחים את הדחייה שוב.",
            kind: "worker"
        )
    }
    return text
}

private var workerOutputKey: UInt8 = 0

private let workerSource = """
import json, sys, time
path, hunk = sys.argv[1], sys.argv[2]
deadline = time.time() + 12
while time.time() < deadline:
    try:
        lines = open(path, encoding="utf-8").read().splitlines()
    except FileNotFoundError:
        lines = []
    for line in lines:
        item = json.loads(line)
        if item.get("hunk_id") == hunk and item.get("decision") == "reject":
            sys.stdout.write(item.get("comment", ""))
            raise SystemExit(0)
    time.sleep(0.05)
raise SystemExit(1)
"""
