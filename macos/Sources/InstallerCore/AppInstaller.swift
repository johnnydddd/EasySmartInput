import Foundation
import Darwin

public struct PayloadMetadata: Sendable {
    public let version: String
    public let build: String

    public static func read(from app: URL) throws -> PayloadMetadata {
        do {
            let data = try Data(contentsOf: app.appendingPathComponent("Contents/Info.plist"))
            guard let info = try PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any],
                  info["CFBundleIdentifier"] as? String == InputMethodIdentity.bundleIdentifier,
                  info["InputMethodConnectionName"] as? String == InputMethodIdentity.connectionName,
                  info["InputMethodServerControllerClass"] as? String == "EasySmartInputController",
                  let modes = info["ComponentInputModeDict"] as? [String: Any],
                  let list = modes["tsInputModeListKey"] as? [String: Any],
                  let mode = list[InputMethodIdentity.modeIdentifier] as? [String: Any],
                  mode["TISInputSourceID"] as? String == InputMethodIdentity.modeIdentifier,
                  let visible = modes["tsVisibleInputModeOrderedArrayKey"] as? [String],
                  visible.contains(InputMethodIdentity.modeIdentifier),
                  info["CFBundleExecutable"] as? String == "EasySmartInputIME",
                  let version = info["CFBundleShortVersionString"] as? String, !version.isEmpty,
                  let build = info["CFBundleVersion"] as? String, !build.isEmpty,
                  FileManager.default.isExecutableFile(atPath: app.appendingPathComponent("Contents/MacOS/EasySmartInputIME").path)
            else { throw InstallError.invalidPayload("找不到完整的 EasySmartInput 輸入法 App，請重新下載安裝包。") }
            return PayloadMetadata(version: version, build: build)
        } catch let error as InstallError { throw error }
        catch { throw InstallError.invalidPayload("無法讀取安裝檔，請重新下載安裝包。\n\(error.localizedDescription)") }
    }
}

public struct InstallationResult: Sendable {
    public let destination: URL
    public let cleanupWarning: String?
    public let version: String
}

public enum InstallError: LocalizedError {
    case invalidPayload(String)
    case invalidDestination(String)
    case alreadyInstalling
    case operationFailed(String)
    case recoveryFailed(String, URL)

    public var errorDescription: String? {
        switch self {
        case .invalidPayload(let message), .invalidDestination(let message), .operationFailed(let message): return message
        case .alreadyInstalling: return "另一個 EasySmartInput 安裝程式正在執行，請稍後再試。"
        case .recoveryFailed(let message, let recovery):
            return "安裝未完成，且無法自動還原。請保留此位置的檔案並手動檢查：\n\(recovery.path)\n\(message)"
        }
    }
}

public struct AppInstaller {
    private let verify: (URL) throws -> Void
    private let copy: (URL, URL) throws -> Void

    public init(verify: @escaping (URL) throws -> Void = AppInstaller.verifySignature,
                copy: @escaping (URL, URL) throws -> Void = AppInstaller.copyApplication) {
        self.verify = verify
        self.copy = copy
    }

    public func install(source: URL, destinationDirectory: URL) throws -> InstallationResult {
        let source = source.standardizedFileURL
        let directory = destinationDirectory.standardizedFileURL
        let destination = directory.appendingPathComponent("EasySmartInput.app")
        let metadata = try PayloadMetadata.read(from: source)
        do { try verify(source) }
        catch { throw InstallError.invalidPayload("安裝檔驗證失敗，請重新下載安裝包。\n\(error.localizedDescription)") }

        let canonicalSource = source.resolvingSymlinksInPath().path
        let canonicalDestination = destination.resolvingSymlinksInPath().path
        guard canonicalSource != canonicalDestination,
              !canonicalDestination.hasPrefix(canonicalSource + "/"),
              !canonicalSource.hasPrefix(canonicalDestination + "/") else {
            throw InstallError.invalidDestination("安裝來源與目的地重疊，請從原始安裝包重新執行。")
        }
        let fm = FileManager.default
        if let attributes = try? fm.attributesOfItem(atPath: destination.path),
           attributes[.type] as? FileAttributeType != .typeDirectory {
            throw InstallError.invalidDestination("安裝位置已有同名檔案或連結，請先在 Finder 檢查：\n\(destination.path)")
        }
        do { try fm.createDirectory(at: directory, withIntermediateDirectories: true) }
        catch { throw InstallError.operationFailed("無法建立輸入法資料夾，請檢查此帳號的寫入權限。\n\(error.localizedDescription)") }

        let lockURL = directory.appendingPathComponent(".EasySmartInput-install.lock")
        let lock = Darwin.open(lockURL.path, O_WRONLY | O_CREAT | O_NOFOLLOW, mode_t(0o600))
        guard lock >= 0 else { throw InstallError.operationFailed("無法取得安裝資料夾的寫入鎖定，請檢查資料夾權限。") }
        defer { Darwin.close(lock) }
        guard flock(lock, LOCK_EX | LOCK_NB) == 0 else {
            if errno == EWOULDBLOCK { throw InstallError.alreadyInstalling }
            throw InstallError.operationFailed("無法鎖定安裝資料夾，請稍後再試。")
        }

        let stage = directory.appendingPathComponent(".EasySmartInput-install-\(UUID().uuidString).app")
        defer { if fm.fileExists(atPath: stage.path) { try? fm.removeItem(at: stage) } }
        // Keep the previous app only until the replacement is verified.
        // A failed upgrade can still be rolled back within this transaction.
        var rollback: URL?
        var replaced = false
        do {
            try copy(source, stage)
            try verify(stage)
            if fm.fileExists(atPath: destination.path) {
                let saved = directory.appendingPathComponent(".EasySmartInput-install-\(UUID().uuidString).rollback")
                try fm.moveItem(at: destination, to: saved)
                rollback = saved
            }
            try fm.moveItem(at: stage, to: destination)
            replaced = true
            try verify(destination)
        } catch {
            let failure = error.localizedDescription
            do {
                if replaced { try fm.removeItem(at: destination) }
                if let rollback { try fm.moveItem(at: rollback, to: destination) }
            } catch {
                throw InstallError.recoveryFailed("\(failure)\n\(error.localizedDescription)", rollback ?? destination)
            }
            throw InstallError.operationFailed("安裝未完成；原有輸入法已保留或還原。\n\(failure)")
        }

        var cleanupWarning: String?
        if let rollback {
            do { try fm.removeItem(at: rollback) }
            catch {
                cleanupWarning = "新版已安裝，但無法清除舊版暫存檔。請檢查：\n\(rollback.path)\n\(error.localizedDescription)"
            }
        }
        return InstallationResult(destination: destination, cleanupWarning: cleanupWarning, version: metadata.version)
    }

    public static func verifySignature(_ app: URL) throws {
        try runTool("/usr/bin/codesign", ["--verify", "--deep", "--strict", app.path])
    }

    public static func copyApplication(from source: URL, to destination: URL) throws {
        try runTool("/usr/bin/ditto", [source.path, destination.path])
    }

    private static func runTool(_ executable: String, _ arguments: [String]) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executable)
        process.arguments = arguments
        let output = Pipe()
        process.standardOutput = output
        process.standardError = output
        try process.run()
        let data = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            let message = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            throw NSError(domain: "EasySmartInputInstaller", code: Int(process.terminationStatus),
                          userInfo: [NSLocalizedDescriptionKey: message.isEmpty ? "系統工具執行失敗。" : message])
        }
    }
}
