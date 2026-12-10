import Foundation
import Testing
@testable import KnoblerKit

/// Shared Hebrew fixture corpus and catalog audit (HEB-01/HEB-02).
///
/// Loads `fixtures/hebrew/corpus.json` and `fixtures/hebrew/messages.json` from the
/// repository root (the same canonical source every client consumes) and checks the
/// invariants each client must preserve: exact logical UTF-8 bytes, per-block base
/// direction, isolation ranges on scalar boundaries, zero bidi controls in user
/// content, search normalization, and catalog completeness.
///
/// The direction oracle mirrors `fixtures/hebrew/test_fixtures.py` and
/// `web/surface/test/run.mjs`, so a drift between the Swift, Python and JS checks
/// fails here.

private func repositoryRoot(from filePath: String = #filePath) -> URL {
    // apps/KnoblerKit/Tests/HebrewCorpusTests/HebrewCorpusTests.swift -> repo root (5 levels up)
    URL(fileURLWithPath: filePath)
        .deletingLastPathComponent() // HebrewCorpusTests
        .deletingLastPathComponent() // Tests
        .deletingLastPathComponent() // KnoblerKit
        .deletingLastPathComponent() // apps
        .deletingLastPathComponent() // repository root
}

private struct CorpusFile: Decodable {
    struct Fixture: Decodable {
        let id: String
        let surface: String
        let logical: String
        let direction: JSONValue
        let visual: String
        let copy_utf8_hex: String
        let isolates: [UTF8IsolationRange]
        let search_queries: [String]?
        let terminal_input: String?
    }
    let version: Int
    let fixtures: [Fixture]
}

private struct MessagesFile: Decodable {
    struct ErrorEntry: Decodable {
        let happened: String
        let preserved: String
        let next: String
    }
    struct TermEntry: Decodable {
        let label: String
        let first_use: String?
    }
    let version: Int
    let locale: String
    let errors: [String: ErrorEntry]
    let terms: [String: TermEntry]
}

private func loadCorpus() throws -> CorpusFile {
    let url = repositoryRoot().appendingPathComponent("fixtures/hebrew/corpus.json")
    return try JSONDecoder().decode(CorpusFile.self, from: Data(contentsOf: url))
}

private func loadMessages() throws -> MessagesFile {
    let url = repositoryRoot().appendingPathComponent("fixtures/hebrew/messages.json")
    return try JSONDecoder().decode(MessagesFile.self, from: Data(contentsOf: url))
}

private func utf8Hex(_ string: String) -> String {
    Data(string.utf8).map { String(format: "%02x", $0) }.joined()
}

private extension String {
    /// Splits on LF and CR without omitting the trailing empty segment.
    var corpusLines: [String] {
        split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r" })
            .map(String.init)
    }
}

/// Expected base direction for a fixture, exactly as the corpus author specified it
/// and as `test_fixtures.py` / `run.mjs` compute it. Code, diff and terminal are
/// always LTR blocks; list items and table cells take their own direction (Rule 2/4).
private func directionJSON(for fixture: CorpusFile.Fixture) -> JSONValue {
    switch fixture.surface {
    case "code", "diff", "terminal":
        return .string("ltr")
    case "list":
        return .array(fixture.logical.corpusLines.map {
            .string(HebrewBidi.firstStrongDirection(of: $0).rawValue)
        })
    case "table":
        return .array(fixture.logical.corpusLines.map { row in
            .array(row.split(separator: "\t", omittingEmptySubsequences: false).map {
                .string(HebrewBidi.firstStrongDirection(of: String($0)).rawValue)
            })
        })
    default: // chat
        return .string(HebrewBidi.firstStrongDirection(of: fixture.logical).rawValue)
    }
}

@Suite("Hebrew Corpus and Catalog (HEB-01/HEB-02)")
struct HebrewCorpusTests {

    @Test("Every corpus fixture carries exact logical bytes, correct direction and valid isolation")
    func corpusIntegrity() throws {
        let corpus = try loadCorpus()
        #expect(corpus.version == 1)
        let fixtures = corpus.fixtures
        #expect(fixtures.count >= 21)

        let ids = fixtures.map(\.id)
        #expect(Set(ids).count == ids.count, "fixture ids must be unique")
        #expect(Set(fixtures.map(\.surface)) == ["chat", "list", "table", "code", "diff", "terminal"])

        for fixture in fixtures {
            let ctx = "fixture \(fixture.id)"
            // Rule 5: the logical string is the clipboard expectation, byte for byte.
            #expect(utf8Hex(fixture.logical) == fixture.copy_utf8_hex, "\(ctx): copy bytes")
            // Rule 5: no rendering aid (isolate, mark) is ever stored in user content.
            #expect(!HebrewBidi.containsBidiControlCharacters(fixture.logical), "\(ctx): no bidi controls")
            #expect(!fixture.visual.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, "\(ctx): visual")
            // Rule 2/4: per-block direction matches the first-strong oracle.
            let expected = directionJSON(for: fixture)
            #expect(fixture.direction == expected, "\(ctx): direction \(fixture.direction) != \(expected)")
            // Rule 3: isolation ranges are sorted, disjoint, on UTF-8 scalar boundaries.
            #expect(HebrewBidi.validateIsolationRanges(fixture.isolates, in: fixture.logical), "\(ctx): isolates")
            // Auto-detection is valid too and never mutates the logical text.
            let detected = HebrewBidi.detectIsolationRanges(in: fixture.logical)
            #expect(HebrewBidi.validateIsolationRanges(detected, in: fixture.logical), "\(ctx): detected isolates")
            // Each isolate extracts to a non-empty, whitespace-free technical token.
            let bytes = Array(fixture.logical.utf8)
            for span in fixture.isolates {
                let token = String(decoding: bytes[span.start_utf8..<span.end_utf8], as: UTF8.self)
                #expect(!token.isEmpty, "\(ctx): empty isolate")
                #expect(token.trimmingCharacters(in: .whitespacesAndNewlines) == token, "\(ctx): isolate has edge whitespace")
            }
        }
    }

    @Test("Terminal fixture strips SGR color controls back to the logical bytes")
    func terminalStripsSGR() throws {
        let corpus = try loadCorpus()
        let terminal = try #require(corpus.fixtures.first(where: { $0.surface == "terminal" }))
        let input = try #require(terminal.terminal_input, "terminal fixture must carry terminal_input")
        let sgr = try NSRegularExpression(pattern: #"\x1B\[[0-9;]*m"#)
        let range = NSRange(input.startIndex..<input.endIndex, in: input)
        let stripped = sgr.stringByReplacingMatches(in: input, range: range, withTemplate: "")
        #expect(stripped == terminal.logical, "SGR-stripped terminal input equals the logical clipboard bytes")
    }

    @Test("Search normalization folds niqqud, cantillation and final letters; queries match")
    func searchNormalization() throws {
        // Niqqud removed and final letters folded: ם -> מ, so שלום normalizes to שלומ.
        // The final-letters fixture's own search query ("מלכ שלומ עננ חופ עצ") confirms this.
        #expect(HebrewBidi.normalizeForSearch("שָׁלוֹם") == "שלומ")
        #expect(HebrewBidi.normalizeForSearch("בְּרֵאשִׁ֖ית") == "בראשית")
        #expect(HebrewBidi.normalizeForSearch("מלך") == "מלכ") // final ך folds to כ
        #expect(HebrewBidi.normalizeForSearch("שלום") == "שלומ")

        let corpus = try loadCorpus()
        for fixture in corpus.fixtures {
            guard let queries = fixture.search_queries else { continue }
            for query in queries {
                #expect(HebrewBidi.searchMatches(query: query, in: fixture.logical),
                    "\(fixture.id): query \(query) should match")
            }
        }

        // Rule 6: one-letter prefixes are handled; the un-prefixed form still matches.
        #expect(HebrewBidi.searchMatches(query: "שלום", in: "ושלום השלום בשלום כשלום לשלום משלום ששלום"))
        #expect(!HebrewBidi.searchMatches(query: "לא קיים", in: "שלום עולם"))
    }

    @Test("Hebrew catalog covers every KCP error and task state and matches messages.json")
    func catalogCoverage() throws {
        let messages = try loadMessages()
        #expect(messages.version == 1)
        #expect(messages.locale == "he")

        #expect(ErrorKind.allCases.count == 9)
        #expect(Set(messages.errors.keys) == Set(ErrorKind.allCases.map(\.rawValue)))

        for kind in ErrorKind.allCases {
            let expected = try #require(messages.errors[kind.rawValue], "missing error \(kind.rawValue)")
            let actual = HebrewCatalog.errorCopy(for: kind)
            #expect(actual.happened == expected.happened)
            #expect(actual.preserved == expected.preserved)
            #expect(actual.next == expected.next)
            #expect(!actual.combinedText.isEmpty)
            #expect(!HebrewBidi.containsBidiControlCharacters(actual.combinedText))
        }

        // Unknown kind falls back to the Hebrew invalid copy.
        #expect(HebrewCatalog.errorCopy(forRawKind: "not-a-kind") == HebrewCatalog.errorCopy(for: .invalid))
        #expect(HebrewCatalog.errorCopy(forRawKind: nil) == HebrewCatalog.errorCopy(for: .invalid))

        for state in TaskState.allCases {
            let label = HebrewCatalog.label(for: state)
            #expect(!label.isEmpty)
            #expect(!HebrewBidi.containsBidiControlCharacters(label))
        }

        for (_, term) in messages.terms {
            #expect(!term.label.isEmpty)
            #expect(!HebrewBidi.containsBidiControlCharacters(term.label))
            if let firstUse = term.first_use {
                #expect(!HebrewBidi.containsBidiControlCharacters(firstUse))
            }
        }
    }

    @Test("Surface blocks round-trip exact logical bytes and isolation ranges for every renderable surface")
    func surfaceBlockRoundTrip() throws {
        let corpus = try loadCorpus()
        let surfaceKind: [String: SurfaceKind] = [
            "chat": .chat, "list": .list, "table": .table, "code": .code, "diff": .diff,
        ]
        for fixture in corpus.fixtures {
            guard let kind = surfaceKind[fixture.surface] else { continue } // terminal is the native pane (T53)
            let block = SurfaceBlock(surface: kind, logical: fixture.logical, isolates: fixture.isolates)
            let dict = block.toDictionary()
            #expect(dict["surface"] as? String == kind.rawValue, "\(fixture.id): surface kind")
            #expect(dict["logical"] as? String == fixture.logical, "\(fixture.id): logical bytes")
            let encoded = dict["isolates"] as? [[String: Int]]
            #expect(encoded?.count == fixture.isolates.count, "\(fixture.id): isolate count")
            for (index, iso) in fixture.isolates.enumerated() {
                #expect(encoded?[index]["start_utf8"] == iso.start_utf8, "\(fixture.id): isolate start")
                #expect(encoded?[index]["end_utf8"] == iso.end_utf8, "\(fixture.id): isolate end")
            }
            #expect(!HebrewBidi.containsBidiControlCharacters(fixture.logical), "\(fixture.id): no bidi controls")
        }
    }
}
