import Foundation

public enum SurfaceKind: String, Codable, Equatable, Sendable {
    case chat
    case markdown
    case diff
    case code
    case list
    case table
}

/// Wire block accepted by `window.knoblerSurface.render(blocks)` (T33 Surface Kit).
public struct SurfaceBlock: Codable, Equatable, Sendable {
    public let surface: SurfaceKind
    public let logical: String
    public let isolates: [UTF8IsolationRange]

    public init(surface: SurfaceKind, logical: String, isolates: [UTF8IsolationRange] = []) {
        self.surface = surface
        self.logical = logical
        self.isolates = isolates
    }

    public func toDictionary() -> [String: Any] {
        [
            "surface": surface.rawValue,
            "logical": logical,
            "isolates": isolates.map { ["start_utf8": $0.start_utf8, "end_utf8": $0.end_utf8] },
        ]
    }
}

public struct SurfaceHostConfiguration: Codable, Equatable, Sendable {
    public var locale: String
    public var theme: String
    public var textScale: Double
    public var reducedMotion: Bool

    public init(locale: String = "he", theme: String = "system", textScale: Double = 1.0, reducedMotion: Bool = false) {
        self.locale = locale
        self.theme = theme
        self.textScale = textScale
        self.reducedMotion = reducedMotion
    }

    public func toDictionary() -> [String: Any] {
        [
            "locale": locale,
            "theme": theme,
            "textScale": textScale,
            "reducedMotion": reducedMotion,
        ]
    }
}

/// Projects `KnoblerSessionState` into Surface Kit blocks with automatic UTF-8 isolation ranges
/// and zero bidi control characters in logical text.
public enum SurfaceBlockBuilder {
    public static func chatBlocks(from conversation: ConversationRecord?) -> [SurfaceBlock] {
        guard let conversation else { return [] }
        return conversation.messages.map { message in
            let speaker: String
            switch message.role {
            case .owner: speaker = HebrewCatalog.UI.owner
            case .manager: speaker = HebrewCatalog.UI.manager
            case .system: speaker = HebrewCatalog.UI.system
            }
            let logical = "\(speaker): \(message.text)"
            let isolates = HebrewBidi.detectIsolationRanges(in: logical)
            return SurfaceBlock(surface: .chat, logical: logical, isolates: isolates)
        }
    }

    public static func diffBlocks(from diff: DiffRecord?) -> [SurfaceBlock] {
        guard let diff, !diff.unifiedDiff.isEmpty else { return [] }
        return [SurfaceBlock(surface: .diff, logical: diff.unifiedDiff, isolates: [])]
    }

    public static func errorBlock(for error: LocalizedKCPError) -> SurfaceBlock {
        let logical = error.copy.combinedText
        let isolates = HebrewBidi.detectIsolationRanges(in: logical)
        return SurfaceBlock(surface: .chat, logical: logical, isolates: isolates)
    }
}
