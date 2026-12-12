import AppKit
import CoreText
import Foundation
import Testing
import KnoblerKit
@testable import KnoblerMac

private func macSourcesRoot(from filePath: String = #filePath) -> URL {
    // apps/mac/Tests/KnoblerMacTests/MacHebrewRTLAuditTests.swift -> apps/mac (3 levels up)
    URL(fileURLWithPath: filePath)
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
}

@Suite("HEB-01 Mac RTL and String Audit")
struct MacHebrewRTLAuditTests {
    @MainActor
    @Test("Mixed plan step keeps README in visual position and preserves logical bytes")
    func planStepBidi() throws {
        let fixture = "הוסף גם שורה ב־README שמסבירה את הברכה"
        let plan = PlanProposal(id: "plan-1", projectId: "demo", state: .proposed, rev: 1,
                                steps: [PlanStepInfo(id: "step-1", title: fixture)])
        let row = try #require(PlanRows.rows(for: plan).first(where: { $0.label == HebrewCatalog.UI.planSteps }))
        let value = try #require(row.values.first)
        let rendered = NativeBidiText.attributedText(value.text, direction: value.direction)
        #expect(value.direction == .rtl)
        #expect(Array(rendered.string.utf8) == Array("step-1 · \(fixture)".utf8))
        let readmeRange = (rendered.string as NSString).range(of: "README")
        #expect(rendered.attribute(.writingDirection, at: readmeRange.location, effectiveRange: nil) != nil)

        let line = CTLineCreateWithAttributedString(rendered)
        let runs = CTLineGetGlyphRuns(line) as! [CTRun]
        let readme = try #require(runs.first {
            let range = CTRunGetStringRange($0)
            return range.location == readmeRange.location && range.length == readmeRange.length
        })
        #expect(!CTRunGetStatus(readme).contains(.rightToLeft))
        func origin(of fragment: String) throws -> CGFloat {
            let index = (rendered.string as NSString).range(of: fragment).location
            let run = try #require(runs.first {
                let range = CTRunGetStringRange($0)
                return (range.location..<(range.location + range.length)).contains(index)
            })
            var position = CGPoint.zero
            CTRunGetPositions(run, CFRange(location: 0, length: 1), &position)
            return position.x
        }
        let before = try origin(of: "הוסף")
        let latin = try origin(of: "README")
        let after = try origin(of: "שמסבירה")
        #expect(before > latin && latin > after)

        let block = try #require(SurfaceBlockBuilder.chatBlocks(from: ConversationRecord(
            id: "chat", projectId: "demo", createdAt: "",
            messages: [ChatMessage(id: "message", conversationId: "chat", role: .manager, text: fixture, at: "")]
        )).first)
        let bytes = Array(block.logical.utf8)
        #expect(block.isolates.contains {
            String(decoding: bytes[$0.start_utf8..<$0.end_utf8], as: UTF8.self) == "README"
        })
    }

    @Test("Mac app sources contain zero hard-coded physical left/right layout calls and zero bidi control characters")
    func noHardCodedLeftRightOrBidiControls() throws {
        let macRoot = macSourcesRoot()
        let directories = [
            macRoot.appendingPathComponent("App"),
            macRoot.appendingPathComponent("Features"),
        ]

        let forbiddenPatterns = [
            #"\.padding\(\s*\.left\b"#,
            #"\.padding\(\s*\.right\b"#,
            #"alignment:\s*\.left\b"#,
            #"alignment:\s*\.right\b"#,
            #"horizontalAlignment:\s*\.left\b"#,
            #"horizontalAlignment:\s*\.right\b"#,
            #"Edge\.Set\.left\b"#,
            #"Edge\.Set\.right\b"#,
            #"NSMinXEdge|NSMaxXEdge"#,
        ]
        let regexes = try forbiddenPatterns.map { try NSRegularExpression(pattern: $0) }

        var swiftFileCount = 0
        for dir in directories {
            guard let enumerator = FileManager.default.enumerator(at: dir, includingPropertiesForKeys: nil) else {
                continue
            }
            for case let fileURL as URL in enumerator where fileURL.pathExtension == "swift" {
                swiftFileCount += 1
                let contents = try String(contentsOf: fileURL, encoding: .utf8)
                #expect(!HebrewBidi.containsBidiControlCharacters(contents), "Forbidden bidi control character in \(fileURL.lastPathComponent)")
                let range = NSRange(location: 0, length: (contents as NSString).length)
                for regex in regexes {
                    let match = regex.firstMatch(in: contents, range: range)
                    #expect(match == nil, "Hard-coded physical left/right layout found in \(fileURL.lastPathComponent): \(regex.pattern)")
                }
            }
        }
        #expect(swiftFileCount >= 7)

        // Verify MainShellView explicitly anchors RTL layoutDirection and Hebrew locale.
        let shellURL = macRoot.appendingPathComponent("Features/Shell/MainShellView.swift")
        let shellText = try String(contentsOf: shellURL, encoding: .utf8)
        #expect(shellText.contains(".environment(\\.layoutDirection, .rightToLeft)"))
        #expect(shellText.contains("Locale(identifier: \"he\")"))
    }
}
