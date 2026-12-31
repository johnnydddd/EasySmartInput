import CoreML
import Foundation
import Darwin

enum WorkerError: Error {
    case invalidModel, invalidRequest
}

struct Request: Decodable {
    let task: String?
    let revision: UInt64
    let left: String?
    let right: String?
    let options: [String]?
    let text: String?

    init(revision: UInt64, left: String, right: String, options: [String]) {
        self.task = "rank"
        self.revision = revision
        self.left = left
        self.right = right
        self.options = options
        self.text = nil
    }

    init(punctuate text: String, revision: UInt64) {
        self.task = "punctuate"
        self.revision = revision
        self.left = nil
        self.right = nil
        self.options = nil
        self.text = text
    }
}

struct Decision: Encodable {
    let revision: UInt64
    let choice: Int
    let probability: Double
    let margin: Double
    let probabilities: [Double]
}

struct Ranker {
    let manifest: CoreMLModelManifest
    let model: MLModel
    let tokenizer: WordPiece
    let cls: Int32
    let sep: Int32
    let mask: Int32
    let hasPunctuationHead: Bool
    /// 偵測是否為簡體中文預訓練骨幹（如 hfl/chinese-macbert-large），
    /// 避免對繁體特有字產生先驗機率懲罰而誤選簡繁同形錯字（例如「詳細」誤選「降系」）。
    let usesSimplifiedPretraining: Bool
    private let periodIDs: [Int]
    private let questionIDs: [Int]
    private let exclamationIDs: [Int]
    private let commaIDs: [Int]
    private let pauseIDs: [Int]

    init(directory: URL) throws {
        let loadedManifest = try CoreMLModelManifest.load(from: directory)
        let loadedTokenizer = try WordPiece(contentsOf: directory.appendingPathComponent("vocab.txt"))
        guard let cls = loadedTokenizer.id("[CLS]"), let sep = loadedTokenizer.id("[SEP]"),
              let mask = loadedTokenizer.id("[MASK]"), loadedTokenizer.id("[PAD]") == 0 else {
            throw WorkerError.invalidModel
        }
        manifest = loadedManifest
        tokenizer = loadedTokenizer
        self.cls = cls
        self.sep = sep
        self.mask = mask
        let compiled = directory.appendingPathComponent(loadedManifest.compiledModel)
        let configuration = MLModelConfiguration()
        configuration.computeUnits = .cpuAndNeuralEngine
        let loaded = try MLModel(contentsOf: compiled, configuration: configuration)
        model = loaded
        hasPunctuationHead = loaded.modelDescription.outputDescriptionsByName["punctuation_logits"] != nil
        // 僅對未繁體化之原始簡體模型（hfl/chinese-macbert-*）啟用簡體對齊；自訓繁體模型走原生繁體打分
        let lowerModel = loadedManifest.model.lowercased()
        usesSimplifiedPretraining = lowerModel.contains("hfl/chinese-macbert") ||
            (lowerModel.contains("macbert") && !lowerModel.contains("zh-tw") && !lowerModel.contains("-tw"))
        periodIDs = ["。", "."].compactMap { loadedTokenizer.id($0).map(Int.init) }
        questionIDs = ["？", "?"].compactMap { loadedTokenizer.id($0).map(Int.init) }
        exclamationIDs = ["！", "!"].compactMap { loadedTokenizer.id($0).map(Int.init) }
        commaIDs = ["，", ","].compactMap { loadedTokenizer.id($0).map(Int.init) }
        pauseIDs = ["，", ",", "、", ";", "；", ":", "："].compactMap { loadedTokenizer.id($0).map(Int.init) }
    }

    private static func toSimplified(_ text: String) -> String {
        let mutable = NSMutableString(string: text)
        CFStringTransform(mutable, nil, "Traditional-Simplified" as CFString, false)
        return mutable as String
    }

    func choose(_ request: Request) throws -> Decision {
        guard let leftText = request.left, let rightText = request.right,
              let options = request.options else {
            throw WorkerError.invalidRequest
        }
        let count = options.count
        let length = options.first?.unicodeScalars.count ?? 0
        guard (2...6).contains(count), (1...4).contains(length),
              leftText.unicodeScalars.count <= 48, rightText.unicodeScalars.count <= 48,
              Set(options).count == count,
              options.allSatisfy({ $0.unicodeScalars.count == length }) else {
            throw WorkerError.invalidRequest
        }

        // 若為簡體預訓練骨幹，將前後文與候選字詞對齊為簡體再查分；
        // 若不同繁體候選轉簡後撞字（例如「裡面／里面」、「後面／后面」），簡體模型無法安全分辨，直接保留原詞。
        let evalLeft: String
        let evalRight: String
        let evalOptions: [String]
        if usesSimplifiedPretraining {
            let simplifiedOptions = options.map(Self.toSimplified)
            if Set(simplifiedOptions).count != count ||
               !simplifiedOptions.allSatisfy({ $0.unicodeScalars.count == length }) {
                var probs = [Double](repeating: 0, count: count)
                probs[0] = 1.0
                return Decision(revision: request.revision, choice: 0, probability: 0.5, margin: 0, probabilities: probs)
            }
            evalLeft = Self.toSimplified(leftText)
            evalRight = Self.toSimplified(rightText)
            evalOptions = simplifiedOptions
        } else {
            evalLeft = leftText
            evalRight = rightText
            evalOptions = options
        }

        let candidates = evalOptions.map { option in
            option.unicodeScalars.map { tokenizer.id(String($0)) ?? tokenizer.unknown }
        }
        guard !candidates[0].contains(tokenizer.unknown) else { throw WorkerError.invalidRequest }

        let left = tokenizer.encode(evalLeft)
        let ids = [cls] + left + Array(repeating: mask, count: length) + tokenizer.encode(evalRight) + [sep]
        guard let size = [16, 32, 64, 128].first(where: { $0 >= ids.count }) else {
            throw WorkerError.invalidRequest
        }
        let tokenInput = try MLMultiArray(shape: [1, NSNumber(value: size)], dataType: .int32)
        let positions = try MLMultiArray(shape: [4], dataType: .int32)
        for index in 0..<size { tokenInput[index] = NSNumber(value: index < ids.count ? ids[index] : 0) }
        for index in 0..<4 { positions[index] = NSNumber(value: left.count + 1 + (index < length ? index : 0)) }
        let features = try MLDictionaryFeatureProvider(dictionary: ["input_ids": tokenInput, "mask_positions": positions])
        let result = try model.prediction(from: features)
        guard let logits = result.featureValue(for: "logits")?.multiArrayValue,
              logits.shape.count == 3, logits.shape[0].intValue == 1, logits.shape[1].intValue == 4,
              logits.shape[2].intValue == tokenizer.vocabularySize else { throw WorkerError.invalidModel }

        let scores = candidates.map { candidate -> Double in
            guard !candidate.contains(tokenizer.unknown) else { return -.infinity }
            return candidate.enumerated().reduce(0) { sum, entry in
                sum + logits[[0, NSNumber(value: entry.offset), NSNumber(value: entry.element)]].doubleValue
            }
        }
        guard let maximum = scores.max(), maximum.isFinite else { throw WorkerError.invalidModel }
        let weights = scores.map { exp($0 - maximum) }
        let total = weights.reduce(0, +)
        let probabilities = weights.map { $0 / total }
        let choice = probabilities.indices.reduce(0) { probabilities[$1] > probabilities[$0] ? $1 : $0 }
        return Decision(revision: request.revision, choice: choice, probability: probabilities[choice],
                        margin: max(0, probabilities[choice] - probabilities[0]), probabilities: probabilities)
    }

    /// 執行單次 Core ML 前向推論，為自然語句預測句中逗號與句末標點（同時支援雙任務標點頭與單頭 MLM）。
    func punctuate(_ request: Request) throws -> PunctuationDecision {
        guard let text = request.text else { throw WorkerError.invalidRequest }
        let scalarCount = text.unicodeScalars.count
        guard (4...48).contains(scalarCount),
              text.contains(where: PunctuationScorer.isHan),
              !text.contains("\n"), !text.contains("\t") else {
            throw WorkerError.invalidRequest
        }
        if hasPunctuationHead {
            return try punctuateWithDualHead(revision: request.revision, text: text)
        }
        return try punctuateWithMLM(revision: request.revision, text: text)
    }

    private func punctuateWithDualHead(revision: UInt64, text: String) throws -> PunctuationDecision {
        let encoded = tokenizer.encodeWithCharacterEnds(text)
        guard !encoded.isEmpty else { throw WorkerError.invalidRequest }
        let ids = [cls] + encoded.map(\.id) + [sep]
        guard let size = [16, 32, 64, 128].first(where: { $0 >= ids.count }) else {
            throw WorkerError.invalidRequest
        }
        let tokenInput = try MLMultiArray(shape: [1, NSNumber(value: size)], dataType: .int32)
        let positions = try MLMultiArray(shape: [4], dataType: .int32)
        for index in 0..<size { tokenInput[index] = NSNumber(value: index < ids.count ? ids[index] : 0) }
        for index in 0..<4 { positions[index] = 1 }
        let features = try MLDictionaryFeatureProvider(dictionary: ["input_ids": tokenInput, "mask_positions": positions])
        let result = try model.prediction(from: features)
        guard let punctLogits = result.featureValue(for: "punctuation_logits")?.multiArrayValue,
              punctLogits.shape.count == 3, punctLogits.shape[0].intValue == 1,
              punctLogits.shape[1].intValue >= encoded.count + 1,
              punctLogits.shape[2].intValue == 6 else {
            throw WorkerError.invalidModel
        }
        var probabilities: [[Double]] = []
        probabilities.reserveCapacity(encoded.count)
        for offset in 0..<encoded.count {
            let seqPos = offset + 1 // 跳過句首 [CLS]
            var row = [Double](repeating: 0, count: 6)
            var maxVal = -Double.infinity
            for label in 0..<6 {
                let value = punctLogits[[0, NSNumber(value: seqPos), NSNumber(value: label)]].doubleValue
                row[label] = value
                if value > maxVal { maxVal = value }
            }
            guard maxVal.isFinite else { throw WorkerError.invalidModel }
            let exps = row.map { exp($0 - maxVal) }
            let sum = exps.reduce(0, +)
            probabilities.append(exps.map { $0 / sum })
        }
        return PunctuationScorer.applyDualHead(
            revision: revision,
            text: text,
            tokenEnds: encoded.map(\.endIndex),
            probabilities: probabilities
        )
    }

    private func punctuateWithMLM(revision: UInt64, text: String) throws -> PunctuationDecision {
        let chars = Array(text)
        let split = PunctuationScorer.candidateClauseBreak(in: text)
        let ids: [Int32]
        let internalMaskPos: Int?
        let terminalMaskPos: Int
        if let split {
            let leftTokens = tokenizer.encode(String(chars[..<split]))
            let rightTokens = tokenizer.encode(String(chars[split...]))
            internalMaskPos = 1 + leftTokens.count
            terminalMaskPos = 1 + leftTokens.count + 1 + rightTokens.count
            ids = [cls] + leftTokens + [mask] + rightTokens + [mask, sep]
        } else {
            let bodyTokens = tokenizer.encode(text)
            internalMaskPos = nil
            terminalMaskPos = 1 + bodyTokens.count
            ids = [cls] + bodyTokens + [mask, sep]
        }
        guard let size = [16, 32, 64, 128].first(where: { $0 >= ids.count }) else {
            throw WorkerError.invalidRequest
        }
        let tokenInput = try MLMultiArray(shape: [1, NSNumber(value: size)], dataType: .int32)
        let positions = try MLMultiArray(shape: [4], dataType: .int32)
        for index in 0..<size { tokenInput[index] = NSNumber(value: index < ids.count ? ids[index] : 0) }
        positions[0] = NSNumber(value: terminalMaskPos)
        positions[1] = NSNumber(value: internalMaskPos ?? terminalMaskPos)
        positions[2] = NSNumber(value: terminalMaskPos)
        positions[3] = NSNumber(value: terminalMaskPos)

        let features = try MLDictionaryFeatureProvider(dictionary: ["input_ids": tokenInput, "mask_positions": positions])
        let result = try model.prediction(from: features)
        guard let logits = result.featureValue(for: "logits")?.multiArrayValue,
              logits.shape.count == 3, logits.shape[0].intValue == 1, logits.shape[1].intValue == 4,
              logits.shape[2].intValue == tokenizer.vocabularySize else {
            throw WorkerError.invalidModel
        }

        let terminalProbs = try vocabularySoftmax(logits: logits, slot: 0)
        let commaProb: Double
        if internalMaskPos != nil {
            let internalProbs = try vocabularySoftmax(logits: logits, slot: 1)
            commaProb = commaIDs.reduce(0) { $0 + internalProbs[$1] }
        } else {
            commaProb = 0
        }
        let terminal = PunctuationScorer.TerminalScores(
            period: periodIDs.reduce(0) { $0 + terminalProbs[$1] },
            question: questionIDs.reduce(0) { $0 + terminalProbs[$1] },
            exclamation: exclamationIDs.reduce(0) { $0 + terminalProbs[$1] },
            pause: pauseIDs.reduce(0) { $0 + terminalProbs[$1] }
        )
        return PunctuationScorer.applyMLM(
            revision: revision,
            text: text,
            splitIndex: split,
            commaProbability: commaProb,
            terminal: terminal
        )
    }

    private func vocabularySoftmax(logits: MLMultiArray, slot: Int) throws -> [Double] {
        let vocabCount = tokenizer.vocabularySize
        let stride0 = logits.strides[0].intValue
        let stride1 = logits.strides[1].intValue
        let stride2 = logits.strides[2].intValue
        let baseOffset = slot * stride1
        var values = [Double](repeating: 0, count: vocabCount)
        var maxLogit = -Double.infinity
        if logits.dataType == .float32 {
            let ptr = logits.dataPointer.assumingMemoryBound(to: Float.self)
            for idx in 0..<vocabCount {
                let val = Double(ptr[0 * stride0 + baseOffset + idx * stride2])
                values[idx] = val
                if val > maxLogit { maxLogit = val }
            }
        } else {
            for idx in 0..<vocabCount {
                let val = logits[[0, NSNumber(value: slot), NSNumber(value: idx)]].doubleValue
                values[idx] = val
                if val > maxLogit { maxLogit = val }
            }
        }
        guard maxLogit.isFinite else { throw WorkerError.invalidModel }
        var sum = 0.0
        for idx in 0..<vocabCount {
            let weight = exp(values[idx] - maxLogit)
            values[idx] = weight
            sum += weight
        }
        guard sum > 0, sum.isFinite else { throw WorkerError.invalidModel }
        let inv = 1.0 / sum
        for idx in 0..<vocabCount { values[idx] *= inv }
        return values
    }
}

func send<T: Encodable>(_ value: T) throws {
    var data = try JSONEncoder().encode(value)
    data.append(10)
    try FileHandle.standardOutput.write(contentsOf: data)
}

do {
    if CommandLine.arguments.count == 4, CommandLine.arguments[1] == "--compile" {
        let source = URL(fileURLWithPath: CommandLine.arguments[2])
        let destination = URL(fileURLWithPath: CommandLine.arguments[3])
        let compiled = try MLModel.compileModel(at: source)
        defer { try? FileManager.default.removeItem(at: compiled) }
        try FileManager.default.copyItem(at: compiled, to: destination)
        exit(EXIT_SUCCESS)
    }
    guard CommandLine.arguments.count == 2 else { throw WorkerError.invalidModel }
    let ranker = try Ranker(directory: URL(fileURLWithPath: CommandLine.arguments[1]))
    // 預先為四種固定輸入尺寸暖機，避免首次互動推論超過時限。
    for count in [4, 20, 40, 48] {
        let left = String(repeating: "我", count: count)
        let right = count == 48 ? left : "寫程式"
        _ = try ranker.choose(Request(revision: 0, left: left, right: right, options: ["在", "再"]))
    }
    struct Ready: Encodable {
        let ready = true
        let provider = "CoreML"
        let model: String
        let tier: String
        let dualHead: Bool
    }
    try send(Ready(model: ranker.manifest.model, tier: ranker.manifest.tier, dualHead: ranker.hasPunctuationHead))
    let decoder = JSONDecoder()
    while let line = readLine() {
        do {
            guard line.utf8.count <= 8192 else { throw WorkerError.invalidRequest }
            let request = try decoder.decode(Request.self, from: Data(line.utf8))
            if request.task == "punctuate" {
                try send(ranker.punctuate(request))
            } else {
                try send(ranker.choose(request))
            }
        } catch {
            try send(["error": "Inference failed"])
        }
    }
} catch {
    FileHandle.standardError.write(Data("EasySmartInput Core ML: \(error)\n".utf8))
    exit(EXIT_FAILURE)
}
