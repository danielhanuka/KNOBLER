import Foundation
import ServiceManagement

/// Launch-agent registration for the per-user daemon. The daemon is a Rust binary
/// (`knoblerd`) embedded in the signed app; the plist below is also embedded at
/// `Contents/Library/LaunchAgents/<name>` and registered through
/// `SMAppService.agent(plistName:)`. `BundleProgram` resolves the daemon relative to
/// the app bundle, so no absolute path is baked into the plist and the daemon falls
/// back to its own defaults (`~/.knobler`, port 47833) when launched with no arguments.
enum ServiceLaunchAgent {
    /// Matches `crates/knoblerd/src/lib.rs` `SERVICE_LABEL`.
    static let label = "com.knobler.knoblerd"
    /// The file name (with extension) that `SMAppService.agent(plistName:)` looks up
    /// inside `Contents/Library/LaunchAgents/`.
    static let plistName = "com.knobler.knoblerd.plist"
    /// Executable path relative to the app bundle root.
    static let bundleProgramRelativePath = "Contents/MacOS/knoblerd"
    /// Matches `knoblerd::DEFAULT_PORT`.
    static let defaultPort: UInt16 = 47833

    static func xmlEscape(_ text: String) -> String {
        text.replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
    }

    /// The property list that must be embedded beside the daemon. No arguments are
    /// passed: the daemon uses `~/.knobler` and the fixed loopback port by default.
    static func make(programRelativePath: String = bundleProgramRelativePath) -> String {
        let program = xmlEscape(programRelativePath)
        return """
        <?xml version="1.0" encoding="UTF-8"?>
        <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
        <plist version="1.0">
        <dict>
          <key>Label</key>
          <string>\(label)</string>
          <key>BundleProgram</key>
          <string>\(program)</string>
          <key>RunAtLoad</key>
          <true/>
          <key>KeepAlive</key>
          <true/>
          <key>ProcessType</key>
          <string>Interactive</string>
        </dict>
        </plist>

        """
    }
}

/// Registration state, decoupled from `SMAppService.Status` so tests can drive it
/// without touching the system.
enum ServiceRegistrationStatus: Equatable, Sendable {
    case enabled
    case notRegistered
    case requiresApproval
    case notFound
    case unknown

    var isEnabled: Bool {
        self == .enabled
    }
}

/// Registration surface. The system implementation is `SMAppService.agent`; tests use
/// the recording implementation.
protocol ServiceRegistrar: AnyObject {
    var status: ServiceRegistrationStatus { get }
    func register() throws
    func unregister() throws
    func openSystemSettings()
}

/// Production registrar over `SMAppService`. Status is read live, so a user disabling
/// the item in System Settings is reported honestly.
final class SystemServiceRegistrar: ServiceRegistrar {
    private let service: SMAppService

    init(plistName: String = ServiceLaunchAgent.plistName) {
        service = SMAppService.agent(plistName: plistName)
    }

    var status: ServiceRegistrationStatus {
        Self.map(service.status)
    }

    func register() throws {
        try service.register()
    }

    func unregister() throws {
        try service.unregister()
    }

    func openSystemSettings() {
        SMAppService.openSystemSettingsLoginItems()
    }

    static func map(_ status: SMAppService.Status) -> ServiceRegistrationStatus {
        switch status {
        case .enabled: return .enabled
        case .notRegistered: return .notRegistered
        case .requiresApproval: return .requiresApproval
        case .notFound: return .notFound
        @unknown default: return .unknown
        }
    }
}

/// Recording registrar for tests and the acceptance harness.
final class RecordingServiceRegistrar: ServiceRegistrar {
    private(set) var currentStatus: ServiceRegistrationStatus
    private(set) var registerCount = 0
    private(set) var unregisterCount = 0
    private(set) var openedSystemSettings = false
    var registerError: Error?

    init(status: ServiceRegistrationStatus = .enabled) {
        currentStatus = status
    }

    var status: ServiceRegistrationStatus { currentStatus }

    func register() throws {
        registerCount += 1
        if let registerError { throw registerError }
        currentStatus = .enabled
    }

    func unregister() throws {
        unregisterCount += 1
        currentStatus = .notRegistered
    }

    func openSystemSettings() {
        openedSystemSettings = true
    }
}
