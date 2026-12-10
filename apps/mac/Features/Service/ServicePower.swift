import AppKit
import Combine
import Foundation
import KnoblerKit

/// A macOS power assertion that keeps the system from idle-sleeping. Behind a protocol
/// so tests can record acquire/release without touching the system.
protocol PowerAssertionManaging: AnyObject {
    var isHeld: Bool { get }
    func acquire(reason: String) throws
    func release()
}

/// Production assertion via `ProcessInfo.beginActivity(options: [.idleSystemSleepDisabled])`.
/// Only system sleep is prevented; the display may still sleep.
final class ProcessInfoPowerAssertion: PowerAssertionManaging {
    private let processInfo: ProcessInfo
    private var token: NSObjectProtocol?

    init(processInfo: ProcessInfo = .processInfo) {
        self.processInfo = processInfo
    }

    var isHeld: Bool { token != nil }

    func acquire(reason: String) throws {
        release()
        token = processInfo.beginActivity(options: [.idleSystemSleepDisabled], reason: reason)
    }

    func release() {
        if let token {
            processInfo.endActivity(token)
            self.token = nil
        }
    }
}

final class RecordingPowerAssertion: PowerAssertionManaging {
    private(set) var isHeld = false
    private(set) var acquireCount = 0
    private(set) var releaseCount = 0
    private(set) var lastReason: String?
    var acquireError: Error?

    func acquire(reason: String) throws {
        if let acquireError { throw acquireError }
        isHeld = true
        acquireCount += 1
        lastReason = reason
    }

    func release() {
        isHeld = false
        releaseCount += 1
    }
}

/// The owner's "keep the Mac awake while runs are active" toggle.
protocol OwnerPreferenceStoring: AnyObject {
    var keepAwakeEnabled: Bool { get set }
}

final class UserDefaultsOwnerPreferenceStore: OwnerPreferenceStoring {
    private let defaults: UserDefaults
    private let key: String

    init(defaults: UserDefaults = .standard, key: String = "app.knobler.mac.service.keepAwake") {
        self.defaults = defaults
        self.key = key
    }

    var keepAwakeEnabled: Bool {
        get { defaults.object(forKey: key) as? Bool ?? false }
        set { defaults.set(newValue, forKey: key) }
    }
}

final class MemoryOwnerPreferenceStore: OwnerPreferenceStoring {
    var keepAwakeEnabled: Bool

    init(keepAwakeEnabled: Bool = false) {
        self.keepAwakeEnabled = keepAwakeEnabled
    }
}

/// Decides and enforces the power assertion from the owner's setting and the active run.
/// Sleep and wake are handled honestly: a system sleep drops the assertion, so `handleWake`
/// re-acquires it when a run is still active.
@MainActor
final class ServicePowerController: ObservableObject {
    @Published var keepAwakeEnabled: Bool {
        didSet { preferences.keepAwakeEnabled = keepAwakeEnabled; reconcile() }
    }
    @Published private(set) var assertionHeld = false

    let assertion: any PowerAssertionManaging
    private let preferences: any OwnerPreferenceStoring
    private let stateProvider: () -> KnoblerSessionState
    private var cancellable: AnyCancellable?
    private var wakeObserver: NSObjectProtocol?

    init(
        assertion: any PowerAssertionManaging,
        preferences: any OwnerPreferenceStoring,
        stateProvider: @escaping () -> KnoblerSessionState
    ) {
        self.assertion = assertion
        self.preferences = preferences
        self.stateProvider = stateProvider
        self.keepAwakeEnabled = preferences.keepAwakeEnabled
    }

    /// A run is active while its projected state is `running` or `verifying`.
    static func runIsActive(_ state: KnoblerSessionState) -> Bool {
        state.runs.contains { $0.state == .running || $0.state == .verifying }
    }

    /// Re-evaluates the assertion against the current preference and run state.
    func reconcile() {
        let shouldHold = keepAwakeEnabled && Self.runIsActive(stateProvider())
        if shouldHold && !assertion.isHeld {
            try? assertion.acquire(reason: ServiceCopy.powerAssertionActive)
        } else if !shouldHold && assertion.isHeld {
            assertion.release()
        }
        assertionHeld = assertion.isHeld
    }

    /// Called after the Mac wakes. A system sleep drops the assertion; re-acquire when needed.
    func handleWake() {
        reconcile()
    }

    /// Subscribes to the controller's state so the assertion follows runs without a visible view.
    func start(observing controller: ManagerController) {
        cancellable = controller.$state
            .sink { [weak self] _ in
                Task { @MainActor in self?.reconcile() }
            }
        wakeObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.handleWake() }
        }
        reconcile()
    }

    func stop() {
        cancellable?.cancel()
        cancellable = nil
        if let wakeObserver {
            NSWorkspace.shared.notificationCenter.removeObserver(wakeObserver)
            self.wakeObserver = nil
        }
        if assertion.isHeld {
            assertion.release()
            assertionHeld = false
        }
    }

    var statusLines: [String] {
        assertionHeld ? [ServiceCopy.powerAssertionActive] : [ServiceCopy.powerAssertionInactive]
    }
}
