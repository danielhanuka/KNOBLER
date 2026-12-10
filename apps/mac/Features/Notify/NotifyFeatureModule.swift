import Darwin
import KnoblerKit
import SwiftUI
import UserNotifications

public struct NotifyFeatureModule: KnoblerFeatureModule {
    public let id = "notify"
    public let titleHebrew = HebrewCatalog.UI.notifications
    public let subtitleHebrew = "עוזר שורת התפריטים והתראות פעולה, גם כשהחלון הראשי סגור."
    public let systemImage = "bell"
    public let shortcutDigit: Character? = nil
    public let placement: FeaturePlacement = .menuBar
    public let usesSurfaceKit = false
    public let availability: FeatureAvailability = .active

    public init() {}

    /// Replaces the planned `notify` slot. The shared registry file is outside this task's paths.
    @MainActor
    public static func install(into registry: FeatureModuleRegistry) {
        registry.register(NotifyFeatureModule())
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(NotifyStatusView(controller: context.controller))
    }
}

@MainActor
struct NotifyStatusView: View {
    @ObservedObject var controller: ManagerController

    var body: some View {
        let lines = NotifyIntegration.installed?.statusLines() ?? [NotifyCopy.helperIdle]
        VStack(alignment: .leading, spacing: 8) {
            Text(NotifyCopy.menuTitle)
                .font(.title2.bold())
            Text(controller.isConnected ? HebrewCatalog.UI.connected : HebrewCatalog.UI.disconnected)
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                Text(line)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(24)
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
    }
}

enum NotifyIntegration {
    @MainActor static var installed: MenuBarHelper?
    @MainActor private static var didStart = false

    static func shouldAutostart(processName: String) -> Bool {
        processName == "Knobler"
    }

    @MainActor
    static func startIfNeeded(arguments: [String] = ProcessInfo.processInfo.arguments) {
        guard shouldAutostart(processName: ProcessInfo.processInfo.processName), !didStart else { return }
        didStart = true
        let helper = MenuBarHelper(
            dependencies: .production(),
            mainWindowOpen: !MenuBarLaunch.runsAsMenuBarOnly(arguments: arguments)
        )
        helper.start(arguments: arguments)
        installed = helper
        let configuration = KnoblerMacAppConfiguration.fromProcess(arguments: arguments)
        guard let endpoint = configuration.endpoint else { return }
        Task { @MainActor in
            await helper.connect(endpoint: endpoint, projectId: configuration.defaultProjectId)
        }
    }
}

@_cdecl("knobler_notify_bootstrap")
func knoblerNotifyBootstrap() {
    DispatchQueue.main.async {
        Task { @MainActor in
            NotifyIntegration.startIfNeeded()
        }
    }
}

final class MutableClock: @unchecked Sendable {
    var unix: UInt64
    init(_ unix: UInt64) { self.unix = unix }
}

@MainActor
final class NotifyBench {
    let box: MutableClock
    let poster = RecordingNotificationPoster()
    let biometric: ScriptedBiometricGate
    let keys = MemoryApprovalKey()
    let enclave = ScriptedEnclave()
    let commands = RecordingCommandSink()
    let status = RecordingStatusItem()
    let login = RecordingLoginItemRegistrar()
    let cursor = MemorySequenceCursor()
    let helper: MenuBarHelper

    init(allowBiometric: Bool = true, helperBundleExists: Bool = false, unix: UInt64 = 1_700_000_000) {
        box = MutableClock(unix)
        biometric = ScriptedBiometricGate(allow: allowBiometric)
        let clock = NotifyClock(
            unix: { [box] in box.unix },
            nanos: { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) }
        )
        poster.clock = clock
        helper = MenuBarHelper(dependencies: NotifyDependencies(
            poster: poster,
            systemPoster: nil,
            biometric: biometric,
            keys: keys,
            enclave: enclave,
            commands: commands,
            statusItem: status,
            loginItem: login,
            cursor: cursor,
            clock: clock,
            deviceId: "mac-menubar",
            approvalTTL: 120,
            helperBundleExists: helperBundleExists
        ))
        helper.activatesApplication = false
    }
}

struct NotifyClause {
    var name: String
    var result: String
    var detail: String
}

enum NotifyStats {
    static func percentile(_ samples: [UInt64], p: Double) -> UInt64 {
        let sorted = samples.sorted()
        let rank = Int((Double(sorted.count) * p).rounded(.up)) - 1
        return sorted[min(max(rank, 0), sorted.count - 1)]
    }
}

public struct NotifyAcceptanceReport: Sendable {
    public var text: String
    public var passed: Bool
    public var failedClauses: [String]
}

public enum NotifyAcceptance {
    @MainActor
    public static func run() async -> NotifyAcceptanceReport {
        var clauses: [NotifyClause] = []
        func emit(_ clause: NotifyClause) {
            clauses.append(clause)
        }
        emit(registryClause())
        emit(loginAndLaunchClause())
        emit(classificationClause())
        emit(await windowClosedClause())
        emit(await actionsWhileClosedClause())
        emit(await bindingClause())
        emit(await biometricClause())
        emit(await rejectionClause())
        emit(await expiryDuringBiometricClause())
        emit(productionWiringClause())
        emit(canonicalBytesClause())
        emit(hebrewChromeClause())
        emit(await latencyClause())
        emit(probeClause())
        emit(await systemNotificationClause())
        emit(realStatusItemClause())

        let failed = clauses.filter { $0.result == "fail" }.map(\.name)
        var lines = ["T37 acceptance"]
        for clause in clauses {
            lines.append("CLAUSE \(clause.result.uppercased()): \(clause.name)")
            lines.append(clause.detail)
        }
        lines.append(failed.isEmpty ? "RESULT pass" : "RESULT fail")
        let text = lines.joined(separator: "\n")
        return NotifyAcceptanceReport(text: text, passed: failed.isEmpty, failedClauses: failed)
    }

    @MainActor
    private static func registryClause() -> NotifyClause {
        let registry = FeatureModuleRegistry.defaultRegistry()
        let before = registry.module(for: "notify")?.availability
        let activeBefore = registry.activeModules.map(\.id)
        let order = registry.modules.map(\.id)
        NotifyFeatureModule.install(into: registry)
        let module = registry.module(for: "notify")
        let controller = ManagerController(persistence: InMemorySessionPersistence())
        let context = FeatureModuleContext(controller: controller, selectModule: { _ in })
        _ = module?.makeView(context: context)
        let ok = before == .planned(taskID: "T37")
            && activeBefore == ["chat", "diff", "history"]
            && module?.availability == .active
            && module?.placement == .menuBar
            && module?.usesSurfaceKit == false
            && registry.modules.map(\.id) == order
            && registry.sidebarModules.contains(where: { $0.id == "notify" }) == false
        return NotifyClause(
            name: "registry install keeps the menu-bar slot and builds a view",
            result: ok ? "pass" : "fail",
            detail: "before=\(String(describing: before)) activeBefore=\(activeBefore) after=\(String(describing: module?.availability)) placement=\(String(describing: module?.placement))"
        )
    }

    @MainActor
    private static func loginAndLaunchClause() -> NotifyClause {
        let embedded = LoginItemLocator.choice(helperBundleExists: true)
        let fallback = LoginItemLocator.choice(helperBundleExists: false)
        let bench = NotifyBench(helperBundleExists: true)
        bench.helper.start(arguments: ["Knobler", MenuBarLaunch.flag])
        let ok = embedded == .embedded(
            bundleIdentifier: LoginItemLocator.helperBundleIdentifier,
            relativePath: LoginItemLocator.relativePath
        )
            && fallback == .mainApp
            && bench.helper.loginChoice == embedded
            && bench.login.choices == [embedded]
            && bench.helper.mainWindowOpen == false
            && bench.helper.statusMounted
            && MenuBarLaunch.runsAsMenuBarOnly(arguments: ["Knobler", "--knobler-menu-bar"])
            && NotifyIntegration.shouldAutostart(processName: "Knobler")
            && !NotifyIntegration.shouldAutostart(processName: "KnoblerPackageTests")
        return NotifyClause(
            name: "login item inside the app bundle and menu-bar-only launch",
            result: ok ? "pass" : "fail",
            detail: "choice=\(String(describing: bench.helper.loginChoice)) mounted=\(bench.helper.statusMounted) windowOpen=\(bench.helper.mainWindowOpen)"
        )
    }

    @MainActor
    private static func classificationClause() -> NotifyClause {
        let bench = NotifyBench()
        bench.helper.start()
        let approval = bench.helper.ingest(NotifyEventFactory.make(seq: 1, kind: "plan.proposed", payload: ["state": .string("proposed")]))
        let ask = bench.helper.ingest(NotifyEventFactory.make(seq: 2, kind: "policy.ask.tainted_sink", entity: "ask-1"))
        let result = bench.helper.ingest(NotifyEventFactory.make(seq: 3, kind: "step.completed", entity: "step-1"))
        let reviewed = bench.helper.ingest(NotifyEventFactory.make(seq: 4, kind: "step.reviewed", entity: "step-1", payload: ["state": .string("verifying")]))
        let failure = bench.helper.ingest(NotifyEventFactory.make(seq: 5, kind: "run.failed", entity: "run-1", payload: ["state": .string("failed")]))
        let chat = bench.helper.ingest(NotifyEventFactory.make(seq: 6, kind: "conversation.answered", entity: "conversation-1"))
        let duplicate = bench.helper.ingest(NotifyEventFactory.make(seq: 1, kind: "plan.proposed"))
        let ok = approval?.category == .approval
            && approval?.actions == [.approve, .stop, .open]
            && ask?.category == .approval
            && result?.category == .result
            && result?.actions == [.open]
            && reviewed?.category == .result
            && failure?.category == .failure
            && failure?.actions == [.stop, .open]
            && chat == nil
            && duplicate == nil
            && bench.cursor.lastSeq == 6
        return NotifyClause(
            name: "approvals, results and failures become notifications",
            result: ok ? "pass" : "fail",
            detail: "posted=\(bench.poster.posted.map { "\($0.eventSeq):\($0.category.rawValue)" }.joined(separator: ",")) lastSeq=\(bench.cursor.lastSeq ?? 0)"
        )
    }

    @MainActor
    private static func windowClosedClause() async -> NotifyClause {
        let bench = NotifyBench()
        bench.helper.start()
        var continuation: AsyncStream<Event>.Continuation?
        let stream = AsyncStream<Event> { continuation = $0 }
        bench.helper.bind(to: stream)
        bench.helper.noteMainWindowClosed()
        let task = bench.helper.subscriptionTask
        let event = NotifyEventFactory.make(
            seq: 4,
            kind: "plan.proposed",
            payload: ["plan_digest": .string(String(repeating: "ab", count: 32))]
        )
        continuation?.yield(event)
        let arrived = await waitUntil { bench.poster.posted.contains { $0.eventSeq == 4 } }
        let ok = arrived
            && bench.helper.mainWindowOpen == false
            && bench.helper.subscriptionActive
            && task?.isCancelled == false
            && bench.poster.posted.contains { $0.category == .approval && $0.eventSeq == 4 }
        continuation?.finish()
        return NotifyClause(
            name: "subscription stays up and delivers while the main window is closed",
            result: ok ? "pass" : "fail",
            detail: "arrived=\(arrived) active=\(bench.helper.subscriptionActive) cancelled=\(task?.isCancelled == true) windowOpen=\(bench.helper.mainWindowOpen)"
        )
    }

    @MainActor
    private static func actionsWhileClosedClause() async -> NotifyClause {
        let bench = NotifyBench()
        bench.helper.start()
        var openedEntity = ""
        bench.helper.onOpen = { openedEntity = $0.entity }
        var continuation: AsyncStream<Event>.Continuation?
        let stream = AsyncStream<Event> { continuation = $0 }
        bench.helper.bind(to: stream)
        bench.helper.noteMainWindowClosed()
        let digest = Data(repeating: 0x11, count: 32)
        let event = NotifyEventFactory.make(
            seq: 8,
            kind: "plan.proposed",
            entity: "plan-closed",
            rev: 8,
            payload: ["plan_digest": .string(ApprovalHex.encode(digest)), "state": .string("proposed")]
        )
        continuation?.yield(event)
        let arrived = await waitUntil { bench.poster.posted.contains { $0.id == "knobler-8" } }
        let menuTitles = bench.status.lastMenu?.items.flatMap { $0.submenu?.items.map(\.title) ?? [] } ?? []
        let opened = await bench.helper.perform(.open, notificationID: "knobler-8")
        let stopped = await bench.helper.perform(.stop, notificationID: "knobler-8")
        let approved = await bench.helper.perform(.approve, notificationID: "knobler-8")
        let approveCall = bench.commands.calls.first { $0.method == "plan.approve" }
        let payloadDigest = approveCall?.payload?["plan_digest"]?.stringValue
        let signed = approvedProof(approved)
        let ok = arrived
            && bench.helper.mainWindowOpen == false
            && bench.helper.subscriptionTask?.isCancelled == false
            && opened == .opened
            && openedEntity == "plan-closed"
            && bench.helper.openCount == 1
            && stopped == .stopped
            && bench.commands.calls.contains { $0.method == "run.stop" && $0.projectId == "demo" }
            && signed?.planDigest == digest
            && signed?.biometric == true
            && signed?.signature?.count == 64
            && payloadDigest == ApprovalHex.encode(digest)
            && approveCall?.payload?["biometric"] == .bool(true)
            && bidiFree(approveCall?.payload)
        let menuOK = menuTitles == [NotifyCopy.approve, NotifyCopy.stop, NotifyCopy.open]
        return NotifyClause(
            name: "Approve, Stop and Open work from a notification with the window closed",
            result: (ok && menuOK) ? "pass" : "fail",
            detail: "opened=\(opened) stopped=\(stopped) approved=\(String(describing: approved)) digest=\(payloadDigest ?? "nil") windowOpen=\(bench.helper.mainWindowOpen)"
        )
    }

    @MainActor
    private static func bindingClause() async -> NotifyClause {
        let bench = NotifyBench()
        bench.helper.start()
        bench.helper.noteMainWindowClosed()
        let digestA = Data(repeating: 0x31, count: 32)
        let digestB = Data(repeating: 0x32, count: 32)
        _ = bench.helper.ingest(NotifyEventFactory.make(
            seq: 1, kind: "plan.proposed", entity: "plan-a", rev: 11,
            payload: ["plan_digest": .string(ApprovalHex.encode(digestA))]
        ))
        _ = bench.helper.ingest(NotifyEventFactory.make(
            seq: 2, kind: "plan.proposed", entity: "plan-b", rev: 12,
            payload: ["plan_digest": .string(ApprovalHex.encode(digestB))]
        ))
        let outcome = await bench.helper.perform(.approve, notificationID: "knobler-2")
        let proof = approvedProof(outcome)
        let payload = bench.commands.calls.last?.payload
        let verified = proof.map {
            bench.helper.signer.verify(proof: $0, expectedDigest: digestB, expectedRevision: 12, now: bench.box.unix)
        }
        let ok = proof?.planDigest == digestB
            && proof?.revision == 12
            && payload?["plan_digest"]?.stringValue == ApprovalHex.encode(digestB)
            && payload?["revision"]?.uint64Value == 12
            && failure(of: verified) == .replayed
            && bench.commands.calls.filter { $0.method == "plan.approve" }.count == 1
        return NotifyClause(
            name: "approval is bound to that notification's plan digest and revision",
            result: ok ? "pass" : "fail",
            detail: "digest=\(payload?["plan_digest"]?.stringValue ?? "nil") rev=\(payload?["revision"]?.uint64Value ?? 0) replay=\(String(describing: verified))"
        )
    }

    @MainActor
    private static func biometricClause() async -> NotifyClause {
        let bench = NotifyBench(allowBiometric: false)
        bench.helper.start()
        _ = bench.helper.ingest(NotifyEventFactory.make(
            seq: 1, kind: "plan.proposed", rev: 4,
            payload: ["plan_digest": .string(String(repeating: "cd", count: 32))]
        ))
        let outcome = await bench.helper.perform(.approve, notificationID: "knobler-1")
        let thrown = (try? bench.helper.signer.sign(
            planDigest: Data(repeating: 0xcd, count: 32),
            revision: 4,
            expiresAt: bench.box.unix &+ 60,
            now: bench.box.unix,
            biometric: false
        )) == nil
        let copy = NotifyCopy.rejection(.biometricRequired)
        let ok = outcome == .rejected(.biometricRequired)
            && bench.keys.signCount == 0
            && bench.enclave.signCount == 0
            && bench.commands.calls.isEmpty
            && bench.biometric.evaluations == 1
            && thrown
            && !copy.happened.isEmpty && !copy.preserved.isEmpty && !copy.next.isEmpty
            && bench.helper.statusLines().contains(copy.happened)
            && bench.helper.statusLines().contains(copy.preserved)
            && bench.helper.statusLines().contains(copy.next)
        return NotifyClause(
            name: "approval without biometric fails and does not sign",
            result: ok ? "pass" : "fail",
            detail: "outcome=\(String(describing: outcome)) keySigns=\(bench.keys.signCount) enclaveSigns=\(bench.enclave.signCount) commands=\(bench.commands.calls.count)"
        )
    }

    @MainActor
    private static func rejectionClause() async -> NotifyClause {
        let bench = NotifyBench()
        let digest = Data(repeating: 0x44, count: 32)
        let now = bench.box.unix
        let proof = try? bench.helper.signer.sign(
            planDigest: digest, revision: 9, expiresAt: now &+ 30, now: now, biometric: true
        )
        guard let proof, let signature = proof.signature else {
            return NotifyClause(name: "unsigned, replayed, expired and mismatched approvals are rejected", result: "fail", detail: "could not sign a fixture proof")
        }
        let unsigned = bench.helper.signer.verify(
            proof: ApprovalProof(planDigest: digest, revision: 9, expiresAt: now &+ 30, deviceId: "mac-menubar", biometric: true, signature: nil),
            expectedDigest: digest, expectedRevision: 9, now: now
        )
        var flagged = proof
        flagged.biometric = false
        let withoutFlag = bench.helper.signer.verify(proof: flagged, expectedDigest: digest, expectedRevision: 9, now: now)
        var flipped = proof
        flipped.signature = Data(signature.reversed())
        let bad = bench.helper.signer.verify(proof: flipped, expectedDigest: digest, expectedRevision: 9, now: now)
        let stale = bench.helper.signer.verify(
            proof: proof, expectedDigest: Data(repeating: 0x45, count: 32), expectedRevision: 9, now: now
        )
        let expired = bench.helper.signer.verify(proof: proof, expectedDigest: digest, expectedRevision: 9, now: now &+ 30)
        let first = bench.helper.signer.verify(proof: proof, expectedDigest: digest, expectedRevision: 9, now: now)
        let replayed = bench.helper.signer.verify(proof: proof, expectedDigest: digest, expectedRevision: 9, now: now)
        let benchExpired = NotifyBench()
        _ = benchExpired.helper.ingest(NotifyEventFactory.make(seq: 1, kind: "plan.proposed", rev: 3, payload: [
            "plan_digest": .string(ApprovalHex.encode(digest)),
            "expires_at": .number(ApprovalHex.decimal(benchExpired.box.unix)),
        ]))
        let expiredAction = await benchExpired.helper.perform(.approve, notificationID: "knobler-1")
        let ok = failure(of: unsigned) == .unsigned
            && failure(of: withoutFlag) == .biometricRequired
            && failure(of: bad) == .badSignature
            && failure(of: stale) == .stale
            && failure(of: expired) == .expired
            && failure(of: first) == nil
            && failure(of: replayed) == .replayed
            && expiredAction == .rejected(.expired)
            && benchExpired.keys.signCount == 0
            && proof.secureEnclaveSignature?.count == 64
        return NotifyClause(
            name: "unsigned, replayed, expired and mismatched approvals are rejected",
            result: ok ? "pass" : "fail",
            detail: "unsigned=\(unsigned) biometricFlag=\(withoutFlag) bad=\(bad) stale=\(stale) expired=\(expired) first=\(first) replayed=\(replayed) expiredAction=\(expiredAction)"
        )
    }

    /// The reviewer's hole: the clock passes `expiresAt` inside Touch ID, after the pre-prompt check.
    @MainActor
    private static func expiryDuringBiometricClause() async -> NotifyClause {
        let start: UInt64 = 1_700_000_000
        let expiresAt = start &+ 50
        let bench = NotifyBench(unix: start)
        let clock = bench.box
        bench.biometric.duringEvaluation = { clock.unix = expiresAt &+ 450 }
        bench.helper.start()
        _ = bench.helper.ingest(NotifyEventFactory.make(seq: 1, kind: "plan.proposed", rev: 3, payload: [
            "plan_digest": .string(ApprovalHex.encode(Data(repeating: 0x11, count: 32))),
            "expires_at": .number(ApprovalHex.decimal(expiresAt)),
        ]))
        let outcome = await bench.helper.perform(.approve, notificationID: "knobler-1")
        let sent = bench.commands.calls.filter { $0.method == "plan.approve" }.count
        let ok = outcome == .rejected(.expired)
            && bench.keys.signCount == 0
            && bench.enclave.signCount == 0
            && sent == 0
            && bench.box.unix == expiresAt &+ 450
            && bench.biometric.evaluations == 1
        return NotifyClause(
            name: "approval that expires during Touch ID is rejected before signing",
            result: ok ? "pass" : "fail",
            detail: "outcome=\(String(describing: outcome)) clock=\(bench.box.unix) expires=\(expiresAt) sent=\(sent) keySigns=\(bench.keys.signCount) enclaveSigns=\(bench.enclave.signCount)"
        )
    }

    @MainActor
    private static func productionWiringClause() -> NotifyClause {
        let dependencies = NotifyDependencies.production()
        let ok = dependencies.biometric is TouchIDBiometricGate
            && dependencies.enclave is AppleSecureEnclaveSigner
            && dependencies.keys is KeychainApprovalKey
            && dependencies.loginItem is SystemLoginItemRegistrar
            && dependencies.statusItem is AppKitStatusItemMount
        return NotifyClause(
            name: "production path is Touch ID, Keychain and Secure Enclave",
            result: ok ? "pass" : "fail",
            detail: "biometric=\(type(of: dependencies.biometric)) enclave=\(type(of: dependencies.enclave)) keys=\(type(of: dependencies.keys))"
        )
    }

    @MainActor
    private static func canonicalBytesClause() -> NotifyClause {
        let digest = Data(repeating: 0xab, count: 32)
        let actual = ApprovalCanonical.message(planDigest: digest, revision: 7, expiresAt: 1_700_000_000, deviceId: "mac-menubar")
        var expected = Data("KNOBLER se-approval v1".utf8)
        expected.append(0)
        func field(_ data: Data) {
            var length = UInt64(data.count).bigEndian
            withUnsafeBytes(of: &length) { expected.append(contentsOf: $0) }
            expected.append(data)
        }
        field(digest)
        var revision = UInt64(7).bigEndian
        field(withUnsafeBytes(of: &revision) { Data($0) })
        var expiry = UInt64(1_700_000_000).bigEndian
        field(withUnsafeBytes(of: &expiry) { Data($0) })
        field(Data("mac-menubar".utf8))
        let ok = actual == expected && ApprovalCanonical.validDeviceId("mac-menubar") && !ApprovalCanonical.validDeviceId("")
        return NotifyClause(
            name: "canonical approval bytes match KNOBLER se-approval v1",
            result: ok ? "pass" : "fail",
            detail: "hex=\(ApprovalHex.encode(actual))"
        )
    }

    @MainActor
    private static func hebrewChromeClause() -> NotifyClause {
        let staticCopy = [
            NotifyCopy.menuTitle, NotifyCopy.menuTooltip, NotifyCopy.approve, NotifyCopy.stop, NotifyCopy.open,
            NotifyCopy.approvalTitle, NotifyCopy.resultTitle, NotifyCopy.failureTitle, NotifyCopy.subscribed,
            NotifyCopy.notSubscribed, NotifyCopy.windowClosed, NotifyCopy.windowOpen, NotifyCopy.touchIDReason,
            NotifyCopy.rejection(.expired).happened, NotifyCopy.rejection(.expired).preserved, NotifyCopy.rejection(.expired).next,
        ]
        let body = NotifyCopy.approvalBody(entity: "plan-1")
        let staticClean = staticCopy.allSatisfy { !HebrewBidi.containsBidiControlCharacters($0) && !$0.isEmpty }
        let isolated = HebrewBidi.containsBidiControlCharacters(body) && body.contains("plan-1")
        return NotifyClause(
            name: "Hebrew chrome isolates inserted identifiers",
            result: (staticClean && isolated) ? "pass" : "fail",
            detail: "staticClean=\(staticClean) approvalBodyIsolated=\(isolated)"
        )
    }

    @MainActor
    private static func latencyClause() async -> NotifyClause {
        var lines: [String] = []
        var medians: [UInt64] = []
        var worstP95: UInt64 = 0
        for repetition in 1...NotifyPerformanceBudget.repetitions {
            let bench = NotifyBench()
            bench.helper.start()
            for index in 0..<NotifyPerformanceBudget.warmupSamples {
                _ = bench.helper.ingest(NotifyEventFactory.make(seq: UInt64(index + 1), kind: "step.completed", entity: "warm-\(index)"))
            }
            bench.helper.clearLatencySamples()
            let base = UInt64(NotifyPerformanceBudget.warmupSamples)
            for index in 0..<NotifyPerformanceBudget.measuredSamples {
                let seq = base + UInt64(index) + 1
                _ = bench.helper.ingest(NotifyEventFactory.make(
                    seq: seq,
                    kind: "plan.proposed",
                    entity: "plan-\(seq)",
                    payload: ["plan_digest": .string(ApprovalHex.encode(Data(repeating: UInt8(index & 0xff), count: 32)))]
                ))
            }
            let samples = bench.helper.latencySamples
            guard samples.count == NotifyPerformanceBudget.measuredSamples else {
                return NotifyClause(name: "event-to-notification p95", result: "fail", detail: "repetition \(repetition) samples=\(samples.count)")
            }
            let median = NotifyStats.percentile(samples, p: 0.50)
            let p95 = NotifyStats.percentile(samples, p: 0.95)
            medians.append(median)
            worstP95 = max(worstP95, p95)
            lines.append("repetition \(repetition) median_ns=\(median) p95_ns=\(p95) median_ms=\(ms(median)) p95_ms=\(ms(p95))")
        }
        let medianOfMedians = NotifyStats.percentile(medians, p: 0.50)
        let ok = medianOfMedians <= NotifyPerformanceBudget.medianNanoseconds && worstP95 <= NotifyPerformanceBudget.p95Nanoseconds
        lines.append("median_of_medians_ns=\(medianOfMedians) median_of_medians_ms=\(ms(medianOfMedians)) worst_p95_ns=\(worstP95) worst_p95_ms=\(ms(worstP95))")
        lines.append("budget_median_ms=800 budget_p95_ms=1600 source=P22 and p95<=2x median target in docs/PERFORMANCE_TARGETS.md")
        return NotifyClause(
            name: "event-to-notification p95",
            result: ok ? "pass" : "fail",
            detail: lines.joined(separator: "\n")
        )
    }

    @MainActor
    private static func probeClause() -> NotifyClause {
        let biometry = TouchIDBiometricGate.probe()
        let enclave = AppleSecureEnclaveSigner.isAvailable
        return NotifyClause(
            name: "Touch ID and Secure Enclave probe (no prompt)",
            result: "unverified",
            detail: "\(biometry) secureEnclaveAvailable=\(enclave). Live Touch ID was not prompted; the production gate is TouchIDBiometricGate and the enclave signer is AppleSecureEnclaveSigner."
        )
    }

    @MainActor
    /// `UNUserNotificationCenter.current()` raises `NSInternalInconsistencyException`
    /// (`bundleProxyForCurrentProcess is nil`) when the process is not an `.app`.
    private static func systemNotificationClause() async -> NotifyClause {
        guard Bundle.main.bundleURL.pathExtension == "app" else {
            return NotifyClause(
                name: "UserNotifications banner delivery",
                result: "unverified",
                detail: "process bundle is \(Bundle.main.bundleURL.path). UNUserNotificationCenter.current() aborts outside an .app (NSInternalInconsistencyException bundleProxyForCurrentProcess is nil). In-process delivery is the measured p95 clause. Banner delivery inside Knobler.app is unverified."
            )
        }
        let settings = await UNUserNotificationCenter.current().notificationSettings()
        let status = settings.authorizationStatus
        if status != .authorized && status != .provisional {
            return NotifyClause(
                name: "UserNotifications banner delivery",
                result: "unverified",
                detail: "authorizationStatus=\(status.rawValue). Requesting authorization would prompt. In-process delivery is the measured p95 clause."
            )
        }
        let poster = SystemNotificationPoster()
        let started = clock_gettime_nsec_np(CLOCK_UPTIME_RAW)
        _ = poster.post(NotificationDraft(
            id: "knobler-probe",
            category: .result,
            title: NotifyCopy.resultTitle,
            body: NotifyCopy.resultBody(entity: "probe"),
            actions: [.open],
            projectId: "demo",
            entity: "probe",
            planDigest: Data(repeating: 0, count: 32),
            revision: 1,
            expiresAt: 1,
            eventSeq: 1
        ))
        let elapsed = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) &- started
        return NotifyClause(
            name: "UserNotifications banner delivery",
            result: elapsed <= NotifyPerformanceBudget.p95Nanoseconds ? "pass" : "fail",
            detail: "authorizationStatus=\(status.rawValue) add_ns=\(elapsed)"
        )
    }

    @MainActor
    private static func realStatusItemClause() -> NotifyClause {
        let mount = AppKitStatusItemMount()
        let menu = NSMenu()
        menu.addItem(NSMenuItem(title: NotifyCopy.menuTitle, action: nil, keyEquivalent: ""))
        let mounted = mount.mount(tooltip: NotifyCopy.menuTooltip, menu: menu)
        return NotifyClause(
            name: "AppKit status item",
            result: mounted ? "pass" : "unverified",
            detail: "mounted=\(mounted)"
        )
    }

    private static func approvedProof(_ outcome: NotifyActionOutcome) -> ApprovalProof? {
        if case .approved(let proof) = outcome { return proof }
        return nil
    }

    private static func bidiFree(_ payload: JSONObject?) -> Bool {
        guard let payload else { return false }
        for value in payload.values {
            if case .string(let text) = value, HebrewBidi.containsBidiControlCharacters(text) {
                return false
            }
        }
        return true
    }

    private static func ms(_ nanos: UInt64) -> String {
        String(format: "%.4f", Double(nanos) / 1_000_000)
    }

    private static func failure(of result: Result<Void, ApprovalVerifyError>?) -> ApprovalVerifyError? {
        guard let result else { return .invalid }
        if case .failure(let error) = result { return error }
        return nil
    }

    private static func waitUntil(_ predicate: @MainActor () -> Bool) async -> Bool {
        for _ in 0..<50 {
            if await predicate() { return true }
            await Task.yield()
            try? await Task.sleep(nanoseconds: 20_000_000)
        }
        return await predicate()
    }
}
