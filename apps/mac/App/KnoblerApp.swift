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
            KnoblerCommands(runtime: runtime)
        }
    }
}

@MainActor
private struct KnoblerCommands: Commands {
    private let runtime: KnoblerMacRuntime
    @ObservedObject private var controller: ManagerController

    init(runtime: KnoblerMacRuntime) {
        self.runtime = runtime
        controller = runtime.controller
    }

    var body: some Commands {
        CommandMenu(HebrewCatalog.UI.commandsMenu) {
            Button(HebrewCatalog.UI.selectProject) {
                Task { try? await controller.perform(.openProjectPicker) }
            }
            .keyboardShortcut("k", modifiers: .command)

            Button(commandTitle(HebrewCatalog.UI.newConversation, reason: runtime.newConversationUnavailableReason)) {
                Task { try? await runtime.performNewConversationCommand() }
            }
            .keyboardShortcut("n", modifiers: [.command, .shift])
            .disabled(runtime.newConversationUnavailableReason != nil)

            Button(HebrewCatalog.UI.chatPlaceholder) {
                Task { try? await controller.perform(.focusComposer) }
            }
            .keyboardShortcut("l", modifiers: .command)

            Divider()

            Button(commandTitle(HebrewCatalog.UI.proposePlan, reason: runtime.projectCommandUnavailableReason)) {
                Task { try? await controller.perform(.proposePlan) }
            }
            .keyboardShortcut("p", modifiers: .command)
            .disabled(runtime.projectCommandUnavailableReason != nil)

            Button(commandTitle(HebrewCatalog.UI.approve, reason: runtime.approvePlanUnavailableReason)) {
                Task { try? await controller.perform(.approvePlan) }
            }
            .keyboardShortcut("a", modifiers: [.command, .shift])
            .disabled(runtime.approvePlanUnavailableReason != nil)

            Button(commandTitle(runtime.runCommandTitle, reason: runtime.runCommandUnavailableReason)) {
                Task { try? await runtime.performRunCommand() }
            }
            .keyboardShortcut("r", modifiers: [.command, .shift])
            .disabled(runtime.runCommandUnavailableReason != nil)

            Button(commandTitle(HebrewCatalog.UI.stopFirstUse, reason: controller.isConnected ? nil : HebrewCatalog.UI.disconnected)) {
                Task { try? await controller.perform(.emergencyStop) }
            }
            .keyboardShortcut(".", modifiers: .command)
            .disabled(!controller.isConnected)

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

    private func commandTitle(_ title: String, reason: String?) -> String {
        guard let reason else { return title }
        return "\(title) (\(reason))"
    }
}
