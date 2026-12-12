import SwiftUI
import KnoblerKit

extension PhoneRuntime {
    /// The terminal entry is offered only to a paired phone: PTYs are read through the paired transport.
    public var showsTerminal: Bool { pairedMac != nil }

    /// `workspace.pty.*` over the paired mutual-TLS channel (the controller's own connection), for the
    /// paired project. Nil when not paired.
    public func makeTerminalSource() -> KCPTerminalSource? {
        guard let record = pairedMac else { return nil }
        return KCPTerminalSource(controller: controller, projectId: record.projectID)
    }
}

/// Builds the model once per pairing and hands it to the terminal view.
@MainActor
struct PhoneTerminalTab: View {
    @ObservedObject var runtime: PhoneRuntime
    /// The transport exists once the paired connection is made; a change rebuilds the model.
    let isConnected: Bool
    @State private var model: PhoneTerminalModel?

    var body: some View {
        Group {
            if let model {
                PhoneTerminalView(model: model)
            } else {
                Text(TerminalCopy.waiting).foregroundStyle(.secondary)
            }
        }
        .phoneNavigationBar()
        .task(id: "\(runtime.pairedMac?.deviceID ?? "-")/\(isConnected)") {
            model?.stop()
            model = runtime.makeTerminalSource().map { PhoneTerminalModel(source: $0) }
        }
    }
}
