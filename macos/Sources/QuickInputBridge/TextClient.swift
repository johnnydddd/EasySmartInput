import AppKit
import Foundation

@MainActor
public protocol TextClient: AnyObject {
    var isValid: Bool { get }
    func insertText(_ text: String)
    func setMarkedText(_ text: String, selection: NSRange)
}

// IMK hosts do not consistently draw a zero-width caret inside marked text.
// Send explicit styling as well as the UTF-16 selection range.
@MainActor
public func styledMarkedText(_ text: String, selection: NSRange) -> Any {
    let length = text.utf16.count
    guard selection.length > 0, selection.location <= length,
          selection.length <= length - selection.location else { return text }
    let marked = NSMutableAttributedString(string: text, attributes: [
        .underlineStyle: NSUnderlineStyle.single.rawValue
    ])
    marked.addAttributes([
        .backgroundColor: NSColor.selectedTextBackgroundColor,
        .foregroundColor: NSColor.selectedTextColor,
        .underlineStyle: NSUnderlineStyle.thick.rawValue
    ], range: selection)
    return marked
}
