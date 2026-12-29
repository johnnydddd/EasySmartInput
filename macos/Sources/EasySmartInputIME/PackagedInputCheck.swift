import Foundation
import EasySmartInputBridge

@MainActor
private final class AILiveCheckClient: TextClient {
    var isValid = true
    var marked = ""
    var inserted: [String] = []
    func insertText(_ text: String) { inserted.append(text); marked = "" }
    func setMarkedText(_ text: String, selection: NSRange) { marked = text }
}

@MainActor
enum PackagedInputCheck {
    static func verifyLiveAI() async throws {
        let installedTier: AiModelTier
        if LocalAIModelStorage.isInstalled(tier: .advanced) {
            installedTier = .advanced
        } else if LocalAIModelStorage.isInstalled(tier: .standard) {
            installedTier = .standard
        } else {
            throw EasySmartInputError.engine("Installed Core ML model required for live check")
        }
        guard let resources = Bundle.main.resourceURL, LocalAIWorker.shared.hasRuntime else {
            throw EasySmartInputError.engine("Core ML runtime required for live check")
        }
        LocalAIWorker.shared.selectTier(installedTier)
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent("EasySmartInputLiveAI-" + UUID().uuidString)
        defer {
            LocalAIWorker.shared.stop()
            try? FileManager.default.removeItem(at: profile)
        }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile, compact: true)
        guard var prefs = try engine.handle(.getPreferences).preferences else {
            throw EasySmartInputError.engine("Missing AI preferences")
        }
        prefs.aiCandidateRankingEnabled = true
        prefs.aiModelTier = installedTier
        _ = try engine.handle(.updatePreferences(prefs))
        let client = AILiveCheckClient()
        let coordinator = SessionCoordinator(engine: engine, client: client, canUseLocalAI: { true })
        let deadline = Date().addingTimeInterval(30)
        while !LocalAIWorker.shared.isReady, Date() < deadline {
            try await Task.sleep(nanoseconds: 30_000_000)
        }
        guard coordinator.aiStatusText == "AI 就緒" else {
            throw EasySmartInputError.engine("Core ML worker did not become ready for tier " + installedTier.rawValue)
        }
        var sawEvaluation = false
        var notice: AiSelectionNotice?
        var sawTailDecision = false
        coordinator.onPresentationChange = { response in
            if coordinator.aiStatusText == "AI 判斷中" { sawEvaluation = true }
            if let selection = response.aiSelectionNotice {
                notice = selection
                if NSMaxRange(selection.range) == response.preedit.utf16.count { sawTailDecision = true }
            }
        }
        defer { coordinator.onPresentationChange = nil }
        for key in "ji3y94g4u h4" {
            _ = coordinator.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
        }
        let decisionDeadline = Date().addingTimeInterval(3)
        while !sawTailDecision, Date() < decisionDeadline {
            try await Task.sleep(nanoseconds: 20_000_000)
        }
        guard sawEvaluation, sawTailDecision, let notice, notice.matches(client.marked) else {
            throw EasySmartInputError.engine("No visible AI decision event from live session")
        }
        coordinator.cancel()
        for key in "gj bj45j/ jo4fm,4bp42k7jp6y4" {
            _ = coordinator.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
        }
        let correctionDeadline = Date().addingTimeInterval(3)
        while client.marked != "輸入中未確認的文字", Date() < correctionDeadline {
            try await Task.sleep(nanoseconds: 20_000_000)
        }
        guard client.marked == "輸入中未確認的文字" else {
            throw EasySmartInputError.engine("Backward review failed: " + client.marked)
        }
        print("Core ML backward review passed: " + client.marked)
        // Recreate a returning user's history in the disposable profile.
        coordinator.cancel()
        for word in ["衛", "未", "未"] {
            for key in "jo4" { _ = try engine.handle(.key(.character, text: String(key))) }
            let menu = try engine.handle(.key(.down))
            guard let index = menu.candidates.firstIndex(where: { $0.text == word }) else {
                throw EasySmartInputError.engine("Missing homophone " + word)
            }
            _ = try engine.handle(.selectCandidate(index))
            _ = try engine.handle(.reset)
        }
        for key in "gj bj45j/ jo4fm,4bp42k7jp6y4cjo4y42j/4q042j04" {
            _ = coordinator.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
        }
        let expected = "輸入中未確認的文字會自動判斷"
        let deadlineForSentence = Date().addingTimeInterval(3)
        while client.marked != expected, Date() < deadlineForSentence {
            try await Task.sleep(nanoseconds: 20_000_000)
        }
        try await Task.sleep(nanoseconds: 300_000_000)
        guard client.marked == expected else {
            throw EasySmartInputError.engine("Learned homophone review failed: " + client.marked)
        }
        print("Core ML learned homophones passed: " + client.marked)
        // 驗證智慧標點＋Core ML 雙任務：無連接詞複句自動補逗號與句號，名詞標題保持原文不誤補
        coordinator.cancel()
        prefs.punctuationWidth = .smart
        _ = coordinator.handle(.updatePreferences(prefs))
        for key in "ji3rup wu0 cp3a;6j032u03y94cjo6su3" {
            _ = coordinator.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
        }
        try await Task.sleep(nanoseconds: 150_000_000)
        _ = coordinator.handle(.key(.enter))
        guard client.inserted.last == "我今天很忙，晚點再回你。" else {
            throw EasySmartInputError.engine("AI smart punctuation failed: " + (client.inserted.last ?? "<nil>"))
        }
        for key in "vu4wj/3hk4g4ru4cj84" {
            _ = coordinator.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
        }
        _ = coordinator.handle(.key(.enter))
        guard client.inserted.last == "系統測試計畫" else {
            throw EasySmartInputError.engine("Noun phrase falsely punctuated: " + (client.inserted.last ?? "<nil>"))
        }
        print("Core ML smart punctuation (\(installedTier.displayName)) passed: " + client.inserted.suffix(2).joined(separator: " / "))
        print("Live Core ML status: ready → evaluating → " + notice.kind.rawValue + " (tail checked)")
    }

    static func run() throws {
        guard let resources = Bundle.main.resourceURL else {
            throw EasySmartInputError.engine("Missing packaged resources")
        }
        let profile = FileManager.default.temporaryDirectory
            .appendingPathComponent("EasySmartInputPackageCheck-" + UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: profile) }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
        guard !DomainPack.load(from: resources).isEmpty else {
            throw EasySmartInputError.engine("Missing domain catalog")
        }
        guard var settings = try engine.handle(.getPreferences).preferences else {
            throw EasySmartInputError.engine("Missing preferences")
        }
        settings.financeTerms = true
        _ = try engine.handle(.updatePreferences(settings))
        for key in "ej3xu4" { _ = try engine.handle(.key(.character, text: String(key))) }
        guard try engine.handle(.key(.down)).candidates.first?.menuTitle == "股利" else {
            throw EasySmartInputError.engine("Bundled domain dictionary unavailable")
        }
        _ = try engine.handle(.reset)
        _ = try engine.handle(.upsertUserPhrase(UserPhrase(reading: "ㄋㄧˇ-ㄏㄠˇ", text: "星河")))
        for key in "su3cl3" { _ = try engine.handle(.key(.character, text: String(key))) }
        guard try engine.handle(.key(.enter)).commitText == "星河" else {
            throw EasySmartInputError.engine("Packaged custom Chinese phrase failed")
        }
        _ = try engine.handle(.removeUserPhrase(UserPhrase(reading: "ㄋㄧˇ ㄏㄠˇ", text: "星河")))
        settings.financeTerms = false
        _ = try engine.handle(.updatePreferences(settings))
        for (keys, expected) in [
            ("ru03gl3errorz8 g/ ", "減少error發生"),
            ("scripty xul4ru86", "script資料夾"),
            ("englishu h4", "english一次"),
            ("englishsu3cl3", "english你好"),
            ("g3m/4Pythonru03gl3APIz8 g/ ", "使用Python減少API發生"),
            ("g3m/4unknownwordz8 g/ ", "使用unknownword發生"),
            ("5j/ jp6english", "中文english"),
            ("ej/43vu;4", "共3項"),
            ("ej/412.5vu;4", "共12.5項")
        ] {
            _ = try engine.handle(.reset)
            for key in keys {
                let event: InputEvent = key == " " ? .key(.space) : .key(.character, text: String(key))
                let response = try engine.handle(event)
                guard response.commitText == nil, response.error == nil else {
                    throw EasySmartInputError.engine("Premature commit during mixed composition")
                }
            }
            let final = try engine.handle(.key(.enter))
            guard final.commitText == expected, final.preedit.isEmpty else {
                throw EasySmartInputError.engine("Incorrect mixed-input result from packaged engine")
            }
        }
        for (keys, expected) in [("su3cl3", "你"), ("ej/412vu;4", "共12"), ("APIsu3cl3", "API你")] {
            _ = try engine.handle(.reset)
            for key in keys {
                _ = try engine.handle(.key(.character, text: String(key)))
            }
            let result = try engine.handle(.key(.backspace))
            guard result.preedit == expected, result.commitText == nil else {
                throw EasySmartInputError.engine("Incorrect character deletion from packaged engine")
            }
        }
        _ = try engine.handle(.reset)
        for key in "su3cl3su3cl3su3cl3" {
            _ = try engine.handle(.key(.character, text: String(key)))
        }
        let choices = try engine.handle(.key(.down))
        guard let index = choices.candidates.firstIndex(where: { $0.menuTitle == "妳好" }),
              choices.candidates.filter({ $0.kind == "chinese" }).allSatisfy({ $0.menuTitle.count <= 2 }),
              choices.candidates.contains(where: { $0.kind == "chinese" && $0.menuTitle.count == 1 }) else {
            throw EasySmartInputError.engine("Incorrect word-level candidate labels")
        }
        let selection = try engine.handle(.selectCandidate(index))
        guard selection.commitText == nil, selection.preedit == "你好你好妳好",
              try engine.handle(.key(.enter)).commitText == "你好你好妳好" else {
            throw EasySmartInputError.engine("Selecting a word changed the completed prefix")
        }
        _ = try engine.handle(.reset)
        for key in "g3m/4APIsu3cl3" {
            _ = try engine.handle(.key(.character, text: String(key)))
        }
        let tail = try engine.handle(.key(.left))
        guard tail.commitText == nil, tail.selectionUtf16.location == 6, tail.selectionUtf16.length == 1 else {
            throw EasySmartInputError.engine("First Left did not highlight the last character")
        }
        for key in [InputKey.up, .down] {
            let menu = try engine.handle(.key(key))
            guard menu.candidatesVisible, menu.selectedIndex == 0 else {
                throw EasySmartInputError.engine("Candidate menu did not open on the first page")
            }
            _ = try engine.handle(.key(.escape))
        }
        let moved = try engine.handle(.key(.left))
        guard moved.commitText == nil, moved.selectionUtf16.location == 5, moved.selectionUtf16.length == 1 else {
            throw EasySmartInputError.engine("Could not move to middle of mixed composition")
        }
        let middle = try engine.handle(.key(.down))
        guard let index = middle.candidates.firstIndex(where: { $0.menuTitle == "妳" && $0.text == "使用API妳好" }) else {
            throw EasySmartInputError.engine("Could not select the middle character")
        }
        let applied = try engine.handle(.selectCandidate(index))
        guard applied.preedit == "使用API妳好", applied.commitText == nil else {
            throw EasySmartInputError.engine("Middle candidate prematurely committed")
        }
        let committed = try engine.handle(.key(.enter))
        guard committed.commitText == "使用API妳好" else {
            throw EasySmartInputError.engine("Middle candidate did not survive confirmation")
        }
    }
}
