import Darwin
import Foundation
import KnoblerKit

/// Per-user daemon paths, mirroring `crates/knoblerd/src/lib.rs` (`data_root`,
/// `socket_path`, `lock_path`). Kept in one place so the app and the daemon agree on
/// where the socket and lock live.
enum ServicePaths {
    static func dataRoot(environment: [String: String] = ProcessInfo.processInfo.environment) -> URL {
        if let home = environment["KNOBLER_HOME"], !home.isEmpty {
            let root = URL(fileURLWithPath: home)
            if root.path.hasPrefix("/") {
                return root
            }
        }
        let home = environment["HOME"] ?? NSHomeDirectory()
        return URL(fileURLWithPath: home).appendingPathComponent(".knobler", isDirectory: true)
    }

    static func socketPath(root: URL = dataRoot()) -> URL {
        root.appendingPathComponent("daemon.sock")
    }

    static func lockPath(root: URL = dataRoot()) -> URL {
        root.appendingPathComponent("daemon.lock")
    }
}

/// The default endpoint the app uses when no `--kcp-unix` / `KNOBLER_KCP_UNIX` is set:
/// the single per-user Unix socket the daemon owns.
public enum ServiceEndpoint {
    public static func defaultUnixSocket(root: URL? = nil) -> KCPEndpoint {
        let root = root ?? ServicePaths.dataRoot()
        return .unixSocket(path: ServicePaths.socketPath(root: root).path)
    }

    /// Resolves the configured endpoint or falls back to the default daemon socket.
    public static func resolve(_ configured: KCPEndpoint?, root: URL? = nil) -> KCPEndpoint {
        configured ?? defaultUnixSocket(root: root)
    }
}

/// What the local health probe can see without disturbing the daemon.
struct ServiceHealthSnapshot: Equatable, Sendable {
    var dataRoot: String
    var socketPresent: Bool
    var processAlive: Bool
    var pid: Int32?

    var kind: ServiceHealthKind {
        if processAlive && socketPresent { return .running }
        if !processAlive && !socketPresent { return .stopped }
        return .unreachable
    }
}

enum ServiceHealthKind: Equatable, Sendable {
    case running
    case stopped
    case unreachable
}

/// Read-only health probe. The system implementation reads the lock file (the daemon
/// writes its PID there) and checks the socket; tests use the recording implementation.
protocol ServiceHealthProbe: AnyObject {
    func snapshot() -> ServiceHealthSnapshot
}

final class SystemServiceHealthProbe: ServiceHealthProbe {
    private let root: URL
    private let fileManager: FileManager

    init(root: URL = ServicePaths.dataRoot(), fileManager: FileManager = .default) {
        self.root = root
        self.fileManager = fileManager
    }

    func snapshot() -> ServiceHealthSnapshot {
        let socket = ServicePaths.socketPath(root: root)
        let lock = ServicePaths.lockPath(root: root)
        let socketPresent = isSocket(at: socket)
        let pid = readPID(from: lock)
        let processAlive = pid.map(isProcessAlive) ?? false
        return ServiceHealthSnapshot(
            dataRoot: root.path,
            socketPresent: socketPresent,
            processAlive: processAlive,
            pid: pid
        )
    }

    private func isSocket(at url: URL) -> Bool {
        var isDirectory: ObjCBool = false
        guard fileManager.fileExists(atPath: url.path, isDirectory: &isDirectory) else { return false }
        var stat = stat()
        guard lstat(url.path, &stat) == 0 else { return false }
        return (stat.st_mode & S_IFMT) == S_IFSOCK
    }

    private func readPID(from lock: URL) -> Int32? {
        guard let text = try? String(contentsOf: lock, encoding: .utf8) else { return nil }
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        return Int32(trimmed)
    }

    private func isProcessAlive(_ pid: Int32) -> Bool {
        guard pid > 0 else { return false }
        return kill(pid, 0) == 0
    }
}

final class RecordingServiceHealthProbe: ServiceHealthProbe {
    var current: ServiceHealthSnapshot

    init(_ snapshot: ServiceHealthSnapshot) {
        current = snapshot
    }

    func snapshot() -> ServiceHealthSnapshot {
        current
    }
}

/// Result of asking the service to (re)start.
enum ServiceRecoveryOutcome: Equatable, Sendable {
    case alreadyRunning
    case started(socketPath: String)
    case blockedByUser(ServiceRegistrationStatus)
    case failed(String)

    var succeeded: Bool {
        switch self {
        case .alreadyRunning, .started: return true
        case .blockedByUser, .failed: return false
        }
    }
}

/// Locates the embedded daemon binary for development and production runs.
enum DaemonBinaryLocator {
    static func locate(
        bundle: Bundle = .main,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> URL? {
        let candidates: [URL]
        if let explicit = environment["KNOBLER_DAEMON"], !explicit.isEmpty {
            candidates = [URL(fileURLWithPath: explicit)]
        } else {
            let bundleRoot = bundle.bundleURL
            candidates = [
                bundleRoot.appendingPathComponent("Contents/MacOS/knoblerd"),
                bundleRoot.appendingPathComponent("Contents/Resources/knoblerd"),
                URL(fileURLWithPath: "crates/target/debug/knoblerd"),
                URL(fileURLWithPath: "target/debug/knoblerd"),
            ]
        }
        return candidates.first { FileManager.default.isExecutableFile(atPath: $0.path) }
    }
}

/// Launches the daemon binary. The system implementation spawns the process and reads
/// the ready line (`{"pid":…,"socket":…,"origin":…}`); tests use a recording launcher.
protocol DaemonLaunching: AnyObject {
    func launch(binary: URL, root: URL, port: UInt16) throws -> String
}

final class ProcessDaemonLauncher: DaemonLaunching {
    /// Restarts the registered launch agent through launchd first (so launchd stays the
    /// single owner of the daemon and its lock). Only if launchd cannot start it does this
    /// spawn the embedded binary directly, on the same port the launch agent uses.
    func launch(binary: URL, root: URL, port: UInt16) throws -> String {
        let socket = ServicePaths.socketPath(root: root).path
        if kickstart(), waitForSocket(socket, seconds: 10) {
            return socket
        }
        return try spawn(binary: binary, root: root, port: port)
    }

    private func kickstart() -> Bool {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/launchctl")
        process.arguments = ["kickstart", "-k", "gui/\(getuid())/\(ServiceLaunchAgent.label)"]
        process.standardOutput = Pipe()
        process.standardError = Pipe()
        guard (try? process.run()) != nil else { return false }
        process.waitUntilExit()
        return process.terminationStatus == 0
    }

    private func waitForSocket(_ path: String, seconds: Int) -> Bool {
        for _ in 0..<(seconds * 10) {
            if FileManager.default.fileExists(atPath: path) { return true }
            Thread.sleep(forTimeInterval: 0.1)
        }
        return false
    }

    private func spawn(binary: URL, root: URL, port: UInt16) throws -> String {
        let process = Process()
        process.executableURL = binary
        process.arguments = ["--root", root.path, "--port", String(port)]
        let output = Pipe()
        process.standardOutput = output
        process.standardError = Pipe()
        try process.run()
        let handle = output.fileHandleForReading
        var data = Data()
        let deadline = Date().addingTimeInterval(20)
        while !data.contains(0x0A) && Date() < deadline {
            if !process.isRunning { break }
            let available = handle.availableData
            if available.isEmpty { break }
            data.append(available)
        }
        guard let line = String(data: data, encoding: .utf8)?.split(separator: "\n").first,
              let object = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any],
              let socket = object["socket"] as? String else {
            process.terminate()
            throw ServiceFailure(kind: "daemon-ready", happened: "השירות המקומי לא עלה.")
        }
        return socket
    }
}

final class RecordingDaemonLauncher: DaemonLaunching {
    var socketPath: String
    var launchError: Error?
    private(set) var launches: [(binary: String, root: String, port: UInt16)] = []

    init(socketPath: String = "/tmp/knobler/daemon.sock") {
        self.socketPath = socketPath
    }

    func launch(binary: URL, root: URL, port: UInt16) throws -> String {
        launches.append((binary.path, root.path, port))
        if let launchError { throw launchError }
        return socketPath
    }
}

/// Failure with Hebrew copy (what happened, what was preserved, what to do next).
struct ServiceFailure: Error, CustomStringConvertible {
    let kind: String
    let happened: String

    var description: String { "\(kind): \(happened)" }
}

/// Observes service health and recovery. Ties the registrar, the health probe and the
/// daemon launcher into one state object the Service view can render.
@MainActor
final class ServiceHealthModel: ObservableObject {
    @Published private(set) var snapshot: ServiceHealthSnapshot
    @Published private(set) var registrationStatus: ServiceRegistrationStatus
    @Published private(set) var lastRecovery: ServiceRecoveryOutcome?
    @Published var isWorking = false
    @Published private(set) var registrationError: String?

    let registrar: any ServiceRegistrar
    private let probe: any ServiceHealthProbe
    private let launcher: any DaemonLaunching
    private let binaryLocator: () -> URL?

    init(
        registrar: any ServiceRegistrar,
        probe: any ServiceHealthProbe,
        launcher: any DaemonLaunching,
        binaryLocator: @escaping () -> URL? = { DaemonBinaryLocator.locate() }
    ) {
        self.registrar = registrar
        self.probe = probe
        self.launcher = launcher
        self.binaryLocator = binaryLocator
        self.snapshot = probe.snapshot()
        self.registrationStatus = registrar.status
    }

    func refresh() {
        snapshot = probe.snapshot()
        registrationStatus = registrar.status
    }

    /// Registers the launch agent when it was never registered. A status of
    /// `requiresApproval` is a decision of the owner in System Settings and is left alone.
    /// Returns the live status afterwards; a failed registration is recorded, not hidden.
    @discardableResult
    func ensureRegistered() -> ServiceRegistrationStatus {
        if registrar.status == .notRegistered {
            do {
                try registrar.register()
                registrationError = nil
            } catch {
                registrationError = String(describing: error)
            }
        }
        refresh()
        return registrationStatus
    }

    /// Recovers the service honestly: only a user-disabled agent (`requiresApproval`) is
    /// never relaunched. A never-registered agent is registered first.
    func recover() async -> ServiceRecoveryOutcome {
        isWorking = true
        defer { isWorking = false }
        refresh()
        let status = ensureRegistered()
        switch status {
        case .enabled:
            break
        case .requiresApproval:
            let outcome = ServiceRecoveryOutcome.blockedByUser(status)
            lastRecovery = outcome
            return outcome
        case .notRegistered, .notFound, .unknown:
            let outcome = ServiceRecoveryOutcome.failed(registrationError ?? String(describing: status))
            lastRecovery = outcome
            return outcome
        }
        if snapshot.processAlive {
            let outcome = ServiceRecoveryOutcome.alreadyRunning
            lastRecovery = outcome
            return outcome
        }
        guard let binary = binaryLocator() else {
            let outcome = ServiceRecoveryOutcome.failed("no-daemon-binary")
            lastRecovery = outcome
            return outcome
        }
        do {
            let root = URL(fileURLWithPath: snapshot.dataRoot, isDirectory: true)
            let socket = try launcher.launch(binary: binary, root: root, port: ServiceLaunchAgent.defaultPort)
            refresh()
            let outcome = ServiceRecoveryOutcome.started(socketPath: socket)
            lastRecovery = outcome
            return outcome
        } catch {
            let outcome = ServiceRecoveryOutcome.failed(String(describing: error))
            lastRecovery = outcome
            return outcome
        }
    }

    /// The action to offer for a disabled service: open System Settings and report honestly.
    func requestSystemSettings() {
        registrar.openSystemSettings()
        refresh()
    }

    var statusLines: [String] {
        var lines: [String] = []
        switch snapshot.kind {
        case .running: lines.append(ServiceCopy.serviceRunning)
        case .stopped: lines.append(ServiceCopy.serviceStopped)
        case .unreachable: lines.append(ServiceCopy.serviceUnreachable)
        }
        lines.append("\(ServiceCopy.processLabel): \(snapshot.processAlive ? ServiceCopy.runningLabel : ServiceCopy.notRunningLabel)")
        if let pid = snapshot.pid {
            lines.append("\(ServiceCopy.pidLabel): \(ServiceBidi.isolate(pid))")
        }
        lines.append("\(ServiceCopy.socketLabel): \(snapshot.socketPresent ? ServiceCopy.presentLabel : ServiceCopy.absentLabel)")
        lines.append("\(ServiceCopy.registrationLabel): \(Self.registrationLine(registrationStatus))")
        lines.append("\(ServiceCopy.dataRootLabel): \(ServiceBidi.isolateLTR(snapshot.dataRoot))")
        return lines
    }

    nonisolated static func registrationLine(_ status: ServiceRegistrationStatus) -> String {
        switch status {
        case .enabled: return ServiceCopy.registered
        case .notRegistered: return ServiceCopy.notRegistered
        case .requiresApproval: return ServiceCopy.requiresApproval
        case .notFound: return ServiceCopy.notFound
        case .unknown: return ServiceCopy.serviceUnknown
        }
    }
}
