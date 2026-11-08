import Foundation

@MainActor
public protocol TextClient: AnyObject {
    var isValid: Bool { get }
    func insertText(_ text: String)
    func setMarkedText(_ text: String, selection: NSRange)
}
