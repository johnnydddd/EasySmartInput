import Foundation
import Testing
@testable import EasySmartInputBridge
@testable import EasySmartInputChecks
@testable import InstallerChecks
@testable import EasySmartInputCoreML
@testable import EasySmartInputIME

private struct OfflineRanker: CandidateRanker {
    let isAvailable = false
    let isReady = false
    let isIdle = true
    let startupFailed = false
    let isPreparing = false
    func configure(enabled: Bool) {}
    func warm() {}
    func rank(_ request: AiRankingRequest) async -> AiRankingResult? { nil }
}

private struct ConfigurationRanker: CandidateRanker {
    let isAvailable = true
    let isReady = false
    let isIdle = true
    let startupFailed = false
    let isPreparing = false
    let onConfigure: @MainActor @Sendable (Bool) -> Void
    @MainActor func configure(enabled: Bool) { onConfigure(enabled) }
    func warm() {}
    func rank(_ request: AiRankingRequest) async -> AiRankingResult? { nil }
}

@Suite(.serialized)
@MainActor struct IntegrationTests {
    private let resources = ProcessInfo.processInfo.environment["EASYSMARTINPUT_TEST_RESOURCES"]
        .map { URL(fileURLWithPath: $0) }
        ?? URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("resources")

    @Test func inputChecks() async throws {
        try await EasySmartInputChecks.main()
    }

    @Test func installer() throws {
        for (name, check) in installerChecks(payload: nil) {
            do { try check() } catch { Issue.record(error, Comment(rawValue: name)) }
        }
    }

    @Test func wordPieceUnicodeBoundaries() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: url) }
        try "[UNK]\na\nb\ni\ne\n".write(to: url, atomically: true, encoding: .utf8)
        let tokenizer = try WordPiece(contentsOf: url)
        #expect(tokenizer.encode("İ É") == [3, 4])
        #expect(tokenizer.encode("A\u{2B820}B") == [1, 0, 2])
        #expect(tokenizer.encode("A\u{2B91F}B") == [1, 0, 2])
    }

    @Test func smartPunctuationOnConfirmation() throws {
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: profile) }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile, compact: true)
        _ = try engine.handle(.updatePreferences(InputPreferences(punctuationWidth: .smart)))
        let client = RecordingClient()
        let coordinator = SessionCoordinator(engine: engine, client: client, aiWorker: OfflineRanker())
        for key in "su3cl3a87" { _ = coordinator.handle(.key(.character, text: String(key))) }
        #expect(client.marked == "你好嗎")
        #expect(client.inserted.isEmpty)
        _ = coordinator.handle(.key(.enter))
        #expect(client.inserted == ["你好嗎？"])
        for key in "su3cl3" { _ = coordinator.handle(.key(.character, text: String(key))) }
        _ = coordinator.handle(.key(.enter, modifiers: .init(shift: true)))
        #expect(client.inserted == ["你好嗎？", "你好"])
    }

    @Test func catalogAndFutureDomainRoundTrip() throws {
        let packs = DomainPack.load(from: resources)
        #expect(packs.count >= 20)
        #expect(packs.first(where: { $0.id == 1 })?.name == "金融投資")
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: profile) }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
        var prefs = InputPreferences()
        prefs.financeTerms = true
        prefs.additionalDomains = 1 << 16
        prefs.aiCandidateRankingEnabled = true
        _ = try engine.handle(.updatePreferences(prefs))
        let backup = try engine.handle(.getBackup)
        #expect(backup.backup?.preferences == prefs)
        let client = RecordingClient()
        let coordinator = SessionCoordinator(engine: engine, client: client, aiWorker: OfflineRanker())
        for key in "ej3xu4" { _ = coordinator.handle(.key(.character, text: String(key))) }
        #expect(client.marked == "股利")
        #expect(coordinator.aiStatusText == "AI 模型尚未就緒")
    }
    @Test func customChinesePhrasesCanBeEditedDeletedAndRestored() throws {
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: profile) }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
        let model = SettingsModel(engine: engine)
        model.userPhraseText = "星河"
        model.userPhraseReading = "ㄅㄩ ㄏㄠˇ"
        #expect(model.userPhraseValidation != nil)
        model.userPhraseReading = "ㄋㄧˇ-ㄏㄠˇ"
        #expect(model.userPhraseValidation == nil)
        model.saveUserPhrase()
        let first = try #require(model.userPhrases.first)
        #expect(first.reading == "ㄋㄧˇ ㄏㄠˇ")

        model.editUserPhrase(first)
        model.userPhraseText = "星辰"
        model.saveUserPhrase()
        let edited = try #require(model.userPhrases.first)
        #expect(edited.text == "星辰")
        #expect(model.userPhrases.count == 1)

        let url = profile.appendingPathComponent("phrases-backup.json")
        model.exportBackup(to: url)
        model.removeUserPhrase(edited)
        #expect(model.userPhrases.isEmpty)
        model.importBackup(from: url)
        #expect(model.userPhrases == [edited])
        for key in "su3cl3" { _ = try engine.handle(.key(.character, text: String(key))) }
        let result = try engine.handle(.key(.enter))
        #expect(result.commitText == "星辰")

        let legacy = Data("""
        {"format":"EasySmartInputBackup","version":1,"preferences":{},"english_terms":[],
         "snippets":[],"pinned_candidates":[],"choices":[]}
        """.utf8)
        try legacy.write(to: url)
        let document = try BackupDocument.read(from: url)
        #expect(document.userPhrases.isEmpty)
        #expect(document.preferences.rememberModePerApp)
    }

    @Test func perAppModeIsRestoredOnlyWhenEnabled() throws {
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: profile) }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
        let memory = AppInputModeMemory(capacity: 2)
        let coordinator = SessionCoordinator(engine: engine, client: RecordingClient(),
                                             aiWorker: OfflineRanker(), modeMemory: memory)

        coordinator.activate(bundleID: "com.example.editor")
        _ = coordinator.handle(.toggleInputMode)
        #expect(coordinator.presentation.inputMode == .english)
        coordinator.deactivate()
        coordinator.activate(bundleID: "com.example.chat")
        #expect(coordinator.presentation.inputMode == .mixed)
        coordinator.activate(bundleID: "com.example.editor")
        #expect(coordinator.presentation.inputMode == .english)

        var preferences = coordinator.preferences
        preferences.rememberModePerApp = false
        _ = coordinator.handle(.updatePreferences(preferences))
        coordinator.activate(bundleID: "com.example.chat")
        #expect(coordinator.presentation.inputMode == .english)
        #expect(memory.mode(for: "com.apple.SecurityAgent") == nil)
        _ = memory.mode(for: "com.example.chat")
        _ = memory.mode(for: "com.example.browser")
        #expect(memory.mode(for: "com.example.editor") == .mixed)
    }

    @Test func secureActivationDoesNotPrepareTheAIWorker() throws {
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: profile) }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
        var preferences = InputPreferences()
        preferences.aiCandidateRankingEnabled = true
        _ = try engine.handle(.updatePreferences(preferences))

        var configured: [Bool] = []
        let worker = ConfigurationRanker { configured.append($0) }
        let coordinator = SessionCoordinator(engine: engine, client: RecordingClient(),
                                             aiWorker: worker, canUseLocalAI: { false })
        coordinator.activate(bundleID: "com.example.secure")
        #expect(configured.isEmpty)
        coordinator.canUseLocalAI = { true }
        coordinator.activate(bundleID: "com.example.editor")
        #expect(configured == [true])
    }

    @Test func windowSlotsDoNotReplaceOneAnother() {
        var pending = WindowPresentations()
        var events: [String] = []
        pending.schedule(.modeStatus) { events.append("mode") }
        pending.schedule(.composition) { events.append("old composition") }
        pending.schedule(.composition) { events.append("composition") }
        for callback in pending.take() { callback() }
        #expect(events == ["mode", "composition"])

        pending.schedule(.modeStatus) { events.append("next mode") }
        pending.schedule(.composition) { events.append("canceled") }
        pending.cancelComposition()
        for callback in pending.take() { callback() }
        #expect(events == ["mode", "composition", "next mode"])
    }

}
