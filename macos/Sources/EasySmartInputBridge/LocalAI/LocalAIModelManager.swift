import Foundation
import Combine
import CryptoKit

/// Model releases are pinned independently from the app version.
public enum LocalAIModelStorage {
    public static let revision = "5d6b44df1b2bc36caa6b3009c48c898c7920c8ecadff82e54a2f0e96835e1dd8"
    public static let source = URL(string: "https://github.com/johnnydddd/EasySmartInput/releases/download/v0.5.2/")!
    public static let archive = "CKIP-CoreML-v1.zip"
    public static let downloadBytes: Int64 = 188919862
    public static var directory: URL {
        EasySmartInputDataLocation.profileDirectory
            .appendingPathComponent("Models/ckip-coreml-v1", isDirectory: true)
    }

    private static let requiredFiles: [String: Int] = [
        "CKIP.mlmodelc/weights/weight.bin": 204593616,
        "CKIP.mlmodelc/model.mil": 255030,
        "CKIP.mlmodelc/coremldata.bin": 425,
        "vocab.txt": 109540
    ]

    public static func isInstalled(at directory: URL = directory) -> Bool {
        guard (try? String(contentsOf: directory.appendingPathComponent(".verified"), encoding: .utf8)) == revision else { return false }
        return requiredFiles.allSatisfy { path, expectedSize in
            let url = directory.appendingPathComponent(path)
            guard let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
                  values.isRegularFile == true, let size = values.fileSize else { return false }
            return size == expectedSize
        }
    }

    static func unpack(in directory: URL) throws {
        let url = directory.appendingPathComponent(archive)
        let values = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true,
              let size = values.fileSize, Int64(size) == downloadBytes else {
            throw EasySmartInputError.engine("模型檔案大小不符，請重新下載。")
        }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        var hash = SHA256()
        while let data = try handle.read(upToCount: 1024 * 1024), !data.isEmpty { hash.update(data: data) }
        let digest = hash.finalize().map { String(format: "%02x", $0) }.joined()
        guard digest == revision else {
            throw EasySmartInputError.engine("模型檔案 SHA-256 驗證失敗，請重新下載。")
        }
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/ditto")
        process.arguments = ["-x", "-k", url.path, directory.path]
        try process.run()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            throw EasySmartInputError.engine("無法解壓縮 Core ML 模型，請檢查磁碟空間。")
        }
        try FileManager.default.removeItem(at: url)
    }
}

@MainActor
public final class LocalAIModelManager: ObservableObject {
    public enum Status: Equatable {
        case notInstalled, downloading(Double), verifying, installed, failed(String)
        public var isBusy: Bool {
            switch self { case .downloading, .verifying: return true; default: return false }
        }
    }

    public static let shared = LocalAIModelManager()
    @Published public private(set) var status: Status
    public let directory: URL
    private let source: URL
    private var session: URLSession?
    private var activeID: UUID?

    public init(directory: URL = LocalAIModelStorage.directory, source: URL = LocalAIModelStorage.source) {
        self.directory = directory
        self.source = source
        status = LocalAIModelStorage.isInstalled(at: directory) ? .installed : .notInstalled
    }

    public func setEnabled(_ enabled: Bool) {
        if enabled { download() }
        else {
            cancel()
            if directory == LocalAIModelStorage.directory { LocalAIWorker.shared.stop() }
        }
    }

    public func download() {
        guard activeID == nil else { return }
        if LocalAIModelStorage.isInstalled(at: directory) {
            status = .installed
            if directory == LocalAIModelStorage.directory { LocalAIWorker.shared.warm() }
            return
        }
        let id = UUID()
        let staging = directory.deletingLastPathComponent().appendingPathComponent(".model-download-" + id.uuidString)
        do { try FileManager.default.createDirectory(at: staging, withIntermediateDirectories: true) }
        catch { status = .failed(error.localizedDescription); return }
        activeID = id
        status = .downloading(0)
        let destination = staging.appendingPathComponent(LocalAIModelStorage.archive)
        let transfer = ModelDownloadTransfer(destination: destination, size: LocalAIModelStorage.downloadBytes, progress: { [weak self] bytes in
            Task { @MainActor in
                guard let self, self.activeID == id, case .downloading = self.status else { return }
                self.status = .downloading(Double(bytes) / Double(LocalAIModelStorage.downloadBytes))
            }
        }, complete: { [weak self] result in
            Task { @MainActor in
                guard let self, self.activeID == id else {
                    try? FileManager.default.removeItem(at: staging)
                    return
                }
                self.session?.finishTasksAndInvalidate()
                self.session = nil
                switch result {
                case .failure(let error): self.fail(error, staging: staging)
                case .success:
                    self.status = .verifying
                    let verified = await Task.detached(priority: .utility) {
                        Result { try LocalAIModelStorage.unpack(in: staging) }
                    }.value
                    guard self.activeID == id else { try? FileManager.default.removeItem(at: staging); return }
                    switch verified {
                    case .failure(let error): self.fail(error, staging: staging)
                    case .success: self.installVerified(staging: staging, id: id)
                    }
                }
            }
        })
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 60
        configuration.timeoutIntervalForResource = 1800
        let session = URLSession(configuration: configuration, delegate: transfer, delegateQueue: nil)
        self.session = session
        session.downloadTask(with: source.appendingPathComponent(LocalAIModelStorage.archive)).resume()
    }

    private func fail(_ error: Error, staging: URL) {
        activeID = nil
        status = .failed(error.localizedDescription)
        try? FileManager.default.removeItem(at: staging)
    }

    private func installVerified(staging: URL, id: UUID) {
        guard activeID == id else { try? FileManager.default.removeItem(at: staging); return }
        defer { try? FileManager.default.removeItem(at: staging) }
        do {
            try LocalAIModelStorage.revision.write(to: staging.appendingPathComponent(".verified"), atomically: true, encoding: .utf8)
            guard LocalAIModelStorage.isInstalled(at: staging) else {
                throw EasySmartInputError.engine("模型內容不完整")
            }
            if !LocalAIModelStorage.isInstalled(at: directory) {
                if FileManager.default.fileExists(atPath: directory.path) { try FileManager.default.removeItem(at: directory) }
                do { try FileManager.default.moveItem(at: staging, to: directory) }
                catch {
                    guard LocalAIModelStorage.isInstalled(at: directory) else { throw error }
                }
            }
            guard LocalAIModelStorage.isInstalled(at: directory) else { throw EasySmartInputError.engine("模型安裝驗證失敗") }
            activeID = nil
            status = .installed
            if directory == LocalAIModelStorage.directory { LocalAIWorker.shared.warm() }
        } catch { fail(error, staging: staging) }
    }

    public func cancel() {
        activeID = nil
        session?.invalidateAndCancel()
        session = nil
        status = LocalAIModelStorage.isInstalled(at: directory) ? .installed : .notInstalled
    }

    public func removeModel() {
        cancel()
        if directory == LocalAIModelStorage.directory { LocalAIWorker.shared.stop() }
        do {
            if FileManager.default.fileExists(atPath: directory.path) { try FileManager.default.removeItem(at: directory) }
            status = .notInstalled
        } catch { status = .failed(error.localizedDescription) }
    }

    public func refreshStatus() {
        guard activeID == nil else { return }
        if LocalAIModelStorage.isInstalled(at: directory) { status = .installed }
        else if status == .installed { status = .notInstalled }
    }
}

private final class ModelDownloadTransfer: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    private var lastProgress: UInt64 = 0
    private var oversized = false
    private let destination: URL
    private let size: Int64
    private let progress: (Int64) -> Void
    private let complete: (Result<Void, Error>) -> Void

    init(destination: URL, size: Int64, progress: @escaping (Int64) -> Void, complete: @escaping (Result<Void, Error>) -> Void) {
        self.destination = destination
        self.size = size
        self.progress = progress
        self.complete = complete
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
                    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        guard totalBytesWritten <= size, totalBytesExpectedToWrite <= size else {
            oversized = true
            downloadTask.cancel()
            return
        }
        let now = DispatchTime.now().uptimeNanoseconds
        guard totalBytesWritten == size || now - lastProgress >= 100_000_000 else { return }
        lastProgress = now
        progress(max(0, totalBytesWritten))
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        do {
            guard !oversized else { return }
            guard let response = downloadTask.response as? HTTPURLResponse, response.statusCode == 200 else {
                throw EasySmartInputError.engine("模型下載伺服器回應異常，請稍後重試。")
            }
            try FileManager.default.moveItem(at: location, to: destination)
            complete(.success(()))
        } catch { complete(.failure(error)) }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        if oversized {
            complete(.failure(EasySmartInputError.engine("模型下載超過預期大小，已取消。")))
        } else if let error { complete(.failure(error)) }
    }
}
