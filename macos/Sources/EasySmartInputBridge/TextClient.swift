import AppKit
import Foundation

@MainActor
public protocol TextClient: AnyObject {
    var isValid: Bool { get }
    func insertText(_ text: String)
    func setMarkedText(_ text: String, selection: NSRange)
}

// Use a thin underline for the composition and a thick underline for
// the current word. The host receives a caret instead of a text selection
// so its native selection background cannot paint the target blue.
@MainActor
public func styledMarkedText(_ text: String, selection: NSRange) -> Any {
    guard !text.isEmpty else { return text }
    let length = text.utf16.count
    let marked = NSMutableAttributedString(string: text, attributes: [
        .underlineStyle: NSUnderlineStyle.single.rawValue
    ])
    if selection.length > 0, selection.location >= 0, selection.location <= length,
       selection.length <= length - selection.location {
        marked.addAttribute(.underlineStyle,
            value: NSUnderlineStyle.thick.rawValue, range: selection)
    }
    return marked
}

public func markedCaretRange(_ text: String, selection: NSRange) -> NSRange {
    let length = text.utf16.count
    guard selection.location >= 0, selection.location <= length,
          selection.length >= 0, selection.length <= length - selection.location else {
        return NSRange(location: length, length: 0)
    }
    return NSRange(location: selection.location + selection.length, length: 0)
}
