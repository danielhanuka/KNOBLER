import SwiftUI
import KnoblerKit

@MainActor
private final class DictationBarStatus: ObservableObject {
    @Published var message: String?
}

/// Reusable inline Hebrew dictation bar that inserts confirmed transcripts at the caret
/// of any `CaretTextEditor` (`text` + `selection` binding) without writing bidi controls (MAC-10, HEB-09).
@MainActor
public struct DictationBar: View {
    @ObservedObject private var session: DictationSession
    @Binding private var text: String
    @Binding private var selection: NSRange
    private let engine: any DictationEngine
    @StateObject private var localStatus = DictationBarStatus()

    public init(
        session: DictationSession,
        text: Binding<String>,
        selection: Binding<NSRange>,
        engine: (any DictationEngine)? = nil
    ) {
        self.session = session
        self._text = text
        self._selection = selection
        self.engine = engine ?? AppleSpeechRecognizer()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Button {
                    toggleRecording()
                } label: {
                    Label(
                        session.state == .recording ? VoiceCopy.stop : VoiceCopy.start,
                        systemImage: session.state == .recording ? "stop.circle.fill" : "mic.fill"
                    )
                }
                .buttonStyle(.bordered)

                if session.state == .recording {
                    Text(VoiceCopy.listening)
                        .font(.caption.bold())
                        .foregroundStyle(.secondary)
                    if !session.liveTranscript.isEmpty {
                        Text(session.liveTranscript)
                            .font(.caption.monospaced())
                            .lineLimit(1)
                    }
                }
                Spacer(minLength: 8)
            }

            if let pending = session.pendingTranscript {
                let englishCount = DictationTranscriptProcessor.englishTermRanges(in: pending).count
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        Text(VoiceCopy.pendingTitle)
                            .font(.caption.bold())
                        if englishCount > 0 {
                            Text("\(VoiceCopy.englishTerms): \(englishCount)")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                    Text(pending)
                        .font(.body.monospaced())
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(6)
                        .background(Color.orange.opacity(0.14))
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                    HStack(spacing: 8) {
                        Button(VoiceCopy.confirm) {
                            confirmIntoBinding()
                        }
                        .buttonStyle(.borderedProminent)
                        Button(VoiceCopy.cancel) {
                            session.cancel()
                            localStatus.message = VoiceCopy.cancelled
                        }
                        .buttonStyle(.bordered)
                    }
                }
            }

            if let status = session.lastErrorHebrew ?? localStatus.message {
                Text(status)
                    .font(.caption)
                    .foregroundStyle(session.lastError != nil ? .red : .secondary)
                    .textSelection(.enabled)
            }
        }
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
    }

    private func toggleRecording() {
        if session.state == .recording {
            session.finishRecording()
            return
        }
        localStatus.message = nil
        if engine.isAuthorized {
            startRecordingNow()
        } else {
            engine.requestAuthorization { granted in
                Task { @MainActor in
                    if granted {
                        startRecordingNow()
                    } else {
                        localStatus.message = VoiceCopy.permissionMissing.text
                    }
                }
            }
        }
    }

    private func startRecordingNow() {
        do {
            try session.beginRecording(engine: engine)
        } catch {
            localStatus.message = VoiceFailure.from(error).text
        }
    }

    private func confirmIntoBinding() {
        guard let result = session.confirm(into: text, selectionUTF16: selection) else { return }
        text = result.insertion.newText
        selection = result.newSelectionUTF16
        localStatus.message = VoiceCopy.inserted
    }
}
