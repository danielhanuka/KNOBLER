import AppKit
import SwiftUI

/// Native plain-text editor backed by `NSTextView` that exposes the current UTF-16 selection
/// (`NSRange`) so voice dictation and specs co-editing insert at the exact caret (HEB-05, HEB-08).
@MainActor
public struct CaretTextEditor: NSViewRepresentable {
    @Binding public var text: String
    @Binding public var selection: NSRange
    public let label: String

    public init(text: Binding<String>, selection: Binding<NSRange>, label: String) {
        self._text = text
        self._selection = selection
        self.label = label
    }

    public func makeCoordinator() -> Coordinator {
        Coordinator(parent: self)
    }

    public func makeNSView(context: Context) -> NSScrollView {
        let scrollView = NSScrollView()
        scrollView.hasVerticalScroller = true
        scrollView.hasHorizontalScroller = false
        scrollView.borderType = .bezelBorder
        scrollView.drawsBackground = true

        let textView = NSTextView()
        textView.isEditable = true
        textView.isSelectable = true
        textView.isRichText = false
        textView.allowsUndo = true
        textView.isAutomaticQuoteSubstitutionEnabled = false
        textView.isAutomaticDashSubstitutionEnabled = false
        textView.isAutomaticTextReplacementEnabled = false
        textView.isAutomaticSpellingCorrectionEnabled = false
        textView.font = .monospacedSystemFont(ofSize: NSFont.systemFontSize, weight: .regular)
        textView.textColor = .textColor
        textView.backgroundColor = .textBackgroundColor
        textView.drawsBackground = true
        textView.baseWritingDirection = .natural
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]
        textView.textContainer?.widthTracksTextView = true
        textView.setAccessibilityLabel(label)
        textView.delegate = context.coordinator
        textView.string = text

        let initialSelection = Self.clampedSelection(selection, for: text)
        textView.setSelectedRange(initialSelection)

        scrollView.documentView = textView
        context.coordinator.textView = textView
        return scrollView
    }

    public func updateNSView(_ scrollView: NSScrollView, context: Context) {
        context.coordinator.parent = self
        guard let textView = context.coordinator.textView else { return }

        if textView.accessibilityLabel() != label {
            textView.setAccessibilityLabel(label)
        }

        let targetSelection = Self.clampedSelection(selection, for: text)
        if !textView.string.utf8.elementsEqual(text.utf8) {
            context.coordinator.isUpdating = true
            textView.string = text
            textView.setSelectedRange(targetSelection)
            context.coordinator.isUpdating = false
        } else if selection.location != NSNotFound && textView.selectedRange() != targetSelection {
            context.coordinator.isUpdating = true
            textView.setSelectedRange(targetSelection)
            context.coordinator.isUpdating = false
        }
    }

    private static func clampedSelection(_ range: NSRange, for text: String) -> NSRange {
        let utf16Length = (text as NSString).length
        guard range.location != NSNotFound else {
            return NSRange(location: utf16Length, length: 0)
        }
        let loc = min(max(range.location, 0), utf16Length)
        let len = min(max(range.length, 0), utf16Length - loc)
        return NSRange(location: loc, length: len)
    }

    @MainActor
    public final class Coordinator: NSObject, NSTextViewDelegate {
        var parent: CaretTextEditor
        weak var textView: NSTextView?
        var isUpdating = false

        init(parent: CaretTextEditor) {
            self.parent = parent
        }

        public func textDidChange(_ notification: Notification) {
            guard !isUpdating, let textView else { return }
            let updated = textView.string
            if !parent.text.utf8.elementsEqual(updated.utf8) {
                parent.text = updated
            }
            let currentRange = textView.selectedRange()
            if parent.selection != currentRange {
                parent.selection = currentRange
            }
        }

        public func textViewDidChangeSelection(_ notification: Notification) {
            guard !isUpdating, let textView else { return }
            let currentRange = textView.selectedRange()
            if parent.selection != currentRange {
                parent.selection = currentRange
            }
        }
    }
}
