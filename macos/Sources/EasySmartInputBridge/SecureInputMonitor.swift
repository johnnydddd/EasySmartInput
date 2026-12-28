import AppKit
import Carbon
import IOKit

public struct SecureInputStatus: Equatable, Sendable {
    public let enabled: Bool
    public let ownerPID: pid_t?
    public let ownerName: String?
    public let ownerBundleID: String?
    public let isStuckByOtherApp: Bool

    public init(enabled: Bool, ownerPID: pid_t? = nil, ownerName: String? = nil,
                ownerBundleID: String? = nil, frontmostPID: pid_t? = nil) {
        self.enabled = enabled
        self.ownerPID = ownerPID
        self.ownerName = ownerName
        self.ownerBundleID = ownerBundleID
        if enabled, let ownerPID, ownerPID > 0,
           let frontmostPID, frontmostPID > 0, ownerPID != frontmostPID {
            isStuckByOtherApp = !Self.authenticationAgents.contains(ownerBundleID?.lowercased() ?? "")
        } else {
            isStuckByOtherApp = false
        }
    }

    private static let authenticationAgents: Set<String> = [
        "com.apple.securityagent", "com.apple.loginwindow",
        "com.apple.coreservices.uiagent", "com.apple.localauthentication.uiagent",
    ]

    var ownerDescription: String? {
        if let ownerName, !ownerName.isEmpty { return "「\(ownerName)」" }
        return ownerPID.map { "背景程式 (PID \($0))" }
    }
}

public protocol SecureInputInspecting: Sendable {
    func currentStatus(frontmostPID: pid_t?) -> SecureInputStatus
}

public struct SystemSecureInputInspector: SecureInputInspecting {
    public init() {}

    public func currentStatus(frontmostPID: pid_t?) -> SecureInputStatus {
        guard IsSecureEventInputEnabled() else { return SecureInputStatus(enabled: false) }
        let ownerPID = Self.ownerPID()
        let owner = ownerPID.flatMap { NSRunningApplication(processIdentifier: $0) }
        return SecureInputStatus(enabled: true, ownerPID: ownerPID, ownerName: owner?.localizedName,
                                 ownerBundleID: owner?.bundleIdentifier, frontmostPID: frontmostPID)
    }

    private static func ownerPID() -> pid_t? {
        let root = IORegistryGetRootEntry(kIOMainPortDefault)
        guard root != 0 else { return nil }
        defer { IOObjectRelease(root) }
        guard let sessions = IORegistryEntryCreateCFProperty(root, "IOConsoleUsers" as CFString, nil, 0)?
            .takeRetainedValue() as? [[String: Any]] else { return nil }
        // Attribute the lock to the active console session during fast user switching.
        let session = sessions.first { $0["kCGSSessionOnConsoleKey"] as? Bool == true }
        guard let pid = session?["kCGSSessionSecureInputPID"] as? pid_t, pid > 0 else { return nil }
        return pid
    }
}

@MainActor
public final class SecureInputNotifier {
    public static let shared = SecureInputNotifier()
    public static let guidance = "請切換或結束該程式，或鎖定螢幕後解鎖"

    private struct AppPair: Hashable {
        let owner: pid_t
        let frontmost: pid_t
    }

    private let inspector: any SecureInputInspecting
    private let now: () -> TimeInterval
    private let cooldown: TimeInterval = 45
    private var lastWarnings: [AppPair: TimeInterval] = [:]

    public init(inspector: any SecureInputInspecting = SystemSecureInputInspector(),
                now: @escaping () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }) {
        self.inspector = inspector
        self.now = now
    }

    public func reset() {
        lastWarnings.removeAll(keepingCapacity: true)
    }

    public func warning(for event: NSEvent, frontmostPID: pid_t?) -> String? {
        guard event.type == .keyDown,
              event.modifierFlags.intersection([.command, .control]).isEmpty else { return nil }
        let status = inspect(frontmostPID: frontmostPID)
        guard status.isStuckByOtherApp, let ownerPID = status.ownerPID, let frontmostPID,
              let owner = status.ownerDescription else { return nil }
        let time = now()
        let pair = AppPair(owner: ownerPID, frontmost: frontmostPID)
        if let last = lastWarnings[pair], time - last < cooldown { return nil }
        lastWarnings = lastWarnings.filter { time - $0.value < cooldown }
        lastWarnings[pair] = time
        return "安全輸入正由\(owner)鎖定，中文輸入暫時停用"
    }

    public func menuLines(frontmostPID: pid_t?) -> [String] {
        let status = inspect(frontmostPID: frontmostPID)
        guard status.enabled else { return [] }
        if status.isStuckByOtherApp, let owner = status.ownerDescription {
            return ["⚠️ 安全輸入已由\(owner)鎖定（中文輸入暫停）", Self.guidance]
        }
        return ["🔒 目前處於安全輸入模式（由系統接管鍵盤）"]
    }

    private func inspect(frontmostPID: pid_t?) -> SecureInputStatus {
        let status = inspector.currentStatus(frontmostPID: frontmostPID)
        if !status.enabled { reset() }
        return status
    }
}
