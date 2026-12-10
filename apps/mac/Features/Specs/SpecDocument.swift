import Foundation
import KnoblerKit

/// Who authored a tracked change. Both the owner and the agent edit the same document.
public enum SpecAuthor: String, Codable, Equatable, Sendable {
    case owner
    case agent

    public var titleHebrew: String {
        switch self {
        case .owner: return SpecsCopy.byOwner
        case .agent: return SpecsCopy.byAgent
        }
    }
}

/// The kind of a tracked change, derived from its range and replacement.
public enum SpecChangeKind: String, Codable, Equatable, Sendable {
    case insertion
    case deletion
    case replacement

    public var titleHebrew: String {
        switch self {
        case .insertion: return SpecsCopy.inserted
        case .deletion: return SpecsCopy.deleted
        case .replacement: return SpecsCopy.replaced
        }
    }
}

/// Half-open UTF-8 byte range into the base document.
public struct SpecRange: Codable, Equatable, Sendable {
    public var startUTF8: Int
    public var endUTF8: Int

    public init(startUTF8: Int, endUTF8: Int) {
        self.startUTF8 = startUTF8
        self.endUTF8 = endUTF8
    }

    public var length: Int { endUTF8 - startUTF8 }
    public var isEmpty: Bool { startUTF8 == endUTF8 }

    /// Whether two pending edits cannot both apply. Insertions at the same point are ordered,
    /// not conflicting; an insertion strictly inside a replaced span is a conflict.
    public func conflicts(with other: SpecRange) -> Bool {
        if isEmpty && other.isEmpty { return false }
        return startUTF8 < other.endUTF8 && other.startUTF8 < endUTF8
    }
}

/// One pending tracked change, anchored to the base revision it applies to.
/// `order` breaks ties between insertions made at the same offset.
public struct SpecTrackedChange: Identifiable, Codable, Equatable, Sendable {
    public var order: Int
    public var author: SpecAuthor
    public var range: SpecRange
    public var replacement: String

    public var id: String { "change-\(order)" }

    public var kind: SpecChangeKind {
        if range.isEmpty { return .insertion }
        return replacement.isEmpty ? .deletion : .replacement
    }
}

/// An edit that is not yet tracked: a base range and the text that should replace it.
public struct SpecEdit: Equatable, Sendable {
    public var range: SpecRange
    public var replacement: String

    public init(range: SpecRange, replacement: String) {
        self.range = range
        self.replacement = replacement
    }
}

/// A style-stamped run of text produced for inline review rendering.
public struct SpecInlineSegment: Equatable, Sendable {
    public enum Style: String, Equatable, Sendable {
        case unchanged
        case inserted
        case deleted
    }

    public var text: String
    public var style: Style
    public var author: SpecAuthor?
    public var changeID: String?

    public init(text: String, style: Style, author: SpecAuthor? = nil, changeID: String? = nil) {
        self.text = text
        self.style = style
        self.author = author
        self.changeID = changeID
    }
}

/// A block of a Markdown document: prose, a fenced code block, or a Mermaid diagram.
public struct SpecBlock: Equatable, Sendable {
    public enum Kind: Equatable, Sendable {
        case prose
        case fencedCode(language: String)
    }

    public var kind: Kind
    public var text: String

    public var isMermaid: Bool {
        if case .fencedCode(let language) = kind {
            return language.lowercased() == "mermaid"
        }
        return false
    }
}

/// Splits Markdown into prose and fenced-code blocks without changing any byte (HEB-04, HEB-05).
/// Supports CommonMark variable-length backtick/tilde fences (`>= 3` markers) so nested fences
/// stay intact and a ```` ```mermaid ```` fence is rendered as a diagram.
public enum SpecDocumentParser {
    public static func blocks(in markdown: String) -> [SpecBlock] {
        var result: [SpecBlock] = []
        var prose = ""
        var inFence = false
        var fenceChar: Character = "`"
        var fenceLength = 0
        var fenceLanguage = ""
        var fenceBuffer = ""

        func flushProse() {
            if !prose.isEmpty {
                result.append(SpecBlock(kind: .prose, text: prose))
                prose = ""
            }
        }

        var start = markdown.startIndex
        while start < markdown.endIndex {
            let lineEnd: String.Index
            let includesNewline: Bool
            if let newline = markdown[start...].firstIndex(of: "\n") {
                lineEnd = newline
                includesNewline = true
            } else {
                lineEnd = markdown.endIndex
                includesNewline = false
            }
            let content = String(markdown[start..<lineEnd])
            let full = includesNewline ? content + "\n" : content
            let nextStart = includesNewline ? markdown.index(after: lineEnd) : markdown.endIndex

            let trimmed = content.trimmingCharacters(in: .whitespaces)

            if inFence {
                fenceBuffer += full
                if isClosingFence(trimmed, char: fenceChar, minLength: fenceLength) {
                    result.append(SpecBlock(kind: .fencedCode(language: fenceLanguage), text: fenceBuffer))
                    inFence = false
                    fenceBuffer = ""
                    fenceLanguage = ""
                    fenceLength = 0
                }
                start = nextStart
                continue
            }

            if let opening = openingFence(in: trimmed) {
                flushProse()
                inFence = true
                fenceChar = opening.char
                fenceLength = opening.length
                fenceLanguage = opening.language
                fenceBuffer = full
                start = nextStart
                continue
            }

            prose += full
            start = nextStart
        }

        if inFence {
            result.append(SpecBlock(kind: .fencedCode(language: fenceLanguage), text: fenceBuffer))
        }
        flushProse()
        return result
    }

    private static func openingFence(in trimmed: String) -> (char: Character, length: Int, language: String)? {
        guard let first = trimmed.first, first == "`" || first == "~" else { return nil }
        let count = trimmed.prefix(while: { $0 == first }).count
        guard count >= 3 else { return nil }
        let info = String(trimmed.dropFirst(count))
        if first == "`" && info.contains("`") {
            return nil
        }
        let language = info
            .trimmingCharacters(in: .whitespaces)
            .split(whereSeparator: \.isWhitespace)
            .first
            .map(String.init) ?? ""
        return (first, count, language)
    }

    private static func isClosingFence(_ trimmed: String, char: Character, minLength: Int) -> Bool {
        let count = trimmed.prefix(while: { $0 == char }).count
        guard count >= minLength else { return false }
        let remainder = trimmed.dropFirst(count).trimmingCharacters(in: .whitespaces)
        return remainder.isEmpty
    }
}

/// UTF-8 byte offset checks. Every stored range is validated here so that no edit can
/// split a character and corrupt the document (HEB-05).
public enum SpecUTF8 {
    public static func byteCount(_ text: String) -> Int {
        text.utf8.count
    }

    /// True when `offset` is inside the text and does not fall inside an encoded character.
    public static func isBoundary(_ offset: Int, in bytes: [UInt8]) -> Bool {
        guard offset >= 0, offset <= bytes.count else { return false }
        return offset == bytes.count || bytes[offset] & 0xC0 != 0x80
    }

    /// Byte-exact comparison; `String ==` treats canonically equivalent niqqud orders as equal.
    public static func sameBytes(_ a: String, _ b: String) -> Bool {
        a.utf8.elementsEqual(b.utf8)
    }

    /// A replacement is only accepted when it contains no bidi control characters (Rule 5).
    public static func isClean(_ text: String) -> Bool {
        !HebrewBidi.containsBidiControlCharacters(text)
    }
}
