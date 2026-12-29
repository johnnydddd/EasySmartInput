import Foundation

/// Core ML 模型目錄的描述清單，無檔案時向下相容既有的 CKIP 標準版目錄。
struct CoreMLModelManifest: Codable, Equatable {
    let format: String
    let version: Int
    let tier: String
    let model: String
    let compiledModel: String
    let hasPunctuationHead: Bool

    private enum CodingKeys: String, CodingKey {
        case format, version, tier, model
        case compiledModel = "compiled_model"
        case hasPunctuationHead = "has_punctuation_head"
    }

    static let legacyStandard = Self(
        format: "EasySmartInputCoreMLModel",
        version: 1,
        tier: "standard",
        model: "ckiplab/bert-base-chinese",
        compiledModel: "CKIP.mlmodelc",
        hasPunctuationHead: false
    )

    static func load(from directory: URL) throws -> Self {
        let url = directory.appendingPathComponent("model-manifest.json")
        guard FileManager.default.fileExists(atPath: url.path) else {
            return legacyStandard
        }
        let data = try Data(contentsOf: url)
        let manifest = try JSONDecoder().decode(Self.self, from: data)
        guard manifest.format == "EasySmartInputCoreMLModel",
              manifest.version == 1,
              ["standard", "advanced"].contains(manifest.tier),
              !manifest.model.isEmpty,
              !manifest.compiledModel.isEmpty,
              !manifest.compiledModel.contains("/"),
              !manifest.compiledModel.contains(".."),
              manifest.compiledModel.hasSuffix(".mlmodelc") else {
            throw WorkerError.invalidModel
        }
        return manifest
    }
}

/// 智慧標點推論的輸出結果。
struct PunctuationDecision: Codable, Equatable {
    let revision: UInt64
    let punctuated: String
    let changed: Bool
    let confidence: Double
}

/// 統一處理單頭 MLM 與雙任務 6 類標點分類頭的分數解碼與信心門檻。
enum PunctuationScorer {
    struct TerminalScores: Equatable {
        let period: Double
        let question: Double
        let exclamation: Double
        let pause: Double
    }

    /// 常見無連接詞雙分句的第二子句起始標記。
    private static let secondClauseStarters: [String] = [
        "明天早上", "等一下", "有問題", "沒問題", "你可以", "我可以", "大家可",
        "晚點", "明天", "今天", "現在", "稍後", "馬上", "之後", "等等",
        "我們", "你們", "他們", "她們", "大家", "系統", "程式",
        "我再", "你再", "再跟", "再回", "再看", "再試", "先看", "記得", "麻煩"
    ]

    static func isHan(_ character: Character) -> Bool {
        character.unicodeScalars.allSatisfy { WordPiece.isChineseScalar($0.value) }
    }

    /// 為單頭 MLM 找出一個最可能的句中停頓候選位置（僅限至少 7 字且前後皆為漢字的邊界）。
    static func candidateClauseBreak(in text: String) -> Int? {
        let chars = Array(text)
        guard chars.count >= 7 else { return nil }
        let midpoint = Double(chars.count) / 2.0
        var best: (index: Int, distance: Double)?
        for index in 3...(chars.count - 3) {
            guard isHan(chars[index - 1]), isHan(chars[index]) else { continue }
            let suffix = String(chars[index...])
            guard secondClauseStarters.contains(where: { suffix.hasPrefix($0) }) else { continue }
            let distance = abs(Double(index) - midpoint)
            if best == nil || distance < best!.distance {
                best = (index, distance)
            }
        }
        return best?.index
    }

    /// 依據單頭 MLM 的句中逗號機率與句末標點群組機率，決定最終標點字串。
    static func applyMLM(
        revision: UInt64 = 0,
        text: String,
        splitIndex: Int?,
        commaProbability: Double,
        terminal: TerminalScores
    ) -> PunctuationDecision {
        let chars = Array(text)
        let insertComma: Bool = {
            guard let splitIndex, splitIndex >= 2, splitIndex <= chars.count - 2,
                  isHan(chars[splitIndex - 1]), isHan(chars[splitIndex]) else {
                return false
            }
            return commaProbability >= 0.65
        }()

        let end3 = terminal.period + terminal.question + terminal.exclamation
        let allPunct = end3 + terminal.pause

        let endMark: Character?
        if terminal.question >= 0.20 && terminal.question >= terminal.period {
            endMark = "？"
        } else if (allPunct >= 0.55 && end3 >= 0.13) || insertComma {
            if terminal.question > terminal.period && terminal.question >= 0.12 {
                endMark = "？"
            } else if terminal.exclamation > terminal.period && terminal.exclamation >= 0.22 {
                endMark = "！"
            } else {
                endMark = "。"
            }
        } else {
            endMark = nil
        }

        guard let endMark else {
            return PunctuationDecision(revision: revision, punctuated: text, changed: false, confidence: allPunct)
        }

        var output = ""
        if insertComma, let splitIndex {
            output.append(String(chars[..<splitIndex]))
            output.append("，")
            output.append(String(chars[splitIndex...]))
        } else {
            output = text
        }
        output.append(endMark)
        let confidence = min(1.0, max(allPunct, insertComma ? commaProbability : end3))
        return PunctuationDecision(revision: revision, punctuated: output, changed: true, confidence: confidence)
    }

    /// 解碼雙任務 6 類標點分類頭（0:無, 1:，, 2:。, 3:？, 4:！, 5:、）的逐 token 機率。
    static func applyDualHead(
        revision: UInt64 = 0,
        text: String,
        tokenEnds: [Int],
        probabilities: [[Double]]
    ) -> PunctuationDecision {
        let chars = Array(text)
        guard !chars.isEmpty, !tokenEnds.isEmpty, tokenEnds.count == probabilities.count,
              probabilities.allSatisfy({ $0.count == 6 }) else {
            return PunctuationDecision(revision: revision, punctuated: text, changed: false, confidence: 0)
        }

        // 挑選句中高信心停頓點（最多 2 處，且各子句至少 2 個字）
        var internalCandidates: [(endIndex: Int, mark: Character, score: Double)] = []
        if tokenEnds.count >= 2 {
            for idx in 0..<(tokenEnds.count - 1) {
                let charEnd = tokenEnds[idx]
                guard charEnd >= 2, charEnd <= chars.count - 2,
                      isHan(chars[charEnd - 1]), isHan(chars[charEnd]) else { continue }
                let p = probabilities[idx]
                let pauseScore = p[1] + p[5]
                let nonEmptyScore = 1.0 - p[0]
                if pauseScore >= 0.60 && nonEmptyScore >= 0.65 {
                    let mark: Character = p[5] > p[1] ? "、" : "，"
                    internalCandidates.append((charEnd, mark, pauseScore))
                }
            }
        }
        internalCandidates.sort { $0.score > $1.score }
        var chosenInternal: [(endIndex: Int, mark: Character, score: Double)] = []
        for candidate in internalCandidates {
            if chosenInternal.count >= 2 { break }
            if chosenInternal.allSatisfy({ abs($0.endIndex - candidate.endIndex) >= 2 }) {
                chosenInternal.append(candidate)
            }
        }
        chosenInternal.sort { $0.endIndex < $1.endIndex }

        // 判定句末標點
        let last = probabilities[probabilities.count - 1]
        let end3 = last[2] + last[3] + last[4]
        let anyPunct = 1.0 - last[0]
        let hasStrongComma = chosenInternal.contains { $0.score >= 0.70 }

        let terminalMark: Character?
        if last[3] >= 0.25 && last[3] >= last[2] {
            terminalMark = "？"
        } else if (anyPunct >= 0.55 && end3 >= 0.18) || hasStrongComma {
            if last[3] > last[2] && last[3] >= 0.14 {
                terminalMark = "？"
            } else if last[4] > last[2] && last[4] >= 0.24 {
                terminalMark = "！"
            } else {
                terminalMark = "。"
            }
        } else {
            terminalMark = nil
        }

        guard let terminalMark else {
            return PunctuationDecision(revision: revision, punctuated: text, changed: false, confidence: anyPunct)
        }

        var output = ""
        var cursor = 0
        for item in chosenInternal {
            output.append(String(chars[cursor..<item.endIndex]))
            output.append(item.mark)
            cursor = item.endIndex
        }
        output.append(String(chars[cursor...]))
        output.append(terminalMark)
        let confidence = min(1.0, max(anyPunct, chosenInternal.first?.score ?? end3))
        return PunctuationDecision(revision: revision, punctuated: output, changed: true, confidence: confidence)
    }
}
