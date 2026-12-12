import CryptoKit
import Foundation
import KnoblerKit
import SwiftUI

/// App entry point for the phone tabs with offline sync.
@MainActor
public struct OfflinePhoneRootView: View {
    @ObservedObject private var runtime: PhoneRuntime

    public init(runtime: PhoneRuntime) {
        self.runtime = runtime
    }

    public var body: some View {
        let pairing = runtime.pairedMac
        let project = pairing?.projectID ?? runtime.configuration.defaultProjectId
        let identity = [
            pairing?.macID ?? "", pairing?.macPublic.base64EncodedString() ?? "",
            pairing?.deviceID ?? "", project, String(describing: runtime.configuration.endpoint),
        ].joined(separator: "\u{0}")
        let digest = SHA256.hash(data: Data(identity.utf8)).map { String(format: "%02x", $0) }.joined()
        let fileURL = runtime.configuration.stateFileURL
            .appendingPathExtension("offline-\(digest).json")

        OfflinePhoneSession(runtime: runtime, projectID: project, fileURL: fileURL)
            .id(fileURL)
            .environment(\.layoutDirection, .rightToLeft)
            .environment(\.locale, Locale(identifier: "he"))
    }
}

@MainActor
private struct OfflinePhoneSession: View {
    @Environment(\.scenePhase) private var phase
    @ObservedObject var runtime: PhoneRuntime
    @StateObject private var store: OfflineSyncStore
    @State private var showingSync = false
    @State private var lifecycle = OfflineConnectionLifecycle()
    private let projectID: ProjectId

    init(runtime: PhoneRuntime, projectID: ProjectId, fileURL: URL) {
        self.runtime = runtime
        self.projectID = projectID
        _store = StateObject(wrappedValue: OfflineSyncStore(fileURL: fileURL))
    }

    var body: some View {
        PhoneTabs(runtime: runtime, controller: runtime.controller)
            .safeAreaInset(edge: .top) {
                Button("טיוטה ועדכון אחרון", systemImage: "arrow.triangle.2.circlepath") {
                    showingSync = true
                }
                .padding(8)
                .frame(maxWidth: .infinity)
                .background(.bar)
            }
            .sheet(isPresented: $showingSync) {
                OfflineSyncSheet(store: store, controller: runtime.controller, isActive: phase == .active)
            }
            .task(id: phase) {
                await lifecycle.run {
                    if phase == .background {
                        await runtime.controller.disconnect()
                    } else if phase == .active {
                        await syncWhileActive()
                    }
                }
            }
    }

    private func syncWhileActive() async {
        while !Task.isCancelled {
            let controller = runtime.controller
            if !controller.isConnected && !runtime.isPairing {
                await runtime.connectIfConfigured()

            }
            guard !Task.isCancelled else { return }

            if controller.isConnected, !runtime.connectionFailed, !runtime.isPairing,
               runtime.controller === controller {
                let projection = controller.state
                store.confirm(projection, projectID: projectID)
                let caughtUp = projection.lastSeq >= (store.state.confirmation?.sequence ?? 0)
                if caughtUp, projection.selectedProjectId == projectID {
                    await store.submitPending { text, planID, revision in
                        _ = try await controller.sendFeatureCommand(
                            method: "conversation.send", projectId: projectID, expectedRev: revision,
                            payload: ["text": .string(text), "plan_id": .string(planID)]
                        )
                    }
                }
            }
            try? await Task.sleep(for: .seconds(2))
        }
    }
}

/// Serializes phase transitions so a new connect cannot overtake a background disconnect.
@MainActor
private final class OfflineConnectionLifecycle {
    private var tail: Task<Void, Never>?

    func run(_ operation: @escaping @MainActor () async -> Void) async {
        let previous = tail
        let task = Task {
            await previous?.value
            guard !Task.isCancelled else { return }
            await operation()
        }
        tail = task
        await withTaskCancellationHandler {
            await task.value
        } onCancel: {
            task.cancel()
        }
    }
}

@MainActor
private struct OfflineSyncSheet: View {
    @Environment(\.dismiss) private var dismiss
    @ObservedObject var store: OfflineSyncStore
    @ObservedObject var controller: ManagerController
    let isActive: Bool

    var body: some View {
        NavigationStack {
            List {
                OfflineSyncView(store: store, isConnected: isActive && controller.isConnected)
            }
            .navigationTitle("טיוטה ועדכון אחרון")
            .toolbar {
                Button("סגירה") { dismiss() }
            }
        }
    }
}
