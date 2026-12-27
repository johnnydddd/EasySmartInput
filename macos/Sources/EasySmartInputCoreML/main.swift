import CoreML
import Foundation
import Darwin

enum WorkerError: Error {
    case invalidModel, invalidRequest
}

struct Request: Decodable {
    let revision: UInt64
    let left: String
    let right: String
    let options: [String]
}

struct Decision: Encodable {
    let revision: UInt64
    let choice: Int
    let probability: Double
    let margin: Double
    let probabilities: [Double]
}

struct Ranker {
    let model: MLModel
    let tokenizer: WordPiece
    let cls: Int32
    let sep: Int32
    let mask: Int32

    init(directory: URL) throws {
        tokenizer = try WordPiece(contentsOf: directory.appendingPathComponent("vocab.txt"))
        guard let cls = tokenizer.id("[CLS]"), let sep = tokenizer.id("[SEP]"),
              let mask = tokenizer.id("[MASK]"), tokenizer.id("[PAD]") == 0 else {
            throw WorkerError.invalidModel
        }
        self.cls = cls
        self.sep = sep
        self.mask = mask
        let compiled = directory.appendingPathComponent("CKIP.mlmodelc")
        let configuration = MLModelConfiguration()
        configuration.computeUnits = .cpuAndNeuralEngine
        model = try MLModel(contentsOf: compiled, configuration: configuration)
    }

    func choose(_ request: Request) throws -> Decision {
        let count = request.options.count
        let length = request.options.first?.unicodeScalars.count ?? 0
        guard (2...6).contains(count), (1...4).contains(length),
              request.left.unicodeScalars.count <= 48, request.right.unicodeScalars.count <= 48,
              Set(request.options).count == count,
              request.options.allSatisfy({ $0.unicodeScalars.count == length }) else {
            throw WorkerError.invalidRequest
        }
        let candidates = request.options.map { option in
            option.unicodeScalars.map { tokenizer.id(String($0)) ?? tokenizer.unknown }
        }
        guard !candidates[0].contains(tokenizer.unknown) else { throw WorkerError.invalidRequest }

        let left = tokenizer.encode(request.left)
        let ids = [cls] + left + Array(repeating: mask, count: length) + tokenizer.encode(request.right) + [sep]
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

        // Each mask's vocabulary normalization cancels out when scores are
        // normalized over the same candidate list.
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
    // Specialize each input shape before the IME starts its inference deadline.
    for count in [4, 20, 40, 48] {
        let left = String(repeating: "我", count: count)
        let right = count == 48 ? left : "寫程式"
        _ = try ranker.choose(Request(revision: 0, left: left, right: right, options: ["在", "再"]))
    }
    struct Ready: Encodable {
        let ready = true
        let provider = "CoreML"
        let model = "ckiplab/bert-base-chinese"
    }
    try send(Ready())
    let decoder = JSONDecoder()
    while let line = readLine() {
        do {
            guard line.utf8.count <= 8192 else { throw WorkerError.invalidRequest }
            try send(ranker.choose(decoder.decode(Request.self, from: Data(line.utf8))))
        } catch {
            try send(["error": "Inference failed"])
        }
    }
} catch {
    FileHandle.standardError.write(Data("EasySmartInput Core ML: \(error)\n".utf8))
    exit(EXIT_FAILURE)
}
