import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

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
        kCGImageSourceCreateThumbnailFromImageAlways: false,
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
