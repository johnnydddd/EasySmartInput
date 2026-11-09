import Foundation
import Combine

@MainActor
public final class SettingsModel: ObservableObject {
    @Published public var terms: [String] = []
    @Published public var input = ""
    @Published public var error: String?
    @Published public var preferences = InputPreferences()
    @Published public var snippets: [TextSnippet] = []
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
        savePreferences { $0.punctuationWidth = width }
    }
    public func setSnippetsEnabled(_ enabled: Bool) {
        savePreferences { $0.snippetsEnabled = enabled }
    }
    private func savePreferences(_ edit: (inout InputPreferences) -> Void) {
        do {
            let current = try engine.handle(.getSettings)
            guard var value = current.preferences else { error = current.error ?? "無法讀取設定"; return }
            edit(&value)
            let response = try engine.handle(.updatePreferences(value))
            if let saved = response.preferences { preferences = saved }
            error = response.error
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
}

