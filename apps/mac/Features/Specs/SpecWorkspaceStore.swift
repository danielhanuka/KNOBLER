import Foundation
import KnoblerKit

/// One spec or plan open for co-editing.
@MainActor
public final class SpecWorkspaceDocument: Identifiable {
    public let id: String
    public let editor: SpecCoEditor
    /// What the owner is typing. It may be ahead of the owner's tracked changes until submitted.
    public var draft: String
    /// Caret in `draft` (UTF-16, as AppKit reports it). `NSNotFound` means the end.
    public var selection = NSRange(location: NSNotFound, length: 0)
    /// Agent revisions that overlap a pending change; retried when the owner resolves one.
    fileprivate var held: [(edits: [SpecEdit], revision: UInt64)] = []

    init(id: String, markdown: String, revision: UInt64 = 0) {
        self.id = id
        self.editor = SpecCoEditor(baseText: markdown, baseRevision: revision)
        self.draft = markdown
    }

    public var hasUnsubmittedText: Bool { !SpecUTF8.sameBytes(draft, editor.ownerText) }
    public var heldRevisionCount: Int { held.count }

    public var title: String {
        let line = editor.workingText.split(whereSeparator: \.isNewline).first.map(String.init) ?? ""
        let title = line.drop { $0 == "#" || $0 == " " }
        return title.isEmpty ? SpecsCopy.untitled : String(title)
    }
}

/// Documents shared by the Specs screen. Lives on the module so that pending changes and
/// typed text survive switching to another module and back.
@MainActor
public final class SpecWorkspaceStore: ObservableObject {
    public private(set) var documents: [SpecWorkspaceDocument] = []
    @Published public private(set) var selectedID: String?
    @Published public var statusHebrew: String?
    @Published public var showPreview = false
    public let dictation: DictationSession
    private var seenSequences = Set<SequenceNumber>()

    public init(dictation: DictationSession? = nil) {
        self.dictation = dictation ?? DictationSession()
    }

    public var selected: SpecWorkspaceDocument? {
        documents.first { $0.id == selectedID }
    }

    public func select(_ id: String) {
        selectedID = id
    }

    @discardableResult
    public func newDocument(markdown: String = "# תוכנית חדשה\n") -> SpecWorkspaceDocument {
        let document = SpecWorkspaceDocument(id: "spec-\(UUID().uuidString.lowercased())", markdown: markdown)
        documents.append(document)
        selectedID = document.id
        return document
    }

    public func setDraft(_ text: String) {
        guard let selected, !SpecUTF8.sameBytes(selected.draft, text) else { return }
        objectWillChange.send()
        selected.draft = text
    }

    // MARK: - Agent revisions

    /// Folds committed `plan.revised` events authored by the agent. Safe to call with the
    /// whole history repeatedly: each sequence number is applied once.
    public func ingest(_ events: [Event]) {
        for event in events where event.kind == "plan.revised" && !seenSequences.contains(event.seq) {
            seenSequences.insert(event.seq)
            guard let payload = event.payload,
                  payload["author"]?.stringValue == SpecAuthor.agent.rawValue else { continue }
            ingestAgent(documentID: event.entity, payload: payload)
        }
    }

    private func ingestAgent(documentID: String, payload: JSONObject) {
        objectWillChange.send()
        let revision = payload["base_revision"]?.uint64Value ?? 0
        let markdown = payload["markdown"]?.stringValue
        if let markdown, !SpecUTF8.isClean(markdown) {
            statusHebrew = SpecsCopy.bidiError.text
            return
        }
        let existing = documents.first { $0.id == documentID }

        let document: SpecWorkspaceDocument
        if let existing {
            document = existing
        } else {
            guard let markdown else {
                statusHebrew = SpecsCopy.unknownDocument.text
                return
            }
            document = SpecWorkspaceDocument(id: documentID, markdown: markdown, revision: revision)
            documents.append(document)
            if selectedID == nil { selectedID = documentID }
        }

        var edits: [SpecEdit] = []
        if let list = payload["changes"]?.arrayValue {
            for item in list {
                guard let object = item.objectValue,
                      let start = object["start_utf8"]?.intValue,
                      let end = object["end_utf8"]?.intValue,
                      let replacement = object["replacement"]?.stringValue,
                      start <= end else {
                    statusHebrew = SpecsCopy.outOfBoundsError.text
                    return
                }
                edits.append(SpecEdit(range: SpecRange(startUTF8: start, endUTF8: end), replacement: replacement))
            }
        } else if let markdown, existing != nil {
            // A whole new text from the agent is tracked as its difference from the accepted text.
            edits = SpecDiff.edits(from: document.editor.baseText, to: markdown)
        }
        guard !edits.isEmpty else { return }
        switch admit(edits, revision: revision, into: document) {
        case .admitted:
            statusHebrew = SpecsCopy.agentEditHint
        case .held:
            statusHebrew = SpecsCopy.heldError.text
        case .failed(let failure):
            statusHebrew = failure.text
        }
    }

    private enum AdmitOutcome {
        case admitted
        case held
        case failed(SpecsFailure)
    }

    private func admit(_ edits: [SpecEdit], revision: UInt64, into document: SpecWorkspaceDocument) -> AdmitOutcome {
        do {
            try document.editor.applyAgentEdits(edits, againstRevision: revision)
            return .admitted
        } catch let failure as SpecsFailure {
            if failure == SpecsCopy.overlapError {
                document.held.append((edits, revision))
                return .held
            }
            return .failed(failure)
        } catch {
            return .failed(SpecsFailure.from(error))
        }
    }

    private func retryHeld(_ document: SpecWorkspaceDocument) -> (admitted: Int, stillHeld: Int, lastFailure: SpecsFailure?) {
        let waiting = document.held
        document.held = []
        var admittedCount = 0
        var stillHeldCount = 0
        var lastFailure: SpecsFailure?
        for item in waiting {
            switch admit(item.edits, revision: item.revision, into: document) {
            case .admitted:
                admittedCount += 1
            case .held:
                stillHeldCount += 1
            case .failed(let failure):
                lastFailure = failure
            }
        }
        return (admittedCount, stillHeldCount, lastFailure)
    }

    // MARK: - Owner actions

    /// Turns the typed text into the owner's tracked changes.
    public func submitDraft() throws {
        guard let selected else { return }
        objectWillChange.send()
        try selected.editor.setOwnerText(selected.draft)
        statusHebrew = SpecsCopy.ownerEditHint
    }

    public func accept(_ changeID: String) throws {
        try resolve(commitFirst: true, defaultStatus: SpecsCopy.merged) { $0.accept(changeID: changeID) }
    }

    public func acceptAll() throws {
        try resolve(commitFirst: true, defaultStatus: SpecsCopy.merged) { $0.acceptAll() }
    }

    public func reject(_ changeID: String) throws {
        // Rejecting the agent's change never needs the typed text, which may be what conflicts.
        let isOwn = selected?.editor.change(withID: changeID)?.author == .owner
        try resolve(commitFirst: isOwn, defaultStatus: SpecsCopy.rejected) { $0.reject(changeID: changeID) }
    }

    public func rejectAll() throws {
        try resolve(commitFirst: false, defaultStatus: SpecsCopy.rejected) { $0.rejectAll() }
    }

    private func resolve(commitFirst: Bool, defaultStatus: String, _ action: (SpecCoEditor) -> Void) throws {
        guard let selected else { return }
        objectWillChange.send()
        if commitFirst {
            try selected.editor.setOwnerText(selected.draft)
        }
        let followsEditor = !selected.hasUnsubmittedText
        action(selected.editor)
        if followsEditor {
            selected.draft = selected.editor.ownerText
        }
        let retry = retryHeld(selected)
        if let failure = retry.lastFailure {
            statusHebrew = "\(defaultStatus)\n\(failure.text)"
        } else if retry.admitted > 0 {
            statusHebrew = "\(defaultStatus)\n\(SpecsCopy.agentEditHint)"
        } else if retry.stillHeld > 0 {
            statusHebrew = "\(defaultStatus)\n\(SpecsCopy.heldError.text)"
        } else {
            statusHebrew = defaultStatus
        }
    }

    // MARK: - Daemon

    /// Hands the selected document's tracked changes to the daemon with `plan.revise`.
    /// Without a connection nothing is sent and the status says so.
    public func publish(controller: ManagerController, endpoint: KCPEndpoint?, defaultProjectId: ProjectId) async {
        guard let selected else { return }
        guard let endpoint, controller.isConnected else {
            statusHebrew = SpecsCopy.daemonMissing.text
            return
        }
        do {
            try await SpecDaemonClient.revise(
                endpoint: endpoint,
                projectId: controller.state.selectedProjectId ?? defaultProjectId,
                expectedRev: controller.state.currentRev,
                changes: selected.editor.reviseChanges(documentID: selected.id)
            )
            statusHebrew = SpecsCopy.published
        } catch {
            statusHebrew = SpecsFailure.from(error).text
        }
    }
}
