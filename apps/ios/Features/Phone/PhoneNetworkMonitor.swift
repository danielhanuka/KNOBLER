import Foundation
import Network

/// Reports each return of the network path (unsatisfied to satisfied) so the runtime can reconnect by itself.
@MainActor
final class PhoneNetworkMonitor {
    private let monitor = NWPathMonitor()
    private var wasSatisfied: Bool?

    func start(onReturn: @escaping @MainActor () async -> Void) {
        monitor.pathUpdateHandler = { [weak self] path in
            let satisfied = path.status == .satisfied
            Task { @MainActor in
                guard let self else { return }
                let returned = self.wasSatisfied == false && satisfied
                self.wasSatisfied = satisfied
                if returned { await onReturn() }
            }
        }
        monitor.start(queue: DispatchQueue(label: "app.knobler.ios.path"))
    }

    func stop() { monitor.cancel() }
}
