import Foundation
#if canImport(Darwin)
import Darwin
#elseif canImport(Glibc)
import Glibc
#endif

public protocol SessionPersistenceStore: Sendable {
    func load() throws -> KnoblerSessionState?
    func save(_ state: KnoblerSessionState) throws
}

/// Crash-safe JSON file persistence using same-directory temp file + POSIX `rename(2)`.
/// Avoids Foundation's `NSItemReplacementDirectory` so atomic saves work cleanly under strict sandboxes.
public final class JSONFileSessionPersistence: SessionPersistenceStore, Sendable {
    public let fileURL: URL

    public init(fileURL: URL) {
        self.fileURL = fileURL
    }

    public static func defaultURL() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        return base
            .appendingPathComponent("Knobler", isDirectory: true)
            .appendingPathComponent("session.json", isDirectory: false)
    }

    public func load() throws -> KnoblerSessionState? {
        guard FileManager.default.fileExists(atPath: fileURL.path) else {
            return nil
        }
        let data = try Data(contentsOf: fileURL)
        return try JSONDecoder().decode(KnoblerSessionState.self, from: data)
    }

    public func save(_ state: KnoblerSessionState) throws {
        let directory = fileURL.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)

        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        let data = try encoder.encode(state)

        let tempURL = directory.appendingPathComponent(".\(fileURL.lastPathComponent).tmp-\(UUID().uuidString)")
        try data.write(to: tempURL, options: [])

        let result = rename(tempURL.path, fileURL.path)
        if result != 0 {
            let err = String(cString: strerror(errno))
            try? FileManager.default.removeItem(at: tempURL)
            throw NSError(domain: NSPOSIXErrorDomain, code: Int(errno), userInfo: [
                NSLocalizedDescriptionKey: "Atomic rename failed: \(err)"
            ])
        }
    }
}

public final class InMemorySessionPersistence: SessionPersistenceStore, @unchecked Sendable {
    private let lock = NSLock()
    private var stored: KnoblerSessionState?

    public init(initial: KnoblerSessionState? = nil) {
        self.stored = initial
    }

    public func load() throws -> KnoblerSessionState? {
        lock.withLock { stored }
    }

    public func save(_ state: KnoblerSessionState) throws {
        lock.withLock { stored = state }
    }
}
