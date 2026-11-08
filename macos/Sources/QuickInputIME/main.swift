import AppKit
import InputMethodKit

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let server = IMKServer(name: "QuickInput_Connection", bundleIdentifier: "dev.quickinput.inputmethod")
withExtendedLifetime(server) { app.run() }
