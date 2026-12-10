import AppKit
import Darwin
import Foundation
import KnoblerKit
import ServiceManagement
import UserNotifications

enum NotifyCategory: String, Equatable {
    case approval
    case result
    case failure
}

enum NotifyActionKind: String, Equatable {
    case approve
    case stop
    case open

    static func actions(for category: NotifyCategory) -> [NotifyActionKind] {
        switch category {
        case .approval:
            return [.approve, .stop, .open]
        case .result:
            return [.open]
        case .failure:
            return [.stop, .open]
        }
    }

    var hebrewTitle: String {
        switch self {
        case .approve: return NotifyCopy.approve
        case .stop: return NotifyCopy.stop
        case .open: return NotifyCopy.open
        }
    }
}

struct NotificationDraft: Equatable {
    var id: String
    var category: NotifyCategory
    var title: String
    var body: String
    var actions: [NotifyActionKind]
    var projectId: String
    var entity: String
    var planDigest: Data
    var revision: UInt64
    var expiresAt: UInt64
    var eventSeq: UInt64
}

struct NotifyClock: Sendable {
    var unix: @Sendable () -> UInt64
    var nanos: @Sendable () -> UInt64

    static let system = NotifyClock(
        unix: { UInt64(Date().timeIntervalSince1970) },
        nanos: { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) }
    )
}

@MainActor
protocol NotificationPosting: AnyObject {
    func post(_ draft: NotificationDraft) -> UInt64
    var posted: [NotificationDraft] { get }
}

@MainActor
final class RecordingNotificationPoster: NotificationPosting {
    private(set) var posted: [NotificationDraft] = []
    var clock: NotifyClock = .system

    func post(_ draft: NotificationDraft) -> UInt64 {
        posted.append(draft)
        return clock.nanos()
    }
}

/// Posts a local notification. Authorization is not requested here; a missing grant is recorded and ignored.
@MainActor
final class SystemNotificationPoster: NSObject, NotificationPosting, UNUserNotificationCenterDelegate {
    private(set) var posted: [NotificationDraft] = []
    var clock: NotifyClock = .system
    var onAction: ((NotifyActionKind, String) -> Void)?
    private var installedCategories = false

    func post(_ draft: NotificationDraft) -> UInt64 {
        posted.append(draft)
        installCategoriesIfNeeded()
        let content = UNMutableNotificationContent()
        content.title = draft.title
        content.body = draft.body
        content.categoryIdentifier = "knobler.\(draft.category.rawValue)"
        content.userInfo = [
            "id": draft.id,
            "project_id": draft.projectId,
            "entity": draft.entity,
            "plan_digest": ApprovalHex.encode(draft.planDigest),
            "revision": NSNumber(value: draft.revision),
            "expires_at": NSNumber(value: draft.expiresAt),
            "seq": NSNumber(value: draft.eventSeq),
        ]
        content.threadIdentifier = draft.projectId
        let request = UNNotificationRequest(identifier: draft.id, content: content, trigger: nil)
        UNUserNotificationCenter.current().add(request) { _ in }
        return clock.nanos()
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse
    ) async {
        let action: NotifyActionKind?
        switch response.actionIdentifier {
        case "knobler.approve": action = .approve
        case "knobler.stop": action = .stop
        case "knobler.open": action = .open
        case UNNotificationDefaultActionIdentifier: action = .open
        default: action = nil
        }
        if let action {
            onAction?(action, response.notification.request.identifier)
        }
    }

    private func installCategoriesIfNeeded() {
        guard !installedCategories else { return }
        installedCategories = true
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        let categories = [NotifyCategory.approval, .result, .failure].map { category -> UNNotificationCategory in
            let actions = NotifyActionKind.actions(for: category).map { kind -> UNNotificationAction in
                var options: UNNotificationActionOptions = []
                if kind == .approve { options.insert(.authenticationRequired) }
                if kind == .stop { options.insert(.destructive) }
                return UNNotificationAction(identifier: "knobler.\(kind.rawValue)", title: kind.hebrewTitle, options: options)
            }
            return UNNotificationCategory(identifier: "knobler.\(category.rawValue)", actions: actions, intentIdentifiers: [], options: [])
        }
        center.setNotificationCategories(Set(categories))
    }
}

@MainActor
protocol NotifyCommandSending: AnyObject {
    func send(method: String, projectId: String, expectedRev: UInt64, payload: JSONObject?) async throws
}

@MainActor
final class RecordingCommandSink: NotifyCommandSending {
    struct Call: Equatable {
        var method: String
        var projectId: String
        var expectedRev: UInt64
        var payload: JSONObject?
    }

    private(set) var calls: [Call] = []

    func send(method: String, projectId: String, expectedRev: UInt64, payload: JSONObject?) async throws {
        calls.append(Call(method: method, projectId: projectId, expectedRev: expectedRev, payload: payload))
    }
}

@MainActor
final class KCPNotifyCommandSink: NotifyCommandSending {
    let client: KCPClient

    init(client: KCPClient) {
        self.client = client
    }

    func send(method: String, projectId: String, expectedRev: UInt64, payload: JSONObject?) async throws {
        try await client.sendCommand(
            method: method,
            projectId: projectId,
            expectedRev: expectedRev,
            payload: payload
        )
    }
}

enum LoginItemChoice: Equatable {
    /// Helper app embedded at `Contents/Library/LoginItems/KnoblerNotify.app`.
    case embedded(bundleIdentifier: String, relativePath: String)
    /// Same binary, registered with `SMAppService.mainApp`, when the embedded helper is not in the bundle yet.
    case mainApp
}

enum LoginItemLocator {
    static let helperBundleIdentifier = "app.knobler.mac.notify"
    static let relativePath = "Contents/Library/LoginItems/KnoblerNotify.app"

    static func choice(helperBundleExists: Bool) -> LoginItemChoice {
        if helperBundleExists {
            return .embedded(bundleIdentifier: helperBundleIdentifier, relativePath: relativePath)
        }
        return .mainApp
    }

    static func helperExists(in bundle: Bundle = .main) -> Bool {
        let url = bundle.bundleURL.appendingPathComponent(relativePath)
        return FileManager.default.fileExists(atPath: url.path)
    }
}

@MainActor
protocol LoginItemRegistering: AnyObject {
    func register(_ choice: LoginItemChoice) throws
}

@MainActor
final class RecordingLoginItemRegistrar: LoginItemRegistering {
    private(set) var choices: [LoginItemChoice] = []

    func register(_ choice: LoginItemChoice) throws {
        choices.append(choice)
    }
}

@MainActor
final class SystemLoginItemRegistrar: LoginItemRegistering {
    func register(_ choice: LoginItemChoice) throws {
        switch choice {
        case .embedded(let identifier, _):
            try SMAppService.loginItem(identifier: identifier).register()
        case .mainApp:
            try SMAppService.mainApp.register()
        }
    }
}

@MainActor
protocol StatusItemMounting: AnyObject {
    func mount(tooltip: String, menu: NSMenu) -> Bool
    func update(menu: NSMenu)
    var isMounted: Bool { get }
}

@MainActor
final class RecordingStatusItem: StatusItemMounting {
    private(set) var isMounted = false
    private(set) var menuTitles: [String] = []
    private(set) var lastMenu: NSMenu?

    func mount(tooltip: String, menu: NSMenu) -> Bool {
        isMounted = true
        lastMenu = menu
        menuTitles = menu.items.map(\.title)
        return true
    }

    func update(menu: NSMenu) {
        lastMenu = menu
        menuTitles = menu.items.map(\.title)
    }
}

@MainActor
final class AppKitStatusItemMount: StatusItemMounting {
    private var item: NSStatusItem?
    var isMounted: Bool { item != nil }

    func mount(tooltip: String, menu: NSMenu) -> Bool {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        item.button?.image = NSImage(systemSymbolName: "bell.fill", accessibilityDescription: NotifyCopy.menuTitle)
        item.button?.toolTip = tooltip
        item.menu = menu
        self.item = item
        return item.button != nil
    }

    func update(menu: NSMenu) {
        item?.menu = menu
    }
}

protocol SequenceCursorStoring: AnyObject {
    var lastSeq: UInt64? { get set }
}

final class MemorySequenceCursor: SequenceCursorStoring {
    var lastSeq: UInt64?
}

final class UserDefaultsSequenceCursor: SequenceCursorStoring {
    private let defaults: UserDefaults
    private let key = "lastSeq"

    init(defaults: UserDefaults) {
        self.defaults = defaults
    }

    var lastSeq: UInt64? {
        get {
            guard defaults.object(forKey: key) != nil else { return nil }
            return UInt64(defaults.integer(forKey: key))
        }
        set {
            if let newValue {
                defaults.set(NSNumber(value: newValue), forKey: key)
            } else {
                defaults.removeObject(forKey: key)
            }
        }
    }
}

enum NotifyActionOutcome: Equatable {
    case approved(ApprovalProof)
    case stopped
    case opened
    case rejected(ApprovalVerifyError)
}

struct NotifyDependencies {
    var poster: any NotificationPosting
    var systemPoster: (any NotificationPosting)?
    var biometric: any BiometricEvaluating
    var keys: any ApprovalKeyProviding
    var enclave: any SecureEnclaveSigning
    var commands: any NotifyCommandSending
    var statusItem: any StatusItemMounting
    var loginItem: any LoginItemRegistering
    var cursor: any SequenceCursorStoring
    var clock: NotifyClock
    var deviceId: String
    var approvalTTL: UInt64
    var helperBundleExists: Bool

    @MainActor
    static func production() -> NotifyDependencies {
        NotifyDependencies(
            poster: RecordingNotificationPoster(),
            systemPoster: SystemNotificationPoster(),
            biometric: TouchIDBiometricGate(),
            keys: KeychainApprovalKey(),
            enclave: AppleSecureEnclaveSigner(),
            commands: RecordingCommandSink(),
            statusItem: AppKitStatusItemMount(),
            loginItem: SystemLoginItemRegistrar(),
            cursor: UserDefaultsSequenceCursor(defaults: UserDefaults(suiteName: "app.knobler.mac.notify") ?? .standard),
            clock: .system,
            deviceId: "mac-menubar",
            approvalTTL: 120,
            helperBundleExists: LoginItemLocator.helperExists()
        )
    }
}

/// Menu-bar helper. The event subscription is its own task and stays up when the main window closes.
@MainActor
final class MenuBarHelper {
    let deviceId: String
    let signer: ApprovalSigner
    private let poster: any NotificationPosting
    private let systemPoster: (any NotificationPosting)?
    private let biometric: any BiometricEvaluating
    private var commands: any NotifyCommandSending
    private let statusItem: any StatusItemMounting
    private let loginItem: any LoginItemRegistering
    private let cursor: any SequenceCursorStoring
    private let clock: NotifyClock
    private let approvalTTL: UInt64
    private let helperBundleExists: Bool

    private(set) var mainWindowOpen: Bool
    private(set) var subscriptionActive = false
    private(set) var subscriptionTask: Task<Void, Never>?
    private(set) var statusMounted = false
    private(set) var loginChoice: LoginItemChoice?
    private(set) var loginError: String?
    private(set) var connectionError: String?
    private(set) var openCount = 0
    private(set) var latencySamples: [UInt64] = []
    private(set) var lastRejection: ApprovalVerifyError?
    /// When false, Open still records the request and does not activate this process.
    var activatesApplication = true
    private var kcpClient: KCPClient?
    private var records: [String: NotificationDraft] = [:]
    private var approvalConsumed: Set<String> = []
    var onOpen: ((NotificationDraft) -> Void)?

    init(dependencies: NotifyDependencies, mainWindowOpen: Bool = true) {
        self.deviceId = dependencies.deviceId
        self.signer = ApprovalSigner(deviceId: dependencies.deviceId, keys: dependencies.keys, enclave: dependencies.enclave)
        self.poster = dependencies.poster
        self.systemPoster = dependencies.systemPoster
        self.biometric = dependencies.biometric
        self.commands = dependencies.commands
        self.statusItem = dependencies.statusItem
        self.loginItem = dependencies.loginItem
        self.cursor = dependencies.cursor
        self.clock = dependencies.clock
        self.approvalTTL = dependencies.approvalTTL
        self.helperBundleExists = dependencies.helperBundleExists
        self.mainWindowOpen = mainWindowOpen
    }

    var pendingApprovalIDs: [String] {
        records.values
            .filter { $0.category == .approval && !approvalConsumed.contains($0.id) }
            .sorted { $0.eventSeq < $1.eventSeq }
            .map(\.id)
    }

    func start(arguments: [String] = []) {
        if MenuBarLaunch.runsAsMenuBarOnly(arguments: arguments) {
            mainWindowOpen = false
            // Accessory policy keeps a login-item helper off the Dock. Tests leave
            // `activatesApplication` false so a headless process does not touch NSApp.
            if activatesApplication {
                NSApp.setActivationPolicy(.accessory)
            }
        }
        NotifyMenuTarget.shared.helper = self
        mountStatusItem()
        registerLoginItem()
        if let systemPoster = systemPoster as? SystemNotificationPoster {
            systemPoster.onAction = { [weak self] action, identifier in
                Task { @MainActor in
                    _ = await self?.perform(action, notificationID: identifier)
                }
            }
        }
    }

    /// Own KCP subscription, independent of the main window's controller.
    func connect(endpoint: KCPEndpoint, projectId: String) async {
        do {
            let client = try KCPClient(endpoint: endpoint)
            try await client.connect()
            kcpClient = client
            commands = KCPNotifyCommandSink(client: client)
            bind(to: client.events)
            let fromSeq = cursor.lastSeq ?? 0
            _ = try await client.subscribe(projectId: projectId, expectedRev: 0, fromSeq: fromSeq)
            connectionError = nil
        } catch {
            connectionError = String(describing: error)
        }
    }

    func clearLatencySamples() {
        latencySamples.removeAll()
    }

    func mountStatusItem() {
        let menu = makeMenu()
        statusMounted = statusItem.mount(tooltip: NotifyCopy.menuTooltip, menu: menu)
    }

    func registerLoginItem() {
        let choice = LoginItemLocator.choice(helperBundleExists: helperBundleExists)
        loginChoice = choice
        do {
            try loginItem.register(choice)
            loginError = nil
        } catch {
            loginError = String(describing: error)
        }
    }

    /// Closes the main window without cancelling the event subscription.
    func noteMainWindowClosed() {
        mainWindowOpen = false
        refreshMenu()
    }

    func noteMainWindowOpened() {
        mainWindowOpen = true
        refreshMenu()
    }

    func bind(to stream: AsyncStream<Event>) {
        subscriptionTask?.cancel()
        subscriptionActive = true
        subscriptionTask = Task { @MainActor [weak self] in
            for await event in stream {
                guard let self else { return }
                if Task.isCancelled { break }
                self.ingest(event)
            }
            self?.subscriptionActive = false
        }
    }

    @discardableResult
    func ingest(_ event: Event) -> NotificationDraft? {
        let started = clock.nanos()
        if let last = cursor.lastSeq, event.seq <= last {
            return nil
        }
        // Advance even when the event is not notifiable, so a restart does not replay an older approval.
        cursor.lastSeq = event.seq
        guard let category = Self.classify(event) else { return nil }
        let digest = PlanDigest.derive(from: event)
        let revision = event.payload?["revision"]?.uint64Value ?? event.rev
        let expiresAt = event.payload?["expires_at"]?.uint64Value ?? clock.unix() &+ approvalTTL
        let draft = NotificationDraft(
            id: "knobler-\(event.seq)",
            category: category,
            title: Self.title(for: category),
            body: Self.body(for: category, entity: event.entity),
            actions: NotifyActionKind.actions(for: category),
            projectId: event.project_id,
            entity: event.entity,
            planDigest: digest,
            revision: revision,
            expiresAt: expiresAt,
            eventSeq: event.seq
        )
        let postedAt = poster.post(draft)
        _ = systemPoster?.post(draft)
        if postedAt >= started {
            latencySamples.append(postedAt &- started)
        } else {
            latencySamples.append(0)
        }
        records[draft.id] = draft
        refreshMenu()
        return draft
    }

    func perform(_ action: NotifyActionKind, notificationID: String) async -> NotifyActionOutcome {
        guard let draft = records[notificationID] else {
            lastRejection = .invalid
            return .rejected(.invalid)
        }
        switch action {
        case .open:
            openCount += 1
            onOpen?(draft)
            if activatesApplication {
                NSApp.activate()
            }
            return .opened
        case .stop:
            do {
                try await commands.send(
                    method: "run.stop",
                    projectId: draft.projectId,
                    expectedRev: draft.revision,
                    payload: ["source": .string("notification")]
                )
            } catch {
                lastRejection = .invalid
                return .rejected(.invalid)
            }
            return .stopped
        case .approve:
            return await approve(draft)
        }
    }

    func statusLines() -> [String] {
        var lines = [
            NotifyCopy.menuTitle,
            subscriptionActive ? NotifyCopy.subscribed : NotifyCopy.notSubscribed,
            mainWindowOpen ? NotifyCopy.windowOpen : NotifyCopy.windowClosed,
            "\(NotifyCopy.pendingPrefix): \(pendingApprovalIDs.count)",
        ]
        if let lastRejection {
            let copy = NotifyCopy.rejection(lastRejection)
            lines.append(copy.happened)
            lines.append(copy.preserved)
            lines.append(copy.next)
        }
        return lines
    }

    static func classify(_ event: Event) -> NotifyCategory? {
        let kind = event.kind
        let state = event.payload?["state"]?.stringValue
        if state == "failed" || kind.hasSuffix(".failed") || kind.hasPrefix("policy.deny") || kind == "policy.denied" {
            return .failure
        }
        if kind == "plan.proposed" || kind == "approval.requested" || kind.hasPrefix("policy.ask") {
            return .approval
        }
        if kind == "step.completed" || kind == "step.reviewed" || kind == "run.completed" || kind == "task.done" {
            return .result
        }
        return nil
    }

    private func approve(_ draft: NotificationDraft) async -> NotifyActionOutcome {
        guard draft.category == .approval, !approvalConsumed.contains(draft.id) else {
            lastRejection = .invalid
            return .rejected(.invalid)
        }
        // Touch ID is an await. The plan can expire while the sensor is waiting, so the
        // clock is read again after it returns and that later instant is what gets signed.
        if clock.unix() >= draft.expiresAt {
            lastRejection = .expired
            return .rejected(.expired)
        }
        let biometricOK = await biometric.evaluate(reason: NotifyCopy.touchIDReason)
        let now = clock.unix()
        if now >= draft.expiresAt {
            lastRejection = .expired
            return .rejected(.expired)
        }
        guard biometricOK else {
            lastRejection = .biometricRequired
            return .rejected(.biometricRequired)
        }
        let proof: ApprovalProof
        do {
            proof = try signer.sign(
                planDigest: draft.planDigest,
                revision: draft.revision,
                expiresAt: draft.expiresAt,
                now: now,
                biometric: true,
                context: biometric.authenticationContext
            )
        } catch let error as ApprovalVerifyError {
            lastRejection = error
            return .rejected(error)
        } catch {
            lastRejection = .invalid
            return .rejected(.invalid)
        }
        let verified = signer.verify(
            proof: proof,
            expectedDigest: draft.planDigest,
            expectedRevision: draft.revision,
            now: now
        )
        switch verified {
        case .failure(let error):
            lastRejection = error
            return .rejected(error)
        case .success:
            do {
                try await commands.send(
                    method: "plan.approve",
                    projectId: draft.projectId,
                    expectedRev: draft.revision,
                    payload: proof.commandPayload
                )
            } catch {
                lastRejection = .invalid
                return .rejected(.invalid)
            }
            approvalConsumed.insert(draft.id)
            lastRejection = nil
            refreshMenu()
            return .approved(proof)
        }
    }

    private func refreshMenu() {
        guard statusMounted else { return }
        statusItem.update(menu: makeMenu())
    }

    private func makeMenu() -> NSMenu {
        let menu = NSMenu()
        menu.userInterfaceLayoutDirection = .rightToLeft
        let title = NSMenuItem(title: NotifyCopy.menuTooltip, action: nil, keyEquivalent: "")
        title.isEnabled = false
        menu.addItem(title)
        for line in statusLines().dropFirst() {
            let item = NSMenuItem(title: line, action: nil, keyEquivalent: "")
            item.isEnabled = false
            menu.addItem(item)
        }
        if !pendingApprovalIDs.isEmpty {
            menu.addItem(.separator())
        }
        for identifier in pendingApprovalIDs {
            guard let draft = records[identifier] else { continue }
            let row = NSMenuItem(title: NotifyBidi.isolateLTR(draft.entity), action: nil, keyEquivalent: "")
            let submenu = NSMenu()
            submenu.userInterfaceLayoutDirection = .rightToLeft
            for action in draft.actions {
                let item = NSMenuItem(title: action.hebrewTitle, action: nil, keyEquivalent: "")
                item.representedObject = NotifyMenuAction(identifier: identifier, action: action)
                item.target = NotifyMenuTarget.shared
                item.action = #selector(NotifyMenuTarget.perform(_:))
                submenu.addItem(item)
            }
            row.submenu = submenu
            menu.addItem(row)
        }
        return menu
    }

    private static func title(for category: NotifyCategory) -> String {
        switch category {
        case .approval: return NotifyCopy.approvalTitle
        case .result: return NotifyCopy.resultTitle
        case .failure: return NotifyCopy.failureTitle
        }
    }

    private static func body(for category: NotifyCategory, entity: String) -> String {
        switch category {
        case .approval: return NotifyCopy.approvalBody(entity: entity)
        case .result: return NotifyCopy.resultBody(entity: entity)
        case .failure: return NotifyCopy.failureBody(entity: entity)
        }
    }
}

/// Carries the notification id through `NSMenuItem.representedObject`.
final class NotifyMenuAction: NSObject {
    let identifier: String
    let action: NotifyActionKind

    init(identifier: String, action: NotifyActionKind) {
        self.identifier = identifier
        self.action = action
    }
}

@MainActor
final class NotifyMenuTarget: NSObject {
    static let shared = NotifyMenuTarget()
    weak var helper: MenuBarHelper?

    @objc func perform(_ sender: NSMenuItem) {
        guard let carried = sender.representedObject as? NotifyMenuAction, let helper else { return }
        Task { @MainActor in
            _ = await helper.perform(carried.action, notificationID: carried.identifier)
        }
    }
}

enum MenuBarLaunch {
    static let flag = "--knobler-menu-bar"

    static func runsAsMenuBarOnly(arguments: [String]) -> Bool {
        arguments.contains(flag)
    }
}

enum NotifyEventFactory {
    static func make(
        seq: UInt64,
        kind: String,
        entity: String = "plan-1",
        projectId: String = "demo",
        rev: UInt64? = nil,
        payload: JSONObject? = nil
    ) -> Event {
        Event(
            seq: seq,
            project_id: projectId,
            entity: entity,
            rev: rev ?? seq,
            kind: kind,
            at: "2026-12-06T00:00:00Z",
            causation_op_id: "notify-\(seq)",
            prev_hash: "",
            payload: payload
        )
    }
}
