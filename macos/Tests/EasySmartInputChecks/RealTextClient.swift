import AppKit
import EasySmartInputBridge

/// Uses NSTextView's real selection/marked-text behavior, including replacement.
@MainActor
final class RealTextClient: TextClient {
    let view = NSTextView(frame: NSRect(x: 0, y: 0, width: 400, height: 200))
    var isValid = true
    init() {
        view.string = "keep selected text"
        view.setSelectedRange(NSRange(location: 5, length: 8))
    }
    func insertText(_ text: String) {
        view.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }
    func setMarkedText(_ text: String, selection: NSRange) {
        view.setMarkedText(text, selectedRange: selection, replacementRange: NSRange(location: NSNotFound, length: 0))
    }
}
