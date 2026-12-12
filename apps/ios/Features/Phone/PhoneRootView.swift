import SwiftUI
import KnoblerKit

/// iPhone shell: Plan, Diff and Status tabs with a STOP bar above the tab bar on every tab.
/// The whole tree is pinned to Hebrew and right-to-left; layout uses leading/trailing only.
@MainActor
public struct PhoneRootView: View {
    @ObservedObject private var runtime: PhoneRuntime
    @Environment(\.scenePhase) private var scenePhase
    @State private var network = PhoneNetworkMonitor()

    public init(runtime: PhoneRuntime) {
        self.runtime = runtime
    }

    public var body: some View {
        PhoneTabs(runtime: runtime, controller: runtime.controller)
            .environment(\.layoutDirection, .rightToLeft)
            .environment(\.locale, Locale(identifier: "he"))
            .task {
                network.start { await runtime.networkPathReturned() }
                await runtime.connectIfConfigured()
            }
            // After a lock or suspension the connection is gone: come back without a tap.
            .onChange(of: scenePhase) { _, phase in
                if phase == .active { Task { await runtime.sceneBecameActive() } }
            }
    }
}

/// Observes the current controller, which a new pairing replaces.
@MainActor
struct PhoneTabs: View {
    @ObservedObject var runtime: PhoneRuntime
    @ObservedObject var controller: ManagerController

    var body: some View {
        TabView(selection: $runtime.selectedTab) {
            NavigationStack {
                PhonePlanView(controller: controller, isPaired: runtime.pairedMac != nil)
                    .navigationTitle(PhoneCopy.tabPlan)
                    .phoneNavigationBar()
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                PhoneStopBar(controller: controller)
            }
            .tabItem { Label(PhoneCopy.tabPlan, systemImage: "list.bullet.clipboard") }
            .tag(PhoneTab.plan)

            NavigationStack {
                PhoneDiffView(controller: controller)
                    .navigationTitle(PhoneCopy.tabDiff)
                    .phoneNavigationBar()
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                PhoneStopBar(controller: controller)
            }
            .tabItem { Label(PhoneCopy.tabDiff, systemImage: "doc.text.magnifyingglass") }
            .tag(PhoneTab.diff)

            NavigationStack {
                PhoneStatusView(runtime: runtime, controller: controller)
                    .navigationTitle(PhoneCopy.tabStatus)
                    .phoneNavigationBar()
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                PhoneStopBar(controller: controller)
            }
            .tabItem { Label(PhoneCopy.tabStatus, systemImage: "waveform.path.ecg") }
            .tag(PhoneTab.status)

            // The terminal reads daemon PTYs over the paired channel, so it exists only while paired.
            if runtime.showsTerminal {
                NavigationStack {
                    PhoneTerminalTab(runtime: runtime, isConnected: controller.isConnected)
                }
                .tabItem { Label(TerminalCopy.title, systemImage: "terminal") }
                .tag(PhoneTab.terminal)
            }
        }
    }
}

/// Persistent emergency STOP: one tap, no confirmation, because stopping preserves all work.
@MainActor
struct PhoneStopBar: View {
    @ObservedObject var controller: ManagerController

    var body: some View {
        let screen = PhoneScreens.status(state: controller.state, isConnected: controller.isConnected)
        Button(role: .destructive) {
            Task { try? await controller.perform(.emergencyStop) }
        } label: {
            Label(HebrewCatalog.UI.stopFirstUse, systemImage: "stop.circle.fill")
                .font(.headline)
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(.borderedProminent)
        .tint(.red)
        .controlSize(.large)
        .disabled(!screen.canStop)
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .background(.bar)
        .accessibilityIdentifier("stop-button")
    }
}

@MainActor
struct PhonePlanView: View {
    @ObservedObject var controller: ManagerController
    /// A paired phone may approve, reject and stop. Proposing and starting stay on the Mac.
    let isPaired: Bool
    @State private var confirmingApproval = false

    var body: some View {
        let screen = PhoneScreens.plan(state: controller.state, isConnected: controller.isConnected, isBusy: controller.isBusy)
        List {
            Section {
                if screen.isEmpty {
                    Text(HebrewCatalog.UI.noProposalYet).foregroundStyle(.secondary)
                } else {
                    if let label = screen.stateLabel {
                        LabeledContent(HebrewCatalog.UI.proposal) {
                            Text(label).font(.subheadline.bold())
                        }
                    }
                    ForEach(screen.rows, id: \.label) { row in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(row.label).font(.subheadline.bold())
                            Text(row.value)
                                .font(.subheadline.monospaced())
                                .environment(\.layoutDirection, row.isCode ? .leftToRight : .rightToLeft)
                        }
                    }
                }
            } footer: {
                Text("\(HebrewCatalog.UI.revisionLabel) \(screen.revision)")
            }

            Section {
                if !isPaired {
                    Button(HebrewCatalog.UI.proposePlan) {
                        Task { try? await controller.perform(.proposePlan) }
                    }
                    .disabled(!screen.canPropose)
                }

                Button {
                    confirmingApproval = true
                } label: {
                    Label(HebrewCatalog.UI.approve, systemImage: "checkmark.circle.fill")
                }
                .disabled(!screen.canApprove)
                .accessibilityIdentifier("approve-button")

                Button(role: .destructive) {
                    Task { try? await controller.perform(.rejectPlan(reason: PhoneCopy.rejectReason)) }
                } label: {
                    Label(HebrewCatalog.UI.reject, systemImage: "xmark.circle")
                }
                .disabled(!screen.canReject)

                if !isPaired {
                    Button {
                        Task { try? await controller.perform(.startRun) }
                    } label: {
                        Label(HebrewCatalog.UI.startRun, systemImage: "play.fill")
                    }
                    .disabled(!screen.canStart)
                }
            }
        }
        .confirmationDialog(PhoneCopy.approveConfirmTitle, isPresented: $confirmingApproval, titleVisibility: .visible) {
            Button(HebrewCatalog.UI.approve) {
                Task { try? await controller.perform(.approvePlan) }
            }
            Button(PhoneCopy.cancel, role: .cancel) {}
        } message: {
            Text(PhoneCopy.approveConfirmMessage)
        }
    }
}

@MainActor
struct PhoneDiffView: View {
    @ObservedObject var controller: ManagerController

    var body: some View {
        let screen = PhoneScreens.diff(state: controller.state)
        if screen.isEmpty {
            Text(HebrewCatalog.UI.noDiffYet)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            ScrollView([.vertical, .horizontal]) {
                LazyVStack(alignment: .leading, spacing: 2) {
                    if let command = screen.checkCommand, let code = screen.checkExitCode {
                        HStack(spacing: 8) {
                            Text("\(HebrewCatalog.UI.checkCommandLabel):").foregroundStyle(.secondary)
                            Text(command).font(.body.monospaced())
                                .environment(\.layoutDirection, .leftToRight)
                            Text("\(HebrewCatalog.UI.exitCodeLabel): \(code)")
                                .font(.body.monospaced())
                                .foregroundStyle(code == 0 ? .green : .red)
                        }
                        .padding(.bottom, 8)
                    }
                    // Diff text is code: always left-to-right, anchored to the leading edge of the RTL page.
                    ForEach(Array(screen.lines.enumerated()), id: \.offset) { _, line in
                        Text(line.text.isEmpty ? " " : line.text)
                            .font(.callout.monospaced())
                            .foregroundStyle(color(for: line.kind))
                            .environment(\.layoutDirection, .leftToRight)
                    }
                }
                .padding(16)
            }
        }
    }

    private func color(for kind: PhoneDiffLineKind) -> Color {
        switch kind {
        case .added: return .green
        case .removed: return .red
        case .header: return .secondary
        case .context: return .primary
        }
    }
}

@MainActor
struct PhoneStatusView: View {
    @ObservedObject var runtime: PhoneRuntime
    @ObservedObject var controller: ManagerController

    var body: some View {
        let screen = PhoneScreens.status(state: controller.state, isConnected: controller.isConnected)
        List {
            Section(HebrewCatalog.UI.statusSection) {
                HStack(spacing: 8) {
                    Circle()
                        .fill(screen.isConnected ? Color.green : Color.secondary)
                        .frame(width: 8, height: 8)
                    Text(screen.isConnected ? HebrewCatalog.UI.connected : HebrewCatalog.UI.disconnected)
                }
                if runtime.configuration.endpoint == nil && runtime.pairedMac == nil {
                    Text(PhoneCopy.notConfigured).foregroundStyle(.secondary)
                    Text(PhoneCopy.connectHint).font(.footnote).foregroundStyle(.secondary)
                } else if !screen.isConnected {
                    Button(HebrewCatalog.UI.reconnect) {
                        Task { await runtime.connectIfConfigured() }
                    }
                }
                LabeledContent(HebrewCatalog.UI.revisionLabel) { Text("\(screen.revision)").monospacedDigit() }
                LabeledContent(HebrewCatalog.UI.sequenceLabel) { Text("\(screen.sequence)").monospacedDigit() }
            }

            PhonePairingSection(runtime: runtime)

            Section(HebrewCatalog.UI.project) {
                Text(screen.projectName ?? HebrewCatalog.UI.noProjectSelected)
                    .foregroundStyle(screen.projectName == nil ? .secondary : .primary)
            }

            Section(PhoneCopy.runState) {
                if let label = screen.runStateLabel {
                    LabeledContent(PhoneCopy.runState) { Text(label).font(.subheadline.bold()) }
                    LabeledContent(PhoneCopy.stepsLabel) { Text("\(screen.stepCount)").monospacedDigit() }
                } else {
                    Text(PhoneCopy.noRun).foregroundStyle(.secondary)
                }
                if let notice = screen.workPreservedNotice {
                    Label(notice, systemImage: "checkmark.shield")
                }
            }

            if let copy = screen.errorCopy {
                Section(PhoneCopy.lastError) {
                    Text(copy.happened)
                    Text(copy.preserved).foregroundStyle(.secondary)
                    Text(copy.next).foregroundStyle(.secondary)
                    Button(HebrewCatalog.UI.dismissError) {
                        Task { try? await controller.perform(.dismissError) }
                    }
                }
            }
        }
    }
}

extension View {
    /// Inline title with an opaque bar. A large title in the RTL list scrolled under the status bar clock (T19 device run).
    @ViewBuilder
    func phoneNavigationBar() -> some View {
        #if os(iOS)
        self.navigationBarTitleDisplayMode(.inline)
            .toolbarBackground(.visible, for: .navigationBar)
        #else
        self
        #endif
    }
}
