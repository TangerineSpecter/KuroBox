// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "MacBridge",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .library(
            name: "MacBridge",
            type: .static,
            targets: ["MacBridge"]
        )
    ],
    targets: [
        .target(
            name: "CMacBridge",
            path: "Sources/CMacBridge",
            publicHeadersPath: "include"
        ),
        .target(
            name: "MacBridge",
            dependencies: ["CMacBridge"],
            path: "Sources/MacBridge",
            linkerSettings: [
                .linkedFramework("Foundation"),
                .linkedFramework("AppKit"),
                .linkedFramework("WebKit"),
                .linkedFramework("CoreGraphics"),
                .linkedFramework("ImageIO"),
                .linkedFramework("CoreImage"),
                .linkedFramework("Vision"),
                .linkedFramework("Photos"),
                .linkedFramework("AVFoundation"),
                .linkedFramework("UniformTypeIdentifiers")
            ]
        ),
        .testTarget(name: "MacBridgeTests", dependencies: ["MacBridge"])
    ]
)
