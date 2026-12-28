import AppKit
import Testing
@testable import EasySmartInputBridge

private final class MockSecureInputInspector: SecureInputInspecting, @unchecked Sendable {
    private let lock = NSLock()
    private var active = true
    private var count = 0
    private let ownerPID: pid_t?
    private let ownerName: String?
    private let ownerBundleID: String?

    init(pid: pid_t? = 1234, name: String? = "1Password", bundleID: String? = "com.agilebits.onepassword7") {
        ownerPID = pid
        ownerName = name
        ownerBundleID = bundleID
    }

    func setEnabled(_ enabled: Bool) {
        lock.withLock { active = enabled }
    }

    var reads: Int { lock.withLock { count } }

    func currentStatus(frontmostPID: pid_t?) -> SecureInputStatus {
        lock.withLock {
            count += 1
            return SecureInputStatus(enabled: active, ownerPID: ownerPID, ownerName: ownerName,
                                     ownerBundleID: ownerBundleID, frontmostPID: frontmostPID)
        }
    }
}

@Suite
@MainActor struct SecureInputTests {
    private let safariPID: pid_t = 5678

    private func key(_ flags: NSEvent.ModifierFlags = []) throws -> NSEvent {
        try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                                     timestamp: 0, windowNumber: 0, context: nil,
                                     characters: "c", charactersIgnoringModifiers: "c",
                                     isARepeat: false, keyCode: 8))
    }

    @Test func securePasswordFieldAndAuthenticationAgentsStaySilent() throws {
        let inspector = MockSecureInputInspector()
        let event = try key()
        let notifier = SecureInputNotifier(inspector: inspector)
        #expect(!inspector.currentStatus(frontmostPID: 1234).isStuckByOtherApp)
        #expect(notifier.warning(for: event, frontmostPID: 1234) == nil)
        #expect(notifier.warning(for: event, frontmostPID: nil) == nil)
        let agents = ["com.apple.SecurityAgent", "com.apple.loginwindow",
                      "com.apple.coreservices.uiagent", "com.apple.LocalAuthentication.UIAgent"]
        for agent in agents {
            let inspector = MockSecureInputInspector(bundleID: agent)
            let notifier = SecureInputNotifier(inspector: inspector)
            #expect(!inspector.currentStatus(frontmostPID: safariPID).isStuckByOtherApp)
            #expect(notifier.warning(for: event, frontmostPID: safariPID) == nil)
        }
        for unknown in [nil as pid_t?, 0] {
            let notifier = SecureInputNotifier(inspector: MockSecureInputInspector(pid: unknown))
            #expect(notifier.warning(for: event, frontmostPID: safariPID) == nil)
        }
    }

    @Test func backgroundWarningIsThrottledPerAppAndResetsWhenUnlocked() throws {
        let inspector = MockSecureInputInspector()
        let event = try key()
        var clock: TimeInterval = 100
        let notifier = SecureInputNotifier(inspector: inspector, now: { clock })
        #expect(inspector.currentStatus(frontmostPID: safariPID).isStuckByOtherApp)
        #expect(notifier.warning(for: event, frontmostPID: safariPID)?.contains("1Password") == true)
        clock += 44
        #expect(notifier.warning(for: event, frontmostPID: safariPID) == nil)
        #expect(notifier.warning(for: event, frontmostPID: 5679) != nil)
        clock += 1
        #expect(notifier.warning(for: event, frontmostPID: safariPID) != nil)
        #expect(notifier.warning(for: event, frontmostPID: safariPID) == nil)
        inspector.setEnabled(false)
        #expect(notifier.warning(for: event, frontmostPID: safariPID) == nil)
        inspector.setEnabled(true)
        #expect(notifier.warning(for: event, frontmostPID: safariPID) != nil)
    }

    @Test func nativeShortcutsSkipInspectionAndDoNotConsumeWarning() throws {
        let inspector = MockSecureInputInspector()
        let notifier = SecureInputNotifier(inspector: inspector)
        for modifier: NSEvent.ModifierFlags in [.command, .control] {
            let event = try key(modifier)
            #expect(notifier.warning(for: event, frontmostPID: safariPID) == nil)
        }
        #expect(inspector.reads == 0)
        let event = try key()
        #expect(notifier.warning(for: event, frontmostPID: safariPID) != nil)
    }

    @Test func menuDescribesStateAndFallsBackToPIDForUnnamedOwner() throws {
        let inspector = MockSecureInputInspector()
        let notifier = SecureInputNotifier(inspector: inspector)
        #expect(notifier.menuLines(frontmostPID: 1234) == ["🔒 目前處於安全輸入模式（由系統接管鍵盤）"])
        #expect(notifier.menuLines(frontmostPID: safariPID) == [
            "⚠️ 安全輸入已由「1Password」鎖定（中文輸入暫停）",
            "請切換或結束該程式，或鎖定螢幕後解鎖",
        ])
        inspector.setEnabled(false)
        #expect(notifier.menuLines(frontmostPID: safariPID).isEmpty)
        let unnamed = SecureInputNotifier(inspector: MockSecureInputInspector(name: nil))
        let event = try key()
        #expect(unnamed.warning(for: event, frontmostPID: safariPID)?.contains("PID 1234") == true)
        #expect(unnamed.menuLines(frontmostPID: safariPID).first?.contains("PID 1234") == true)
    }
}
