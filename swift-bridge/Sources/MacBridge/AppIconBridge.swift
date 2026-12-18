import AppKit
import Foundation

@_cdecl("mac_set_app_icon_svg")
public func mac_set_app_icon_svg(_ bytes: UnsafePointer<UInt8>?, _ len: Int) -> Int32 {
    guard let bytes, len > 0 else { return -1 }
    let data = Data(bytes: bytes, count: len)
    guard let svgImage = NSImage(data: data) else { return -2 }

    let targetSize = 512
    guard let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: targetSize,
        pixelsHigh: targetSize,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    ) else {
        return -3
    }
    rep.size = NSSize(width: targetSize, height: targetSize)

    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSColor.clear.set()
    NSRect(x: 0, y: 0, width: targetSize, height: targetSize).fill()
    svgImage.draw(
        in: NSRect(x: 0, y: 0, width: targetSize, height: targetSize),
        from: .zero,
        operation: .sourceOver,
        fraction: 1.0
    )
    NSGraphicsContext.restoreGraphicsState()

    let bitmapImage = NSImage(size: NSSize(width: targetSize, height: targetSize))
    bitmapImage.addRepresentation(rep)

    if Thread.isMainThread {
        NSApplication.shared.applicationIconImage = bitmapImage
    } else {
        DispatchQueue.main.async {
            NSApplication.shared.applicationIconImage = bitmapImage
        }
    }
    return 0
}
