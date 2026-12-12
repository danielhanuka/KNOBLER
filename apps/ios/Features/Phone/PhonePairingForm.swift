import Foundation

/// What the pairing section shows, as a pure function of the typed fields, so it is testable without a view.
public struct PhonePairingForm: Equatable, Sendable {
    /// Hebrew notice naming the field that is missing, or nil when the form is complete.
    public let missingNotice: String?
    /// The command to run on the Mac. nil until the project field holds an id.
    public let command: String?
    public let canPair: Bool

    public init(project: String, invitation: String, publicKey: String, isPairing: Bool) {
        let hasProject = !project.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let hasInvitation = !invitation.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        command = PhoneCopy.announceCommand(project: project, publicKey: publicKey)
        if !hasProject {
            missingNotice = PhoneCopy.missingProject
        } else if !hasInvitation {
            missingNotice = PhoneCopy.missingInvitation
        } else {
            missingNotice = nil
        }
        canPair = hasProject && hasInvitation && !isPairing
    }
}
