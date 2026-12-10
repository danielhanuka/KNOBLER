import SwiftUI
import KnoblerKit

/// KCP command sender for the Activity module, routed through the shared `ManagerController` connection.
/// The controller keeps its client private, so the module never owns a second socket.
public struct ControllerActivitySender: ActivityCommandSending {
    private let controller: ManagerController

    @MainActor
    public init(controller: ManagerController) {
        self.controller = controller
    }

    public func sendActivityCommand(
        method: CommandMethod, projectId: ProjectId, expectedRev: Revision,
        step: String?, changes: JSONObject?, payload: JSONObject?
    ) async throws -> SuccessResponse {
        try await controller.sendFeatureCommand(
            method: method, projectId: projectId, expectedRev: expectedRev,
            step: step, changes: changes, payload: payload)
    }
}

/// Registry entry for Activity: attaches the controller's sender to the store when the view is built,
/// then delegates to `ActivityFeatureModule`. Without it the buttons would fail closed (T56 Requests).
public struct ControllerAttachedActivityModule: KnoblerFeatureModule {
    public var id: String { inner.id }
    public var titleHebrew: String { inner.titleHebrew }
    public var subtitleHebrew: String { inner.subtitleHebrew }
    public var systemImage: String { inner.systemImage }
    public var shortcutDigit: Character? { inner.shortcutDigit }
    public var placement: FeaturePlacement { inner.placement }
    public var usesSurfaceKit: Bool { inner.usesSurfaceKit }
    public var availability: FeatureAvailability { inner.availability }

    public let store: ActivityStore
    private let inner: ActivityFeatureModule

    @MainActor
    public init(store: ActivityStore? = nil) {
        let resolved = store ?? ActivityStore()
        self.store = resolved
        self.inner = ActivityFeatureModule(store: resolved)
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        store.attach(sender: ControllerActivitySender(controller: context.controller))
        return inner.makeView(context: context)
    }
}

/// Public entry for the app target: starts the menu-bar helper (T37 Requests).
public enum KnoblerNotifyBootstrap {
    @MainActor
    public static func start() {
        NotifyIntegration.startIfNeeded()
    }
}
