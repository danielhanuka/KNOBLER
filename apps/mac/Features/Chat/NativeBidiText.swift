import AppKit
import SwiftUI
import KnoblerKit

/// Sets direction through text attributes so selection and copy retain the logical string.
@MainActor
struct NativeBidiText: NSViewRepresentable {
    let logical: String
    let direction: ParagraphDirection
    var isolates: [UTF8IsolationRange]? = nil

    static func attributedText(
        _ logical: String, direction: ParagraphDirection, isolates: [UTF8IsolationRange]? = nil
    ) -> NSAttributedString {
        let paragraph = NSMutableParagraphStyle()
        paragraph.baseWritingDirection = direction == .rtl ? .rightToLeft : .leftToRight
        paragraph.alignment = direction == .rtl ? .right : .left
        paragraph.lineBreakMode = .byWordWrapping
        let result = NSMutableAttributedString(string: logical, attributes: [
            .paragraphStyle: paragraph,
            .font: NSFont.systemFont(ofSize: NSFont.smallSystemFontSize),
            .foregroundColor: NSColor.labelColor,
        ])
        let bytes = Array(logical.utf8)
        let ranges = isolates ?? HebrewBidi.detectIsolationRanges(in: logical)
        guard HebrewBidi.validateIsolationRanges(ranges, in: logical) else { return result }
        for range in ranges {
            let start = String(decoding: bytes[..<range.start_utf8], as: UTF8.self).utf16.count
            let length = String(decoding: bytes[range.start_utf8..<range.end_utf8], as: UTF8.self).utf16.count
            result.addAttribute(.writingDirection,
                                value: [NSWritingDirection.leftToRight.rawValue | NSWritingDirectionFormatType.embedding.rawValue],
                                range: NSRange(location: start, length: length))
        }
        return result
    }

    func makeNSView(context: Context) -> NSTextField {
        let field = NSTextField(wrappingLabelWithString: logical)
        field.isSelectable = true
        field.maximumNumberOfLines = 0
        return field
    }

    func updateNSView(_ field: NSTextField, context: Context) {
        field.attributedStringValue = Self.attributedText(logical, direction: direction, isolates: isolates)
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView field: NSTextField, context: Context) -> CGSize? {
        guard let width = proposal.width, width > 0 else { return nil }
        let size = field.cell?.cellSize(forBounds: CGRect(x: 0, y: 0, width: width, height: .greatestFiniteMagnitude))
        return CGSize(width: width, height: ceil(size?.height ?? field.intrinsicContentSize.height))
    }
}
