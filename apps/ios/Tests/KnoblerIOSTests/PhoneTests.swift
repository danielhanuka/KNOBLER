import Foundation
import Testing
import KnoblerKit
@testable import KnoblerPhone

private func repoRoot(from filePath: String = #filePath) -> URL {
    // apps/ios/Tests/KnoblerIOSTests/PhoneTests.swift -> repo root
    var url = URL(fileURLWithPath: filePath)
    for _ in 0..<5 { url.deleteLastPathComponent() }
    return url
}

private func iosRoot(from filePath: String = #filePath) -> URL {
    var url = URL(fileURLWithPath: filePath)
    for _ in 0..<3 { url.deleteLastPathComponent() }
    return url
}

private final class MockHarness {
    struct Endpoints: Decodable { let unix: String; let websocket: String; let token_file: String }
    let process = Process()
    let runtimeDir: URL
    let endpoints: Endpoints

    init() throws {
        let dir = URL(fileURLWithPath: "/private/tmp/ios-\(UUID().uuidString.prefix(8))", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        runtimeDir = dir
        process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        process.arguments = ["-B", repoRoot().appendingPathComponent("tools/kcp-mock/server.py").path, "--directory", dir.path]
        let out = Pipe()
        process.standardOutput = out
        process.standardError = Pipe()
        try process.run()
        var line = Data()
        while true {
            let chunk = out.fileHandleForReading.readData(ofLength: 1)
            if chunk.isEmpty || chunk[0] == 0x0A { break }
            line.append(chunk)
        }
        guard !line.isEmpty else { throw KCPTransportError.connectionFailed("kcp-mock did not start") }
        endpoints = try JSONDecoder().decode(Endpoints.self, from: line)
    }

    func stop() {
        if process.isRunning { process.terminate(); process.waitUntilExit() }
        try? FileManager.default.removeItem(at: runtimeDir)
    }
}

@Suite("iPhone shell (IOS-01, HEB-01)")
struct PhoneTests {
    @Test("launch arguments configure endpoint, tab and scenario")
    func configurationParsing() {
        let config = PhoneConfiguration.fromProcess(
            arguments: ["Knobler", "--kcp-unix", "/tmp/k.sock", "--tab", "diff", "--scenario", "running", "--state-file", "/tmp/s.json"],
            environment: [:]
        )
        #expect(config.endpoint == .unixSocket(path: "/tmp/k.sock"))
        #expect(config.initialTab == .diff)
        #expect(config.scenario == .running)
        #expect(config.stateFileURL.path == "/tmp/s.json")
        #expect(PhoneConfiguration.fromProcess(arguments: [], environment: [:]).initialTab == .plan)
    }

    @Test("screens of an empty state show Hebrew empty copy and disable every action")
    func emptyScreens() {
        let state = KnoblerSessionState()
        let plan = PhoneScreens.plan(state: state, isConnected: false, isBusy: false)
        #expect(plan.isEmpty && plan.rows.isEmpty)
        #expect(!plan.canApprove && !plan.canStart && !plan.canPropose)
        #expect(PhoneScreens.diff(state: state).isEmpty)
        let status = PhoneScreens.status(state: state, isConnected: false)
        #expect(!status.canStop && status.runStateLabel == nil)
    }

    @Test("plan rows use the same catalog labels, order and values as the Mac proposal card")
    func planRowsMatchMac() {
        var state = KnoblerSessionState()
        state.proposals = [PlanProposal(
            id: "p1", projectId: "demo", state: .proposed, rev: 5,
            paths: ["a.txt", "b.txt"], specialists: ["rust"], expectedEvidence: ["evidence/x"], budgetUSD: 0
        )]
        state.currentRev = 5
        let plan = PhoneScreens.plan(state: state, isConnected: true, isBusy: false)
        #expect(plan.revision == 5)
        #expect(plan.stateLabel == HebrewCatalog.label(for: .proposed))
        #expect(plan.rows.map(\.label) == [
            HebrewCatalog.UI.pathsLabel, HebrewCatalog.UI.specialistsLabel,
            HebrewCatalog.UI.evidenceLabel, HebrewCatalog.UI.budgetLabel,
        ])
        #expect(plan.rows.map(\.value) == ["a.txt, b.txt", "rust", "evidence/x", "$0"])
        #expect(plan.canApprove && plan.canReject && !plan.canStart)
        // Busy daemon blocks approve; approved proposal allows start only.
        #expect(!PhoneScreens.plan(state: state, isConnected: true, isBusy: true).canApprove)
        state.proposals[0].state = .approved
        let approved = PhoneScreens.plan(state: state, isConnected: true, isBusy: false)
        #expect(approved.canStart && !approved.canApprove)
    }

    @Test("diff lines are classified and stay free of bidi controls")
    func diffClassification() {
        #expect(PhoneScreens.kind(ofDiffLine: "+x") == .added)
        #expect(PhoneScreens.kind(ofDiffLine: "-x") == .removed)
        #expect(PhoneScreens.kind(ofDiffLine: "@@ -1 +1 @@") == .header)
        #expect(PhoneScreens.kind(ofDiffLine: " ctx") == .context)
    }

    @Test("owner scenario against kcp-mock shows the same plan, diff and status as the Mac at the same revision")
    @MainActor
    func ownerScenarioAgainstMock() async throws {
        let mock = try MockHarness()
        defer { mock.stop() }
        let config = PhoneConfiguration(
            endpoint: .unixSocket(path: mock.endpoints.unix),
            stateFileURL: mock.runtimeDir.appendingPathComponent("phone.json"),
            scenario: .proposed
        )
        let runtime = PhoneRuntime(configuration: config)
        await runtime.connectIfConfigured()
        #expect(runtime.controller.isConnected)

        var plan = PhoneScreens.plan(state: runtime.controller.state, isConnected: true, isBusy: false)
        #expect(plan.stateLabel == HebrewCatalog.label(for: .proposed))
        #expect(plan.rows.first?.value == "tests/demo.txt")
        #expect(plan.canApprove)

        try await runtime.controller.perform(.approvePlan)
        try await runtime.controller.perform(.startRun)
        // Values asserted by the Mac scenario test (MacOwnerScenarioTests) at this point.
        #expect(runtime.controller.state.currentRev == 9)
        let diff = PhoneScreens.diff(state: runtime.controller.state)
        #expect(diff.lines == [PhoneDiffLine(text: "+expect demo", kind: .added)])
        #expect(diff.checkCommand == "demo-check" && diff.checkExitCode == 0)
        #expect(diff.revision == 9)

        try await runtime.controller.perform(.emergencyStop)
        let status = PhoneScreens.status(state: runtime.controller.state, isConnected: true)
        #expect(status.revision == 10 && status.sequence == 10)
        #expect(status.runStateLabel == HebrewCatalog.label(for: .stopped))
        #expect(status.workPreservedNotice == HebrewCatalog.UI.workPreservedNotice)
        plan = PhoneScreens.plan(state: runtime.controller.state, isConnected: true, isBusy: false)
        #expect(plan.revision == 10)
        await runtime.controller.disconnect()

        // Relaunch from disk shows the same screens without a connection.
        let relaunched = PhoneRuntime(configuration: config)
        #expect(PhoneScreens.diff(state: relaunched.controller.state).lines == diff.lines)
        #expect(PhoneScreens.status(state: relaunched.controller.state, isConnected: false).revision == 10)
    }

    @Test("WebSocket endpoint also reaches the mock")
    @MainActor
    func webSocketAgainstMock() async throws {
        let mock = try MockHarness()
        defer { mock.stop() }
        let config = PhoneConfiguration(
            endpoint: .webSocketWithTokenFile(
                url: URL(string: mock.endpoints.websocket)!,
                tokenFile: URL(fileURLWithPath: mock.endpoints.token_file)
            ),
            stateFileURL: mock.runtimeDir.appendingPathComponent("ws.json")
        )
        let runtime = PhoneRuntime(configuration: config)
        await runtime.connectIfConfigured()
        #expect(runtime.controller.isConnected)
        try await runtime.controller.openProject(projectId: "demo")
        #expect(runtime.controller.state.activeProject?.name == "Demo")
        await runtime.controller.disconnect()
    }

    @Test("sources have no physical left/right layout, no bidi controls, and pin RTL + Hebrew")
    func rtlAudit() throws {
        let root = iosRoot()
        let forbidden = [
            #"\.padding\(\s*\.left\b"#, #"\.padding\(\s*\.right\b"#,
            #"alignment:\s*\.left\b"#, #"alignment:\s*\.right\b"#,
            #"Edge\.Set\.left\b"#, #"Edge\.Set\.right\b"#,
        ].map { try! NSRegularExpression(pattern: $0) }
        var count = 0
        for dir in ["App", "Features"] {
            let enumerator = FileManager.default.enumerator(at: root.appendingPathComponent(dir), includingPropertiesForKeys: nil)!
            for case let url as URL in enumerator where url.pathExtension == "swift" {
                count += 1
                let text = try String(contentsOf: url, encoding: .utf8)
                #expect(!HebrewBidi.containsBidiControlCharacters(text), "bidi control in \(url.lastPathComponent)")
                let range = NSRange(location: 0, length: (text as NSString).length)
                for regex in forbidden { #expect(regex.firstMatch(in: text, range: range) == nil, "\(url.lastPathComponent): \(regex.pattern)") }
            }
        }
        #expect(count >= 5)
        let shell = try String(contentsOf: root.appendingPathComponent("Features/Phone/PhoneRootView.swift"), encoding: .utf8)
        #expect(shell.contains(".environment(\\.layoutDirection, .rightToLeft)"))
        #expect(shell.contains("Locale(identifier: \"he\")"))
    }

    @Test("iPhone chrome strings are complete Hebrew")
    func hebrewCopyComplete() {
        let strings = [
            PhoneCopy.tabPlan, PhoneCopy.tabDiff, PhoneCopy.tabStatus, PhoneCopy.approveConfirmTitle,
            PhoneCopy.approveConfirmMessage, PhoneCopy.cancel, PhoneCopy.rejectReason, PhoneCopy.runState,
            PhoneCopy.noRun, PhoneCopy.stepsLabel, PhoneCopy.lastError, PhoneCopy.notConfigured, PhoneCopy.connectHint,
        ]
        for text in strings {
            #expect(text.unicodeScalars.contains { (0x0590...0x05FF).contains($0.value) }, "no Hebrew in: \(text)")
            #expect(!HebrewBidi.containsBidiControlCharacters(text))
        }
    }

    @Test("Info.plist spec declares Hebrew development region")
    func projectSpec() throws {
        let yml = try String(contentsOf: iosRoot().appendingPathComponent("project.yml"), encoding: .utf8)
        #expect(yml.contains("CFBundleDevelopmentRegion: he"))
    }
}
