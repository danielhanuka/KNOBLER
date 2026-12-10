import SwiftUI
import KnoblerKit

public struct ChatFeatureModule: KnoblerFeatureModule {
    public let id = "chat"
    public let titleHebrew = HebrewCatalog.UI.conversation
    public let subtitleHebrew = "שיחה בעברית עם המנהל, הצעות תוכנית, אישור ועצירת חירום."
    public let systemImage = "text.bubble"
    public let shortcutDigit: Character? = "1"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = true
    public let availability: FeatureAvailability = .active

    public init() {}

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(ChatFeatureView(context: context))
    }
}

@MainActor
public struct ChatFeatureView: View {
    @ObservedObject private var controller: ManagerController
    private let context: FeatureModuleContext
    @FocusState private var isComposerFocused: Bool

    public init(context: FeatureModuleContext) {
        self.context = context
        self.controller = context.controller
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let error = controller.state.lastError {
                HebrewErrorBanner(error: error) {
                    Task { try? await controller.perform(.dismissError) }
                }
            }

            if let run = controller.state.activeRun, run.state == .stopped, run.workPreserved {
                Label(HebrewCatalog.UI.workPreservedNotice, systemImage: "checkmark.shield")
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Color.orange.opacity(0.14))
                    .clipShape(RoundedRectangle(cornerRadius: 8))
            }

            HStack(spacing: 8) {
                Picker(HebrewCatalog.UI.sessionModel, selection: Binding(
                    get: { controller.selectedSessionModel },
                    set: { model in Task { try? await controller.chooseSessionModel(model) } }
                )) {
                    ForEach(controller.availableSessionModels, id: \.self) { model in
                        Text(model)
                            .environment(\.layoutDirection, .leftToRight)
                            .tag(model)
                    }
                }
                .pickerStyle(.menu)
                .accessibilityLabel(HebrewCatalog.UI.sessionModel)
                if let model = controller.state.activeConversation?.model, model != controller.selectedSessionModel {
                    Text(model)
                        .font(.caption.monospaced())
                        .foregroundStyle(.secondary)
                        .environment(\.layoutDirection, .leftToRight)
                }
                Spacer()
            }

            SurfaceView(
                blocks: controller.currentChatSurfaceBlocks,
                bundleURL: context.surfaceBundleURL,
                bridge: context.surfaceBridge,
                configuration: context.surfaceConfiguration,
                emptyStateHebrew: "טרם נשלחו הודעות בשיחה."
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            NativeProposalAndApprovalCard(controller: controller)

            Divider()

            HStack(alignment: .center, spacing: 8) {
                TextField(HebrewCatalog.UI.chatPlaceholder, text: $controller.draftMessage)
                    .textFieldStyle(.roundedBorder)
                    .focused($isComposerFocused)
                    .onSubmit {
                        Task { try? await controller.perform(.sendDraftMessage) }
                    }
                    .accessibilityLabel(HebrewCatalog.UI.chatPlaceholder)

                Button {
                    Task { try? await controller.perform(.sendDraftMessage) }
                } label: {
                    Label(HebrewCatalog.UI.send, systemImage: "paperplane.fill")
                }
                .buttonStyle(.borderedProminent)
                .disabled(controller.isBusy || controller.draftMessage.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .keyboardShortcut(.return, modifiers: .command)
            }
        }
        .padding(16)
        .onChange(of: controller.composerFocusNonce) { _, _ in
            isComposerFocused = true
        }
    }
}

@MainActor
public struct HebrewErrorBanner: View {
    public let error: LocalizedKCPError
    public let onDismiss: () -> Void

    public init(error: LocalizedKCPError, onDismiss: @escaping () -> Void) {
        self.error = error
        self.onDismiss = onDismiss
    }

    public var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.red)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 4) {
                Text(error.copy.happened).font(.headline)
                Text(error.copy.preserved).font(.subheadline)
                Text(error.copy.next).font(.subheadline).foregroundStyle(.secondary)
            }
            Spacer(minLength: 8)
            Button(HebrewCatalog.UI.dismissError, action: onDismiss)
                .buttonStyle(.bordered)
        }
        .padding(12)
        .background(Color.red.opacity(0.12))
        .clipShape(RoundedRectangle(cornerRadius: 10))
        .accessibilityElement(children: .combine)
    }
}

/// Approvals and STOP remain native SwiftUI controls (never rendered inside WebKit).
@MainActor
public struct NativeProposalAndApprovalCard: View {
    @ObservedObject public var controller: ManagerController

    public init(controller: ManagerController) {
        self.controller = controller
    }

    /// A named run that is running or already done is not started a second time.
    private var runBlocksStart: Bool {
        guard let run = controller.state.activeRun, !run.isImplicit else { return false }
        return run.state == .running || run.state == .done
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Label(HebrewCatalog.UI.proposal, systemImage: "doc.text.fill")
                    .font(.headline)
                if let proposal = controller.state.latestProposal {
                    Text(HebrewCatalog.label(for: proposal.state))
                        .font(.caption.bold())
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Color.accentColor.opacity(0.15))
                        .clipShape(Capsule())
                    HStack(spacing: 4) {
                        Text("\(HebrewCatalog.UI.revisionLabel):")
                            .font(.subheadline.bold())
                        Text(verbatim: String(proposal.rev))
                            .font(.subheadline.monospacedDigit())
                            .environment(\.layoutDirection, .leftToRight)
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityIdentifier("plan-revision")
                }
                Spacer(minLength: 8)
                Button(HebrewCatalog.UI.proposePlan) {
                    Task { try? await controller.perform(.proposePlan) }
                }
                .disabled(!controller.isConnected || controller.isBusy)
            }

            if let proposal = controller.state.latestProposal {
                PlanRowsView(plan: proposal, run: controller.state.activeRun)

                RunStatusView(run: controller.state.activeRun, plan: proposal)

                HStack(spacing: 8) {
                    Button {
                        Task { try? await controller.perform(.approvePlan) }
                    } label: {
                        Label(HebrewCatalog.UI.approve, systemImage: "checkmark.circle.fill")
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(controller.isBusy || proposal.state != .proposed)

                    Button(role: .destructive) {
                        Task { try? await controller.perform(.rejectPlan(reason: "נדחה על ידי הבעלים")) }
                    } label: {
                        Label(HebrewCatalog.UI.reject, systemImage: "xmark.circle")
                    }
                    .disabled(controller.isBusy || proposal.state != .proposed)

                    Button {
                        Task { try? await controller.perform(.startRun) }
                    } label: {
                        Label(HebrewCatalog.UI.startRun, systemImage: "play.fill")
                    }
                    .disabled(controller.isBusy || proposal.state != .approved || runBlocksStart)

                    Spacer(minLength: 8)

                    Button(role: .destructive) {
                        Task { try? await controller.perform(.emergencyStop) }
                    } label: {
                        Label(HebrewCatalog.UI.stopFirstUse, systemImage: "stop.circle.fill")
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(.red)
                    .disabled(!controller.isConnected)
                }
            } else {
                Text(HebrewCatalog.UI.noProposalYet)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(12)
        .background(Color(nsColor: .windowBackgroundColor))
        .overlay(
            RoundedRectangle(cornerRadius: 10)
                .stroke(Color.secondary.opacity(0.25), lineWidth: 1)
        )
        .clipShape(RoundedRectangle(cornerRadius: 10))
    }
}


/// The plan as labeled rows. Each value takes its own paragraph direction (Hebrew goal right to
/// left, path or executor id left to right) and is aligned to the row's start edge.
@MainActor
public struct PlanRowsView: View {
    public let plan: PlanProposal
    public let run: RunRecord?

    public init(plan: PlanProposal, run: RunRecord?) {
        self.plan = plan
        self.run = run
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(PlanRows.rows(for: plan)) { row in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text("\(row.label):")
                        .font(.subheadline.bold())
                        .frame(width: 96, alignment: .leading)
                    VStack(alignment: .leading, spacing: 2) {
                        ForEach(Array(row.values.enumerated()), id: \.offset) { _, value in
                            HStack(spacing: 6) {
                                if let stepId = value.stepId, let progress = run?.progress.first(where: { $0.id == stepId }) {
                                    Image(systemName: StepProgressStyle.symbol(progress.state))
                                        .foregroundStyle(StepProgressStyle.color(progress.state))
                                        .accessibilityLabel(StepProgressStyle.label(progress.state))
                                }
                                Text(verbatim: value.text)
                                    .font(.subheadline)
                                    .environment(\.layoutDirection, value.direction == .rtl ? .rightToLeft : .leftToRight)
                                    .textSelection(.enabled)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                }
            }
        }
        .accessibilityIdentifier("plan-rows")
    }
}

enum StepProgressStyle {
    static func symbol(_ state: StepProgressState) -> String {
        switch state {
        case .running: return "arrow.triangle.2.circlepath"
        case .done: return "checkmark.circle.fill"
        case .failed: return "xmark.octagon.fill"
        }
    }

    static func color(_ state: StepProgressState) -> Color {
        switch state {
        case .running: return .orange
        case .done: return .green
        case .failed: return .red
        }
    }

    static func label(_ state: StepProgressState) -> String {
        switch state {
        case .running: return HebrewCatalog.UI.stepRunning
        case .done: return HebrewCatalog.UI.stepDone
        case .failed: return HebrewCatalog.UI.stepFailed
        }
    }
}

/// Run state and "n of m steps" for the started run; STOP lives in the approval card.
@MainActor
public struct RunStatusView: View {
    public let run: RunRecord?
    public let plan: PlanProposal

    public init(run: RunRecord?, plan: PlanProposal) {
        self.run = run
        self.plan = plan
    }

    public var body: some View {
        HStack(spacing: 8) {
            Text("\(HebrewCatalog.UI.runState):")
                .font(.subheadline.bold())
            if let run {
                Text(HebrewCatalog.label(for: run.state))
                    .font(.caption.bold())
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(Color.accentColor.opacity(0.15))
                    .clipShape(Capsule())
                if !plan.steps.isEmpty {
                    let done = run.progress.filter { $0.state == .done }.count
                    Text(verbatim: "\(done)/\(plan.steps.count)")
                        .font(.subheadline.monospacedDigit())
                        .environment(\.layoutDirection, .leftToRight)
                }
                if let failed = run.progress.first(where: { $0.state == .failed }), let reason = failed.reason {
                    Text(verbatim: reason)
                        .font(.caption.monospaced())
                        .foregroundStyle(.red)
                        .environment(\.layoutDirection, .leftToRight)
                }
                if run.state == .running { ProgressView().controlSize(.small) }
            } else {
                Text(HebrewCatalog.UI.noRunYet).font(.subheadline).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("run-status")
    }
}
