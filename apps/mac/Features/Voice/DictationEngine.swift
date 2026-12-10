import Foundation
import KnoblerKit
#if canImport(Speech)
import Speech
#endif
#if canImport(AVFoundation)
import AVFoundation
#endif

/// One dictated fragment. `isFinal` marks the end of a recognized utterance.
public struct DictationResult: Equatable, Sendable {
    public var transcript: String
    public var isFinal: Bool

    public init(transcript: String, isFinal: Bool) {
        self.transcript = transcript
        self.isFinal = isFinal
    }
}

/// A pluggable source of dictated text. The production engine wraps Apple Speech;
/// tests use a deterministic scripted engine.
public protocol DictationEngine: AnyObject {
    var onTranscript: ((DictationResult) -> Void)? { get set }
    var isAuthorized: Bool { get }
    func requestAuthorization(_ completion: @escaping @Sendable (Bool) -> Void)
    func start() throws
    func stop()
}

/// Deterministic engine for tests and dry runs: yields the scripted fragments in order.
public final class ScriptedDictationEngine: DictationEngine {
    public var onTranscript: ((DictationResult) -> Void)?
    private let script: [DictationResult]
    private var index = 0
    public private(set) var stopCount = 0

    public init(script: [DictationResult]) {
        self.script = script
    }

    public var isAuthorized: Bool { true }

    public func requestAuthorization(_ completion: @escaping @Sendable (Bool) -> Void) {
        completion(true)
    }

    public func start() throws {
        index = 0
        for fragment in script {
            onTranscript?(fragment)
        }
    }

    public func stop() {
        stopCount += 1
    }
}

/// Production Hebrew dictation through SFSpeechRecognizer + AVAudioEngine.
/// Live microphone capture and Apple's recognizer cannot run inside the seatbelt;
/// the lead verifies this on device (see REPORT.md).
public final class AppleSpeechRecognizer: NSObject, DictationEngine {
    #if canImport(Speech) && canImport(AVFoundation)
    public var onTranscript: ((DictationResult) -> Void)?
    private var recognizer: SFSpeechRecognizer?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var engine = AVAudioEngine()

    public override init() {
        super.init()
        recognizer = SFSpeechRecognizer(locale: Locale(identifier: "he-IL"))
    }

    public var isAuthorized: Bool {
        SFSpeechRecognizer.authorizationStatus() == .authorized
            && AVCaptureDevice.authorizationStatus(for: .audio) == .authorized
    }

    public var isAvailable: Bool {
        recognizer?.isAvailable == true
    }

    public func requestAuthorization(_ completion: @escaping @Sendable (Bool) -> Void) {
        let requestMicrophone: @Sendable () -> Void = {
            switch AVCaptureDevice.authorizationStatus(for: .audio) {
            case .authorized:
                DispatchQueue.main.async { completion(true) }
            case .notDetermined:
                AVCaptureDevice.requestAccess(for: .audio) { granted in
                    DispatchQueue.main.async { completion(granted) }
                }
            default:
                DispatchQueue.main.async { completion(false) }
            }
        }

        switch SFSpeechRecognizer.authorizationStatus() {
        case .authorized:
            requestMicrophone()
        case .notDetermined:
            SFSpeechRecognizer.requestAuthorization { status in
                if status == .authorized {
                    requestMicrophone()
                } else {
                    DispatchQueue.main.async { completion(false) }
                }
            }
        default:
            DispatchQueue.main.async { completion(false) }
        }
    }

    public func start() throws {
        guard let recognizer, recognizer.isAvailable else {
            throw VoiceCopy.notAvailable
        }
        guard isAuthorized else {
            throw VoiceCopy.permissionMissing
        }
        if task != nil { task?.cancel(); task = nil }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        self.request = request
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            let transcript = result?.bestTranscription.formattedString
            let isFinal = result?.isFinal ?? false
            let hasError = error != nil
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                if let transcript {
                    self.onTranscript?(DictationResult(
                        transcript: transcript,
                        isFinal: isFinal
                    ))
                }
                if hasError || isFinal {
                    self.stopEngine()
                }
            }
        }
        let input = engine.inputNode
        let format = input.outputFormat(forBus: 0)
        input.removeTap(onBus: 0)
        let audioRequest = request
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
            audioRequest.append(buffer)
        }
        engine.prepare()
        try engine.start()
    }

    public func stop() {
        stopEngine()
    }

    private func stopEngine() {
        engine.stop()
        engine.inputNode.removeTap(onBus: 0)
        request?.endAudio()
        task?.finish()
        request = nil
        task = nil
    }
    #else
    public var onTranscript: ((DictationResult) -> Void)?
    public var isAuthorized: Bool { false }
    public var isAvailable: Bool { false }
    public func requestAuthorization(_ completion: @escaping @Sendable (Bool) -> Void) { completion(false) }
    public func start() throws { throw VoiceCopy.notAvailable }
    public func stop() {}
    #endif
}

/// Applies the Hebrew-first dictation rules to a transcript (HEB-09):
/// the transcript is shown for confirmation, never sent directly, and English terms
/// are isolated for display without touching the stored bytes.
public enum DictationTranscriptProcessor {
    private static let englishWordRegex = try? NSRegularExpression(
        pattern: #"(?<![A-Za-z0-9])[A-Za-z][A-Za-z0-9]*(?:[._/-][A-Za-z0-9]+)*(?![A-Za-z0-9])"#,
        options: []
    )

    /// Rejects bidi control characters; otherwise returns the exact bytes.
    public static func validate(_ transcript: String) throws -> String {
        guard !HebrewBidi.containsBidiControlCharacters(transcript) else {
            throw VoiceCopy.bidiError
        }
        return transcript
    }

    /// Isolation ranges for English terms, paths, versions and numbers inside Hebrew prose.
    public static func englishTermRanges(in transcript: String) -> [UTF8IsolationRange] {
        var ranges = HebrewBidi.detectIsolationRanges(in: transcript)
        if let regex = englishWordRegex {
            let nsText = transcript as NSString
            let matches = regex.matches(in: transcript, options: [], range: NSRange(location: 0, length: nsText.length))
            for match in matches {
                guard let swiftRange = Range(match.range, in: transcript) else { continue }
                let slice = transcript[swiftRange]
                if slice.contains(where: { $0 == "\n" || $0 == "\r" || $0 == "\t" }) {
                    continue
                }
                let startUTF8 = transcript.utf8.distance(from: transcript.startIndex, to: swiftRange.lowerBound)
                let endUTF8 = transcript.utf8.distance(from: transcript.startIndex, to: swiftRange.upperBound)
                guard endUTF8 > startUTF8 else { continue }
                let overlaps = ranges.contains { $0.start_utf8 < endUTF8 && startUTF8 < $0.end_utf8 }
                if !overlaps {
                    ranges.append(UTF8IsolationRange(start_utf8: startUTF8, end_utf8: endUTF8))
                }
            }
        }
        ranges.sort { $0.start_utf8 < $1.start_utf8 }
        return HebrewBidi.validateIsolationRanges(ranges, in: transcript) ? ranges : []
    }

    /// Whether the transcript mixes Hebrew with embedded English terms.
    public static func hasEmbeddedEnglish(_ transcript: String) -> Bool {
        !englishTermRanges(in: transcript).isEmpty
    }
}
