import AppKit
import SwiftUI
import KnoblerKit
#if canImport(KnoblerMac)
import KnoblerMac
#endif

@MainActor
private final class KnoblerMacAppDelegate: NSObject, NSApplicationDelegate {
    func applicationWillTerminate(_ notification: Notification) {
        KnoblerMacRuntime.current?.layout.flush()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Ensure independent SwiftPM executable launches surface a regular keyboard-focusable macOS window.
        NSApplication.shared.setActivationPolicy(.regular)
        NSApplication.shared.activate(ignoringOtherApps: true)
        // T37: the menu-bar helper starts with the app and keeps running with the main window closed.
        KnoblerNotifyBootstrap.start()
    }
}

@main
struct KnoblerApp: App {
    @NSApplicationDelegateAdaptor(KnoblerMacAppDelegate.self) private var appDelegate
    @StateObject private var runtime = KnoblerMacRuntime(configuration: KnoblerMacAppConfiguration.fromProcess())

    var body: some Scene {
        WindowGroup(HebrewCatalog.UI.appTitle) {
            MainShellView(runtime: runtime)
                .frame(minWidth: 920, minHeight: 620)
        }
        .commands {
            CommandMenu(HebrewCatalog.UI.commandsMenu) {
                Button(HebrewCatalog.UI.selectProject) {
                    Task { try? await runtime.controller.perform(.openProjectPicker) }
                }
                .keyboardShortcut("k", modifiers: .command)

                Button(HebrewCatalog.UI.newConversation) {
                    Task { try? await runtime.controller.perform(.createConversation) }
                }
                .keyboardShortcut("n", modifiers: .command)

                Button(HebrewCatalog.UI.chatPlaceholder) {
                    Task { try? await runtime.controller.perform(.focusComposer) }
                }
                .keyboardShortcut("l", modifiers: .command)

                Divider()

                Button(HebrewCatalog.UI.proposePlan) {
                    Task { try? await runtime.controller.perform(.proposePlan) }
                }
                .keyboardShortcut("p", modifiers: .command)

                Button(HebrewCatalog.UI.approve) {
                    Task { try? await runtime.controller.perform(.approvePlan) }
                }
                .keyboardShortcut("a", modifiers: [.command, .shift])

                Button(HebrewCatalog.UI.startRun) {
                    Task { try? await runtime.controller.perform(.startRun) }
                }
                .keyboardShortcut("r", modifiers: [.command, .shift])

                Button(HebrewCatalog.UI.stopFirstUse) {
                    Task { try? await runtime.controller.perform(.emergencyStop) }
                }
                .keyboardShortcut(".", modifiers: .command)

                Divider()

                Button(LayoutCopy.paletteTitle) {
                    runtime.layout.palettePresented = true
                }
                .keyboardShortcut("p", modifiers: [.command, .shift])

                Button(LayoutCopy.beginnerPreset) { runtime.layout.apply(preset: .beginner) }
                Button(LayoutCopy.professionalPreset) { runtime.layout.apply(preset: .professional) }

                Divider()

                Button(HebrewCatalog.UI.conversation) {
                    Task { try? await runtime.handleModuleShortcutDigit("1") }
                }
                .keyboardShortcut("1", modifiers: .command)

                Button(HebrewCatalog.UI.diffFirstUse) {
                    Task { try? await runtime.handleModuleShortcutDigit("2") }
                }
                .keyboardShortcut("2", modifiers: .command)

                Button(HebrewCatalog.UI.history) {
                    Task { try? await runtime.handleModuleShortcutDigit("3") }
                }
                .keyboardShortcut("3", modifiers: .command)
            }
        }
    }
}
