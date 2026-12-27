import CoreML
import Foundation
import ImageIO
import Vision

private func openCoreMLModel(_ path: UnsafePointer<CChar>?, computeUnits: MLComputeUnits?, tag: String) -> UnsafeMutableRawPointer? {
    guard let path else { return nil }
    do {
        let package = URL(fileURLWithPath: String(cString: path))
        let cacheURL = package.deletingPathExtension().appendingPathExtension("mlmodelc")
        let fm = FileManager.default
        let modelURL: URL
        if fm.fileExists(atPath: cacheURL.path) {
            modelURL = cacheURL
        } else {
            let compiled = try MLModel.compileModel(at: package)
            // 持久化编译产物避免每次启动重复编译
            if (try? fm.moveItem(at: compiled, to: cacheURL)) != nil {
                modelURL = cacheURL
            } else {
                modelURL = compiled
            }
        }
        let config = MLModelConfiguration()
        if let computeUnits { config.computeUnits = computeUnits }
        let model = try MLModel(contentsOf: modelURL, configuration: config)
        return Unmanaged.passRetained(model).toOpaque()
    } catch {
        NSLog("%@: %@", tag, error.localizedDescription)
        return nil
    }
}

private func copyEmbedding(_ vector: MLMultiArray, to out: UnsafeMutablePointer<Float>, normalize: Bool) -> Bool {
    guard vector.count == 768 else { return false }
    if vector.dataType == .float32 && vector.strides.last?.intValue == 1 {
        let src = vector.dataPointer.assumingMemoryBound(to: Float.self)
        out.update(from: src, count: 768)
    } else {
        for i in 0..<768 { out[i] = vector[i].floatValue }
    }
    if normalize {
        var normSq: Float = 0
        for i in 0..<768 {
            let v = out[i]
            normSq += v * v
        }
        let norm = sqrt(normSq)
        if norm.isFinite && norm > 1e-6 {
            let inv = 1.0 / norm
            for i in 0..<768 { out[i] *= inv }
        }
    }
    return true
}

// 一个扫描任务持有一个模型，避免逐张编译和加载。
@_cdecl("kuro_siglip_open")
public func kuro_siglip_open(_ path: UnsafePointer<CChar>?) -> UnsafeMutableRawPointer? {
    openCoreMLModel(path, computeUnits: nil, tag: "SigLIP 2")
}

@_cdecl("kuro_siglip_close")
public func kuro_siglip_close(_ handle: UnsafeMutableRawPointer?) {
    guard let handle else { return }
    Unmanaged<MLModel>.fromOpaque(handle).release()
}

@_cdecl("kuro_siglip_encode")
public func kuro_siglip_encode(_ handle: UnsafeMutableRawPointer?, _ bytes: UnsafePointer<UInt8>?,
                               _ length: Int, _ out: UnsafeMutablePointer<Float>?) -> Bool {
    guard let handle, let bytes, length > 0, let out else { return false }
    return autoreleasepool {
        let model = Unmanaged<MLModel>.fromOpaque(handle).takeUnretainedValue()
        guard let source = CGImageSourceCreateWithData(Data(bytes: bytes, count: length) as CFData, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
              let constraint = model.modelDescription.inputDescriptionsByName["image"]?.imageConstraint else { return false }
        do {
            let value = try MLFeatureValue(cgImage: image, constraint: constraint,
                options: [.cropAndScale: VNImageCropAndScaleOption.scaleFill.rawValue])
            let input = try MLDictionaryFeatureProvider(dictionary: ["image": value])
            let result = try model.prediction(from: input)
            guard let vector = result.featureValue(for: "embedding")?.multiArrayValue else { return false }
            return copyEmbedding(vector, to: out, normalize: false)
        } catch {
            NSLog("SigLIP 2: %@", error.localizedDescription)
            return false
        }
    }
}

@_cdecl("kuro_siglip_text_open")
public func kuro_siglip_text_open(_ path: UnsafePointer<CChar>?) -> UnsafeMutableRawPointer? {
    openCoreMLModel(path, computeUnits: .all, tag: "SigLIP 2 Text")
}

@_cdecl("kuro_siglip_text_close")
public func kuro_siglip_text_close(_ handle: UnsafeMutableRawPointer?) {
    guard let handle else { return }
    Unmanaged<MLModel>.fromOpaque(handle).release()
}

@_cdecl("kuro_siglip_text_encode")
public func kuro_siglip_text_encode(
    _ handle: UnsafeMutableRawPointer?,
    _ tokenIds: UnsafePointer<Int32>?,
    _ tokenLen: Int,
    _ out: UnsafeMutablePointer<Float>?
) -> Bool {
    guard let handle, let tokenIds, tokenLen == 64, let out else { return false }
    return autoreleasepool {
        let model = Unmanaged<MLModel>.fromOpaque(handle).takeUnretainedValue()
        do {
            let inputIds = try MLMultiArray(shape: [1, NSNumber(value: tokenLen)], dataType: .int32)
            let dst = inputIds.dataPointer.assumingMemoryBound(to: Int32.self)
            dst.update(from: tokenIds, count: tokenLen)
            let input = try MLDictionaryFeatureProvider(dictionary: ["input_ids": MLFeatureValue(multiArray: inputIds)])
            let result = try model.prediction(from: input)
            guard let vector = result.featureValue(for: "embedding")?.multiArrayValue else { return false }
            return copyEmbedding(vector, to: out, normalize: true)
        } catch {
            NSLog("SigLIP 2 Text: %@", error.localizedDescription)
            return false
        }
    }
}
