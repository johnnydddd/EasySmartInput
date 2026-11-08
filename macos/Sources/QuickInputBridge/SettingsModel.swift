import Foundation
import Combine

@MainActor
public final class SettingsModel: ObservableObject {
    @Published public var terms: [String] = []
    @Published public var input = ""
    @Published public var error: String?
    private let engine: EngineSession
    public init(engine: EngineSession) { self.engine = engine; reload() }
    public func reload() {
        do {
            let response = try engine.handle(.listEnglishTerms)
            terms = response.englishTerms ?? []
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
}

