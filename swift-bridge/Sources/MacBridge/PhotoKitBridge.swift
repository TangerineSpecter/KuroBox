import AppKit
import CoreGraphics
import Foundation
import Photos

private struct PhotoKitAssetDTO: Encodable {
    let localId: String
    let mediaType: String
    let isCloudOnly: Bool
    let fileSize: Int64
    let duration: Double
    let takenAt: Int64
    let mtime: Int64
    let width: Int
    let height: Int
    let mediaSubtypes: UInt32
    let contentId: String?
    let filename: String
    let resourceSkipped: Bool
}

private struct PhotoKitAlbumDTO: Encodable {
    let localId: String
    let title: String
    let assetCount: Int
    let canDelete: Bool
    let coverIds: [String]
}

private func mapAuthStatus(_ status: PHAuthorizationStatus) -> Int32 {
    switch status {
    case .notDetermined: return 0
    case .restricted: return 1
    case .denied: return 2
    case .authorized: return 3
    case .limited: return 4
    @unknown default: return -1
    }
}

/// 返回系统相册授权状态：0=notDetermined, 1=restricted, 2=denied, 3=authorized, 4=limited
@_cdecl("mac_photokit_auth_status")
public func mac_photokit_auth_status() -> Int32 {
    mapAuthStatus(PHPhotoLibrary.authorizationStatus(for: .readWrite))
}

/// 若尚未决定授权状态，向系统弹窗请求“照片”图库访问权限并同步返回最新状态码。
@_cdecl("mac_request_photokit_auth")
public func mac_request_photokit_auth() -> Int32 {
    let current = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    if current != .notDetermined {
        return mapAuthStatus(current)
    }

    let semaphore = DispatchSemaphore(value: 0)
    final class StatusBox: @unchecked Sendable {
        var value: PHAuthorizationStatus = .notDetermined
    }
    let box = StatusBox()

    PHPhotoLibrary.requestAuthorization(for: .readWrite) { status in
        box.value = status
        semaphore.signal()
    }
    semaphore.wait()
    return mapAuthStatus(box.value)
}

/// 枚举系统“照片”图库资产元数据（严禁下载原文件，仅读取本地索引及 dataSize/fileSize）。
/// 当传入 knownMtimesJsonPtr（localId -> mtime 秒）且 modificationDate 未变化时，跳过耗时的 PHAssetResource IPC 查询。
@_cdecl("mac_enumerate_photokit_assets")
public func mac_enumerate_photokit_assets(
    _ limit: UInt32,
    _ knownMtimesJsonPtr: UnsafePointer<CChar>?,
    _ outJsonPtr: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
    guard let outJsonPtr else { return -1 }

    var status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    if status == .notDetermined {
        _ = mac_request_photokit_auth()
        status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    }
    guard status == .authorized || status == .limited else {
        return -10
    }

    var knownMtimes: [String: Int64] = [:]
    if let knownMtimesJsonPtr {
        let jsonStr = String(cString: knownMtimesJsonPtr)
        if let data = jsonStr.data(using: .utf8),
           let rawDict = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            knownMtimes.reserveCapacity(rawDict.count)
            for (k, v) in rawDict {
                if let num = v as? NSNumber {
                    knownMtimes[k] = num.int64Value
                }
            }
        }
    }

    let options = PHFetchOptions()
    options.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: false)]
    if limit > 0 {
        options.fetchLimit = Int(limit)
    }

    let result = PHAsset.fetchAssets(with: options)
    var items: [PhotoKitAssetDTO] = []
    items.reserveCapacity(result.count)

    result.enumerateObjects { asset, _, _ in
        autoreleasepool {
            // 位掩码：bit0=LivePhoto, bit1=Screenshot, bit2=Burst, bit3=RAW, bit4=Favorite, bit5=ScreenRecording
            var subtypesMask: UInt32 = 0
            if asset.mediaSubtypes.contains(.photoLive) { subtypesMask |= (1 << 0) }
            if asset.mediaSubtypes.contains(.photoScreenshot) { subtypesMask |= (1 << 1) }
            if asset.burstIdentifier != nil { subtypesMask |= (1 << 2) }
            if asset.isFavorite { subtypesMask |= (1 << 4) }

            let takenTs = Int64(asset.creationDate?.timeIntervalSince1970 ?? 0)
            let modTs = Int64(asset.modificationDate?.timeIntervalSince1970 ?? Double(takenTs))
            let mediaType = asset.mediaType == .video ? "video" : "image"

            if let knownMtime = knownMtimes[asset.localIdentifier], knownMtime == modTs {
                items.append(
                    PhotoKitAssetDTO(
                        localId: asset.localIdentifier,
                        mediaType: mediaType,
                        isCloudOnly: false,
                        fileSize: 0,
                        duration: asset.duration,
                        takenAt: takenTs,
                        mtime: modTs,
                        width: asset.pixelWidth,
                        height: asset.pixelHeight,
                        mediaSubtypes: subtypesMask,
                        contentId: asset.burstIdentifier,
                        filename: "",
                        resourceSkipped: true
                    )
                )
                return
            }

            let resources = PHAssetResource.assetResources(for: asset)
            var totalSize: Int64 = 0
            var primaryFilename = asset.localIdentifier
            var hasRaw = false
            var hasLocalFile = false

            for resource in resources {
                if let dataSize = resource.value(forKey: "dataSize") as? Int64, dataSize > 0 {
                    totalSize += dataSize
                } else if let fileSize = resource.value(forKey: "fileSize") as? Int64 {
                    totalSize += fileSize
                } else if let fileSizeNum = resource.value(forKey: "fileSize") as? NSNumber {
                    totalSize += fileSizeNum.int64Value
                }
                if resource.type == .photo || resource.type == .video {
                    primaryFilename = resource.originalFilename
                }
                if resource.type == .alternatePhoto {
                    hasRaw = true
                }
                if let locallyAvailable = resource.value(forKey: "locallyAvailable") as? Bool, locallyAvailable {
                    hasLocalFile = true
                }
            }

            if hasRaw { subtypesMask |= (1 << 3) }

            let lowerName = primaryFilename.lowercased()
            if asset.mediaType == .video && (
                lowerName.hasPrefix("rpreplay") ||
                lowerName.hasPrefix("screen recording") ||
                lowerName.contains("录屏") ||
                lowerName.contains("屏幕录制")
            ) {
                subtypesMask |= (1 << 5)
            }

            items.append(
                PhotoKitAssetDTO(
                    localId: asset.localIdentifier,
                    mediaType: mediaType,
                    isCloudOnly: !resources.isEmpty && !hasLocalFile,
                    fileSize: totalSize,
                    duration: asset.duration,
                    takenAt: takenTs,
                    mtime: modTs,
                    width: asset.pixelWidth,
                    height: asset.pixelHeight,
                    mediaSubtypes: subtypesMask,
                    contentId: asset.burstIdentifier,
                    filename: primaryFilename,
                    resourceSkipped: false
                )
            )
        }
    }

    guard let json = encodeJSON(items), let cStr = allocateCString(json) else {
        return -2
    }
    outJsonPtr.pointee = cStr
    return 0
}

/// 枚举用户自建系统相册（仅在已授权时返回）。
@_cdecl("mac_enumerate_photokit_albums")
public func mac_enumerate_photokit_albums(
    _ outJsonPtr: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
    guard let outJsonPtr else { return -1 }

    let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    guard status == .authorized || status == .limited else {
        return -10
    }

    var albums: [PhotoKitAlbumDTO] = []
    let collections = PHAssetCollection.fetchAssetCollections(with: .album, subtype: .any, options: nil)
    let options = PHFetchOptions()
    options.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: false)]
    collections.enumerateObjects { collection, _, _ in
        let assets = PHAsset.fetchAssets(in: collection, options: options)
        let count = assets.count
        if count > 0 {
            albums.append(
                PhotoKitAlbumDTO(
                    localId: collection.localIdentifier,
                    title: collection.localizedTitle ?? "未命名相册",
                    assetCount: count,
                    canDelete: status == .authorized && canDeleteAlbum(collection),
                    coverIds: (0..<min(count, 4)).map { assets.object(at: $0).localIdentifier }
                )
            )
        }
    }

    guard let json = encodeJSON(albums), let cStr = allocateCString(json) else {
        return -2
    }
    outJsonPtr.pointee = cStr
    return 0
}

/// 枚举指定系统相册内全部资产的 localIdentifier 列表（按拍摄时间倒序）。
@_cdecl("mac_enumerate_photokit_album_asset_ids")
public func mac_enumerate_photokit_album_asset_ids(
    _ albumLocalIdPtr: UnsafePointer<CChar>?,
    _ outJsonPtr: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
    guard let albumLocalIdPtr, let outJsonPtr else { return -1 }

    let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    guard status == .authorized || status == .limited else {
        return -10
    }

    let albumId = String(cString: albumLocalIdPtr)
    let collections = PHAssetCollection.fetchAssetCollections(withLocalIdentifiers: [albumId], options: nil)
    guard let collection = collections.firstObject else {
        guard let emptyJson = encodeJSON([String]()), let cStr = allocateCString(emptyJson) else {
            return -2
        }
        outJsonPtr.pointee = cStr
        return 0
    }

    let options = PHFetchOptions()
    options.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: false)]
    let assets = PHAsset.fetchAssets(in: collection, options: options)

    var ids: [String] = []
    ids.reserveCapacity(assets.count)
    assets.enumerateObjects { asset, _, _ in
        ids.append(asset.localIdentifier)
    }

    guard let json = encodeJSON(ids), let cStr = allocateCString(json) else {
        return -2
    }
    outJsonPtr.pointee = cStr
    return 0
}

private func requestPhotoKitImageJPEG(
    asset: PHAsset,
    targetPixels: Int,
    deliveryMode: PHImageRequestOptionsDeliveryMode,
    allowNetwork: Bool
) -> (data: Data?, inCloudMissing: Bool, isDegraded: Bool, maxSide: Int) {
    let options = PHImageRequestOptions()
    options.deliveryMode = deliveryMode
    // 始终使用 .fast 确保只拉取 iCloud 轻量级预览衍生图，避免 .exact 在部分系统版本下触发系统相册下载整张原图
    options.resizeMode = .fast
    // 红线控制：阶段 1 allowNetwork=false 严格 0 流量；阶段 2 仅按 384px~1024px 预览尺寸兜底，绝不请求 PHImageManagerMaximumSize
    options.isNetworkAccessAllowed = allowNetwork

    let targetSize = CGSize(width: targetPixels, height: targetPixels)
    let jpegQuality: CGFloat = targetPixels >= 768 ? 0.86 : 0.82

    if !allowNetwork {
        options.isSynchronous = true
        var resultData: Data?
        var inCloudMissing = false
        var isDegraded = false
        var maxSide = 0

        PHImageManager.default().requestImage(
            for: asset,
            targetSize: targetSize,
            contentMode: .aspectFit,
            options: options
        ) { image, info in
            if let info {
                if let inCloud = info[PHImageResultIsInCloudKey] as? Bool, inCloud, image == nil {
                    inCloudMissing = true
                    return
                }
                if let degraded = info[PHImageResultIsDegradedKey] as? Bool, degraded {
                    isDegraded = true
                }
            }
            guard let nsImage = image else { return }
            if let cgImage = nsImage.cgImage(forProposedRect: nil, context: nil, hints: nil) {
                maxSide = max(cgImage.width, cgImage.height)
                resultData = encodeCGImageAsJPEG(cgImage, quality: jpegQuality)
            }
        }

        return (resultData, inCloudMissing, isDegraded, maxSide)
    }

    // 云端网络预览禁止无限同步阻塞：设置 4 秒硬超时并在超时后取消 PhotoKit 请求释放队列
    options.isSynchronous = false
    let semaphore = DispatchSemaphore(value: 0)
    final class RequestBox: @unchecked Sendable {
        let lock = NSLock()
        var finished = false
        var data: Data?
        var inCloudMissing = false
        var isDegraded = false
        var maxSide = 0
    }
    let box = RequestBox()

    let requestId = PHImageManager.default().requestImage(
        for: asset,
        targetSize: targetSize,
        contentMode: .aspectFit,
        options: options
    ) { image, info in
        box.lock.lock()
        if box.finished {
            box.lock.unlock()
            return
        }
        if let info {
            if let cancelled = info[PHImageCancelledKey] as? Bool, cancelled {
                box.finished = true
                box.lock.unlock()
                semaphore.signal()
                return
            }
            if let inCloud = info[PHImageResultIsInCloudKey] as? Bool, inCloud, image == nil {
                box.inCloudMissing = true
                box.finished = true
                box.lock.unlock()
                semaphore.signal()
                return
            }
            if let degraded = info[PHImageResultIsDegradedKey] as? Bool, degraded {
                box.isDegraded = true
                box.lock.unlock()
                return
            }
            box.isDegraded = false
        }
        // 在锁外执行高开销的 JPEG 编码，避免回调线程与超时线程争抢锁
        box.finished = true
        box.lock.unlock()

        var encodedData: Data?
        var side = 0
        if let nsImage = image,
           let cgImage = nsImage.cgImage(forProposedRect: nil, context: nil, hints: nil) {
            side = max(cgImage.width, cgImage.height)
            encodedData = encodeCGImageAsJPEG(cgImage, quality: jpegQuality)
        }
        box.lock.lock()
        box.maxSide = side
        box.data = encodedData
        box.lock.unlock()
        semaphore.signal()
    }

    if semaphore.wait(timeout: .now() + .milliseconds(8000)) == .timedOut {
        box.lock.lock()
        let alreadyFinished = box.finished
        box.finished = true
        box.lock.unlock()
        if !alreadyFinished {
            PHImageManager.default().cancelImageRequest(requestId)
            return (nil, true, true, 0)
        }
    }

    box.lock.lock()
    let result = (box.data, box.inCloudMissing, box.isDegraded, box.maxSide)
    box.lock.unlock()
    return result
}

/// PhotoKit 两阶段缩略图拉取（严格遵循零原图下载红线：固定 targetSize 最高 1600px，绝不请求 PHImageManagerMaximumSize）。
@_cdecl("mac_fetch_photokit_thumbnail")
public func mac_fetch_photokit_thumbnail(
    _ localIdPtr: UnsafePointer<CChar>?,
    _ maxPixelSize: UInt32,
    _ allowNetwork: Bool,
    _ outBuf: UnsafeMutablePointer<UnsafeMutablePointer<UInt8>?>?,
    _ outLen: UnsafeMutablePointer<Int>?
) -> Int32 {
    guard let localIdPtr, let outBuf, let outLen else { return -1 }

    let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    guard status == .authorized || status == .limited else {
        return -10
    }

    let localId = String(cString: localIdPtr)
    let fetch = PHAsset.fetchAssets(withLocalIdentifiers: [localId], options: nil)
    guard let asset = fetch.firstObject else {
        return -2
    }

    let clamped = min(max(128, Int(maxPixelSize)), 1600)
    let assetMaxSide = max(asset.pixelWidth, asset.pixelHeight)
    let expectedSide = assetMaxSide > 0 ? min(clamped, assetMaxSide) : clamped
    let minAcceptable = clamped >= 768
        ? Int(Double(expectedSide) * 0.72)
        : Int(Double(expectedSide) * 0.68)

    let primary = requestPhotoKitImageJPEG(
        asset: asset,
        targetPixels: clamped,
        deliveryMode: .highQualityFormat,
        allowNetwork: allowNetwork
    )

    if !allowNetwork {
        if primary.inCloudMissing && clamped >= 768 {
            return -20
        }
        if !primary.isDegraded && primary.maxSide >= minAcceptable, let data = primary.data {
            let (ptr, len) = allocateBytes(data)
            outBuf.pointee = ptr
            outLen.pointee = len
            return 0
        }
        // 高清预览禁止用 fastFormat 微缩图冒充，直接交由阶段 2 向 iCloud 请求轻量化预览
        if clamped >= 768 {
            return -20
        }
        // 384px 卡片缩略图兜底尝试本地 fastFormat，仍要求达到最低可接受尺寸，避免把 160px 糊图写死到缓存
        let localFast = requestPhotoKitImageJPEG(
            asset: asset,
            targetPixels: clamped,
            deliveryMode: .fastFormat,
            allowNetwork: false
        )
        if !localFast.isDegraded && localFast.maxSide >= minAcceptable, let data = localFast.data {
            let (ptr, len) = allocateBytes(data)
            outBuf.pointee = ptr
            outLen.pointee = len
            return 0
        }
        return -20
    }

    if !primary.isDegraded && primary.maxSide >= minAcceptable, let data = primary.data {
        let (ptr, len) = allocateBytes(data)
        outBuf.pointee = ptr
        outLen.pointee = len
        return 0
    }

    // 网络失败、超时或云端仍仅返回极低清图时，绝不在高清分支伪装成功并写入持久化磁盘缓存
    return -20
}

private func canDeleteAlbum(_ album: PHAssetCollection) -> Bool {
    album.assetCollectionType == .album && album.assetCollectionSubtype == .albumRegular
        && album.canPerform(.delete)
}

private struct AlbumDeletion: Decodable {
    let id: String
    let title: String
    let assetIds: [String]?
}

@_cdecl("mac_delete_photokit_album")
public func mac_delete_photokit_album(_ json: UnsafePointer<CChar>?) -> Int32 {
    guard let json, let request = try? JSONDecoder().decode(
        AlbumDeletion.self, from: Data(String(cString: json).utf8)
    ) else { return -1 }
    guard PHPhotoLibrary.authorizationStatus(for: .readWrite) == .authorized else { return -10 }
    guard let album = PHAssetCollection.fetchAssetCollections(
        withLocalIdentifiers: [request.id], options: nil
    ).firstObject, canDeleteAlbum(album),
        (album.localizedTitle ?? "未命名相册") == request.title else { return -12 }

    // 只允许删除用户确认时的那批资产，即使数量相同也要核对身份。
    var targets: [PHAsset] = []
    if let ids = request.assetIds {
        let options = PHFetchOptions()
        options.includeHiddenAssets = true
        let assets = PHAsset.fetchAssets(in: album, options: options)
        var expected = Set(ids)
        guard !ids.isEmpty, assets.count == ids.count else { return -12 }
        for index in 0..<assets.count {
            let asset = assets.object(at: index)
            guard expected.remove(asset.localIdentifier) != nil else { return -12 }
            guard asset.canPerform(.delete) else { return -10 }
            targets.append(asset)
        }
    }
    do {
        try PHPhotoLibrary.shared().performChangesAndWait { [targets] in
            if !targets.isEmpty {
                PHAssetChangeRequest.deleteAssets(targets as NSArray)
            }
            PHAssetCollectionChangeRequest.deleteAssetCollections([album] as NSArray)
        }
        return 0
    } catch {
        let code = (error as NSError).code
        return code == PHPhotosError.userCancelled.rawValue || code == NSUserCancelledError ? -11 : -3
    }
}

/// 安全删除系统相册资产（直接移入系统“最近删除”保留 30 天，不触发云端原图下载）。
@_cdecl("mac_delete_photokit_assets")
public func mac_delete_photokit_assets(_ localIdsJsonPtr: UnsafePointer<CChar>?) -> Int32 {
    guard let localIdsJsonPtr else { return -1 }
    let jsonStr = String(cString: localIdsJsonPtr)
    guard let data = jsonStr.data(using: .utf8),
          let localIds = try? JSONDecoder().decode([String].self, from: data),
          !localIds.isEmpty else {
        return -2
    }

    let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    guard status == .authorized || status == .limited else {
        return -10
    }

    let assets = PHAsset.fetchAssets(withLocalIdentifiers: localIds, options: nil)
    guard assets.count > 0 else { return 0 }

    let semaphore = DispatchSemaphore(value: 0)
    final class DeleteOutcomeBox: @unchecked Sendable {
        var resultCode: Int32 = -3
    }
    let outcomeBox = DeleteOutcomeBox()

    PHPhotoLibrary.shared().performChanges({
        PHAssetChangeRequest.deleteAssets(assets)
    }) { success, error in
        if success {
            outcomeBox.resultCode = 0
        } else if let nsErr = error as NSError?,
                  nsErr.code == PHPhotosError.userCancelled.rawValue || nsErr.code == NSUserCancelledError {
            outcomeBox.resultCode = -11
        } else {
            outcomeBox.resultCode = -3
        }
        semaphore.signal()
    }

    semaphore.wait()
    return outcomeBox.resultCode
}
