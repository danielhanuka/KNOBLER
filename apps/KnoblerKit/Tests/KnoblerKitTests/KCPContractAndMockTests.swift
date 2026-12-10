import Foundation
import Testing
@testable import KnoblerKit

#if os(macOS)
private final class KCPMockServerHarness {
    struct Endpoints: Decodable {
        let unix: String
        let websocket: String
        let token_file: String
    }

    let process: Process
    let runtimeDir: URL
    let endpoints: Endpoints

    init(repoRoot: URL, scenarioRelativePath: String? = nil) throws {
        // Prefer TMPDIR (respecting sandboxed temp roots); fall back to /private/tmp if unset or too long for AF_UNIX sun_path (104 bytes).
        let shortId = String(UUID().uuidString.prefix(8))
        let envTmp = ProcessInfo.processInfo.environment["TMPDIR"].flatMap { $0.isEmpty ? nil : $0 }
        let candidateBase: URL
        if let envTmp, (envTmp.utf8.count + 24) < 100 {
            candidateBase = URL(fileURLWithPath: envTmp, isDirectory: true)
        } else {
            candidateBase = URL(fileURLWithPath: "/private/tmp", isDirectory: true)
        }
        let dir = candidateBase.appendingPathComponent("kcp-\(shortId)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        self.runtimeDir = dir

        let serverScript = repoRoot.appendingPathComponent("tools/kcp-mock/server.py").path
        var arguments = ["-B", serverScript, "--directory", dir.path]
        if let scenarioRelativePath {
            arguments += ["--scenario", repoRoot.appendingPathComponent(scenarioRelativePath).path]
        }

        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        proc.arguments = arguments

        let stdoutPipe = Pipe()
        let stderrPipe = Pipe()
        proc.standardOutput = stdoutPipe
        proc.standardError = stderrPipe
        try proc.run()
        self.process = proc

        // Read the first newline-terminated JSON line with endpoints.
        let handle = stdoutPipe.fileHandleForReading
        var lineData = Data()
        while true {
            let chunk = handle.readData(ofLength: 1)
            if chunk.isEmpty { break }
            if chunk[0] == 0x0A { break }
            lineData.append(chunk)
        }
        guard !lineData.isEmpty else {
            let errText = String(data: stderrPipe.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
            proc.terminate()
            throw KCPTransportError.connectionFailed("kcp-mock exited before printing endpoints: \(errText)")
        }
        self.endpoints = try JSONDecoder().decode(Endpoints.self, from: lineData)
    }

    func stop() {
        if process.isRunning {
            process.terminate()
            process.waitUntilExit()
        }
        try? FileManager.default.removeItem(at: runtimeDir)
    }

    deinit {
        stop()
    }
}

private func kitRepoRoot(from filePath: String = #filePath) -> URL {
    URL(fileURLWithPath: filePath)
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
}

@Suite("KCP Client, Transports and Persistence against kcp-mock")
struct KCPContractAndMockTests {
    @Test("Unix socket owner scenario drives keyboard workflow and persists conversation across relaunch")
    @MainActor
    func unixSocketOwnerScenarioAndRelaunch() async throws {
        let root = kitRepoRoot()
        let mock = try KCPMockServerHarness(repoRoot: root)
        defer { mock.stop() }

        let stateURL = mock.runtimeDir.appendingPathComponent("session-state.json")
        let persistence = JSONFileSessionPersistence(fileURL: stateURL)

        let controller = ManagerController(persistence: persistence)
        try await controller.connect(endpoint: .unixSocket(path: mock.endpoints.unix), projectId: "demo")

        // Drive every step of the owner scenario through KeyboardCommand (keyboard-only path).
        try await controller.perform(.openProjectPicker)
        #expect(controller.isProjectPickerPresented)
        try await controller.perform(.openProject("demo"))
        #expect(!controller.isProjectPickerPresented)
        #expect(controller.state.activeProject?.name == "Demo")
        #expect(controller.state.currentRev == 1)

        try await controller.perform(.createConversation)
        #expect(controller.state.activeConversation?.locale == "he")
        #expect(controller.state.currentRev == 2)

        try await controller.perform(.focusComposer)
        let ownerPrompt = "הוסף בדיקה עבור tests/demo.txt"
        controller.draftMessage = ownerPrompt
        try await controller.perform(.sendDraftMessage)
        #expect(controller.draftMessage.isEmpty)
        #expect(controller.state.currentRev == 3)
        let messages = try #require(controller.state.activeConversation?.messages)
        #expect(messages.count == 2)
        #expect(messages[0].role == .owner)
        #expect(messages[0].text == ownerPrompt)
        #expect(messages[1].role == .manager)
        #expect(messages[1].text == "הפרויקט כולל קובץ בדיקה אחד. השינוי המוצע מוסיף לו בדיקה.")

        try await controller.perform(.proposePlan)
        #expect(controller.state.latestProposal?.state == .proposed)
        #expect(controller.state.latestProposal?.paths == ["tests/demo.txt"])
        #expect(controller.state.latestProposal?.specialists == ["worker-a", "worker-b"])
        #expect(controller.state.latestProposal?.budgetUSD == 0)

        try await controller.perform(.approvePlan)
        #expect(controller.state.latestProposal?.state == .approved)
        #expect(controller.state.latestProposal?.approvedRev == 4)

        try await controller.perform(.startRun)
        #expect(controller.state.currentRev == 9)
        #expect(controller.state.activeRun?.steps.count == 2)
        #expect(controller.state.latestDiff?.unifiedDiff == "+expect demo")
        #expect(controller.state.latestDiff?.check?.command == "demo-check")
        #expect(controller.state.latestDiff?.check?.exitCode == 0)

        try await controller.perform(.openDiff)
        #expect(controller.selectedModuleID == "diff")
        #expect(controller.currentDiffSurfaceBlocks.first?.surface == .diff)

        try await controller.perform(.openHistory)
        #expect(controller.selectedModuleID == "history")
        #expect(controller.state.history.count == 9)

        try await controller.perform(.emergencyStop)
        #expect(controller.state.currentRev == 10)
        #expect(controller.state.lastSeq == 10)
        #expect(controller.state.activeRun?.state == .stopped)
        #expect(controller.state.activeRun?.workPreserved == true)

        await controller.disconnect()

        // Relaunch: new controller instance reading only from disk must restore full conversation & history.
        let relaunched = ManagerController(persistence: JSONFileSessionPersistence(fileURL: stateURL))
        #expect(relaunched.state.activeProject?.id == "demo")
        #expect(relaunched.state.activeConversation?.messages.count == 2)
        #expect(relaunched.state.activeConversation?.messages[0].text == ownerPrompt)
        #expect(relaunched.state.activeConversation?.messages[1].text == "הפרויקט כולל קובץ בדיקה אחד. השינוי המוצע מוסיף לו בדיקה.")
        #expect(relaunched.state.latestDiff?.unifiedDiff == "+expect demo")
        #expect(relaunched.state.lastSeq == 10)
        #expect(relaunched.state.currentRev == 10)
        #expect(relaunched.state.activeRun?.workPreserved == true)

        // Reconnect after relaunch using persisted cursor (from_seq == 10) succeeds without duplicating events.
        try await relaunched.connect(endpoint: .unixSocket(path: mock.endpoints.unix), projectId: "demo")
        #expect(relaunched.isConnected)
        #expect(relaunched.state.history.count == 10)
        await relaunched.disconnect()
    }

    @Test("Authenticated WebSocket transport receives replayed events and maps stale_revision to Hebrew")
    @MainActor
    func webSocketHandoffAndHebrewError() async throws {
        let root = kitRepoRoot()
        let mock = try KCPMockServerHarness(repoRoot: root)
        defer { mock.stop() }

        let wsURL = try #require(URL(string: mock.endpoints.websocket))
        let tokenURL = URL(fileURLWithPath: mock.endpoints.token_file)

        // Connect over WebSocket and open project -> rev 1
        let wsClient = try KCPClient(endpoint: .webSocketWithTokenFile(url: wsURL, tokenFile: tokenURL))
        try await wsClient.connect()
        defer { Task { await wsClient.disconnect() } }

        _ = try await wsClient.subscribe(projectId: "demo", expectedRev: 0, fromSeq: 0)
        let openResp = try await wsClient.openProject(projectId: "demo", expectedRev: 0, opId: "ws-open-1")
        #expect(openResp.result["rev"]?.uint64Value == 1)

        // Idempotent retry with same op_id returns original result
        let retryResp = try await wsClient.openProject(projectId: "demo", expectedRev: 0, opId: "ws-open-1")
        #expect(retryResp.result["rev"]?.uint64Value == 1)

        // Stale revision with a new op_id yields typed stale_revision error with Hebrew text
        do {
            _ = try await wsClient.createConversation(projectId: "demo", expectedRev: 0, opId: "ws-stale-2")
            Issue.record("Expected stale_revision error")
        } catch let KCPClientError.rpcError(errResp) {
            #expect(errResp.error.data.kind == .staleRevision)
            #expect(errResp.error.data.current_rev == 1)
            let localized = LocalizedKCPError(from: errResp)
            #expect(localized.copy == HebrewCatalog.errorCopy(for: .staleRevision))
        }
    }

    @Test("KnoblerKit KCP wire types round-trip all protocol entries in fixtures/contracts/golden.json")
    func goldenContractRoundTrip() throws {
        struct GoldenEntry: Decodable {
            let type: String
            let value: JSONValue
        }
        let url = kitRepoRoot().appendingPathComponent("fixtures/contracts/golden.json")
        let entries = try JSONDecoder().decode([GoldenEntry].self, from: Data(contentsOf: url))
        let encoder = JSONEncoder()
        let decoder = JSONDecoder()

        var checked = 0
        for entry in entries {
            let raw = try encoder.encode(entry.value)
            switch entry.type {
            case "Command":
                let decoded = try decoder.decode(Command.self, from: raw)
                let reencoded = try decoder.decode(Command.self, from: try encoder.encode(decoded))
                #expect(decoded == reencoded)
                checked += 1
            case "SuccessResponse":
                let decoded = try decoder.decode(SuccessResponse.self, from: raw)
                let reencoded = try decoder.decode(SuccessResponse.self, from: try encoder.encode(decoded))
                #expect(decoded == reencoded)
                checked += 1
            case "ErrorResponse":
                let decoded = try decoder.decode(ErrorResponse.self, from: raw)
                let reencoded = try decoder.decode(ErrorResponse.self, from: try encoder.encode(decoded))
                #expect(decoded == reencoded)
                checked += 1
            case "Event":
                let decoded = try decoder.decode(Event.self, from: raw)
                let reencoded = try decoder.decode(Event.self, from: try encoder.encode(decoded))
                #expect(decoded == reencoded)
                checked += 1
            default:
                break
            }
        }
        #expect(checked == 9)
    }

    @Test("Expired subscription cursor against run-replay.json produces snapshot_required with Hebrew copy")
    func snapshotRequiredReplayScenario() async throws {
        let root = kitRepoRoot()
        let mock = try KCPMockServerHarness(repoRoot: root, scenarioRelativePath: "fixtures/contracts/run-replay.json")
        defer { mock.stop() }

        let client = try KCPClient(endpoint: .unixSocket(path: mock.endpoints.unix))
        try await client.connect()
        defer { Task { await client.disconnect() } }

        let startResp = try await client.startRun(projectId: "demo", expectedRev: 0, opId: "replay-start")
        #expect(startResp.result["rev"]?.uint64Value == 1)

        let stopResp = try await client.stopRun(projectId: "demo", expectedRev: 1, opId: "replay-stop")
        #expect(stopResp.result["rev"]?.uint64Value == 2)

        do {
            _ = try await client.subscribe(projectId: "demo", expectedRev: 2, fromSeq: 0, opId: "replay-expired")
            Issue.record("Expected snapshot_required error for expired cursor")
        } catch let KCPClientError.rpcError(errResp) {
            #expect(errResp.error.data.kind == .snapshotRequired)
            let localized = LocalizedKCPError(from: errResp)
            #expect(localized.copy == HebrewCatalog.errorCopy(for: .snapshotRequired))
        }
    }
}
#endif
