import Foundation

public struct PinnedCandidate: Codable, Equatable, Identifiable {
    public var reading: String
    public var text: String
    public var id: String { reading + "\u{0}" + text }
    public init(reading: String, text: String) { self.reading = reading; self.text = text }
    public var readingDisplay: String {
        reading.lowercased().map { Self.bopomofo[$0] ?? String($0) }.joined()
    }
    private static let bopomofo: [Character: String] = [
        "1":"ㄅ", "q":"ㄆ", "a":"ㄇ", "z":"ㄈ", "2":"ㄉ", "w":"ㄊ", "s":"ㄋ", "x":"ㄌ",
        "e":"ㄍ", "d":"ㄎ", "c":"ㄏ", "r":"ㄐ", "f":"ㄑ", "v":"ㄒ", "5":"ㄓ", "t":"ㄔ",
        "g":"ㄕ", "b":"ㄖ", "y":"ㄗ", "h":"ㄘ", "n":"ㄙ", "u":"ㄧ", "j":"ㄨ", "m":"ㄩ",
        "8":"ㄚ", "i":"ㄛ", "k":"ㄜ", ",":"ㄝ", "9":"ㄞ", "o":"ㄟ", "l":"ㄠ", ".":"ㄡ",
        "0":"ㄢ", "p":"ㄣ", ";":"ㄤ", "/":"ㄥ", "-":"ㄦ", "6":"ˊ", "3":"ˇ", "4":"ˋ", "7":"˙"
    ]
}
public struct LearnedChoice: Codable, Equatable {
    public var reading: String, text: String
    public var count: UInt64
}
public struct BackupDocument: Codable, Equatable {
    public static let maxBytes = 16 * 1024 * 1024
    public var format: String
    public var version: Int
    public var preferences: InputPreferences
    public var englishTerms: [String]
    public var snippets: [TextSnippet]
    public var pinnedCandidates: [PinnedCandidate]
    public var choices: [LearnedChoice]

    public static func read(from url: URL) throws -> Self {
        guard url.isFileURL, try url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile == true else {
            throw EasySmartInputError.engine("請選擇 JSON 備份檔案")
        }
        let file = try FileHandle(forReadingFrom: url)
        defer { try? file.close() }
        var data = Data()
        while data.count <= maxBytes {
            let chunk = try file.read(upToCount: min(65536, maxBytes + 1 - data.count)) ?? Data()
            if chunk.isEmpty { break }
            data.append(chunk)
        }
        guard data.count <= maxBytes else { throw EasySmartInputError.engine("備份檔案不可超過 16 MiB") }
        let decoder = JSONDecoder(); decoder.keyDecodingStrategy = .convertFromSnakeCase
        let document = try decoder.decode(Self.self, from: data)
        guard document.format == "EasySmartInputBackup", document.version == 1 else {
            throw EasySmartInputError.engine("不支援的備份格式或版本")
        }
        if let error = document.preferences.validationError { throw EasySmartInputError.engine(error) }
        return document
    }
    public func encodedData() throws -> Data {
        let encoder = JSONEncoder(); encoder.keyEncodingStrategy = .convertToSnakeCase
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        let data = try encoder.encode(self)
        guard data.count <= Self.maxBytes else { throw EasySmartInputError.engine("備份資料超過 16 MiB") }
        return data
    }
}
