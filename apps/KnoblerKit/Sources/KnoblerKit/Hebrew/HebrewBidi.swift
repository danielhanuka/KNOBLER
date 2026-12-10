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

    /// Computes valid UTF-8 isolation ranges for interpolated technical values inside Hebrew prose:
    /// URLs, file paths, version strings, ISO dates, currency amounts, and technical identifiers.
    /// Does not modify `logical` (Rule 3 & Rule 5).
    public static func detectIsolationRanges(in logical: String) -> [UTF8IsolationRange] {
        // Order matters: broader tokens (URLs, paths, ISO dates, currency) before shorter identifiers.
        let pattern = #"(?:https?://[^\s\)\]\}\u0590-\u05FF]+?(?=[.,;:!?]*(?:\s|\)|\]|\}|$))|(?:(?:\.{0,2}/|[A-Za-z0-9._-]+/)[A-Za-z0-9._/\-\u0590-\u05FF]+)|(?:\b\d{4}-\d{2}-\d{2}\b)|(?:\b\d{1,3}(?:,\d{3})*(?:\.\d+)?\s*(?:₪|\$|USD|EUR)\b)|(?:\bv\d+(?:\.\d+)+\b)|(?:\b[A-Za-z][A-Za-z0-9_.-]*(?:[._-][A-Za-z0-9_.-]+)+\b))"#
        guard let regex = try? NSRegularExpression(pattern: pattern, options: []) else {
            return []
        }

        let nsText = logical as NSString
        let matches = regex.matches(in: logical, options: [], range: NSRange(location: 0, length: nsText.length))
        var candidates: [UTF8IsolationRange] = []
        var lastEnd = 0

        for match in matches {
            guard let swiftRange = Range(match.range, in: logical) else { continue }
            let slice = logical[swiftRange]
            if slice.contains(where: { $0 == "\n" || $0 == "\r" || $0 == "\t" }) {
                continue
            }
            let startUTF8 = logical.utf8.distance(from: logical.startIndex, to: swiftRange.lowerBound)
            let endUTF8 = logical.utf8.distance(from: logical.startIndex, to: swiftRange.upperBound)
            if startUTF8 >= lastEnd && endUTF8 > startUTF8 {
                candidates.append(UTF8IsolationRange(start_utf8: startUTF8, end_utf8: endUTF8))
                lastEnd = endUTF8
            }
        }
        return validateIsolationRanges(candidates, in: logical) ? candidates : []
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
