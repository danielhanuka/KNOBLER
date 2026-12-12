import Foundation
import KnoblerKit

// Probe for T76 (IOS-07). Compiled with swiftc together with apps/ios/Features/Terminal/*.swift because
// SwiftPM cannot run in the supervisor sandbox and apps/ios/Tests is outside T76's write paths.
// `probe/run.sh` builds and runs it. Set KNOBLERD_BIN to also run the real-daemon section.

nonisolated(unsafe) var failures = 0
nonisolated(unsafe) var passes = 0
func check(_ ok: Bool, _ name: String, line: Int = #line) {
    if ok { passes += 1; print("ok   \(name)") } else { failures += 1; print("FAIL \(name) (line \(line))") }
}

final class Clock: @unchecked Sendable {
    var base = ContinuousClock.now
    func now() -> ContinuousClock.Instant { base }
    func advance(_ seconds: Int) { base = base.advanced(by: .seconds(seconds)) }
}

actor FakeSource: PhoneTerminalSource {
    var data = Data()
    var exit: Int?
    private(set) var writes: [String] = []
    private(set) var reads = 0
    func feed(_ text: String) { data.append(Data(text.utf8)) }
    func finish(_ code: Int) { exit = code }
    func list() async throws -> [PhoneTerminalInfo] {
        [PhoneTerminalInfo(id: "pty-1", title: "tests", end: UInt64(data.count), exit: exit)]
    }
    func read(id: String, from: UInt64, limit: Int) async throws -> PhoneTerminalChunk {
        reads += 1
        let start = min(Int(from), data.count)
        let slice = data.dropFirst(start).prefix(limit)
        return PhoneTerminalChunk(
            text: String(decoding: slice, as: UTF8.self), next: UInt64(start + slice.count), start: 0, exit: exit)
    }
    func write(id: String, text: String) async throws { writes.append(text) }
}

func outputBufferSection() {
    var b = TerminalOutputBuffer()
    b.append("\u{1B}[32mok\u{1B}[0m test_a\r\n\u{1B}[1;31mFAIL\u{1B}[0m test_b\n")
    check(b.plainText == "ok test_a\nFAIL test_b", "ANSI colors are removed, lines kept: \(b.plainText.debugDescription)")
    b = TerminalOutputBuffer()
    b.append("progress 10%\rprogress 99%\n")
    check(b.plainText == "progress 99%", "carriage return overwrites the line")
    b = TerminalOutputBuffer()
    b.append("abc\u{1B}[")
    b.append("2Kxyz\u{1B}]0;title")
    b.append("\u{07}!\n")
    check(b.plainText == "xyz!", "escape sequences split across reads are handled: \(b.plainText.debugDescription)")
    b = TerminalOutputBuffer()
    let mixed = "שלום tests/בדיקה.swift ✓ 🙂 עברית\n"
    b.append(mixed)
    check(b.plainText == String(mixed.dropLast()), "Hebrew, Latin and emoji keep logical order and bytes")
    check(Array(b.plainText.utf8) == Array(mixed.dropLast().utf8), "copied bytes are identical")
    b = TerminalOutputBuffer()
    for index in 0..<(TerminalOutputBuffer.maxLines + 50) { b.append("line \(index)\n") }
    check(b.lines.count == TerminalOutputBuffer.maxLines && b.droppedLines == 50, "scrollback is bounded")
    b = TerminalOutputBuffer()
    b.append("a\tb\u{07}\u{00}c\n")
    check(b.plainText == "a       bc", "tab expands and stray controls are dropped: \(b.plainText.debugDescription)")
}

@MainActor
func modelSection() async throws {
    let clock = Clock()
    let source = FakeSource()
    let model = PhoneTerminalModel(source: source, now: { clock.now() })
    await source.feed("running tests\n")
    await model.pump()
    check(model.selectedID == "pty-1" && model.output.plainText == "running tests", "first output reaches the model")
    await source.feed("test 1 ok\n")
    await model.pump()
    check(model.output.plainText == "running tests\ntest 1 ok", "later output is appended, nothing re-read")
    check(model.exitCode == nil, "terminal is still running while streaming")
    await source.finish(0)
    await model.pump()
    check(model.exitCode == 0, "exit code is shown")

    // Typing refused without a grant: zero writes.
    let live = FakeSource()
    await live.feed("$ ")
    let typing = PhoneTerminalModel(source: live, now: { clock.now() })
    await typing.pump()
    check(typing.isReadOnly, "read-only by default")
    do { try await typing.sendLine("rm -rf /"); check(false, "send without grant must throw") } catch {
        check((error as? TerminalInputError) == .noGrant, "typing without a grant is refused (noGrant)")
    }
    check(await live.writes.isEmpty, "refused typing wrote zero bytes")

    // Grant, type, expiry.
    typing.grantInput(for: .seconds(60))
    check(!typing.isReadOnly && typing.remainingGrantSeconds() == 60, "grant opens typing for 60 s")
    try await typing.sendLine("echo hi")
    check(await live.writes == ["echo hi\r"], "typing under a grant is sent")
    clock.advance(59)
    try await typing.send("x")
    clock.advance(2)
    do { try await typing.send("y"); check(false, "send after expiry must throw") } catch {
        check((error as? TerminalInputError) == .grantExpired, "typing after expiry is refused (grantExpired)")
    }
    check(await live.writes == ["echo hi\r", "x"] && typing.isReadOnly, "expired grant wrote nothing more and is closed")

    // Grant cap, scope and revocation.
    let g = typing.grantInput(for: .seconds(100_000))
    check(g.map { clock.now().duration(to: $0.expiresAt) <= .seconds(300) } == true, "grant is capped at five minutes")
    typing.revokeGrant()
    do { try await typing.send("z"); check(false, "send after revoke must throw") } catch {
        check((error as? TerminalInputError) == .noGrant, "revoked grant refuses typing")
    }
    typing.grantInput(for: .seconds(60))
    typing.stop()
    check(typing.isReadOnly, "leaving the view closes the grant")
    typing.grantInput(for: .seconds(60))
    typing.select("pty-2")
    do { try await typing.send("z"); check(false, "send to another terminal must throw") } catch {
        check((error as? TerminalInputError) == .noGrant, "a grant does not carry over to another terminal")
    }
    typing.grantInput(for: .seconds(60))
    await live.finish(1)
    typing.select("pty-1")
    await typing.pump()
    do { try await typing.send("z"); check(false, "send to exited must throw") } catch {
        check((error as? TerminalInputError) == .exited || (error as? TerminalInputError) == .noGrant, "exited terminal refuses typing")
    }
    check(await live.writes.count == 2, "no write happened after any refusal")
}

func call(_ client: KCPClient, _ method: String, _ payload: JSONObject) async throws -> JSONObject {
    try await client.sendCommand(method: method, projectId: "demo", expectedRev: 0, payload: payload).result
}

@MainActor
func daemonSection(binary: String) async throws {
    let base = URL(fileURLWithPath: "/private/tmp/t76-\(UUID().uuidString.prefix(8))", isDirectory: true)
    let home = base.appendingPathComponent("home"), repo = base.appendingPathComponent("repo")
    for dir in [home, repo] {
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    }
    defer { try? FileManager.default.removeItem(at: base) }
    let daemon = Process()
    daemon.executableURL = URL(fileURLWithPath: binary)
    daemon.arguments = ["--root", home.path, "--port", "0", "--adapter", "sim:success"]
    daemon.standardOutput = Pipe()
    try daemon.run()
    defer { daemon.terminate(); daemon.waitUntilExit() }
    let socket = home.appendingPathComponent("daemon.sock").path
    for _ in 0..<100 where !FileManager.default.fileExists(atPath: socket) { try await Task.sleep(nanoseconds: 50_000_000) }

    let client = try KCPClient(endpoint: .unixSocket(path: socket))
    try await client.connect()
    _ = try await call(client, "workspace.open", ["root": .string(repo.path)])
    let source = KCPTerminalSource(client: client, projectId: "demo")

    // 1. A running "test": one line now, the second only after a delay.
    let script = "echo 'test one: ok'; sleep 3; echo 'test two: שלום ok'"
    let started = try await call(client, "workspace.pty.start", [
        "argv": .array([.string("sh"), .string("-c"), .string(script)]), "rows": .number(24), "cols": .number(80)])
    _ = started
    let model = PhoneTerminalModel(source: source, pollInterval: .milliseconds(200))
    model.start()
    var sawFirstWhileRunning = false, sawSecond = false
    let deadline = ContinuousClock.now.advanced(by: .seconds(15))
    while ContinuousClock.now < deadline {
        let text = model.output.plainText
        if text.contains("test one: ok"), !text.contains("test two"), model.exitCode == nil { sawFirstWhileRunning = true }
        if text.contains("test two: שלום ok") { sawSecond = true; break }
        try await Task.sleep(nanoseconds: 100_000_000)
    }
    check(sawFirstWhileRunning, "daemon PTY: line one is on the phone while the test is still running")
    check(sawSecond, "daemon PTY: line two arrives later, in order, Hebrew intact")
    let ordered = model.output.plainText
    check(ordered == "test one: ok\ntest two: שלום ok", "daemon PTY: transcript is exactly the program output: \(ordered.debugDescription)")
    for _ in 0..<30 where model.exitCode == nil { try await Task.sleep(nanoseconds: 100_000_000) }
    check(model.exitCode == 0, "daemon PTY: exit code 0 shown")
    model.stop()

    // 2. Typing into a PTY that waits for input. Refused without a grant, delivered under one.
    let waiting = try await call(client, "workspace.pty.start", [
        "argv": .array([.string("sh"), .string("-c"), .string("printf 'ready\\n'; read x; echo \"got:$x\"; sleep 20")]), "rows": .number(24), "cols": .number(80)])
    let waitID = waiting["id"]?.stringValue ?? ""
    let clock = Clock()
    let typing = PhoneTerminalModel(source: source, pollInterval: .milliseconds(200), now: { clock.now() })
    await typing.pump()
    typing.select(waitID)
    for _ in 0..<50 where !typing.output.plainText.contains("ready") { await typing.pump(); try await Task.sleep(nanoseconds: 100_000_000) }
    check(typing.output.plainText.contains("ready"), "daemon PTY: second terminal output is read")
    do { try await typing.sendLine("secret"); check(false, "must throw") } catch {
        check((error as? TerminalInputError) == .noGrant, "daemon PTY: typing without a grant is refused")
    }
    try await Task.sleep(nanoseconds: 700_000_000)
    await typing.pump()
    check(!typing.output.plainText.contains("got:"), "daemon PTY: the PTY received zero bytes from the refused typing")
    typing.grantInput(for: .seconds(60))
    try await typing.sendLine("hello")
    for _ in 0..<50 where !typing.output.plainText.contains("got:hello") { await typing.pump(); try await Task.sleep(nanoseconds: 100_000_000) }
    check(typing.output.plainText.contains("got:hello"), "daemon PTY: typing under a grant reaches the PTY: \(typing.output.plainText.debugDescription)")
    clock.advance(61)
    do { try await typing.sendLine("late"); check(false, "must throw") } catch {
        check((error as? TerminalInputError) == .grantExpired, "daemon PTY: typing after the grant expired is refused")
    }
    await client.disconnect()
}

@main
struct Probe {
    static func main() async throws {
        outputBufferSection()
        try await modelSection()
        if let binary = ProcessInfo.processInfo.environment["KNOBLERD_BIN"] {
            try await daemonSection(binary: binary)
        } else {
            print("skip real-daemon section (KNOBLERD_BIN not set)")
        }
        print("\(passes) passed, \(failures) failed")
        exit(failures == 0 ? 0 : 1)
    }
}
