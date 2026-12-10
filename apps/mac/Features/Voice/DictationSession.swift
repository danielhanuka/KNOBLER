import Foundation
import KnoblerKit

/// Result of inserting a confirmed transcript at a caret position.
public struct DictationCaretInsertion: Equatable, Sendable {
    public var newText: String
    public var newCaretUTF8: Int
    public var inserted: String

    public init(newText: String, newCaretUTF8: Int, inserted: String) {
        self.newText = newText
        self.newCaretUTF8 = newCaretUTF8
        self.inserted = inserted
    }
}

/// Dictation lifecycle: record → pending confirmation → confirm (insert at caret) or cancel.
/// A dictated transcript never becomes a message until it is confirmed; `send` refuses
/// while a transcript is pending (MAC-10).
@MainActor
public final class DictationSession: ObservableObject {
    public enum State: Equatable {
        case idle
        case recording
        case pendingConfirmation
    }

    @Published public private(set) var state: State = .idle
    @Published public private(set) var liveTranscript: String = ""
    @Published public private(set) var pendingTranscript: String?
    @Published public private(set) var lastInsertion: DictationCaretInsertion?
    @Published internal private(set) var lastError: VoiceFailure?
    public private(set) var sentTexts: [String] = []
    public var onLiveTranscriptChange: ((String) -> Void)?
    private var activeEngine: (any DictationEngine)?

    public var lastErrorHebrew: String? { lastError?.text }

    public init() {}

    // MARK: - Recording

    public func beginRecording(engine: any DictationEngine) throws {
        activeEngine?.stop()
        liveTranscript = ""
        pendingTranscript = nil
        lastError = nil
        state = .recording
        activeEngine = engine
        engine.onTranscript = { [weak self] result in
            if Thread.isMainThread {
                MainActor.assumeIsolated {
                    self?.receiveTranscript(result.transcript, isFinal: result.isFinal)
                }
            } else {
                DispatchQueue.main.async { [weak self] in
                    MainActor.assumeIsolated {
                        self?.receiveTranscript(result.transcript, isFinal: result.isFinal)
                    }
                }
            }
        }
        do {
            try engine.start()
        } catch {
            activeEngine = nil
            state = .idle
            lastError = VoiceFailure.from(error)
            throw error
        }
    }

    /// Feeds one fragment. Partial fragments update the live text; a final fragment
    /// moves the whole transcript to pending confirmation. Rejects forbidden bidi controls (HEB-05).
    public func receiveTranscript(_ text: String, isFinal: Bool) {
        let validated: String
        do {
            validated = try DictationTranscriptProcessor.validate(text)
        } catch {
            lastError = (error as? VoiceFailure) ?? VoiceCopy.bidiError
            if isFinal {
                activeEngine?.stop()
                activeEngine = nil
                liveTranscript = ""
                pendingTranscript = nil
                state = .idle
            }
            return
        }

        lastError = nil
        liveTranscript = validated
        onLiveTranscriptChange?(validated)
        if state == .idle {
            state = .recording
        }
        if isFinal {
            finishRecording()
        }
    }

    public func finishRecording() {
        activeEngine?.stop()
        activeEngine = nil
        let transcript = liveTranscript.trimmingCharacters(in: .whitespacesAndNewlines)
        if transcript.isEmpty {
            pendingTranscript = nil
            state = .idle
        } else {
            pendingTranscript = transcript
            state = .pendingConfirmation
        }
    }

    public func cancel() {
        activeEngine?.stop()
        activeEngine = nil
        pendingTranscript = nil
        liveTranscript = ""
        lastError = nil
        state = .idle
    }

    // MARK: - Confirmation and send

    /// Inserts the pending transcript at `caretUTF8` in `text`, returning the new text
    /// and the advanced caret. Returns `nil` when nothing is pending confirmation.
    public func confirm(into text: String, caretUTF8: Int) -> DictationCaretInsertion? {
        guard let transcript = pendingTranscript else { return nil }
        guard !HebrewBidi.containsBidiControlCharacters(transcript) else {
            pendingTranscript = nil
            state = .idle
            lastError = VoiceCopy.bidiError
            return nil
        }
        pendingTranscript = nil
        state = .idle
        let insertion = Self.insert(transcript, into: text, atUTF8: caretUTF8)
        lastInsertion = insertion
        return insertion
    }

    /// Inserts the pending transcript at a UTF-16 `NSRange` selection in `text`, returning
    /// both the UTF-8 insertion record and the updated collapsed UTF-16 selection.
    public func confirm(
        into text: String,
        selectionUTF16: NSRange
    ) -> (insertion: DictationCaretInsertion, newSelectionUTF16: NSRange)? {
        guard let transcript = pendingTranscript else { return nil }
        guard !HebrewBidi.containsBidiControlCharacters(transcript) else {
            pendingTranscript = nil
            state = .idle
            lastError = VoiceCopy.bidiError
            return nil
        }
        let range = Self.utf8Range(forUTF16Selection: selectionUTF16, in: text)
        pendingTranscript = nil
        state = .idle
        let insertion = Self.replace(utf8Range: range, with: transcript, in: text)
        lastInsertion = insertion
        let newSelection = Self.utf16Range(forUTF8Offset: insertion.newCaretUTF8, in: insertion.newText)
        return (insertion, newSelection)
    }

    /// Whether a send is allowed: true only after the pending transcript was confirmed or cancelled.
    public var hasPendingTranscript: Bool { pendingTranscript != nil }

    /// Sends the current text. Refuses (with a Hebrew error) while a transcript is unconfirmed.
    @discardableResult
    public func send(_ text: String) throws -> String {
        guard pendingTranscript == nil else {
            throw VoiceCopy.unconfirmedError
        }
        sentTexts.append(text)
        return text
    }

    // MARK: - Pure UTF-8 / UTF-16 insertion

    /// Snaps `offset` backward to the nearest valid UTF-8 scalar boundary inside `bytes`.
    nonisolated public static func snapToScalarBoundaryUTF8(_ offset: Int, in bytes: [UInt8]) -> Int {
        var clamped = min(max(offset, 0), bytes.count)
        while clamped > 0 && clamped < bytes.count && (bytes[clamped] & 0xC0) == 0x80 {
            clamped -= 1
        }
        return clamped
    }

    /// Replaces `utf8Range` (snapped to scalar boundaries) with `transcript`, preserving exact bytes.
    nonisolated public static func replace(
        utf8Range: Range<Int>,
        with transcript: String,
        in text: String
    ) -> DictationCaretInsertion {
        let utf8 = Array(text.utf8)
        let start = snapToScalarBoundaryUTF8(utf8Range.lowerBound, in: utf8)
        let end = max(start, snapToScalarBoundaryUTF8(utf8Range.upperBound, in: utf8))
        var result: [UInt8] = []
        result.reserveCapacity(start + transcript.utf8.count + (utf8.count - end))
        result.append(contentsOf: utf8[0..<start])
        result.append(contentsOf: transcript.utf8)
        result.append(contentsOf: utf8[end..<utf8.count])
        let newText = String(decoding: result, as: UTF8.self)
        return DictationCaretInsertion(
            newText: newText,
            newCaretUTF8: start + transcript.utf8.count,
            inserted: transcript
        )
    }

    /// Inserts `transcript` at the UTF-8 offset `caretUTF8` (snapped to a scalar boundary),
    /// preserving exact bytes, and returns the text plus the caret advanced past the insertion (HEB-05, HEB-08).
    nonisolated public static func insert(_ transcript: String, into text: String, atUTF8 caretUTF8: Int) -> DictationCaretInsertion {
        let utf8 = Array(text.utf8)
        let caret = snapToScalarBoundaryUTF8(caretUTF8, in: utf8)
        return replace(utf8Range: caret..<caret, with: transcript, in: text)
    }

    /// Converts an AppKit UTF-16 `NSRange` into a valid UTF-8 byte range inside `text`.
    /// `NSNotFound` maps to the end of `text`.
    nonisolated public static func utf8Range(forUTF16Selection selection: NSRange, in text: String) -> Range<Int> {
        let totalUTF8 = text.utf8.count
        guard selection.location != NSNotFound else {
            return totalUTF8..<totalUTF8
        }
        let totalUTF16 = text.utf16.count
        let clampedLoc = min(max(selection.location, 0), totalUTF16)
        let clampedEnd = min(max(clampedLoc + max(selection.length, 0), clampedLoc), totalUTF16)

        func utf8Offset(forUTF16 utf16Offset: Int) -> Int {
            let rawIdx = String.Index(utf16Offset: utf16Offset, in: text)
            let scalarIdx = rawIdx.samePosition(in: text.unicodeScalars) ?? {
                var probe = utf16Offset
                while probe > 0 {
                    probe -= 1
                    let candidate = String.Index(utf16Offset: probe, in: text)
                    if let aligned = candidate.samePosition(in: text.unicodeScalars) {
                        return aligned
                    }
                }
                return text.startIndex
            }()
            return text.utf8.distance(from: text.startIndex, to: scalarIdx)
        }

        let start = utf8Offset(forUTF16: clampedLoc)
        let end = max(start, utf8Offset(forUTF16: clampedEnd))
        return start..<end
    }

    /// Converts a UTF-8 byte offset inside `text` to a collapsed UTF-16 `NSRange`.
    nonisolated public static func utf16Range(forUTF8Offset offset: Int, in text: String) -> NSRange {
        let utf8Bytes = Array(text.utf8)
        let snapped = snapToScalarBoundaryUTF8(offset, in: utf8Bytes)
        let idx = text.utf8.index(text.startIndex, offsetBy: snapped)
        let utf16Loc = text.utf16.distance(from: text.startIndex, to: idx)
        return NSRange(location: utf16Loc, length: 0)
    }
}
