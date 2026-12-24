import AppKit
import EasySmartInputBridge

@MainActor
func runPersonalizationChecks(resources: URL, temporaryDirectory: URL,
                              run: (String, () throws -> Void) throws -> Void) throws {
    func engine(_ name: String) throws -> EngineSession {
        try EngineSession(resourceDirectory: resources,
                          userDataDirectory: temporaryDirectory.appendingPathComponent(name))
    }
    func event(keyCode: UInt16 = 35, flags: NSEvent.ModifierFlags = [.control, .option], repeatKey: Bool = false) -> NSEvent {
        NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
            timestamp: 0, windowNumber: 0, context: nil, characters: "p", charactersIgnoringModifiers: "p",
            isARepeat: repeatKey, keyCode: keyCode)!
    }
    func type(_ value: String, into coordinator: SessionCoordinator) {
        for c in value { _ = coordinator.handle(.key(.character, text: String(c))) }
    }
    let binding = ShortcutBinding(keyCode: 35, control: true, option: true)

    try run("testLegacyPreferencesDecodeWithPersonalizationDefaults") {
        let decoder = JSONDecoder(); decoder.keyDecodingStrategy = .convertFromSnakeCase
        let prefs = try decoder.decode(InputPreferences.self, from: Data(#"{"punctuation_width":"full","snippets_enabled":false}"#.utf8))
        try expect(prefs.punctuationWidth == .full && !prefs.snippetsEnabled, "Legacy preferences changed")
        try expect(prefs.showModeHint && prefs.modeHintDurationMs == 1200 && prefs.candidatePageSize == 8, "New defaults missing")
        try expect(prefs.showAiHint, "Existing users should retain AI hints by default")
        let encoder = JSONEncoder(); encoder.keyEncodingStrategy = .convertToSnakeCase
        let json = try JSONSerialization.jsonObject(with: encoder.encode(prefs)) as! [String: Any]
        try expect(json["candidate_font_size"] as? Int == 15, "Wrong wire key")
        try expect(json["show_ai_hint"] as? Bool == true, "Wrong AI hint wire key")
        let candidate = try decoder.decode(Candidate.self, from: Data(#"{"text":"你","kind":"chinese"}"#.utf8))
        try expect(!candidate.isPinned, "Old candidate could not decode")
    }
    try run("testAiHintPreferenceControlsOnlyPresentation") {
        let e = try engine("ai-hint")
        let model = SettingsModel(engine: e)
        model.editPreferences { $0.aiCandidateRankingEnabled = true; $0.showAiHint = false }
        model.reload()
        try expect(model.preferences.aiCandidateRankingEnabled && !model.preferences.showAiHint, "AI hint setting was not persisted independently")
        var response = EngineResponse.empty
        response.preedit = "在"
        response.preferences = model.preferences
        try expect(!response.shouldShowAiHint, "Disabled hint still visible")
        model.editPreferences { $0.showAiHint = true }
        response.preferences = model.preferences
        try expect(response.shouldShowAiHint, "Enabling hint should display it during composition")
        response.inputMode = .english
        try expect(!response.shouldShowAiHint, "Hint visible in direct English mode")
        response.inputMode = .mixed
        response.preferences?.aiCandidateRankingEnabled = false
        try expect(!response.shouldShowAiHint, "Hint visible while ranking is disabled")
    }
    try run("testShortcutBindingsValidateAndMatchPhysicalEvents") {
        try expect(binding.validationError == nil && binding.matches(event()), "Valid physical shortcut did not match")
        try expect(!binding.matches(event(flags: [.command])), "Native command matched a custom shortcut")
        try expect(!binding.matches(event(flags: [.control, .option, .shift])), "Unexpected Shift matched")
        try expect(ShortcutBinding(keyCode: 48, control: true, option: true).validationError != nil, "Tab was accepted")
        try expect(ShortcutBinding(keyCode: 35, command: true).validationError != nil, "Plain Command shortcut accepted")
        var shortcuts = ShortcutPreferences()
        shortcuts.set(binding, for: .openSettings); shortcuts.set(binding, for: .toggleSnippets)
        try expect(shortcuts.validationError != nil, "Duplicate action binding accepted")
        try expect(binding.displayString.contains("P"), "Physical key label missing")
    }
    try run("testCustomShortcutCommitsOnceAndSuppressesRepeatAndInactive") {
        let e = try engine("shortcut-lifecycle")
        let client = RecordingClient()
        let coordinator = SessionCoordinator(engine: e, client: client)
        let model = SettingsModel(engine: e)
        model.editPreferences { $0.shortcuts.set(binding, for: .openSettings) }
        var opened = 0
        coordinator.onOpenSettings = { opened += 1 }
        type("su3", into: coordinator)
        try expect(coordinator.handle(event()) && opened == 1, "Shortcut did not open settings")
        try expect(client.inserted == ["你"] && client.marked.isEmpty, "Shortcut lost or duplicated composition")
        try expect(coordinator.handle(event(repeatKey: true)) && opened == 1, "Held key repeated action")
        coordinator.deactivate()
        try expect(!coordinator.handle(event()) && opened == 1, "Inactive coordinator accepted shortcut")
    }
    try run("testCustomWidthAndSnippetShortcutsPreserveOtherPreferences") {
        let e = try engine("shortcut-preferences")
        let client = RecordingClient()
        let coordinator = SessionCoordinator(engine: e, client: client)
        let model = SettingsModel(engine: e)
        model.editPreferences {
            $0.candidateFontSize = 25
            $0.shortcuts.set(binding, for: .togglePunctuationWidth)
            $0.shortcuts.set(ShortcutBinding(keyCode: 1, control: true, option: true), for: .toggleSnippets)
        }
        type("Python", into: coordinator)
        _ = coordinator.handle(event())
        _ = coordinator.handle(event(keyCode: 1))
        let result = try e.handle(.getSettings).preferences!
        try expect(result.punctuationWidth == .full && !result.snippetsEnabled && result.candidateFontSize == 25, "Shortcut clobbered preferences")
        try expect(client.inserted == ["Python"], "Two actions duplicated composition")
    }
    try run("testRecordingAConfiguredShortcutDoesNotExecuteItsAction") {
        let e = try engine("shortcut-recording")
        let coordinator = SessionCoordinator(engine: e, client: RecordingClient())
        SettingsModel(engine: e).editPreferences { $0.shortcuts.set(binding, for: .openSettings) }
        var opened = false
        coordinator.onOpenSettings = { opened = true }
        ShortcutRecordingState.begin()
        defer { ShortcutRecordingState.end() }
        try expect(!coordinator.handle(event()) && !opened, "Recording executed an existing shortcut")
    }
    try run("testModeStatusNotificationsOnlyTrackEffectiveStatus") {
        let e = try engine("mode-status")
        let coordinator = SessionCoordinator(engine: e, client: RecordingClient())
        let model = SettingsModel(engine: e)
        var statuses: [String] = []
        coordinator.onModeStatusChange = { mode, prefs in statuses.append(mode.rawValue + ":" + prefs.punctuationWidth.rawValue) }
        model.setPunctuationWidth(.full)
        _ = coordinator.handle(.toggleInputMode)
        type("x", into: coordinator)
        model.setPunctuationWidth(.half)
        try expect(statuses.count == 2, "Typing or ineffective width changes produced a HUD event")
        model.editPreferences { $0.showModeHint = false }
        _ = coordinator.handle(.toggleInputMode)
        try expect(statuses.count == 2, "Disabled HUD still notified")
    }
    try run("testCandidatePagesKeepAbsoluteIndicesAndBoundaries") {
        let page = CandidatePage(count: 18, selectedIndex: 9, pageSize: 8)
        try expect(page.indices == 8..<16 && page.pageIndex == 1 && page.pageCount == 3, "Wrong page range")
        try expect(page.previousIndex == 0 && page.nextIndex == 16, "Wrong page button target")
        let last = CandidatePage(count: 18, selectedIndex: 17, pageSize: 8)
        try expect(last.indices == 16..<18 && last.nextIndex == nil, "Last page escaped bounds")
        try expect(CandidatePage(count: 0, selectedIndex: nil, pageSize: 0).indices.isEmpty, "Empty page failed")
        let key = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
            windowNumber: 0, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 121)!
        let json = try JSONSerialization.jsonObject(with: JSONEncoder().encode(InputEventMapper.convert(key)!)) as! [String: Any]
        try expect(json["key"] as? String == "page_down", "Page Down key was not mapped")
    }
    try run("testBackupFileRoundTripAndInvalidImportPreserveSettings") {
        let e = try engine("backup-files")
        let model = SettingsModel(engine: e)
        model.input = "SavedBackend"; model.add()
        model.snippetTrigger = "apisig"; model.snippetExpansion = "你好😀\nAPI"; model.saveSnippet()
        model.editPreferences { $0.candidateFontSize = 21; $0.candidateOrientation = .horizontal }
        let file = temporaryDirectory.appendingPathComponent("personalization-backup.json")
        model.exportBackup(to: file)
        let document = try BackupDocument.read(from: file)
        try expect(document.englishTerms == ["SavedBackend"] && document.snippets.count == 1, "Backup missed personalized data")
        model.remove("SavedBackend"); model.removeSnippet("apisig")
        model.importBackup(from: file)
        try expect(model.terms == ["SavedBackend"] && model.snippets.count == 1 && model.preferences.candidateFontSize == 21, "Restore failed")
        var bad = document; bad.version = 99
        let encoder = JSONEncoder(); encoder.keyEncodingStrategy = .convertToSnakeCase
        try encoder.encode(bad).write(to: file)
        model.importBackup(from: file)
        try expect(model.error != nil && model.terms == ["SavedBackend"] && model.snippets.count == 1, "Bad import damaged existing data")
    }
    try run("testPinModelsExposeReadableZhuyinAndCanRemovePins") {
        let e = try engine("pin-models")
        let pin = PinnedCandidate(reading: "su3", text: "你")
        _ = try e.handle(.setPinnedCandidate(pin, pinned: true))
        let model = SettingsModel(engine: e)
        try expect(model.pinnedCandidates == [pin] && pin.readingDisplay == "ㄋㄧˇ", "Pin model missing readable reading")
        model.removePin(pin)
        try expect(model.pinnedCandidates.isEmpty, "Settings could not remove pin")
    }
}
