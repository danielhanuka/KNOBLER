import Foundation
import Testing
@testable import KnoblerKit

private func repositoryRoot(from filePath: String = #filePath) -> URL {
    // apps/KnoblerKit/Tests/KnoblerKitTests/HebrewUXTests.swift -> repo root (5 levels up)
    URL(fileURLWithPath: filePath)
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
}

private struct MessagesCatalogFixture: Decodable {
    struct ErrorEntry: Decodable {
        let happened: String
        let preserved: String
        let next: String
    }
    let errors: [String: ErrorEntry]
}

private struct CorpusFileFixture: Decodable {
    struct Fixture: Decodable {
        let id: String
        let surface: String
        let logical: String
        let direction: JSONValue
        let copy_utf8_hex: String
        let isolates: [UTF8IsolationRange]
        let search_queries: [String]?
    }
    let fixtures: [Fixture]
}

@Suite("Hebrew UX and Catalog (HEB-01)")
struct HebrewUXTests {
    @Test("Canonical Hebrew error catalog covers all 9 KCP errors and matches fixtures/hebrew/messages.json")
    func errorCatalogMatchesFixture() throws {
        let url = repositoryRoot().appendingPathComponent("fixtures/hebrew/messages.json")
        let data = try Data(contentsOf: url)
        let fixture = try JSONDecoder().decode(MessagesCatalogFixture.self, from: data)

        #expect(ErrorKind.allCases.count == 9)
        for kind in ErrorKind.allCases {
            let expected = try #require(fixture.errors[kind.rawValue], "Missing error in fixture: \(kind.rawValue)")
            let actual = HebrewCatalog.errorCopy(for: kind)
            #expect(actual.happened == expected.happened)
            #expect(actual.preserved == expected.preserved)
            #expect(actual.next == expected.next)
            #expect(!HebrewBidi.containsBidiControlCharacters(actual.combinedText))
        }

        // Unknown raw error kind falls back to invalid
        #expect(HebrewCatalog.errorCopy(forRawKind: "nonexistent_kind") == HebrewCatalog.errorCopy(for: .invalid))
        #expect(HebrewCatalog.errorCopy(forRawKind: nil) == HebrewCatalog.errorCopy(for: .invalid))
    }

    @Test("All task states have complete non-empty Hebrew labels without bidi control characters")
    func taskStateLabelsComplete() {
        for state in TaskState.allCases {
            let label = HebrewCatalog.label(for: state)
            #expect(!label.isEmpty)
            #expect(!HebrewBidi.containsBidiControlCharacters(label))
        }
    }

    @Test("First-strong direction, isolation validation, byte preservation, and search normalization against fixtures/hebrew/corpus.json")
    func hebrewCorpusChecks() throws {
        let url = repositoryRoot().appendingPathComponent("fixtures/hebrew/corpus.json")
        let data = try Data(contentsOf: url)
        let corpus = try JSONDecoder().decode(CorpusFileFixture.self, from: data)

        #expect(corpus.fixtures.count >= 21)

        for item in corpus.fixtures {
            // Bytes are sacred: UTF-8 encoding equals copy_utf8_hex and contains no bidi controls.
            let actualHex = Data(item.logical.utf8).map { String(format: "%02x", $0) }.joined()
            #expect(actualHex == item.copy_utf8_hex, "UTF-8 bytes mismatch for fixture \(item.id)")
            #expect(!HebrewBidi.containsBidiControlCharacters(item.logical), "Forbidden bidi control in \(item.id)")

            // Fixture isolation ranges must pass our Surface Kit validator.
            #expect(HebrewBidi.validateIsolationRanges(item.isolates, in: item.logical), "Invalid fixture isolates for \(item.id)")

            // Auto-detected isolation ranges must also be valid and never mutate logical text.
            let detected = HebrewBidi.detectIsolationRanges(in: item.logical)
            #expect(HebrewBidi.validateIsolationRanges(detected, in: item.logical), "Invalid auto-detected isolates for \(item.id)")

            // Per-block direction for chat fixtures matches first-strong character rule.
            if item.surface == "chat", let expectedDir = item.direction.stringValue {
                let actualDir = HebrewBidi.firstStrongDirection(of: item.logical).rawValue
                #expect(actualDir == expectedDir, "Direction mismatch for chat fixture \(item.id): got \(actualDir), expected \(expectedDir)")
            }

            // Search queries (niqqud, cantillation, final letters, prefixes) must match normalized form.
            if let queries = item.search_queries {
                for query in queries {
                    #expect(HebrewBidi.searchMatches(query: query, in: item.logical), "Search query '\(query)' did not match fixture \(item.id)")
                }
            }
        }
    }

    @Test("SurfaceBlockBuilder emits valid isolates and preserves exact logical UTF-8 bytes")
    func surfaceBlockBuilderPreservesBytes() {
        let conv = ConversationRecord(
            id: "conversation-1",
            projectId: "demo",
            createdAt: "2026-12-06T00:00:00Z",
            messages: [
                ChatMessage(
                    id: "m1",
                    conversationId: "conversation-1",
                    role: .owner,
                    text: "נא לבדוק את tests/demo.txt בגרסה v1.2.3",
                    at: "2026-12-06T00:00:00Z"
                ),
                ChatMessage(
                    id: "m2",
                    conversationId: "conversation-1",
                    role: .manager,
                    text: "הפרויקט כולל קובץ בדיקה אחד. השינוי המוצע מוסיף לו בדיקה.",
                    at: "2026-12-06T00:00:01Z"
                ),
            ]
        )

        let blocks = SurfaceBlockBuilder.chatBlocks(from: conv)
        #expect(blocks.count == 2)
        #expect(blocks[0].surface == .chat)
        #expect(!blocks[0].isolates.isEmpty)
        #expect(HebrewBidi.validateIsolationRanges(blocks[0].isolates, in: blocks[0].logical))
        #expect(!HebrewBidi.containsBidiControlCharacters(blocks[0].logical))
        #expect(blocks[0].logical.hasSuffix("נא לבדוק את tests/demo.txt בגרסה v1.2.3"))

        let diff = DiffRecord(id: "d1", entity: "step-1", reviewer: "reviewer", unifiedDiff: "+expect demo", seq: 9)
        let diffBlocks = SurfaceBlockBuilder.diffBlocks(from: diff)
        #expect(diffBlocks.count == 1)
        #expect(diffBlocks[0].surface == .diff)
        #expect(diffBlocks[0].logical == "+expect demo")
    }
}
