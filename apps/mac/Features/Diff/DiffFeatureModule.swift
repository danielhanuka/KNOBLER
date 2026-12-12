import SwiftUI
import KnoblerKit

public struct DiffFeatureModule: KnoblerFeatureModule {
    public let id = "diff"
    public let titleHebrew = HebrewCatalog.UI.diffFirstUse
    public let subtitleHebrew = "השוואת שינויים ותוצאות בדיקה של ההרצה הנוכחית."
    public let systemImage = "doc.text.magnifyingglass"
    public let shortcutDigit: Character? = "2"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = true
    public let availability: FeatureAvailability = .active

    public init() {}

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(DiffFeatureView(context: context))
    }
}

@MainActor
public struct DiffFeatureView: View {
    @ObservedObject private var controller: ManagerController
    private let context: FeatureModuleContext

    public init(context: FeatureModuleContext) {
        self.context = context
        self.controller = context.controller
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 12) {
                Label(HebrewCatalog.UI.diffFirstUse, systemImage: "doc.text.magnifyingglass")
                    .font(.title2.bold())
                Spacer(minLength: 8)
                if let branch = controller.state.latestDiff?.branch {
                    Text(branch).font(.body.monospaced()).environment(\.layoutDirection, .leftToRight)
                }
                if let diff = controller.state.latestDiff, let check = diff.check {
                    HStack(spacing: 8) {
                        Text("\(HebrewCatalog.UI.checkCommandLabel):")
                            .foregroundStyle(.secondary)
                        Text(check.command)
                            .font(.body.monospaced())
                            .environment(\.layoutDirection, .leftToRight)
                        Text("\(HebrewCatalog.UI.exitCodeLabel): \(check.exitCode)")
                            .font(.body.monospaced())
                            .foregroundStyle(check.exitCode == 0 ? .green : .red)
                    }
                }
            }

            SurfaceView(
                blocks: controller.currentDiffSurfaceBlocks,
                bundleURL: context.surfaceBundleURL,
                bridge: context.surfaceBridge,
                configuration: context.surfaceConfiguration,
                emptyStateHebrew: HebrewCatalog.UI.noDiffYet
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding(16)
    }
}
