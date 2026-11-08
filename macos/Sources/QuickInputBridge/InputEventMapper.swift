import AppKit

public enum InputEventMapper {
    public static func convert(_ event: NSEvent) -> InputEvent? {
        guard event.type == .keyDown else { return nil }
        let key: InputKey
        switch event.keyCode {
        case 36, 76: key = .enter
        case 48: key = .tab
        case 49: key = .space
        case 51: key = .backspace
        case 53: key = .escape
        case 123: key = .left
        case 124: key = .right
        case 125: key = .down
        case 126: key = .up
        default: key = .character
        }
        let flags = event.modifierFlags
        return .key(key, text: event.characters ?? "",
            modifiers: .init(shift: flags.contains(.shift), command: flags.contains(.command),
                             control: flags.contains(.control), option: flags.contains(.option)))
    }
}
