import AppKit
import QuickInputBridge

/// Both native entry points share the same focus and panel priority rules.
@MainActor
final class CompositionPanels {
    private let candidates = CandidatePanel()
    private let snippet = SnippetPanel()
    var onSelectCandidate: ((Int) -> Void)? {
        didSet { candidates.onSelect = onSelectCandidate }
    }
    var onConfirmSnippet: ((String) -> Void)? {
        didSet { snippet.onConfirm = onConfirmSnippet }
    }
    func update(_ response: EngineResponse, caretRect: NSRect, visibleFrame: NSRect) {
        if let suggestion = response.snippetSuggestion {
            candidates.hide()
            snippet.update(suggestion, caretRect: caretRect, visibleFrame: visibleFrame)
        } else {
            snippet.hide()
            if response.candidatesVisible {
                candidates.update(candidates: response.candidates, selectedIndex: response.selectedIndex,
                    caretRect: caretRect, visibleFrame: visibleFrame)
            } else { candidates.hide() }
        }
    }
    func hide() { candidates.hide(); snippet.hide() }
}
