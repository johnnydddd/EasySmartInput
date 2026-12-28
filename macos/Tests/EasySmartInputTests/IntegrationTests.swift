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

@Suite(.serialized)
@MainActor struct IntegrationTests {
    private let resources = URL(fileURLWithPath: #filePath)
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
}
