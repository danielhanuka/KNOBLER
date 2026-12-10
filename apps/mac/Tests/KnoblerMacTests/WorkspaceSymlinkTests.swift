import Foundation
import Testing
@testable import KnoblerMac

@Suite("Workspace confinement (T95: symlink escape from T54 review)")
struct WorkspaceSymlinkTests {
    private func fixture() throws -> (root: URL, outside: URL) {
        let base = URL(fileURLWithPath: ProcessInfo.processInfo.environment["TMPDIR"].flatMap { $0.isEmpty ? nil : $0 } ?? "/private/tmp", isDirectory: true)
            .appendingPathComponent("t95-\(UUID().uuidString.prefix(8))", isDirectory: true)
        let root = base.appendingPathComponent("project", isDirectory: true)
        let outside = base.appendingPathComponent("outside", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: outside, withIntermediateDirectories: true)
        try Data("SECRET".utf8).write(to: outside.appendingPathComponent("s.txt"))
        try FileManager.default.createSymbolicLink(at: root.appendingPathComponent("link"), withDestinationURL: outside)
        try FileManager.default.createSymbolicLink(
            at: root.appendingPathComponent("file-link.txt"), withDestinationURL: outside.appendingPathComponent("s.txt"))
        try FileManager.default.createSymbolicLink(
            at: root.appendingPathComponent("dangling.txt"), withDestinationURL: outside.appendingPathComponent("new.txt"))
        try Data("ok".utf8).write(to: root.appendingPathComponent("inside.txt"))
        return (root, outside)
    }

    private func hebrewFailure(_ body: () throws -> Void) -> WorkspaceFailure? {
        do { try body(); return nil } catch let failure as WorkspaceFailure { return failure } catch { return nil }
    }

    @Test("a symlinked directory and a symlinked file cannot be read")
    func readRefused() throws {
        let (root, outside) = try fixture()
        defer { try? FileManager.default.removeItem(at: root.deletingLastPathComponent()) }
        for rel in ["link/s.txt", "file-link.txt"] {
            let failure = hebrewFailure { _ = try WorkspaceFiles_read(root, rel) }
            #expect(failure != nil, "\(rel) must be refused")
            #expect(failure?.happened.contains("הפרויקט") == true)
        }
        _ = outside
    }

    @Test("writes through a symlink are refused and nothing lands outside")
    func writeRefused() throws {
        let (root, outside) = try fixture()
        defer { try? FileManager.default.removeItem(at: root.deletingLastPathComponent()) }
        for rel in ["link/w.txt", "link/sub/deep.txt", "file-link.txt", "dangling.txt"] {
            let failure = hebrewFailure { try WorkspacePaths.write(root: root, relative: rel, bytes: Data("X".utf8)) }
            #expect(failure != nil, "\(rel) must be refused")
        }
        #expect(!FileManager.default.fileExists(atPath: outside.appendingPathComponent("w.txt").path))
        #expect(!FileManager.default.fileExists(atPath: outside.appendingPathComponent("sub").path))
        #expect(!FileManager.default.fileExists(atPath: outside.appendingPathComponent("new.txt").path))
        #expect(try Data(contentsOf: outside.appendingPathComponent("s.txt")) == Data("SECRET".utf8))
    }

    @Test("ordinary files and new files inside the project still work")
    func insideStillWorks() throws {
        let (root, _) = try fixture()
        defer { try? FileManager.default.removeItem(at: root.deletingLastPathComponent()) }
        #expect(try WorkspacePaths.read(root: root, relative: "inside.txt") == Data("ok".utf8))
        try WorkspacePaths.write(root: root, relative: "new/dir/file.txt", bytes: Data("שלום".utf8))
        #expect(try WorkspacePaths.read(root: root, relative: "new/dir/file.txt") == Data("שלום".utf8))
    }

    /// The kernel follows `hop` first and applies `..` to where it landed, so the target is outside even
    /// though collapsing the text `hop/../x` would look like it stays in the project.
    @Test("a link target that climbs out through another link is refused")
    func dotDotThroughLinkRefused() throws {
        let (root, outside) = try fixture()
        defer { try? FileManager.default.removeItem(at: root.deletingLastPathComponent()) }
        let sub = outside.appendingPathComponent("sub", isDirectory: true)
        try FileManager.default.createDirectory(at: sub, withIntermediateDirectories: true)
        try FileManager.default.createSymbolicLink(at: root.appendingPathComponent("hop"), withDestinationURL: sub)
        try FileManager.default.createSymbolicLink(
            atPath: root.appendingPathComponent("climb-read").path, withDestinationPath: "hop/../s.txt")
        try FileManager.default.createSymbolicLink(
            atPath: root.appendingPathComponent("climb-write").path, withDestinationPath: "hop/../planted.txt")

        #expect(hebrewFailure { _ = try WorkspaceFiles_read(root, "climb-read") }?.kind == "path")
        #expect(hebrewFailure { try WorkspacePaths.write(root: root, relative: "climb-write", bytes: Data("X".utf8)) }?.kind == "path")
        #expect(!FileManager.default.fileExists(atPath: outside.appendingPathComponent("planted.txt").path))
    }

    @Test("a dangling directory link that points outside, and a link loop, are refused")
    func danglingDirectoryAndLoopRefused() throws {
        let (root, outside) = try fixture()
        defer { try? FileManager.default.removeItem(at: root.deletingLastPathComponent()) }
        try FileManager.default.createSymbolicLink(
            at: root.appendingPathComponent("gone"), withDestinationURL: outside.appendingPathComponent("not-yet"))
        try FileManager.default.createSymbolicLink(atPath: root.appendingPathComponent("loop").path, withDestinationPath: "loop")

        for rel in ["gone/w.txt", "loop", "loop/w.txt"] {
            #expect(hebrewFailure { try WorkspacePaths.write(root: root, relative: rel, bytes: Data("X".utf8)) }?.kind == "path", "\(rel)")
        }
        #expect(!FileManager.default.fileExists(atPath: outside.appendingPathComponent("not-yet").path))
    }

    private func WorkspaceFiles_read(_ root: URL, _ rel: String) throws -> Data {
        try WorkspacePaths.read(root: root, relative: rel)
    }
}
