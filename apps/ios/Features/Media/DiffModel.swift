import Foundation

public struct DiffLine: Equatable, Sendable, Identifiable {
    public enum Kind: String, Sendable { case context, added, removed, meta }
    public var id: Int
    public var kind: Kind
    public var text: String
    public var oldLine: Int?
    public var newLine: Int?
}

public struct DiffFile: Equatable, Sendable, Identifiable {
    public var id: String { path }
    public var path: String
    public var lines: [DiffLine]
    public var added: Int { lines.filter { $0.kind == .added }.count }
    public var removed: Int { lines.filter { $0.kind == .removed }.count }
}

/// Parses a unified diff (what `git diff` prints) into files and numbered lines. Tolerant: unknown lines
/// become `meta`; it never throws, so a malformed diff still shows. Inside a hunk the header counts decide
/// what is content, so a removed line `-- x` or an added `++i` is never mistaken for a file header.
public enum DiffParser {
    public static func parse(_ text: String) -> [DiffFile] {
        var files: [DiffFile] = []
        var current: DiffFile?
        var old = 0, new = 0, counter = 0
        var oldLeft = 0, newLeft = 0
        func flush() { if let file = current { files.append(file) } }
        func add(_ kind: DiffLine.Kind, _ text: String, _ o: Int?, _ n: Int?) {
            counter += 1
            current?.lines.append(DiffLine(id: counter, kind: kind, text: text, oldLine: o, newLine: n))
        }
        for raw in text.split(separator: "\n", omittingEmptySubsequences: false).map(String.init) {
            let inHunk = oldLeft > 0 || newLeft > 0
            if inHunk, current != nil {
                if raw.hasPrefix("+") {
                    add(.added, String(raw.dropFirst()), nil, new); new += 1; newLeft -= 1; continue
                } else if raw.hasPrefix("-") {
                    add(.removed, String(raw.dropFirst()), old, nil); old += 1; oldLeft -= 1; continue
                } else if raw.hasPrefix(" ") || raw.isEmpty {
                    add(.context, String(raw.dropFirst()), old, new); old += 1; new += 1; oldLeft -= 1; newLeft -= 1; continue
                } else if raw.hasPrefix("\\") {
                    add(.meta, raw, nil, nil); continue
                }
                oldLeft = 0; newLeft = 0 // a short hunk: fall through and read the line as a header
            }
            if raw.hasPrefix("diff --git ") {
                flush()
                current = DiffFile(path: gitPath(raw), lines: [])
            } else if raw.hasPrefix("--- ") {
                // A plain unified diff has no `diff --git` line: `---` after a finished file starts the next one.
                if current == nil || current?.lines.contains(where: { $0.kind != .meta }) == true {
                    flush()
                    current = DiffFile(path: stripPrefix(String(raw.dropFirst(4)), "a/"), lines: [])
                }
                add(.meta, raw, nil, nil)
            } else if raw.hasPrefix("+++ ") {
                // A file created in a plain diff is named only here (`--- /dev/null`).
                if current?.path == "/dev/null" { current?.path = stripPrefix(String(raw.dropFirst(4)), "b/") }
                add(.meta, raw, nil, nil)
            } else if raw.hasPrefix("@@"), current != nil {
                if let (o, oc, n, nc) = hunk(raw) { old = o; new = n; oldLeft = oc; newLeft = nc }
                add(.meta, raw, nil, nil)
            } else if current != nil, !raw.isEmpty {
                add(.meta, raw, nil, nil)
            }
        }
        flush()
        return files
    }

    /// `diff --git a/x b/y` -> `y`. Splits at the middle ` b/` so a directory named `b` or a path containing
    /// `b/` is kept whole.
    static func gitPath(_ line: String) -> String {
        let rest = String(line.dropFirst("diff --git ".count))
        // Plain modification: `a/<p> b/<p>`, both halves the same length around one space.
        if rest.utf8.count % 2 == 1 {
            let bytes = Array(rest.utf8), mid = bytes.count / 2
            let left = String(decoding: bytes[..<mid], as: UTF8.self), right = String(decoding: bytes[(mid + 1)...], as: UTF8.self)
            if bytes[mid] == UInt8(ascii: " "), left.hasPrefix("a/"), right.hasPrefix("b/"), left.dropFirst(2) == right.dropFirst(2) {
                return String(right.dropFirst(2))
            }
        }
        // Rename or copy: what follows the last ` b/`.
        if let range = rest.range(of: " b/", options: .backwards) { return String(rest[range.upperBound...]) }
        return rest
    }

    static func stripPrefix(_ path: String, _ prefix: String) -> String {
        let name = path.split(separator: "\t").first.map(String.init) ?? path
        return name.hasPrefix(prefix) ? String(name.dropFirst(prefix.count)) : name
    }

    /// `@@ -a,b +c,d @@` -> (a, b, c, d); a missing count means 1.
    static func hunk(_ header: String) -> (Int, Int, Int, Int)? {
        let parts = header.split(separator: " ")
        guard parts.count >= 3, parts[1].hasPrefix("-"), parts[2].hasPrefix("+") else { return nil }
        func range(_ s: Substring) -> (Int, Int)? {
            let nums = s.dropFirst().split(separator: ",", omittingEmptySubsequences: false)
            guard let start = nums.first.flatMap({ Int($0) }) else { return nil }
            return (start, nums.count > 1 ? Int(nums[1]) ?? 1 : 1)
        }
        guard let (o, oc) = range(parts[1]), let (n, nc) = range(parts[2]) else { return nil }
        return (o, oc, n, nc)
    }
}
