// T53 reviewer probe. Plain executable (no Swift Testing) compiled against the
// current KnoblerMac sources + compiled KnoblerKit.o + SwiftTerm.o.
// Exercises every Accept: clause with independent assertions.
import AppKit
import Foundation
import KnoblerMac
import SwiftTerm

func hex(_ s: String) -> String { s.utf8.map { String(format: "%02x", $0) }.joined() }

var failures = 0
func check(_ name: String, _ cond: Bool, _ detail: String = "") {
    print("\(cond ? "PASS" : "FAIL")  \(name)\(detail.isEmpty ? "" : "  [\(detail)]")")
    if !cond { failures += 1 }
}

@MainActor
private final class ProbeScreen: TerminalScreen {
    var text = ""
    func feed(_ text: String) { self.text += text }
}

@MainActor
private func waitFor(_ screen: ProbeScreen, _ needle: String, seconds: Double = 15) async -> Bool {
    let deadline = Date().addingTimeInterval(seconds)
    while Date() < deadline {
        if screen.text.contains(needle) { return true }
        try? await Task.sleep(nanoseconds: 50_000_000)
    }
    return false
}

@MainActor
private final class ProbeDaemon {
    let process = Process()
    let socket: String
    let root: URL
    init() throws {
        root = URL(fileURLWithPath: "/tmp").appendingPathComponent("t53rev-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let bin = ProcessInfo.processInfo.environment["KNOBLERD"] ?? "/Users/owner/Developer/KNOBLER-wt/T53/target/debug/knoblerd"
        process.executableURL = URL(fileURLWithPath: bin)
        process.arguments = ["--root", root.appendingPathComponent("home").path, "--port", "0"]
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = Pipe()
        try process.run()
        var line = Data()
        while let byte = try pipe.fileHandleForReading.read(upToCount: 1), !byte.isEmpty, byte[0] != 10 { line.append(byte) }
        let object = try JSONSerialization.jsonObject(with: line) as? [String: Any]
        socket = object?["socket"] as? String ?? ""
        try FileManager.default.createDirectory(at: root.appendingPathComponent("project"), withIntermediateDirectories: true)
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

@MainActor
private func copyChecks() throws {
    let corpusPath = "/Users/owner/Developer/KNOBLER-wt/T53/fixtures/hebrew/corpus.json"
    let corpus = try JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: corpusPath))) as! [String: Any]
    let fixture = (corpus["fixtures"] as! [[String: Any]]).first { $0["id"] as? String == "terminal" }!
    let input = fixture["terminal_input"] as! String
    let expectedHex = fixture["copy_utf8_hex"] as! String

    let model = TerminalSessionModel { throw DaemonTerminalError.malformedReply("unused") }
    let view = DaemonTerminalView(model: model, frame: NSRect(x: 0, y: 0, width: 800, height: 300))
    view.feed(input.replacingOccurrences(of: "\n", with: "\r\n"))

    // LTR pane
    check("pane is LTR", view.userInterfaceLayoutDirection == .leftToRight)

    // SGR green on the file-name cell (columns 6..<14), default on the label.
    let headless = HeadlessTerminal(queue: .main, options: TerminalOptions.default) { _ in }
    headless.terminal.feed(text: input.replacingOccurrences(of: "\n", with: "\r\n"))
    let terminal: Terminal = headless.terminal
    let label = terminal.getCharData(col: 0, row: 0)!
    let name = terminal.getCharData(col: 7, row: 0)!
    var labelIsGreen = false
    if case .ansi256(let c) = label.attribute.fg { labelIsGreen = (c == 2) }
    var nameIsGreen = false
    if case .ansi256(let c) = name.attribute.fg { nameIsGreen = (c == 2) }
    check("label default (not green), file name green", !labelIsGreen && nameIsGreen)

    // Whole-buffer copy == copy_utf8_hex (with trailing LF).
    view.terminalView.selectAll()
    let selection = view.terminalView.getSelection() ?? ""
    view.terminalView.copy(view)
    let pasted = NSPasteboard.general.string(forType: .string) ?? ""
    print("  selection-hex \(hex(selection))")
    print("  pasteboard-hex \(hex(pasted))")
    print("  expected-hex  \(expectedHex)")
    check("copy pasteboard bytes == fixture copy_utf8_hex (trailing LF kept)", hex(pasted) == expectedHex, "got \(hex(pasted))")

    // Hebrew/Latin boundary copies in logical order.
    view.terminalView.setSelectionRange(start: Position(col: 6, row: 0), end: Position(col: 14, row: 0))
    view.terminalView.copy(view)
    let boundary = NSPasteboard.general.string(forType: .string) ?? ""
    check("boundary selection is שלום.txt", boundary == "שלום.txt" && hex(boundary) == "d7a9d79cd795d79d2e747874", "got \(boundary) / \(hex(boundary))")

    // Line endings follow the cursor.
    do {
        let open = DaemonTerminalView(model: model, frame: NSRect(x: 0, y: 0, width: 800, height: 300))
        open.feed("exit 0")
        open.terminalView.selectAll(); open.terminalView.copy(open)
        check("no-newline line copies without a newline", NSPasteboard.general.string(forType: .string) == "exit 0")
    }
    do {
        let closed = DaemonTerminalView(model: model, frame: NSRect(x: 0, y: 0, width: 800, height: 300))
        closed.feed("exit 0\r\n\r\n")
        closed.terminalView.selectAll(); closed.terminalView.copy(closed)
        check("blank line kept", NSPasteboard.general.string(forType: .string) == "exit 0\n\n")
    }
    do {
        let partial = DaemonTerminalView(model: model, frame: NSRect(x: 0, y: 0, width: 800, height: 300))
        partial.feed("exit 0\r\n")
        partial.terminalView.setSelectionRange(start: Position(col: 0, row: 0), end: Position(col: 6, row: 0))
        partial.terminalView.copy(partial)
        check("partial selection gains no linefeed", NSPasteboard.general.string(forType: .string) == "exit 0")
    }

    // OSC 52 must not touch the owner clipboard.
    let osc = DaemonTerminalView(model: model)
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString("owner-secret", forType: .string)
    osc.feed("\u{1B}]52;c;\(Data("evil".utf8).base64EncodedString())\u{07}\u{1B}]52;c;?\u{07}")
    check("OSC 52 leaves owner clipboard", NSPasteboard.general.string(forType: .string) == "owner-secret")
}

@MainActor
private func ptyChecks() async throws {
    let daemon = try ProbeDaemon()

    // Clause: tests run in a PTY; close and reopen keeps session and scrollback.
    let first = daemon.model()
    await first.open(root: daemon.project)
    check("open reports no error", first.errorText == nil, first.errorText ?? "")
    await first.newTerminal(argv: ["/bin/sh", "-c", "[ -t 0 ] && [ -t 1 ] && echo PTY-YES-$((20+22)); echo TESTS-PASSED; sleep 30"])
    let id = first.activeID ?? ""
    check("active id set", !id.isEmpty)
    let screenA = ProbeScreen()
    first.attach(screenA)
    check("PTY child ran on a tty (PTY-YES-42)", await waitFor(screenA, "PTY-YES-42"))
    check("scrollback read (TESTS-PASSED)", await waitFor(screenA, "TESTS-PASSED"))
    await first.detach()  // owner closes the app

    let second = daemon.model()
    await second.open(root: "", preferred: id)
    check("reopen restores the same session id", second.terminals.map(\.id) == [id], "\(second.terminals.map(\.id))")
    check("reopen restores active id", second.activeID == id)
    let screenB = ProbeScreen()
    second.attach(screenB)
    check("scrollback replayed after reopen (PTY-YES-42)", await waitFor(screenB, "PTY-YES-42"))
    check("scrollback replayed after reopen (TESTS-PASSED)", await waitFor(screenB, "TESTS-PASSED"))
    second.send(Array("echo AFTER-REOPEN\n".utf8))
    check("input reaches the live process after reopen", await waitFor(screenB, "AFTER-REOPEN"))
    await second.closeActive()
    check("close removes the terminal", second.terminals.isEmpty)
    await second.detach()

    // Hebrew bytes survive the daemon and a reopen.
    let h = daemon.model()
    await h.open(root: daemon.project)
    await h.newTerminal(argv: ["/bin/sh", "-c", "printf 'כתוב: \\033[32mשלום.txt\\033[0m\\nexit 0\\n'; sleep 30"])
    let hid = h.activeID ?? ""
    let hs = ProbeScreen()
    h.attach(hs)
    check("hebrew through daemon", await waitFor(hs, "exit 0"))
    await h.detach()
    let h2 = daemon.model()
    await h2.open(root: "", preferred: hid)
    let hs2 = ProbeScreen()
    h2.attach(hs2)
    check("hebrew survives reopen byte for byte", await waitFor(hs2, "exit 0") && hs2.text.contains("כתוב: \u{1B}[32mשלום.txt\u{1B}[0m"))
    await h2.closeActive()
    await h2.detach()
}

@main
struct ReviewProbe {
    @MainActor
    static func main() async {
        do {
            try copyChecks()
        } catch {
            print("copyChecks threw: \(error)")
            failures += 1
        }
        do {
            try await ptyChecks()
        } catch {
            print("ptyChecks threw: \(error)")
            failures += 1
        }
        print(failures == 0 ? "PROBE-RESULT: ALL PASS" : "PROBE-RESULT: \(failures) FAILURES")
        exit(failures == 0 ? 0 : 1)
    }
}
