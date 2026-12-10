import Foundation

/// A deterministic navigation decision, kept separate from WebKit so reload behavior
/// can be tested without a window or a running development server.
public enum PreviewNavigationAction: Equatable, Sendable {
    case none
    case load(URL)
    case reload
}

/// Tracks the last requested document and reload revision. A revision change always
/// produces `.reload`; repeated SwiftUI updates with the same inputs do not.
public struct PreviewNavigationState: Equatable, Sendable {
    public private(set) var documentURL: URL?
    public private(set) var reloadRevision: UInt64?

    public init() {
        self.documentURL = nil
        self.reloadRevision = nil
    }

    public mutating func action(
        documentURL newURL: URL?,
        reloadRevision newRevision: UInt64
    ) -> PreviewNavigationAction {
        defer { reloadRevision = newRevision }

        guard let newURL else {
            documentURL = nil
            return .none
        }

        if documentURL != newURL {
            documentURL = newURL
            return .load(newURL)
        }

        if reloadRevision != nil && reloadRevision != newRevision {
            return .reload
        }

        return .none
    }
}
