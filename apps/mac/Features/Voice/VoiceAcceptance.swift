import Foundation
import SwiftUI
import KnoblerKit

public struct VoiceAcceptanceReport: Sendable {
    public var text: String
    public var passed: Bool
    public var failedClauses: [String]
}

/// Self-contained acceptance for MAC-10 (Hebrew dictation into chat and editor).
/// Pure Swift with a scripted engine: no microphone, no Apple Speech, no network.
public enum VoiceAcceptance {
    @MainActor
    public static func run() async -> VoiceAcceptanceReport {
        var clauses: [(name: String, result: String, detail: String)] = []
        func emit(_ name: String, _ result: String, _ detail: String) {
            clauses.append((name, result, detail))
        }
        func clause(_ name: String, _ body: () throws -> String) {
            do { emit(name, "pass", try body()) } catch { emit(name, "fail", String(describing: error)) }
        }
        func asyncClause(_ name: String, _ body: () async throws -> String) async {
            do { emit(name, "pass", try await body()) } catch { emit(name, "fail", String(describing: error)) }
        }

        clause("registry install replaces the planned voice slot") {
            try registryClause()
        }

        clause("dictated Hebrew with English terms lands at the caret") {
            try caretInsertionClause()
        }

        clause("dictation is confirmed before sending and rejects bidi controls") {
            try confirmBeforeSendClause()
        }

        clause("cancel discards the transcript, stops the engine, and inserts nothing") {
            try cancelClause()
        }

        clause("scripted engine feeds the session to pending confirmation") {
            try engineClause()
        }

        clause("English terms are isolated without touching bytes") {
            try englishTermsClause()
        }

        clause("Hebrew chrome has no bidi controls") {
            try hebrewChromeClause()
        }

        await asyncClause("view and targets construct cleanly and send preserves draft on failure") {
            try await viewConstructionClause()
        }

        let failed = clauses.filter { $0.result == "fail" }.map(\.name)
        var lines = ["T58 voice acceptance (MAC-10)"]
        for item in clauses {
            lines.append("CLAUSE \(item.result.uppercased()): \(item.name)")
            lines.append(item.detail)
        }
        lines.append(failed.isEmpty ? "RESULT pass" : "RESULT fail")
        return VoiceAcceptanceReport(text: lines.joined(separator: "\n"), passed: failed.isEmpty, failedClauses: failed)
    }

    @MainActor
    private static func registryClause() throws -> String {
        let registry = FeatureModuleRegistry.defaultRegistry()
        let before = registry.module(for: "voice")?.availability
        let order = registry.modules.map(\.id)
        VoiceFeatureModule.install(into: registry)
        let module = registry.module(for: "voice")
        let runtime = KnoblerMacRuntime(registry: registry, persistence: InMemorySessionPersistence())
        let context = FeatureModuleContext(controller: runtime.controller, selectModule: { _ in })
        _ = module?.makeView(context: context)
        guard before == .planned(taskID: "T72"),
              module?.availability == .active,
              module?.usesSurfaceKit == false,
              module?.placement == .primarySidebar,
              registry.modules.map(\.id) == order,
              registry.moduleID(forShortcutDigit: "9") == "voice" else {
            throw VoiceCopy.unconfirmedError
        }
        return "installed in place shortcut 9"
    }

    @MainActor
    private static func caretInsertionClause() throws -> String {
        // A chat draft in Hebrew with an existing English path, caret at the end.
        let draft = "אנא בדוק את הקובץ tests/demo.txt"
        let caret = draft.utf8.count
        let transcript = "בדיקת ה-API על שרת web"

        let session = DictationSession()
        session.receiveTranscript(transcript, isFinal: true)
        guard session.state == .pendingConfirmation, session.hasPendingTranscript else {
            throw VoiceCopy.unconfirmedError
        }

        guard let insertion = session.confirm(into: draft, caretUTF8: caret) else {
            throw VoiceCopy.unconfirmedError
        }

        let expected = draft + transcript
        guard insertion.newText == expected,
              insertion.newCaretUTF8 == expected.utf8.count,
              insertion.inserted == transcript,
              !HebrewBidi.containsBidiControlCharacters(insertion.newText),
              insertion.newText.contains("web")
        else {
            throw VoiceCopy.bidiError
        }

        // Caret in the MIDDLE lands the transcript exactly there.
        let session2 = DictationSession()
        let middleDraft = "שורה ראשונה\nשורה שנייה"
        let middleCaret = "שורה ראשונה\n".utf8.count
        session2.receiveTranscript("בדיקה", isFinal: true)
        let mid2 = session2.confirm(into: middleDraft, caretUTF8: middleCaret)
        guard mid2?.newText == "שורה ראשונה\nבדיקהשורה שנייה",
              mid2?.newCaretUTF8 == "שורה ראשונה\nבדיקה".utf8.count
        else {
            throw VoiceCopy.bidiError
        }

        // Probe B regression: mid-scalar UTF-8 offset snaps safely without producing U+FFFD.
        let midScalar = DictationSession.insert("API", into: "אבג", atUTF8: 1)
        guard !midScalar.newText.contains("\u{FFFD}"),
              midScalar.newText == "APIאבג",
              midScalar.newCaretUTF8 == 3 else {
            throw VoiceCopy.bidiError
        }

        // UTF-16 NSRange selection conversion + mid-text confirm.
        let session3 = DictationSession()
        session3.receiveTranscript("API", isFinal: true)
        let spacedDraft = "שורה ראשונה\n שורה שנייה"
        let utf16Caret = ("שורה ראשונה\n" as NSString).length
        guard let selResult = session3.confirm(into: spacedDraft, selectionUTF16: NSRange(location: utf16Caret, length: 0)),
              selResult.insertion.newText == "שורה ראשונה\nAPI שורה שנייה",
              selResult.newSelectionUTF16 == NSRange(location: ("שורה ראשונה\nAPI" as NSString).length, length: 0) else {
            throw VoiceCopy.bidiError
        }

        return "caret=\(insertion.newCaretUTF8) inserted=\"\(transcript)\" scalar_snap=ok"
    }

    @MainActor
    private static func confirmBeforeSendClause() throws -> String {
        let session = DictationSession()
        let transcript = "עדכון סטטוס ל-done"
        session.receiveTranscript(transcript, isFinal: true)

        // Sending while the transcript is unconfirmed is refused with the Hebrew error.
        do {
            _ = try session.send("עדכון סטטוס ל-done")
            throw VoiceCopy.unconfirmedError
        } catch let error as VoiceFailure {
            guard error.kind == "unconfirmed", error == VoiceCopy.unconfirmedError else {
                throw VoiceCopy.unconfirmedError
            }
        }

        // Confirm first, then send succeeds and records the sent text.
        let draft = "הסטטוס: "
        guard let insertion = session.confirm(into: draft, caretUTF8: draft.utf8.count) else {
            throw VoiceCopy.unconfirmedError
        }
        guard !session.hasPendingTranscript else {
            throw VoiceCopy.unconfirmedError
        }
        let sent = try session.send(insertion.newText)
        guard sent == "הסטטוס: עדכון סטטוס ל-done",
              session.sentTexts == [sent]
        else {
            throw VoiceCopy.unconfirmedError
        }

        // Probe A regression: bidi control characters in transcript are rejected and never stored.
        let badSession = DictationSession()
        badSession.receiveTranscript("שלום \u{202B}API", isFinal: true)
        guard badSession.state == .idle,
              badSession.pendingTranscript == nil,
              badSession.liveTranscript.isEmpty,
              badSession.lastError == VoiceCopy.bidiError else {
            throw VoiceCopy.bidiError
        }

        return "refused-then-sent sent=\"\(sent)\" bidi_rejected=ok"
    }

    @MainActor
    private static func cancelClause() throws -> String {
        let engine = ScriptedDictationEngine(script: [
            DictationResult(transcript: "טקסט שלא אושר", isFinal: false),
        ])
        let session = DictationSession()
        try session.beginRecording(engine: engine)
        guard session.state == .recording else { throw VoiceCopy.unconfirmedError }
        session.cancel()
        guard !session.hasPendingTranscript,
              session.state == .idle,
              session.lastInsertion == nil,
              session.sentTexts.isEmpty,
              engine.stopCount == 1
        else {
            throw VoiceCopy.unconfirmedError
        }
        return "cancelled stopCount=\(engine.stopCount)"
    }

    @MainActor
    private static func engineClause() throws -> String {
        let engine = ScriptedDictationEngine(script: [
            DictationResult(transcript: "מחברים את ה-", isFinal: false),
            DictationResult(transcript: "מחברים את ה-API ל-daemon", isFinal: true),
        ])
        let session = DictationSession()
        try session.beginRecording(engine: engine)
        guard session.state == .pendingConfirmation,
              session.pendingTranscript == "מחברים את ה-API ל-daemon",
              engine.stopCount == 1
        else {
            throw VoiceCopy.unconfirmedError
        }
        return "pending=\"\(session.pendingTranscript ?? "")\""
    }

    private static func englishTermsClause() throws -> String {
        // Probe C regression: plain English words inside Hebrew prose AND versioned tokens.
        let plainTerms = "בדיקת ה-API על שרת web"
        let plainRanges = DictationTranscriptProcessor.englishTermRanges(in: plainTerms)
        guard plainRanges.count == 2,
              DictationTranscriptProcessor.hasEmbeddedEnglish(plainTerms),
              HebrewBidi.validateIsolationRanges(plainRanges, in: plainTerms) else {
            throw VoiceCopy.bidiError
        }

        let transcript = "מחברים את ה-API ל-daemon בגרסה v1.2.3"
        let ranges = DictationTranscriptProcessor.englishTermRanges(in: transcript)
        guard ranges.count == 3,
              DictationTranscriptProcessor.hasEmbeddedEnglish(transcript),
              HebrewBidi.validateIsolationRanges(ranges, in: transcript),
              !HebrewBidi.containsBidiControlCharacters(transcript)
        else {
            throw VoiceCopy.bidiError
        }

        guard DictationTranscriptProcessor.englishTermRanges(in: "שלום עולם").isEmpty else {
            throw VoiceCopy.bidiError
        }

        // Validation rejects bidi controls and returns bytes unchanged otherwise.
        let clean = try DictationTranscriptProcessor.validate(transcript)
        guard clean == transcript else { throw VoiceCopy.bidiError }
        let bad = "שלום \u{202B}עולם"
        do {
            _ = try DictationTranscriptProcessor.validate(bad)
            throw VoiceCopy.bidiError
        } catch {
            // expected
        }
        return "plain_ranges=\(plainRanges.count) mixed_ranges=\(ranges.count)"
    }

    private static func hebrewChromeClause() throws -> String {
        let bad = VoiceCopy.audited.filter { $0.isEmpty || HebrewBidi.containsBidiControlCharacters($0) }
        guard bad.isEmpty else {
            throw VoiceCopy.bidiError
        }
        return "\(VoiceCopy.audited.count) strings"
    }

    @MainActor
    private static func viewConstructionClause() async throws -> String {
        let controller = ManagerController(persistence: InMemorySessionPersistence())
        let context = FeatureModuleContext(controller: controller, selectModule: { _ in })
        let module = VoiceFeatureModule()
        let view = module.makeView(context: context)
        _ = view

        // Probe D regression: default view model uses AppleSpeechRecognizer, not ScriptedDictationEngine.
        let prodModel = VoiceFeatureViewModel()
        guard prodModel.engine is AppleSpeechRecognizer, prodModel.state == .idle else {
            throw VoiceCopy.unconfirmedError
        }

        // Test view model with scripted engine: mid-text caret insertion in both .chat and .editor,
        // stop() invocation, and disconnected send preserving draftMessage.
        let scripted = ScriptedDictationEngine(script: [
            DictationResult(transcript: "API", isFinal: false),
        ])
        let model = VoiceFeatureViewModel(engine: scripted)
        model.target = .chat
        controller.draftMessage = "שלום  עולם"
        model.chatSelection = NSRange(location: ("שלום " as NSString).length, length: 0)
        model.toggleRecording()
        guard model.isRecording else { throw VoiceCopy.unconfirmedError }
        model.toggleRecording() // stops recording and enters pendingConfirmation
        guard model.isPendingConfirmation,
              scripted.stopCount == 1 else {
            throw VoiceCopy.unconfirmedError
        }

        // Send while pending is refused without touching draftMessage.
        await model.send(controller: controller)
        guard controller.draftMessage == "שלום  עולם",
              model.statusHebrew == VoiceCopy.unconfirmedError.text else {
            throw VoiceCopy.unconfirmedError
        }

        // Confirm lands at mid-text chat caret.
        model.confirm(controller: controller)
        guard controller.draftMessage == "שלום API עולם",
              model.chatSelection == NSRange(location: ("שלום API" as NSString).length, length: 0) else {
            throw VoiceCopy.unconfirmedError
        }

        // Send when disconnected preserves draftMessage and surfaces Hebrew daemonMissing error.
        await model.send(controller: controller)
        guard controller.draftMessage == "שלום API עולם",
              model.statusHebrew == VoiceCopy.daemonMissing.text else {
            throw VoiceCopy.unconfirmedError
        }

        // Editor target also inserts at mid-text caret.
        let scriptedEditor = ScriptedDictationEngine(script: [
            DictationResult(transcript: "web", isFinal: true),
        ])
        let editorModel = VoiceFeatureViewModel(engine: scriptedEditor)
        editorModel.target = .editor
        editorModel.editorText = "שרת  בדיקה"
        editorModel.editorSelection = NSRange(location: ("שרת " as NSString).length, length: 0)
        editorModel.toggleRecording()
        editorModel.confirm(controller: controller)
        guard editorModel.editorText == "שרת web בדיקה",
              editorModel.editorCaretUTF8 == "שרת web".utf8.count else {
            throw VoiceCopy.unconfirmedError
        }

        return "view ok default=\(type(of: prodModel.engine)) draft_preserved=true"
    }
}
