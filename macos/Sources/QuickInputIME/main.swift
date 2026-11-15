import AppKit
import InputMethodKit

MainActor.assumeIsolated {
    let app = NSApplication.shared
    if CommandLine.arguments.contains("--preview") || Bundle.main.bundleIdentifier == "dev.easysmartinput.preview" {
        app.setActivationPolicy(.regular)
        let preview = PreviewController()
        do {
            try preview.show()
            withExtendedLifetime(preview) { app.run() }
        } catch {
            fputs("EasySmartInput preview could not load its resources.\n", stderr)
            exit(1)
        }
    } else {
        app.setActivationPolicy(.accessory)
        guard let identifier = Bundle.main.bundleIdentifier,
              let connection = Bundle.main.object(forInfoDictionaryKey: "InputMethodConnectionName") as? String,
              !connection.isEmpty,
              let server = IMKServer(name: connection, bundleIdentifier: identifier) else {
            fputs("EasySmartInput could not initialize its input method server.\n", stderr)
            exit(1)
        }
        withExtendedLifetime(server) { app.run() }
    }
}
