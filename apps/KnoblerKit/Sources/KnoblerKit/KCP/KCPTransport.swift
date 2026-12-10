import Foundation
#if canImport(Darwin)
import Darwin
#elseif canImport(Glibc)
import Glibc
#endif

public enum KCPTransportError: Error, Equatable, Sendable {
    case notConnected
    case invalidEndpoint(String)
    case socketPathTooLong(Int)
    case connectionFailed(String)
    case writeFailed(String)
    case messageTooLarge(Int)
    case decodingFailed(String)
    case disconnected
}

public enum KCPEndpoint: Equatable, Sendable {
    case unixSocket(path: String)
    case webSocket(url: URL, token: String)
    case webSocketWithTokenFile(url: URL, tokenFile: URL)

    public func makeTransport() throws -> any KCPTransport {
        switch self {
        case .unixSocket(let path):
            return KCPUnixSocketTransport(socketPath: path)
        case .webSocket(let url, let token):
            return try KCPWebSocketTransport(url: url, token: token)
        case .webSocketWithTokenFile(let url, let tokenFile):
            let rawToken = try String(contentsOf: tokenFile, encoding: .utf8)
                .trimmingCharacters(in: .whitespacesAndNewlines)
            return try KCPWebSocketTransport(url: url, token: rawToken)
        }
    }
}

public protocol KCPTransport: Sendable {
    func connect() async throws
    func disconnect() async
    func send(_ command: Command) async throws
    var messages: AsyncThrowingStream<KCPIncomingMessage, Error> { get }
}

/// Newline-delimited UTF-8 JSON over a user-scoped POSIX Unix domain socket.
public final class KCPUnixSocketTransport: KCPTransport, @unchecked Sendable {
    public static let maxMessageBytes = 1024 * 1024

    private let socketPath: String
    private let lock = NSLock()
    private var fileDescriptor: Int32 = -1
    private var isClosed = false
    private let readQueue = DispatchQueue(label: "app.knobler.kcp.unix.read", qos: .userInitiated)

    private let stream: AsyncThrowingStream<KCPIncomingMessage, Error>
    private let continuation: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation

    public var messages: AsyncThrowingStream<KCPIncomingMessage, Error> { stream }

    public init(socketPath: String) {
        self.socketPath = socketPath
        var captured: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation!
        self.stream = AsyncThrowingStream { continuation in
            captured = continuation
        }
        self.continuation = captured
    }

    deinit {
        closeDescriptor()
    }

    public func connect() async throws {
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else {
            throw KCPTransportError.connectionFailed(String(cString: strerror(errno)))
        }

        #if canImport(Darwin)
        var noSigPipe: Int32 = 1
        _ = setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &noSigPipe, socklen_t(MemoryLayout<Int32>.size))
        #endif

        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let pathBytes = Array(socketPath.utf8)
        let maxLen = MemoryLayout.size(ofValue: addr.sun_path)
        guard pathBytes.count < maxLen else {
            close(fd)
            throw KCPTransportError.socketPathTooLong(pathBytes.count)
        }

        withUnsafeMutableBytes(of: &addr.sun_path) { rawBuffer in
            for (index, byte) in pathBytes.enumerated() {
                rawBuffer[index] = byte
            }
            rawBuffer[pathBytes.count] = 0
        }
        #if canImport(Darwin)
        addr.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        #endif

        let connectResult = withUnsafePointer(to: &addr) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { sockPtr in
                #if canImport(Darwin)
                Darwin.connect(fd, sockPtr, socklen_t(MemoryLayout<sockaddr_un>.size))
                #else
                Glibc.connect(fd, sockPtr, socklen_t(MemoryLayout<sockaddr_un>.size))
                #endif
            }
        }

        guard connectResult == 0 else {
            let errText = String(cString: strerror(errno))
            close(fd)
            throw KCPTransportError.connectionFailed(errText)
        }

        lock.withLock {
            fileDescriptor = fd
            isClosed = false
        }

        startReadLoop(fd: fd)
    }

    public func disconnect() async {
        closeDescriptor()
        continuation.finish()
    }

    public func send(_ command: Command) async throws {
        let encoder = JSONEncoder()
        var payload = try encoder.encode(command)
        if payload.count + 1 > Self.maxMessageBytes {
            throw KCPTransportError.messageTooLarge(payload.count + 1)
        }
        payload.append(0x0A) // LF delimiter

        let fd: Int32 = lock.withLock {
            isClosed ? -1 : fileDescriptor
        }
        guard fd >= 0 else {
            throw KCPTransportError.notConnected
        }

        try payload.withUnsafeBytes { rawBuffer in
            guard let base = rawBuffer.baseAddress else { return }
            var totalWritten = 0
            while totalWritten < rawBuffer.count {
                let written = write(fd, base.advanced(by: totalWritten), rawBuffer.count - totalWritten)
                if written < 0 {
                    if errno == EINTR { continue }
                    throw KCPTransportError.writeFailed(String(cString: strerror(errno)))
                }
                if written == 0 {
                    throw KCPTransportError.disconnected
                }
                totalWritten += written
            }
        }
    }

    private func closeDescriptor() {
        let fdToClose: Int32 = lock.withLock {
            guard !isClosed else { return -1 }
            isClosed = true
            let fd = fileDescriptor
            fileDescriptor = -1
            return fd
        }
        if fdToClose >= 0 {
            _ = shutdown(fdToClose, SHUT_RDWR)
            _ = close(fdToClose)
        }
    }

    private func startReadLoop(fd: Int32) {
        readQueue.async { [weak self] in
            guard let self else { return }
            var buffer = Data()
            var chunk = [UInt8](repeating: 0, count: 8192)
            while true {
                let count = read(fd, &chunk, chunk.count)
                if count > 0 {
                    buffer.append(chunk, count: count)
                    while let newlineIndex = buffer.firstIndex(of: 0x0A) {
                        let lineData = Data(buffer[..<newlineIndex])
                        buffer.removeSubrange(...newlineIndex)
                        if lineData.count > Self.maxMessageBytes {
                            self.continuation.finish(throwing: KCPTransportError.messageTooLarge(lineData.count))
                            self.closeDescriptor()
                            return
                        }
                        if lineData.isEmpty { continue }
                        do {
                            let message = try KCPIncomingMessage.decode(from: lineData)
                            self.continuation.yield(message)
                        } catch {
                            self.continuation.finish(throwing: KCPTransportError.decodingFailed(String(describing: error)))
                            self.closeDescriptor()
                            return
                        }
                    }
                    if buffer.count > Self.maxMessageBytes {
                        self.continuation.finish(throwing: KCPTransportError.messageTooLarge(buffer.count))
                        self.closeDescriptor()
                        return
                    }
                } else if count == 0 {
                    self.continuation.finish()
                    self.closeDescriptor()
                    return
                } else {
                    if errno == EINTR { continue }
                    let closedByUser = self.lock.withLock { self.isClosed }
                    if closedByUser {
                        self.continuation.finish()
                    } else {
                        self.continuation.finish(throwing: KCPTransportError.disconnected)
                    }
                    self.closeDescriptor()
                    return
                }
            }
        }
    }
}

/// Authenticated loopback WebSocket transport (compatible with macOS 14+ and iOS 17+).
public final class KCPWebSocketTransport: KCPTransport, @unchecked Sendable {
    private let authenticatedURL: URL
    private let lock = NSLock()
    private var session: URLSession?
    private var task: URLSessionWebSocketTask?
    private var receiveLoopTask: Task<Void, Never>?
    private var isClosed = false

    private let stream: AsyncThrowingStream<KCPIncomingMessage, Error>
    private let continuation: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation

    public var messages: AsyncThrowingStream<KCPIncomingMessage, Error> { stream }

    public init(url: URL, token: String) throws {
        guard var components = URLComponents(url: url, resolvingAgainstBaseURL: false) else {
            throw KCPTransportError.invalidEndpoint(url.absoluteString)
        }
        var items = components.queryItems ?? []
        items.removeAll { $0.name == "token" }
        items.append(URLQueryItem(name: "token", value: token))
        components.queryItems = items
        guard let finalURL = components.url else {
            throw KCPTransportError.invalidEndpoint(url.absoluteString)
        }
        self.authenticatedURL = finalURL

        var captured: AsyncThrowingStream<KCPIncomingMessage, Error>.Continuation!
        self.stream = AsyncThrowingStream { continuation in
            captured = continuation
        }
        self.continuation = captured
    }

    public func connect() async throws {
        let session = URLSession(configuration: .ephemeral)
        let wsTask = session.webSocketTask(with: authenticatedURL)
        wsTask.maximumMessageSize = KCPUnixSocketTransport.maxMessageBytes

        lock.withLock {
            self.session = session
            self.task = wsTask
            self.isClosed = false
        }

        wsTask.resume()
        // Verify handshake by sending a protocol ping before returning.
        try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Void, Error>) in
            wsTask.sendPing { error in
                if let error {
                    cont.resume(throwing: KCPTransportError.connectionFailed(error.localizedDescription))
                } else {
                    cont.resume(returning: ())
                }
            }
        }

        let loop = Task { [weak self] in
            guard let self else { return }
            await self.runReceiveLoop(task: wsTask)
        }
        lock.withLock {
            self.receiveLoopTask = loop
        }
    }

    public func disconnect() async {
        let (wsTask, urlSession, loop) = lock.withLock { () -> (URLSessionWebSocketTask?, URLSession?, Task<Void, Never>?) in
            isClosed = true
            let result = (task, session, receiveLoopTask)
            task = nil
            session = nil
            receiveLoopTask = nil
            return result
        }
        loop?.cancel()
        wsTask?.cancel(with: .normalClosure, reason: nil)
        urlSession?.invalidateAndCancel()
        continuation.finish()
    }

    public func send(_ command: Command) async throws {
        let wsTask = lock.withLock { isClosed ? nil : task }
        guard let wsTask else {
            throw KCPTransportError.notConnected
        }
        let data = try JSONEncoder().encode(command)
        guard let text = String(data: data, encoding: .utf8) else {
            throw KCPTransportError.writeFailed("UTF-8 encoding failed")
        }
        try await wsTask.send(.string(text))
    }

    private func runReceiveLoop(task wsTask: URLSessionWebSocketTask) async {
        while !Task.isCancelled {
            do {
                let frame = try await wsTask.receive()
                let data: Data
                switch frame {
                case .string(let text):
                    data = Data(text.utf8)
                case .data(let raw):
                    data = raw
                @unknown default:
                    continue
                }
                let decoded = try KCPIncomingMessage.decode(from: data)
                continuation.yield(decoded)
            } catch {
                let closedByUser = lock.withLock { isClosed }
                if closedByUser || Task.isCancelled {
                    continuation.finish()
                } else {
                    continuation.finish(throwing: KCPTransportError.disconnected)
                }
                return
            }
        }
        continuation.finish()
    }
}
