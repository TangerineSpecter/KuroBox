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

/// 零分配手写 EXIF 日期解析器（支持 `YYYY:MM:DD HH:MM:SS` 与 `YYYY-MM-DD HH:MM:SS`），替代热路径重复构造 DateFormatter。
internal func parseExifDateString(_ raw: String) -> Int64? {
    let bytes = Array(raw.trimmingCharacters(in: .whitespacesAndNewlines).utf8)
    guard bytes.count >= 19 else { return nil }
    func d2(_ i: Int) -> Int? {
        let a = Int(bytes[i]) - 48
        let b = Int(bytes[i + 1]) - 48
        guard (0...9).contains(a), (0...9).contains(b) else { return nil }
        return a * 10 + b
    }
    guard let yHi = d2(0), let yLo = d2(2),
          let mo = d2(5), let da = d2(8),
          let hr = d2(11), let mi = d2(14), let se = d2(17) else {
        return nil
    }
    let sep1 = bytes[4], sep2 = bytes[7]
    let validDateSep = (sep1 == 58 && sep2 == 58) || (sep1 == 45 && sep2 == 45) // ':' or '-'
    guard validDateSep, bytes[10] == 32, bytes[13] == 58, bytes[16] == 58 else {
        return nil
    }
    let year = yHi * 100 + yLo
    guard year >= 1970, year <= 2100, (1...12).contains(mo), (1...31).contains(da),
          (0...23).contains(hr), (0...59).contains(mi), (0...59).contains(se) else {
        return nil
    }
    // 校验当月合法天数（处理闰年 2 月）
    let isLeap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
    let dim = [31, isLeap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][mo - 1]
    guard da <= dim else { return nil }

    var tm = tm()
    tm.tm_year = Int32(year - 1900)
    tm.tm_mon = Int32(mo - 1)
    tm.tm_mday = Int32(da)
    tm.tm_hour = Int32(hr)
    tm.tm_min = Int32(mi)
    tm.tm_sec = Int32(se)
    tm.tm_isdst = -1
    let ts = mktime(&tm)
    return ts == -1 ? nil : Int64(ts)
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
        let asset = AVURLAsset(
            url: url,
            options: [AVURLAssetPreferPreciseDurationAndTimingKey: false]
        )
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
