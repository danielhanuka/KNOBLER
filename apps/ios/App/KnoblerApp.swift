import SwiftUI
import KnoblerKit
#if canImport(KnoblerPhone)
import KnoblerPhone
#endif

@main
struct KnoblerApp: App {
    @StateObject private var runtime = PhoneRuntime(configuration: PhoneConfiguration.fromProcess())

    var body: some Scene {
        WindowGroup {
            OfflinePhoneRootView(runtime: runtime)
        }
    }
}
