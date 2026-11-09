import Foundation

public enum InputKey: String, Encodable {
    case character, literal, space, enter, backspace, escape, tab, left, right, up, down
}
public enum InputMode: String, Codable {
    case mixed, english
}
public struct Modifiers: Encodable {
    public var shift: Bool, command: Bool, control: Bool, option: Bool
    public init(shift: Bool = false, command: Bool = false, control: Bool = false, option: Bool = false) {
        self.shift = shift; self.command = command; self.control = control; self.option = option
    }
}
public struct InputEvent: Encodable {
    let type: String
    var key: InputKey?
    var text: String?
    var modifiers: Modifiers?
    var index: Int?
    var term: String?
    public static func key(_ key: InputKey, text: String = "", modifiers: Modifiers = .init()) -> Self {
        var e = Self(type: "key"); e.key = key; e.text = text; e.modifiers = modifiers; return e
    }
    public static let commit = Self(type: "commit")
    public static let reset = Self(type: "reset")
    public static let toggleInputMode = Self(type: "toggle_input_mode")
    public static let listEnglishTerms = Self(type: "list_english_terms")
    public static func selectCandidate(_ index: Int) -> Self { var e = Self(type: "select_candidate"); e.index = index; return e }
    public static func addEnglishTerm(_ term: String) -> Self { var e = Self(type: "add_english_term"); e.term = term; return e }
    public static func removeEnglishTerm(_ term: String) -> Self { var e = Self(type: "remove_english_term"); e.term = term; return e }
}
struct EventRequest: Encodable { let version = 1; let event: InputEvent }

public struct Candidate: Codable {
    public let text: String
    public let kind: String
}
public struct SelectionUtf16: Codable {
    public var location: Int, length: Int
    public init(location: Int, length: Int) { self.location = location; self.length = length }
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
    public var selectedIndex: Int?
    public var englishTerms: [String]?
    public var error: String?
    public static var empty: Self {
        Self(version: 1, handled: false, preedit: "", selectionUtf16: .init(location: 0, length: 0),
             candidates: [], candidatesVisible: false)
    }
    public func validate() throws {
        let range = selectionUtf16
        guard version == 1, range.location >= 0, range.length >= 0,
              range.location <= preedit.utf16.count,
              range.length <= preedit.utf16.count - range.location else {
            throw QuickInputError.engine("Invalid response version or UTF-16 range")
        }
        if let index = selectedIndex, !candidates.indices.contains(index) {
            throw QuickInputError.engine("Invalid candidate index")
        }
    }
}
public enum QuickInputError: LocalizedError {
    case engine(String)
    public var errorDescription: String? {
        switch self { case .engine(let message): return message }
    }
}
