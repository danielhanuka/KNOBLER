import Foundation
import KnoblerKit

@main
struct SyncProbe {
    enum ProbeError: Error { case storageUnavailable }

    @MainActor
    static func main() async throws {
        let folder = URL(fileURLWithPath: "/tmp", isDirectory: true).appendingPathComponent("t72-probe-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appendingPathComponent("state.json")
        let confirmedAt = Date(timeIntervalSince1970: 1_800_000_000)
        let text = "  בדוק את tests/demo.txt  "
        var projection = KnoblerSessionState(
            selectedProjectId: "demo", lastSeq: 20, currentRev: 9, revisionsByEntity: ["plan-1": 4]
        )

        let original = OfflineSyncStore(fileURL: file)
        original.confirm(projection, projectID: "demo", now: confirmedAt)
        original.saveDraft(text)
        guard !original.storageFailed else { throw ProbeError.storageUnavailable }

        let resumed = OfflineSyncStore(fileURL: file)
        resumed.confirm(projection, projectID: "demo", now: confirmedAt.addingTimeInterval(60))
        precondition(resumed.state.confirmation?.date == confirmedAt)
        precondition(resumed.state.confirmation?.revision == 9)
        precondition(resumed.state.draft?.outcome == .pending)
        await resumed.submitPending { sent, plan, revision in
            precondition(sent.utf8.elementsEqual(text.utf8) && plan == "plan-1" && revision == 4)
        }
        precondition(resumed.state.draft?.outcome == .accepted)
        print("Accepted with original plan revision 4; persisted confirmed revision 9 kept its original timestamp.")

        resumed.saveDraft(text)
        projection.lastSeq += 1
        projection.revisionsByEntity["plan-1"] = 5
        resumed.confirm(projection, projectID: "demo")
        await resumed.submitPending { _, _, _ in preconditionFailure("Stale draft was sent") }
        precondition(resumed.state.draft?.outcome == .stale && resumed.state.draft?.text == text)
        print("Changed plan revision rejected the stale draft without sending; original text preserved.")

        resumed.saveDraft(text)
        await resumed.submitPending { _, _, _ in
            throw KCPClientError.rpcError(ErrorResponse(jsonrpc: "2.0", id: "1",
                error: RpcError(code: -32000, message: "", data: ErrorData(kind: .notAuthorized))))
        }
        precondition(resumed.state.draft?.outcome == .unauthorized && resumed.state.draft?.text == text)
        print("Paired-policy refusal preserved the draft and recorded the authorization reason.")

        resumed.saveDraft(text)
        await resumed.submitPending { _, _, _ in
            let relaunched = OfflineSyncStore(fileURL: file)
            precondition(relaunched.state.draft?.outcome == .unknown)
            throw KCPClientError.transportError("no response")
        }
        precondition(resumed.state.draft?.outcome == .unknown)
        await resumed.submitPending { _, _, _ in preconditionFailure("Ambiguous send was retried") }
        print("Interrupted and ambiguous sends resolved to unknown and were never replayed.")
    }
}
