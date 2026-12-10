import Foundation
import KnoblerKit

enum Wire {
    static func string(_ object: JSONObject, _ key: String) -> String? {
        object[key]?.stringValue
    }

    static func bool(_ object: JSONObject, _ key: String) -> Bool {
        object[key]?.boolValue ?? false
    }

    static func int(_ object: JSONObject, _ key: String) -> Int {
        object[key]?.intValue ?? 0
    }

    static func u64(_ object: JSONObject, _ key: String) -> UInt64 {
        object[key]?.uint64Value ?? UInt64(int(object, key))
    }

    static func objects(_ object: JSONObject, _ key: String) -> [JSONObject] {
        object[key]?.arrayValue?.compactMap(\.objectValue) ?? []
    }
}

enum WorkspacePaths {
    /// A relative path inside an opened workspace root. `..`, absolute paths and NUL are refused.
    static func resolve(root: URL, relative: String) throws -> URL {
        if relative.unicodeScalars.contains(where: { $0.value == 0 }) || relative.contains("\\") {
            throw WorkspaceFailure(
                happened: "הנתיב אינו תקין.",
                preserved: "שום קובץ לא נפתח ולא נשמר.",
                next: "בוחרים קובץ מתוך הסייר.",
                kind: "path"
            )
        }
        let rootURL = root.standardizedFileURL
        var url = rootURL
        let parts = relative.split(separator: "/", omittingEmptySubsequences: false).map(String.init)
        if relative.isEmpty {
            return rootURL
        }
        for part in parts {
            if part.isEmpty || part == "." || part == ".." || part.hasPrefix("/") {
                throw WorkspaceFailure(
                    happened: "הנתיב יוצא מתיקיית הפרויקט.",
                    preserved: "שום קובץ לא נפתח ולא נשמר.",
                    next: "בוחרים קובץ מתוך הסייר.",
                    kind: "path"
                )
            }
            url.appendPathComponent(part, isDirectory: false)
        }
        let rootPath = rootURL.path
        let full = url.standardizedFileURL.path
        let inside = full == rootPath || full.hasPrefix(rootPath.hasSuffix("/") ? rootPath : rootPath + "/")
        guard inside else {
            throw WorkspaceFailure(
                happened: "הנתיב יוצא מתיקיית הפרויקט.",
                preserved: "שום קובץ לא נפתח ולא נשמר.",
                next: "בוחרים קובץ מתוך הסייר.",
                kind: "path"
            )
        }
        try confineToRoot(url: url, root: rootURL)
        return url
    }

    /// Symlink confinement: the place the kernel would actually reach must stay under the real root,
    /// also when that place does not exist yet (a new file, or a dangling link).
    private static func confineToRoot(url: URL, root: URL) throws {
        if let realRoot = physicalPath(root.path), let real = physicalPath(url.path),
           real == realRoot || real.hasPrefix(realRoot.hasSuffix("/") ? realRoot : realRoot + "/") {
            return
        }
        throw WorkspaceFailure(
            happened: "הקישור הסמלי מוביל אל מחוץ לתיקיית הפרויקט.",
            preserved: "שום קובץ לא נקרא ולא נכתב מחוץ לפרויקט.",
            next: "בוחרים קובץ שנמצא בתוך תיקיית הפרויקט.",
            kind: "path"
        )
    }

    /// Follows every symlink one component at a time, applying `..` after the link before it was followed.
    /// Missing components are kept as written. Returns nil for a link loop.
    private static func physicalPath(_ path: String) -> String? {
        var pending = Array((path as NSString).pathComponents.reversed())
        var resolved = "/"
        var hops = 0
        while let part = pending.popLast() {
            if part == "/" || part == "." { continue }
            if part == ".." {
                resolved = (resolved as NSString).deletingLastPathComponent
                continue
            }
            let next = (resolved as NSString).appendingPathComponent(part)
            guard let destination = try? FileManager.default.destinationOfSymbolicLink(atPath: next) else {
                resolved = next
                continue
            }
            hops += 1
            if hops > 40 { return nil }
            if destination.hasPrefix("/") { resolved = "/" }
            pending.append(contentsOf: (destination as NSString).pathComponents.reversed())
        }
        return resolved
    }

    static func read(root: URL, relative: String) throws -> Data {
        let url = try resolve(root: root, relative: relative)
        do {
            return try Data(contentsOf: url)
        } catch {
            throw WorkspaceFailure(
                happened: "לא ניתן לקרוא את הקובץ.",
                preserved: "תוכן הקובץ לא השתנה.",
                next: "בודקים שהקובץ עדיין קיים בסייר.",
                kind: "read"
            )
        }
    }

    static func write(root: URL, relative: String, bytes: Data) throws {
        let url = try resolve(root: root, relative: relative)
        do {
            try FileManager.default.createDirectory(
                at: url.deletingLastPathComponent(),
                withIntermediateDirectories: true
            )
            do {
                try bytes.write(to: url, options: .atomic)
            } catch let error as NSError where error.domain == NSCocoaErrorDomain && error.code == 513 {
                // The replacement directory can be outside the workspace. The full file is written in place.
                try bytes.write(to: url, options: [])
            }
        } catch {
            throw WorkspaceFailure(
                happened: "לא ניתן לשמור את הקובץ.",
                preserved: "העותק הקודם נשאר אם השמירה נכשלה לפני ההחלפה.",
                next: "בודקים הרשאות בתיקיית הפרויקט ומנסים שוב.",
                kind: "write"
            )
        }
    }
}

struct ParsedDiffFile: Equatable {
    var path: String
    var hunks: [String]
}

enum UnifiedDiffParser {
    /// Splits `git diff` output into per-file hunks. Each hunk keeps the file header so it stands alone.
    static func files(in diff: String) -> [ParsedDiffFile] {
        var chunks: [(path: String, body: String)] = []
        var path = ""
        var body: [String] = []
        func flush() {
            if !path.isEmpty {
                chunks.append((path, body.joined(separator: "\n")))
            }
            body = []
        }
        let lines = diff.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        for line in lines {
            if line.hasPrefix("diff --git ") {
                flush()
                path = pathFromGitLine(line)
            } else {
                body.append(line)
            }
        }
        flush()
        return chunks.compactMap { item in
            let hunks = hunks(in: item.body)
            guard !item.path.isEmpty, !hunks.isEmpty else { return nil }
            return ParsedDiffFile(path: item.path, hunks: hunks)
        }
    }

    private static func pathFromGitLine(_ line: String) -> String {
        guard let range = line.range(of: " b/") else { return "" }
        var path = String(line[range.upperBound...])
        if path.hasPrefix("\"") && path.hasSuffix("\"") && path.count >= 2 {
            path = String(path.dropFirst().dropLast())
        }
        return path
    }

    private static func hunks(in body: String) -> [String] {
        let lines = body.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        var header: [String] = []
        var current: [String] = []
        var hunks: [String] = []
        func close() {
            guard !current.isEmpty else { return }
            let text = (header + current).joined(separator: "\n")
            hunks.append(text.hasSuffix("\n") ? text : text + "\n")
            current = []
        }
        for line in lines {
            if line.hasPrefix("@@") {
                close()
                current = [line]
            } else if current.isEmpty {
                if line.hasPrefix("--- ") || line.hasPrefix("+++ ") {
                    header.append(line)
                }
            } else {
                current.append(line)
            }
        }
        close()
        return hunks
    }
}
