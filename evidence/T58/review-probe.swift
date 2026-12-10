import Foundation
import KnoblerKit
import KnoblerMac

// Independent reviewer probe — does NOT reuse SpecsAcceptance / VoiceAcceptance,
// and uses only the PUBLIC API surface (internal VoiceCopy/SpecsCopy/VoiceFailure/SpecsFailure
// are intentionally not referenced).

@main
struct ReviewProbe {
    static var failures: [String] = []
    static func check(_ name: String, _ cond: Bool, _ detail: String = "") {
        print("\(cond ? "PASS" : "FAIL")  \(name)\(detail.isEmpty ? "" : "  \(detail)")")
        if !cond { failures.append(name) }
    }

    static func main() async {
        // ---- P1: mid-scalar UTF-8 caret snaps without U+FFFD ----
        let r1 = DictationSession.insert("API", into: "אבג", atUTF8: 1)
        check("P1 mid-scalar UTF-8 snap",
              r1.newText == "APIאבג" && !r1.newText.contains("\u{FFFD}") && r1.newCaretUTF8 == 3,
              "newText=\(r1.newText) caret=\(r1.newCaretUTF8)")

        // ---- P2: insert at offset below 0 and beyond end (clamping) ----
        let r2a = DictationSession.insert("X", into: "אבג", atUTF8: -5)
        let r2b = DictationSession.insert("X", into: "אבג", atUTF8: 999)
        check("P2 caret clamp low/high",
              r2a.newText == "Xאבג" && r2b.newText == "אבגX",
              "low=\(r2a.newText) high=\(r2b.newText)")

        // ---- P3: bidi control rejected in receiveTranscript (partial and final) ----
        let s3 = await MainActor.run { () -> Bool in
            let s = DictationSession()
            s.receiveTranscript("שלום \u{202B}API", isFinal: false)
            let partialOk = s.liveTranscript.isEmpty && s.lastErrorHebrew != nil
            s.receiveTranscript("שלום \u{202B}API", isFinal: true)
            let finalOk = s.state == .idle && s.pendingTranscript == nil && s.liveTranscript.isEmpty
            return partialOk && finalOk
        }
        check("P3 bidi rejection partial+final", s3)

        // ---- P4: clean transcript confirms and inserts at caret ----
        let r4 = await MainActor.run { () -> Bool in
            let s = DictationSession()
            s.receiveTranscript("בדיקה", isFinal: true)
            guard s.state == .pendingConfirmation,
                  let ins = s.confirm(into: "טקסט ", caretUTF8: "טקסט ".utf8.count) else { return false }
            return ins.newText == "טקסט בדיקה" && !s.hasPendingTranscript
        }
        check("P4 confirm inserts clean transcript", r4)

        // ---- P5: UTF-16 selection into the middle of a surrogate pair (emoji) snaps ----
        // "a😀b": UTF-16 = [0x61, 0xD83D, 0xDE00, 0x62]; location 2 splits the surrogate pair.
        let r5 = await MainActor.run { () -> Bool in
            let s = DictationSession()
            s.receiveTranscript("API", isFinal: true)
            guard let res = s.confirm(into: "a😀b", selectionUTF16: NSRange(location: 2, length: 0)) else { return false }
            return !res.insertion.newText.contains("\u{FFFD}")
        }
        check("P5 UTF-16 surrogate-pair selection snap (no U+FFFD)", r5)

        // ---- P6: englishTermRanges on plain English words and versioned token ----
        let p6a = DictationTranscriptProcessor.englishTermRanges(in: "בדיקת ה-API על שרת web")
        let p6b = DictationTranscriptProcessor.englishTermRanges(in: "מחברים את ה-API ל-daemon בגרסה v1.2.3")
        check("P6 english term isolation",
              p6a.count == 2 && p6b.count == 3,
              "plain=\(p6a.count) mixed=\(p6b.count)")

        // ---- P7: 4-backtick nested fence stays one block, byte-exact ----
        let nested = "````markdown\n```mermaid\ngraph TD\n  A --> B\n```\n````\n"
        let p7 = SpecDocumentParser.blocks(in: nested)
        let p7ok = p7.count == 1 && p7[0].text == nested
        check("P7 nested 4-backtick fence intact", p7ok, "blocks=\(p7.count)")

        // ---- P8: tilde fence + mermaid => prose/code/mermaid split, byte-exact ----
        let p8src = "טקסט\n\n~~~\n// הערה\nlet x = 1\n~~~\n\n```mermaid\ngraph TD\n  A --> B\n```\n"
        let p8b = SpecDocumentParser.blocks(in: p8src)
        let p8surf = SpecsFeatureView.previewBlocks(for: p8src)
        let p8ok = SpecUTF8.sameBytes(p8b.map(\.text).joined(), p8src)
            && p8surf.contains(where: { $0.surface == .code })
            && p8surf.contains(where: { $0.surface == .markdown && $0.logical.contains("```mermaid") })
        check("P8 prose/code/mermaid split byte-exact", p8ok, "blocks=\(p8b.count) surfaces=\(p8surf.count)")

        // ---- P9: held overlapping agent edit surfaced (stale) on accept, admitted on reject ----
        let r9 = await MainActor.run { () -> (Bool, Bool) in
            @MainActor func mkStore() -> (SpecWorkspaceStore, SpecWorkspaceDocument, Event) {
                let store = SpecWorkspaceStore()
                let d = store.newDocument(markdown: "# תוכנית\n\nשלב ראשון.\n")
                store.setDraft("# מפרט\n\nשלב ראשון.\n")
                try! store.submitDraft()
                let bytes = Array("# תוכנית\n\nשלב ראשון.\n".utf8)
                let needle = Array("תוכנית".utf8)
                var start = 0
                for i in 0...(bytes.count - needle.count) where Array(bytes[i..<(i+needle.count)]) == needle { start = i; break }
                let ev = Event(seq: UInt64.random(in: 1...1_000_000), project_id: "p", entity: d.id, rev: 1, kind: "plan.revised", at: "", causation_op_id: "x", prev_hash: "0", payload: ["author": .string("agent"), "base_revision": .number(0), "changes": .array([.object(["start_utf8": .number(Decimal(start)), "end_utf8": .number(Decimal(start + needle.count)), "replacement": .string("הצעה")])])])
                return (store, d, ev)
            }
            // accept path -> stale surfaced (not silently merged)
            let (s1, d1, ev1) = mkStore()
            s1.ingest([ev1])
            guard d1.heldRevisionCount == 1 else { return (false, false) }
            let own1 = d1.editor.changes.first!.id
            try! s1.accept(own1)
            let acceptOk = d1.heldRevisionCount == 0
                && d1.editor.baseRevision == 1
                && d1.editor.changes.isEmpty   // agent edit was NOT silently admitted
                && s1.statusHebrew?.contains("גרסה קודמת") == true  // stale surfaced
            // reject path -> admitted
            let (s2, d2, ev2) = mkStore()
            s2.ingest([ev2])
            let own2 = d2.editor.changes.first!.id
            try! s2.reject(own2)
            let rejectOk = d2.heldRevisionCount == 0
                && d2.editor.changes.count == 1
                && d2.editor.changes[0].author == .agent
                && d2.editor.workingText.contains("הצעה")
            return (acceptOk, rejectOk)
        }
        check("P9 held edit surfaced (stale) / admitted (reject)", r9.0 && r9.1, "accept=\(r9.0) reject=\(r9.1)")

        // ---- P10: bidi control in NEW agent document markdown rejected, no document created ----
        let r10 = await MainActor.run { () -> Bool in
            let store = SpecWorkspaceStore()
            store.ingest([Event(seq: 7777, project_id: "p", entity: "spec-new", rev: 1, kind: "plan.revised", at: "", causation_op_id: "x", prev_hash: "0", payload: ["author": .string("agent"), "base_revision": .number(0), "markdown": .string("שלום \u{202B}עולם")])])
            return store.documents.isEmpty && store.statusHebrew != nil
        }
        check("P10 bidi control in new agent doc rejected", r10)

        print("")
        print(failures.isEmpty ? "REVIEW PROBE RESULT: pass" : "REVIEW PROBE RESULT: fail — \(failures)")
        if !failures.isEmpty { Foundation.exit(1) }
    }
}
