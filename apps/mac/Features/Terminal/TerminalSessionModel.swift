import Foundation
import KnoblerKit

/// Whatever draws a terminal. `feed` must parse before it returns.
@MainActor
public protocol TerminalScreen: AnyObject {
    func feed(_ text: String)
    /// Moves the viewport to `fraction` (0 top ... 1 bottom) of the scrollable range.
    func scroll(toFraction fraction: Double)
}

public extension TerminalScreen {
    func scroll(toFraction fraction: Double) {}
}

/// Persistence hooks for the viewport of each terminal (T57). Both closures take the terminal id.
public struct TerminalScrollMemory {
    public var load: (String) -> Double?
    public var save: (String, Double) -> Void

    public init(load: @escaping (String) -> Double?, save: @escaping (String, Double) -> Void) {
        self.load = load
        self.save = save
    }
}

/// Hebrew copy for the pane: what happened, what was preserved, what to do next.
public enum TerminalStrings {
    public static let newTerminal = "מסוף חדש"
    public static let endProcess = "סיום התהליך"
    public static let endProcessQuestion = "לסיים את התהליך ולמחוק את הפלט השמור של המסוף?"
    public static let cancel = "ביטול"
    public static let reconnect = "חיבור מחדש"
    public static let picker = "מסוף פעיל"
    public static let rootField = "נתיב מלא לתיקיית הפרויקט"
    public static let openRoot = "פתיחת התיקייה"
    public static let empty = "אין מסוף פתוח."
    public static let truncated = "תחילת הפלט כבר אינה שמורה. הפלט העדכני מוצג."
    public static let exited = "התהליך הסתיים. קוד יציאה"
    public static let noLocalDaemon =
        "המסוף זמין רק מול השירות המקומי. דבר לא השתנה. יש להפעיל את היישום עם כתובת Unix socket של השירות."
    public static let engineMissing =
        "מנוע המסוף אינו כלול בגרסה הזו. המסופים בשירות המקומי ממשיכים לרוץ. נדרשת בנייה שכוללת את SwiftTerm."
    public static let connectionLost =
        "החיבור לשירות המקומי נקטע. המסופים והפלט נשמרים בשירות. יש לבחור בחיבור מחדש."
    public static let requestFailed =
        "הפעולה במסוף נכשלה. המסופים הקיימים לא שונו. יש לבדוק את מצב השירות ולנסות שוב."
}

/// Client-side state of the terminal pane. Everything durable lives in the daemon:
/// reattaching lists its terminals and replays scrollback from offset zero.
@MainActor
public final class TerminalSessionModel: ObservableObject {
    @Published public private(set) var terminals: [DaemonTerminal] = []
    @Published public private(set) var activeID: String?
    @Published public private(set) var isOpen = false
    @Published public private(set) var needsRoot = false
    @Published public private(set) var errorText: String?
    @Published public private(set) var noticeText: String?
    @Published public private(set) var exitCode: Int?
    /// While true, replies the engine generates for old queries are dropped.
    @Published public private(set) var isReplaying = false

    public var scrollMemory: TerminalScrollMemory?
    private let makeClient: () throws -> DaemonTerminalClient
    private var daemon: DaemonTerminalClient?
    private weak var screen: (any TerminalScreen)?
    private var pumpTask: Task<Void, Never>?
    private var inputTail: Task<Void, Never>?
    private var generation = 0
    private var rows = 24
    private var cols = 80

    public init(makeClient: @escaping () throws -> DaemonTerminalClient) {
        self.makeClient = makeClient
    }

    public convenience init(endpoint: KCPEndpoint, projectId: ProjectId) {
        self.init { DaemonTerminalClient(client: try KCPClient(endpoint: endpoint), projectId: projectId) }
    }

    /// Connects and lists terminals. Opens the workspace only if the daemon has
    /// none for this project, so existing terminals are never replaced.
    public func open(root: String, preferred: String? = nil) async {
        await detach()
        errorText = nil
        needsRoot = false
        do {
            let daemon = try makeClient()
            try await daemon.connect()
            self.daemon = daemon
            do {
                terminals = try await daemon.list()
            } catch KCPClientError.rpcError {
                guard !root.isEmpty else {
                    needsRoot = true
                    return
                }
                try await daemon.openWorkspace(root: root)
                terminals = try await daemon.list()
            }
            isOpen = true
            activeID = terminals.first { $0.id == preferred }?.id ?? terminals.last?.id
        } catch {
            fail(error)
        }
    }

    public func newTerminal(argv: [String] = []) async {
        guard let daemon, isOpen else { return }
        do {
            let id = try await daemon.start(argv: argv, rows: rows, cols: cols)
            terminals = try await daemon.list()
            select(id)
        } catch {
            fail(error)
        }
    }

    /// Switches terminals. The view then creates a fresh screen and calls `attach`.
    public func select(_ id: String?) {
        guard id != activeID else { return }
        stopPump()
        activeID = id
        exitCode = nil
        noticeText = nil
    }

    /// Replays the active terminal's scrollback into `screen`, then follows it.
    public func attach(_ screen: any TerminalScreen) {
        stopPump()
        self.screen = screen
        guard let daemon, let id = activeID else { return }
        isReplaying = true
        exitCode = nil
        noticeText = nil
        let generation = generation
        pumpTask = Task { [weak self] in
            await self?.pump(daemon: daemon, id: id, generation: generation)
        }
    }

    /// Called by the view on every viewport move. Ignored while the replay itself moves the viewport.
    public func viewportScrolled(to fraction: Double) {
        guard !isReplaying, let id = activeID else { return }
        scrollMemory?.save(id, fraction)
    }

    /// Keyboard, paste and engine replies, delivered to the PTY in order.
    public func send(_ bytes: [UInt8]) {
        guard !isReplaying, exitCode == nil, let daemon, let id = activeID, !bytes.isEmpty else { return }
        let text = String(decoding: bytes, as: UTF8.self)
        let previous = inputTail
        inputTail = Task { [weak self] in
            await previous?.value
            do {
                try await daemon.write(id: id, text: text)
            } catch {
                self?.fail(error)
            }
        }
    }

    public func resize(rows: Int, cols: Int) {
        guard rows > 0, cols > 0 else { return }
        self.rows = rows
        self.cols = cols
        guard let daemon, let id = activeID else { return }
        Task { try? await daemon.resize(id: id, rows: rows, cols: cols) }
    }

    public func closeActive() async {
        guard let daemon, let id = activeID else { return }
        stopPump()
        do {
            try await daemon.close(id: id)
            terminals = try await daemon.list()
            activeID = terminals.last?.id
            exitCode = nil
        } catch {
            fail(error)
        }
    }

    /// The pane or the app is closing: disconnect only. PTYs keep running.
    public func detach() async {
        stopPump()
        screen = nil
        await inputTail?.value
        inputTail = nil
        let old = daemon
        daemon = nil
        isOpen = false
        await old?.disconnect()
    }

    private func stopPump() {
        generation += 1
        pumpTask?.cancel()
        pumpTask = nil
        isReplaying = false
    }

    private func pump(daemon: DaemonTerminalClient, id: String, generation: Int) async {
        var from: UInt64 = 0
        var delay: UInt64 = 15
        do {
            let listed = try await daemon.list()
            guard generation == self.generation else { return }
            terminals = listed
            let replayEnd = listed.first { $0.id == id }?.end ?? 0
            while !Task.isCancelled {
                let chunk = try await daemon.read(id: id, from: from)
                guard generation == self.generation, let screen else { return }
                // Either the first read of a long session or output outran the reader.
                if chunk.start > from { noticeText = TerminalStrings.truncated }
                from = chunk.next
                if !chunk.text.isEmpty {
                    screen.feed(chunk.text)
                    delay = 15
                }
                if isReplaying, from >= replayEnd || chunk.text.isEmpty {
                    // The engine posts its replies to the main queue; let them
                    // arrive (and be dropped) before input is accepted again.
                    await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
                    guard generation == self.generation else { return }
                    isReplaying = false
                    if let saved = scrollMemory?.load(id) { screen.scroll(toFraction: saved) }
                }
                if chunk.text.isEmpty {
                    if let code = chunk.exit {
                        exitCode = code
                        return
                    }
                    try await Task.sleep(nanoseconds: delay * 1_000_000)
                    delay = min(delay * 2, 200)
                }
            }
        } catch is CancellationError {
            return
        } catch {
            guard generation == self.generation else { return }
            fail(error)
        }
    }

    private func fail(_ error: Error) {
        isReplaying = false
        switch error {
        case KCPClientError.rpcError:
            errorText = TerminalStrings.requestFailed
        default:
            errorText = TerminalStrings.connectionLost
        }
    }
}
