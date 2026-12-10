import SwiftUI
import Testing
import KnoblerKit
@testable import KnoblerMac

private struct StubTerminalModule: KnoblerFeatureModule {
    let id = "terminal"
    let titleHebrew = HebrewCatalog.UI.terminalFirstUse
    let subtitleHebrew = "מודול מסוף פעיל לבדיקת רישום דינמי."
    let systemImage = "terminal"
    let shortcutDigit: Character? = "4"
    let placement: FeaturePlacement = .primarySidebar
    let usesSurfaceKit = false
    let availability: FeatureAvailability = .active

    @MainActor
    func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(Text(titleHebrew))
    }
}

private struct CustomPluginModule: KnoblerFeatureModule {
    let id = "custom-plugin"
    let titleHebrew = "תוסף בדיקה"
    let subtitleHebrew = "מודול מותאם שנרשם בזמן ריצה."
    let systemImage = "puzzlepiece"
    let shortcutDigit: Character? = "9"
    let placement: FeaturePlacement = .primarySidebar
    let usesSurfaceKit = false
    let availability: FeatureAvailability = .active

    @MainActor
    func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(Text(titleHebrew))
    }
}

@Suite("Mac Feature-Module Registry")
struct FeatureModuleRegistryTests {
    @Test("Default registry exposes active T17 modules and planned slots with complete Hebrew titles")
    @MainActor
    func defaultRegistryStructure() {
        let registry = FeatureModuleRegistry.defaultRegistry()
        let activeIDs = registry.activeModules.map(\.id)
        #expect(activeIDs == ["chat", "diff", "history", "terminal", "workspace", "preview", "activity", "notify"])
        for id in ["terminal", "workspace", "preview", "activity", "notify"] {
            #expect(registry.module(for: id)?.availability == .active, "\(id) must be active")
            #expect(registry.module(for: id) is PlannedFeatureModule == false, "\(id) must not be a placeholder")
        }
        // Only modules whose tasks have not landed stay planned.
        let planned = registry.modules.filter { !$0.availability.isActive }.map(\.id)
        #expect(planned == ["academy", "voice", "specs"])

        let allIDs = Set(registry.modules.map(\.id))
        for expected in ["chat", "diff", "history", "terminal", "workspace", "preview", "activity", "notify", "academy", "voice", "specs"] {
            #expect(allIDs.contains(expected), "Missing module slot \(expected)")
        }

        for module in registry.modules {
            #expect(!module.titleHebrew.isEmpty)
            #expect(!module.subtitleHebrew.isEmpty)
            #expect(!HebrewBidi.containsBidiControlCharacters(module.titleHebrew))
            #expect(!HebrewBidi.containsBidiControlCharacters(module.subtitleHebrew))
        }

        #expect(registry.moduleID(forShortcutDigit: "1") == "chat")
        #expect(registry.moduleID(forShortcutDigit: "2") == "diff")
        #expect(registry.moduleID(forShortcutDigit: "3") == "history")
    }

    @Test("Dynamic registration replaces planned slots in place and supports new modules")
    @MainActor
    func dynamicRegistrationAndViewConstruction() async throws {
        let runtime = KnoblerMacRuntime(persistence: InMemorySessionPersistence())
        let registry = runtime.registry

        #expect(registry.module(for: "academy")?.availability == .planned(taskID: "T84"))

        // Replacing a planned slot keeps its position and promotes it to active.
        let originalOrder = registry.modules.map(\.id)
        registry.register(StubTerminalModule())  // an active module can still be replaced in place
        #expect(registry.modules.map(\.id) == originalOrder)
        #expect(registry.module(for: "terminal")?.availability == .active)

        // Registering a brand-new module appends it and wires its keyboard shortcut digit.
        registry.register(CustomPluginModule())
        #expect(registry.moduleID(forShortcutDigit: "9") == "custom-plugin")
        try await runtime.handleModuleShortcutDigit("9")
        #expect(runtime.controller.selectedModuleID == "custom-plugin")

        // Every module constructs its SwiftUI view cleanly.
        let context = FeatureModuleContext(controller: runtime.controller, selectModule: { _ in })
        for module in registry.modules {
            _ = module.makeView(context: context)
        }
    }
}
