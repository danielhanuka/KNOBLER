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
    case plan, diff, status, terminal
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

/// Bounded backoff between automatic reconnect attempts: one try now, then one after each delay, then stop.
/// The next scene-active or network-path signal, or the manual control, starts a fresh round.
public struct ReconnectPolicy: Equatable, Sendable {
    public var delays: [Duration]
    public init(delays: [Duration]) { self.delays = delays }
    public static let standard = ReconnectPolicy(delays: [.seconds(1), .seconds(2), .seconds(4), .seconds(8), .seconds(15), .seconds(30)])
    public var maxAttempts: Int { delays.count + 1 }
}

/// Builds the transport of a paired phone. Tests replace it; the app uses `KCPPhoneTransport`.
public typealias PhoneTransportFactory = @MainActor (
    _ pairing: DevicePairing, _ pollInterval: Duration, _ onRevoked: @escaping @Sendable () async -> Void
) -> any KCPTransport

@MainActor
public final class PhoneRuntime: ObservableObject {
    public let configuration: PhoneConfiguration
    /// Replaced on a new pairing, so nothing of another project is shown.
    @Published public private(set) var controller: ManagerController
    @Published public var selectedTab: PhoneTab
    @Published public var connectionFailed = false

    public let pairing: DevicePairing
    @Published public private(set) var pairedMac: PairingRecord?
    /// Shown by the owner to the Mac (`kn device pair --device-public`) before pairing.
    @Published public private(set) var preparedDevice: PreparedDevice?
    @Published public var invitationText = ""
    @Published public var projectText = ""
    @Published public private(set) var isPairing = false
    @Published public private(set) var pairingNotice: String?
    public private(set) var transport: (any KCPTransport)?

    private let persistence: any SessionPersistenceStore
    private let pollInterval: Duration
    private let reconnectPolicy: ReconnectPolicy
    private let sleeper: @Sendable (Duration) async -> Void
    private let transportFactory: PhoneTransportFactory
    private var isConnecting = false
    private var isReconnecting = false
    private var backoffSleep: Task<Void, Never>?
    /// Set when the last failure can never succeed by retrying (revoked, expired trust, no keys).
    private var reconnectBlocked = false

    public init(
        configuration: PhoneConfiguration = PhoneConfiguration(), persistence: (any SessionPersistenceStore)? = nil,
        pairing: DevicePairing = DevicePairing(store: KeychainPairingStore()), pollInterval: Duration = .seconds(2),
        reconnectPolicy: ReconnectPolicy = .standard,
        sleeper: @escaping @Sendable (Duration) async -> Void = { try? await Task.sleep(for: $0) },
        transportFactory: @escaping PhoneTransportFactory = { pairing, interval, onRevoked in
            KCPPhoneTransport(pairing: pairing, pollInterval: interval, onRevoked: onRevoked)
        }
    ) {
        self.reconnectPolicy = reconnectPolicy
        self.sleeper = sleeper
        self.transportFactory = transportFactory
        self.configuration = configuration
        self.persistence = persistence ?? JSONFileSessionPersistence(fileURL: configuration.stateFileURL)
        self.controller = ManagerController(persistence: self.persistence)
        self.selectedTab = configuration.initialTab
        self.pairing = pairing
        self.pollInterval = pollInterval
        self.pairedMac = try? pairing.record()
    }

    /// Generates the device keys the owner announces to the Mac.
    public func prepareDevice() {
        do {
            preparedDevice = try pairing.prepare(deviceID: "iphone-\(UUID().uuidString.prefix(8).lowercased())")
            pairingNotice = nil
        } catch {
            pairingNotice = PhoneCopy.pairingError(error)
        }
    }

    public func pair() async {
        let project = projectText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let device = preparedDevice, !project.isEmpty, !isPairing else { return }
        isPairing = true
        defer { isPairing = false }
        do {
            let invitation = try PairingInvitation(text: invitationText)
            try await pairing.pair(
                invitation: invitation, device: device, projectID: project,
                now: UInt64(Date().timeIntervalSince1970))
            await controller.disconnect()
            try persistence.save(KnoblerSessionState())
            controller = ManagerController(persistence: persistence)
            pairedMac = try pairing.record()
            preparedDevice = nil
            invitationText = ""
            pairingNotice = nil
            await connectIfConfigured()
        } catch {
            pairingNotice = PhoneCopy.pairingError(error)
        }
    }

    /// Destroys the keys on this phone. The owner revokes the device on the Mac as well.
    public func unpair() async {
        await controller.disconnect()
        try? pairing.forget()
        pairedMac = nil
        transport = nil
        pairingNotice = PhoneCopy.unpaired
    }

    private func revokedByMac() {
        reconnectBlocked = true
        backoffSleep?.cancel()
        pairedMac = nil
        transport = nil
        pairingNotice = PhoneCopy.revoked
    }

    private func connectPaired(_ record: PairingRecord) async {
        let transport = transportFactory(pairing, pollInterval, { [weak self] in await self?.revokedByMac() })
        self.transport = transport
        do {
            controller.selectProject(record.projectID)
            try await controller.connect(client: KCPClient(transport: transport), projectId: record.projectID)
            connectionFailed = false
        } catch {
            connectionFailed = true
            if Self.isPermanent(error) { reconnectBlocked = true }
        }
    }

    /// Failures that a retry cannot fix: the Mac revoked this device, the trust window ended or the keys are gone.
    nonisolated static func isPermanent(_ error: Error) -> Bool {
        if let pairing = error as? PairingError { return pairing == .trustExpired || pairing == .notPaired }
        if let refusal = error as? MacRefusal { return refusal.kind == "device_revoked" }
        return false
    }

    /// True when there is something to reconnect to and nothing says a retry is pointless.
    public var canReconnect: Bool {
        !reconnectBlocked && (pairedMac != nil || configuration.endpoint != nil)
    }

    /// The app became active again (after a lock or suspension): reconnect with no user action.
    public func sceneBecameActive() async { await reconnectIfNeeded() }

    /// The network path came back (Wi-Fi rejoined): reconnect with no user action.
    public func networkPathReturned() async { await reconnectIfNeeded() }

    /// Tries now, then after each backoff delay, until connected, revoked, or the policy is spent.
    /// A round already waiting is woken at once instead of starting a second one.
    public func reconnectIfNeeded() async {
        guard canReconnect, !controller.isConnected else { return }
        if isReconnecting || isConnecting {
            backoffSleep?.cancel()
            return
        }
        isReconnecting = true
        defer { isReconnecting = false; backoffSleep = nil }
        for attempt in 0..<reconnectPolicy.maxAttempts {
            if attempt > 0 {
                guard canReconnect else { return }
                let sleep = Task { [sleeper, delay = reconnectPolicy.delays[attempt - 1]] in await sleeper(delay) }
                backoffSleep = sleep
                await sleep.value
                backoffSleep = nil
            }
            guard canReconnect, !controller.isConnected else { return }
            await connectIfConfigured(runScenario: false)
            if controller.isConnected && !connectionFailed { return }
        }
    }

    /// Manual reconnect control and first launch. Starts again after an earlier permanent failure.
    public func connectIfConfigured() async { await connectIfConfigured(runScenario: true) }

    private func connectIfConfigured(runScenario: Bool) async {
        guard !isConnecting else { return }
        isConnecting = true
        defer { isConnecting = false }
        if runScenario { reconnectBlocked = pairedMac == nil && configuration.endpoint == nil }
        if let record = pairedMac {
            await connectPaired(record)
            return
        }
        guard let endpoint = configuration.endpoint else { return }
        do {
            try await controller.connect(endpoint: endpoint, projectId: configuration.defaultProjectId)
            connectionFailed = false
        } catch {
            connectionFailed = true
            return
        }
        if runScenario, let stage = configuration.scenario {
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
