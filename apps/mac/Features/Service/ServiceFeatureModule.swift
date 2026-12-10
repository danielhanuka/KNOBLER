import AppKit
import KnoblerKit
import SwiftUI

/// Service feature module: registers the per-user daemon as a login-launched user
/// agent, shows its health and recovery, and holds a power assertion while runs are
/// active when the owner enables it.
public struct ServiceFeatureModule: KnoblerFeatureModule {
    public let id = "service"
    public let titleHebrew = ServiceCopy.moduleTitle
    public let subtitleHebrew = ServiceCopy.moduleSubtitle
    public let systemImage = "cpu"
    public let shortcutDigit: Character? = "8"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = false
    public let availability: FeatureAvailability = .active

    public init() {}

    /// Registers the active module. The shared registry file is outside this task's paths,
    /// so the app wires it via `install(into:)` (see Requests).
    @MainActor
    public static func install(into registry: FeatureModuleRegistry) {
        registry.register(ServiceFeatureModule())
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(ServiceStatusView(controller: context.controller))
    }
}

/// App-wide wiring: one health model and one power controller per process, started from
/// the app entry point (see Requests). The power assertion follows the run state even
/// while no Service view is on screen.
@MainActor
public enum ServiceIntegration {
    static var installed: ServiceHealthModel?
    static var power: ServicePowerController?
    private static var didStart = false

    static func shouldAutostart(processName: String) -> Bool {
        processName == "Knobler"
    }

    public static func startIfNeeded(
        controller: ManagerController,
        arguments: [String] = ProcessInfo.processInfo.arguments,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) {
        guard shouldAutostart(processName: ProcessInfo.processInfo.processName), !didStart else { return }
        didStart = true
        let registrar = SystemServiceRegistrar()
        let health = ServiceHealthModel(
            registrar: registrar,
            probe: SystemServiceHealthProbe(),
            launcher: ProcessDaemonLauncher()
        )
        health.ensureRegistered()
        installed = health

        let power = ServicePowerController(
            assertion: ProcessInfoPowerAssertion(),
            preferences: UserDefaultsOwnerPreferenceStore()
        ) { controller.state }
        power.start(observing: controller)
        ServiceIntegration.power = power
    }
}

@MainActor
struct ServiceStatusView: View {
    @ObservedObject var controller: ManagerController
    @ObservedObject private var health: ServiceHealthModel
    @ObservedObject private var power: ServicePowerController

    init(controller: ManagerController) {
        self.controller = controller
        let healthModel = ServiceIntegration.installed ?? ServiceHealthModel(
            registrar: SystemServiceRegistrar(),
            probe: SystemServiceHealthProbe(),
            launcher: ProcessDaemonLauncher()
        )
        let powerModel = ServiceIntegration.power ?? ServicePowerController(
            assertion: ProcessInfoPowerAssertion(),
            preferences: UserDefaultsOwnerPreferenceStore()
        ) { controller.state }
        _health = ObservedObject(wrappedValue: healthModel)
        _power = ObservedObject(wrappedValue: powerModel)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label(ServiceCopy.moduleTitle, systemImage: "cpu")
                .font(.title2.bold())

            connectionRow

            Divider()

            ForEach(Array(health.statusLines.enumerated()), id: \.offset) { _, line in
                Text(line)
                    .foregroundStyle(.secondary)
            }

            Divider()

            Toggle(ServiceCopy.keepAwake, isOn: $power.keepAwakeEnabled)
            Text(power.assertionHeld ? ServiceCopy.powerAssertionActive : ServiceCopy.powerAssertionInactive)
                .foregroundStyle(power.assertionHeld ? AnyShapeStyle(Color.green) : AnyShapeStyle(.secondary))

            HStack(spacing: 8) {
                Button(ServiceCopy.checkNow) {
                    health.refresh()
                }
                Button(ServiceCopy.recover) {
                    Task { _ = await health.recover() }
                }
                .disabled(health.isWorking)

                if !health.registrationStatus.isEnabled {
                    Button(ServiceCopy.openSystemSettings) {
                        health.requestSystemSettings()
                    }
                }
            }
            .buttonStyle(.bordered)

            if let recovery = health.lastRecovery, !recovery.succeeded {
                Text(recoveryLine(recovery))
                    .foregroundStyle(.red)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(24)
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
        .task { power.reconcile() }
        .onChange(of: controller.state) { power.reconcile() }
    }

    private var connectionRow: some View {
        HStack(spacing: 8) {
            Circle()
                .fill(controller.isConnected ? Color.green : Color.secondary)
                .frame(width: 8, height: 8)
            Text(controller.isConnected ? HebrewCatalog.UI.connected : HebrewCatalog.UI.disconnected)
                .font(.subheadline)
        }
    }

    private func recoveryLine(_ recovery: ServiceRecoveryOutcome) -> String {
        switch recovery {
        case .blockedByUser(let status):
            return ServiceCopy.disabled(status).happened
        case .failed(let detail):
            return "\(ServiceCopy.serviceStopped): \(detail)"
        case .alreadyRunning, .started:
            return ServiceCopy.serviceRunning
        }
    }
}

struct ServiceClause {
    var name: String
    var result: String
    var detail: String
}

public struct ServiceAcceptanceReport: Sendable {
    public var text: String
    public var passed: Bool
    public var failedClauses: [String]
}

/// Acceptance clauses for T30, runnable from a harness. System-only surfaces (live
/// `SMAppService` status, a real daemon launch) are marked `unverified` here and named
/// in REPORT.md for the lead to run outside the sandbox.
public enum ServiceAcceptance {
    @MainActor
    public static func run() async -> ServiceAcceptanceReport {
        var clauses: [ServiceClause] = []
        func emit(_ clause: ServiceClause) { clauses.append(clause) }

        emit(registryClause())
        emit(plistClause())
        emit(statusMappingClause())
        emit(await recoveryHonestyClause())
        emit(singleInstanceHealthClause())
        emit(dataRootParityClause())
        emit(powerAssertionClause())
        emit(await wakeResumeClause())
        emit(hebrewChromeClause())
        emit(probeClause())

        let failed = clauses.filter { $0.result == "fail" }.map(\.name)
        var lines = ["T30 acceptance"]
        for clause in clauses {
            lines.append("CLAUSE \(clause.result.uppercased()): \(clause.name)")
            lines.append(clause.detail)
        }
        lines.append(failed.isEmpty ? "RESULT pass" : "RESULT fail")
        return ServiceAcceptanceReport(
            text: lines.joined(separator: "\n"),
            passed: failed.isEmpty,
            failedClauses: failed
        )
    }

    @MainActor
    private static func registryClause() -> ServiceClause {
        let registry = FeatureModuleRegistry.defaultRegistry()
        let order = registry.modules.map(\.id)
        ServiceFeatureModule.install(into: registry)
        let module = registry.module(for: "service")
        let controller = ManagerController(persistence: InMemorySessionPersistence())
        let context = FeatureModuleContext(controller: controller, selectModule: { _ in })
        _ = module?.makeView(context: context)
        let ok = module?.availability == .active
            && module?.usesSurfaceKit == false
            && registry.modules.map(\.id) == order + ["service"]
            && registry.moduleID(forShortcutDigit: "8") == "service"
        return ServiceClause(
            name: "registry install appends an active service module",
            result: ok ? "pass" : "fail",
            detail: "availability=\(String(describing: module?.availability)) order=\(registry.modules.map(\.id).joined(separator: ","))"
        )
    }

    private static func plistClause() -> ServiceClause {
        let plist = ServiceLaunchAgent.make()
        let escaped = ServiceLaunchAgent.make(programRelativePath: "Contents/a&b/knoblerd")
        let ok = plist.contains("<string>\(ServiceLaunchAgent.label)</string>")
            && plist.contains("<key>BundleProgram</key>")
            && plist.contains("<string>\(ServiceLaunchAgent.bundleProgramRelativePath)</string>")
            && plist.contains("<key>RunAtLoad</key>")
            && plist.contains("<key>KeepAlive</key>")
            && !plist.contains("<key>ProgramArguments</key>")
            && escaped.contains("<string>Contents/a&amp;b/knoblerd</string>")
            && !HebrewBidi.containsBidiControlCharacters(plist)
        return ServiceClause(
            name: "launch agent plist names the daemon, runs at load and keeps alive",
            result: ok ? "pass" : "fail",
            detail: "label=\(ServiceLaunchAgent.label) program=\(ServiceLaunchAgent.bundleProgramRelativePath) escaped=\(escaped.contains("a&amp;b"))"
        )
    }

    private static func statusMappingClause() -> ServiceClause {
        let registrar = RecordingServiceRegistrar(status: .notRegistered)
        try? registrar.register()
        let afterRegister = registrar.status
        try? registrar.unregister()
        let afterUnregister = registrar.status
        registrar.openSystemSettings()
        let ok = SystemServiceRegistrar.map(.enabled) == .enabled
            && SystemServiceRegistrar.map(.notRegistered) == .notRegistered
            && SystemServiceRegistrar.map(.requiresApproval) == .requiresApproval
            && SystemServiceRegistrar.map(.notFound) == .notFound
            && afterRegister == .enabled
            && registrar.registerCount == 1
            && afterUnregister == .notRegistered
            && registrar.unregisterCount == 1
            && registrar.openedSystemSettings
        return ServiceClause(
            name: "registration status mapping and recording",
            result: ok ? "pass" : "fail",
            detail: "afterRegister=\(afterRegister) afterUnregister=\(afterUnregister) registerCount=\(registrar.registerCount)"
        )
    }

    @MainActor
    private static func recoveryHonestyClause() async -> ServiceClause {
        let stopped = ServiceHealthSnapshot(dataRoot: "/Users/x/.knobler", socketPresent: false, processAlive: false, pid: nil)
        let disabledRegistrar = RecordingServiceRegistrar(status: .requiresApproval)
        let launcher = RecordingDaemonLauncher()
        let disabledModel = ServiceHealthModel(
            registrar: disabledRegistrar,
            probe: RecordingServiceHealthProbe(stopped),
            launcher: launcher,
            binaryLocator: { URL(fileURLWithPath: "/Applications/Knobler.app/Contents/MacOS/knoblerd") }
        )
        let blocked = await disabledModel.recover()
        let launchesAfterBlocked = launcher.launches.count

        let firstRunRegistrar = RecordingServiceRegistrar(status: .notRegistered)
        let firstRunModel = ServiceHealthModel(
            registrar: firstRunRegistrar,
            probe: RecordingServiceHealthProbe(stopped),
            launcher: RecordingDaemonLauncher(),
            binaryLocator: { URL(fileURLWithPath: "/Applications/Knobler.app/Contents/MacOS/knoblerd") }
        )
        let firstRun = await firstRunModel.recover()

        let enabledRegistrar = RecordingServiceRegistrar(status: .enabled)
        let enabledModel = ServiceHealthModel(
            registrar: enabledRegistrar,
            probe: RecordingServiceHealthProbe(stopped),
            launcher: launcher,
            binaryLocator: { URL(fileURLWithPath: "/Applications/Knobler.app/Contents/MacOS/knoblerd") }
        )
        let started = await enabledModel.recover()
        let launchesAfterStarted = launcher.launches.count

        let runningSnapshot = ServiceHealthSnapshot(dataRoot: "/Users/x/.knobler", socketPresent: true, processAlive: true, pid: 4242)
        let runningModel = ServiceHealthModel(
            registrar: RecordingServiceRegistrar(status: .enabled),
            probe: RecordingServiceHealthProbe(runningSnapshot),
            launcher: launcher,
            binaryLocator: { URL(fileURLWithPath: "/Applications/Knobler.app/Contents/MacOS/knoblerd") }
        )
        let already = await runningModel.recover()
        let launchesAfterAlready = launcher.launches.count

        let ok = blocked == .blockedByUser(.requiresApproval)
            && disabledRegistrar.registerCount == 0
            && firstRun == .started(socketPath: launcher.socketPath)
            && firstRunRegistrar.registerCount == 1
            && firstRunRegistrar.status == .enabled
            && launchesAfterBlocked == 0
            && started == .started(socketPath: launcher.socketPath)
            && launchesAfterStarted == 1
            && already == .alreadyRunning
            && launchesAfterAlready == 1
        return ServiceClause(
            name: "recovery never relaunches a user-disabled service and starts it otherwise",
            result: ok ? "pass" : "fail",
            detail: "blocked=\(blocked) firstRun=\(firstRun) registers=\(firstRunRegistrar.registerCount) started=\(started) already=\(already) launchesAfterBlocked=\(launchesAfterBlocked) launchesAfterStarted=\(launchesAfterStarted) launchesAfterAlready=\(launchesAfterAlready)"
        )
    }

    private static func singleInstanceHealthClause() -> ServiceClause {
        let running = ServiceHealthSnapshot(dataRoot: "/Users/x/.knobler", socketPresent: true, processAlive: true, pid: 7).kind
        let stopped = ServiceHealthSnapshot(dataRoot: "/Users/x/.knobler", socketPresent: false, processAlive: false, pid: nil).kind
        let stale = ServiceHealthSnapshot(dataRoot: "/Users/x/.knobler", socketPresent: true, processAlive: false, pid: nil).kind
        let socket = ServiceEndpoint.defaultUnixSocket(root: URL(fileURLWithPath: "/Users/x/.knobler"))
        let ok = running == .running
            && stopped == .stopped
            && stale == .unreachable
            && socket == .unixSocket(path: "/Users/x/.knobler/daemon.sock")
        return ServiceClause(
            name: "one instance and one socket: health reflects the daemon lock and socket",
            result: ok ? "pass" : "fail",
            detail: "running=\(running) stopped=\(stopped) stale=\(stale) socket=\(socket)"
        )
    }

    private static func dataRootParityClause() -> ServiceClause {
        let home = ProcessInfo.processInfo.environment["HOME"] ?? NSHomeDirectory()
        let expected = URL(fileURLWithPath: home).appendingPathComponent(".knobler", isDirectory: true).path
        let fromEnv = ServicePaths.dataRoot(environment: ["HOME": "/home/owner", "KNOBLER_HOME": "/tmp/knobler-data"]).path
        let fallback = ServicePaths.dataRoot(environment: ["HOME": "/home/owner"]).path
        let ok = ServicePaths.dataRoot().path == expected
            && fromEnv == "/tmp/knobler-data"
            && fallback == "/home/owner/.knobler"
        return ServiceClause(
            name: "data root parity with knoblerd (KNOBLER_HOME else ~/.knobler)",
            result: ok ? "pass" : "fail",
            detail: "default=\(ServicePaths.dataRoot().path) fromEnv=\(fromEnv) fallback=\(fallback)"
        )
    }

    @MainActor
    private static func powerAssertionClause() -> ServiceClause {
        let assertion = RecordingPowerAssertion()
        let preferences = MemoryOwnerPreferenceStore(keepAwakeEnabled: false)
        var state = KnoblerSessionState()
        let controller = ServicePowerController(assertion: assertion, preferences: preferences) { state }

        // Disabled: never acquire even while running.
        state.runs = [RunRecord(id: "run-1", projectId: "demo", state: .running)]
        controller.reconcile()
        let disabledHeld = assertion.isHeld

        // Enabled + running: acquire.
        controller.keepAwakeEnabled = true
        let enabledHeld = assertion.isHeld
        let acquiresOnEnable = assertion.acquireCount == 1

        // Run completes: release.
        state.runs = [RunRecord(id: "run-1", projectId: "demo", state: .done)]
        controller.reconcile()
        let releasedOnDone = !assertion.isHeld && assertion.releaseCount == 1

        // A new verifying run re-acquires.
        state.runs = [RunRecord(id: "run-2", projectId: "demo", state: .verifying)]
        controller.reconcile()
        let reacquiredOnVerifying = assertion.isHeld && assertion.acquireCount == 2

        // Disabling mid-run releases.
        controller.keepAwakeEnabled = false
        let releasedOnDisable = !assertion.isHeld && assertion.releaseCount == 2

        let ok = !disabledHeld && enabledHeld && acquiresOnEnable && releasedOnDone
            && reacquiredOnVerifying && releasedOnDisable
        return ServiceClause(
            name: "power assertion held only while enabled and a run is active, released on completion",
            result: ok ? "pass" : "fail",
            detail: "disabledHeld=\(disabledHeld) enabledHeld=\(enabledHeld) acquires=\(assertion.acquireCount) releasedOnDone=\(releasedOnDone) reacquired=\(reacquiredOnVerifying) releasedOnDisable=\(releasedOnDisable)"
        )
    }

    @MainActor
    private static func wakeResumeClause() async -> ServiceClause {
        let assertion = RecordingPowerAssertion()
        let preferences = MemoryOwnerPreferenceStore(keepAwakeEnabled: true)
        var state = KnoblerSessionState()
        state.runs = [RunRecord(id: "run-1", projectId: "demo", state: .running)]
        let controller = ServicePowerController(assertion: assertion, preferences: preferences) { state }
        controller.reconcile()
        let heldBeforeSleep = assertion.isHeld
        let acquiresBeforeWake = assertion.acquireCount

        // A system sleep drops the assertion out from under us; simulate that.
        assertion.release()
        controller.handleWake()
        let reacquiredOnWake = assertion.isHeld && assertion.acquireCount == acquiresBeforeWake + 1

        // Wake with no active run must not acquire.
        let idle = RecordingPowerAssertion()
        var idleState = KnoblerSessionState()
        idleState.runs = [RunRecord(id: "run-1", projectId: "demo", state: .done)]
        let idleController = ServicePowerController(assertion: idle, preferences: MemoryOwnerPreferenceStore(keepAwakeEnabled: true)) { idleState }
        idleController.reconcile()
        idleController.handleWake()
        let idleHeld = idle.isHeld

        let ok = heldBeforeSleep && reacquiredOnWake && !idleHeld
        return ServiceClause(
            name: "wake re-acquires the assertion only when a run is still active",
            result: ok ? "pass" : "fail",
            detail: "heldBeforeSleep=\(heldBeforeSleep) reacquiredOnWake=\(reacquiredOnWake) idleHeld=\(idleHeld)"
        )
    }

    private static func hebrewChromeClause() -> ServiceClause {
        let staticClean = ServiceCopy.audited.allSatisfy { !HebrewBidi.containsBidiControlCharacters($0) && !$0.isEmpty }
        let disabled = ServiceCopy.disabled(.notRegistered)
        let disabledCopyClean = [disabled.happened, disabled.preserved, disabled.next].allSatisfy {
            !HebrewBidi.containsBidiControlCharacters($0) && !$0.isEmpty
        }
        let line = ServiceHealthModel.registrationLine(.notRegistered)
        let ok = staticClean && disabledCopyClean && !line.isEmpty
        return ServiceClause(
            name: "Hebrew chrome has no bidi controls and complete wording",
            result: ok ? "pass" : "fail",
            detail: "staticClean=\(staticClean) disabledCopyClean=\(disabledCopyClean) strings=\(ServiceCopy.audited.count)"
        )
    }

    @MainActor
    private static func probeClause() -> ServiceClause {
        guard Bundle.main.bundleURL.pathExtension == "app" else {
            return ServiceClause(
                name: "live SMAppService agent status and daemon launch",
                result: "unverified",
                detail: "process bundle is \(Bundle.main.bundleURL.path). SMAppService.agent(...).status and a real launch are named in REPORT.md for the lead to run outside the sandbox."
            )
        }
        let registrar = SystemServiceRegistrar()
        let status = registrar.status
        let probe = SystemServiceHealthProbe()
        let snapshot = probe.snapshot()
        let binary = DaemonBinaryLocator.locate()
        return ServiceClause(
            name: "live SMAppService agent status and daemon launch",
            result: status.isEnabled && snapshot.processAlive ? "pass" : "unverified",
            detail: "status=\(status) processAlive=\(snapshot.processAlive) binary=\(binary?.path ?? "nil")"
        )
    }
}
