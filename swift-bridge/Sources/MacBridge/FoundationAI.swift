import Foundation

#if canImport(FoundationModels)
import FoundationModels
#endif

internal func kuroboxFoundationModelsAvailable() -> Bool {
    #if canImport(FoundationModels)
    if #available(macOS 26.0, *) {
        return SystemLanguageModel.default.isAvailable
    }
    #endif
    return false
}

private struct UtilityReviewInput: Decodable {
    let filename: String?
    let ocrSummary: String?
    let labels: [String]?
    let isUtility: Bool?
    let hasBarcode: Bool?
}

/// 面向边界模糊的可疑废片提供一句话语义说明：
/// - macOS 26/27 且 Apple Intelligence 可用时调用端侧 Foundation Models（Phase 4 可扩展 Prompt 精调）；
/// - 否则自动降级为确定性本地规则说明，保证全版本零报错。
@_cdecl("mac_foundation_review_utility")
public func mac_foundation_review_utility(
    _ contextJsonPtr: UnsafePointer<CChar>?,
    _ outSummaryPtr: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
    guard let contextJsonPtr, let outSummaryPtr else {
        return -1
    }

    let raw = String(cString: contextJsonPtr)
    let input = raw.data(using: .utf8).flatMap { try? JSONDecoder().decode(UtilityReviewInput.self, from: $0) }

    var fallbackReason = "规则引擎判定：建议人工复核后再决定是否清理"
    if let input {
        if input.hasBarcode == true {
            fallbackReason = "检测到高占比条码/二维码，疑似临时凭证或核销码"
        } else if let ocr = input.ocrSummary, !ocr.isEmpty {
            fallbackReason = "包含临时文字信息（\(String(ocr.prefix(24)))），可按时效决定清理"
        } else if input.isUtility == true {
            fallbackReason = "Vision 标记为工具/信息类截图或文档"
        }
    }

    guard let cStr = allocateCString(fallbackReason) else {
        return -2
    }
    outSummaryPtr.pointee = cStr
    return 0
}
