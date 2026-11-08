import AppKit
import InputMethodKit

MainActor.assumeIsolated {
    let app = NSApplication.shared
    if CommandLine.arguments.contains("--preview") || Bundle.main.bundleIdentifier == "dev.quickinput.preview" {
        app.setActivationPolicy(.regular)
        let preview = PreviewController()
        do {
            try preview.show()
            withExtendedLifetime(preview) { app.run() }
        } catch {
            fputs("QuickInput preview could not load its resources.\n", stderr)
            exit(1)
        }
    } else {
        app.setActivationPolicy(.accessory)
        let server = IMKServer(name: "QuickInput_Connection", bundleIdentifier: "dev.quickinput.inputmethod")
        withExtendedLifetime(server) { app.run() }
    }
}
