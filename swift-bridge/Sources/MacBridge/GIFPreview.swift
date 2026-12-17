import Foundation
import Photos
import UniformTypeIdentifiers

/// 仅读取 GIF 资源。默认只访问本机，用户主动加载时才允许 iCloud。
@_cdecl("mac_fetch_photokit_gif")
public func mac_fetch_photokit_gif(
    _ localId: UnsafePointer<CChar>?,
    _ allowNetwork: Bool,
    _ byteLimit: Int,
    _ outBuf: UnsafeMutablePointer<UnsafeMutablePointer<UInt8>?>?,
    _ outLen: UnsafeMutablePointer<Int>?
) -> Int32 {
    guard let localId, let outBuf, let outLen else { return -1 }
    let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    guard status == .authorized || status == .limited else { return -10 }
    let assets = PHAsset.fetchAssets(withLocalIdentifiers: [String(cString: localId)], options: nil)
    guard let asset = assets.firstObject,
          let resource = PHAssetResource.assetResources(for: asset).first(where: {
              $0.type == .photo && $0.uniformTypeIdentifier == UTType.gif.identifier
          }) else { return -2 }

    final class Buffer: @unchecked Sendable {
        let lock = NSLock()
        var data = Data()
        var result: Int32?
    }
    let buffer = Buffer()
    let done = DispatchSemaphore(value: 0)
    let options = PHAssetResourceRequestOptions()
    options.isNetworkAccessAllowed = allowNetwork
    let manager = PHAssetResourceManager.default()
    let request = manager.requestData(for: resource, options: options, dataReceivedHandler: { chunk in
        buffer.lock.lock()
        defer { buffer.lock.unlock() }
        guard buffer.result == nil else { return }
        guard chunk.count <= byteLimit - buffer.data.count else {
            buffer.result = -4
            done.signal()
            return
        }
        buffer.data.append(chunk)
    }, completionHandler: { error in
        buffer.lock.lock()
        defer { buffer.lock.unlock() }
        guard buffer.result == nil else { return }
        buffer.result = error == nil && !buffer.data.isEmpty ? 0 : -3
        done.signal()
    })
    _ = done.wait(timeout: .now() + .seconds(allowNetwork ? 30 : 4))
    buffer.lock.lock()
    let result = buffer.result ?? -20
    buffer.result = result
    buffer.lock.unlock()
    if result != 0 {
        manager.cancelDataRequest(request)
        return result
    }
    (outBuf.pointee, outLen.pointee) = allocateBytes(buffer.data)
    return 0
}
