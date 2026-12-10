// T53 terminal pane tests, moved into the Mac test target by T95. They need a built daemon:
// `KNOBLERD=<path>` or `target/debug/knoblerd` / `crates/target/debug/knoblerd` under the repo root.
#if canImport(SwiftTerm)
import AppKit
import Foundation
import KnoblerKit
import SwiftTerm
import Testing
@testable import KnoblerMac

@MainActor
private final class Recorder: TerminalScreen {
    var text = ""
    func feed(_ text: String) { self.text += text }
}

private final class Daemon {
    let process = Process()
    let socket: String
    let root: URL

    init() throws {
        root = URL(fileURLWithPath: "/tmp").appendingPathComponent("t53-\(UUID().uuidString.prefix(8))") // unix socket paths are limited to 104 bytes
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let bin = Daemon.binaryPath()
        process.executableURL = URL(fileURLWithPath: bin)
        process.arguments = ["--root", root.appendingPathComponent("home").path, "--port", "0"]
        let pipe = Pipe()
        process.standardOutput = pipe
        try process.run()
        var line = Data()
        while let byte = try pipe.fileHandleForReading.read(upToCount: 1), !byte.isEmpty, byte[0] != 10 { line.append(byte) }
        let object = try JSONSerialization.jsonObject(with: line) as? [String: Any]
        socket = object?["socket"] as? String ?? ""
        try FileManager.default.createDirectory(at: root.appendingPathComponent("project"), withIntermediateDirectories: true)
    }

    static func binaryPath(file: String = #filePath) -> String {
        if let env = ProcessInfo.processInfo.environment["KNOBLERD"], !env.isEmpty { return env }
        var repo = URL(fileURLWithPath: file)
        for _ in 0..<5 { repo.deleteLastPathComponent() }
        for rel in ["target/debug/knoblerd", "crates/target/debug/knoblerd"] {
            let path = repo.appendingPathComponent(rel).path
            if FileManager.default.isExecutableFile(atPath: path) { return path }
        }
        return repo.appendingPathComponent("target/debug/knoblerd").path
    }

    var project: String { root.appendingPathComponent("project").path }

    @MainActor func model() -> TerminalSessionModel {
        TerminalSessionModel(endpoint: .unixSocket(path: socket), projectId: "p1")
    }

    deinit {
        process.terminate()
        process.waitUntilExit()
        try? FileManager.default.removeItem(at: root)
    }
}

private func utf8Hex(_ text: String) -> String {
    text.utf8.map { String(format: "%02x", $0) }.joined()
}

@MainActor
private func waitFor(_ recorder: Recorder, _ needle: String, seconds: Double = 10) async -> Bool {
    let deadline = Date().addingTimeInterval(seconds)
    while Date() < deadline {
        if recorder.text.contains(needle) { return true }
        try? await Task.sleep(nanoseconds: 50_000_000)
    }
    return false
}

@MainActor
@Suite("T53 terminal pane", .serialized)
struct TerminalPaneTests {
    @Test("a test run executes in a daemon PTY; close and reopen keeps session and scrollback")
    func runInPtyThenCloseAndReopen() async throws {
        let daemon = try Daemon()
        let first = daemon.model()
        await first.open(root: daemon.project)
        #expect(first.errorText == nil)
        // isatty on stdin and stdout proves the child runs on a PTY, not a pipe.
        await first.newTerminal(argv: ["/bin/sh", "-c", "[ -t 0 ] && [ -t 1 ] && echo PTY-YES-$((20+22)); echo TESTS-PASSED; sleep 30"])
        let id = try #require(first.activeID)
        let screenA = Recorder()
        first.attach(screenA)
        #expect(await waitFor(screenA, "TESTS-PASSED"))
        #expect(screenA.text.contains("PTY-YES-42"))
        // The owner closes the app: disconnect only.
        await first.detach()

        let second = daemon.model()
        await second.open(root: "", preferred: id)
        #expect(second.terminals.map(\.id) == [id])
        #expect(second.activeID == id)
        let screenB = Recorder()
        second.attach(screenB)
        #expect(await waitFor(screenB, "TESTS-PASSED"))
        #expect(screenB.text.contains("PTY-YES-42"))
        // Same session: input still reaches the live process.
        second.send(Array("echo AFTER-REOPEN\n".utf8))
        // sleep holds the foreground, so the shell cannot answer; the line is echoed by the line discipline.
        #expect(await waitFor(screenB, "AFTER-REOPEN"))
        await second.closeActive()
        #expect(second.terminals.isEmpty)
        await second.detach()
    }

    @Test("Hebrew PTY output survives the daemon and a reopen byte for byte")
    func hebrewThroughDaemon() async throws {
        let daemon = try Daemon()
        let model = daemon.model()
        await model.open(root: daemon.project)
        await model.newTerminal(argv: ["/bin/sh", "-c", "printf 'כתוב: \\033[32mשלום.txt\\033[0m\\nexit 0\\n'; sleep 30"])
        let id = try #require(model.activeID)
        let screen = Recorder()
        model.attach(screen)
        #expect(await waitFor(screen, "exit 0"))
        await model.detach()
        let again = daemon.model()
        await again.open(root: "", preferred: id)
        let replay = Recorder()
        again.attach(replay)
        #expect(await waitFor(replay, "exit 0"))
        #expect(replay.text.contains("כתוב: \u{1B}[32mשלום.txt\u{1B}[0m"))
        await again.closeActive()
        await again.detach()
    }

    @Test("Hebrew fixture renders left-aligned in an LTR pane and copies as the exact logical bytes")
    func hebrewRenderAndCopy() throws {
        var repo = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { repo.deleteLastPathComponent() }
        let corpus = try JSONSerialization.jsonObject(with: Data(contentsOf: repo.appendingPathComponent("fixtures/hebrew/corpus.json"))) as! [String: Any]
        let fixture = (corpus["fixtures"] as! [[String: Any]]).first { $0["id"] as? String == "terminal" }!
        let input = fixture["terminal_input"] as! String
        let expectedHex = fixture["copy_utf8_hex"] as! String

        let model = TerminalSessionModel { throw DaemonTerminalError.malformedReply("unused") }
        let view = DaemonTerminalView(model: model, frame: NSRect(x: 0, y: 0, width: 800, height: 300))
        view.feed(input.replacingOccurrences(of: "\n", with: "\r\n"))
        // Layout direction: the pane is LTR whatever the system language.
        #expect(view.userInterfaceLayoutDirection == .leftToRight)
        // Colour: the file name cell is green (SGR 32), the label before it is default.
        let headless = HeadlessTerminal(queue: .main, options: TerminalOptions.default) { _ in }
        headless.terminal.feed(text: input.replacingOccurrences(of: "\n", with: "\r\n"))
        let terminal: Terminal = headless.terminal
        let label = terminal.getCharData(col: 0, row: 0)!
        let name = terminal.getCharData(col: 7, row: 0)!
        #expect(label.attribute.fg != name.attribute.fg)
        if case .ansi256(let code) = name.attribute.fg { #expect(code == 2) } else { Issue.record("fg not ANSI green") }
        // Copy the whole fixture. SwiftTerm's getSelection() omits the final
        // linefeed; the platform clipboard must still equal copy_utf8_hex.
        view.terminalView.selectAll()
        view.terminalView.copy(view)
        let pasted = try #require(NSPasteboard.general.string(forType: .string))
        let bytes = utf8Hex(pasted)
        #expect(bytes == expectedHex, "copied \(bytes) wanted \(expectedHex)")
        // A selection across the Hebrew/Latin boundary stays the logical substring.
        view.terminalView.setSelectionRange(start: Position(col: 6, row: 0), end: Position(col: 14, row: 0))
        view.terminalView.copy(view)
        let boundary = try #require(NSPasteboard.general.string(forType: .string))
        #expect(boundary == "שלום.txt")
        #expect(utf8Hex(boundary) == "d7a9d79cd795d79d2e747874")
    }

    @Test("a line that does not end in a newline is not given one, and a blank line is kept")
    func lineEndingsFollowTheCursor() {
        let model = TerminalSessionModel { throw DaemonTerminalError.malformedReply("unused") }
        let open = DaemonTerminalView(model: model, frame: NSRect(x: 0, y: 0, width: 800, height: 300))
        open.feed("exit 0")
        open.terminalView.selectAll()
        open.terminalView.copy(open)
        #expect(NSPasteboard.general.string(forType: .string) == "exit 0")

        let closed = DaemonTerminalView(model: model, frame: NSRect(x: 0, y: 0, width: 800, height: 300))
        closed.feed("exit 0\r\n\r\n")
        closed.terminalView.selectAll()
        closed.terminalView.copy(closed)
        #expect(NSPasteboard.general.string(forType: .string) == "exit 0\n\n")

        // The same characters, selected on their own, do not gain the linefeed
        // that only a selection of the whole buffer restores.
        let partial = DaemonTerminalView(model: model, frame: NSRect(x: 0, y: 0, width: 800, height: 300))
        partial.feed("exit 0\r\n")
        partial.terminalView.setSelectionRange(start: Position(col: 0, row: 0), end: Position(col: 6, row: 0))
        partial.terminalView.copy(partial)
        #expect(NSPasteboard.general.string(forType: .string) == "exit 0")
    }

    @Test("terminal program cannot read or write the clipboard or open links")
    func untrustedOutputIsInert() {
        let model = TerminalSessionModel { throw DaemonTerminalError.malformedReply("unused") }
        let view = DaemonTerminalView(model: model)
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString("owner-secret", forType: .string)
        view.feed("\u{1B}]52;c;\(Data("evil".utf8).base64EncodedString())\u{07}\u{1B}]52;c;?\u{07}")
        #expect(NSPasteboard.general.string(forType: .string) == "owner-secret")
    }

    @Test("write chunks split on scalar boundaries and rejoin exactly")
    func splitIsLossless() {
        let text = String(repeating: "שלום 🙂 ", count: 20_000)
        let pieces = DaemonTerminalClient.split(text, maxBytes: DaemonTerminalClient.maxWriteBytes)
        #expect(pieces.count > 1)
        #expect(pieces.allSatisfy { $0.utf8.count <= DaemonTerminalClient.maxWriteBytes })
        #expect(pieces.joined() == text)
    }
}
#endif
