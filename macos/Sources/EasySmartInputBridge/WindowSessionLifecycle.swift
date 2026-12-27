import AppKit

@MainActor
public final class WindowSessionLifecycle {
    private weak var coordinator: SessionCoordinator?
    private var observers: [NSObjectProtocol] = []
    private var active = true
    public init(window: NSWindow, coordinator: SessionCoordinator) {
        self.coordinator = coordinator
        let center = NotificationCenter.default
        observers.append(center.addObserver(forName: NSWindow.didResignKeyNotification, object: window, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.deactivate() }
        })
        observers.append(center.addObserver(forName: NSWindow.didBecomeKeyNotification, object: window, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.activate() }
        })
        observers.append(center.addObserver(forName: NSApplication.didResignActiveNotification, object: NSApp, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.deactivate() }
        })
        observers.append(center.addObserver(forName: NSApplication.didBecomeActiveNotification, object: NSApp, queue: .main) { [weak self, weak window] _ in
            MainActor.assumeIsolated { if window?.isKeyWindow == true { self?.activate() } }
        })
    }
    private func deactivate() {
        guard active else { return }
        active = false
        coordinator?.deactivate()
    }
    private func activate() {
        guard !active else { coordinator?.synchronizeKeyboardModifiers(); return }
        active = true
        coordinator?.activate()
    }
    isolated deinit { for observer in observers { NotificationCenter.default.removeObserver(observer) } }
}
