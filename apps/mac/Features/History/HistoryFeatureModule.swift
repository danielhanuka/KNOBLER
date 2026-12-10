import SwiftUI
import KnoblerKit

public struct HistoryFeatureModule: KnoblerFeatureModule {
    public let id = "history"
    public let titleHebrew = HebrewCatalog.UI.history
    public let subtitleHebrew = "יומן אירועים כרונולוגי ושיחות שמורות עם חיפוש בעברית."
    public let systemImage = "clock.arrow.circlepath"
    public let shortcutDigit: Character? = "3"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = false
    public let availability: FeatureAvailability = .active

    public init() {}

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(HistoryFeatureView(controller: context.controller))
    }
}

@MainActor
public struct HistoryFeatureView: View {
    @ObservedObject public var controller: ManagerController

    public init(controller: ManagerController) {
        self.controller = controller
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Label(HebrewCatalog.UI.history, systemImage: "clock.arrow.circlepath")
                    .font(.title2.bold())
                Spacer(minLength: 8)
                Text("\(HebrewCatalog.UI.sequenceLabel): \(controller.state.lastSeq) · \(HebrewCatalog.UI.revisionLabel): \(controller.state.currentRev)")
                    .font(.caption.monospaced())
                    .foregroundStyle(.secondary)
            }

            TextField(HebrewCatalog.UI.searchHistory, text: $controller.historySearchQuery)
                .textFieldStyle(.roundedBorder)
                .accessibilityLabel(HebrewCatalog.UI.searchHistory)

            if controller.filteredHistory.isEmpty {
                Text(HebrewCatalog.UI.noHistoryYet)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            } else {
                List(controller.filteredHistory) { event in
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: 8) {
                            Text("#\(event.seq)")
                                .font(.caption.monospaced().bold())
                                .environment(\.layoutDirection, .leftToRight)
                            Text(event.kind)
                                .font(.subheadline.monospaced())
                                .environment(\.layoutDirection, .leftToRight)
                            Spacer(minLength: 8)
                            Text(event.at)
                                .font(.caption.monospaced())
                                .foregroundStyle(.secondary)
                                .environment(\.layoutDirection, .leftToRight)
                        }
                        if let text = event.payload?["text"]?.stringValue {
                            Text(text)
                                .font(.body)
                                .textSelection(.enabled)
                        } else if let worker = event.payload?["worker"]?.stringValue {
                            HStack(spacing: 6) {
                                Text(HebrewCatalog.UI.workerStepCompleted)
                                Text(worker)
                                    .font(.subheadline.monospaced())
                                    .environment(\.layoutDirection, .leftToRight)
                            }
                            .foregroundStyle(.secondary)
                        } else if event.kind == "step.reviewed" {
                            Text(HebrewCatalog.UI.reviewCompleted)
                                .foregroundStyle(.secondary)
                        } else if event.kind == "run.stopped" {
                            Text(HebrewCatalog.UI.workPreservedNotice)
                                .foregroundStyle(.orange)
                        }
                    }
                    .padding(.vertical, 4)
                }
            }
        }
        .padding(16)
    }
}
