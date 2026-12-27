import Foundation

/// Adds a display-only boundary before an English word following Chinese text.
/// Rust continues to track the original keystrokes and candidate offsets.
struct EnglishWordSpacing {
    let text: String
    private let insertions: [Int]

    init(_ original: String) {
        var result = ""
        result.reserveCapacity(original.utf8.count)
        var offsets: [Int] = []
        var offset = 0
        var afterHan = false
        for scalar in original.unicodeScalars {
            let value = scalar.value
            if afterHan && ((65...90).contains(value) || (97...122).contains(value)) {
                result.append(" ")
                offsets.append(offset)
            }
            result.unicodeScalars.append(scalar)
            offset += value <= 0xFFFF ? 1 : 2
            switch value {
            case 0x3400...0x4DBF, 0x4E00...0x9FFF, 0xF900...0xFAFF, 0x20000...0x323AF:
                afterHan = true
            default:
                afterHan = false
            }
        }
        text = result
        insertions = offsets
    }

    func map(_ selection: SelectionUtf16) -> SelectionUtf16 {
        let start = selection.location
        let end = start + selection.length
        let adjustedStart = start + insertions.prefix { $0 < start || ($0 == start && selection.length > 0) }.count
        let adjustedEnd = end + insertions.prefix { $0 < end }.count
        return .init(location: adjustedStart, length: adjustedEnd - adjustedStart)
    }
}
