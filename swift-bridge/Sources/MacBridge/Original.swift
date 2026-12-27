import Foundation
import Photos
import ImageIO
import UniformTypeIdentifiers

// Rust 在工作线程调用。回调只持有任务编号，加锁保护可变状态避免迟到回调产生数据竞争。
final class OriginalRequest: @unchecked Sendable {
    let lock = NSLock()
    let ready = DispatchSemaphore(value: 0)
    private var _data: Data?
    private var _cloud = false

    func store(data: Data?, cloud: Bool) {
        lock.lock()
        _cloud = cloud
        if let data {
            _data = data
        }
        lock.unlock()
    }

    func snapshot() -> (data: Data?, cloud: Bool) {
        lock.lock()
        let out = (_data, _cloud)
        lock.unlock()
        return out
    }
}

enum OriginalFailure: Int32, Error {
    case unavailable = -1, needsNetwork = -2, cancelled = -3
}

// 只接受最终数据。把 PhotoKit 的回调与实际相册分开，测试不需要访问用户图库。
func requestFullPhoto(
    network: Bool, raw: Bool, progress: @escaping (Double) -> Bool,
    start: (PHImageRequestOptions, @escaping (Data?, [AnyHashable: Any]?) -> Void) -> PHImageRequestID,
    cancel: (PHImageRequestID) -> Void
) -> Result<Data, OriginalFailure> {
    let request = OriginalRequest()
    let options = PHImageRequestOptions()
    options.version = raw ? .original : .current
    options.deliveryMode = .highQualityFormat
    options.isNetworkAccessAllowed = network
    options.progressHandler = { fraction, _, stop, _ in
        if !progress(fraction) { stop.pointee = true }
    }
    let id = start(options) { bytes, info in
        let isCloud = info?[PHImageResultIsInCloudKey] as? Bool ?? false
        let accepted = info?[PHImageCancelledKey] as? Bool != true
            && info?[PHImageResultIsDegradedKey] as? Bool != true
            && info?[PHImageErrorKey] == nil
        request.store(data: accepted ? bytes : nil, cloud: isCloud)
        request.ready.signal()
    }
    let deadline = DispatchTime.now() + 300
    while request.ready.wait(timeout: .now() + .milliseconds(120)) == .timedOut {
        if !progress(-1) || DispatchTime.now() > deadline {
            cancel(id)
            return .failure(.cancelled)
        }
    }
    guard progress(-1) else { return .failure(.cancelled) }
    let (data, cloud) = request.snapshot()
    guard let bytes = data, !bytes.isEmpty else {
        return .failure(cloud && !network ? .needsNetwork : .unavailable)
    }
    return .success(bytes)
}

@_cdecl("kuro_original")
public func kuroOriginal(_ source: UnsafePointer<CChar>, _ destination: UnsafePointer<CChar>,
                         _ local: Bool, _ network: Bool, _ raw: Bool, _ job: UInt64,
                         _ progress: @escaping @convention(c) (UInt64, Double) -> Bool) -> Int32 {
    autoreleasepool {
        let key = String(cString: source)
        let url = URL(fileURLWithPath: String(cString: destination))
        let data: Data
        if local {
            guard let file = try? Data(contentsOf: URL(fileURLWithPath: key), options: .mappedIfSafe) else { return -1 }
            data = file
        } else {
            guard let asset = PHAsset.fetchAssets(withLocalIdentifiers: [key], options: nil).firstObject,
                  asset.mediaType == .image else { return -1 }
            let manager = PHImageManager.default()
            let result = requestFullPhoto(network: network, raw: raw, progress: { progress(job, $0) },
                start: { options, complete in
                    manager.requestImageDataAndOrientation(for: asset, options: options) { bytes, _, _, info in
                        complete(bytes, info)
                    }
                }, cancel: { manager.cancelImageRequest($0) })
            switch result {
            case .success(let bytes): data = bytes
            case .failure(let failure): return failure.rawValue
            }
        }
        if raw {
            do { try data.write(to: url, options: .atomic); return 0 } catch { return -4 }
        }
        guard let src = CGImageSourceCreateWithData(data as CFData, nil),
              let props = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any],
              let w = props[kCGImagePropertyPixelWidth] as? Int,
              let h = props[kCGImagePropertyPixelHeight] as? Int,
              w > 0, h > 0, w <= 64000000 / h else { return -5 }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: max(w, h)
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(src, 0, options as CFDictionary),
              image.width * image.height == w * h,
              let out = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil)
              else { return -5 }
        CGImageDestinationAddImage(out, image, nil)
        return CGImageDestinationFinalize(out) ? 0 : -4
    }
}

@_cdecl("kuro_save_copy")
public func kuroSaveCopy(_ path: UnsafePointer<CChar>?, _ identifier: UnsafeMutablePointer<CChar>?, _ size: Int) -> Bool {
    guard let path, let identifier, size > 1 else { return false }
    let url = URL(fileURLWithPath: String(cString: path))
    do {
        var created: String?
        try PHPhotoLibrary.shared().performChangesAndWait {
            let change = PHAssetCreationRequest.forAsset()
            change.addResource(with: .photo, fileURL: url, options: nil)
            created = change.placeholderForCreatedAsset?.localIdentifier
        }
        guard let id = created else { return false }
        let utf8 = Array(id.utf8)
        guard utf8.count < size else { return false }
        for (i, b) in utf8.enumerated() {
            identifier[i] = CChar(bitPattern: b)
        }
        identifier[utf8.count] = 0
        return true
    } catch { return false }
}
