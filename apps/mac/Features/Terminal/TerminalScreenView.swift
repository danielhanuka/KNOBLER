// The only file that touches the terminal engine. SwiftTerm exports names such
// as `Color` that collide with SwiftUI, so keep the import confined here.
#if canImport(SwiftTerm)
import AppKit
import SwiftTerm
import SwiftUI

/// Clipboard text for a SwiftTerm selection.
///
/// `getSelection()` drops the linefeed that only moved the cursor onto the
/// next row, and the method is not `open`, so Copy cannot override it.
/// A selection of the whole buffer gets those linefeeds back. Any narrower
/// selection is returned unchanged, in logical order.
enum TerminalClipboard {
    static func preservingLineEndings(selection: String, snapshot: TerminalContentSnapshot) -> String {
        let rows = snapshot.rows
        guard let lastContent = rows.last(where: { !$0.text.isEmpty }) else { return selection }

        var parts: [String] = []
        var current = ""
        var started = false
        for row in rows where row.absoluteRow <= lastContent.absoluteRow {
            if row.isWrapped && started {
                current += row.text
            } else {
                if started { parts.append(current) }
                current = row.text
                started = true
            }
        }
        if started { parts.append(current) }
        let plain = parts.joined(separator: "\n")
        guard selection == plain else { return selection }

        let gap = snapshot.cursorRow - lastContent.absoluteRow
        guard gap > 0, snapshot.cursorColumn == 0 else { return selection }
        if rows.first(where: { $0.absoluteRow == snapshot.cursorRow })?.isWrapped == true {
            return selection
        }
        return plain + String(repeating: "\n", count: gap)
    }
}

/// `copy(_:)` is the platform clipboard. SwiftTerm's own copy writes the
/// selection without the cursor linefeed the Hebrew fixture requires.
final class LogicalCopyTerminalView: TerminalView {
    override func copy(_ sender: Any) {
        guard let selected = getSelection() else {
            super.copy(sender)
            return
        }
        let text: String
        if let snapshot = terminalContentSnapshot(region: .all),
           selectionCoversEntireBuffer(snapshot) {
            text = TerminalClipboard.preservingLineEndings(selection: selected, snapshot: snapshot)
        } else {
            text = selected
        }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    /// `selectAll` starts at column 0 of row 0 and ends on the last column of
    /// the last buffer row. `selectedRange()` strides by the screen height.
    /// A narrower selection keeps SwiftTerm's text, including a line the user
    /// did not extend past.
    private func selectionCoversEntireBuffer(_ snapshot: TerminalContentSnapshot) -> Bool {
        let range = selectedRange()
        let lineCount = snapshot.rows.count
        let screenRows = snapshot.dimensions.rows
        let cols = snapshot.dimensions.cols
        guard range.location == 0, lineCount > 0, screenRows > 0, cols > 0 else { return false }
        let selectAllLength = (lineCount - 1) * screenRows + (cols - 1)
        return range.length == selectAllLength
    }
}

/// SwiftTerm's native view wired to a daemon-owned PTY.
@MainActor
public final class DaemonTerminalView: NSView, TerminalScreen, @preconcurrency TerminalViewDelegate {
    public static let scrollbackLines = 20_000

    public let terminalView: TerminalView
    private weak var model: TerminalSessionModel?

    public init(model: TerminalSessionModel, frame: NSRect = NSRect(x: 0, y: 0, width: 640, height: 400)) {
        // HEB rule 4: a terminal is an LTR, left-aligned block. Hebrew runs inside
        // a line are still reordered for display; storage and copy stay logical.
        let bidi = BidiPresentationState(
            supportMode: .implicit,
            autodetectDirection: false,
            fallbackDirection: .leftToRight
        )
        let options = TerminalOptions(scrollback: Self.scrollbackLines, initialBidiState: bidi)
        terminalView = LogicalCopyTerminalView(frame: frame, font: nil, options: options)
        self.model = model
        super.init(frame: frame)
        terminalView.autoresizingMask = [.width, .height]
        userInterfaceLayoutDirection = .leftToRight
        terminalView.userInterfaceLayoutDirection = .leftToRight
        addSubview(terminalView)
        terminalView.terminalDelegate = self
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not used") }

    public func feed(_ text: String) { terminalView.feed(text: text) }

    public func scroll(toFraction fraction: Double) {
        let clamped = min(max(fraction, 0), 1)
        terminalView.scroll(toPosition: clamped)
    }

    public func send(source: TerminalView, data: ArraySlice<UInt8>) { model?.send(Array(data)) }

    public func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {
        model?.resize(rows: newRows, cols: newCols)
    }

    public func setTerminalTitle(source: TerminalView, title: String) {}
    public func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
    public func scrolled(source: TerminalView, position: Double) { model?.viewportScrolled(to: position) }
    public func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}

    // Program output is untrusted: it neither reads nor writes the clipboard
    // (OSC 52) and does not open links. The owner's own copy and paste still work.
    public func clipboardCopy(source: TerminalView, content: Data) {}
    public func clipboardRead(source: TerminalView) -> Data? { nil }
    public func requestOpenLink(source: TerminalView, link: String, params: [String: String]) {}
    public func iTermContent(source: TerminalView, content: ArraySlice<UInt8>) {}
}

struct TerminalScreenRepresentable: NSViewRepresentable {
    let model: TerminalSessionModel

    func makeNSView(context: Context) -> DaemonTerminalView {
        let view = DaemonTerminalView(model: model)
        // Attaching publishes model state, so do it outside this view update.
        DispatchQueue.main.async { [weak view] in
            guard let view else { return }
            model.attach(view)
            view.window?.makeFirstResponder(view.terminalView)
        }
        return view
    }

    func updateNSView(_ nsView: DaemonTerminalView, context: Context) {}
}
#endif
