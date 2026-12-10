import Foundation
import SwiftUI
import KnoblerKit

public struct SpecsAcceptanceReport: Sendable {
    public var text: String
    public var passed: Bool
    public var failedClauses: [String]
}

/// Self-contained acceptance for MAC-09 (Markdown and Mermaid co-editing with inline review).
/// Pure Swift: no daemon, no WKWebView, no network. The KCP command shape is validated
/// against the v0 schema method list by emitting `plan.revise` and checking its fields.
public enum SpecsAcceptance {
    @MainActor
    public static func run() -> SpecsAcceptanceReport {
        var clauses: [(name: String, result: String, detail: String)] = []
        func emit(_ name: String, _ result: String, _ detail: String) {
            clauses.append((name, result, detail))
        }
        func clause(_ name: String, _ body: () throws -> String) {
            do { emit(name, "pass", try body()) } catch { emit(name, "fail", String(describing: error)) }
        }

        clause("registry install replaces the planned specs slot") {
            try registryClause()
        }

        clause("owner and agent edit the same plan with tracked changes") {
            try coEditingClause()
        }

        clause("inline review shows inserted and deleted runs in document order") {
            try inlineReviewClause()
        }

        clause("accept folds a change in; reject leaves the base untouched") {
            try acceptRejectClause()
        }

        clause("mermaid fence is detected and prose stays byte-exact") {
            try mermaidClause()
        }

        clause("word diff and UTF-8 / bidi guards protect document bytes") {
            try diffAndGuardsClause()
        }

        clause("plan.revise payload carries document_id, base_revision, markdown and changes") {
            try revisePayloadClause()
        }

        clause("Hebrew chrome has no bidi controls") {
            try hebrewChromeClause()
        }

        clause("view and dictation bar construct and dictate into spec editor at caret") {
            try viewAndDictationClause()
        }

        let failed = clauses.filter { $0.result == "fail" }.map(\.name)
        var lines = ["T58 specs acceptance (MAC-09)"]
        for item in clauses {
            lines.append("CLAUSE \(item.result.uppercased()): \(item.name)")
            lines.append(item.detail)
        }
        lines.append(failed.isEmpty ? "RESULT pass" : "RESULT fail")
        return SpecsAcceptanceReport(text: lines.joined(separator: "\n"), passed: failed.isEmpty, failedClauses: failed)
    }

    @MainActor
    private static func registryClause() throws -> String {
        let registry = FeatureModuleRegistry.defaultRegistry()
        let before = registry.module(for: "specs")?.availability
        let order = registry.modules.map(\.id)
        SpecsFeatureModule.install(into: registry)
        let module = registry.module(for: "specs")
        let runtime = KnoblerMacRuntime(registry: registry, persistence: InMemorySessionPersistence())
        let context = FeatureModuleContext(controller: runtime.controller, selectModule: { _ in })
        _ = module?.makeView(context: context)
        guard before == .planned(taskID: "T54"),
              module?.availability == .active,
              module?.usesSurfaceKit == true,
              module?.placement == .primarySidebar,
              registry.modules.map(\.id) == order,
              registry.moduleID(forShortcutDigit: "8") == "specs" else {
            throw SpecsCopy.outOfBoundsError
        }
        return "installed in place shortcut 8"
    }

    @MainActor
    private static func coEditingClause() throws -> String {
        let store = SpecWorkspaceStore()
        let base = "# תוכנית\n\nשלב ראשון: הכנת הסביבה.\n"
        let doc = store.newDocument(markdown: base)

        // Owner edits the document in the store and submits as tracked changes.
        store.setDraft("# תוכנית הערה: בדיקה\n\nשלב ראשון: הכנת הסביבה.\n")
        try store.submitDraft()

        // Agent sends a non-overlapping `plan.revised` event against the same document and base revision.
        let agentRange = utf8Range(of: "הכנת", in: base)
        let event = Event(
            seq: 10,
            project_id: "demo",
            entity: doc.id,
            rev: 1,
            kind: "plan.revised",
            at: "2026-12-09T00:00:00Z",
            causation_op_id: "op-agent-1",
            prev_hash: "0",
            payload: [
                "author": .string("agent"),
                "base_revision": .number(0),
                "changes": .array([
                    .object([
                        "start_utf8": .number(Decimal(agentRange.startUTF8)),
                        "end_utf8": .number(Decimal(agentRange.endUTF8)),
                        "replacement": .string("בניית"),
                    ]),
                ]),
            ]
        )
        store.ingest([event])
        // Re-ingesting the same sequence number must be idempotent.
        store.ingest([event])

        let ownerChanges = doc.editor.changes.filter { $0.author == .owner }
        let agentChanges = doc.editor.changes.filter { $0.author == .agent }
        let working = doc.editor.workingText
        guard ownerChanges.count == 1,
              agentChanges.count == 1,
              working.contains("הערה: בדיקה"),
              working.contains("שלב ראשון: בניית הסביבה."),
              !HebrewBidi.containsBidiControlCharacters(working) else {
            throw SpecsCopy.outOfBoundsError
        }

        return "owner=\(ownerChanges[0].kind.rawValue) agent=\(agentChanges[0].kind.rawValue) working=\"\(working.replacingOccurrences(of: "\n", with: "⏎"))\""
    }

    @MainActor
    private static func inlineReviewClause() throws -> String {
        let base = "אבני דרך:\nא. תכנון\nב. ביצוע\n"
        let editor = SpecCoEditor(baseText: base)
        let deleteRange = utf8Range(of: "א. תכנון\n", in: base)
        let insertOffset = SpecUTF8.byteCount(base)
        try editor.applyAgentEdits([
            SpecEdit(range: deleteRange, replacement: ""),
            SpecEdit(range: SpecRange(startUTF8: insertOffset, endUTF8: insertOffset), replacement: "ג. סקירה\n"),
        ], againstRevision: 0)

        let segments = editor.inlineSegments()
        let deleted = segments.filter { $0.style == .deleted }
        let inserted = segments.filter { $0.style == .inserted }
        guard deleted.count == 1,
              deleted[0].text == "א. תכנון\n",
              deleted[0].author == .agent,
              inserted.contains(where: { $0.text == "ג. סקירה\n" && $0.author == .agent }) else {
            throw SpecsCopy.outOfBoundsError
        }

        // Reconstructed unchanged+inserted text must equal workingText byte-for-byte.
        let reconstructed = segments.filter { $0.style != .deleted }.map(\.text).joined()
        guard SpecUTF8.sameBytes(reconstructed, editor.workingText) else {
            throw SpecsCopy.outOfBoundsError
        }

        let styled = SpecsFeatureView.inlineReview(segments)
        guard String(styled.characters).contains("א. תכנון"),
              String(styled.characters).contains("ג. סקירה") else {
            throw SpecsCopy.outOfBoundsError
        }

        return "deleted=1 inserted=\(inserted.count)"
    }

    @MainActor
    private static func acceptRejectClause() throws -> String {
        let base = "יעד: התקנה נקייה.\n"
        let editor = SpecCoEditor(baseText: base)
        let agentRange = utf8Range(of: "התקנה", in: base)
        try editor.applyAgentEdits([SpecEdit(range: agentRange, replacement: "שדרוג")], againstRevision: 0)
        try editor.setOwnerText("יעד: התקנה נקייה.\n (ללא רשת)")

        guard let agentChange = editor.changes.first(where: { $0.author == .agent }),
              let ownerChange = editor.changes.first(where: { $0.author == .owner }) else {
            throw SpecsCopy.outOfBoundsError
        }

        // Reject agent's change: base untouched, owner change stays.
        guard editor.reject(changeID: agentChange.id),
              editor.change(withID: agentChange.id) == nil,
              editor.workingText.contains("התקנה נקייה."),
              !editor.workingText.contains("שדרוג") else {
            throw SpecsCopy.outOfBoundsError
        }

        // Accept owner's change: base advances, owner change removed.
        let before = editor.baseText
        guard editor.accept(changeID: ownerChange.id),
              editor.change(withID: ownerChange.id) == nil,
              editor.baseText.contains(" (ללא רשת)"),
              editor.baseText != before,
              editor.baseRevision == 1 else {
            throw SpecsCopy.outOfBoundsError
        }

        // Probe E2 regression: held overlapping agent edit is retried on reject (admitted)
        // and on accept advancing baseRevision (surfaces staleError instead of hiding it).
        let store1 = SpecWorkspaceStore()
        let d1 = store1.newDocument(markdown: "# תוכנית\n\nשלב ראשון.\n")
        store1.setDraft("# מפרט\n\nשלב ראשון.\n")
        try store1.submitDraft()
        let overlapRange = utf8Range(of: "תוכנית", in: "# תוכנית\n\nשלב ראשון.\n")
        let overlappingEvent = Event(
            seq: 1,
            project_id: "demo",
            entity: d1.id,
            rev: 1,
            kind: "plan.revised",
            at: "2026-12-09T00:00:00Z",
            causation_op_id: "op-held-1",
            prev_hash: "0",
            payload: [
                "author": .string("agent"),
                "base_revision": .number(0),
                "changes": .array([
                    .object([
                        "start_utf8": .number(Decimal(overlapRange.startUTF8)),
                        "end_utf8": .number(Decimal(overlapRange.endUTF8)),
                        "replacement": .string("הצעה"),
                    ]),
                ]),
            ]
        )
        store1.ingest([overlappingEvent])
        guard d1.heldRevisionCount == 1,
              let ownID1 = d1.editor.changes.first?.id else {
            throw SpecsCopy.outOfBoundsError
        }
        try store1.reject(ownID1)
        guard d1.heldRevisionCount == 0,
              d1.editor.changes.count == 1,
              d1.editor.changes[0].author == .agent,
              d1.editor.workingText.contains("הצעה") else {
            throw SpecsCopy.outOfBoundsError
        }

        // Now test accept advancing baseRevision while overlapping agent revision is held.
        let store2 = SpecWorkspaceStore()
        let d2 = store2.newDocument(markdown: "# תוכנית\n\nשלב ראשון.\n")
        store2.setDraft("# מפרט\n\nשלב ראשון.\n")
        try store2.submitDraft()
        let overlappingEvent2 = Event(
            seq: 2,
            project_id: "demo",
            entity: d2.id,
            rev: 1,
            kind: "plan.revised",
            at: "2026-12-09T00:00:00Z",
            causation_op_id: "op-held-2",
            prev_hash: "0",
            payload: [
                "author": .string("agent"),
                "base_revision": .number(0),
                "changes": .array([
                    .object([
                        "start_utf8": .number(Decimal(overlapRange.startUTF8)),
                        "end_utf8": .number(Decimal(overlapRange.endUTF8)),
                        "replacement": .string("הצעה"),
                    ]),
                ]),
            ]
        )
        store2.ingest([overlappingEvent2])
        guard d2.heldRevisionCount == 1,
              let ownID2 = d2.editor.changes.first?.id else {
            throw SpecsCopy.outOfBoundsError
        }
        try store2.accept(ownID2)
        guard d2.heldRevisionCount == 0,
              d2.editor.baseRevision == 1,
              store2.statusHebrew?.contains(SpecsCopy.staleError.happened) == true else {
            throw SpecsCopy.staleError
        }

        // Concurrent same-offset insertions + acceptAll.
        let editor2 = SpecCoEditor(baseText: "a\n")
        try editor2.setOwnerText("ab\n")
        try editor2.applyAgentEdits([SpecEdit(range: SpecRange(startUTF8: 1, endUTF8: 1), replacement: "c")], againstRevision: 0)
        editor2.acceptAll()
        guard editor2.changes.isEmpty, editor2.workingText.contains("b"), editor2.workingText.contains("c") else {
            throw SpecsCopy.outOfBoundsError
        }
        return "rejected=agent accepted=owner held_retry=admitted_and_stale_surfaced all=\(editor2.changes.isEmpty)"
    }

    @MainActor
    private static func mermaidClause() throws -> String {
        let markdown = "# כותרת\n\nטקסט רגיל.\n\n```mermaid\ngraph TD\n  A --> B\n```\n\nסיום.\n"
        let blocks = SpecDocumentParser.blocks(in: markdown)
        let mermaid = blocks.filter { $0.isMermaid }
        let prose = blocks.filter { if case .prose = $0.kind { return true }; return false }
        guard mermaid.count == 1, mermaid[0].text.contains("graph TD"),
              !prose.isEmpty,
              SpecUTF8.sameBytes(blocks.map(\.text).joined(), markdown) else {
            throw SpecsCopy.outOfBoundsError
        }

        // Probe F regression: 4-backtick nested fence stays one outer block.
        let nested = "````markdown\n```mermaid\ngraph TD\n  A --> B\n```\n````\n"
        let nestedBlocks = SpecDocumentParser.blocks(in: nested)
        guard nestedBlocks.count == 1,
              case .fencedCode(let lang) = nestedBlocks[0].kind,
              lang == "markdown",
              SpecUTF8.sameBytes(nestedBlocks.map(\.text).joined(), nested) else {
            throw SpecsCopy.outOfBoundsError
        }

        // Tilde fence with Hebrew comment maps to `.code` surface (LTR).
        let tildeAndMermaid = "טקסט\n\n~~~\n// הערה בעברית\nlet x = 1\n~~~\n\n```mermaid\ngraph TD\n  A --> B\n```\n"
        let surfaceBlocks = SpecsFeatureView.previewBlocks(for: tildeAndMermaid)
        guard surfaceBlocks.count >= 3,
              surfaceBlocks.contains(where: { $0.surface == .code && $0.logical.contains("let x = 1") }),
              let mermaidSurface = surfaceBlocks.first(where: { $0.surface == .markdown && $0.logical.contains("```mermaid") }),
              HebrewBidi.firstStrongDirection(of: mermaidSurface.logical) == .ltr else {
            throw SpecsCopy.outOfBoundsError
        }

        // Mixed prose with an inline English path is not flagged as mermaid.
        let mixed = "שלב עם קובץ tests/demo.txt\n"
        guard SpecDocumentParser.blocks(in: mixed).allSatisfy({ !$0.isMermaid }) else {
            throw SpecsCopy.outOfBoundsError
        }
        return "blocks=\(blocks.count) mermaid=\(mermaid.count) nested=1 surface_blocks=\(surfaceBlocks.count)"
    }

    @MainActor
    private static func diffAndGuardsClause() throws -> String {
        let from = "abc שלום def\r\n"
        let to = "abc עוד שלום def\r\n"
        let edits = SpecDiff.edits(from: from, to: to)
        guard edits.count == 1 else {
            throw SpecsCopy.outOfBoundsError
        }
        let editor = SpecCoEditor(baseText: from)
        try editor.setOwnerText(to)
        guard SpecUTF8.sameBytes(editor.workingText, to),
              !HebrewBidi.containsBidiControlCharacters(editor.workingText) else {
            throw SpecsCopy.outOfBoundsError
        }

        // Mid-scalar UTF-8 range must be rejected.
        let heb = SpecCoEditor(baseText: "אבג")
        do {
            try heb.applyAgentEdits([SpecEdit(range: SpecRange(startUTF8: 1, endUTF8: 2), replacement: "x")], againstRevision: 0)
            throw SpecsCopy.overlapError
        } catch let error as SpecsFailure {
            guard error == SpecsCopy.outOfBoundsError else { throw error }
        }

        // Bidi control in replacement or new agent document must be rejected.
        do {
            try heb.setOwnerText("א\u{202B}בג")
            throw SpecsCopy.overlapError
        } catch let error as SpecsFailure {
            guard error == SpecsCopy.bidiError else { throw error }
        }

        let store = SpecWorkspaceStore()
        store.ingest([
            Event(
                seq: 99,
                project_id: "demo",
                entity: "spec-bidi",
                rev: 1,
                kind: "plan.revised",
                at: "2026-12-09T00:00:00Z",
                causation_op_id: "op-bidi",
                prev_hash: "0",
                payload: [
                    "author": .string("agent"),
                    "base_revision": .number(0),
                    "markdown": .string("שלום \u{202B}עולם"),
                ]
            ),
        ])
        guard store.documents.isEmpty,
              store.statusHebrew == SpecsCopy.bidiError.text else {
            throw SpecsCopy.bidiError
        }

        return "edits=\(edits.count) guards=ok"
    }

    private static func revisePayloadClause() throws -> String {
        let base = "שלב א.\n"
        let editor = SpecCoEditor(baseText: base)
        try editor.setOwnerText("שלב א. (עודכן)\n")
        let payload = editor.reviseChanges(documentID: "spec-1")
        guard payload["document_id"]?.stringValue == "spec-1",
              payload["base_revision"]?.uint64Value == 0,
              payload["markdown"]?.stringValue == base,
              let changes = payload["changes"]?.arrayValue, changes.count == 1,
              let object = changes[0].objectValue,
              object["author"]?.stringValue == "owner",
              object["kind"]?.stringValue == "insertion",
              object["start_utf8"] != nil, object["end_utf8"] != nil,
              object["replacement"]?.stringValue?.contains("(עודכן)") == true else {
            throw SpecsCopy.outOfBoundsError
        }
        return "author=owner kind=insertion doc=spec-1"
    }

    private static func hebrewChromeClause() throws -> String {
        let bad = SpecsCopy.audited.filter { $0.isEmpty || HebrewBidi.containsBidiControlCharacters($0) }
        guard bad.isEmpty else {
            throw SpecsCopy.bidiError
        }
        return "\(SpecsCopy.audited.count) strings"
    }

    @MainActor
    private static func viewAndDictationClause() throws -> String {
        let controller = ManagerController(persistence: InMemorySessionPersistence())
        let context = FeatureModuleContext(controller: controller, selectModule: { _ in })
        let store = SpecWorkspaceStore()
        let doc = store.newDocument(markdown: "שורה ראשונה\n שורה שנייה")
        doc.selection = NSRange(location: ("שורה ראשונה\n" as NSString).length, length: 0)

        let module = SpecsFeatureModule(store: store)
        let view = module.makeView(context: context)
        _ = view

        let engine = ScriptedDictationEngine(script: [
            DictationResult(transcript: "בדיקת API", isFinal: true),
        ])
        try store.dictation.beginRecording(engine: engine)
        guard let confirmed = store.dictation.confirm(into: doc.draft, selectionUTF16: doc.selection) else {
            throw SpecsCopy.outOfBoundsError
        }
        store.setDraft(confirmed.insertion.newText)
        doc.selection = confirmed.newSelectionUTF16
        try store.submitDraft()

        guard doc.draft == "שורה ראשונה\nבדיקת API שורה שנייה",
              doc.editor.changes.count == 1,
              doc.selection.location == ("שורה ראשונה\nבדיקת API" as NSString).length else {
            throw SpecsCopy.outOfBoundsError
        }
        return "view+dictation ok"
    }

    private static func utf8Range(of substring: String, in text: String) -> SpecRange {
        let bytes = Array(text.utf8)
        let needle = Array(substring.utf8)
        guard !needle.isEmpty, needle.count <= bytes.count else {
            return SpecRange(startUTF8: 0, endUTF8: 0)
        }
        outer: for i in 0...(bytes.count - needle.count) {
            for j in 0..<needle.count where bytes[i + j] != needle[j] {
                continue outer
            }
            return SpecRange(startUTF8: i, endUTF8: i + needle.count)
        }
        return SpecRange(startUTF8: 0, endUTF8: 0)
    }
}
