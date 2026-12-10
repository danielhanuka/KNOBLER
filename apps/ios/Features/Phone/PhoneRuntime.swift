import Foundation
import SwiftUI
import KnoblerKit

/// Launch configuration from arguments or environment, mirroring the Mac shell so the same mock endpoints work.
public struct PhoneConfiguration: Equatable, Sendable {
    public var endpoint: KCPEndpoint?
    public var stateFileURL: URL
    public var defaultProjectId: ProjectId
    /// Initial tab: `plan`, `diff` or `status`.
    public var initialTab: PhoneTab
    /// Optional scripted owner scenario run against the mock for demonstrations and screenshots.
    public var scenario: PhoneScenarioStage?

    public init(
        endpoint: KCPEndpoint? = nil,
        stateFileURL: URL = JSONFileSessionPersistence.defaultURL(),
        defaultProjectId: ProjectId = "demo",
        initialTab: PhoneTab = .plan,
        scenario: PhoneScenarioStage? = nil
    ) {
        self.endpoint = endpoint
        self.stateFileURL = stateFileURL
        self.defaultProjectId = defaultProjectId
        self.initialTab = initialTab
        self.scenario = scenario
    }

    public static func fromProcess(
        arguments: [String] = ProcessInfo.processInfo.arguments,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> PhoneConfiguration {
        func value(_ flag: String, _ env: String) -> String? {
            if let index = arguments.firstIndex(of: flag), index + 1 < arguments.count { return arguments[index + 1] }
            return environment[env]
        }
        var endpoint: KCPEndpoint?
        if let unix = value("--kcp-unix", "KNOBLER_KCP_UNIX"), !unix.isEmpty {
            endpoint = .unixSocket(path: unix)
        } else if let ws = value("--kcp-ws", "KNOBLER_KCP_WS").flatMap(URL.init(string:)),
                  let tokenFile = value("--kcp-token-file", "KNOBLER_KCP_TOKEN_FILE"), !tokenFile.isEmpty {
            endpoint = .webSocketWithTokenFile(url: ws, tokenFile: URL(fileURLWithPath: tokenFile))
        }
        return PhoneConfiguration(
            endpoint: endpoint,
            stateFileURL: value("--state-file", "KNOBLER_STATE_FILE").map { URL(fileURLWithPath: $0) }
                ?? JSONFileSessionPersistence.defaultURL(),
            defaultProjectId: value("--project", "KNOBLER_PROJECT") ?? "demo",
            initialTab: value("--tab", "KNOBLER_TAB").flatMap(PhoneTab.init(rawValue:)) ?? .plan,
            scenario: value("--scenario", "KNOBLER_SCENARIO").flatMap(PhoneScenarioStage.init(rawValue:))
        )
    }
}

public enum PhoneTab: String, CaseIterable, Sendable {
    case plan, diff, status
}

/// How far the scripted owner scenario goes (same command order as the Mac scenario test and `tools/kcp-mock`).
public enum PhoneScenarioStage: String, CaseIterable, Sendable {
    case proposed, approved, running, stopped

    var stepCount: Int {
        switch self {
        case .proposed: return 1
        case .approved: return 2
        case .running: return 3
        case .stopped: return 4
        }
    }
}

@MainActor
public final class PhoneRuntime: ObservableObject {
    public let configuration: PhoneConfiguration
    public let controller: ManagerController
    @Published public var selectedTab: PhoneTab
    @Published public var connectionFailed = false

    public init(configuration: PhoneConfiguration = PhoneConfiguration(), persistence: (any SessionPersistenceStore)? = nil) {
        self.configuration = configuration
        self.controller = ManagerController(persistence: persistence ?? JSONFileSessionPersistence(fileURL: configuration.stateFileURL))
        self.selectedTab = configuration.initialTab
    }

    public func connectIfConfigured() async {
        guard let endpoint = configuration.endpoint else { return }
        do {
            try await controller.connect(endpoint: endpoint, projectId: configuration.defaultProjectId)
            connectionFailed = false
        } catch {
            connectionFailed = true
            return
        }
        if let stage = configuration.scenario {
            try? await Self.runScenario(stage, on: controller)
        }
    }

    /// Opens the project, chats in Hebrew, then proposes, approves, starts and stops as far as `stage` says.
    public static func runScenario(_ stage: PhoneScenarioStage, on controller: ManagerController) async throws {
        try await controller.openProject(projectId: "demo")
        try await controller.createConversation()
        try await controller.sendMessage("אנא בדוק את הקובץ tests/demo.txt והצע תוכנית.")
        try await controller.proposePlan()
        if stage.stepCount >= 2 { try await controller.approvePlan() }
        if stage.stepCount >= 3 { try await controller.startRun() }
        if stage.stepCount >= 4 { try await controller.emergencyStop() }
    }
}
