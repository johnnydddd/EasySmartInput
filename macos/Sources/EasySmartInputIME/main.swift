import AppKit
import InputMethodKit
import EasySmartInputBridge

MainActor.assumeIsolated {
    if CommandLine.arguments.contains("--verify-ai-live") {
        Task { @MainActor in
            do {
                try await PackagedInputCheck.verifyLiveAI()
                exit(0)
            } catch {
                fputs("Live AI check failed: \(error.localizedDescription)\n", stderr)
                exit(1)
            }
        }
        RunLoop.main.run()
    }
    if CommandLine.arguments.contains("--verify-mixed-input") {
        do {
            try PackagedInputCheck.run()
            print("Packaged input check passed: 減少error發生")
            exit(0)
        } catch {
            fputs("Packaged input check failed: \(error.localizedDescription)\n", stderr)
            exit(1)
        }
    }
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
        do {
            _ = try EasySmartInputDataLocation.migrateProfile()
        } catch {
            fputs("EasySmartInput could not migrate the existing profile.\n", stderr)
            exit(1)
        }
        guard let identifier = Bundle.main.bundleIdentifier,
              let connection = Bundle.main.object(forInfoDictionaryKey: "InputMethodConnectionName") as? String,
              !connection.isEmpty,
              let server = IMKServer(name: connection, bundleIdentifier: identifier) else {
            fputs("EasySmartInput could not initialize its input method server.\n", stderr)
            exit(1)
        }
        UpdateManager.shared.startAutomaticChecks()
        withExtendedLifetime(server) { app.run() }
    }
}
