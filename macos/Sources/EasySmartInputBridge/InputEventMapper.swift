import AppKit

public enum InputEventMapper {
    public static func convert(_ event: NSEvent) -> InputEvent? {
        if event.type == .flagsChanged, event.keyCode == 57,
           event.modifierFlags.intersection([.shift, .command, .control, .option]).isEmpty {
            return .toggleInputMode
        }
        guard event.type == .keyDown else { return nil }
        var key: InputKey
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
        case 115: key = .home
        case 119: key = .end
        case 117: key = .forwardDelete
        case 116: key = .pageUp
        case 121: key = .pageDown
        default: key = .character
        }
        let flags = event.modifierFlags
        var text = event.characters ?? ""
        // Caps Lock is the language switch; Shift still controls letter case.
        if flags.contains(.capsLock), flags.intersection([.command, .control, .option]).isEmpty {
            text = event.charactersIgnoringModifiers ?? text
        }
        // 數字鍵盤（Numpad）直接輸出字面數字與運算符號，不進入注音鍵位映射（如 1→ㄅ）。
        if key == .character, !flags.contains(.command), !flags.contains(.control),
           let padText = keypad[event.keyCode] {
            key = .literal
            text = padText
        }
        // Shift follows the upper QWERTY keycap. Option forces a literal lower
        // keycap (upper with Shift), bypassing both Zhuyin and macOS dead keys.
        // Only the 21 digit/symbol keys qualify; native shortcuts take priority.
        if key == .character, !flags.contains(.command), !flags.contains(.control),
           flags.contains(.shift) || flags.contains(.option),
           let pair = qwerty[event.keyCode], pair.0.first?.isLetter == false {
            key = .literal
            text = flags.contains(.shift) ? pair.1 : pair.0
        }
        // Another active Bopomofo layout can expose phonetic glyphs rather than
        // Latin characters. Normalize only those glyphs, using our declared
        // physical QWERTY layout; arbitrary Unicode and paste remain untouched.
        let phonetic = !text.isEmpty && text.unicodeScalars.allSatisfy {
            (0x3100...0x312f).contains($0.value) || [0x02ca, 0x02c7, 0x02cb, 0x02d9].contains($0.value)
        }
        if key == .character, phonetic, let pair = qwerty[event.keyCode] {
            text = flags.contains(.shift) ? pair.1 : pair.0
        }
        return .key(key, text: text,
            modifiers: .init(shift: flags.contains(.shift), command: flags.contains(.command),
                             control: flags.contains(.control), option: flags.contains(.option)))
    }
    static func candidateDigit(for code: UInt16) -> Int? {
        switch code {
        case 83...89: return Int(code) - 82
        case 91, 92: return Int(code) - 83
        default: return keyLabel(for: code).flatMap(Int.init)
        }
    }

    public static func keyLabel(for keyCode: UInt16) -> String? { qwerty[keyCode]?.0.uppercased() }
    private static let keypad: [UInt16: String] = [
        82: "0", 83: "1", 84: "2", 85: "3", 86: "4",
        87: "5", 88: "6", 89: "7", 91: "8", 92: "9",
        65: ".", 67: "*", 69: "+", 75: "/", 78: "-", 81: "="
    ]
    private static let qwerty: [UInt16: (String, String)] = [
        0: ("a","A"), 1: ("s","S"), 2: ("d","D"), 3: ("f","F"), 4: ("h","H"), 5: ("g","G"),
        6: ("z","Z"), 7: ("x","X"), 8: ("c","C"), 9: ("v","V"), 11: ("b","B"),
        12: ("q","Q"), 13: ("w","W"), 14: ("e","E"), 15: ("r","R"), 16: ("y","Y"), 17: ("t","T"),
        18: ("1","!"), 19: ("2","@"), 20: ("3","#"), 21: ("4","$"), 22: ("6","^"), 23: ("5","%"),
        24: ("=","+"), 25: ("9","("), 26: ("7","&"), 27: ("-","_"), 28: ("8","*"), 29: ("0",")"),
        30: ("]","}"), 31: ("o","O"), 32: ("u","U"), 33: ("[","{"), 34: ("i","I"), 35: ("p","P"),
        37: ("l","L"), 38: ("j","J"), 39: ("'","\""), 40: ("k","K"), 41: (";",":"),
        42: ("\\","|"), 43: (",","<"), 44: ("/","?"), 45: ("n","N"), 46: ("m","M"),
        47: (".",">"), 50: ("`","~")
    ]
}
