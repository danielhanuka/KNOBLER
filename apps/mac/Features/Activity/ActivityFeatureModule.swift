import SwiftUI
import KnoblerKit

/// Hebrew text owned by the Activity module (no bidi control characters; Latin identifiers are isolated by layout).
public enum ActivityStrings {
    public static let title = "פעילות"
    public static let subtitle = "פעילות סוכנים, גרף משימות (DAG), אישורים, לוח Kanban וציר זמן."
    public static let tabActivity = "פעילות"
    public static let tabGraph = "גרף"
    public static let tabApprovals = "אישורים"
    public static let tabBoard = "לוח"
    public static let tabTimeline = "ציר זמן"
    public static let run = "ריצה"
    public static let forkOf = "מפוצלת מ־"
    public static let noActivity = "אין עדיין פעילות להצגה."
    public static let noApprovals = "אין אישורים ממתינים."
    public static let approve = "אשר"
    public static let deny = "דחה"
    public static let rewind = "החזר לשלב"
    public static let fork = "פצל משלב"
    public static let forkInstruction = "הוראה חדשה"
    public static let forkProvider = "ספק"
    public static let forkModel = "מודל"
    public static let forkConfirm = "צור ריצה מפוצלת"
    public static let cancel = "ביטול"
    public static let tokens = "אסימונים"
    public static let quota = "מכסה"
    public static let reworkLabel = "תיקונים"
    public static let inherited = "מצב שנשמר"
    public static let preserved = "הריצה המקורית נשמרת ללא שינוי."

    public static func lane(_ lane: ActivityLane) -> String {
        switch lane {
        case .queued: return "בתור"
        case .running: return "רץ"
        case .needsApproval: return "ממתין לאישור"
        case .done: return "הושלם"
        case .failed: return "נכשל"
        case .rewound: return "הוחזר לאחור"
        }
    }

    public static func laneSymbol(_ lane: ActivityLane) -> String {
        switch lane {
        case .queued: return "clock"
        case .running: return "play.circle"
        case .needsApproval: return "hand.raised"
        case .done: return "checkmark.circle"
        case .failed: return "xmark.octagon"
        case .rewound: return "arrow.uturn.backward.circle"
        }
    }

    public static func percent(_ share: Double) -> String {
        "\(Int((share * 100).rounded()))%"
    }
}

public struct ActivityFeatureModule: KnoblerFeatureModule {
    public let id = "activity"
    public let titleHebrew = ActivityStrings.title
    public let subtitleHebrew = ActivityStrings.subtitle
    public let systemImage = "list.bullet.rectangle.portrait"
    public let shortcutDigit: Character? = "7"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = false
    public let availability: FeatureAvailability = .active
    private let store: ActivityStore

    @MainActor
    public init(store: ActivityStore? = nil) {
        self.store = store ?? ActivityStore()
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(ActivityFeatureView(store: store, controller: context.controller))
    }
}

public enum ActivityTab: String, CaseIterable, Identifiable {
    case activity, graph, approvals, board, timeline
    public var id: String { rawValue }
    var title: String {
        switch self {
        case .activity: return ActivityStrings.tabActivity
        case .graph: return ActivityStrings.tabGraph
        case .approvals: return ActivityStrings.tabApprovals
        case .board: return ActivityStrings.tabBoard
        case .timeline: return ActivityStrings.tabTimeline
        }
    }
}

/// View-local UI state. `@State` needs the SwiftUI macro plugin, which Command Line Tools builds lack.
@MainActor
final class ActivityUIState: ObservableObject {
    @Published var tab: ActivityTab = .activity
    @Published var forkTarget: ActivityStep?
}

@MainActor
public struct ActivityFeatureView: View {
    @ObservedObject var store: ActivityStore
    @ObservedObject var controller: ManagerController
    @StateObject private var ui = ActivityUIState()

    public init(store: ActivityStore, controller: ManagerController) {
        self.store = store
        self.controller = controller
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label(ActivityStrings.title, systemImage: "list.bullet.rectangle.portrait").font(.title2.bold())
                Spacer()
                Picker("", selection: $ui.tab) {
                    ForEach(ActivityTab.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented).frame(maxWidth: 420)
            }
            if let notice = controller.state.expiredApproval {
                ExpiredApprovalCard(notice: notice, controller: controller)
            } else if let error = store.commandError {
                HebrewErrorBanner(error: error) { store.clearError() }
            }
            if ui.tab == .approvals {
                ActivityApprovalsView(store: store, controller: controller)
            } else {
                ActivityTabContent(store: store, tab: ui.tab) { ui.forkTarget = $0 }
            }
        }
        .padding(16)
        .onAppear { syncProject() }
        .onChange(of: controller.state.lastSeq) { _, _ in syncProject() }
        .onChange(of: controller.state.activeProject?.id) { _, _ in syncProject() }
        .sheet(item: $ui.forkTarget) { step in
            ActivityForkSheet(step: step, store: store)
        }
    }

    private func syncProject() {
        store.showProject(controller.state.activeProject?.id, history: controller.state.history)
    }
}

/// Renders one tab from the shared store. Separated so tests and previews can build it without a controller.
@MainActor
public struct ActivityTabContent: View {
    @ObservedObject var store: ActivityStore
    let tab: ActivityTab
    let onFork: (ActivityStep) -> Void

    public init(store: ActivityStore, tab: ActivityTab, onFork: @escaping (ActivityStep) -> Void) {
        self.store = store
        self.tab = tab
        self.onFork = onFork
    }

    public var body: some View {
        if store.projection.runs.isEmpty && store.projection.approvals.isEmpty {
            Text(ActivityStrings.noActivity).foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        } else {
            switch tab {
            case .activity: ActivityListView(store: store)
            case .graph: ActivityGraphView(store: store)
            case .approvals: ActivityApprovalsView(store: store, controller: nil)
            case .board: ActivityBoardView(store: store)
            case .timeline: ActivityTimelineView(store: store, onFork: onFork)
            }
        }
    }
}

struct LaneBadge: View {
    let lane: ActivityLane
    var body: some View {
        Label(ActivityStrings.lane(lane), systemImage: ActivityStrings.laneSymbol(lane))
            .font(.caption.bold())
            .foregroundStyle(lane == .failed ? Color.red : lane == .done ? Color.green : lane == .rewound ? Color.gray : Color.accentColor)
    }
}

struct LTR: ViewModifier {
    func body(content: Content) -> some View { content.environment(\.layoutDirection, .leftToRight) }
}

struct ActivityRunHeader: View {
    let run: ActivityRun
    let totals: ActivityTotals
    var body: some View {
        HStack(spacing: 8) {
            Text(ActivityStrings.run).bold()
            Text(run.id).font(.body.monospaced()).modifier(LTR())
            if let parent = run.parentRunID {
                Text(ActivityStrings.forkOf)
                Text(parent).font(.body.monospaced()).modifier(LTR())
            }
            if let state = TaskState(rawValue: run.state) {
                Text(HebrewCatalog.label(for: state))
            }
            Spacer()
            Text("\(ActivityStrings.tokens) \(totals.tokens) · \(ActivityStrings.quota) \(ActivityStrings.percent(totals.quotaShare)) · \(ActivityStrings.reworkLabel) \(totals.rework)")
                .font(.caption.monospaced()).foregroundStyle(.secondary)
        }
    }
}

struct ActivityListView: View {
    @ObservedObject var store: ActivityStore
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                ForEach(store.projection.runs) { run in
                    ActivityRunHeader(run: run, totals: store.projection.totals(forRun: run.id))
                    ForEach(store.projection.steps(inRun: run.id)) { step in
                        HStack {
                            LaneBadge(lane: step.lane)
                            Text(step.title)
                            Text(step.provider).font(.caption.monospaced()).foregroundStyle(.secondary).modifier(LTR())
                            Spacer()
                        }
                        .accessibilityIdentifier("activity-step-\(step.key)")
                    }
                    Divider()
                }
            }
        }
    }
}

struct ActivityGraphView: View {
    @ObservedObject var store: ActivityStore
    var body: some View {
        ScrollView([.horizontal, .vertical]) {
            VStack(alignment: .leading, spacing: 18) {
                ForEach(store.projection.runs) { run in
                    ActivityRunHeader(run: run, totals: store.projection.totals(forRun: run.id))
                    let nodes = store.projection.dag(forRun: run.id)
                    let depth = (nodes.map(\.level).max() ?? 0) + 1
                    HStack(alignment: .top, spacing: 28) {
                        ForEach(0..<depth, id: \.self) { level in
                            VStack(alignment: .leading, spacing: 10) {
                                ForEach(nodes.filter { $0.level == level }, id: \.key) { node in
                                    if let step = store.projection.step(node.key) {
                                        VStack(alignment: .leading, spacing: 4) {
                                            Text(step.title).bold()
                                            LaneBadge(lane: node.lane)
                                            if !step.dependsOn.isEmpty {
                                                Text("← " + step.dependsOn.joined(separator: ", "))
                                                    .font(.caption2.monospaced()).modifier(LTR())
                                            }
                                        }
                                        .padding(8)
                                        .background(RoundedRectangle(cornerRadius: 8).stroke(Color.secondary))
                                        .accessibilityIdentifier("dag-node-\(node.key)")
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

struct ActivityApprovalsView: View {
    @ObservedObject var store: ActivityStore
    let controller: ManagerController?

    var body: some View {
        let pending = store.projection.pendingApprovals
        let stopped = controller?.state.stoppedRun != nil
        if pending.isEmpty {
            Text(ActivityStrings.noApprovals).foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        } else {
            VStack(alignment: .leading) {
                if stopped {
                    Text(HebrewCatalog.UI.resumeBeforeApproval).foregroundStyle(.secondary)
                }
                List(pending) { approval in
                    HStack {
                        VStack(alignment: .leading) {
                            Text(approval.summary)
                            Text("\(approval.runID)/\(approval.stepID)").font(.caption.monospaced()).modifier(LTR())
                        }
                        Spacer()
                        Button(ActivityStrings.approve) { answer(approval, approve: true) }
                            .disabled(stopped || controller?.isBusy == true)
                        Button(ActivityStrings.deny) { answer(approval, approve: false) }
                            .disabled(controller?.isBusy == true)
                    }
                    .accessibilityIdentifier("approval-\(approval.id)")
                }
            }
        }
    }

    private func answer(_ approval: ActivityApproval, approve: Bool) {
        Task {
            await store.perform {
                if let controller {
                    store.clearError()
                    do {
                        try await controller.answerAsk(id: approval.id, approve: approve)
                    } catch where controller.state.expiredApproval?.approvalId == approval.id {
                        return
                    }
                } else {
                    try await store.answerApproval(id: approval.id, approve: approve)
                }
            }
        }
    }
}

struct ActivityBoardView: View {
    @ObservedObject var store: ActivityStore
    var body: some View {
        ScrollView(.horizontal) {
            HStack(alignment: .top, spacing: 12) {
                ForEach(store.projection.kanban(), id: \.lane) { column in
                    VStack(alignment: .leading, spacing: 8) {
                        Text("\(ActivityStrings.lane(column.lane)) (\(column.steps.count))").bold()
                        ForEach(column.steps) { step in
                            VStack(alignment: .leading) {
                                Text(step.title)
                                Text(step.key).font(.caption2.monospaced()).modifier(LTR())
                            }
                            .padding(8).frame(maxWidth: .infinity, alignment: .leading)
                            .background(RoundedRectangle(cornerRadius: 6).fill(Color.secondary.opacity(0.15)))
                            .accessibilityIdentifier("kanban-card-\(step.key)")
                        }
                    }
                    .frame(width: 190, alignment: .topLeading)
                }
            }
        }
    }
}

struct ActivityTimelineView: View {
    @ObservedObject var store: ActivityStore
    let onFork: (ActivityStep) -> Void
    var body: some View {
        List(store.projection.timeline) { step in
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text("#\(step.startedSeq)").font(.caption.monospaced()).modifier(LTR())
                    Text(step.title).bold()
                    LaneBadge(lane: step.lane)
                    if step.inherited { Text(ActivityStrings.inherited).font(.caption).foregroundStyle(.secondary) }
                    Spacer()
                    Button(ActivityStrings.rewind) {
                        Task { await store.perform { try await store.rewind(stepKey: step.key) } }
                    }
                    Button(ActivityStrings.fork) { onFork(step) }
                }
                Text("\(step.runID) · \(step.provider) \(step.model) · \(step.startedAt) · \(step.durationMs.map { "\($0)ms" } ?? "-") · \(ActivityStrings.tokens) \(step.tokens) · \(ActivityStrings.quota) \(ActivityStrings.percent(step.quotaShare)) · \(ActivityStrings.reworkLabel) \(step.rework)")
                    .font(.caption.monospaced()).foregroundStyle(.secondary).modifier(LTR())
            }
            .accessibilityIdentifier("timeline-row-\(step.key)")
        }
    }
}

@MainActor
final class ForkFormState: ObservableObject {
    @Published var instruction = ""
    @Published var provider = ""
    @Published var model = ""
}

struct ActivityForkSheet: View {
    let step: ActivityStep
    @ObservedObject var store: ActivityStore
    @Environment(\.dismiss) private var dismiss
    @StateObject private var form = ForkFormState()

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(ActivityStrings.fork).font(.title3.bold())
            Text(ActivityStrings.preserved).foregroundStyle(.secondary)
            if let error = store.commandError {
                HebrewErrorBanner(error: error) { store.clearError() }
            }
            TextField(ActivityStrings.forkInstruction, text: $form.instruction)
            TextField(ActivityStrings.forkProvider, text: $form.provider).modifier(LTR())
            TextField(ActivityStrings.forkModel, text: $form.model).modifier(LTR())
            HStack {
                Button(ActivityStrings.cancel) { dismiss() }
                Spacer()
                Button(ActivityStrings.forkConfirm) {
                    let changes = ActivityForkChanges(
                        instruction: form.instruction.isEmpty ? nil : form.instruction,
                        provider: form.provider.isEmpty ? nil : form.provider,
                        model: form.model.isEmpty ? nil : form.model)
                    Task {
                        await store.perform { try await store.fork(stepKey: step.key, changes: changes) }
                        if store.commandError == nil { dismiss() }
                    }
                }
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(20).frame(minWidth: 380)
    }
}
