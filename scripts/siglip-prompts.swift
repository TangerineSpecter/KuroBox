import CoreML
import Foundation

let package = URL(fileURLWithPath: CommandLine.arguments[1])
let compiled = try MLModel.compileModel(at: package)
defer { try? FileManager.default.removeItem(at: compiled) }
let model = try MLModel(contentsOf: compiled)
let tokens = try JSONDecoder().decode([String: [Int]].self, from: FileHandle.standardInput.readDataToEndOfFile())
var output = Data()
for name in tokens.keys.sorted() {
    let input = try MLMultiArray(shape: [1, 64], dataType: .int32)
    for (i, token) in tokens[name]!.enumerated() { input[i] = NSNumber(value: token) }
    let prediction = try model.prediction(from: MLDictionaryFeatureProvider(dictionary: ["input_ids": input]))
    let vector = prediction.featureValue(for: "embedding")!.multiArrayValue!
    precondition(vector.count == 768)
    output.append(contentsOf: name.utf8)
    output.append(0)
    for i in 0..<768 {
        var bits = vector[i].floatValue.bitPattern.littleEndian
        withUnsafeBytes(of: &bits) { output.append(contentsOf: $0) }
    }
}
try output.write(to: URL(fileURLWithPath: CommandLine.arguments[2]), options: .atomic)
