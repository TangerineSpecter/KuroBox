import CMacBridge
import Foundation

internal func allocateCString(_ string: String) -> UnsafeMutablePointer<CChar>? {
    let utf8 = Array(string.utf8CString)
    let ptr = UnsafeMutablePointer<CChar>.allocate(capacity: utf8.count)
    ptr.initialize(from: utf8, count: utf8.count)
    return ptr
}

internal func allocateBytes(_ data: Data) -> (UnsafeMutablePointer<UInt8>?, Int) {
    let count = data.count
    guard count > 0 else { return (nil, 0) }
    let ptr = UnsafeMutablePointer<UInt8>.allocate(capacity: count)
    data.copyBytes(to: ptr, count: count)
    return (ptr, count)
}

internal func encodeJSON<T: Encodable>(_ value: T) -> String? {
    let encoder = JSONEncoder()
    guard let data = try? encoder.encode(value) else { return nil }
    return String(data: data, encoding: .utf8)
}

private struct BridgeCapabilities: Encodable {
    let bridgeVersion: String
    let osVersion: String
    let supportsAestheticsV15: Bool
    let supportsFoundationModels: Bool
    let photoKitAuthStatus: Int32
}

@_cdecl("mac_bridge_version")
public func mac_bridge_version(
    _ outJsonPtr: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
    guard let outJsonPtr else { return -1 }

    let version = ProcessInfo.processInfo.operatingSystemVersion
    let osVersion = "\(version.majorVersion).\(version.minorVersion).\(version.patchVersion)"
    let supportsAesthetics: Bool
    if #available(macOS 15.0, *) {
        supportsAesthetics = true
    } else {
        supportsAesthetics = false
    }

    let caps = BridgeCapabilities(
        bridgeVersion: "0.0.1",
        osVersion: osVersion,
        supportsAestheticsV15: supportsAesthetics,
        supportsFoundationModels: kuroboxFoundationModelsAvailable(),
        photoKitAuthStatus: mac_photokit_auth_status()
    )

    guard let json = encodeJSON(caps), let cStr = allocateCString(json) else {
        return -2
    }
    outJsonPtr.pointee = cStr
    return 0
}

@_cdecl("mac_free_bytes")
public func mac_free_bytes(_ ptr: UnsafeMutablePointer<UInt8>?, _ len: Int) {
    guard let ptr else { return }
    ptr.deinitialize(count: len)
    ptr.deallocate()
}

@_cdecl("mac_free_c_string")
public func mac_free_c_string(_ ptr: UnsafeMutablePointer<CChar>?) {
    guard let ptr else { return }
    ptr.deallocate()
}

@_cdecl("mac_free_vision_result")
public func mac_free_vision_result(_ result: UnsafeMutablePointer<VisionAnalysisResult>?) {
    guard let result else { return }
    if let vecPtr = result.pointee.feature_vec_ptr {
        vecPtr.deinitialize(count: result.pointee.feature_vec_len)
        vecPtr.deallocate()
        result.pointee.feature_vec_ptr = nil
        result.pointee.feature_vec_len = 0
    }
    if let labelsPtr = result.pointee.labels_json_ptr {
        labelsPtr.deallocate()
        result.pointee.labels_json_ptr = nil
    }
    if let ocrPtr = result.pointee.ocr_text_ptr {
        ocrPtr.deallocate()
        result.pointee.ocr_text_ptr = nil
    }
}
