import Foundation
import KnoblerKit

enum WorkspacePaletteAction: String, CaseIterable, Identifiable {
    case findInProject
    case goToDefinition
    case stageHunk
    case openReview

    var id: String { rawValue }

    var titleHebrew: String {
        switch self {
        case .findInProject: return WorkspaceCopy.findAction
        case .goToDefinition: return WorkspaceCopy.definitionAction
        case .stageHunk: return WorkspaceCopy.stageAction
        case .openReview: return WorkspaceCopy.reviewAction
        }
    }
}

/// Explorer, search, Git, diagnostics and diff review over one daemon workspace.
@MainActor
final class WorkspaceModel: ObservableObject {
    @Published private(set) var root: URL?
    @Published private(set) var relativeDirectory = ""
    @Published private(set) var entries: [WorkspaceEntry] = []
    @Published private(set) var openPath: String?
    @Published private(set) var editorBytes: Data?
    @Published var searchQuery = ""
    @Published private(set) var searchHits: [WorkspaceSearchHit] = []
    @Published private(set) var gitFiles: [WorkspaceGitFile] = []
    @Published var selectedGitPath: String?
    @Published private(set) var gitHunks: [WorkspaceGitHunk] = []
    @Published var selectedHunkIndex = 0
    @Published var definitionPath: String?
    @Published var caretLine: UInt64 = 0
    @Published var caretCharacter: UInt64 = 0
    @Published private(set) var definition: WorkspaceLocation?
    @Published private(set) var diagnostics: [WorkspaceDiagnostic] = []
    @Published private(set) var diagnosticsNote: String?
    @Published private(set) var review: AgentDiffReview?
    @Published private(set) var openGateRef: String?
    @Published private(set) var openGateText: String?
    @Published var reviewComment = ""
    @Published private(set) var lastRejection: WorkerRejection?
    @Published private(set) var statusHebrew: String?
    @Published var palettePresented = false
    @Published var reviewPresented = false
    @Published private(set) var fileWriteDaemonKind: String?
    @Published private(set) var reviewDaemonKind: String?

    let daemon: WorkspaceDaemonClient
    var inbox: WorkspaceWorkerInbox?
    /// Restoration hooks (T57): called after a root opens and after a file is read into the editor.
    var onWorkspaceOpened: ((String) -> Void)?
    var onFileOpened: ((String) -> Void)?
    /// The daemon has no file-body method yet (T52). Local reads and writes stay inside the opened root.
    private(set) var preservedFileWriteGap = false

    init(projectId: String = "demo") {
        daemon = WorkspaceDaemonClient(projectId: projectId)
    }

    func reportDaemonMissing() {
        statusHebrew = WorkspaceCopy.daemonMissing
    }

    func openWorkspace(root requested: URL, endpoint: KCPEndpoint) async throws {
        do {
            try await daemon.connect(endpoint)
            let result = try await daemon.call(method: "workspace.open", payload: ["root": .string(requested.path)])
            let opened = Wire.string(result, "root") ?? requested.path
            let rootEntries = try await tree(path: "")
            root = URL(fileURLWithPath: opened, isDirectory: true)
            relativeDirectory = ""
            entries = rootEntries
            statusHebrew = nil
            onWorkspaceOpened?(opened)
        } catch {
            let failure = WorkspaceFailure.from(error)
            statusHebrew = failure.text
            throw failure
        }
    }

    func refreshTree() async throws {
        entries = try await tree(path: relativeDirectory)
    }

    private func tree(path: String) async throws -> [WorkspaceEntry] {
        let result = try await daemon.call(
            method: "workspace.files.tree",
            payload: ["path": .string(path)]
        )
        return Wire.objects(result, "entries").map { entry in
            WorkspaceEntry(
                name: Wire.string(entry, "name") ?? "",
                isDirectory: Wire.bool(entry, "dir"),
                size: Wire.u64(entry, "size")
            )
        }
    }

    func enter(_ name: String) async throws {
        relativeDirectory = join(relativeDirectory, name)
        try await refreshTree()
    }

    func goUp() async throws {
        guard !relativeDirectory.isEmpty else { return }
        let parts = relativeDirectory.split(separator: "/").dropLast()
        relativeDirectory = parts.joined(separator: "/")
        try await refreshTree()
    }

    func openFile(_ relative: String) throws {
        guard let root else { throw notOpen }
        editorBytes = try WorkspacePaths.read(root: root, relative: relative)
        openPath = relative
        definitionPath = relative
        onFileOpened?(relative)
    }

    /// Writes editor bytes into the opened root and tells the daemon. A missing `workspace.file.write`
    /// does not roll back the save: the daemon family has no file-body method yet.
    func saveFile(relative: String, bytes: Data) async throws {
        guard let root else { throw notOpen }
        try WorkspacePaths.write(root: root, relative: relative, bytes: bytes)
        editorBytes = bytes
        openPath = relative
        do {
            _ = try await daemon.call(
                method: "workspace.file.write",
                payload: [
                    "path": .string(relative),
                    "content_base64": .string(bytes.base64EncodedString()),
                ]
            )
            fileWriteDaemonKind = nil
            preservedFileWriteGap = false
        } catch {
            let failure = WorkspaceFailure.from(error)
            fileWriteDaemonKind = failure.kind
            preservedFileWriteGap = failure.kind == ErrorKind.invalid.rawValue
        }
        statusHebrew = WorkspaceCopy.saved
    }

    func search() async throws {
        let query = searchQuery.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else {
            throw WorkspaceFailure(
                happened: "החיפוש ריק.",
                preserved: "התוצאות הקודמות נשארו.",
                next: "מזינים טקסט לחיפוש.",
                kind: "search"
            )
        }
        let result = try await daemon.call(method: "workspace.search", payload: ["query": .string(query)])
        searchHits = Wire.objects(result, "hits").map { hit in
            WorkspaceSearchHit(
                path: Wire.string(hit, "path") ?? "",
                line: Wire.int(hit, "line"),
                column: Wire.int(hit, "column"),
                text: Wire.string(hit, "text") ?? ""
            )
        }
    }

    func refreshGit() async throws {
        let result = try await daemon.call(method: "workspace.git.status")
        gitFiles = Wire.objects(result, "files").map { file in
            WorkspaceGitFile(
                path: Wire.string(file, "path") ?? "",
                staged: Wire.string(file, "staged") ?? "",
                unstaged: Wire.string(file, "unstaged") ?? ""
            )
        }
    }

    func loadHunks(path: String, staged: Bool = false) async throws {
        selectedGitPath = path
        let result = try await daemon.call(
            method: "workspace.git.hunks",
            payload: ["path": .string(path), "staged": .bool(staged)]
        )
        gitHunks = Wire.objects(result, "hunks").map { hunk in
            WorkspaceGitHunk(
                index: Wire.int(hunk, "index"),
                header: Wire.string(hunk, "header") ?? "",
                text: Wire.string(hunk, "text") ?? ""
            )
        }
    }

    func stageHunk(path: String, index: Int) async throws {
        _ = try await daemon.call(
            method: "workspace.git.stage_hunk",
            payload: ["path": .string(path), "index": .number(Decimal(index))]
        )
        try await refreshGit()
        try await loadHunks(path: path, staged: false)
    }

    func goToDefinition(path: String, line: UInt64, character: UInt64) async throws {
        let result = try await daemon.call(
            method: "workspace.lsp.definition",
            payload: [
                "path": .string(path),
                "line": .number(Decimal(line)),
                "character": .number(Decimal(character)),
            ]
        )
        let locations = Wire.objects(result, "locations")
        guard let first = locations.first else {
            definition = nil
            throw WorkspaceFailure(
                happened: "לא נמצאה הגדרה במקום הזה.",
                preserved: "הקובץ נשאר פתוח.",
                next: "מציבים את הסמן על שם ומנסים שוב.",
                kind: "definition"
            )
        }
        definition = WorkspaceLocation(
            path: Wire.string(first, "path") ?? "",
            line: Wire.u64(first, "line"),
            character: Wire.u64(first, "character"),
            source: Wire.string(first, "source") ?? ""
        )
        if let found = definition?.path {
            try openFile(found)
        }
    }

    func configureLanguageServer(ext: String, command: [String]) async throws {
        _ = try await daemon.call(
            method: "workspace.lsp.configure",
            payload: [
                "ext": .string(ext),
                "command": .array(command.map { .string($0) }),
            ]
        )
    }

    func loadDiagnostics(path: String) async throws {
        do {
            let result = try await daemon.call(
                method: "workspace.lsp.diagnostics",
                payload: ["path": .string(path)]
            )
            diagnostics = Wire.objects(result, "diagnostics").compactMap { item in
                guard let message = Wire.string(item, "message"), !message.isEmpty else { return nil }
                return WorkspaceDiagnostic(message: message)
            }
            diagnosticsNote = diagnostics.isEmpty ? nil : WorkspaceCopy.diagnosticsReady
        } catch {
            let failure = WorkspaceFailure.from(error)
            diagnostics = []
            if failure.kind == ErrorKind.invalid.rawValue || failure.kind == "client" {
                diagnosticsNote = WorkspaceCopy.noLanguageServer
            } else {
                diagnosticsNote = failure.text
            }
        }
    }

    func loadReview(_ review: AgentDiffReview) {
        self.review = review
        openGateRef = nil
        openGateText = nil
        reviewPresented = true
    }

    @discardableResult
    func revealGate(for hunkID: String) -> String? {
        guard let review, let hunk = review.hunk(hunkID), let ref = review.gateRef(for: hunk) else { return nil }
        openGateRef = ref
        openGateText = review.output(for: ref)
        return openGateText
    }

    @discardableResult
    func rejectHunk(id: String, comment: String) async throws -> WorkerRejection {
        guard let review, let hunk = review.hunk(id) else {
            throw WorkspaceFailure(
                happened: "המקטע לא נמצא בסקירה.",
                preserved: "שאר ההחלטות נשארו.",
                next: "מרעננים את ההשוואה.",
                kind: "review"
            )
        }
        let step = hunk.stepID.flatMap { id in review.steps.first { $0.id == id } }
        let rejection = WorkerRejection(
            workerID: step?.workerID ?? "worker",
            stepID: hunk.stepID,
            hunkID: hunk.id,
            path: hunk.path,
            comment: comment,
            decision: "reject"
        )
        var payload: JSONObject = [
            "path": .string(hunk.path),
            "hunk_id": .string(hunk.id),
            "decision": .string("reject"),
            "comment": .string(comment),
        ]
        if let ref = review.gateRef(for: hunk) {
            payload["gate_ref"] = .string(ref)
        }
        do {
            _ = try await daemon.call(method: "step.review_decide", step: hunk.stepID, payload: payload)
            reviewDaemonKind = nil
        } catch {
            reviewDaemonKind = WorkspaceFailure.from(error).kind
        }
        if let inbox {
            try inbox.deliver(rejection)
        }
        lastRejection = rejection
        statusHebrew = WorkspaceCopy.rejectedToWorker
        return rejection
    }

    /// Surface Kit posts the command it showed the owner. File saves and rejections land here.
    func applySurfaceCommand(_ object: JSONObject) async throws {
        guard let method = object["method"]?.stringValue, let params = object["params"]?.objectValue else { return }
        if method == "workspace.file.write",
           let path = Wire.string(params, "path"),
           let encoded = Wire.string(params, "content_base64"),
           let bytes = Data(base64Encoded: encoded) {
            try await saveFile(relative: path, bytes: bytes)
            return
        }
        if method == "step.review_decide", Wire.string(params, "decision") == "reject" {
            let hunkID = Wire.string(params, "hunk_id") ?? ""
            let comment = Wire.string(params, "comment") ?? ""
            _ = try await rejectHunk(id: hunkID, comment: comment)
            return
        }
        if method == "step.review_comment" {
            let hunkID = Wire.string(params, "hunk_id") ?? ""
            guard let review, let hunk = review.hunk(hunkID) else { return }
            let step = hunk.stepID.flatMap { id in review.steps.first { $0.id == id } }
            let rejection = WorkerRejection(
                workerID: step?.workerID ?? "worker",
                stepID: hunk.stepID,
                hunkID: hunk.id,
                path: hunk.path,
                comment: Wire.string(params, "comment") ?? "",
                decision: "comment"
            )
            try inbox?.deliver(rejection)
            lastRejection = rejection
        }
    }

    func report(_ failure: WorkspaceFailure) { statusHebrew = failure.text }

    func perform(_ action: WorkspacePaletteAction) async throws {
        palettePresented = false
        switch action {
        case .findInProject:
            try await search()
        case .goToDefinition:
            guard let path = definitionPath else {
                throw WorkspaceFailure(
                    happened: "אין קובץ פתוח למעבר להגדרה.",
                    preserved: "החיפוש והסקירה לא השתנו.",
                    next: "פותחים קובץ ומציבים את הסמן על שם.",
                    kind: "definition"
                )
            }
            try await goToDefinition(path: path, line: caretLine, character: caretCharacter)
        case .stageHunk:
            guard let path = selectedGitPath else {
                throw WorkspaceFailure(
                    happened: "לא נבחר קובץ להכנסה לאינדקס.",
                    preserved: "האינדקס לא השתנה.",
                    next: "בוחרים קובץ ברשימת Git ומקטע.",
                    kind: "git"
                )
            }
            try await stageHunk(path: path, index: selectedHunkIndex)
        case .openReview:
            reviewPresented = true
        }
    }

    private var notOpen: WorkspaceFailure {
        WorkspaceFailure(
            happened: "לא נפתחה תיקיית פרויקט.",
            preserved: "שום קובץ לא נקרא.",
            next: "פותחים תיקייה מול השירות.",
            kind: "open"
        )
    }

    private func join(_ directory: String, _ name: String) -> String {
        directory.isEmpty ? name : directory + "/" + name
    }
}
