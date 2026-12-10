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
