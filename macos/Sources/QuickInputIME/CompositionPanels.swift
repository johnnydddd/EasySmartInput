import AppKit
import QuickInputBridge

/// Both native entry points share the same focus and panel priority rules.
@MainActor
final class CompositionPanels {
    private let candidates = CandidatePanel()
    private let snippet = SnippetPanel()
    private let status = ModeStatusPanel()
    var onSelectCandidate: ((Int) -> Void)? {
        didSet { candidates.onSelect = onSelectCandidate }
    }
    var onConfirmSnippet: ((String) -> Void)? {
        didSet { snippet.onConfirm = onConfirmSnippet }
    }
    var onHighlightCandidate: ((Int) -> Void)? {
        didSet { candidates.onHighlight = onHighlightCandidate }
    }
    var onPinCandidate: ((PinnedCandidate, Bool) -> Void)? {
        didSet { candidates.onPin = onPinCandidate }
    }
    func showStatus(mode: InputMode, preferences: InputPreferences, visibleFrame: NSRect) {
        status.show(mode: mode, preferences: preferences, visibleFrame: visibleFrame)
    }
    func update(_ response: EngineResponse, caretRect: NSRect, visibleFrame: NSRect) {
        if response.preferences?.showModeHint == false { status.hide() }
        if let suggestion = response.snippetSuggestion {
            candidates.hide()
            snippet.update(suggestion, caretRect: caretRect, visibleFrame: visibleFrame)
        } else {
            snippet.hide()
            if response.candidatesVisible {
                candidates.update(response, caretRect: caretRect, visibleFrame: visibleFrame)
            } else { candidates.hide() }
        }
    }
    func hide() { candidates.hide(); snippet.hide(); status.hide() }
}
