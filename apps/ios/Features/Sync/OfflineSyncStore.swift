import Combine
import Foundation
import KnoblerKit

public enum OfflineDraftOutcome: String, Codable, Sendable {
    case pending, submitting, accepted, stale, unauthorized, refused, unknown, unbased
}

public struct OfflineConfirmation: Codable, Equatable, Sendable {
    public let revision: Revision
    public let date: Date
    public let runStateLabel: String?
    let planID: String
    let planRevision: Revision
    let sequence: SequenceNumber
}

public struct OfflineDraft: Codable, Equatable, Sendable {
    public let text: String
    public fileprivate(set) var outcome: OfflineDraftOutcome
    public fileprivate(set) var refusalKind: ErrorKind?
    fileprivate let base: OfflineConfirmation?
}

public struct OfflineSyncState: Codable, Equatable, Sendable {
    public fileprivate(set) var confirmation: OfflineConfirmation?
    public fileprivate(set) var draft: OfflineDraft?
}

/// One file per pairing/project. The sending marker is durable before any command leaves the phone.
@MainActor
public final class OfflineSyncStore: ObservableObject {
    @Published public private(set) var state = OfflineSyncState()
    @Published public private(set) var storageFailed = false

    private let fileURL: URL
    private var canWrite = true
    private var sending = false

    public init(fileURL: URL) {
        self.fileURL = fileURL
        do {
            state = try JSONDecoder().decode(OfflineSyncState.self, from: Data(contentsOf: fileURL))
            if state.draft?.outcome == .submitting {
                var recovered = state
                recovered.draft?.outcome = .unknown
                state = recovered
                persist(recovered)
            }
        } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
            // First use.
        } catch {
            canWrite = false
            storageFailed = true
        }
    }

    public func saveDraft(_ text: String) {
        guard !sending, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        var next = state
        next.draft = OfflineDraft(text: text, outcome: state.confirmation == nil ? .unbased : .pending,
                                  base: state.confirmation)
        persist(next)
    }

    func confirm(_ projection: KnoblerSessionState, projectID: ProjectId, now: Date = .now) {
        guard projection.selectedProjectId == projectID,
              projection.lastSeq > (state.confirmation?.sequence ?? 0) else { return }
        let planID = projection.latestProposal?.id ?? "plan-1"
        var next = state
        next.confirmation = OfflineConfirmation(
            revision: projection.currentRev, date: now,
            runStateLabel: projection.activeRun.map { HebrewCatalog.label(for: $0.state) },
            planID: planID, planRevision: projection.expectedRevision(forEntity: planID),
            sequence: projection.lastSeq
        )
        persist(next)
    }

    func submitPending(
        send: (String, String, Revision) async throws -> Void
    ) async {
        guard !sending, let draft = state.draft, draft.outcome == .pending, let base = draft.base else { return }
        var next = state
        if let current = state.confirmation, current.sequence > base.sequence,
           (current.planID != base.planID || current.planRevision != base.planRevision) {
            next.draft?.outcome = .stale
            persist(next)
            return
        }

        next.draft?.outcome = .submitting
        guard persist(next) else { return }
        sending = true
        defer { sending = false }

        let outcome: OfflineDraftOutcome
        var refusalKind: ErrorKind?
        do {
            try await send(draft.text, base.planID, base.planRevision)
            outcome = .accepted
        } catch KCPClientError.rpcError(let response) {
            refusalKind = response.error.data.kind
            switch response.error.data.kind {
            case .staleRevision: outcome = .stale
            case .notAuthorized: outcome = .unauthorized
            case .outcomeUnknown: outcome = .unknown
            default: outcome = .refused
            }
        } catch {
            outcome = .unknown
        }

        next = state
        next.draft?.outcome = outcome
        next.draft?.refusalKind = refusalKind
        if !persist(next) {
            // The disk still says submitting. Relaunch treats that marker as unknown.
            state = next
        }
    }

    @discardableResult
    private func persist(_ next: OfflineSyncState) -> Bool {
        guard canWrite else { return false }
        do {
            try FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(),
                                                    withIntermediateDirectories: true)
            #if os(iOS)
            let options: Data.WritingOptions = [.atomic, .completeFileProtection]
            #else
            let options: Data.WritingOptions = .atomic
            #endif
            try JSONEncoder().encode(next).write(to: fileURL, options: options)
            state = next
            storageFailed = false
            return true
        } catch {
            storageFailed = true
            return false
        }
    }
}
