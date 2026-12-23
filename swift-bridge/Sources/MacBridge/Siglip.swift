import CoreML
import Foundation
import ImageIO
import Vision

// 一个扫描任务持有一个模型，避免逐张编译和加载。
@_cdecl("kuro_siglip_open")
public func kuro_siglip_open(_ path: UnsafePointer<CChar>) -> UnsafeMutableRawPointer? {
    do {
        let package = URL(fileURLWithPath: String(cString: path))
        let compiled = try MLModel.compileModel(at: package)
        defer { try? FileManager.default.removeItem(at: compiled) }
        let model = try MLModel(contentsOf: compiled)
        return Unmanaged.passRetained(model).toOpaque()
    } catch {
        NSLog("SigLIP 2: %@", error.localizedDescription)
        return nil
    }
}

@_cdecl("kuro_siglip_close")
public func kuro_siglip_close(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<MLModel>.fromOpaque(handle).release()
}

@_cdecl("kuro_siglip_encode")
public func kuro_siglip_encode(_ handle: UnsafeMutableRawPointer, _ bytes: UnsafePointer<UInt8>,
                               _ length: Int, _ out: UnsafeMutablePointer<Float>) -> Bool {
    autoreleasepool {
        let model = Unmanaged<MLModel>.fromOpaque(handle).takeUnretainedValue()
        guard let source = CGImageSourceCreateWithData(Data(bytes: bytes, count: length) as CFData, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
              let constraint = model.modelDescription.inputDescriptionsByName["image"]?.imageConstraint else { return false }
        do {
            let value = try MLFeatureValue(cgImage: image, constraint: constraint,
                options: [.cropAndScale: VNImageCropAndScaleOption.scaleFill.rawValue])
            let input = try MLDictionaryFeatureProvider(dictionary: ["image": value])
            let result = try model.prediction(from: input)
            guard let vector = result.featureValue(for: "embedding")?.multiArrayValue,
                  vector.count == 768 else { return false }
            for i in 0..<768 { out[i] = vector[i].floatValue }
            return true
        } catch {
            NSLog("SigLIP 2: %@", error.localizedDescription)
            return false
        }
    }
}

@_cdecl("kuro_siglip_text_open")
public func kuro_siglip_text_open(_ path: UnsafePointer<CChar>) -> UnsafeMutableRawPointer? {
    do {
        let package = URL(fileURLWithPath: String(cString: path))
        let compiled = try MLModel.compileModel(at: package)
        defer { try? FileManager.default.removeItem(at: compiled) }
        let config = MLModelConfiguration()
        config.computeUnits = .all
        let model = try MLModel(contentsOf: compiled, configuration: config)
        return Unmanaged.passRetained(model).toOpaque()
    } catch {
        NSLog("SigLIP 2 Text: %@", error.localizedDescription)
        return nil
    }
}

@_cdecl("kuro_siglip_text_close")
public func kuro_siglip_text_close(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<MLModel>.fromOpaque(handle).release()
}

@_cdecl("kuro_siglip_text_encode")
public func kuro_siglip_text_encode(
    _ handle: UnsafeMutableRawPointer,
    _ tokenIds: UnsafePointer<Int32>,
    _ tokenLen: Int,
    _ out: UnsafeMutablePointer<Float>
) -> Bool {
    autoreleasepool {
        guard tokenLen == 64 else { return false }
        let model = Unmanaged<MLModel>.fromOpaque(handle).takeUnretainedValue()
        do {
            let inputIds = try MLMultiArray(shape: [1, NSNumber(value: tokenLen)], dataType: .int32)
            for i in 0..<tokenLen {
                inputIds[i] = NSNumber(value: tokenIds[i])
            }
            let input = try MLDictionaryFeatureProvider(dictionary: ["input_ids": MLFeatureValue(multiArray: inputIds)])
            let result = try model.prediction(from: input)
            guard let vector = result.featureValue(for: "embedding")?.multiArrayValue,
                  vector.count == 768 else { return false }
            var normSq: Float = 0
            for i in 0..<768 {
                let v = vector[i].floatValue
                out[i] = v
                normSq += v * v
            }
            let norm = sqrt(normSq)
            if norm > 1e-6 {
                for i in 0..<768 { out[i] /= norm }
            }
            return true
        } catch {
            NSLog("SigLIP 2 Text: %@", error.localizedDescription)
            return false
        }
    }
}
