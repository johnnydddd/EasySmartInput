import Foundation

public enum InputKey: String, Encodable, Sendable {
    case character, literal, space, enter, backspace, escape, tab, left, right, up, down
    case home, end, forwardDelete = "forward_delete"
    case pageUp = "page_up", pageDown = "page_down"
}
public enum InputMode: String, Codable, Sendable {
    case mixed, english
}
public enum PunctuationWidth: String, Codable, Sendable {
    case half, full, smart
}
public enum CandidateOrientation: String, Codable, Sendable {
    case vertical, horizontal
}

/// 本機 Core ML 模型的規模分級設定。
public enum AiModelTier: String, Codable, CaseIterable, Sendable {
    case standard
    case advanced

    public var displayName: String {
        switch self {
        case .standard: return "標準版 102M"
        case .advanced: return "進階版 325M"
        }
    }

    public var modelSummary: String {
        switch self {
        case .standard: return "MacBERT Base TW（台灣繁中雙任務 · 102M）"
        case .advanced: return "MacBERT Large TW（台灣繁中雙任務 · 325M）"
        }
    }

    public var frameworkSummary: String {
        switch self {
        case .standard: return "Core ML · INT8 雙任務（選字＋智慧標點）"
        case .advanced: return "Core ML · INT8 雙任務（選字＋智慧標點）"
        }
    }

    public var downloadSizeSummary: String {
        switch self {
        case .standard: return "約 87 MB"
        case .advanced: return "約 279 MiB"
        }
    }
}

/// Windows 切換中英混打／全英文模式的觸發鍵設定（供跨平台備份無損保留）。
public enum WindowsModeToggleKey: String, Codable, Equatable, Sendable {
    case shiftTap = "shift_tap"
    case capsLock = "caps_lock"
    case both = "both"
    case disabled = "disabled"
}

/// Windows 本機 ONNX 推論後端的運算裝置偏好（供跨平台備份無損保留）。
public enum AiExecutionProvider: String, Codable, Equatable, Sendable {
    case auto
    case directml
    case cpu
}

/// Windows 平台自訂快捷鍵（供跨平台備份無損保留）。
public struct WindowsShortcutBinding: Codable, Equatable, Hashable, Sendable {
    public var vk: UInt16
    public var ctrl: Bool
    public var alt: Bool
    public var shift: Bool

    public init(vk: UInt16, ctrl: Bool = false, alt: Bool = false, shift: Bool = false) {
        self.vk = vk
        self.ctrl = ctrl
        self.alt = alt
        self.shift = shift
    }
}

/// Windows 平台四組可自訂動作快捷鍵（供跨平台備份無損保留）。
public struct WindowsShortcutPreferences: Codable, Equatable, Sendable {
    public var toggleInputMode: WindowsShortcutBinding?
    public var togglePunctuationWidth: WindowsShortcutBinding?
    public var openSettings: WindowsShortcutBinding?
    public var toggleSnippets: WindowsShortcutBinding?

    public init(toggleInputMode: WindowsShortcutBinding? = nil,
                togglePunctuationWidth: WindowsShortcutBinding? = nil,
                openSettings: WindowsShortcutBinding? = nil,
                toggleSnippets: WindowsShortcutBinding? = nil) {
        self.toggleInputMode = toggleInputMode
        self.togglePunctuationWidth = togglePunctuationWidth
        self.openSettings = openSettings
        self.toggleSnippets = toggleSnippets
    }
}

public struct InputPreferences: Codable, Equatable, Sendable {
    public var punctuationWidth: PunctuationWidth
    public var aiCandidateRankingEnabled: Bool
    public var aiModelTier: AiModelTier
    public var aiExecutionProvider: AiExecutionProvider = .auto
    public var showAiHint: Bool
    public var emojiEnabled = true
    public var softwareTerms = false
    public var financeTerms = false
    public var medicalTerms = false
    public var legalTerms = false
    public var additionalDomains: UInt64 = 0
    public var snippetsEnabled: Bool
    public var rememberModePerApp = true
    public var showModeHint: Bool
    public var modeHintDurationMs: Int
    public var candidateFontSize: Int
    public var candidatePageSize: Int
    public var candidateOrientation: CandidateOrientation
    public var shortcuts: ShortcutPreferences
    public var windowsModeToggleKey: WindowsModeToggleKey = .shiftTap
    public var windowsShortcuts: WindowsShortcutPreferences = .init()
    public init(punctuationWidth: PunctuationWidth = .half, snippetsEnabled: Bool = true,
                showModeHint: Bool = true, modeHintDurationMs: Int = 1200,
                candidateFontSize: Int = 15, candidatePageSize: Int = 8,
                candidateOrientation: CandidateOrientation = .vertical, shortcuts: ShortcutPreferences = .init(),
                aiCandidateRankingEnabled: Bool = false, aiModelTier: AiModelTier = .standard,
                showAiHint: Bool = true,
                aiExecutionProvider: AiExecutionProvider = .auto,
                windowsModeToggleKey: WindowsModeToggleKey = .shiftTap,
                windowsShortcuts: WindowsShortcutPreferences = .init()) {
        self.punctuationWidth = punctuationWidth; self.snippetsEnabled = snippetsEnabled
        self.aiCandidateRankingEnabled = aiCandidateRankingEnabled
        self.aiModelTier = aiModelTier
        self.aiExecutionProvider = aiExecutionProvider
        self.showAiHint = showAiHint
        self.showModeHint = showModeHint; self.modeHintDurationMs = modeHintDurationMs
        self.candidateFontSize = candidateFontSize; self.candidatePageSize = candidatePageSize
        self.candidateOrientation = candidateOrientation; self.shortcuts = shortcuts
        self.windowsModeToggleKey = windowsModeToggleKey
        self.windowsShortcuts = windowsShortcuts
    }
    private enum CodingKeys: String, CodingKey {
        case emojiEnabled, softwareTerms, financeTerms, medicalTerms, legalTerms, additionalDomains
        case rememberModePerApp
        case punctuationWidth, snippetsEnabled, showModeHint, modeHintDurationMs
        case candidateFontSize, candidatePageSize, candidateOrientation, shortcuts
        case aiCandidateRankingEnabled, aiModelTier, aiExecutionProvider, showAiHint
        case windowsModeToggleKey, windowsShortcuts
    }
    public init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        let defaults = Self()
        punctuationWidth = try values.decodeIfPresent(PunctuationWidth.self, forKey: .punctuationWidth) ?? defaults.punctuationWidth
        aiCandidateRankingEnabled = try values.decodeIfPresent(Bool.self, forKey: .aiCandidateRankingEnabled) ?? false
        aiModelTier = try values.decodeIfPresent(AiModelTier.self, forKey: .aiModelTier) ?? .standard
        aiExecutionProvider = try values.decodeIfPresent(AiExecutionProvider.self, forKey: .aiExecutionProvider) ?? .auto
        showAiHint = try values.decodeIfPresent(Bool.self, forKey: .showAiHint) ?? defaults.showAiHint
        emojiEnabled = try values.decodeIfPresent(Bool.self, forKey: .emojiEnabled) ?? defaults.emojiEnabled
        softwareTerms = try values.decodeIfPresent(Bool.self, forKey: .softwareTerms) ?? defaults.softwareTerms
        financeTerms = try values.decodeIfPresent(Bool.self, forKey: .financeTerms) ?? defaults.financeTerms
        medicalTerms = try values.decodeIfPresent(Bool.self, forKey: .medicalTerms) ?? defaults.medicalTerms
        additionalDomains = try values.decodeIfPresent(UInt64.self, forKey: .additionalDomains) ?? 0
        legalTerms = try values.decodeIfPresent(Bool.self, forKey: .legalTerms) ?? defaults.legalTerms
        snippetsEnabled = try values.decodeIfPresent(Bool.self, forKey: .snippetsEnabled) ?? defaults.snippetsEnabled
        rememberModePerApp = try values.decodeIfPresent(Bool.self, forKey: .rememberModePerApp) ?? true
        showModeHint = try values.decodeIfPresent(Bool.self, forKey: .showModeHint) ?? defaults.showModeHint
        modeHintDurationMs = try values.decodeIfPresent(Int.self, forKey: .modeHintDurationMs) ?? defaults.modeHintDurationMs
        candidateFontSize = try values.decodeIfPresent(Int.self, forKey: .candidateFontSize) ?? defaults.candidateFontSize
        candidatePageSize = try values.decodeIfPresent(Int.self, forKey: .candidatePageSize) ?? defaults.candidatePageSize
        candidateOrientation = try values.decodeIfPresent(CandidateOrientation.self, forKey: .candidateOrientation) ?? defaults.candidateOrientation
        shortcuts = try values.decodeIfPresent(ShortcutPreferences.self, forKey: .shortcuts) ?? defaults.shortcuts
        windowsModeToggleKey = try values.decodeIfPresent(WindowsModeToggleKey.self, forKey: .windowsModeToggleKey) ?? .shiftTap
        windowsShortcuts = try values.decodeIfPresent(WindowsShortcutPreferences.self, forKey: .windowsShortcuts) ?? .init()
    }
    public var validationError: String? {
        guard additionalDomains >> 60 == 0 else { return "詞庫編號超出範圍" }
        guard (500...3000).contains(modeHintDurationMs), (12...32).contains(candidateFontSize),
              (3...12).contains(candidatePageSize) else { return "提示時間、候選字大小或每頁數量超出範圍" }
        return shortcuts.validationError
    }
}
public struct TextSnippet: Codable, Equatable, Identifiable {
    public var trigger: String
    public var expansion: String
    public var id: String { trigger }
    public init(trigger: String, expansion: String) { self.trigger = trigger; self.expansion = expansion }
}
public struct Modifiers: Encodable, Sendable {
    public var shift: Bool, command: Bool, control: Bool, option: Bool
    public init(shift: Bool = false, command: Bool = false, control: Bool = false, option: Bool = false) {
        self.shift = shift; self.command = command; self.control = control; self.option = option
    }
}
public struct InputEvent: Encodable, Sendable {
    let type: String
    var key: InputKey?
    var text: String?
    var modifiers: Modifiers?
    var index: Int?
    var term: String?
    var preferences: InputPreferences?
    var trigger: String?
    var expansion: String?
    var mode: InputMode?
    var previous: UserPhrase?
    var reading: String?
    var pinned: Bool?
    var path: String?
    var revision: UInt64?
    var choice: Int?
    var probability: Double?
    var margin: Double?
    var punctuated: String?
    public static func key(_ key: InputKey, text: String = "", modifiers: Modifiers = .init()) -> Self {
        var e = Self(type: "key"); e.key = key; e.text = text; e.modifiers = modifiers; return e
    }
    public static let getAiRequest = Self(type: "get_ai_request")
    public static let getAiPunctuationRequest = Self(type: "get_ai_punctuation_request")
    static func backwardReview(distance: Int) -> Self {
        var event = Self(type: "get_ai_backward_request")
        event.index = distance
        return event
    }
    public static let getAiTailRequest = Self(type: "get_ai_tail_request")
    public static func applyAiRanking(_ result: AiRankingResult) -> Self {
        var event = Self(type: "apply_ai_ranking")
        event.revision = result.revision; event.choice = result.choice
        event.probability = result.probability; event.margin = result.margin
        return event
    }
    public static func applyAiPunctuation(revision: UInt64, punctuated: String) -> Self {
        var event = Self(type: "apply_ai_punctuation")
        event.revision = revision
        event.punctuated = punctuated
        return event
    }
    var readOnly: InputEvent? {
        switch type {
        case "get_preferences", "get_settings", "get_backup", "list_english_terms", "validate_user_phrase", "suggest_user_phrase_reading": return self
        default: return nil
        }
    }
    public static let commit = Self(type: "commit")
    public static let reset = Self(type: "reset")
    public static func setInputMode(_ mode: InputMode) -> Self {
        var event = Self(type: "set_input_mode")
        event.mode = mode
        return event
    }
    public static let toggleInputMode = Self(type: "toggle_input_mode")
    public static let listEnglishTerms = Self(type: "list_english_terms")
    public static let getSettings = Self(type: "get_settings")
    public static let getPreferences = Self(type: "get_preferences")
    public static let getBackup = Self(type: "get_backup")
    public static func importBackup(_ path: String) -> Self { var e = Self(type: "import_backup"); e.path = path; return e }
    public static func setPinnedCandidate(_ candidate: PinnedCandidate, pinned: Bool) -> Self {
        var e = Self(type: "set_pinned_candidate"); e.reading = candidate.reading; e.text = candidate.text; e.pinned = pinned; return e
    }
    public static func highlightCandidate(_ index: Int) -> Self { var e = Self(type: "highlight_candidate"); e.index = index; return e }
    public static func updatePreferences(_ preferences: InputPreferences) -> Self {
        var e = Self(type: "update_preferences"); e.preferences = preferences; return e
    }
    static func validateUserPhrase(_ phrase: UserPhrase) -> Self {
        var event = Self(type: "validate_user_phrase")
        event.reading = phrase.reading
        event.text = phrase.text
        return event
    }
    static func suggestUserPhraseReading(_ text: String) -> Self {
        var event = Self(type: "suggest_user_phrase_reading")
        event.text = text
        return event
    }
    public static func upsertUserPhrase(_ phrase: UserPhrase, replacing previous: UserPhrase? = nil) -> Self {
        var event = Self(type: previous == nil ? "upsert_user_phrase" : "replace_user_phrase")
        event.reading = phrase.reading
        event.text = phrase.text
        event.previous = previous
        return event
    }
    public static func removeUserPhrase(_ phrase: UserPhrase) -> Self {
        var event = Self(type: "remove_user_phrase")
        event.reading = phrase.reading
        event.text = phrase.text
        return event
    }
    public static func upsertSnippet(_ snippet: TextSnippet) -> Self {
        var e = Self(type: "upsert_snippet"); e.trigger = snippet.trigger; e.expansion = snippet.expansion; return e
    }
    public static func removeSnippet(_ trigger: String) -> Self { var e = Self(type: "remove_snippet"); e.trigger = trigger; return e }
    public static func confirmSnippet(_ trigger: String) -> Self { var e = Self(type: "confirm_snippet"); e.trigger = trigger; return e }
    public static func selectCandidate(_ index: Int) -> Self { var e = Self(type: "select_candidate"); e.index = index; return e }
    public static func addEnglishTerm(_ term: String) -> Self { var e = Self(type: "add_english_term"); e.term = term; return e }
    public static func removeEnglishTerm(_ term: String) -> Self { var e = Self(type: "remove_english_term"); e.term = term; return e }
}
struct EventRequest: Encodable {
    let version = 1
    let event: InputEvent
    let compact: Bool
}

public struct Candidate: Codable {
    public let text: String
    public let displayText: String?
    public let kind: String
    public let isPinned: Bool
    public init(text: String, kind: String, isPinned: Bool = false, displayText: String? = nil) {
        self.text = text; self.displayText = displayText; self.kind = kind; self.isPinned = isPinned
    }
    public var menuTitle: String {
        displayText ?? text
    }
    private enum CodingKeys: String, CodingKey { case text, displayText, kind, isPinned }
    public init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        text = try values.decode(String.self, forKey: .text)
        displayText = try values.decodeIfPresent(String.self, forKey: .displayText)
        kind = try values.decode(String.self, forKey: .kind)
        isPinned = try values.decodeIfPresent(Bool.self, forKey: .isPinned) ?? false
    }
}
public struct SelectionUtf16: Codable {
    public var location: Int, length: Int
    public init(location: Int, length: Int) { self.location = location; self.length = length }
}
public enum AiSelectionKind: String, Codable {
    case selected, confirmed, retained
}
public struct AiSelectionNotice: Codable {
    public let kind: AiSelectionKind
    public let text: String
    public let rangeUtf16: SelectionUtf16
    public init(text: String, rangeUtf16: SelectionUtf16, kind: AiSelectionKind = .selected) {
        self.kind = kind
        self.text = text
        self.rangeUtf16 = rangeUtf16
    }
    public var range: NSRange {
        NSRange(location: rangeUtf16.location, length: rangeUtf16.length)
    }
    public func matches(_ preedit: String) -> Bool {
        let count = preedit.utf16.count
        guard rangeUtf16.location >= 0, rangeUtf16.location <= count,
              rangeUtf16.length > 0, rangeUtf16.length <= count - rangeUtf16.location else { return false }
        return (preedit as NSString).substring(with: range) == text
    }
}

public struct EngineResponse: Codable {
    public var version: Int
    public var inputMode: InputMode = .mixed
    public var handled: Bool
    public var commitText: String?
    public var preedit: String
    public var selectionUtf16: SelectionUtf16
    public var candidates: [Candidate]
    public var candidatesVisible: Bool
    // Presentation-only state. The Rust engine owns absolute candidate indices.
    public var expandedCandidates: Bool?
    public var candidateColumns: Int {
        expandedCandidates == true && preferences?.candidateOrientation == .vertical ? 4 : 1
    }
    public var selectedIndex: Int?
    public var englishTerms: [String]?
    public var preferences: InputPreferences?
    public var snippets: [TextSnippet]?
    public var snippetSuggestion: TextSnippet?
    public var candidateReading: String?
    public var pinnedCandidates: [PinnedCandidate]?
    public var userPhrases: [UserPhrase]?
    public var suggestedReading: String?
    public var backup: BackupDocument?
    public var error: String?
    public var aiRankingRequest: AiRankingRequest?
    public var aiPunctuationRequest: AiPunctuationRequest?
    public var aiSelectionNotice: AiSelectionNotice?
    public var shouldShowAiHint: Bool {
        preferences?.aiCandidateRankingEnabled == true && preferences?.showAiHint == true
            && inputMode == .mixed && !preedit.isEmpty && !candidatesVisible
            && snippetSuggestion == nil && commitText == nil
    }
    public static var empty: Self {
        Self(version: 1, handled: false, preedit: "", selectionUtf16: .init(location: 0, length: 0),
             candidates: [], candidatesVisible: false)
    }
    public func validate() throws {
        let range = selectionUtf16
        guard version == 1, range.location >= 0, range.length >= 0,
              range.location <= preedit.utf16.count,
              range.length <= preedit.utf16.count - range.location else {
            throw EasySmartInputError.engine("Invalid response version or UTF-16 range")
        }
        if let notice = aiSelectionNotice, !notice.matches(preedit) {
            throw EasySmartInputError.engine("Invalid AI selection notice")
        }
        if let index = selectedIndex, !candidates.indices.contains(index) {
            throw EasySmartInputError.engine("Invalid candidate index")
        }
    }
}
public enum EasySmartInputError: LocalizedError {
    case engine(String)
    public var errorDescription: String? {
        switch self { case .engine(let message): return message }
    }
}

/// 在 Swift 端二次驗證 AI 智慧標點結果，確保絕不竄改、增刪任何使用者輸入的字元。
public enum PunctuationSafety {
    private static func isHan(_ character: Character) -> Bool {
        character.unicodeScalars.allSatisfy { scalar in
            switch scalar.value {
            case 0x3400...0x4DBF, 0x4E00...0x9FFF, 0xF900...0xFAFF, 0x20000...0x323AF: return true
            default: return false
            }
        }
    }

    public static func isValidRestoration(original: String, punctuated: String) -> Bool {
        guard original != punctuated, original.count >= 4,
              let terminal = punctuated.last,
              ["。", "？", "！"].contains(terminal) else {
            return false
        }
        let body = String(punctuated.dropLast())
        if body == original { return true }
        let origChars = Array(original)
        let bodyChars = Array(body)
        var origIndex = 0
        var prevHan = false
        var inserted = 0
        var clauseLength = 0
        for ch in bodyChars {
            if origIndex < origChars.count, ch == origChars[origIndex] {
                prevHan = isHan(ch)
                origIndex += 1
                clauseLength += 1
                continue
            }
            if (ch == "，" || ch == "、"),
               prevHan,
               origIndex < origChars.count,
               isHan(origChars[origIndex]),
               clauseLength >= 2 {
                inserted += 1
                if inserted > 2 { return false }
                clauseLength = 0
                prevHan = false
                continue
            }
            return false
        }
        return origIndex == origChars.count && clauseLength >= 2
    }
}
