import AppKit

public extension Notification.Name {
    static let easySmartInputPreferencesDidChange = Notification.Name("EasySmartInput.preferencesDidChange")
}

@MainActor
public enum ShortcutRecordingState {
    private static var sessions = 0
    public static var isRecording: Bool { sessions > 0 }
    public static func begin() { sessions += 1 }
    public static func end() { sessions = max(0, sessions - 1) }
}

public enum ShortcutAction: String, CaseIterable, Identifiable {
    case toggleInputMode = "toggle_input_mode"
    case togglePunctuationWidth = "toggle_punctuation_width"
    case openSettings = "open_settings"
    case toggleSnippets = "toggle_snippets"
    public var id: String { rawValue }
    public var title: String {
        switch self {
        case .toggleInputMode: return "切換中英模式"
        case .togglePunctuationWidth: return "切換標點全半形"
        case .openSettings: return "開啟設定"
        case .toggleSnippets: return "開關快捷片語提示"
        }
    }
}

public struct ShortcutBinding: Codable, Equatable, Hashable, Sendable {
    public var keyCode: UInt16
    public var command: Bool, control: Bool, option: Bool, shift: Bool
    public init(keyCode: UInt16, command: Bool = false, control: Bool = false, option: Bool = false, shift: Bool = false) {
        self.keyCode = keyCode; self.command = command; self.control = control; self.option = option; self.shift = shift
    }
    public init(event: NSEvent) {
        self.init(keyCode: event.keyCode, command: event.modifierFlags.contains(.command),
                  control: event.modifierFlags.contains(.control), option: event.modifierFlags.contains(.option),
                  shift: event.modifierFlags.contains(.shift))
    }
    public var validationError: String? {
        guard option && (control || command), InputEventMapper.keyLabel(for: keyCode) != nil else {
            return "請使用 Option 加 Control 或 Command，搭配英數或符號鍵"
        }
        return nil
    }
    public var displayString: String {
        (control ? "⌃" : "") + (option ? "⌥" : "") + (shift ? "⇧" : "") + (command ? "⌘" : "")
            + (InputEventMapper.keyLabel(for: keyCode) ?? "?")
    }
    public func matches(_ event: NSEvent) -> Bool {
        event.type == .keyDown && validationError == nil && self == ShortcutBinding(event: event)
    }
}

public struct ShortcutPreferences: Codable, Equatable, Sendable {
    public var toggleInputMode: ShortcutBinding?
    public var togglePunctuationWidth: ShortcutBinding?
    public var openSettings: ShortcutBinding?
    public var toggleSnippets: ShortcutBinding?
    public init() {}
    public func binding(for action: ShortcutAction) -> ShortcutBinding? {
        switch action {
        case .toggleInputMode: return toggleInputMode
        case .togglePunctuationWidth: return togglePunctuationWidth
        case .openSettings: return openSettings
        case .toggleSnippets: return toggleSnippets
        }
    }
    public mutating func set(_ binding: ShortcutBinding?, for action: ShortcutAction) {
        switch action {
        case .toggleInputMode: toggleInputMode = binding
        case .togglePunctuationWidth: togglePunctuationWidth = binding
        case .openSettings: openSettings = binding
        case .toggleSnippets: toggleSnippets = binding
        }
    }
    public var validationError: String? {
        var seen = Set<ShortcutBinding>()
        for action in ShortcutAction.allCases {
            guard let binding = binding(for: action) else { continue }
            if let error = binding.validationError { return error }
            if !seen.insert(binding).inserted { return "同一組快捷鍵不能指定多個動作" }
        }
        return nil
    }
    public func action(matching event: NSEvent) -> ShortcutAction? {
        ShortcutAction.allCases.first { binding(for: $0)?.matches(event) == true }
    }
}
