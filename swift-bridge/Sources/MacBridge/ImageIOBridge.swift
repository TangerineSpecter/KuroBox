import AVFoundation
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

private struct MediaMetadataDTO: Encodable {
    let width: Int
    let height: Int
    let duration: Double
    let takenAt: Int64
    let hasCameraExif: Bool
    var make: String?
    var model: String?
}

private func parseExifDateString(_ raw: String) -> Int64? {
    let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty else { return nil }
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.timeZone = TimeZone.current
    formatter.dateFormat = "yyyy:MM:dd HH:mm:ss"
    if let date = formatter.date(from: trimmed) {
        return Int64(date.timeIntervalSince1970)
    }
    formatter.dateFormat = "yyyy-MM-dd HH:mm:ss"
    if let date = formatter.date(from: trimmed) {
        return Int64(date.timeIntervalSince1970)
    }
    return nil
}

internal func encodeCGImageAsJPEG(_ cgImage: CGImage, quality: CGFloat = 0.82) -> Data? {
    let mutableData = NSMutableData()
    guard let destination = CGImageDestinationCreateWithData(
        mutableData as CFMutableData,
        UTType.jpeg.identifier as CFString,
        1,
        nil
    ) else {
        return nil
    }
    let options: [CFString: Any] = [
        kCGImageDestinationLossyCompressionQuality: quality
    ]
    CGImageDestinationAddImage(destination, cgImage, options as CFDictionary)
    guard CGImageDestinationFinalize(destination) else {
        return nil
    }
    return mutableData as Data
}

/// 零完整解码读取本地图片 EXIF 或本地视频的宽高、时长、拍摄时间与相机标识。
@_cdecl("mac_read_media_metadata")
public func mac_read_media_metadata(
    _ filePathPtr: UnsafePointer<CChar>?,
    _ isVideo: Bool,
    _ outJsonPtr: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
    guard let filePathPtr, let outJsonPtr else { return -1 }

    let path = String(cString: filePathPtr)
    let url = URL(fileURLWithPath: path)

    if isVideo {
        let asset = AVURLAsset(url: url)
        let durationSec = asset.duration.isNumeric ? max(0.0, CMTimeGetSeconds(asset.duration)) : 0.0
        var width = 0
        var height = 0
        if let track = asset.tracks(withMediaType: .video).first {
            let transformed = track.naturalSize.applying(track.preferredTransform)
            width = Int(abs(transformed.width).rounded())
            height = Int(abs(transformed.height).rounded())
        }

        var takenAt: Int64 = 0
        let creationItems = AVMetadataItem.metadataItems(
            from: asset.commonMetadata,
            withKey: AVMetadataKey.commonKeyCreationDate,
            keySpace: AVMetadataKeySpace.common
        )
        if let first = creationItems.first {
            if let date = first.dateValue {
                takenAt = Int64(date.timeIntervalSince1970)
            } else if let str = first.stringValue {
                let iso = ISO8601DateFormatter()
                if let d = iso.date(from: str) {
                    takenAt = Int64(d.timeIntervalSince1970)
                }
            }
        }

        let dto = MediaMetadataDTO(
            width: width,
            height: height,
            duration: durationSec,
            takenAt: takenAt,
            hasCameraExif: false
        )
        guard let json = encodeJSON(dto), let cStr = allocateCString(json) else { return -2 }
        outJsonPtr.pointee = cStr
        return 0
    }

    let sourceOptions: [CFString: Any] = [kCGImageSourceShouldCache: false]
    guard let source = CGImageSourceCreateWithURL(url as CFURL, sourceOptions as CFDictionary) else {
        return -2
    }

    let props = (CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any]) ?? [:]
    var width = (props[kCGImagePropertyPixelWidth] as? NSNumber)?.intValue ?? 0
    var height = (props[kCGImagePropertyPixelHeight] as? NSNumber)?.intValue ?? 0
    let orientation = (props[kCGImagePropertyOrientation] as? NSNumber)?.intValue ?? 1
    if orientation >= 5 && orientation <= 8 {
        swap(&width, &height)
    }

    let exifDict = props[kCGImagePropertyExifDictionary] as? [CFString: Any]
    let tiffDict = props[kCGImagePropertyTIFFDictionary] as? [CFString: Any]

    var takenAt: Int64 = 0
    if let orig = exifDict?[kCGImagePropertyExifDateTimeOriginal] as? String,
       let ts = parseExifDateString(orig) {
        takenAt = ts
    } else if let digi = exifDict?[kCGImagePropertyExifDateTimeDigitized] as? String,
              let ts = parseExifDateString(digi) {
        takenAt = ts
    } else if let tiffDt = tiffDict?[kCGImagePropertyTIFFDateTime] as? String,
              let ts = parseExifDateString(tiffDt) {
        takenAt = ts
    }

    let hasCameraExif =
        (tiffDict?[kCGImagePropertyTIFFMake] as? String)?.isEmpty == false ||
        (tiffDict?[kCGImagePropertyTIFFModel] as? String)?.isEmpty == false ||
        (exifDict?[kCGImagePropertyExifLensModel] as? String)?.isEmpty == false

    let dto = MediaMetadataDTO(
        width: width,
        height: height,
        duration: 0.0,
        takenAt: takenAt,
        hasCameraExif: hasCameraExif,
        make: tiffDict?[kCGImagePropertyTIFFMake] as? String,
        model: tiffDict?[kCGImagePropertyTIFFModel] as? String
    )
    guard let json = encodeJSON(dto), let cStr = allocateCString(json) else { return -3 }
    outJsonPtr.pointee = cStr
    return 0
}

/// 使用 macOS ImageIO 硬件直出本地 HEIC / RAW / JPG / PNG 缩略图，避免解码全尺寸原图占用内存。
@_cdecl("mac_decode_thumbnail")
public func mac_decode_thumbnail(
    _ filePathPtr: UnsafePointer<CChar>?,
    _ maxPixelSize: UInt32,
    _ outBuf: UnsafeMutablePointer<UnsafeMutablePointer<UInt8>?>?,
    _ outLen: UnsafeMutablePointer<Int>?
) -> Int32 {
    guard let filePathPtr, let outBuf, let outLen else {
        return -1
    }

    let path = String(cString: filePathPtr)
    let url = URL(fileURLWithPath: path)
    let sourceOptions: [CFString: Any] = [
        kCGImageSourceShouldCache: false
    ]

    guard let source = CGImageSourceCreateWithURL(url as CFURL, sourceOptions as CFDictionary) else {
        return -2
    }

    let targetPixels = max(64, Int(maxPixelSize))
    let thumbOptions: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageIfAbsent: true,
        kCGImageSourceCreateThumbnailFromImageAlways: targetPixels >= 768,
        kCGImageSourceThumbnailMaxPixelSize: targetPixels,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceShouldCacheImmediately: true
    ]

    let cgImage = CGImageSourceCreateThumbnailAtIndex(source, 0, thumbOptions as CFDictionary)
        ?? CGImageSourceCreateThumbnailAtIndex(
            source,
            0,
            [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceThumbnailMaxPixelSize: targetPixels,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true
            ] as CFDictionary
        )

    guard let image = cgImage, let jpegData = encodeCGImageAsJPEG(image) else {
        return -3
    }

    let (ptr, len) = allocateBytes(jpegData)
    outBuf.pointee = ptr
    outLen.pointee = len
    return 0
}

/// 使用 AVFoundation 提取本地视频首帧封面缩略图（仅解码单帧，绝不整片解码）。
@_cdecl("mac_decode_video_thumbnail")
public func mac_decode_video_thumbnail(
    _ filePathPtr: UnsafePointer<CChar>?,
    _ maxPixelSize: UInt32,
    _ outBuf: UnsafeMutablePointer<UnsafeMutablePointer<UInt8>?>?,
    _ outLen: UnsafeMutablePointer<Int>?
) -> Int32 {
    guard let filePathPtr, let outBuf, let outLen else {
        return -1
    }

    let path = String(cString: filePathPtr)
    let url = URL(fileURLWithPath: path)
    let asset = AVURLAsset(url: url)

    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    let targetPixels = max(64, Int(maxPixelSize))
    generator.maximumSize = CGSize(width: targetPixels, height: targetPixels)
    generator.requestedTimeToleranceBefore = .positiveInfinity
    generator.requestedTimeToleranceAfter = .positiveInfinity

    let primaryTime = CMTime(seconds: 0.1, preferredTimescale: 600)
    let zeroTime = CMTime.zero

    let cgImage = (try? generator.copyCGImage(at: primaryTime, actualTime: nil))
        ?? (try? generator.copyCGImage(at: zeroTime, actualTime: nil))

    guard let image = cgImage, let jpegData = encodeCGImageAsJPEG(image, quality: 0.80) else {
        return -2
    }

    let (ptr, len) = allocateBytes(jpegData)
    outBuf.pointee = ptr
    outLen.pointee = len
    return 0
}
