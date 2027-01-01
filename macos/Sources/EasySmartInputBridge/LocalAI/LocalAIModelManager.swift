import Foundation
import Combine
import CryptoKit

/// 各等級本機 Core ML 模型的儲存路徑、雲端發行資訊與雜湊驗證規範。
public enum LocalAIModelStorage {
    public struct RemoteRelease: Equatable, Sendable {
        public let source: URL
        public let archive: String
        public let downloadBytes: Int64
        public let revision: String
        public let requiredFiles: [String: Int]
        public let usesManifestVerification: Bool
    }

    public struct ManifestFileEntry: Codable, Equatable, Sendable {
        public let size: Int
        public let sha256: String
    }

    public struct PackagedModelManifest: Codable, Equatable, Sendable {
        public let format: String
        public let version: Int
        public let tier: String
        public let model: String
        public let compiledModel: String
        public let hasPunctuationHead: Bool
        public let files: [String: ManifestFileEntry]?

        private enum CodingKeys: String, CodingKey {
            case format, version, tier, model, files
            case compiledModel = "compiled_model"
            case hasPunctuationHead = "has_punctuation_head"
        }
    }

    public static let revision = "2f804ccdef76d8b35041632bc0796a389938a03072d649deadc56c9545a388e8"
    public static let source = URL(string: "https://huggingface.co/sk20220/easysmartinput-macbert-base-zh-tw/resolve/d1a8fefebe7368cec0c1c7ad38c99cf0edd5d59c/exports/")!
    public static let archive = "EasySmartInput-MacBERT-Base-TW-CoreML-v1.zip"
    public static let downloadBytes: Int64 = 91259833

    public static let advancedRevision = "cb06d716af5ebbbaf09c51d46e3667c316c716e6bb0771ce8827d314688a1c4a"
    public static let advancedSource = URL(string: "https://huggingface.co/sk20220/easysmartinput-macbert-large-zh-tw/resolve/8053a8a89e793caf3128253fa4171f25306d1ed9/exports/")!
    public static let advancedArchive = "EasySmartInput-MacBERT-Large-TW-CoreML-v1.zip"
    public static let advancedDownloadBytes: Int64 = 292447401

    public static var defaultModelsRoot: URL {
        EasySmartInputDataLocation.profileDirectory.appendingPathComponent("Models", isDirectory: true)
    }

    public static var directory: URL {
        directory(for: .standard)
    }

    public static func directory(for tier: AiModelTier, modelsRoot: URL = defaultModelsRoot) -> URL {
        switch tier {
        case .standard:
            return modelsRoot.appendingPathComponent("macbert-base-tw-coreml-v1", isDirectory: true)
        case .advanced:
            return modelsRoot.appendingPathComponent("macbert-large-tw-coreml-v1", isDirectory: true)
        }
    }

    private static let legacyStandardRequiredFiles: [String: Int] = [
        "CKIP.mlmodelc/weights/weight.bin": 204593616,
        "CKIP.mlmodelc/model.mil": 255030,
        "CKIP.mlmodelc/coremldata.bin": 425,
        "vocab.txt": 109540
    ]

    /// 取得指定等級的模型發行下載描述（標準版 102M 與進階版 325M 皆具固定大小與 SHA-256 校驗）。
    public static func remoteRelease(for tier: AiModelTier, standardSourceOverride: URL? = nil) -> RemoteRelease? {
        switch tier {
        case .standard:
            return RemoteRelease(
                source: standardSourceOverride ?? source,
                archive: archive,
                downloadBytes: downloadBytes,
                revision: revision,
                requiredFiles: [:],
                usesManifestVerification: true
            )
        case .advanced:
            let overrideURL = (standardSourceOverride != nil && standardSourceOverride != source)
                ? standardSourceOverride
                : nil
            return RemoteRelease(
                source: overrideURL ?? advancedSource,
                archive: advancedArchive,
                downloadBytes: advancedDownloadBytes,
                revision: advancedRevision,
                requiredFiles: [:],
                usesManifestVerification: true
            )
        }
    }

    public static func sha256Hex(of fileURL: URL) throws -> String {
        let handle = try FileHandle(forReadingFrom: fileURL)
        defer { try? handle.close() }
        var hash = SHA256()
        while let chunk = try handle.read(upToCount: 1024 * 1024), !chunk.isEmpty {
            hash.update(data: chunk)
        }
        return hash.finalize().map { String(format: "%02x", $0) }.joined()
    }

    public static func sha256Hex(of data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    /// 為已建置好的模型目錄產生附帶檔案大小與 SHA-256 校驗清單的 model-manifest.json。
    public static func buildManifestData(
        in directory: URL,
        tier: AiModelTier,
        model: String,
        compiledModel: String,
        hasPunctuationHead: Bool,
        relativeFiles: [String]
    ) throws -> Data {
        var entries: [String: ManifestFileEntry] = [:]
        for relative in relativeFiles {
            guard !relative.isEmpty, !relative.contains(".."), !relative.hasPrefix("/") else {
                throw EasySmartInputError.engine("模型清單路徑無效")
            }
            let fileURL = directory.appendingPathComponent(relative)
            let values = try fileURL.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
            guard values.isRegularFile == true, values.isSymbolicLink != true,
                  let size = values.fileSize else {
                throw EasySmartInputError.engine("模型檔案不存在或格式無效：\(relative)")
            }
            entries[relative] = ManifestFileEntry(size: size, sha256: try sha256Hex(of: fileURL))
        }
        let manifest = PackagedModelManifest(
            format: "EasySmartInputCoreMLModel",
            version: 1,
            tier: tier.rawValue,
            model: model,
            compiledModel: compiledModel,
            hasPunctuationHead: hasPunctuationHead,
            files: entries
        )
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        return try encoder.encode(manifest)
    }

    public static func isInstalled(at directory: URL = directory, expectedTier: AiModelTier? = nil) -> Bool {
        // 1. 檢查既有固定版本的標準版 102M 安裝
        if (expectedTier == nil || expectedTier == .standard),
           (try? String(contentsOf: directory.appendingPathComponent(".verified"), encoding: .utf8)) == revision {
            let matchesLegacy = legacyStandardRequiredFiles.allSatisfy { path, expectedSize in
                let url = directory.appendingPathComponent(path)
                guard let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]),
                      values.isRegularFile == true, values.isSymbolicLink != true,
                      let size = values.fileSize else { return false }
                return size == expectedSize
            }
            if matchesLegacy { return true }
        }

        // 2. 檢查附帶 model-manifest.json 的分級模型安裝
        let manifestURL = directory.appendingPathComponent("model-manifest.json")
        guard let manifestData = try? Data(contentsOf: manifestURL),
              let manifest = try? JSONDecoder().decode(PackagedModelManifest.self, from: manifestData),
              manifest.format == "EasySmartInputCoreMLModel",
              manifest.version == 1,
              expectedTier.map({ manifest.tier == $0.rawValue }) ?? ["standard", "advanced"].contains(manifest.tier),
              !manifest.compiledModel.contains("/"),
              !manifest.compiledModel.contains(".."),
              let files = manifest.files, !files.isEmpty,
              files["vocab.txt"] != nil,
              files.keys.contains(where: { $0.hasPrefix(manifest.compiledModel + "/") }),
              let verified = try? String(contentsOf: directory.appendingPathComponent(".verified"), encoding: .utf8),
              verified == "manifest:" + sha256Hex(of: manifestData) else {
            return false
        }
        return files.allSatisfy { path, entry in
            guard !path.contains(".."), !path.hasPrefix("/") else { return false }
            let url = directory.appendingPathComponent(path)
            guard let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]),
                  values.isRegularFile == true, values.isSymbolicLink != true,
                  let size = values.fileSize else { return false }
            return size == entry.size
        }
    }

    public static func isInstalled(tier: AiModelTier, modelsRoot: URL = defaultModelsRoot) -> Bool {
        isInstalled(at: directory(for: tier, modelsRoot: modelsRoot), expectedTier: tier)
    }

    /// 完整驗證解壓後的 manifest 模型包（逐檔比對 SHA-256）並寫入 .verified 標記。
    public static func verifyAndSealManifestPackage(in directory: URL, expectedTier: AiModelTier) throws {
        let manifestURL = directory.appendingPathComponent("model-manifest.json")
        guard let manifestData = try? Data(contentsOf: manifestURL),
              let manifest = try? JSONDecoder().decode(PackagedModelManifest.self, from: manifestData),
              manifest.format == "EasySmartInputCoreMLModel",
              manifest.version == 1 else {
            throw EasySmartInputError.engine("找不到有效的 model-manifest.json，請確認模型包格式。")
        }
        guard manifest.tier == expectedTier.rawValue else {
            throw EasySmartInputError.engine("模型包等級（\(manifest.tier)）與目前選取的等級（\(expectedTier.rawValue)）不符。")
        }
        guard !manifest.compiledModel.isEmpty,
              !manifest.compiledModel.contains("/"),
              !manifest.compiledModel.contains(".."),
              manifest.compiledModel.hasSuffix(".mlmodelc"),
              let files = manifest.files,
              files["vocab.txt"] != nil,
              files.keys.contains(where: { $0.hasPrefix(manifest.compiledModel + "/") }) else {
            throw EasySmartInputError.engine("模型包缺少必要的 Core ML 編譯檔或詞表。")
        }
        for (relative, entry) in files {
            guard !relative.isEmpty, !relative.contains(".."), !relative.hasPrefix("/"),
                  entry.sha256.count == 64 else {
                throw EasySmartInputError.engine("模型清單包含不安全的檔案項目。")
            }
            let fileURL = directory.appendingPathComponent(relative)
            let values = try fileURL.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
            guard values.isRegularFile == true, values.isSymbolicLink != true,
                  let size = values.fileSize, size == entry.size else {
                throw EasySmartInputError.engine("模型檔案大小驗證失敗：\(relative)")
            }
            let actualHash = try sha256Hex(of: fileURL)
            guard actualHash == entry.sha256.lowercased() else {
                throw EasySmartInputError.engine("模型檔案 SHA-256 校驗失敗：\(relative)")
            }
        }
        let seal = "manifest:" + sha256Hex(of: manifestData)
        try seal.write(to: directory.appendingPathComponent(".verified"), atomically: true, encoding: .utf8)
    }

    static func unpackRemoteRelease(_ release: RemoteRelease, tier: AiModelTier, in directory: URL) throws {
        let url = directory.appendingPathComponent(release.archive)
        let values = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true,
              let size = values.fileSize, Int64(size) == release.downloadBytes else {
            throw EasySmartInputError.engine("模型檔案大小不符，請重新下載。")
        }
        let digest = try sha256Hex(of: url)
        guard digest == release.revision else {
            throw EasySmartInputError.engine("模型檔案 SHA-256 驗證失敗，請重新下載。")
        }
        try runDittoExtract(archive: url, destination: directory)
        try FileManager.default.removeItem(at: url)
        if release.usesManifestVerification {
            try verifyAndSealManifestPackage(in: directory, expectedTier: tier)
        }
    }

    static func runDittoExtract(archive: URL, destination: URL) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/ditto")
        process.arguments = ["-x", "-k", archive.path, destination.path]
        try process.run()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            throw EasySmartInputError.engine("無法解壓縮 Core ML 模型，請檢查磁碟空間。")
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

    public static let shared = LocalAIModelManager(modelsRootDirectory: LocalAIModelStorage.defaultModelsRoot)
    @Published public private(set) var activeTier: AiModelTier = .standard
    @Published public private(set) var tierStatuses: [AiModelTier: Status]
    public var status: Status { tierStatuses[activeTier] ?? .notInstalled }
    public var directory: URL { directory(for: activeTier) }

    private let singleDirectoryOverride: URL?
    private let modelsRootDirectory: URL
    private let source: URL
    private var sessions: [AiModelTier: URLSession] = [:]
    private var activeIDs: [AiModelTier: UUID] = [:]

    /// 向下相容單一目錄建構子（供既有下載測試指定暫存目錄使用）。
    public init(directory: URL = LocalAIModelStorage.directory, source: URL = LocalAIModelStorage.source) {
        if directory == LocalAIModelStorage.directory {
            self.singleDirectoryOverride = nil
            self.modelsRootDirectory = LocalAIModelStorage.defaultModelsRoot
        } else {
            self.singleDirectoryOverride = directory
            self.modelsRootDirectory = directory.deletingLastPathComponent()
        }
        self.source = source
        var initial: [AiModelTier: Status] = [:]
        for tier in AiModelTier.allCases {
            let dir = (directory == LocalAIModelStorage.directory)
                ? LocalAIModelStorage.directory(for: tier)
                : (tier == .standard ? directory : directory.deletingLastPathComponent().appendingPathComponent(tier.rawValue))
            initial[tier] = LocalAIModelStorage.isInstalled(at: dir, expectedTier: singleDirectoryOverride == nil ? tier : nil)
                ? .installed : .notInstalled
        }
        self.tierStatuses = initial
    }

    /// 多等級模型根目錄建構子，分別管理標準版 102M 與進階版 325M。
    public init(modelsRootDirectory: URL, source: URL = LocalAIModelStorage.source) {
        self.singleDirectoryOverride = nil
        self.modelsRootDirectory = modelsRootDirectory
        self.source = source
        var initial: [AiModelTier: Status] = [:]
        for tier in AiModelTier.allCases {
            let dir = LocalAIModelStorage.directory(for: tier, modelsRoot: modelsRootDirectory)
            initial[tier] = LocalAIModelStorage.isInstalled(at: dir, expectedTier: tier) ? .installed : .notInstalled
        }
        self.tierStatuses = initial
    }

    private var managesSharedWorker: Bool {
        singleDirectoryOverride == nil && modelsRootDirectory == LocalAIModelStorage.defaultModelsRoot
    }

    public func directory(for tier: AiModelTier) -> URL {
        if let singleDirectoryOverride, tier == .standard {
            return singleDirectoryOverride
        }
        return LocalAIModelStorage.directory(for: tier, modelsRoot: modelsRootDirectory)
    }

    public func status(for tier: AiModelTier) -> Status {
        tierStatuses[tier] ?? .notInstalled
    }

    public func canDownloadRemotely(_ tier: AiModelTier? = nil) -> Bool {
        let target = tier ?? activeTier
        return LocalAIModelStorage.remoteRelease(for: target, standardSourceOverride: source) != nil
    }

    public func selectTier(_ tier: AiModelTier, enabled: Bool, autoDownload: Bool = true) {
        activeTier = tier
        refreshStatus(for: tier)
        if managesSharedWorker {
            LocalAIWorker.shared.selectTier(tier)
        }
        if !enabled {
            if managesSharedWorker { LocalAIWorker.shared.stop() }
            return
        }
        switch status(for: tier) {
        case .installed:
            if managesSharedWorker { LocalAIWorker.shared.warm() }
        case .notInstalled:
            if autoDownload, canDownloadRemotely(tier) { download(for: tier) }
        default:
            break
        }
    }

    public func setEnabled(_ enabled: Bool) {
        if enabled {
            if status == .installed {
                if managesSharedWorker { LocalAIWorker.shared.warm() }
            } else if canDownloadRemotely(activeTier) {
                download(for: activeTier)
            }
        } else {
            cancel(for: activeTier)
            if managesSharedWorker { LocalAIWorker.shared.stop() }
        }
    }

    public func download(for tier: AiModelTier? = nil) {
        let target = tier ?? activeTier
        guard activeIDs[target] == nil else { return }
        let targetDir = directory(for: target)
        let expected: AiModelTier? = singleDirectoryOverride == nil ? target : nil
        if LocalAIModelStorage.isInstalled(at: targetDir, expectedTier: expected) {
            tierStatuses[target] = .installed
            if managesSharedWorker, target == activeTier { LocalAIWorker.shared.warm() }
            return
        }
        guard let release = LocalAIModelStorage.remoteRelease(for: target, standardSourceOverride: source) else {
            tierStatuses[target] = .failed("此等級模型尚未發布雲端下載，請使用 build-ai.sh 建置或從本機匯入模型包。")
            return
        }
        let id = UUID()
        let staging = targetDir.deletingLastPathComponent().appendingPathComponent(".model-download-" + id.uuidString)
        do { try FileManager.default.createDirectory(at: staging, withIntermediateDirectories: true) }
        catch { tierStatuses[target] = .failed(error.localizedDescription); return }
        activeIDs[target] = id
        tierStatuses[target] = .downloading(0)
        let destination = staging.appendingPathComponent(release.archive)
        let transfer = ModelDownloadTransfer(destination: destination, size: release.downloadBytes, progress: { [weak self] bytes in
            Task { @MainActor in
                guard let self, self.activeIDs[target] == id, case .downloading = self.status(for: target) else { return }
                self.tierStatuses[target] = .downloading(Double(bytes) / Double(release.downloadBytes))
            }
        }, complete: { [weak self] result in
            Task { @MainActor in
                guard let self, self.activeIDs[target] == id else {
                    try? FileManager.default.removeItem(at: staging)
                    return
                }
                self.sessions[target]?.finishTasksAndInvalidate()
                self.sessions[target] = nil
                switch result {
                case .failure(let error): self.fail(error, tier: target, staging: staging)
                case .success:
                    self.tierStatuses[target] = .verifying
                    let verified = await Task.detached(priority: .utility) {
                        Result { try LocalAIModelStorage.unpackRemoteRelease(release, tier: target, in: staging) }
                    }.value
                    guard self.activeIDs[target] == id else { try? FileManager.default.removeItem(at: staging); return }
                    switch verified {
                    case .failure(let error): self.fail(error, tier: target, staging: staging)
                    case .success: self.installVerifiedRemote(release: release, tier: target, staging: staging, id: id)
                    }
                }
            }
        })
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 60
        configuration.timeoutIntervalForResource = 1800
        let session = URLSession(configuration: configuration, delegate: transfer, delegateQueue: nil)
        sessions[target] = session
        session.downloadTask(with: release.source.appendingPathComponent(release.archive)).resume()
    }

    /// 從本機匯入 .zip 模型包（支援標準版 102M 與進階版 325M），逐檔驗證 SHA-256 後原子安裝。
    public func importArchive(from archiveURL: URL, for tier: AiModelTier? = nil, autoWarm: Bool = false) async throws {
        let target = tier ?? activeTier
        guard activeIDs[target] == nil else {
            throw EasySmartInputError.engine("該等級模型正在處理中，請稍候。")
        }
        guard archiveURL.isFileURL else {
            throw EasySmartInputError.engine("請選擇本機的模型壓縮檔。")
        }
        let values = try archiveURL.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true,
              let fileSize = values.fileSize, (1...(1024 * 1024 * 1024)).contains(fileSize) else {
            throw EasySmartInputError.engine("模型壓縮檔無效或超過 1 GiB 上限。")
        }
        let targetDir = directory(for: target)
        let id = UUID()
        let staging = targetDir.deletingLastPathComponent().appendingPathComponent(".model-import-" + id.uuidString)
        try FileManager.default.createDirectory(at: staging, withIntermediateDirectories: true)
        activeIDs[target] = id
        tierStatuses[target] = .verifying
        defer {
            try? FileManager.default.removeItem(at: staging)
            if activeIDs[target] == id { activeIDs[target] = nil }
        }
        do {
            let unpackedRoot = try await Task.detached(priority: .utility) { () throws -> URL in
                try LocalAIModelStorage.runDittoExtract(archive: archiveURL, destination: staging)
                let fm = FileManager.default
                if fm.fileExists(atPath: staging.appendingPathComponent("model-manifest.json").path) {
                    try LocalAIModelStorage.verifyAndSealManifestPackage(in: staging, expectedTier: target)
                    return staging
                }
                let children = try fm.contentsOfDirectory(at: staging, includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey])
                    .filter { !$0.lastPathComponent.hasPrefix(".") && $0.lastPathComponent != "__MACOSX" }
                if children.count == 1,
                   let childValues = try? children[0].resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]),
                   childValues.isDirectory == true, childValues.isSymbolicLink != true,
                   fm.fileExists(atPath: children[0].appendingPathComponent("model-manifest.json").path) {
                    try LocalAIModelStorage.verifyAndSealManifestPackage(in: children[0], expectedTier: target)
                    return children[0]
                }
                throw EasySmartInputError.engine("模型壓縮檔內找不到 model-manifest.json。")
            }.value
            guard activeIDs[target] == id else { return }
            try FileManager.default.createDirectory(at: targetDir.deletingLastPathComponent(), withIntermediateDirectories: true)
            if FileManager.default.fileExists(atPath: targetDir.path) {
                if managesSharedWorker, target == activeTier { LocalAIWorker.shared.stop() }
                try FileManager.default.removeItem(at: targetDir)
            }
            try FileManager.default.moveItem(at: unpackedRoot, to: targetDir)
            guard LocalAIModelStorage.isInstalled(at: targetDir, expectedTier: target) else {
                throw EasySmartInputError.engine("匯入後的模型驗證失敗。")
            }
            activeIDs[target] = nil
            tierStatuses[target] = .installed
            if autoWarm, managesSharedWorker, target == activeTier {
                LocalAIWorker.shared.warm()
            }
        } catch {
            activeIDs[target] = nil
            tierStatuses[target] = .failed(error.localizedDescription)
            throw error
        }
    }

    private func fail(_ error: Error, tier: AiModelTier, staging: URL) {
        activeIDs[tier] = nil
        tierStatuses[tier] = .failed(error.localizedDescription)
        try? FileManager.default.removeItem(at: staging)
    }

    private func installVerifiedRemote(release: LocalAIModelStorage.RemoteRelease, tier: AiModelTier, staging: URL, id: UUID) {
        guard activeIDs[tier] == id else { try? FileManager.default.removeItem(at: staging); return }
        defer { try? FileManager.default.removeItem(at: staging) }
        let targetDir = directory(for: tier)
        let expected: AiModelTier? = singleDirectoryOverride == nil ? tier : nil
        do {
            if !release.usesManifestVerification {
                try release.revision.write(to: staging.appendingPathComponent(".verified"), atomically: true, encoding: .utf8)
            }
            guard LocalAIModelStorage.isInstalled(at: staging, expectedTier: expected) else {
                throw EasySmartInputError.engine("模型內容不完整")
            }
            if !LocalAIModelStorage.isInstalled(at: targetDir, expectedTier: expected) {
                if FileManager.default.fileExists(atPath: targetDir.path) { try FileManager.default.removeItem(at: targetDir) }
                do { try FileManager.default.moveItem(at: staging, to: targetDir) }
                catch {
                    guard LocalAIModelStorage.isInstalled(at: targetDir, expectedTier: expected) else { throw error }
                }
            }
            guard LocalAIModelStorage.isInstalled(at: targetDir, expectedTier: expected) else {
                throw EasySmartInputError.engine("模型安裝驗證失敗")
            }
            activeIDs[tier] = nil
            tierStatuses[tier] = .installed
            if managesSharedWorker, tier == activeTier { LocalAIWorker.shared.warm() }
        } catch { fail(error, tier: tier, staging: staging) }
    }

    public func cancel(for tier: AiModelTier? = nil) {
        let target = tier ?? activeTier
        activeIDs[target] = nil
        sessions[target]?.invalidateAndCancel()
        sessions[target] = nil
        let expected: AiModelTier? = singleDirectoryOverride == nil ? target : nil
        tierStatuses[target] = LocalAIModelStorage.isInstalled(at: directory(for: target), expectedTier: expected)
            ? .installed : .notInstalled
    }

    public func removeModel(for tier: AiModelTier? = nil) {
        let target = tier ?? activeTier
        cancel(for: target)
        if managesSharedWorker, target == activeTier { LocalAIWorker.shared.stop() }
        let targetDir = directory(for: target)
        do {
            if FileManager.default.fileExists(atPath: targetDir.path) { try FileManager.default.removeItem(at: targetDir) }
            tierStatuses[target] = .notInstalled
        } catch { tierStatuses[target] = .failed(error.localizedDescription) }
    }

    public func refreshStatus(for tier: AiModelTier? = nil) {
        let tiers = tier.map { [$0] } ?? AiModelTier.allCases
        for item in tiers {
            guard activeIDs[item] == nil else { continue }
            let expected: AiModelTier? = singleDirectoryOverride == nil ? item : nil
            if LocalAIModelStorage.isInstalled(at: directory(for: item), expectedTier: expected) {
                tierStatuses[item] = .installed
            } else if tierStatuses[item] == .installed {
                tierStatuses[item] = .notInstalled
            }
        }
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
            guard let response = downloadTask.response as? HTTPURLResponse else {
                throw EasySmartInputError.engine("模型下載伺服器回應異常，請稍後重試。")
            }
            if response.statusCode == 404 {
                throw EasySmartInputError.engine("找不到此模型的雲端發行檔（HTTP 404），請確認遠端模型資產（\(destination.lastPathComponent)）已發布後重試。")
            }
            guard response.statusCode == 200 else {
                throw EasySmartInputError.engine("模型下載伺服器回應異常（HTTP \(response.statusCode)），請稍後重試。")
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
