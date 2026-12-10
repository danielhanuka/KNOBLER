import Foundation

struct ReviewGate: Equatable {
    var id: String
    var name: String
    var outputRef: String
}

struct ReviewStep: Equatable {
    var id: String
    var title: String
    var workerID: String
    var gate: ReviewGate
}

struct ReviewHunk: Equatable, Identifiable {
    var id: String
    var path: String
    var diff: String
    var stepID: String?
    var gateRef: String?
}

struct ReviewGroup: Equatable, Identifiable {
    var id: String
    var step: ReviewStep?
    var hunks: [ReviewHunk]
}

struct AgentDiffReview: Equatable {
    var steps: [ReviewStep]
    var hunks: [ReviewHunk]
    var gateOutputs: [String: String]

    var groups: [ReviewGroup] {
        var grouped = steps.map { step in
            ReviewGroup(id: step.id, step: step, hunks: hunks.filter { $0.stepID == step.id })
        }
        let orphans = hunks.filter { hunk in
            guard let stepID = hunk.stepID else { return true }
            return !steps.contains { $0.id == stepID }
        }
        if !orphans.isEmpty {
            grouped.append(ReviewGroup(id: "", step: nil, hunks: orphans))
        }
        return grouped.filter { !$0.hunks.isEmpty }
    }

    func hunk(_ id: String) -> ReviewHunk? {
        hunks.first { $0.id == id }
    }

    func gateRef(for hunk: ReviewHunk) -> String? {
        if let gateRef = hunk.gateRef { return gateRef }
        guard let stepID = hunk.stepID, let step = steps.first(where: { $0.id == stepID }) else { return nil }
        return step.gate.outputRef
    }

    func output(for ref: String) -> String? {
        gateOutputs[ref]
    }

    func surfaceObject() -> [String: Any] {
        [
            "steps": steps.map { step in
                [
                    "id": step.id,
                    "title": step.title,
                    "gate": [
                        "id": step.gate.id,
                        "name": step.gate.name,
                        "output_ref": step.gate.outputRef,
                    ] as [String: Any],
                ] as [String: Any]
            },
            "hunks": hunks.map { hunk -> [String: Any] in
                var item: [String: Any] = [
                    "id": hunk.id,
                    "path": hunk.path,
                    "diff": hunk.diff,
                ]
                if let stepID = hunk.stepID { item["step_id"] = stepID }
                if let gateRef = hunk.gateRef { item["gate_ref"] = gateRef }
                return item
            },
            "gate_outputs": gateOutputs,
        ]
    }

    func surfaceJSON() throws -> String {
        let data = try JSONSerialization.data(withJSONObject: surfaceObject(), options: [.sortedKeys])
        guard let text = String(data: data, encoding: .utf8) else {
            throw WorkspaceFailure(
                happened: "לא ניתן להציג את סקירת השינויים.",
                preserved: "הקבצים לא השתנו.",
                next: "טוענים את ההשוואה מחדש.",
                kind: "review"
            )
        }
        return text
    }

    static func fromGitDiff(
        _ diff: String,
        steps: [ReviewStep],
        pathSteps: [String: String],
        gateOutputs: [String: String]
    ) -> AgentDiffReview {
        var hunks: [ReviewHunk] = []
        for file in UnifiedDiffParser.files(in: diff) {
            let stepID = pathSteps[file.path]
            let gateRef = steps.first { $0.id == stepID }?.gate.outputRef
            for (index, text) in file.hunks.enumerated() {
                hunks.append(ReviewHunk(
                    id: "\(file.path)#\(index)",
                    path: file.path,
                    diff: text,
                    stepID: stepID,
                    gateRef: gateRef
                ))
            }
        }
        return AgentDiffReview(steps: steps, hunks: hunks, gateOutputs: gateOutputs)
    }
}

struct WorkerRejection: Equatable {
    var workerID: String
    var stepID: String?
    var hunkID: String
    var path: String
    var comment: String
    var decision: String

    func line() throws -> String {
        let object: [String: Any] = [
            "worker_id": workerID,
            "step": stepID ?? "",
            "hunk_id": hunkID,
            "path": path,
            "comment": comment,
            "decision": decision,
        ]
        let data = try JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
        guard let text = String(data: data, encoding: .utf8) else {
            throw WorkspaceFailure(
                happened: "לא ניתן למסור את ההערה לעובד.",
                preserved: "ההערה נשארה במסך הסקירה.",
                next: "שולחים את הדחייה שוב.",
                kind: "worker"
            )
        }
        return text
    }
}

/// One worker per plan step. A rejection is appended to the inbox file the worker reads.
final class WorkspaceWorkerInbox {
    let url: URL
    private let lock = NSLock()
    private(set) var delivered: [WorkerRejection] = []

    init(url: URL) {
        self.url = url
    }

    func deliver(_ rejection: WorkerRejection) throws {
        let line = try rejection.line()
        let data = Data((line + "\n").utf8)
        lock.lock()
        defer { lock.unlock() }
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let existing = (try? Data(contentsOf: url)) ?? Data()
        try (existing + data).write(to: url, options: [])
        delivered.append(rejection)
    }
}
