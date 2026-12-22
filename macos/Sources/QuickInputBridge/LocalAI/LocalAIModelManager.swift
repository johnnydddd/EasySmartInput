import Foundation
import Combine
import CryptoKit

/// The model comes from a versioned, independently published EdgeJev INT8
/// artifact. The archive and all three extracted files are pinned.
public enum LocalAIModelStorage {
    public static let source = URL(string: "https://github.com/cyqlelabs/factor/releases/download/model-laya-multilingual-int8-v1/laya-multilingual-int8.tar.gz")!
    public static let downloadBytes: Int64 = 252_036_076
    public static let archiveSHA256 = "a724d4afc4d0a51e128b01b78cf64a5d285817c71c45918c2c4780658722d943"
    private static let fileHashes = [
        "model.onnx": "55dd0098c5ae32a3cd4403c9bce4cd6de3afd40fc53d3f2ffadaed2eede7df1f",
        "edgejev.json": "11d1abb6d09bdaa34301ce14d14ccbe71d385c1a190e0459e07aa062f1d21ba4",
        "tokenizer.json": "609d8f4c067cd3950f88594c5a802616cea245823836ef5848ee4fc40aab5b6f"
    ]
    public static var directory: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("QuickInput/Models/laya-multilingual-int8-v1", isDirectory: true)
    }

    public static func isInstalled(at directory: URL = directory) -> Bool {
        let marker = directory.appendingPathComponent(".verified")
        guard (try? String(contentsOf: marker, encoding: .utf8)) == archiveSHA256 else { return false }
        return fileHashes.keys.allSatisfy {
            let file = directory.appendingPathComponent($0)
            guard let values = try? file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]) else { return false }
            return values.isRegularFile == true && (values.fileSize ?? 0) > 0
        }
    }

    private static func sha256(_ file: URL) throws -> String {
        let handle = try FileHandle(forReadingFrom: file)
        defer { try? handle.close() }
        var hash = SHA256()
        while let data = try handle.read(upToCount: 1024 * 1024), !data.isEmpty {
            hash.update(data: data)
        }
        return hash.finalize().map { String(format: "%02x", $0) }.joined()
    }

    /// Called off the main actor. An unverified archive never reaches tar.
    public static func unpackVerifiedArchive(_ archive: URL, into output: URL) throws {
        guard try sha256(archive) == archiveSHA256 else {
            throw QuickInputError.engine("模型下載檔的 SHA-256 驗證失敗，請重新下載。")
        }
        try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/tar")
        process.arguments = ["-xzf", archive.path, "-C", output.path]
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        try process.run()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else { throw QuickInputError.engine("模型解壓縮失敗。") }
        for (name, expected) in fileHashes {
            let file = output.appendingPathComponent(name)
            let values = try file.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
            guard values.isRegularFile == true, values.isSymbolicLink != true, try sha256(file) == expected else {
                throw QuickInputError.engine("模型檔案驗證失敗，請重新下載。")
            }
        }
        try archiveSHA256.write(to: output.appendingPathComponent(".verified"), atomically: true, encoding: .utf8)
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
        if enabled {
            if LocalAIModelStorage.isInstalled(at: directory) {
                status = .installed
                if directory == LocalAIModelStorage.directory { LocalAIWorker.shared.warm() }
            } else {
                download()
            }
        } else {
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
        do {
            try FileManager.default.createDirectory(at: staging, withIntermediateDirectories: true)
        } catch {
            status = .failed(error.localizedDescription)
            return
        }
        activeID = id
        status = .downloading(0)
        let archive = staging.appendingPathComponent("model.tar.gz")
        let transfer = ModelDownloadTransfer(archive: archive, progress: { [weak self] fraction in
            Task { @MainActor in
                guard let self, self.activeID == id else { return }
                if case .downloading = self.status { self.status = .downloading(fraction) }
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
                case .failure(let error):
                    self.activeID = nil
                    self.status = .failed(error.localizedDescription)
                    try? FileManager.default.removeItem(at: staging)
                case .success:
                    self.verify(staging: staging, archive: archive, id: id)
                }
            }
        })
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 60
        configuration.timeoutIntervalForResource = 1800
        let session = URLSession(configuration: configuration, delegate: transfer, delegateQueue: nil)
        self.session = session
        session.downloadTask(with: source).resume()
    }

    private func verify(staging: URL, archive: URL, id: UUID) {
        status = .verifying
        let output = staging.appendingPathComponent("model")
        Task { [weak self] in
            let result = await Task.detached(priority: .utility) {
                Result { try LocalAIModelStorage.unpackVerifiedArchive(archive, into: output) }
            }.value
            defer { try? FileManager.default.removeItem(at: staging) }
            guard let self, self.activeID == id else { return }
            self.activeID = nil
            do {
                try result.get()
                // Multiple app processes can use the same profile; keep an
                // already verified model installed by another process.
                if !LocalAIModelStorage.isInstalled(at: self.directory) {
                    if FileManager.default.fileExists(atPath: self.directory.path) {
                        try FileManager.default.removeItem(at: self.directory)
                    }
                    do { try FileManager.default.moveItem(at: output, to: self.directory) }
                    catch {
                        guard LocalAIModelStorage.isInstalled(at: self.directory) else { throw error }
                    }
                }
                self.status = .installed
                if self.directory == LocalAIModelStorage.directory { LocalAIWorker.shared.warm() }
            } catch {
                self.status = .failed(error.localizedDescription)
            }
        }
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
        } catch {
            status = .failed(error.localizedDescription)
        }
    }

    public func refreshStatus() {
        guard activeID == nil else { return }
        if LocalAIModelStorage.isInstalled(at: directory) { status = .installed }
        else if status == .installed { status = .notInstalled }
    }
}

private final class ModelDownloadTransfer: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    private let archive: URL
    private let progress: (Double) -> Void
    private let complete: (Result<Void, Error>) -> Void

    init(archive: URL, progress: @escaping (Double) -> Void, complete: @escaping (Result<Void, Error>) -> Void) {
        self.archive = archive
        self.progress = progress
        self.complete = complete
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
                    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        let expected = totalBytesExpectedToWrite > 0 ? totalBytesExpectedToWrite : LocalAIModelStorage.downloadBytes
        progress(min(1, max(0, Double(totalBytesWritten) / Double(expected))))
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        do {
            guard let response = downloadTask.response as? HTTPURLResponse, response.statusCode == 200 else {
                throw QuickInputError.engine("模型下載伺服器回應異常，請稍後重試。")
            }
            try FileManager.default.moveItem(at: location, to: archive)
            complete(.success(()))
        } catch { complete(.failure(error)) }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        if let error { complete(.failure(error)) }
    }
}
