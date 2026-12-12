import Foundation
import KnoblerKit

/// Hebrew copy for the approval step (HEBREW_UX §10: what happened, what was preserved, what to do).
public enum ApproveCopy {
    public static let reason = "אישור התוכנית"
    public static let button = "אישור עם Face ID"
    public static let biometricFailed = "האימות הביומטרי לא הושלם, ולכן התוכנית לא אושרה. דבר לא השתנה. נסו שוב."
    public static let keyLost = "מפתח האישור במכשיר כבר אינו תקף, וההתאמה נמחקה. התוכנית לא אושרה ודבר לא השתנה. יש להתאים מחדש את המכשיר עם kn device pair."
    public static let keyUnavailable = "אי אפשר להשתמש כרגע במפתח האישור (המכשיר נעול?). התוכנית לא אושרה. נסו שוב אחרי שחרור הנעילה."
    public static let notPaired = "המכשיר אינו מותאם או שתוקף ההתאמה פג. התוכנית לא אושרה. יש להתאים מחדש."
    public static let badPlan = "אין תוכנית שאפשר לאשר. דבר לא השתנה."
    public static let refused = "המחשב דחה את האישור. התוכנית לא אושרה ודבר לא השתנה. ודאו שהתוכנית לא השתנתה ונסו שוב."

    public static func message(_ error: Error) -> String {
        switch error {
        case ApprovalError.biometricFailed: return biometricFailed
        case ApprovalError.keyLost: return keyLost
        case ApprovalError.keyUnavailable: return keyUnavailable
        case ApprovalError.notPaired: return notPaired
        case ApprovalError.badDigest: return badPlan
        default: return refused
        }
    }
}

/// Approves the plan the owner is looking at, with a signature the daemon can verify.
@MainActor
public struct PhoneApprover {
    private let signer: ApprovalSigner
    private let clock: @Sendable () -> UInt64

    public init(signer: ApprovalSigner, clock: @escaping @Sendable () -> UInt64 = { UInt64(Date().timeIntervalSince1970) }) {
        self.signer = signer
        self.clock = clock
    }

    /// The `plan.approve` payload fields that carry the signature, added to `plan_id` and `digest`.
    public static func payload(planID: String, digest: String, signature: ApprovalSignature) -> JSONObject {
        [
            "plan_id": .string(planID), "digest": .string(digest),
            "se_device_id": .string(signature.deviceID),
            "se_expires_at": .number(Decimal(signature.expiresAt)),
            "se_signature": .string(signature.signature.hex),
        ]
    }

    /// Face ID, then a signature over the digest and revision on screen, then `plan.approve`.
    public func approve(on controller: ManagerController) async throws {
        guard let proposal = controller.state.latestProposal, proposal.state == .proposed else {
            throw ApprovalError.badDigest
        }
        let projectId = controller.state.selectedProjectId ?? proposal.projectId
        let revision = controller.state.expectedRevision(forEntity: proposal.id)
        let signature = try await signer.sign(
            planDigest: proposal.digest, revision: revision, reason: ApproveCopy.reason, now: clock())
        _ = try await controller.sendFeatureCommand(
            method: "plan.approve", projectId: projectId, expectedRev: revision,
            payload: Self.payload(planID: proposal.id, digest: proposal.digest, signature: signature))
    }
}
