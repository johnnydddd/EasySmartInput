import Foundation

struct WordPiece {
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
