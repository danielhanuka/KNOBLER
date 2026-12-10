import KnoblerKit
import KnoblerMac

/// Compile-only proof that the owning app target can perform the requested wiring.
@MainActor
func installServiceForIntegrationProbe(runtime: KnoblerMacRuntime) {
    ServiceFeatureModule.install(into: runtime.registry)
    ServiceIntegration.startIfNeeded(controller: runtime.controller)
    _ = ServiceEndpoint.resolve(runtime.configuration.endpoint)
}
