import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

/// Pairing on the Status tab: create the device key, announce it on the Mac, paste the Mac's invitation.
@MainActor
struct PhonePairingSection: View {
    @ObservedObject var runtime: PhoneRuntime

    var body: some View {
        Section(PhoneCopy.pairingSection) {
            if let mac = runtime.pairedMac {
                LabeledContent(PhoneCopy.pairedProject) { code(mac.projectID) }
                LabeledContent(PhoneCopy.pairedUntil) {
                    Text(Date(timeIntervalSince1970: TimeInterval(mac.trustExpiresAt)), style: .date)
                }
                Button(PhoneCopy.unpair, role: .destructive) { Task { await runtime.unpair() } }
            } else if let device = runtime.preparedDevice {
                let form = PhonePairingForm(
                    project: runtime.projectText, invitation: runtime.invitationText,
                    publicKey: device.devicePublic.hex, isPairing: runtime.isPairing)
                TextField(PhoneCopy.projectPlaceholder, text: $runtime.projectText)
                    .autocorrectionDisabled()
                    .accessibilityLabel(PhoneCopy.projectLabel)
                if let command = form.command {
                    Text(PhoneCopy.announceHint).font(.footnote).foregroundStyle(.secondary)
                    code(command).textSelection(.enabled)
                    #if canImport(UIKit)
                    Button(PhoneCopy.copyCommand) { UIPasteboard.general.string = command }
                    #endif
                }
                TextField(PhoneCopy.invitationPlaceholder, text: $runtime.invitationText, axis: .vertical)
                    .autocorrectionDisabled()
                    .environment(\.layoutDirection, .leftToRight)
                if let missing = form.missingNotice {
                    Label(missing, systemImage: "exclamationmark.circle")
                        .font(.footnote).foregroundStyle(.orange)
                        .accessibilityIdentifier("pairing-missing-notice")
                }
                Button(PhoneCopy.pairNow) { Task { await runtime.pair() } }
                    .disabled(!form.canPair)
            } else {
                Button(PhoneCopy.createKey) { runtime.prepareDevice() }
            }
            if let notice = runtime.pairingNotice {
                Text(notice).font(.footnote)
            }
        }
    }

    /// Commands and identifiers read left to right inside the right-to-left page.
    private func code(_ text: String) -> some View {
        Text(text).font(.footnote.monospaced()).environment(\.layoutDirection, .leftToRight)
    }
}
