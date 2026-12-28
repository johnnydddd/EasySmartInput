import Foundation

@MainActor
public final class AppInputModeMemory {
    public static let shared = AppInputModeMemory()

    private let capacity: Int
    private var modes: [String: InputMode] = [:]
    private var recency: [String] = []

    public init(capacity: Int = 200) {
        self.capacity = max(1, capacity)
    }

    public func mode(for bundleID: String) -> InputMode? {
        guard let key = key(for: bundleID) else { return nil }
        let mode = modes[key] ?? .mixed
        remember(mode, for: bundleID)
        return mode
    }

    public func remember(_ mode: InputMode, for bundleID: String) {
        guard let key = key(for: bundleID) else { return }
        modes[key] = mode
        recency.removeAll { $0 == key }
        recency.append(key)
        if recency.count > capacity {
            modes.removeValue(forKey: recency.removeFirst())
        }
    }

    private func key(for bundleID: String) -> String? {
        let id = bundleID.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !id.isEmpty, !id.hasPrefix("dev.easysmartinput."),
              !["com.apple.securityagent", "com.apple.loginwindow", "com.apple.coreservices.uiagent",
                "com.apple.localauthentication.uiagent"].contains(id) else { return nil }
        return id
    }
}
