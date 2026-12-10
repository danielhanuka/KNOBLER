import Combine
import SwiftUI
import KnoblerKit

public struct VoiceFeatureModule: KnoblerFeatureModule {
    public let id = "voice"
    public let titleHebrew = HebrewCatalog.UI.voice
    public let subtitleHebrew = VoiceCopy.subtitle
    public let systemImage = "mic"
    public let shortcutDigit: Character? = "9"
    public let placement: FeaturePlacement = .primarySidebar
    public let usesSurfaceKit = false
    public let availability: FeatureAvailability = .active

    public init() {}

    /// Replaces the planned `voice` slot. The shared registry file is outside this task's paths.
    @MainActor
    public static func install(into registry: FeatureModuleRegistry) {
        registry.register(VoiceFeatureModule())
    }

    @MainActor
    public func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(VoiceFeatureView(context: context))
    }
}

public enum VoiceTarget: String, CaseIterable, Identifiable, Sendable {
    case chat
    case editor

    public var id: String { rawValue }

    public var titleHebrew: String {
        switch self {
        case .chat: return VoiceCopy.targetChat
        case .editor: return VoiceCopy.targetEditor
        }
    }
}

@MainActor
public final class VoiceFeatureViewModel: ObservableObject {
    public let session = DictationSession()
    public let engine: any DictationEngine
    @Published public var target: VoiceTarget = .chat
    @Published public var liveTranscript = ""
    @Published public var pendingTranscript: String?
    @Published public var state: DictationSession.State = .idle
    @Published public var statusHebrew: String?
    @Published public var chatSelection = NSRange(location: NSNotFound, length: 0)
    @Published public var editorText = ""
    @Published public var editorCaretUTF8 = 0
    @Published public var editorSelection = NSRange(location: NSNotFound, length: 0)
    @Published public var englishTermRanges: [UTF8IsolationRange] = []
    private var cancellable: AnyCancellable?

    public init(engine: (any DictationEngine)? = nil) {
        self.engine = engine ?? VoiceFeatureViewModel.productionEngine()
        self.cancellable = session.objectWillChange.sink { [weak self] _ in
            DispatchQueue.main.async {
                self?.sync()
            }
        }
        sync()
    }

    /// The production recognizer; on-device microphone capture is unverified in the seatbelt.
    public static func productionEngine() -> any DictationEngine {
        AppleSpeechRecognizer()
    }

    public static func demoEngine() -> any DictationEngine {
        ScriptedDictationEngine(script: [
            DictationResult(transcript: "פותחים את ה-", isFinal: false),
            DictationResult(transcript: "פותחים את ה-API בשרת web לבדיקה.", isFinal: true),
        ])
    }

    public var isRecording: Bool { state == .recording }
    public var isPendingConfirmation: Bool { state == .pendingConfirmation }

    public func toggleRecording() {
        if isRecording {
            session.finishRecording()
            sync()
            return
        }
        if engine.isAuthorized {
            startRecordingNow()
            sync()
        } else {
            engine.requestAuthorization { [weak self] granted in
                Task { @MainActor in
                    guard let self else { return }
                    if granted {
                        self.startRecordingNow()
                    } else {
                        self.statusHebrew = VoiceCopy.permissionMissing.text
                    }
                    self.sync()
                }
            }
        }
    }

    private func startRecordingNow() {
        do {
            try session.beginRecording(engine: engine)
            statusHebrew = session.lastErrorHebrew
        } catch {
            statusHebrew = VoiceFailure.from(error).text
        }
    }

    /// Inserts the confirmed transcript at the caret of the chosen target.
    public func confirm(controller: ManagerController) {
        var didInsert = false
        switch target {
        case .chat:
            let range = chatSelection.location != NSNotFound
                ? chatSelection
                : NSRange(location: NSNotFound, length: 0)
            if let result = session.confirm(into: controller.draftMessage, selectionUTF16: range) {
                controller.draftMessage = result.insertion.newText
                chatSelection = result.newSelectionUTF16
                didInsert = true
            }
        case .editor:
            if editorSelection.location != NSNotFound {
                if let result = session.confirm(into: editorText, selectionUTF16: editorSelection) {
                    editorText = result.insertion.newText
                    editorSelection = result.newSelectionUTF16
                    editorCaretUTF8 = result.insertion.newCaretUTF8
                    didInsert = true
                }
            } else if let insertion = session.confirm(into: editorText, caretUTF8: editorCaretUTF8) {
                editorText = insertion.newText
                editorCaretUTF8 = insertion.newCaretUTF8
                editorSelection = DictationSession.utf16Range(forUTF8Offset: insertion.newCaretUTF8, in: insertion.newText)
                didInsert = true
            }
        }
        if didInsert {
            statusHebrew = VoiceCopy.inserted
        } else if let errorText = session.lastErrorHebrew {
            statusHebrew = errorText
        }
        sync()
    }

    public func cancel() {
        session.cancel()
        statusHebrew = VoiceCopy.cancelled
        sync()
    }

    /// Sends the chat draft via `ManagerController` only after dictated text was confirmed (HEB-09).
    /// Preserves `controller.draftMessage` if unconfirmed or if the daemon send fails.
    public func send(controller: ManagerController) async {
        guard !session.hasPendingTranscript else {
            statusHebrew = VoiceCopy.unconfirmedError.text
            sync()
            return
        }
        let draft = controller.draftMessage
        guard !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            sync()
            return
        }
        do {
            try await controller.perform(.sendDraftMessage)
            _ = try? session.send(draft)
            chatSelection = NSRange(location: 0, length: 0)
            statusHebrew = VoiceCopy.sent
        } catch {
            statusHebrew = VoiceFailure.from(error).text
        }
        sync()
    }

    private func sync() {
        liveTranscript = session.liveTranscript
        pendingTranscript = session.pendingTranscript
        state = session.state
        if let errorText = session.lastErrorHebrew {
            statusHebrew = errorText
        }
        if let pending = session.pendingTranscript {
            englishTermRanges = DictationTranscriptProcessor.englishTermRanges(in: pending)
        } else {
            englishTermRanges = DictationTranscriptProcessor.englishTermRanges(in: liveTranscript)
        }
    }
}

@MainActor
public struct VoiceFeatureView: View {
    @StateObject private var screen: VoiceFeatureViewModel
    @ObservedObject private var controller: ManagerController

    public init(context: FeatureModuleContext, viewModel: VoiceFeatureViewModel? = nil) {
        _screen = StateObject(wrappedValue: viewModel ?? VoiceFeatureViewModel())
        self.controller = context.controller
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label(VoiceCopy.subtitle, systemImage: "mic")
                .font(.headline)

            Picker(VoiceCopy.target, selection: $screen.target) {
                ForEach(VoiceTarget.allCases) { target in
                    Text(target.titleHebrew).tag(target)
                }
            }
            .pickerStyle(.segmented)
            .frame(maxWidth: 360)

            if screen.isRecording {
                Text(VoiceCopy.listening).font(.title3)
            }

            transcriptCard

            if screen.isPendingConfirmation {
                confirmationCard
            }

            if !screen.englishTermRanges.isEmpty {
                HStack(spacing: 6) {
                    Text(VoiceCopy.englishTerms)
                        .font(.caption.bold())
                    Text("\(screen.englishTermRanges.count)")
                        .font(.caption.monospaced())
                }
                .foregroundStyle(.secondary)
            }

            targetComposer

            if let status = screen.statusHebrew {
                Text(status)
                    .font(.callout)
                    .textSelection(.enabled)
            }

            Spacer(minLength: 8)
        }
        .padding(16)
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                Button(screen.isRecording ? VoiceCopy.stop : VoiceCopy.start) {
                    screen.toggleRecording()
                }
                .keyboardShortcut("d", modifiers: .command)
            }
        }
    }

    private var transcriptCard: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(screen.isRecording ? VoiceCopy.listening : VoiceCopy.ready)
                .font(.subheadline)
                .foregroundStyle(.secondary)
            Text(screen.liveTranscript.isEmpty ? "…" : screen.liveTranscript)
                .font(.body.monospaced())
                .textSelection(.enabled)
                .environment(\.layoutDirection, .rightToLeft)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(10)
                .background(Color(nsColor: .textBackgroundColor))
                .clipShape(RoundedRectangle(cornerRadius: 8))
        }
    }

    private var confirmationCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(VoiceCopy.pendingTitle).font(.headline)
            Text(screen.pendingTranscript ?? "")
                .font(.body.monospaced())
                .textSelection(.enabled)
                .environment(\.layoutDirection, .rightToLeft)
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.orange.opacity(0.14))
                .clipShape(RoundedRectangle(cornerRadius: 8))
            HStack(spacing: 8) {
                Button {
                    screen.confirm(controller: controller)
                } label: {
                    Label(VoiceCopy.confirm, systemImage: "checkmark.circle.fill")
                }
                .buttonStyle(.borderedProminent)

                Button {
                    screen.cancel()
                } label: {
                    Label(VoiceCopy.cancel, systemImage: "xmark.circle")
                }
                .buttonStyle(.bordered)
            }
        }
    }

    @ViewBuilder
    private var targetComposer: some View {
        switch screen.target {
        case .chat:
            VStack(alignment: .leading, spacing: 8) {
                Text(VoiceCopy.chatDraft)
                    .font(.subheadline.bold())
                CaretTextEditor(
                    text: $controller.draftMessage,
                    selection: $screen.chatSelection,
                    label: VoiceCopy.chatDraft
                )
                .frame(maxWidth: .infinity, minHeight: 88, maxHeight: 140)
                HStack(spacing: 8) {
                    Button {
                        Task { await screen.send(controller: controller) }
                    } label: {
                        Label(VoiceCopy.send, systemImage: "paperplane.fill")
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(
                        screen.isPendingConfirmation
                            || controller.isBusy
                            || controller.draftMessage.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                    )
                    Spacer(minLength: 8)
                }
            }
        case .editor:
            VStack(alignment: .leading, spacing: 8) {
                Text(VoiceCopy.editorDraft)
                    .font(.subheadline.bold())
                CaretTextEditor(
                    text: $screen.editorText,
                    selection: $screen.editorSelection,
                    label: VoiceCopy.editorDraft
                )
                .frame(maxWidth: .infinity, minHeight: 120, maxHeight: 180)
            }
        }
    }
}
