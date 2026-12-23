import AppKit
import EasySmartInputBridge

@MainActor
func runSettingsSnippetChecks(resources: URL, temporaryDirectory: URL,
    run: (String, () throws -> Void) throws -> Void) throws {
    func engine(_ name: String) throws -> EngineSession {
        try EngineSession(resourceDirectory: resources, userDataDirectory: temporaryDirectory.appendingPathComponent(name))
    }
    func type(_ text: String, into c: SessionCoordinator) {
        for character in text { _ = c.handle(.key(.character, text: String(character))) }
    }
    try run("testSnippetTabReplacesOwnedTextOnlyOnce") {
        for english in [false, true] {
            let e = try engine("snippet-tab-\(english)")
            _ = try e.handle(.upsertSnippet(.init(trigger: "qialias", expansion: "print(\"你好😀\")\nnext")))
            _ = try e.handle(.updatePreferences(.init(punctuationWidth: .full)))
            let client = RealTextClient()
            client.view.string = "prefix "
            client.view.setSelectedRange(NSRange(location: 7, length: 0))
            let c = SessionCoordinator(engine: e, client: client)
            if english { _ = c.handle(.toggleInputMode) }
            type("qialias", into: c)
            try expect(c.presentation.snippetSuggestion?.trigger == "qialias", "Snippet suggestion missing across the FFI")
            try expect(client.view.string == "prefix qialias", "Suggestion auto-expanded")
            try expect(c.handle(.key(.tab)), "Tab did not confirm the snippet")
            c.commitComposition()
            try expect(client.view.string == "prefix print(\"你好😀\")\nnext" && !client.view.hasMarkedText(), "Snippet duplicated or replaced unrelated text")
            try expect(client.view.selectedRange().location == client.view.string.utf16.count, "Wrong UTF-16 cursor after snippet")
            try expect(!c.handle(.confirmSnippet("qialias")), "Stale snippet click was accepted")
        }
    }
    try run("testSnippetEscapeAndShiftTabPreserveNativeBehavior") {
        let e = try engine("snippet-dismiss")
        _ = try e.handle(.upsertSnippet(.init(trigger: "qialias", expansion: "EXPANDED")))
        let client = RecordingClient()
        let c = SessionCoordinator(engine: e, client: client)
        _ = c.handle(.toggleInputMode)
        type("qialias", into: c)
        _ = c.handle(.key(.escape))
        try expect(client.inserted == ["qialias"] && c.presentation.snippetSuggestion == nil, "Escape lost the original trigger")
        c.cancel()
        type("qialias", into: c)
        try expect(!c.handle(.key(.tab, modifiers: .init(shift: true))), "Shift+Tab expanded a snippet")
        try expect(client.inserted == ["qialias", "qialias"], "Shift+Tab changed the original trigger")
        c.cancel()
        type("qialias", into: c)
        try expect(!c.handle(.key(.character, text: "c", modifiers: .init(command: true))), "Command shortcut was consumed")
        try expect(client.inserted == ["qialias", "qialias", "qialias"], "Shortcut expanded the snippet")
    }
    try run("testSettingsSnippetModelCRUDAndValidation") {
        let e = try engine("snippet-model")
        let model = SettingsModel(engine: e)
        model.setPunctuationWidth(.full)
        model.setSnippetsEnabled(false)
        let saved = try e.handle(.getSettings)
        try expect(saved.preferences == .init(punctuationWidth: .full, snippetsEnabled: false), "Settings did not reach the Rust store")
        model.snippetTrigger = "qialias"; model.snippetExpansion = "一\n😀"
        model.saveSnippet()
        try expect(model.snippets == [.init(trigger: "qialias", expansion: "一\n😀")] && model.snippetTrigger.isEmpty, "New snippet was not saved")
        model.editSnippet(model.snippets[0]); model.snippetExpansion = "changed"
        model.saveSnippet()
        try expect(model.snippets == [.init(trigger: "qialias", expansion: "changed")], "Snippet edit created a duplicate")
        model.snippetTrigger = "two words"; model.snippetExpansion = "keep input"
        model.saveSnippet()
        try expect(model.error != nil && model.snippetTrigger == "two words" && model.snippets.count == 1, "Invalid snippet was accepted or editor cleared")
        model.removeSnippet("qialias")
        try expect(model.snippets.isEmpty, "Snippet removal failed")
    }
    try run("testSettingsSnippetMemoryFallbackKeepsSuccessfulChangesVisible") {
        let blocked = temporaryDirectory.appendingPathComponent("snippet-blocked")
        try Data("not a directory".utf8).write(to: blocked)
        let e = try EngineSession(resourceDirectory: resources, userDataDirectory: blocked)
        let model = SettingsModel(engine: e)
        model.setPunctuationWidth(.full)
        try expect(model.preferences.punctuationWidth == .full && model.error != nil, "Memory preference success was hidden by storage warning")
        model.snippetTrigger = "qialias"; model.snippetExpansion = "memory"
        model.saveSnippet()
        try expect(model.snippets.count == 1 && model.error != nil && model.snippetTrigger.isEmpty, "Memory snippet success was hidden")
        model.removeSnippet("qialias")
        try expect(model.snippets.isEmpty && model.error != nil, "Memory snippet removal was hidden")
    }
    try run("testSettingsControllersMergeIndependentPreferenceEdits") {
        let e = try engine("settings-multiple")
        let a = SettingsModel(engine: e), b = SettingsModel(engine: e)
        a.setPunctuationWidth(.full)
        b.setSnippetsEnabled(false)
        let r = try e.handle(.getSettings)
        try expect(r.preferences == .init(punctuationWidth: .full, snippetsEnabled: false),
            "A stale settings controller overwrote another preference")
    }
    try run("testPreviewWindowLifecycleEndsSnippetSession") {
        _ = NSApplication.shared
        let e = try engine("snippet-window-lifecycle")
        _ = try e.handle(.upsertSnippet(.init(trigger: "qialias", expansion: "EXPANDED")))
        let client = RecordingClient()
        let c = SessionCoordinator(engine: e, client: client)
        let window = NSWindow(contentRect: .zero, styleMask: [.titled], backing: .buffered, defer: false)
        let lifecycle = WindowSessionLifecycle(window: window, coordinator: c)
        defer { withExtendedLifetime(lifecycle) {} }
        withExtendedLifetime(lifecycle) {
            type("qialias", into: c)
            NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: window)
        }
        try expect(c.presentation.snippetSuggestion == nil && client.inserted == ["qialias"], "Resigning the preview window left a live suggestion")
        try expect(!c.handle(.confirmSnippet("qialias")), "Inactive preview accepted a snippet click")
        NotificationCenter.default.post(name: NSWindow.didBecomeKeyNotification, object: window)
        try expect(c.handle(.key(.character, text: "P")), "Returning to the preview failed to reactivate input")
        c.cancel()
    }
}
