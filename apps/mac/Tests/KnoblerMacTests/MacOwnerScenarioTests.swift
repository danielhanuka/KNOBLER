import Foundation
import Testing
import KnoblerKit
@testable import KnoblerMac

private func macRepoRoot(from filePath: String = #filePath) -> URL {
    // apps/mac/Tests/KnoblerMacTests/MacOwnerScenarioTests.swift -> repo root (5 levels up)
    URL(fileURLWithPath: filePath)
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
}

private final class MacKCPMockHarness {
    struct Endpoints: Decodable {
        let unix: String
        let websocket: String
        let token_file: String
    }

    let process: Process
    let runtimeDir: URL
    let endpoints: Endpoints

    init(repoRoot: URL) throws {
        let shortId = String(UUID().uuidString.prefix(8))
        let envTmp = ProcessInfo.processInfo.environment["TMPDIR"].flatMap { $0.isEmpty ? nil : $0 }
        let candidateBase: URL
        if let envTmp, (envTmp.utf8.count + 24) < 100 {
            candidateBase = URL(fileURLWithPath: envTmp, isDirectory: true)
        } else {
            candidateBase = URL(fileURLWithPath: "/private/tmp", isDirectory: true)
        }
        let dir = candidateBase.appendingPathComponent("mac-\(shortId)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        self.runtimeDir = dir

        let serverScript = repoRoot.appendingPathComponent("tools/kcp-mock/server.py").path
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        proc.arguments = ["-B", serverScript, "--directory", dir.path]

        let stdoutPipe = Pipe()
        let stderrPipe = Pipe()
        proc.standardOutput = stdoutPipe
        proc.standardError = stderrPipe
        try proc.run()
        self.process = proc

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
            throw KCPTransportError.connectionFailed("kcp-mock failed to start: \(errText)")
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

@Suite("Mac App Owner Scenario against kcp-mock (MAC-01)")
struct MacOwnerScenarioTests {
    @Test("CLI arguments configure Unix socket, state file, and Surface Kit directory")
    func launchConfigurationParsing() {
        let config = KnoblerMacAppConfiguration.fromProcess(
            arguments: [
                "Knobler",
                "--kcp-unix", "/private/tmp/demo/kcp.sock",
                "--state-file", "/private/tmp/demo/state.json",
                "--surface-dir", "/private/tmp/demo/surface",
                "--project", "demo",
            ],
            environment: [:]
        )
        #expect(config.endpoint == .unixSocket(path: "/private/tmp/demo/kcp.sock"))
        #expect(config.stateFileURL.path == "/private/tmp/demo/state.json")
        #expect(config.surfaceDirectoryURL?.path == "/private/tmp/demo/surface")
        #expect(config.defaultProjectId == "demo")
    }

    @Test("Keyboard-only owner scenario runs end-to-end against kcp-mock and persists across relaunch")
    @MainActor
    func macKeyboardOwnerScenarioAndRelaunch() async throws {
        let root = macRepoRoot()
        let mock = try MacKCPMockHarness(repoRoot: root)
        defer { mock.stop() }

        let stateURL = mock.runtimeDir.appendingPathComponent("mac-session.json")
        let surfaceBridge = RecordingSurfaceHostBridge()
        let config = KnoblerMacAppConfiguration(
            endpoint: .unixSocket(path: mock.endpoints.unix),
            stateFileURL: stateURL,
            defaultProjectId: "demo"
        )

        let runtime = KnoblerMacRuntime(configuration: config, surfaceBridge: surfaceBridge)
        await runtime.connectIfConfigured()
        #expect(runtime.controller.isConnected)

        // 1. Project picker (⌘K) -> open demo project
        try await runtime.controller.perform(.openProjectPicker)
        #expect(runtime.controller.isProjectPickerPresented)
        try await runtime.controller.perform(.openProject("demo"))
        #expect(runtime.controller.state.activeProject?.name == "Demo")

        // 2. Hebrew chat conversation (⌘N, ⌘L, type Hebrew + path, ⌘↩)
        try await runtime.controller.perform(.createConversation)
        try await runtime.controller.perform(.focusComposer)
        let prompt = "אנא בדוק את הקובץ tests/demo.txt והצע תוכנית."
        runtime.controller.draftMessage = prompt
        try await runtime.controller.perform(.sendDraftMessage)

        let chatBlocks = runtime.controller.currentChatSurfaceBlocks
        surfaceBridge.configure(runtime.surfaceConfiguration)
        surfaceBridge.render(blocks: chatBlocks)
        #expect(surfaceBridge.lastConfiguration?.locale == "he")
        #expect(chatBlocks.count == 2)
        #expect(chatBlocks[0].logical.contains(prompt))
        #expect(!chatBlocks[0].isolates.isEmpty)
        #expect(HebrewBidi.validateIsolationRanges(chatBlocks[0].isolates, in: chatBlocks[0].logical))
        #expect(!HebrewBidi.containsBidiControlCharacters(chatBlocks[0].logical))
        #expect(chatBlocks[1].logical.contains("הפרויקט כולל קובץ בדיקה אחד"))

        // 3. Proposal (⌘P) -> Native Approval (⌘⇧A) -> Start Run (⌘⇧R)
        try await runtime.controller.perform(.proposePlan)
        #expect(runtime.controller.state.latestProposal?.state == .proposed)
        #expect(runtime.controller.state.latestProposal?.paths == ["tests/demo.txt"])

        try await runtime.controller.perform(.approvePlan)
        #expect(runtime.controller.state.latestProposal?.state == .approved)

        try await runtime.controller.perform(.startRun)
        #expect(runtime.controller.state.currentRev == 9)

        // 4. Switch to Diff module via keyboard shortcut (⌘2)
        try await runtime.handleModuleShortcutDigit("2")
        #expect(runtime.controller.selectedModuleID == "diff")
        let diffBlocks = runtime.controller.currentDiffSurfaceBlocks
        surfaceBridge.render(blocks: diffBlocks)
        #expect(diffBlocks.count == 1)
        #expect(diffBlocks[0].surface == .diff)
        #expect(diffBlocks[0].logical == "+expect demo")
        #expect(runtime.controller.state.latestDiff?.check?.command == "demo-check")
        #expect(runtime.controller.state.latestDiff?.check?.exitCode == 0)

        // 5. Switch to History module via keyboard shortcut (⌘3) & test Hebrew search
        try await runtime.handleModuleShortcutDigit("3")
        #expect(runtime.controller.selectedModuleID == "history")
        runtime.controller.historySearchQuery = "בדיקה"
        #expect(runtime.controller.filteredHistory.contains { $0.kind == "conversation.answered" })
        runtime.controller.historySearchQuery = ""

        // 6. Emergency STOP (⌘.)
        try await runtime.controller.perform(.emergencyStop)
        #expect(runtime.controller.state.activeRun?.state == .stopped)
        #expect(runtime.controller.state.activeRun?.workPreserved == true)
        #expect(runtime.controller.state.lastSeq == 10)
        #expect(runtime.controller.state.currentRev == 10)

        await runtime.controller.disconnect()

        // 7. Relaunch Mac runtime from disk only: conversation, proposal, diff, and history persist.
        let relaunched = KnoblerMacRuntime(configuration: config)
        #expect(relaunched.controller.state.activeProject?.id == "demo")
        #expect(relaunched.controller.state.activeConversation?.messages.count == 2)
        #expect(relaunched.controller.state.activeConversation?.messages[0].text == prompt)
        #expect(relaunched.controller.state.activeConversation?.messages[1].text == "הפרויקט כולל קובץ בדיקה אחד. השינוי המוצע מוסיף לו בדיקה.")
        #expect(relaunched.controller.state.latestDiff?.unifiedDiff == "+expect demo")
        #expect(relaunched.controller.state.history.count == 10)

        // Reconnect after relaunch resumes cleanly from seq 10.
        await relaunched.connectIfConfigured()
        #expect(relaunched.controller.isConnected)
        #expect(relaunched.controller.state.history.count == 10)
        await relaunched.controller.disconnect()
    }

    @Test("SurfaceBundleLocator resolves offline index.html from explicit bundle directory")
    func surfaceBundleLocatorOfflineResolution() throws {
        let shortId = String(UUID().uuidString.prefix(8))
        let base = URL(fileURLWithPath: ProcessInfo.processInfo.environment["TMPDIR"] ?? "/private/tmp", isDirectory: true)
        let dir = base.appendingPathComponent("surface-bundle-\(shortId)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }

        let indexURL = dir.appendingPathComponent("index.html")
        try "<!doctype html><html lang=\"he\" dir=\"rtl\"></html>".write(to: indexURL, atomically: false, encoding: .utf8)

        let located = SurfaceBundleLocator.locateIndexHTML(explicitDirectory: dir)
        #expect(located?.standardizedFileURL == indexURL.standardizedFileURL)
    }
}
