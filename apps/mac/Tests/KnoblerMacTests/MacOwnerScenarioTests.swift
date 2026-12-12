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

        // 2. Hebrew chat conversation (⌘⇧N, type Hebrew + path, ⌘↩)
        try await runtime.performNewConversationCommand()
        #expect(runtime.controller.composerFocusNonce == 1)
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

        try await runtime.performRunCommand()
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

private func workflowHostCanConfine() -> Bool {
    let sandbox = Process()
    sandbox.executableURL = URL(fileURLWithPath: "/usr/bin/sandbox-exec")
    sandbox.arguments = ["-p", "(version 1)(allow default)", "/usr/bin/true"]
    sandbox.standardError = FileHandle.nullDevice
    do {
        try sandbox.run()
        sandbox.waitUntilExit()
        return sandbox.terminationStatus == 0
    } catch {
        return false
    }
}

@MainActor
struct MacRealDaemonWorkflowTests {
    @Test("Relaunched Mac commands resume a stopped run and create a conversation on the real daemon")
    func stopAndResumeActivity() async throws {
        let daemon = try MacTestDaemon()
        let configuration = KnoblerMacAppConfiguration(
            endpoint: .unixSocket(path: daemon.socket),
            stateFileURL: daemon.root.appendingPathComponent("state.json")
        )
        let initial = KnoblerMacRuntime(configuration: configuration)
        let controller = initial.controller
        #expect(initial.newConversationUnavailableReason == HebrewCatalog.UI.disconnected)
        await initial.connectIfConfigured()
        #expect(initial.newConversationUnavailableReason == HebrewCatalog.UI.noProjectSelected)
        let root = URL(fileURLWithPath: daemon.project, isDirectory: true)
        try initializeRepository(at: root, commands: [["init", "-q", "-b", "main"],
                                                       ["-c", "user.name=t", "-c", "user.email=t@example.invalid",
                                                        "commit", "-q", "--allow-empty", "-m", "seed"]])
        try await controller.createOrOpenProject(at: root)
        try await controller.startRun()
        try await controller.emergencyStop()
        #expect(controller.state.stoppedRun?.id == "run-1")
        #expect(ActivityProjection(journal: controller.state.history).runs.first?.state == "stopped")
        await controller.disconnect()

        let relaunched = KnoblerMacRuntime(configuration: configuration)
        let restored = relaunched.controller
        await relaunched.connectIfConfigured()
        #expect(relaunched.runCommandTitle == HebrewCatalog.UI.resume)
        #expect(relaunched.runCommandUnavailableReason == nil)
        #expect(relaunched.approvePlanUnavailableReason == HebrewCatalog.UI.runMustResume)
        #expect(relaunched.newConversationUnavailableReason == HebrewCatalog.UI.runMustResume)
        try await relaunched.performRunCommand()
        #expect(restored.state.stoppedRun == nil)
        #expect(ActivityProjection(journal: restored.state.history).runs.first?.state == "running")
        #expect(restored.state.history.contains { $0.kind == "run.resumed" })
        #expect(relaunched.runCommandTitle == HebrewCatalog.UI.startRun)
        #expect(relaunched.runCommandUnavailableReason == HebrewCatalog.UI.runNeedsApproval)

        restored.selectedModuleID = "history"
        #expect(relaunched.newConversationUnavailableReason == nil)
        try await relaunched.performNewConversationCommand()
        for _ in 0..<40 where restored.state.activeConversation == nil {
            try await Task.sleep(for: .milliseconds(50))
        }
        #expect(restored.state.activeConversation?.id == "conversation:plan-1")
        #expect(restored.state.history.contains { $0.kind == "conversation.created" })
        #expect(restored.selectedModuleID == "chat")
        #expect(restored.composerFocusNonce == 1)
        #expect(relaunched.newConversationUnavailableReason == HebrewCatalog.UI.conversationAlreadyOpen)
        await restored.disconnect()
    }

    @Test("Local model requests an Ask, resumes after STOP, then renders a landed result",
          .enabled(if: ProcessInfo.processInfo.environment["KNOBLER_LIVE_MODEL"] != nil && workflowHostCanConfine(),
                   "requires KNOBLER_LIVE_MODEL and host confinement"))
    func localModelAskStopResumeAndResult() async throws {
        let model = try #require(ProcessInfo.processInfo.environment["KNOBLER_LIVE_MODEL"])
        let daemon = try MacTestDaemon()
        let repo = URL(fileURLWithPath: daemon.project, isDirectory: true)
        try FileManager.default.createDirectory(at: repo.appendingPathComponent("src"), withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: repo.appendingPathComponent("test"), withIntermediateDirectories: true)
        try """
        function greeting() { return "Hello"; }
        module.exports = { greeting };

        """.write(to: repo.appendingPathComponent("src/greet.js"), atomically: false, encoding: .utf8)
        try """
        const test = require("node:test");
        const assert = require("node:assert");
        const { greeting } = require("../src/greet");
        test("greeting", () => assert.strictEqual(greeting(), "Hello"));

        """.write(to: repo.appendingPathComponent("test/greet.test.js"), atomically: false, encoding: .utf8)
        try #"{"name":"demo","scripts":{"test":"node --test"}}"#
            .write(to: repo.appendingPathComponent("package.json"), atomically: false, encoding: .utf8)
        try "# ברכה\n".write(to: repo.appendingPathComponent("README.md"), atomically: false, encoding: .utf8)
        try initializeRepository(at: repo, commands: [
            ["init", "-q", "-b", "main"], ["add", "-A"],
            ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "-m", "seed"],
        ])

        let runtime = KnoblerMacRuntime(configuration: KnoblerMacAppConfiguration(
            endpoint: .unixSocket(path: daemon.socket), stateFileURL: daemon.root.appendingPathComponent("mac-session.json")
        ), surfaceBridge: RecordingSurfaceHostBridge())
        await runtime.connectIfConfigured()
        let controller = runtime.controller
        try await controller.createOrOpenProject(at: repo)
        let selected = "ollama:\(model)"
        #expect(controller.availableSessionModels.contains(selected))
        try await controller.chooseSessionModel(selected)
        controller.draftMessage = """
        Change the greeting returned by src/greet.js from "Hello" to "Shalom" and add a test in test/ that asserts the new text.
        הוסף גם שורה ב־README שמסבירה את הברכה
        """
        try await controller.sendDraftMessage()
        try await controller.emergencyStop()
        #expect(controller.state.stoppedRun != nil)
        #expect(ActivityProjection(journal: controller.state.history).runs.first { $0.id == "run-1" }?.state == "stopped")
        try await controller.resume()
        #expect(controller.state.stoppedRun == nil)
        try await controller.approvePlan()
        try await waitForEvents(controller) { !$0.pendingAsks.isEmpty }
        let ask = try #require(controller.state.pendingAsks.first)
        #expect(!ask.summary.isEmpty)
        #expect(ActivityProjection(journal: controller.state.history).pendingApprovals.first?.id == ask.id)

        try await controller.emergencyStop()
        #expect(controller.state.stoppedRun != nil)
        #expect(controller.state.pendingAsks.contains { $0.id == ask.id })
        try await controller.resume()
        #expect(controller.state.stoppedRun == nil)
        for _ in 0..<8 {
            guard let pending = controller.state.pendingAsks.first else { break }
            try await controller.answerAsk(id: pending.id, approve: true)
            try await waitForEvents(controller) {
                !$0.pendingAsks.contains { $0.id == pending.id }
                    && (!$0.pendingAsks.isEmpty || $0.planRun?.state == .done)
            }
        }

        #expect(controller.state.pendingAsks.isEmpty)
        #expect(controller.state.planRun?.state == .done)
        let plan = try #require(controller.state.latestProposal)
        let activityRun = ActivityProjection(journal: controller.state.history).runs.first { $0.id == plan.id }
        #expect(activityRun?.state == "done")
        let diff = try #require(controller.state.latestDiff)
        #expect(diff.branch == "knobler/integration")
        #expect(!diff.unifiedDiff.isEmpty)
        #expect(controller.currentDiffSurfaceBlocks.first?.logical == diff.unifiedDiff)
        let commit = try #require(controller.state.planRun?.progress.last?.commit)
        #expect(controller.currentChatSurfaceBlocks.contains {
            $0.logical.contains(commit) && $0.logical.contains("knobler/integration")
        })
        await controller.disconnect()
    }

    private func initializeRepository(at repo: URL, commands: [[String]]) throws {
        for args in commands {
            let git = Process()
            git.executableURL = URL(fileURLWithPath: "/usr/bin/git")
            git.arguments = args
            git.currentDirectoryURL = repo
            try git.run()
            git.waitUntilExit()
            #expect(git.terminationStatus == 0)
        }
    }

    private func waitForEvents(
        _ controller: ManagerController, until condition: (KnoblerSessionState) -> Bool
    ) async throws {
        for _ in 0..<200 {
            if condition(controller.state) { return }
            try await Task.sleep(nanoseconds: 25_000_000)
        }
        Issue.record("timed out waiting for workflow events")
    }
}
