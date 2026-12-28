import AppKit
import EasySmartInputBridge

/// Both native entry points share the same focus and panel priority rules.
@MainActor
final class CompositionPanels {
    private let candidates = CandidatePanel()
    private let snippet = SnippetPanel()
    private let status = ModeStatusPanel()
    private let aiHint = AISelectionHintPanel()
    var onSelectCandidate: ((Int) -> Void)? {
        didSet { candidates.onSelect = onSelectCandidate }
    }
    var onConfirmSnippet: ((String) -> Void)? {
        didSet { snippet.onConfirm = onConfirmSnippet }
    }
    var onHighlightCandidate: ((Int) -> Void)? {
        didSet { candidates.onHighlight = onHighlightCandidate }
    }
    var onPinCandidate: ((PinnedCandidate, Bool) -> String?)? {
        didSet { candidates.onPin = onPinCandidate }
    }
    func showStatus(mode: InputMode, preferences: InputPreferences, visibleFrame: NSRect) {
        status.show(mode: mode, preferences: preferences, visibleFrame: visibleFrame)
    }
    func showSecureInputWarning(_ text: String, visibleFrame: NSRect) {
        status.showWarning(text, visibleFrame: visibleFrame, durationMs: 3500)
    }
    func hideSecureInputWarning() { status.hideWarning() }
    func hideAIStatus() { aiHint.hide() }
    func showAIStatus(_ text: String, anchor: NSRect, visibleFrame: NSRect) {
        aiHint.updateStatus(text, anchor: anchor, screen: visibleFrame)
    }
    func showAISelection(_ notice: AiSelectionNotice, anchor: NSRect, visibleFrame: NSRect, isTail: Bool) {
        aiHint.show(notice, anchor: anchor, screen: visibleFrame, isTail: isTail)
    }
    func update(_ response: EngineResponse, caretRect: NSRect, visibleFrame: NSRect) {
        aiHint.retainIfValid(response)
        if response.preferences?.showModeHint == false { status.hideModeHint() }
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
    func hide() { candidates.hide(); snippet.hide(); status.hide(); hideAIStatus() }
}
