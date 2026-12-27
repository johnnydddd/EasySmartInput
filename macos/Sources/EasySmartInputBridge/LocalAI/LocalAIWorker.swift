import Foundation
import Darwin

public struct AiRankingRequest: Codable, Sendable {
    public let revision: UInt64
    public let left: String
    public let right: String
    public let options: [String]
}

public struct AiRankingResult: Codable, Sendable {
    public let revision: UInt64
    public let choice: Int
    public let probability: Double
    public let margin: Double
}

public protocol CandidateRanker: Sendable {
    var isAvailable: Bool { get }
    var isReady: Bool { get }
    var isIdle: Bool { get }
    var startupFailed: Bool { get }
    @MainActor var isPreparing: Bool { get }
    @MainActor func configure(enabled: Bool)
    func warm()
    func rank(_ request: AiRankingRequest) async -> AiRankingResult?
}

extension LocalAIWorker: CandidateRanker {
    @MainActor public var isPreparing: Bool { LocalAIModelManager.shared.status.isBusy }

    @MainActor public func configure(enabled: Bool) {
        guard hasRuntime else { return }
        let manager = LocalAIModelManager.shared
        if !enabled {
            manager.setEnabled(false)
        } else if manager.status == .notInstalled {
            manager.download()
        } else if manager.status == .installed {
            warm()
        }
    }
}

/// A single private Core ML process, shared by text sessions. All pipe I/O is
/// serialized off the main thread, and a process can be terminated at any time.
public final class LocalAIWorker: @unchecked Sendable {
    public static let shared = LocalAIWorker()
    private let queue = DispatchQueue(label: "EasySmartInput.LocalAI", qos: .utility)
    private let lock = NSLock()
    private var process: Process?
    private var input: FileHandle?
    private var output: FileHandle?
    private var generation: UInt64 = 0
    private var busy = false
    private var ready = false
    private var lastFailure: Date?
    private let resources: URL?
    private let idleInterval: TimeInterval
    private let pressure: DispatchSourceMemoryPressure
    private var idleWork: DispatchWorkItem?
    private var lastUse = DispatchTime.now()
    private let encoder = JSONEncoder()
    private let decoder = JSONDecoder()

    init(resources: URL? = Bundle.main.resourceURL?.appendingPathComponent("LocalAI"),
         idleInterval: TimeInterval = 120) {
        self.resources = resources
        self.idleInterval = idleInterval
        pressure = DispatchSource.makeMemoryPressureSource(eventMask: [.warning, .critical],
                                                           queue: .global(qos: .utility))
        pressure.setEventHandler { [weak self] in self?.stop() }
        pressure.resume()
    }

    deinit {
        pressure.cancel()
        stop()
    }

    public var isIdle: Bool {
        lock.lock()
        defer { lock.unlock() }
        return process == nil && !busy && lastFailure == nil
    }

    private func expireIfIdle() {
        lock.lock()
        defer { lock.unlock() }
        if !busy, ready, DispatchTime.now() >= lastUse + idleInterval {
            resetWorker()
        }
    }

    public var hasRuntime: Bool {
        guard ProcessInfo.processInfo.isOperatingSystemAtLeast(OperatingSystemVersion(majorVersion: 14, minorVersion: 0, patchVersion: 0)), let resources else { return false }
        let runtime = resources.appendingPathComponent("EasySmartInputAI")
        let files = FileManager.default
        return files.isExecutableFile(atPath: runtime.appendingPathComponent("EasySmartInputAI").path)
    }

    public var isAvailable: Bool { hasRuntime && (isReady || LocalAIModelStorage.isInstalled()) }
    public var isReady: Bool {
        lock.lock()
        defer { lock.unlock() }
        return ready && process?.isRunning == true
    }


    public var startupFailed: Bool {
        lock.lock()
        defer { lock.unlock() }
        return lastFailure != nil && !ready
    }

    private func resetWorker() {
        idleWork?.cancel()
        idleWork = nil
        generation &+= 1
        if let process, process.isRunning { process.terminate() }
        process = nil
        input = nil
        output = nil
        ready = false
        busy = false
        lastFailure = nil
    }

    public func stop() {
        lock.lock()
        defer { lock.unlock() }
        resetWorker()
    }

    public func warm() {
        guard isAvailable else { return }
        lock.lock()
        if ready && process?.isRunning != true { resetWorker() }
        guard !busy, !ready, lastFailure.map({ Date().timeIntervalSince($0) >= 10 }) ?? true else { lock.unlock(); return }
        busy = true
        let ticket = generation
        lock.unlock()
        queue.async {
            do { _ = try self.connect(ticket: ticket) }
            catch { self.fail(ticket: ticket) }
            self.finish(ticket: ticket)
        }
    }

    public func rank(_ request: AiRankingRequest) async -> AiRankingResult? {
        guard isAvailable, !Task.isCancelled else { return nil }
        let cancellation = Cancellation()
        return await withTaskCancellationHandler(operation: {
            await withCheckedContinuation { continuation in
                guard cancellation.register(continuation) else { return }
                lock.lock()
                guard !busy, ready, !cancellation.isCancelled else {
                    lock.unlock()
                    cancellation.resolve(nil)
                    if !cancellation.isCancelled { warm() }
                    return
                }
                busy = true
                let ticket = generation
                lock.unlock()
                queue.async {
                    let result = self.rankSynchronously(request, ticket: ticket, cancellation: cancellation)
                    self.finish(ticket: ticket)
                    cancellation.resolve(result)
                }
            }
        }, onCancel: { cancellation.cancel() })
    }

    private final class Cancellation: @unchecked Sendable {
        private let lock = NSLock()
        private var cancelled = false
        var isCancelled: Bool { lock.lock(); defer { lock.unlock() }; return cancelled }
        private var pending: CheckedContinuation<AiRankingResult?, Never>?

        func register(_ continuation: CheckedContinuation<AiRankingResult?, Never>) -> Bool {
            lock.lock()
            if cancelled {
                lock.unlock()
                continuation.resume(returning: nil)
                return false
            }
            pending = continuation
            lock.unlock()
            return true
        }

        func resolve(_ result: AiRankingResult?) {
            lock.lock()
            let continuation = pending
            pending = nil
            let value = cancelled ? nil : result
            lock.unlock()
            continuation?.resume(returning: value)
        }

        func cancel() {
            lock.lock()
            cancelled = true
            lock.unlock()
            // Return immediately. The serial reader drains the outstanding
            // reply so it cannot be mistaken for the next request.
            resolve(nil)
        }
    }

    private func finish(ticket: UInt64) {
        lock.lock()
        defer { lock.unlock() }
        guard ticket == generation else { return }
        busy = false
        guard ready else { return }
        lastUse = .now()
        idleWork?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.expireIfIdle() }
        idleWork = work
        queue.asyncAfter(deadline: lastUse + idleInterval, execute: work)
    }

    private func fail(ticket: UInt64) {
        lock.lock()
        if ticket == generation {
            if let process, process.isRunning { process.terminate() }
            process = nil
            input = nil
            output = nil
            ready = false
            lastFailure = Date()
        }
        lock.unlock()
    }

    private func rankSynchronously(_ request: AiRankingRequest, ticket: UInt64, cancellation: Cancellation) -> AiRankingResult? {
        guard !cancellation.isCancelled else { return nil }
        do {
            let (writer, reader) = try connect(ticket: ticket)
            lock.lock()
            let valid = ticket == generation
            lock.unlock()
            guard valid, !cancellation.isCancelled else { return nil }
            var data = try encoder.encode(request)
            data.append(10)
            try writer.write(contentsOf: data)
            let line = try readLine(reader, timeout: 1000)
            guard !cancellation.isCancelled else { return nil }
            if let result = try? decoder.decode(AiRankingResult.self, from: line) {
                guard result.revision == request.revision, request.options.indices.contains(result.choice),
                      (0...1).contains(result.probability), (0...1).contains(result.margin) else { return nil }
                return result
            }
            if (try? decoder.decode([String: String].self, from: line))?["error"] != nil { return nil }
            throw EasySmartInputError.engine("Invalid model response")
        } catch {
            fail(ticket: ticket)
            return nil
        }
    }

    private func connect(ticket: UInt64) throws -> (FileHandle, FileHandle) {
        lock.lock()
        guard generation == ticket, let resources else {
            lock.unlock()
            throw EasySmartInputError.engine("AI disabled")
        }
        if ready, let process, process.isRunning, let input, let output {
            lock.unlock()
            return (input, output)
        }
        let child = Process()
        let stdin = Pipe(), stdout = Pipe()
        child.executableURL = resources.appendingPathComponent("EasySmartInputAI/EasySmartInputAI")
        child.arguments = [LocalAIModelStorage.directory.path]
        child.standardInput = stdin
        child.standardOutput = stdout
        child.standardError = FileHandle.nullDevice
        lock.unlock()
        try child.run()
        lock.lock()
        guard generation == ticket else {
            lock.unlock()
            child.terminate()
            throw EasySmartInputError.engine("AI disabled")
        }
        process = child
        input = stdin.fileHandleForWriting
        _ = fcntl(stdin.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        output = stdout.fileHandleForReading
        lock.unlock()
        let ready = try JSONSerialization.jsonObject(with: readLine(stdout.fileHandleForReading, timeout: 30000)) as? [String: Any]
        guard ready?["ready"] as? Bool == true, ready?["provider"] as? String == "CoreML",
              ready?["model"] as? String == "ckiplab/bert-base-chinese" else {
            throw EasySmartInputError.engine("Core ML 無法啟動")
        }
        lock.lock()
        let valid = ticket == generation
        if valid { self.ready = true; lastFailure = nil }
        lock.unlock()
        guard valid else { throw EasySmartInputError.engine("AI disabled") }
        return (stdin.fileHandleForWriting, stdout.fileHandleForReading)
    }

    private func readLine(_ handle: FileHandle, timeout: Int) throws -> Data {
        let deadline = DispatchTime.now().uptimeNanoseconds + UInt64(timeout) * 1_000_000
        var data = Data()
        while data.count < 8192 {
            let now = DispatchTime.now().uptimeNanoseconds
            guard now < deadline else { break }
            var descriptor = pollfd(fd: handle.fileDescriptor, events: Int16(POLLIN), revents: 0)
            let remaining = Int32(max(1, (deadline - now) / 1_000_000))
            let status = Darwin.poll(&descriptor, 1, remaining)
            if status < 0 && errno == EINTR { continue }
            guard status > 0 else { break }
            // At most one request is in flight on this pipe.
            var chunk = [UInt8](repeating: 0, count: min(1024, 8192 - data.count))
            let count = chunk.withUnsafeMutableBytes { Darwin.read(descriptor.fd, $0.baseAddress, $0.count) }
            if count < 0 && errno == EINTR { continue }
            guard count > 0 else { break }
            let bytes = chunk.prefix(count)
            if let newline = bytes.firstIndex(of: 10) {
                data.append(contentsOf: bytes[..<newline])
                return data
            }
            data.append(contentsOf: bytes)
        }
        throw EasySmartInputError.engine("Model response timeout")
    }
}
