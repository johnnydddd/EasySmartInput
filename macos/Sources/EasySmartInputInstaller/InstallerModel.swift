import AppKit
import SwiftUI
import InstallerCore

@MainActor
final class InstallerModel: ObservableObject {
    let source: URL?
    let destinationDirectory: URL
    let metadata: PayloadMetadata?
    @Published private(set) var isInstalling = false
    @Published private(set) var result: InstallationResult?
    @Published private(set) var failure: String?
    @Published private(set) var settingsOpenFailed = false
    @Published private(set) var registration: InputSourceRegistration?
    @Published private(set) var inputSourceEnabled = false
    @Published private(set) var reloadResult: InputMethodReloadResult?

    init(source: URL? = Bundle.main.resourceURL?.appendingPathComponent("Payload/EasySmartInput.app"),
         destinationDirectory: URL = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Input Methods")) {
        self.source = source
        self.destinationDirectory = destinationDirectory
        do {
            guard let source else { throw InstallError.invalidPayload("找不到安裝檔，請重新下載安裝包。") }
            metadata = try PayloadMetadata.read(from: source)
        } catch {
            metadata = nil
            failure = error.localizedDescription
        }
    }

    var canInstall: Bool { metadata != nil && !isInstalling && result == nil }

    func install() {
        guard canInstall, let source else { return }
        isInstalling = true
        failure = nil
        let directory = destinationDirectory
        let reloader = InputMethodReloader(destination: directory.appendingPathComponent("EasySmartInput.app"))
        Task {
            defer { isInstalling = false }
            do {
                let installed = try await Task.detached(priority: .userInitiated) {
                    try AppInstaller().install(source: source, destinationDirectory: directory)
                }.value
                let registered = InputSourceRegistrar.register(at: installed.destination)
                registration = registered
                if registered.isAvailable {
                    inputSourceEnabled = InputSourceRegistrar.isEnabled
                    reloadResult = await reloader.reload()
                }
                result = installed
                if registered.isAvailable && !inputSourceEnabled { openKeyboardSettings() }
            } catch { failure = error.localizedDescription }
        }
    }

    func openKeyboardSettings() {
        guard let url = URL(string: "x-apple.systempreferences:com.apple.Keyboard-Settings.extension") else { return }
        settingsOpenFailed = !NSWorkspace.shared.open(url)
    }

}
