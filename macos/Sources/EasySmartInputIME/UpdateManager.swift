import AppKit
import Combine
import EasySmartInputBridge
import Foundation
import UserNotifications

@MainActor
final class UpdateManager: ObservableObject {
    static let shared = UpdateManager()
    @Published private(set) var available: AvailableAppUpdate?
    @Published private(set) var status = "尚未檢查"
    @Published private(set) var busy = false
    @Published var automaticChecks: Bool {
        didSet {
            UserDefaults.standard.set(automaticChecks, forKey: "AutomaticUpdateChecks")
            if automaticChecks { check(manual: true) }
        }
    }

    private let service = GitHubUpdateService()
    private var timer: Task<Void, Never>?
    private let defaults = UserDefaults.standard

    private init() {
        automaticChecks = UserDefaults.standard.object(forKey: "AutomaticUpdateChecks") as? Bool ?? true
    }

    var menuTitle: String {
        available.map { "有新版 \($0.release.version) 可更新…" } ?? "檢查更新…"
    }

    func startAutomaticChecks() {
        guard timer == nil else { return }
        if automaticChecks { check(manual: false) }
        timer = Task { [weak self] in
            while !Task.isCancelled {
                guard let self else { return }
                if self.automaticChecks {
                    let last = self.defaults.object(forKey: "LastUpdateCheck") as? Date ?? .distantPast
                    if Date().timeIntervalSince(last) >= 24 * 60 * 60 {
                        self.check(manual: false)
                    }
                }
                try? await Task.sleep(nanoseconds: 60 * 60 * 1_000_000_000)
            }
        }
    }

    func check(manual: Bool) {
        guard !busy, manual || automaticChecks else { return }
        guard let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String,
              let buildValue = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String,
              let build = Int(buildValue), let current = try? AppReleaseVersion(version: version, build: build) else {
            status = "無法讀取目前版本"
            return
        }
        busy = true
        status = "正在檢查更新…"
        Task {
            defer { busy = false }
            do {
                let result = try await service.check(current: current)
                defaults.set(Date(), forKey: "LastUpdateCheck")
                switch result {
                case .upToDate:
                    available = nil
                    status = "目前已是最新版本"
                case .pendingRelease(let version):
                    available = nil
                    status = "新版 \(version.version) 尚未發行"
                case .available(let update):
                    available = update
                    status = "有新版 \(update.release.version) 可用"
                    if !manual && automaticChecks { await notifyIfNew(update) }
                }
            } catch {
                status = "檢查更新失敗：\(error.localizedDescription)"
            }
        }
    }

    private func notifyIfNew(_ update: AvailableAppUpdate) async {
        let identifier = "\(update.release.version)-\(update.release.build)"
        guard defaults.string(forKey: "LastUpdateNotification") != identifier else { return }
        let center = UNUserNotificationCenter.current()
        do {
            var settings = await center.notificationSettings()
            if settings.authorizationStatus == .notDetermined {
                _ = try await center.requestAuthorization(options: [.alert])
                settings = await center.notificationSettings()
            }
            guard settings.authorizationStatus == .authorized || settings.authorizationStatus == .provisional else { return }
            let content = UNMutableNotificationContent()
            content.title = "EasySmartInput 有新版本"
            content.body = "v\(update.release.version) 已發行。請從輸入法選單或設定的「關於」中更新。"
            try await center.add(UNNotificationRequest(identifier: "easysmartinput-update-" + identifier,
                                                       content: content, trigger: nil))
            defaults.set(identifier, forKey: "LastUpdateNotification")
        } catch {
            // The menu and About page still show the available version.
        }
    }

}
