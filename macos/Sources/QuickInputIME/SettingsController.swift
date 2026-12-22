import AppKit
import SwiftUI
import QuickInputBridge

@MainActor
final class SettingsController {
    // InputMethodKit can release an individual input controller when focus
    // changes. Retain the preferences window for the lifetime of the server.
    static let shared = SettingsController()
    private var window: NSWindow?
    private var model: SettingsModel?
    private let resourceDirectory: URL?
    private let userDataDirectory: URL
    init(resourceDirectory: URL? = Bundle.main.resourceURL, userDataDirectory: URL? = nil) {
        self.resourceDirectory = resourceDirectory
        // Keep the existing profile location across the EasySmartInput rename.
        self.userDataDirectory = userDataDirectory ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("QuickInput")
    }
    func show() {
        if let window { model?.reload(); activate(window); return }
        guard let resources = resourceDirectory else { return }
        do {
            let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: userDataDirectory)
            let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 860, height: 660),
                styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
            window.contentMinSize = NSSize(width: 760, height: 580)
            window.title = "EasySmartInput 設定"
            window.isReleasedWhenClosed = false
            window.collectionBehavior.insert(.moveToActiveSpace)
            let model = SettingsModel(engine: engine)
            self.model = model
            window.contentView = NSHostingView(rootView: SettingsView(model: model))
            window.center()
            self.window = window
            activate(window)
        } catch {
            let alert = NSAlert()
            alert.messageText = "無法載入 EasySmartInput"
            alert.informativeText = error.localizedDescription
            alert.runModal()
        }
    }
    private func activate(_ window: NSWindow) {
        if #available(macOS 14.0, *) { NSApp.activate() } else { NSApp.activate(ignoringOtherApps: true) }
        if window.isMiniaturized { window.deminiaturize(nil) }
        window.makeKeyAndOrderFront(nil)
        window.orderFrontRegardless()
    }
}
