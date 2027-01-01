import Foundation
import Combine

@MainActor
public final class SettingsModel: ObservableObject {
    @Published public var terms: [String] = []
    @Published public var input = ""
    @Published public var error: String?
    @Published public var preferences = InputPreferences()
    @Published public var snippets: [TextSnippet] = []
    @Published public var pinnedCandidates: [PinnedCandidate] = []
    @Published public var notice: String?
    @Published public private(set) var userPhrases: [UserPhrase] = []
    @Published public var userPhraseText = "" { didSet { handleUserPhraseTextChange() } }
    @Published public var userPhraseReading = "" { didSet { handleUserPhraseReadingChange() } }
    @Published public private(set) var userPhraseValidation: String?
    @Published public private(set) var editingUserPhrase: UserPhrase?
    // 追蹤最近一次由系統自動帶入的注音，避免覆蓋使用者手動修改的破音字讀音
    private var autoFilledUserPhraseReading: String?
    private var suppressUserPhraseSync = false
    @Published public var snippetTrigger = ""
    @Published public var snippetExpansion = ""
    @Published public private(set) var editingTrigger: String?
    private let engine: EngineSession
    public init(engine: EngineSession) { self.engine = engine; reload() }
    public func reload() {
        do {
            let response = try engine.handle(.getSettings)
            terms = response.englishTerms ?? []
            preferences = response.preferences ?? .init()
            snippets = response.snippets ?? []
            pinnedCandidates = response.pinnedCandidates ?? []
            userPhrases = response.userPhrases ?? []
            error = response.error
        } catch { self.error = error.localizedDescription }
    }
    public func add() {
        do {
            let response = try engine.handle(.addEnglishTerm(input))
            guard let terms = response.englishTerms else {
                error = response.error ?? "無法新增詞彙"
                return
            }
            self.terms = terms
            error = response.error
            input = ""
        } catch { self.error = error.localizedDescription }
    }
    public func remove(_ term: String) {
        do {
            let response = try engine.handle(.removeEnglishTerm(term))
            guard let terms = response.englishTerms else {
                error = response.error ?? "無法刪除詞彙"
                return
            }
            self.terms = terms
            error = response.error
        } catch { self.error = error.localizedDescription }
    }
    public func setPunctuationWidth(_ width: PunctuationWidth) {
        editPreferences { $0.punctuationWidth = width }
    }
    public func setSnippetsEnabled(_ enabled: Bool) {
        editPreferences { $0.snippetsEnabled = enabled }
    }
    public func setAIEnabled(_ enabled: Bool) {
        editPreferences { $0.aiCandidateRankingEnabled = enabled }
        if preferences.aiCandidateRankingEnabled == enabled {
            LocalAIModelManager.shared.selectTier(preferences.aiModelTier, enabled: enabled, autoDownload: enabled)
        }
    }

    public func setAIModelTier(_ tier: AiModelTier) {
        editPreferences { $0.aiModelTier = tier }
        if preferences.aiModelTier == tier {
            // 切換等級時僅切換狀態與載入已安裝模型，讓使用者主動點擊「下載模型」
            LocalAIModelManager.shared.selectTier(tier, enabled: preferences.aiCandidateRankingEnabled, autoDownload: false)
        }
    }

    public func downloadAIModel() {
        LocalAIModelManager.shared.download(for: preferences.aiModelTier)
    }

    public func importAIModel(from url: URL) async {
        do {
            error = nil
            notice = nil
            try await LocalAIModelManager.shared.importArchive(
                from: url,
                for: preferences.aiModelTier,
                autoWarm: preferences.aiCandidateRankingEnabled
            )
            notice = "已匯入並驗證\(preferences.aiModelTier.displayName)模型：" + url.lastPathComponent
        } catch {
            self.error = error.localizedDescription
        }
    }

    public func removeAIModel() {
        let tier = preferences.aiModelTier
        if LocalAIModelManager.shared.activeTier == tier {
            setAIEnabled(false)
        }
        LocalAIModelManager.shared.removeModel(for: tier)
    }

    public func editPreferences(_ edit: (inout InputPreferences) -> Void) {
        do {
            let current = try engine.handle(.getSettings)
            guard var value = current.preferences else { error = current.error ?? "無法讀取設定"; return }
            edit(&value)
            if let message = value.validationError { error = message; return }
            let response = try engine.handle(.updatePreferences(value))
            if let saved = response.preferences { preferences = saved }
            error = response.error
            if response.snippets != nil {
                NotificationCenter.default.post(name: .easySmartInputPreferencesDidChange, object: nil)
            }
        } catch { self.error = error.localizedDescription }
    }
    private func handleUserPhraseTextChange() {
        guard !suppressUserPhraseSync else { return }
        let canAutoFill = userPhraseReading.isEmpty || userPhraseReading == autoFilledUserPhraseReading
        if canAutoFill {
            if userPhraseText.isEmpty {
                setAutoFilledUserPhraseReading("")
                autoFilledUserPhraseReading = nil
            } else if let suggested = try? engine.handle(.suggestUserPhraseReading(userPhraseText)).suggestedReading {
                autoFilledUserPhraseReading = suggested
                setAutoFilledUserPhraseReading(suggested)
            }
        }
        validateUserPhrase()
    }

    private func handleUserPhraseReadingChange() {
        guard !suppressUserPhraseSync else { return }
        if userPhraseReading != autoFilledUserPhraseReading {
            autoFilledUserPhraseReading = nil
        }
        validateUserPhrase()
    }

    private func setAutoFilledUserPhraseReading(_ value: String) {
        guard userPhraseReading != value else { return }
        suppressUserPhraseSync = true
        userPhraseReading = value
        suppressUserPhraseSync = false
    }

    private func validateUserPhrase() {
        guard !userPhraseText.isEmpty, !userPhraseReading.isEmpty else {
            userPhraseValidation = nil
            return
        }
        let phrase = UserPhrase(reading: userPhraseReading, text: userPhraseText)
        do {
            userPhraseValidation = try engine.handle(.validateUserPhrase(phrase)).error
        } catch {
            userPhraseValidation = error.localizedDescription
        }
    }

    public func editUserPhrase(_ phrase: UserPhrase) {
        suppressUserPhraseSync = true
        editingUserPhrase = phrase
        autoFilledUserPhraseReading = nil
        userPhraseText = phrase.text
        userPhraseReading = phrase.reading
        suppressUserPhraseSync = false
        validateUserPhrase()
        error = nil
    }

    public func clearUserPhraseEditor() {
        suppressUserPhraseSync = true
        editingUserPhrase = nil
        autoFilledUserPhraseReading = nil
        userPhraseText = ""
        userPhraseReading = ""
        suppressUserPhraseSync = false
        userPhraseValidation = nil
    }

    public func saveUserPhrase() {
        do {
            let phrase = UserPhrase(reading: userPhraseReading, text: userPhraseText)
            let response = try engine.handle(.upsertUserPhrase(phrase, replacing: editingUserPhrase))
            guard let saved = response.userPhrases else {
                error = response.error ?? "無法儲存中文詞彙"
                return
            }
            userPhrases = saved
            error = response.error
            clearUserPhraseEditor()
        } catch { self.error = error.localizedDescription }
    }

    public func removeUserPhrase(_ phrase: UserPhrase) {
        do {
            let response = try engine.handle(.removeUserPhrase(phrase))
            guard let saved = response.userPhrases else {
                error = response.error ?? "無法刪除中文詞彙"
                return
            }
            userPhrases = saved
            error = response.error
            if editingUserPhrase == phrase { clearUserPhraseEditor() }
        } catch { self.error = error.localizedDescription }
    }
    public func editSnippet(_ snippet: TextSnippet) {
        editingTrigger = snippet.trigger
        snippetTrigger = snippet.trigger; snippetExpansion = snippet.expansion
    }
    public func clearSnippetEditor() {
        editingTrigger = nil; snippetTrigger = ""; snippetExpansion = ""
    }
    public func saveSnippet() {
        do {
            let value = TextSnippet(trigger: editingTrigger ?? snippetTrigger, expansion: snippetExpansion)
            let response = try engine.handle(.upsertSnippet(value))
            guard let saved = response.snippets else { error = response.error ?? "無法儲存快捷片語"; return }
            snippets = saved; error = response.error
            clearSnippetEditor()
        } catch { self.error = error.localizedDescription }
    }
    public func removeSnippet(_ trigger: String) {
        do {
            let response = try engine.handle(.removeSnippet(trigger))
            guard let saved = response.snippets else { error = response.error ?? "無法刪除快捷片語"; return }
            snippets = saved; error = response.error
            if editingTrigger == trigger { clearSnippetEditor() }
        } catch { self.error = error.localizedDescription }
    }
    public func setShortcut(_ binding: ShortcutBinding?, for action: ShortcutAction) {
        editPreferences { $0.shortcuts.set(binding, for: action) }
    }
    public func removePin(_ pin: PinnedCandidate) {
        do {
            let response = try engine.handle(.setPinnedCandidate(pin, pinned: false))
            guard let pins = response.pinnedCandidates else { error = response.error ?? "無法移除置頂詞"; return }
            pinnedCandidates = pins
            error = response.error
        } catch { self.error = error.localizedDescription }
    }
    public func exportBackup(to url: URL) {
        do {
            guard url.isFileURL else { throw EasySmartInputError.engine("請選擇本機備份檔案位置") }
            let response = try engine.handle(.getBackup)
            guard let document = response.backup else { throw EasySmartInputError.engine(response.error ?? "無法建立備份") }
            try document.encodedData().write(to: url, options: .atomic)
            error = response.error
            notice = "已匯出備份：" + url.lastPathComponent
        } catch { self.error = error.localizedDescription; notice = nil }
    }
    public func importBackup(from url: URL) {
        do {
            _ = try BackupDocument.read(from: url)
            let response = try engine.handle(.importBackup(url.path))
            guard let prefs = response.preferences, let terms = response.englishTerms,
                  let snippets = response.snippets, let pins = response.pinnedCandidates else {
                throw EasySmartInputError.engine(response.error ?? "無法還原備份")
            }
            self.preferences = prefs; self.terms = terms; self.snippets = snippets; pinnedCandidates = pins
            error = response.error
            userPhrases = response.userPhrases ?? []
            clearUserPhraseEditor()
            clearSnippetEditor()
            notice = "已還原備份：" + url.lastPathComponent
            NotificationCenter.default.post(name: .easySmartInputPreferencesDidChange, object: nil)
        } catch { self.error = error.localizedDescription; notice = nil }
    }
}

