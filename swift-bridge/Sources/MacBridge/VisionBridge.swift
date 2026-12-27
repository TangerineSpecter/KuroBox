import CMacBridge
import CoreImage
import Foundation
import Vision

private struct LabelDTO: Encodable {
    let identifier: String
    let confidence: Float
}

/// 单次 VNImageRequestHandler 生命周期内复合执行 Vision 视觉分析（走 Apple Silicon NPU）。
@_cdecl("mac_analyze_image_vision")
public func mac_analyze_image_vision(
    _ imageBytes: UnsafePointer<UInt8>?,
    _ imageLen: Int,
    _ runOcr: Bool,
    _ tagsOnly: Bool,
    _ classify: Bool,
    _ outResult: UnsafeMutablePointer<VisionAnalysisResult>?
) -> Int32 {
    guard let imageBytes, imageLen > 0, let outResult else {
        return -1
    }

    outResult.pointee = VisionAnalysisResult(
        aesthetic_score: 0.0,
        is_utility: false,
        has_barcode: false,
        feature_vec_ptr: nil,
        feature_vec_len: 0,
        labels_json_ptr: nil,
        ocr_text_ptr: nil,
        status_code: 0
    )

    return autoreleasepool {
        analyzeImage(imageBytes, imageLen, runOcr, tagsOnly, classify, outResult)
    }
}

private func analyzeImage(
    _ imageBytes: UnsafePointer<UInt8>,
    _ imageLen: Int,
    _ runOcr: Bool,
    _ tagsOnly: Bool,
    _ classify: Bool,
    _ outResult: UnsafeMutablePointer<VisionAnalysisResult>
) -> Int32 {
    let data = Data(bytes: imageBytes, count: imageLen)
    let handler = VNImageRequestHandler(data: data, options: [:])

    let featureRequest = VNGenerateImageFeaturePrintRequest()
    let classifyRequest = VNClassifyImageRequest()
    let barcodeRequest = VNDetectBarcodesRequest()

    var requests: [VNRequest] = classify ? [classifyRequest] : []
    if !tagsOnly { requests += [featureRequest, barcodeRequest] }
    var aestheticsRequestAny: Any?

    if #available(macOS 15.0, *), !tagsOnly {
        let aestheticsRequest = VNCalculateImageAestheticsScoresRequest()
        aestheticsRequestAny = aestheticsRequest
        requests.append(aestheticsRequest)
    }

    var ocrRequest: VNRecognizeTextRequest?
    if runOcr {
        let textReq = VNRecognizeTextRequest()
        textReq.recognitionLevel = .accurate
        textReq.usesLanguageCorrection = false
        textReq.recognitionLanguages = ["zh-Hans", "en-US"]
        ocrRequest = textReq
        requests.append(textReq)
    }

    do {
        try handler.perform(requests)
    } catch {
        outResult.pointee.status_code = -2
        return -2
    }

    // 1. 提取 FeaturePrint 768 维浮点向量（以实际 copyCount 作为长度，避免读取未初始化尾部内存 UB）
    if let observation = featureRequest.results?.first as? VNFeaturePrintObservation {
        let count = observation.elementCount
        if count > 0, observation.elementType == .float {
            let copyCount = observation.data.withUnsafeBytes { rawBuffer -> Int in
                let floats = rawBuffer.bindMemory(to: Float.self)
                return min(count, floats.count)
            }
            if copyCount > 0 {
                let ptr = UnsafeMutablePointer<Float>.allocate(capacity: copyCount)
                observation.data.withUnsafeBytes { rawBuffer in
                    let floats = rawBuffer.bindMemory(to: Float.self)
                    if let base = floats.baseAddress {
                        ptr.initialize(from: base, count: copyCount)
                    }
                }
                outResult.pointee.feature_vec_ptr = ptr
                outResult.pointee.feature_vec_len = copyCount
            }
        }
    }

    // 2. 提取 macOS 15+ 美学评分与 isUtility 工具图标记
    if #available(macOS 15.0, *),
       let aestheticsRequest = aestheticsRequestAny as? VNCalculateImageAestheticsScoresRequest,
       let aesthetics = aestheticsRequest.results?.first {
        // overallScore 通常位于 [-1.0, 1.0]，保留原值交由 Rust 归一化打分引擎处理
        outResult.pointee.aesthetic_score = aesthetics.overallScore
        outResult.pointee.is_utility = aesthetics.isUtility
    }

    // 3. 提取 Top-5 场景分类标签
    if let observations = classifyRequest.results {
        let topLabels = observations
            .filter { $0.confidence >= 0.15 }
            .prefix(5)
            .map { LabelDTO(identifier: $0.identifier, confidence: $0.confidence) }
        if let json = encodeJSON(topLabels) {
            outResult.pointee.labels_json_ptr = allocateCString(json)
        }
    }

    // 4. 二维码/条形码检测
    if let barcodes = barcodeRequest.results, !barcodes.isEmpty {
        outResult.pointee.has_barcode = true
    }

    // 5. 按需 OCR 完整文本（上限 4000 字符，按换行拼接；Rust 侧同时生成 240 字摘要与全文索引）
    if let textReq = ocrRequest, let lines = textReq.results, !lines.isEmpty {
        let joined = lines
            .compactMap { $0.topCandidates(1).first?.string }
            .joined(separator: "\n")
        let fullText = String(joined.prefix(4000))
        if !fullText.isEmpty {
            outResult.pointee.ocr_text_ptr = allocateCString(fullText)
        }
    }

    outResult.pointee.status_code = 0
    return 0
}

/// 轻量仅调用 Apple Silicon Vision 美学评分请求（VNCalculateImageAestheticsScoresRequest，单张约 5ms）。
@_cdecl("mac_score_image_aesthetics")
public func mac_score_image_aesthetics(
    _ imageBytes: UnsafePointer<UInt8>?,
    _ imageLen: Int,
    _ outScore: UnsafeMutablePointer<Float>?,
    _ outIsUtility: UnsafeMutablePointer<Bool>?
) -> Int32 {
    guard let imageBytes, imageLen > 0, let outScore, let outIsUtility else {
        return -1
    }
    guard #available(macOS 15.0, *) else {
        return -10
    }

    return autoreleasepool {
        let data = Data(bytes: imageBytes, count: imageLen)
        let handler = VNImageRequestHandler(data: data, options: [:])
        let aestheticsRequest = VNCalculateImageAestheticsScoresRequest()

        do {
            try handler.perform([aestheticsRequest])
        } catch {
            return -2
        }

        guard let aesthetics = aestheticsRequest.results?.first else {
            return -3
        }
        outScore.pointee = aesthetics.overallScore
        outIsUtility.pointee = aesthetics.isUtility
        return 0
    }
}

/// 仅对相似组候选图执行人脸质量评分（Vision）与闭眼/微笑检测（Core Image）。
@_cdecl("mac_analyze_faces")
public func mac_analyze_faces(
    _ imageBytes: UnsafePointer<UInt8>?,
    _ imageLen: Int,
    _ outResult: UnsafeMutablePointer<FaceAnalysisResult>?
) -> Int32 {
    guard let imageBytes, imageLen > 0, let outResult else {
        return -1
    }

    outResult.pointee = FaceAnalysisResult(
        face_quality: 0.0,
        has_face: false,
        has_closed_eye: false,
        has_smile: false,
        status_code: 0
    )

    return autoreleasepool {
        let data = Data(bytes: imageBytes, count: imageLen)
        let handler = VNImageRequestHandler(data: data, options: [:])
        let faceQualityRequest = VNDetectFaceCaptureQualityRequest()

        do {
            try handler.perform([faceQualityRequest])
        } catch {
            outResult.pointee.status_code = -2
            return -2
        }

        if let faces = faceQualityRequest.results, !faces.isEmpty {
            outResult.pointee.has_face = true
            let qualities = faces.compactMap { $0.faceCaptureQuality }
            if !qualities.isEmpty {
                let avg = qualities.reduce(0, +) / Float(qualities.count)
                outResult.pointee.face_quality = avg
            }
        }

        // 仅当 Vision 检测到人脸时再运行高开销的复用 CIDetector 提取闭眼/微笑属性
        if outResult.pointee.has_face, let ciImage = CIImage(data: data) {
            let features = sharedFaceDetector?.features(
                in: ciImage,
                options: [
                    CIDetectorEyeBlink: true,
                    CIDetectorSmile: true
                ]
            ) as? [CIFaceFeature] ?? []

            if !features.isEmpty {
                outResult.pointee.has_closed_eye = features.contains { $0.leftEyeClosed || $0.rightEyeClosed }
                outResult.pointee.has_smile = features.contains { $0.hasSmile }
            }
        }

        outResult.pointee.status_code = 0
        return 0
    }
}

private let sharedFaceDetector: CIDetector? = CIDetector(
    ofType: CIDetectorTypeFace,
    context: nil,
    options: [CIDetectorAccuracy: CIDetectorAccuracyHigh]
)

private func makeOcrRequest() -> VNRecognizeTextRequest {
    let textReq = VNRecognizeTextRequest()
    textReq.recognitionLevel = .accurate
    textReq.usesLanguageCorrection = false
    textReq.recognitionLanguages = ["zh-Hans", "en-US"]
    return textReq
}

/// 轻量单用途 Apple Vision 文字识别（中英双语高精度），用于后台全量 OCR 补全与大图按需提字。
@_cdecl("mac_recognize_text_only")
public func mac_recognize_text_only(
    _ imageBytes: UnsafePointer<UInt8>?,
    _ imageLen: Int,
    _ outTextPtr: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
    guard let imageBytes, imageLen > 0, let outTextPtr else {
        return -1
    }
    outTextPtr.pointee = nil

    return autoreleasepool {
        let data = Data(bytes: imageBytes, count: imageLen)
        let handler = VNImageRequestHandler(data: data, options: [:])
        let textReq = makeOcrRequest()

        do {
            try handler.perform([textReq])
        } catch {
            return -2
        }

        if let lines = textReq.results, !lines.isEmpty {
            let joined = lines
                .compactMap { $0.topCandidates(1).first?.string }
                .joined(separator: "\n")
            let fullText = String(joined.prefix(4000))
            if !fullText.isEmpty {
                outTextPtr.pointee = allocateCString(fullText)
            }
        }
        return 0
    }
}
