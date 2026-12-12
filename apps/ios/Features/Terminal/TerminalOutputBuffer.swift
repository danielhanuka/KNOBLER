import Foundation

/// Turns the raw bytes of a PTY (as text) into display lines for a read-only view.
///
/// It is incremental: an escape sequence may be split between two reads. Only control sequences are removed
/// (colors, cursor movement, window titles); every other scalar, Hebrew and bidi marks included, is kept in
/// logical order so that copying the text gives the same characters the program printed.
public struct TerminalOutputBuffer: Equatable, Sendable {
    public struct Line: Identifiable, Equatable, Sendable {
        public let id: Int
        public var text: String
    }

    public static let maxLines = 2000
    public static let maxLineScalars = 4000

    public private(set) var lines: [Line] = []
    /// Lines that scrolled out of the buffer because of `maxLines`.
    public private(set) var droppedLines = 0

    private enum Mode: Equatable, Sendable { case text, escape, csi, osc, oscEscape, charset }
    private var mode: Mode = .text
    private var csi = ""
    private var current: [Unicode.Scalar] = []
    private var cursor = 0
    private var nextID = 0

    public init() {}

    /// Completed lines followed by the line being written.
    public var displayLines: [Line] {
        current.isEmpty ? lines : lines + [Line(id: nextID, text: Self.string(current))]
    }

    /// Text for copying: lines joined by line feeds, without control sequences.
    public var plainText: String {
        displayLines.map(\.text).joined(separator: "\n")
    }

    public var isEmpty: Bool { lines.isEmpty && current.isEmpty }

    public mutating func append(_ text: String) {
        for scalar in text.unicodeScalars { feed(scalar) }
    }

    private mutating func feed(_ scalar: Unicode.Scalar) {
        let value = scalar.value
        switch mode {
        case .escape:
            switch scalar {
            case "[": csi = ""; mode = .csi
            case "]": mode = .osc
            case "(", ")", "*", "+", "#": mode = .charset
            default: mode = .text
            }
        case .charset:
            mode = .text
        case .csi:
            if (0x40...0x7E).contains(value) {
                finishCSI(final: scalar)
                mode = .text
            } else if (0x20...0x3F).contains(value), csi.count < 32 {
                csi.unicodeScalars.append(scalar)
            } else {
                mode = .text
            }
        case .osc:
            if value == 0x07 { mode = .text } else if value == 0x1B { mode = .oscEscape }
        case .oscEscape:
            // `ESC \` ends the string; anything else ends it too and is not consumed twice.
            mode = .text
            if scalar != "\\" { feed(scalar) }
        case .text:
            switch value {
            case 0x1B: mode = .escape
            case 0x0A: newLine()
            case 0x0D: cursor = 0
            case 0x08: cursor = max(0, cursor - 1)
            case 0x09:
                let target = (cursor / 8 + 1) * 8
                while cursor < target { put(" ") }
            case 0x00..<0x20, 0x7F, 0x80..<0xA0: break
            default: put(scalar)
            }
        }
    }

    private mutating func finishCSI(final: Unicode.Scalar) {
        guard final == "K" else { return }
        // Erase in line: 0 or empty = cursor to end, 2 = whole line, 1 = start to cursor.
        switch csi {
        case "", "0": if cursor < current.count { current.removeSubrange(cursor...) }
        case "2": current.removeAll(); cursor = 0
        case "1":
            for index in 0..<min(cursor, current.count) { current[index] = " " }
        default: break
        }
    }

    private mutating func put(_ scalar: Unicode.Scalar) {
        if current.count >= Self.maxLineScalars, cursor >= current.count { newLine() }
        if cursor < current.count {
            current[cursor] = scalar
        } else {
            while current.count < cursor { current.append(" ") }
            current.append(scalar)
        }
        cursor += 1
    }

    private mutating func newLine() {
        lines.append(Line(id: nextID, text: Self.string(current)))
        nextID += 1
        current.removeAll(keepingCapacity: true)
        cursor = 0
        if lines.count > Self.maxLines {
            let extra = lines.count - Self.maxLines
            lines.removeFirst(extra)
            droppedLines += extra
        }
    }

    private static func string(_ scalars: [Unicode.Scalar]) -> String {
        var view = String.UnicodeScalarView()
        view.append(contentsOf: scalars)
        return String(view)
    }
}
