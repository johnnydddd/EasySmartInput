import AppKit
import SwiftUI
import QuickInputBridge

@MainActor
final class SettingsController {
    private var window: NSWindow?
    func show() {
        if let window { activate(window); return }
        guard let resources = Bundle.main.resourceURL else { return }
        do {
            let data = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
                .appendingPathComponent("QuickInput")
            let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: data)
            let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 520, height: 450),
                styleMask: [.titled, .closable], backing: .buffered, defer: false)
            window.title = "QuickInput 設定"
            window.isReleasedWhenClosed = false
            window.contentView = NSHostingView(rootView: SettingsView(model: SettingsModel(engine: engine)))
            window.center()
            self.window = window
            activate(window)
        } catch {
            let alert = NSAlert()
            alert.messageText = "無法載入 QuickInput"
            alert.informativeText = error.localizedDescription
            alert.runModal()
        }
    }
    private func activate(_ window: NSWindow) {
        if #available(macOS 14.0, *) { NSApp.activate() } else { NSApp.activate(ignoringOtherApps: true) }
        window.makeKeyAndOrderFront(nil)
    }
}
