import Foundation
import SwiftUI
import KnoblerKit

/// Why a keystroke was not sent. `noGrant` means the daemon refused and wrote zero bytes.
public enum TerminalInputError: Error, Equatable, Sendable {
    case noGrant, exited, noTerminal, empty, tooLong
}

/// Live, read-only view of the daemon's PTYs. Typing is allowed only under a daemon-enforced, time-boxed grant.
///
/// Reading: `pump()` reads from the last offset until the daemon has nothing newer. A timer calls it while the
/// view is on screen. Typing: `send` always asks the daemon, which refuses without a live grant and writes zero bytes.
@MainActor
public final class PhoneTerminalModel: ObservableObject {
    /// Per read. A reply frame is limited to 48 KiB and an escape byte costs six in JSON, so stay well below.
    public static let readLimit = 7 * 1024
    /// On first opening a terminal only this much recent output is fetched.
    public static let tailBytes: UInt64 = 32 * 1024
    public static let maxInputBytes = 4 * 1024

    @Published public private(set) var terminals: [PhoneTerminalInfo] = []
    @Published public private(set) var selectedID: String?
    @Published public private(set) var output = TerminalOutputBuffer()
    @Published public private(set) var exitCode: Int?
    @Published public private(set) var omittedEarlier = false
    @Published public private(set) var inputOpen = false
    @Published public private(set) var notice: String?
    @Published public private(set) var accessDenied = false

    private let source: any PhoneTerminalSource
    private let pollInterval: Duration
    private var offset: UInt64 = 0
    private var firstRead = false
    private var pollTask: Task<Void, Never>?
    private var pumping = false

    public init(
        source: any PhoneTerminalSource, pollInterval: Duration = .seconds(1)
    ) {
        self.source = source
        self.pollInterval = pollInterval
    }

    // MARK: Reading

    public var isReadOnly: Bool { !inputOpen }

    /// Starts the poll loop. Safe to call twice.
    public func start() {
        guard pollTask == nil else { return }
        pollTask = Task { [weak self] in
            while !Task.isCancelled {
                await self?.pump()
                guard let interval = self?.pollInterval else { return }
                try? await Task.sleep(for: interval)
            }
        }
    }

    /// Leaving the view stops reading and closes the input line.
    public func stop() {
        pollTask?.cancel()
        pollTask = nil
        closeInput()
    }

    public func select(_ id: String) {
        guard id != selectedID else { return }
        selectedID = id
        closeInput()
        output = TerminalOutputBuffer()
        exitCode = nil
        omittedEarlier = false
        offset = 0
        firstRead = true
    }

    /// One refresh: the terminal list, then everything new in the selected terminal.
    public func pump() async {
        guard !pumping, !accessDenied else { return }
        pumping = true
        defer { pumping = false }
        do {
            let list = try await source.list()
            terminals = list
            if selectedID == nil || !list.contains(where: { $0.id == selectedID }) {
                if let pick = list.last(where: { $0.exit == nil }) ?? list.last { select(pick.id) } else { selectedID = nil }
            }
            guard let id = selectedID, let info = list.first(where: { $0.id == id }) else { notice = nil; return }
            if firstRead {
                firstRead = false
                if info.end > Self.tailBytes { offset = info.end - Self.tailBytes; omittedEarlier = true }
            }
            // Bounded loop: a chatty program cannot pin the view in one pump.
            for _ in 0..<16 {
                let chunk = try await source.read(id: id, from: offset, limit: Self.readLimit)
                guard id == selectedID else { return }
                if chunk.start > offset { omittedEarlier = true }
                let wasEmpty = output.isEmpty
                var text = chunk.text
                if wasEmpty, omittedEarlier { text = String(text.drop(while: { $0 == "\u{FFFD}" })) }
                output.append(text)
                exitCode = chunk.exit
                let advanced = chunk.next > offset
                offset = max(offset, chunk.next)
                if !advanced { break }
            }
            notice = nil
            if exitCode != nil { inputOpen = false }
        } catch {
            notice = TerminalCopy.failure(error)
            if case KCPClientError.rpcError(let response) = error, response.error.data.kind == .notAuthorized {
                accessDenied = true
            }
        }
    }

    // MARK: Input

    /// Opens the input line. This is a screen state only: the permission to type is a daemon grant that the
    /// owner issues on the Mac (`device.grant`, time-boxed, one terminal). The phone never decides it.
    public func openInput() {
        guard selectedID != nil, exitCode == nil else { return }
        inputOpen = true
    }

    public func closeInput() { inputOpen = false }

    /// Sends `text` to the selected terminal. The daemon decides: without a live grant it answers `not_authorized`
    /// and writes nothing, and the refusal is shown here.
    public func send(_ text: String) async throws {
        guard !text.isEmpty else { throw TerminalInputError.empty }
        guard let id = selectedID else { throw TerminalInputError.noTerminal }
        if exitCode != nil { throw TerminalInputError.exited }
        guard text.utf8.count <= Self.maxInputBytes else { throw TerminalInputError.tooLong }
        do {
            try await source.write(id: id, text: text)
        } catch KCPClientError.rpcError(let response) where response.error.data.kind == .notAuthorized {
            // The daemon refused: the grant is missing, expired or revoked. Nothing reached the PTY.
            throw TerminalInputError.noGrant
        }
    }

    /// A line typed in the view: sent with a carriage return, as a keyboard's Return does.
    public func sendLine(_ text: String) async throws {
        try await send(text + "\r")
    }
}
