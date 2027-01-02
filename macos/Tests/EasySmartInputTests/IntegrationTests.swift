import AppKit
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

    @Test func candidateStarSavesAndRemovesPin() throws {
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: profile) }
        let session = try EngineSession(resourceDirectory: resources, userDataDirectory: profile, compact: true)
        let client = RecordingClient()
        let coordinator = SessionCoordinator(engine: session, client: client)
        let panel = CandidatePanel()
        defer { panel.hide() }
        panel.onPin = { pin, pinned in
            _ = coordinator.handle(.setPinnedCandidate(pin, pinned: pinned))
            return coordinator.presentation.error
        }
        func star(_ view: NSView) -> NSButton? {
            if let button = view as? NSButton, button.target === panel,
               button.toolTip == "置頂此讀音的候選詞" || button.toolTip == "取消置頂" { return button }
            return view.subviews.lazy.compactMap { star($0) }.first
        }
        for key in "su3" { _ = coordinator.handle(.key(.character, text: String(key))) }
        _ = coordinator.handle(.key(.down))
        for pinned in [true, false] {
            panel.update(coordinator.presentation, caretRect: .zero,
                         visibleFrame: NSRect(x: 0, y: 0, width: 800, height: 600))
            let button = try #require(NSApplication.shared.windows.compactMap { $0.contentView.flatMap(star) }.first)
            button.performClick(nil)
            #expect(coordinator.presentation.candidates.first?.isPinned == pinned)
            #expect(client.inserted.isEmpty)
            let settings = try session.handle(.getSettings)
            #expect(settings.pinnedCandidates?.count == (pinned ? 1 : 0))
        }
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
        #expect(packs.first(where: { $0.id == 20 })?.name == "一般常用詞")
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
        _ = coordinator.handle(.reset)
        for key in "j6w;6fm41u/ " {
            _ = coordinator.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
        }
        _ = coordinator.handle(.key(.down))
        #expect(coordinator.presentation.candidates.first?.menuTitle == "無糖去冰")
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

    @Test func customChinesePhraseAutoFillsReadingWithoutOverridingManualEdits() throws {
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: profile) }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
        let model = SettingsModel(engine: engine)

        // 輸入左側詞彙會自動帶入右側注音
        model.userPhraseText = "酷音"
        #expect(model.userPhraseReading == "ㄎㄨˋ ㄧㄣ")
        #expect(model.userPhraseValidation == nil)

        // 尚未手動修改右側前，改左側會同步更新右側注音
        model.userPhraseText = "銀行"
        #expect(model.userPhraseReading == "ㄧㄣˊ ㄏㄤˊ")

        model.userPhraseText = "綠界"
        #expect(model.userPhraseReading == "ㄌㄩˋ ㄐㄧㄝˋ")
        #expect(model.userPhraseValidation == nil)

        // 手動修改右側讀音後，改左側不應覆蓋自訂讀音
        model.userPhraseReading = "ㄧㄣˊ ㄒㄧㄥˊ"
        model.userPhraseText = "銀行家"
        #expect(model.userPhraseReading == "ㄧㄣˊ ㄒㄧㄥˊ")

        // 清空右側後，再次修改左側會恢復自動帶入
        model.userPhraseReading = ""
        model.userPhraseText = "王銀行"
        #expect(model.userPhraseReading == "ㄨㄤˊ ㄧㄣˊ ㄏㄤˊ")

        // 清空左側時，連帶清除自動帶入的右側注音
        model.userPhraseText = ""
        #expect(model.userPhraseReading.isEmpty)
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

    @Test func coreMLManifestAndDualTaskPunctuationScoring() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }

        // 無 manifest 時向下相容既有 CKIP 標準版目錄
        let legacy = try CoreMLModelManifest.load(from: dir)
        #expect(legacy.tier == "standard")
        #expect(legacy.model == "ckiplab/bert-base-chinese")
        #expect(legacy.compiledModel == "CKIP.mlmodelc")
        #expect(!legacy.hasPunctuationHead)

        // 讀取 325M 進階版雙任務 manifest
        let manifestJSON = """
        {"format":"EasySmartInputCoreMLModel","version":1,"tier":"advanced",
         "model":"sk20220/easysmartinput-macbert-large-zh-tw","compiled_model":"MacBERTLarge.mlmodelc",
         "has_punctuation_head":true}
        """
        try manifestJSON.write(to: dir.appendingPathComponent("model-manifest.json"),
                               atomically: true, encoding: .utf8)
        let advanced = try CoreMLModelManifest.load(from: dir)
        #expect(advanced.tier == "advanced")
        #expect(advanced.model == "sk20220/easysmartinput-macbert-large-zh-tw")
        #expect(advanced.compiledModel == "MacBERTLarge.mlmodelc")
        #expect(advanced.hasPunctuationHead)

        // WordPiece 字元結尾索引對齊驗證（供雙任務標點頭插回原字串位置）
        let vocabURL = dir.appendingPathComponent("vocab.txt")
        try "[PAD]\n[UNK]\n[CLS]\n[SEP]\n[MASK]\n我\n今天\n今\n天\n很\n忙\n晚\n點\n再\n回\n你\npython\n".write(
            to: vocabURL, atomically: true, encoding: .utf8)
        let tokenizer = try WordPiece(contentsOf: vocabURL)
        let encoded = tokenizer.encodeWithCharacterEnds("我今天 Python 很忙")
        #expect(encoded.map(\.endIndex) == [1, 2, 3, 10, 12, 13])

        // 單次 MLM 分句候選點與信心門檻驗證
        #expect(PunctuationScorer.candidateClauseBreak(in: "我今天很忙晚點再回你") == 5)
        #expect(PunctuationScorer.candidateClauseBreak(in: "會議紀錄") == nil)

        let compoundMLM = PunctuationScorer.applyMLM(
            text: "我今天很忙晚點再回你",
            splitIndex: 5,
            commaProbability: 0.91,
            terminal: .init(period: 0.10, question: 0.01, exclamation: 0.01, pause: 0.08)
        )
        #expect(compoundMLM.punctuated == "我今天很忙，晚點再回你。")
        #expect(compoundMLM.changed)

        let nounPhraseMLM = PunctuationScorer.applyMLM(
            text: "系統測試計畫",
            splitIndex: nil,
            commaProbability: 0,
            terminal: .init(period: 0.05, question: 0.001, exclamation: 0.001, pause: 0.06)
        )
        #expect(nounPhraseMLM.punctuated == "系統測試計畫")
        #expect(!nounPhraseMLM.changed)

        // 雙任務標點分類頭（0:無, 1:，, 2:。, 3:？, 4:！, 5:、）解碼驗證
        let dualChars = Array("我今天很忙晚點再回你")
        var probs = Array(repeating: [0.95, 0.01, 0.01, 0.01, 0.01, 0.01], count: dualChars.count)
        probs[4] = [0.08, 0.86, 0.02, 0.01, 0.01, 0.02] // 「忙」後插「，」
        probs[9] = [0.10, 0.05, 0.78, 0.04, 0.02, 0.01] // 「你」後插「。」
        let ends = Array(1...dualChars.count)
        let dualResult = PunctuationScorer.applyDualHead(text: "我今天很忙晚點再回你",
                                                         tokenEnds: ends,
                                                         probabilities: probs)
        #expect(dualResult.punctuated == "我今天很忙，晚點再回你。")
        #expect(dualResult.changed)
    }

    @Test func tieredModelImportSwitchingAndCoordinatorAIPunctuation() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }

        // 1. 驗證 InputPreferences 的 aiModelTier 序列化、預設值與切換行為
        let profile = root.appendingPathComponent("profile")
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile, compact: true)
        let settings = SettingsModel(engine: engine)
        #expect(settings.preferences.aiModelTier == .standard)
        #expect(AiModelTier.standard.displayName == "標準版 102M")
        #expect(AiModelTier.advanced.displayName == "進階版 325M")

        settings.editPreferences {
            $0.aiModelTier = .advanced
            $0.punctuationWidth = .smart
            $0.aiCandidateRankingEnabled = true
        }
        #expect(settings.preferences.aiModelTier == .advanced)

        // 2. 驗證 LocalAIModelManager 依等級獨立管理目錄與離線匯入 325M 模型包（含 SHA-256 校驗）
        let modelsRoot = root.appendingPathComponent("Models", isDirectory: true)
        let stagingPkg = root.appendingPathComponent("pkg-src", isDirectory: true)
        let compiledDir = stagingPkg.appendingPathComponent("MacBERTLarge.mlmodelc", isDirectory: true)
        try FileManager.default.createDirectory(at: compiledDir, withIntermediateDirectories: true)
        let vocabData = Data("[PAD]\n[UNK]\n[CLS]\n[SEP]\n[MASK]\n".utf8)
        let milData = Data("mil-program-placeholder".utf8)
        try vocabData.write(to: stagingPkg.appendingPathComponent("vocab.txt"))
        try milData.write(to: compiledDir.appendingPathComponent("model.mil"))
        let manifest = try LocalAIModelStorage.buildManifestData(
            in: stagingPkg,
            tier: .advanced,
            model: "sk20220/easysmartinput-macbert-large-zh-tw",
            compiledModel: "MacBERTLarge.mlmodelc",
            hasPunctuationHead: true,
            relativeFiles: ["vocab.txt", "MacBERTLarge.mlmodelc/model.mil"]
        )
        try manifest.write(to: stagingPkg.appendingPathComponent("model-manifest.json"))

        let zipURL = root.appendingPathComponent("EasySmartInput-MacBERT-Large-TW-CoreML-v1.zip")
        let ditto = Process()
        ditto.executableURL = URL(fileURLWithPath: "/usr/bin/ditto")
        ditto.arguments = ["-c", "-k", stagingPkg.path, zipURL.path]
        try ditto.run()
        ditto.waitUntilExit()
        #expect(ditto.terminationStatus == 0)

        let manager = LocalAIModelManager(modelsRootDirectory: modelsRoot)
        let stdRelease = try #require(LocalAIModelStorage.remoteRelease(for: .standard))
        #expect(stdRelease.archive == "EasySmartInput-MacBERT-Base-TW-CoreML-v1.zip")
        #expect(stdRelease.source.host == "huggingface.co")
        #expect(stdRelease.downloadBytes == LocalAIModelStorage.downloadBytes)
        #expect(stdRelease.revision.count == 64)
        #expect(stdRelease.usesManifestVerification)
        #expect(LocalAIModelStorage.directory(for: .standard, modelsRoot: modelsRoot).lastPathComponent == "macbert-base-tw-coreml-v1")
        let advRelease = try #require(LocalAIModelStorage.remoteRelease(for: .advanced))
        #expect(advRelease.archive == "EasySmartInput-MacBERT-Large-TW-CoreML-v1.zip")
        #expect(advRelease.downloadBytes == LocalAIModelStorage.advancedDownloadBytes)
        #expect(advRelease.source.host == "huggingface.co")
        #expect(advRelease.source.path.contains("/easysmartinput-macbert-large-zh-tw/resolve/"))
        #expect(LocalAIModelStorage.directory(for: .advanced, modelsRoot: modelsRoot).lastPathComponent == "macbert-large-tw-coreml-v1")
        #expect(advRelease.revision.count == 64)
        #expect(advRelease.usesManifestVerification)
        #expect(manager.canDownloadRemotely(.advanced))
        #expect(manager.status(for: .standard) == .notInstalled)
        #expect(manager.status(for: .advanced) == .notInstalled)
        try await manager.importArchive(from: zipURL, for: .advanced)
        #expect(manager.status(for: .advanced) == .installed)
        #expect(manager.status(for: .standard) == .notInstalled)
        manager.removeModel(for: .advanced)
        #expect(manager.status(for: .advanced) == .notInstalled)

        // 3. 驗證 SessionCoordinator 在智慧標點＋AI 開啟時：支援快速 Enter 同步補標點與竄改防禦
        struct FakeDualTaskWorker: CandidateRanker {
            let isAvailable = true
            let isReady = true
            let isIdle = false
            let startupFailed = false
            let isPreparing = false
            let reply: @Sendable (String) -> String
            func configure(enabled: Bool) {}
            func configure(enabled: Bool, tier: AiModelTier) {}
            func warm() {}
            func rank(_ request: AiRankingRequest) async -> AiRankingResult? { nil }
            func punctuate(_ request: AiPunctuationRequest) async -> AiPunctuationResult? {
                let out = reply(request.text)
                return AiPunctuationResult(revision: request.revision, punctuated: out,
                                           changed: out != request.text, confidence: 0.92)
            }
            func punctuateSynchronously(_ request: AiPunctuationRequest, timeoutMs: Int) -> AiPunctuationResult? {
                let out = reply(request.text)
                return AiPunctuationResult(revision: request.revision, punctuated: out,
                                           changed: out != request.text, confidence: 0.92)
            }
        }

        let client = RecordingClient()
        let coordinator = SessionCoordinator(
            engine: engine,
            client: client,
            aiWorker: FakeDualTaskWorker { text in
                if text == "今天天氣真好" { return "今天天氣真好！" }
                if text == "系統測試計畫" { return "系統竄改計畫。" } // 故意回傳竄改字元以驗證防禦
                return text
            },
            canUseLocalAI: { true }
        )
        coordinator.activate(bundleID: "com.example.notes")
        for key in "rup wu0 wu0 fu45p cl3" {
            _ = coordinator.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
        }
        #expect(client.marked == "今天天氣真好")
        _ = coordinator.handle(.key(.enter))
        #expect(client.inserted.last == "今天天氣真好！")

        // 組字停頓時背景預判並快取標點，不提前改動 preedit，按 Enter 直接送出
        for key in "rup wu0 wu0 fu45p cl3" {
            _ = coordinator.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
        }
        try await Task.sleep(nanoseconds: 120_000_000)
        #expect(client.marked == "今天天氣真好")
        _ = coordinator.handle(.key(.enter))
        #expect(client.inserted.last == "今天天氣真好！")

        // 若模型嘗試竄改字元，必須拒絕並安全送出原文
        for key in "vu4wj/3hk4g4ru4cj84" {
            _ = coordinator.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
        }
        #expect(client.marked == "系統測試計畫")
        _ = coordinator.handle(.key(.enter))
        #expect(client.inserted.last == "系統測試計畫")
    }

}
