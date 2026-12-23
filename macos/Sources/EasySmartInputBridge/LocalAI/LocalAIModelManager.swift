import Foundation
import Combine
import CryptoKit

/// Original CKIP BertForMaskedLM checkpoint, pinned to its published revision.
public enum LocalAIModelStorage {
    public struct ModelFile: Sendable {
        public let path: String
        public let size: Int64
        public let sha256: String
    }
    public static let revision = "efe27bb4a9373384e0120ffe1cf327714ceb61bf"
    public static let source = URL(string: "https://huggingface.co/ckiplab/bert-base-chinese/resolve/" + revision + "/")!
    public static let files = [
        ModelFile(path: "pytorch_model.bin", size: 409251346, sha256: "c8f9ef93f8cdd38195915be80c329ed246f8e6243ca82a54fb345ecb4edd459c"),
        ModelFile(path: "config.json", size: 701, sha256: "5783a7e0903be754f62ee42cec1267a68368bf9d92ff0bbf67b100a51c3fe3aa"),
        ModelFile(path: "vocab.txt", size: 109540, sha256: "45bbac6b341c319adc98a532532882e91a9cefc0329aa57bac9ae761c27b291c"),
        ModelFile(path: "tokenizer_config.json", size: 174, sha256: "faabe4906590b95441ec7f343bea36b18a77b4797f3656d3e056567e1001e62e"),
        ModelFile(path: "special_tokens_map.json", size: 112, sha256: "303df45a03609e4ead04bc3dc1536d0ab19b5358db685b6f3da123d05ec200e3")
    ]
    public static let downloadBytes = files.reduce(Int64(0)) { $0 + $1.size }

    public static var directory: URL {
        EasySmartInputDataLocation.profileDirectory
            .appendingPathComponent("Models/ckip-bert-base-chinese-mlm", isDirectory: true)
    }

    public static func isInstalled(at directory: URL = directory) -> Bool {
        guard (try? String(contentsOf: directory.appendingPathComponent(".verified"), encoding: .utf8)) == revision else { return false }
        return files.allSatisfy { file in
            let url = directory.appendingPathComponent(file.path)
            guard let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
                  values.isRegularFile == true, let size = values.fileSize else { return false }
            return Int64(size) == file.size
        }
    }

    public static func verify(_ file: ModelFile, in directory: URL) throws {
        let url = directory.appendingPathComponent(file.path)
        let values = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true,
              let size = values.fileSize, Int64(size) == file.size else {
            throw EasySmartInputError.engine("模型檔案大小不符，請重新下載。")
        }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        var hash = SHA256()
        while let data = try handle.read(upToCount: 1024 * 1024), !data.isEmpty { hash.update(data: data) }
        let digest = hash.finalize().map { String(format: "%02x", $0) }.joined()
        guard digest == file.sha256 else {
            throw EasySmartInputError.engine("模型檔案 SHA-256 驗證失敗，請重新下載。")
        }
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

    private func removeLegacyModelIfVerified() {
        guard directory == LocalAIModelStorage.directory, LocalAIModelStorage.isInstalled(at: directory) else { return }
        let retired = [
            ("laya-multilingual-fp16-v1", "d271d5625fc09acfb6e28398584275fdbec9134f"),
            ("laya-multilingual-int8-v1", "a724d4afc4d0a51e128b01b78cf64a5d285817c71c45918c2c4780658722d943")
        ]
        for (name, digest) in retired {
            let legacy = directory.deletingLastPathComponent().appendingPathComponent(name)
            if (try? String(contentsOf: legacy.appendingPathComponent(".verified"), encoding: .utf8)) == digest {
                try? FileManager.default.removeItem(at: legacy)
            }
        }
    }

    public func download() {
        guard activeID == nil else { return }
        if LocalAIModelStorage.isInstalled(at: directory) {
            status = .installed
            removeLegacyModelIfVerified()
            if directory == LocalAIModelStorage.directory { LocalAIWorker.shared.warm() }
            return
        }
        let id = UUID()
        let staging = directory.deletingLastPathComponent().appendingPathComponent(".model-download-" + id.uuidString)
        do { try FileManager.default.createDirectory(at: staging, withIntermediateDirectories: true) }
        catch { status = .failed(error.localizedDescription); return }
        activeID = id
        status = .downloading(0)
        downloadFile(index: 0, completed: 0, staging: staging, id: id)
    }

    private func downloadFile(index: Int, completed: Int64, staging: URL, id: UUID) {
        guard activeID == id else { try? FileManager.default.removeItem(at: staging); return }
        if index == LocalAIModelStorage.files.count {
            installVerified(staging: staging, id: id)
            return
        }
        let file = LocalAIModelStorage.files[index]
        let destination = staging.appendingPathComponent(file.path)
        do { try FileManager.default.createDirectory(at: destination.deletingLastPathComponent(), withIntermediateDirectories: true) }
        catch { fail(error, staging: staging); return }
        status = .downloading(Double(completed) / Double(LocalAIModelStorage.downloadBytes))
        let transfer = ModelDownloadTransfer(destination: destination, size: file.size, progress: { [weak self] bytes in
            Task { @MainActor in
                guard let self, self.activeID == id, case .downloading = self.status else { return }
                self.status = .downloading(Double(completed + bytes) / Double(LocalAIModelStorage.downloadBytes))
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
                    if index + 1 == LocalAIModelStorage.files.count { self.status = .verifying }
                    let verified = await Task.detached(priority: .utility) {
                        Result { try LocalAIModelStorage.verify(file, in: staging) }
                    }.value
                    guard self.activeID == id else { try? FileManager.default.removeItem(at: staging); return }
                    switch verified {
                    case .failure(let error): self.fail(error, staging: staging)
                    case .success: self.downloadFile(index: index + 1, completed: completed + file.size, staging: staging, id: id)
                    }
                }
            }
        })
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 60
        configuration.timeoutIntervalForResource = 1800
        let session = URLSession(configuration: configuration, delegate: transfer, delegateQueue: nil)
        self.session = session
        session.downloadTask(with: source.appendingPathComponent(file.path)).resume()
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
            removeLegacyModelIfVerified()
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
        progress(min(size, max(0, totalBytesWritten)))
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        do {
            guard let response = downloadTask.response as? HTTPURLResponse, response.statusCode == 200 else {
                throw EasySmartInputError.engine("模型下載伺服器回應異常，請稍後重試。")
            }
            try FileManager.default.moveItem(at: location, to: destination)
            complete(.success(()))
        } catch { complete(.failure(error)) }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        if let error { complete(.failure(error)) }
    }
}
