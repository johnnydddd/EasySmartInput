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
        let server = IMKServer(name: "EasySmartInput_Connection", bundleIdentifier: "dev.easysmartinput.inputmethod")
        withExtendedLifetime(server) { app.run() }
    }
}
