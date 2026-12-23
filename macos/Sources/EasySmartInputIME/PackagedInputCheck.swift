import Foundation
import EasySmartInputBridge

@MainActor
private final class AILiveCheckClient: TextClient {
    var isValid = true
    var marked = ""
    func insertText(_ text: String) { marked = "" }
    func setMarkedText(_ text: String, selection: NSRange) { marked = text }
}

@MainActor
enum PackagedInputCheck {
    static func verifyLiveAI() async throws {
        guard let resources = Bundle.main.resourceURL, LocalAIWorker.shared.isAvailable else {
            throw EasySmartInputError.engine("Installed AI model required for live check")
        }
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent("EasySmartInputLiveAI-" + UUID().uuidString)
        defer {
            LocalAIWorker.shared.stop()
            try? FileManager.default.removeItem(at: profile)
        }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
        guard var prefs = try engine.handle(.getPreferences).preferences else {
            throw EasySmartInputError.engine("Missing AI preferences")
        }
        prefs.aiCandidateRankingEnabled = true
        _ = try engine.handle(.updatePreferences(prefs))
        let client = AILiveCheckClient()
        let coordinator = SessionCoordinator(engine: engine, client: client)
        coordinator.canUseLocalAI = { true }
        let deadline = Date().addingTimeInterval(30)
        while !LocalAIWorker.shared.isReady, Date() < deadline {
            try await Task.sleep(nanoseconds: 30_000_000)
        }
        guard coordinator.aiStatusText == "AI 就緒" else {
            throw EasySmartInputError.engine("Metal worker did not become ready")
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
        print("Live Metal AI status: ready → evaluating → " + notice.kind.rawValue + " (tail checked)")
    }

    static func run() throws {
        guard let resources = Bundle.main.resourceURL else {
            throw EasySmartInputError.engine("Missing packaged resources")
        }
        let profile = FileManager.default.temporaryDirectory
            .appendingPathComponent("EasySmartInputPackageCheck-" + UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: profile) }
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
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
        // A developer can explicitly supply a verified downloaded model for
        // the Metal smoke test without adding weights to the app bundle.
        let localAI = resources.appendingPathComponent("LocalAI")
        let helper = localAI.appendingPathComponent("EasySmartInputAI/EasySmartInputAI")
        guard !FileManager.default.fileExists(atPath: localAI.appendingPathComponent("Model").path) else {
            throw EasySmartInputError.engine("Model weights must not be bundled")
        }
        if FileManager.default.isExecutableFile(atPath: helper.path),
           let modelPath = ProcessInfo.processInfo.environment["EASYSMARTINPUT_CHECK_MODEL"] {
            _ = try engine.handle(.reset)
            guard var preferences = try engine.handle(.getPreferences).preferences else {
                throw EasySmartInputError.engine("AI preferences unavailable")
            }
            preferences.aiCandidateRankingEnabled = true
            _ = try engine.handle(.updatePreferences(preferences))
            for key in "ji3y94g4u h4" {
                _ = try engine.handle(key == " " ? .key(.space) : .key(.character, text: String(key)))
            }
            guard let snapshot = try engine.handle(.getAiRequest).aiRankingRequest else {
                throw EasySmartInputError.engine("No contextual homophone request")
            }
            let process = Process()
            let input = Pipe(), output = Pipe()
            process.executableURL = helper
            process.arguments = [modelPath]
            process.standardInput = input
            process.standardOutput = output
            process.standardError = FileHandle.nullDevice
            try process.run()
            var data = try JSONEncoder().encode(snapshot)
            data.append(10)
            try input.fileHandleForWriting.write(contentsOf: data)
            try input.fileHandleForWriting.close()
            let responseData = output.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            let lines = responseData.split(separator: 10)
            guard process.terminationStatus == 0, lines.count == 2,
                  let ready = try JSONSerialization.jsonObject(with: Data(lines[0])) as? [String: Any],
                  ready["provider"] as? String == "CandleMetal",
                  ready["model"] as? String == "ckiplab/bert-base-chinese" else {
                throw EasySmartInputError.engine("Packaged model did not provide Metal inference")
            }
            let result = try JSONDecoder().decode(AiRankingResult.self, from: Data(lines[1]))
            let corrected = try engine.handle(.applyAiRanking(result))
            guard corrected.commitText == nil,
                  let notice = corrected.aiSelectionNotice, notice.matches(corrected.preedit),
                  try engine.handle(.key(.enter)).commitText == corrected.preedit else {
                throw EasySmartInputError.engine("Metal contextual correction failed")
            }
        }
    }
}
