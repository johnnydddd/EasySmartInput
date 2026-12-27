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
    private let resources: URL? = Bundle.main.resourceURL?.appendingPathComponent("LocalAI")

    public var hasRuntime: Bool {
        guard ProcessInfo.processInfo.isOperatingSystemAtLeast(OperatingSystemVersion(majorVersion: 14, minorVersion: 0, patchVersion: 0)), let resources else { return false }
        let runtime = resources.appendingPathComponent("EasySmartInputAI")
        let files = FileManager.default
        return files.isExecutableFile(atPath: runtime.appendingPathComponent("EasySmartInputAI").path)
            && files.fileExists(atPath: runtime.appendingPathComponent("CKIP.mlmodelc").path)
            && files.fileExists(atPath: runtime.appendingPathComponent("vocab.txt").path)
    }

    public var isAvailable: Bool { hasRuntime }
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
                lock.lock()
                guard !busy, ready, !cancellation.isCancelled else {
                    lock.unlock()
                    continuation.resume(returning: nil)
                    warm()
                    return
                }
                busy = true
                let ticket = generation
                lock.unlock()
                queue.async {
                    let result = self.rankSynchronously(request, ticket: ticket, cancellation: cancellation)
                    self.finish(ticket: ticket)
                    continuation.resume(returning: result)
                }
            }
        }, onCancel: { cancellation.cancel() })
    }

    private final class Cancellation: @unchecked Sendable {
        private let lock = NSLock()
        private var cancelled = false
        var isCancelled: Bool { lock.lock(); defer { lock.unlock() }; return cancelled }
        func cancel() { lock.lock(); cancelled = true; lock.unlock() }
    }

    private func finish(ticket: UInt64) {
        lock.lock()
        if ticket == generation { busy = false }
        lock.unlock()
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
            var data = try JSONEncoder().encode(request)
            data.append(10)
            try writer.write(contentsOf: data)
            let line = try readLine(reader, timeout: 1000)
            let result = try JSONDecoder().decode(AiRankingResult.self, from: line)
            return cancellation.isCancelled ? nil : result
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
        child.arguments = [resources.appendingPathComponent("EasySmartInputAI").path]
        child.standardInput = stdin
        child.standardOutput = stdout
        child.standardError = FileHandle.nullDevice
        do { try child.run() } catch { lock.unlock(); throw error }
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
            guard Darwin.poll(&descriptor, 1, remaining) > 0,
                  let byte = try handle.read(upToCount: 1), !byte.isEmpty else { break }
            if byte.first == 10 { return data }
            data.append(byte)
        }
        throw EasySmartInputError.engine("Model response timeout")
    }
}
