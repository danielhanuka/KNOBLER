import Foundation

final class MacTestDaemon {
    let process = Process()
    let socket: String
    let root: URL

    init(arguments: [String] = []) throws {
        root = URL(fileURLWithPath: "/tmp").appendingPathComponent("t53-\(UUID().uuidString.prefix(8))") // unix socket paths are limited to 104 bytes
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let bin = Self.binaryPath()
        process.executableURL = URL(fileURLWithPath: bin)
        process.arguments = ["--root", root.appendingPathComponent("home").path, "--port", "0"] + arguments
        let pipe = Pipe()
        process.standardOutput = pipe
        try process.run()
        var line = Data()
        while let byte = try pipe.fileHandleForReading.read(upToCount: 1), !byte.isEmpty, byte[0] != 10 { line.append(byte) }
        let object = try JSONSerialization.jsonObject(with: line) as? [String: Any]
        socket = object?["socket"] as? String ?? ""
        try FileManager.default.createDirectory(at: root.appendingPathComponent("project"), withIntermediateDirectories: true)
    }

    static func binaryPath(file: String = #filePath) -> String {
        let environment = ProcessInfo.processInfo.environment
        for key in ["KNOBLERD", "KNOBLERD_BIN"] {
            if let path = environment[key], !path.isEmpty { return path }
        }
        var repo = URL(fileURLWithPath: file)
        for _ in 0..<5 { repo.deleteLastPathComponent() }
        for rel in ["target/debug/knoblerd", "crates/target/debug/knoblerd"] {
            let path = repo.appendingPathComponent(rel).path
            if FileManager.default.isExecutableFile(atPath: path) { return path }
        }
        return repo.appendingPathComponent("target/debug/knoblerd").path
    }

    var project: String { root.appendingPathComponent("project").path }

    deinit {
        process.terminate()
        process.waitUntilExit()
        try? FileManager.default.removeItem(at: root)
    }
}
