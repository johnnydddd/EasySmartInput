import Foundation

struct WordPiece {
    struct EncodedToken: Equatable {
        let id: Int32
        /// 此 token 對應回原始字串的 Character 結尾索引（1-based）。
        let endIndex: Int
    }

    private let vocabulary: [Data: Int32]
    let vocabularySize: Int
    let unknown: Int32

    init(contentsOf url: URL) throws {
        var words = try String(contentsOf: url, encoding: .utf8).components(separatedBy: "\n")
        if words.last == "" { words.removeLast() }
        var vocabulary: [Data: Int32] = [:]
        for (index, word) in words.enumerated() {
            vocabulary[Data(word.utf8)] = Int32(index)
        }
        self.vocabulary = vocabulary
        self.vocabularySize = words.count
        guard let unknown = vocabulary[Data("[UNK]".utf8)] else { throw WorkerError.invalidModel }
        self.unknown = unknown
    }

    func id(_ token: String) -> Int32? { vocabulary[Data(token.utf8)] }

    func encode(_ text: String) -> [Int32] {
        var cleaned = ""
        for scalar in text.unicodeScalars {
            let category = scalar.properties.generalCategory
            switch scalar.value {
            case 9, 10, 13: cleaned.append(" ")
            case 0xFFFD: continue
            default:
                switch category {
                case .control, .format, .unassigned, .privateUse: continue
                default: break
                }
                if scalar.properties.isWhitespace {
                    cleaned.append(" ")
                } else if Self.isChinese(scalar.value) {
                    cleaned.append(" ")
                    cleaned.unicodeScalars.append(scalar)
                    cleaned.append(" ")
                } else {
                    cleaned.unicodeScalars.append(scalar)
                }
            }
        }

        var output: [Int32] = []
        var token: [Unicode.Scalar] = []
        // Lowercase each scalar independently, then strip combining marks
        // introduced by either case conversion or canonical decomposition.
        let lowercase = cleaned.unicodeScalars.map { String($0).lowercased() }.joined()
        for scalar in lowercase.decomposedStringWithCanonicalMapping.unicodeScalars {
            if scalar.properties.generalCategory == .nonspacingMark { continue }
            if scalar == " " || Self.isPunctuation(scalar) {
                output.append(contentsOf: pieces(token))
                token.removeAll(keepingCapacity: true)
                if scalar != " " { output.append(id(String(scalar)) ?? unknown) }
            } else {
                token.append(scalar)
            }
        }
        output.append(contentsOf: pieces(token))
        return output
    }

    /// 將字串編碼為 WordPiece token，並記錄每個 token 在原始字串中的 Character 結尾位置。
    func encodeWithCharacterEnds(_ text: String) -> [EncodedToken] {
        let chars = Array(text)
        var result: [EncodedToken] = []
        var asciiBuffer: [(scalar: Unicode.Scalar, charEnd: Int)] = []

        func flushBuffer() {
            guard !asciiBuffer.isEmpty else { return }
            let scalars = asciiBuffer.map(\.scalar)
            let ends = asciiBuffer.map(\.charEnd)
            asciiBuffer.removeAll(keepingCapacity: true)
            guard scalars.count <= 100 else {
                result.append(EncodedToken(id: unknown, endIndex: ends.last!))
                return
            }
            var start = 0
            while start < scalars.count {
                var matched: (end: Int, id: Int32)?
                for end in stride(from: scalars.count, to: start, by: -1) {
                    let piece = String(String.UnicodeScalarView(scalars[start..<end]))
                    if let tokenID = id(start == 0 ? piece : "##" + piece) {
                        matched = (end, tokenID)
                        break
                    }
                }
                guard let matched else {
                    result.append(EncodedToken(id: unknown, endIndex: ends.last!))
                    return
                }
                result.append(EncodedToken(id: matched.id, endIndex: ends[matched.end - 1]))
                start = matched.end
            }
        }

        for (index, character) in chars.enumerated() {
            let charEnd = index + 1
            let scalars = Array(character.unicodeScalars)
            if scalars.allSatisfy({ $0.properties.isWhitespace || $0.value == 9 || $0.value == 10 || $0.value == 13 }) {
                flushBuffer()
                continue
            }
            if scalars.count == 1, Self.isChinese(scalars[0].value) {
                flushBuffer()
                result.append(EncodedToken(id: id(String(character)) ?? unknown, endIndex: charEnd))
                continue
            }
            let normalized = String(character).lowercased().decomposedStringWithCanonicalMapping
            for scalar in normalized.unicodeScalars {
                if scalar.properties.generalCategory == .nonspacingMark || scalar.value == 0xFFFD { continue }
                switch scalar.properties.generalCategory {
                case .control, .format, .unassigned, .privateUse: continue
                default: break
                }
                if scalar == " " || Self.isPunctuation(scalar) {
                    flushBuffer()
                    if scalar != " " {
                        result.append(EncodedToken(id: id(String(scalar)) ?? unknown, endIndex: charEnd))
                    }
                } else {
                    asciiBuffer.append((scalar, charEnd))
                }
            }
        }
        flushBuffer()
        return result
    }

    static func isChineseScalar(_ value: UInt32) -> Bool {
        isChinese(value)
    }

    private func pieces(_ token: [Unicode.Scalar]) -> [Int32] {
        guard !token.isEmpty else { return [] }
        guard token.count <= 100 else { return [unknown] }
        var result: [Int32] = []
        var start = 0
        while start < token.count {
            var match: (end: Int, id: Int32)?
            for end in stride(from: token.count, to: start, by: -1) {
                let text = String(String.UnicodeScalarView(token[start..<end]))
                if let id = id(start == 0 ? text : "##" + text) {
                    match = (end, id)
                    break
                }
            }
            guard let match else { return [unknown] }
            result.append(match.id)
            start = match.end
        }
        return result
    }

    private static func isChinese(_ value: UInt32) -> Bool {
        switch value {
        case 0x4E00...0x9FFF, 0x3400...0x4DBF, 0x20000...0x2A6DF,
             0x2A700...0x2B73F, 0x2B740...0x2B81F, 0x2B820...0x2CEAF,
             0xF900...0xFAFF, 0x2F800...0x2FA1F:
            return true
        default: return false
        }
    }

    private static func isPunctuation(_ scalar: Unicode.Scalar) -> Bool {
        switch scalar.value {
        case 33...47, 58...64, 91...96, 123...126: return true
        default:
            switch scalar.properties.generalCategory {
            case .connectorPunctuation, .dashPunctuation, .openPunctuation, .closePunctuation,
                 .initialPunctuation, .finalPunctuation, .otherPunctuation: return true
            default: return false
            }
        }
    }
}
