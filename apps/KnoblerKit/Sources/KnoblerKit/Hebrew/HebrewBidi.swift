import Foundation

public enum ParagraphDirection: String, Codable, Equatable, Sendable {
    case rtl
    case ltr
}

/// Half-open UTF-8 byte offsets into a logical string, matching Surface Kit (`web/surface/src/render.js`).
public struct UTF8IsolationRange: Codable, Equatable, Hashable, Sendable {
    public let start_utf8: Int
    public let end_utf8: Int

    public init(start_utf8: Int, end_utf8: Int) {
        self.start_utf8 = start_utf8
        self.end_utf8 = end_utf8
    }
}

public enum HebrewBidi {
    /// Unicode bidi formatting characters that must NEVER be written into user content (Rule 5).
    public static let forbiddenControlScalars: Set<Unicode.Scalar> = [
        "\u{200E}", // LRM
        "\u{200F}", // RLM
        "\u{061C}", // ALM
        "\u{202A}", // LRE
        "\u{202B}", // RLE
        "\u{202C}", // PDF
        "\u{202D}", // LRO
        "\u{202E}", // RLO
        "\u{2066}", // LRI
        "\u{2067}", // RLI
        "\u{2068}", // FSI
        "\u{2069}", // PDI
    ]

    public static func containsBidiControlCharacters(_ text: String) -> Bool {
        text.unicodeScalars.contains { forbiddenControlScalars.contains($0) }
    }

    /// Determines paragraph base direction from the first strong character (UAX #9 P2/P3, Rule 2).
    /// Falls back to `.rtl` when a string contains no strong characters (Hebrew-first default).
    public static func firstStrongDirection(of text: String, defaultDirection: ParagraphDirection = .rtl) -> ParagraphDirection {
        for scalar in text.unicodeScalars {
            if isStrongRTL(scalar) {
                return .rtl
            }
            if isStrongLTR(scalar) {
                return .ltr
            }
        }
        return defaultDirection
    }

    public static func isStrongRTL(_ scalar: Unicode.Scalar) -> Bool {
        let v = scalar.value
        // Hebrew block (0590..05FF), excluding combining marks (niqqud/cantillation 0591..05BD, 05BF, 05C1..05C2, 05C4..05C5, 05C7)
        if (0x05D0...0x05EA).contains(v) || (0x05EF...0x05F4).contains(v) || v == 0x05BE || v == 0x05C0 || v == 0x05C3 || v == 0x05C6 {
            return true
        }
        // Hebrew presentation forms
        if (0xFB1D...0xFB4F).contains(v) {
            return true
        }
        // Arabic / Syriac / Thaana strong RTL letters
        if (0x0620...0x064A).contains(v) || (0x066E...0x06D3).contains(v) || (0x0710...0x072F).contains(v) || (0x0780...0x07A5).contains(v) {
            return true
        }
        return false
    }

    public static func isStrongLTR(_ scalar: Unicode.Scalar) -> Bool {
        let v = scalar.value
        if (0x0041...0x005A).contains(v) || (0x0061...0x007A).contains(v) { // ASCII A-Z, a-z
            return true
        }
        if (0x00C0...0x00D6).contains(v) || (0x00D8...0x00F6).contains(v) || (0x00F8...0x024F).contains(v) { // Latin Extended
            return true
        }
        if (0x0370...0x052F).contains(v) { // Greek, Cyrillic
            return true
        }
        return false
    }

    /// Validates that isolation ranges are sorted, disjoint, valid UTF-8 scalar boundaries,
    /// and do not span CR, LF, or TAB (matching `web/surface/src/render.js`).
    public static func validateIsolationRanges(_ ranges: [UTF8IsolationRange], in logical: String) -> Bool {
        var validBoundaries = Set<Int>([0])
        var byteOffset = 0
        for scalar in logical.unicodeScalars {
            byteOffset += scalar.utf8.count
            validBoundaries.insert(byteOffset)
        }
        let utf8 = Array(logical.utf8)
        var previousEnd = 0
        for range in ranges {
            guard range.start_utf8 >= previousEnd,
                  range.end_utf8 > range.start_utf8,
                  range.end_utf8 <= utf8.count,
                  validBoundaries.contains(range.start_utf8),
                  validBoundaries.contains(range.end_utf8)
            else {
                return false
            }
            for byte in utf8[range.start_utf8..<range.end_utf8] {
                if byte == 0x0A || byte == 0x0D || byte == 0x09 {
                    return false
                }
            }
            previousEnd = range.end_utf8
        }
        return true
    }

    /// Computes valid UTF-8 isolation ranges for the left-to-right runs inside Hebrew prose.
    ///
    /// A run is the whole stretch of non-Hebrew text between two Hebrew words or list separators
    /// (`a, b`, ` · `): `ollama:qwen2.5-coder:7b` and `git diff --check` are each ONE isolate.
    /// Isolating the pieces separately lets the neutral `:` `-` and spaces between them take the
    /// paragraph direction and mirror the identifier. URLs, paths (with Hebrew segments), dates,
    /// amounts and Git object IDs found by the token patterns are kept inside a run. A run
    /// needs a Latin letter or one of those tokens. Does not modify `logical` (Rule 3 & Rule 5).
    public static func detectIsolationRanges(in logical: String) -> [UTF8IsolationRange] {
        let pathCharacters = #"[A-Za-z0-9._/\-\u0590-\u05FF]"#
        let pathStart = #"(?:\.{0,2}/|[A-Za-z0-9._-]+/)"#
        // A slash or extension after a space can mark a continuation of a path in prose.
        // Stop at the first such endpoint. A new absolute or dot-relative path starts a
        // separate token.
        let continuation = #"[ ]+(?!\.{0,2}/)"# + pathCharacters
        let spacedPath = pathStart + pathCharacters + "+"
            + "(?:" + continuation + "+)*?" + continuation
            + #"+?(?:\.[A-Za-z0-9]+|/"# + pathCharacters + #"+)(?![A-Za-z0-9_\-\u0590-\u05FF])"#
        let pattern = [
            #"https?://[^\s\)\]\}\u0590-\u05FF]+?(?=[.,;:!?]*(?:\s|\)|\]|\}|$))"#,
            spacedPath,
            pathStart + pathCharacters + "+",
            #"\b(?:[0-9a-fA-F]{64}|[0-9a-fA-F]{40})\b"#,
            #"\b\d{4}-\d{2}-\d{2}\b"#,
            #"\b\d{1,3}(?:,\d{3})*(?:\.\d+)?[ ]*(?:₪|\$|USD|EUR)\b"#,
        ].joined(separator: "|")
        let scalars = Array(logical.unicodeScalars)
        guard !scalars.isEmpty else { return [] }
        var offsets = [Int](repeating: 0, count: scalars.count + 1)
        for (index, scalar) in scalars.enumerated() { offsets[index + 1] = offsets[index] + scalar.utf8.count }
        var scalarIndexAtOffset: [Int: Int] = [:]
        for (index, offset) in offsets.enumerated() { scalarIndexAtOffset[offset] = index }

        // Scalars inside a token match are never run boundaries, even when they are Hebrew.
        var inToken = [Bool](repeating: false, count: scalars.count)
        if let regex = try? NSRegularExpression(pattern: pattern, options: []) {
            let nsText = logical as NSString
            for match in regex.matches(in: logical, options: [], range: NSRange(location: 0, length: nsText.length)) {
                guard let range = Range(match.range, in: logical) else { continue }
                let start = logical.utf8.distance(from: logical.startIndex, to: range.lowerBound)
                let end = logical.utf8.distance(from: logical.startIndex, to: range.upperBound)
                guard let first = scalarIndexAtOffset[start], let last = scalarIndexAtOffset[end] else { continue }
                for index in first..<last { inToken[index] = true }
            }
        }

        func isBlank(_ scalar: Unicode.Scalar) -> Bool { scalar == " " || scalar == "\u{A0}" }
        func isBoundary(_ index: Int) -> Bool {
            if inToken[index] { return false }
            let scalar = scalars[index]
            if isStrongRTL(scalar) || (0x0590...0x06FF).contains(scalar.value) || (0xFB1D...0xFDFF).contains(scalar.value) { return true }
            if scalar == "\n" || scalar == "\r" || scalar == "\t" { return true }
            if forbiddenControlScalars.contains(scalar) { return true }
            if scalar == "·" || scalar == "•" || scalar == "—" || scalar == "–" { return true }
            if scalar == "," || scalar == ";" {
                return index + 1 == scalars.count || isBlank(scalars[index + 1])
            }
            return false
        }
        let openers: [Unicode.Scalar: Unicode.Scalar] = [")": "(", "]": "[", "}": "{"]
        let leadingSkipped: Set<Unicode.Scalar> = ["(", "[", "{", "\"", "'", "“", "‘", "`", "<", ":", "!", "?", ";", ",", "«"]
        let leadingKept: Set<Unicode.Scalar> = ["-", "/", ".", "~", "$", "#", "@", "_", "+"]
        let trailingSkipped: Set<Unicode.Scalar> = [".", ",", ";", ":", "!", "?", "-", "…", "\"", "'", "`", "”", "’", "»", ">", ")", "]", "}"]

        var ranges: [UTF8IsolationRange] = []
        var index = 0
        while index < scalars.count {
            if isBoundary(index) { index += 1; continue }
            var end = index
            while end < scalars.count, !isBoundary(end) { end += 1 }
            var lower = index
            var upper = end
            // Leading punctuation and blanks belong to the prose, except a flag or path start.
            while lower < upper {
                let scalar = scalars[lower]
                if isBlank(scalar) || leadingSkipped.contains(scalar) {
                    lower += 1
                    continue
                }
                // The manager separates step metadata with a spaced pipe.
                if scalar == "|", lower + 1 < upper, isBlank(scalars[lower + 1]) {
                    lower += 1
                    continue
                }
                if leadingKept.contains(scalar), lower + 1 < upper {
                    let previous: Unicode.Scalar? = lower == 0 ? nil : scalars[lower - 1]
                    let startsWord = previous.map { isBlank($0) || leadingSkipped.contains($0) } ?? true
                    let next = scalars[lower + 1]
                    if !startsWord || !(next.properties.isAlphabetic || (0x30...0x39).contains(next.value) || leadingKept.contains(next) || next == "/") {
                        lower += 1; continue
                    }
                }
                break
            }
            // Trailing punctuation stays outside, but a closer that matches an opener inside is part of the run.
            while upper > lower {
                let scalar = scalars[upper - 1]
                if isBlank(scalar) { upper -= 1; continue }
                if scalar == "|", upper - 1 > lower, isBlank(scalars[upper - 2]) {
                    upper -= 1
                    continue
                }
                guard trailingSkipped.contains(scalar) else { break }
                if scalar == "-", inToken[upper - 1] { break }
                if let opener = openers[scalar] {
                    let inside = scalars[lower..<upper - 1]
                    if inside.filter({ $0 == opener }).count > inside.filter({ $0 == scalar }).count { break }
                } else if scalar == "\"" || scalar == "'" || scalar == "`" {
                    if scalars[lower..<upper - 1].filter({ $0 == scalar }).count % 2 == 1 { break }
                }
                upper -= 1
            }
            if lower < upper {
                let slice = scalars[lower..<upper]
                let hasToken = (lower..<upper).contains { inToken[$0] }
                if hasToken || slice.contains(where: isStrongLTR) {
                    ranges.append(UTF8IsolationRange(start_utf8: offsets[lower], end_utf8: offsets[upper]))
                }
            }
            index = end
        }
        return validateIsolationRanges(ranges, in: logical) ? ranges : []
    }

    /// Strips Hebrew niqqud & cantillation marks and folds final letters (ך->כ, ם->מ, ן->נ, ף->פ, ץ->צ)
    /// for search indexing/matching while keeping displayed text untouched (Rule 6).
    public static func normalizeForSearch(_ text: String) -> String {
        let folded = text.precomposedStringWithCanonicalMapping.lowercased()
        var output = String.UnicodeScalarView()
        output.reserveCapacity(folded.unicodeScalars.count)
        for scalar in folded.unicodeScalars {
            let v = scalar.value
            // Skip Hebrew cantillation and niqqud marks (U+0591..U+05C7 excluding punctuation paseq/sof pasuq/maqaf)
            if (0x0591...0x05BD).contains(v) || v == 0x05BF || v == 0x05C1 || v == 0x05C2 || v == 0x05C4 || v == 0x05C5 || v == 0x05C7 {
                continue
            }
            switch scalar {
            case "ך": output.append("כ")
            case "ם": output.append("מ")
            case "ן": output.append("נ")
            case "ף": output.append("פ")
            case "ץ": output.append("צ")
            default: output.append(scalar)
            }
        }
        return String(output)
    }

    /// Checks whether `query` matches `target` under Hebrew-aware normalization (niqqud, final letters,
    /// and optional one-letter Hebrew prefixes ו, ה, ב, כ, ל, מ, ש).
    public static func searchMatches(query: String, in target: String) -> Bool {
        let normalizedQuery = normalizeForSearch(query).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !normalizedQuery.isEmpty else { return true }
        let normalizedTarget = normalizeForSearch(target)
        if normalizedTarget.contains(normalizedQuery) {
            return true
        }
        let prefixes: Set<Character> = ["ו", "ה", "ב", "כ", "ל", "מ", "ש"]
        let words = normalizedTarget.split { !$0.isLetter && !$0.isNumber }
        for word in words {
            if word.hasPrefix(normalizedQuery) {
                return true
            }
            if let first = word.first, prefixes.contains(first), word.dropFirst() == normalizedQuery[...] {
                return true
            }
        }
        return false
    }
}
