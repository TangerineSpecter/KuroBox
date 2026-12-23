use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    if target_os == "macos" {
        assert_eq!(
            env::var("TARGET").as_deref(),
            Ok("aarch64-apple-darwin"),
            "KuroBox 仅支持 Apple Silicon，请使用 aarch64-apple-darwin 目标"
        );
        build_and_link_swift_bridge();
    }

    tauri_build::build();
}

fn build_and_link_swift_bridge() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR missing"));
    let swift_pkg_dir = manifest_dir
        .parent()
        .expect("workspace root missing")
        .join("swift-bridge");

    println!("cargo:rerun-if-changed={}", swift_pkg_dir.join("Package.swift").display());
    println!("cargo:rerun-if-changed={}", swift_pkg_dir.join("Sources").display());

    let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());
    let swift_config = if profile == "release" { "release" } else { "debug" };

    let mut build_cmd = Command::new("swift");
    build_cmd
        .arg("build")
        .arg("--disable-sandbox")
        .arg("-c")
        .arg(swift_config)
        .arg("--package-path")
        .arg(&swift_pkg_dir);

    let status = build_cmd
        .status()
        .expect("failed to execute `swift build` — 请确认已安装 Xcode Command Line Tools");
    assert!(
        status.success(),
        "`swift build` failed for swift-bridge (status: {status})"
    );

    let bin_path_out = Command::new("swift")
        .arg("build")
        .arg("--disable-sandbox")
        .arg("-c")
        .arg(swift_config)
        .arg("--package-path")
        .arg(&swift_pkg_dir)
        .arg("--show-bin-path")
        .output()
        .expect("failed to query `swift build --show-bin-path`");
    assert!(
        bin_path_out.status.success(),
        "`swift build --show-bin-path` failed"
    );

    let bin_path = String::from_utf8(bin_path_out.stdout)
        .expect("invalid utf-8 from swift --show-bin-path")
        .trim()
        .to_string();

    println!("cargo:rustc-link-search=native={bin_path}");
    println!("cargo:rustc-link-lib=static=MacBridge");

    // 链接系统 Swift 运行时与 macOS 原生视觉/相册框架
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");

    // 查找 Xcode/CLT Swift 运行时库目录（用于静态库依赖的 Swift compatibility 库）
    if let Ok(output) = Command::new("swiftc").arg("-print-target-info").output() {
        if output.status.success() {
            if let Ok(info) = String::from_utf8(output.stdout) {
                if let Some(lib_dir) = extract_swift_runtime_dir(&info) {
                    println!("cargo:rustc-link-search=native={lib_dir}");
                }
            }
        }
    }

    for framework in [
        "Foundation",
        "AppKit",
        "WebKit",
        "CoreGraphics",
        "ImageIO",
        "CoreImage",
        "CoreML",
        "Vision",
        "Photos",
        "AVFoundation",
        "UniformTypeIdentifiers",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}

fn extract_swift_runtime_dir(target_info_json: &str) -> Option<String> {
    // 简单解析 target-info JSON 中的 "runtimeLibraryPaths": ["..."]
    let marker = "\"runtimeLibraryPaths\"";
    let idx = target_info_json.find(marker)?;
    let rest = &target_info_json[idx + marker.len()..];
    let bracket_start = rest.find('[')?;
    let after_bracket = &rest[bracket_start + 1..];
    let first_quote = after_bracket.find('"')?;
    let after_first = &after_bracket[first_quote + 1..];
    let second_quote = after_first.find('"')?;
    Some(after_first[..second_quote].replace("\\/", "/"))
}
