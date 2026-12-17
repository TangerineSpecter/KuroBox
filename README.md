# 黑猫相册 · KuroBox（macOS 桌面端）

![Version](https://img.shields.io/badge/version-v1.0.0-A95140?style=flat-square)
![Platform](https://img.shields.io/badge/macOS-15%2B%20%7C%20Apple%20Silicon-1C1B17?style=flat-square&logo=apple&logoColor=F7F3E9)
![Tauri](https://img.shields.io/badge/Tauri-2.0-3C5D7A?style=flat-square&logo=tauri&logoColor=white)
![Vue](https://img.shields.io/badge/Vue-3%20%2B%20TypeScript-4B7A5E?style=flat-square&logo=vuedotjs&logoColor=white)
![Rust](https://img.shields.io/badge/Engine-Rust%20%2B%20Swift%20Bridge-C57B45?style=flat-square&logo=rust&logoColor=white)
![Offline](https://img.shields.io/badge/Privacy-100%25%20%E6%9C%AC%E5%9C%B0%E7%A6%BB%E7%BA%BF-D6B86C?style=flat-square&labelColor=1C1B17)
![License](https://img.shields.io/badge/License-MIT-8C8577?style=flat-square)

面向 **macOS 桌面端（Apple Silicon 优先，兼容 macOS 15 ~ 27+）** 的本地离线智能照片清理软件第一版架构。基于 **Tauri 2.0 + Vue 3 + Rust 核心引擎 + 极薄 Swift 原生桥接层（MacBridge）** 搭建，支持 100GB+ 大图库流式扫描、硬件缩略图解码、`thumb://` 异步协议传输与安全清理。

---

## 一、快速启动（macOS）

### 1. 环境自检

```bash
./scripts/doctor.sh
```

需要具备：Node.js 20+、pnpm、Rust / Cargo、Xcode Command Line Tools（无需完整 Xcode IDE）。

### 2. 本地一键启动

```bash
# 启动 Tauri 2.0 macOS 原生桌面端（含热更新）
./scripts/dev.sh

# 仅启动前端桌面界面预览（不编译 Rust，适合纯 UI 迭代）
./scripts/dev.sh --web

# 执行 Swift + TypeScript + Vite + Rust 全链路构建校验
./scripts/dev.sh --check

# 打包发布版 macOS .app / .dmg
./scripts/dev.sh --build
```

---

## 二、分层架构与工程目录

```text
KuroBox/
├── scripts/                             # 本地开发与环境自检脚本
│   ├── dev.sh                           # 一键启动 / 预览 / 校验 / 打包脚本
│   └── doctor.sh                        # macOS 工具链自检脚本
├── swift-bridge/                        # 独立 Swift Package（C ABI 静态库 libMacBridge.a）
│   ├── Package.swift
│   └── Sources/
│       ├── CMacBridge/include/mac_bridge.h  # C ABI 结构体契约
│       └── MacBridge/
│           ├── MacBridgeTypes.swift     # 能力探测与统一内存释放
│           ├── ImageIOBridge.swift      # 本地 HEIC / RAW 硬件直出缩略图解码
│           ├── PhotoKitBridge.swift     # 系统相册枚举、iCloud 零原图下载缩略图、安全删除
│           ├── VisionBridge.swift       # 单次复合 Vision（FeaturePrint/美学/isUtility/分类/二维码/OCR/人脸）
│           └── FoundationAI.swift       # macOS 26/27 端侧 Foundation Models 语义复核（带版本降级）
├── src-tauri/                           # Tauri 2.0 桌面壳与 Rust 核心引擎
│   ├── build.rs                         # 自动编译 swift-bridge 并静态链接系统 Frameworks
│   ├── tauri.conf.json                  # macOS Overlay 标题栏与桌面窗口配置
│   ├── Info.plist                       # NSPhotoLibraryUsageDescription 隐私声明
│   └── src/
│       ├── protocol/thumb.rs            # thumb://localhost/{id} 异步自定义缩略图协议（零 Base64）
│       ├── scanner/                     # MediaSource 统一抽象（LocalDirectorySource + PhotoKitSource）
│       ├── pipeline/                    # Stage 0 ~ Stage 5 有界并发流式分析流水线
│       ├── engine/                      # 完全去重 / dHash 聚类 / 连拍优选打分 / 废片规则引擎
│       ├── db/                          # SQLite (WAL 模式) Schema 与增量查询仓储
│       ├── ffi/swift_bridge.rs          # Rust <-> Swift unsafe extern "C" 安全封装
│       └── commands/                    # Tauri IPC 强类型命令层（scan / library / settings）
├── src/                                 # Vue 3 + TypeScript + Tailwind CSS + Pinia 纯桌面前端
│   ├── api/                             # Tauri invoke/listen 强类型封装与演示降级
│   ├── stores/                          # Pinia 状态（library / cleanup / settings）
│   ├── components/
│   │   ├── layout/                      # macOS 标题栏与左侧边栏
│   │   ├── mascot/PlushCatBox.vue       # 纸箱黑猫动效吉祥物
│   │   ├── gallery/                     # VirtualGallery(@tanstack/vue-virtual) / SimilarGroupCard / UtilityCleanupView
│   │   └── modals/                      # CleanupModal / SettingsModal / ScanSourceModal
│   └── views/                           # 整理工作台 / 照片库分析 / 智能去重审查 / 我的相册 / 划一划
└── docs/                                # 原始交互设计稿与 V1.1 技术架构方案文档
```

---

## 三、核心工程红线

1. **零 Base64 缩略图流**：画廊缩略图统一经 `thumb://localhost/{asset_id}` 异步协议直出，避免 IPC 与 WebView 内存暴涨。
2. **iCloud 零原图下载**：系统“照片”图库采用两阶段 `fastFormat` 缩略图拉取与 `PHAssetResource` 无下载体积读取，严禁拉取云端原图与原视频。
3. **安全防误删机制**：本地文件通过 `trash` crate 移入 macOS 废纸篓，系统相册通过 `PHAssetChangeRequest.deleteAssets` 移入「最近删除」（保留 30 天），永不静默永久删除；文档、白板与小票类仅归类展示、绝不默认勾选。
4. **纯 macOS 桌面端体验**：原生 Overlay 标题栏、侧边栏导航、键盘 `← → ↑ ↓` 划一划极速筛选（弹窗打开时自动暂停快捷键）。
