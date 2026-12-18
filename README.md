# 黑猫相册 · KuroBox（macOS 桌面端）

![Version](https://img.shields.io/github/v/release/TangerineSpecter/KuroBox?color=A95140&label=version&style=flat-square)
![Platform](https://img.shields.io/badge/macOS-15%2B%20%7C%20Apple%20Silicon-1C1B17?style=flat-square&logo=apple&logoColor=F7F3E9)
![Tauri](https://img.shields.io/badge/Tauri-2.0-3C5D7A?style=flat-square&logo=tauri&logoColor=white)
![Vue](https://img.shields.io/badge/Vue-3%20%2B%20TypeScript-4B7A5E?style=flat-square&logo=vuedotjs&logoColor=white)
![Rust](https://img.shields.io/badge/Engine-Rust%20%2B%20Swift%20Bridge-C57B45?style=flat-square&logo=rust&logoColor=white)
![Offline](https://img.shields.io/badge/Photo%20analysis-%E6%9C%AC%E5%9C%B0%E7%A6%BB%E7%BA%BF-D6B86C?style=flat-square&labelColor=1C1B17)
![License](https://img.shields.io/badge/License-MIT-8C8577?style=flat-square)

**黑猫相册（KuroBox）** 是一款专为 **macOS 桌面端（仅支持 Apple Silicon，兼容 macOS 15 ~ 27+）** 打造的本地离线智能照片清理与整理工作台。基于 **Tauri 2.0 + Vue 3 + Rust 核心引擎 + 极薄 Swift 原生桥接层（MacBridge）** 构建，支持系统“照片”图库全量索引与多本地目录/移动硬盘扫描、BLAKE3 与感知哈希智能去重、Apple Silicon Vision AI 废片审查、iCloud 默认免原图下载的高清预览，以及安全可逆的清理闭环。

![黑猫相册桌面端预览](./docs/preview.png)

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

# 仅启动前端桌面界面预览（不编译 Rust，内置演示数据，适合纯 UI 迭代）
./scripts/dev.sh --web

# 执行 Swift + TypeScript + Vite + Rust 全链路构建校验
./scripts/dev.sh --check

# 本地打包 macOS .app / .dmg（未注入正式更新公钥）
./scripts/dev.sh --build
```

桌面端默认在启动 8 秒后及每 6 小时访问 GitHub 检查版本，可在偏好设置关闭。照片分析仍在本机完成。发布前请阅读[自动更新与发布技术方案](./docs/自动更新与发布技术方案.md)，用 `pnpm release --dry-run` 预览下一版本。

> **提示（系统“照片”图库权限）**：以 `./scripts/dev.sh` 开发模式运行裸二进制时，macOS TCC 相册权限会归属到启动它的宿主终端或 IDE；如需以独立 `.app` 身份触发系统“黑猫相册想要访问您的照片”原生授权弹窗，可执行 `./scripts/dev.sh --build` 并打开生成的 `KuroBox.app`。

---

## 二、核心功能

1. **整理工作台与照片库分析**
   - 接入真实图库统计（本地 / iCloud 云端占比、已安全释放空间、往年今日、本周 / 本月 / 本年未整理待办）；
   - **照片库小发现 & 历年逐月拍摄活跃度**：支持按有记录年份自由切换，精确对比当年各月拍摄峰值，并联动高亮年度拍摄分布。
2. **智能去重与废片审查**
   - **四维聚类去重**：BLAKE3 字节级完全重复、同目录同名 `RAW + JPG` 双份配对、5 分钟时间窗连拍抓拍（含闭眼/微笑人脸优选打分）、dHash / Vision FeaturePrint 视觉相似及同封面重复视频识别；
   - **低价值废片分流**：支持离线规则与 Apple Silicon NPU Vision AI（美学分、二维码、OCR 关键字），过期取件码/严重模糊自动建议清理，**报销单、文档与小票默认不勾选保护**；
   - **虚拟滚动画廊**：基于 `@tanstack/vue-virtual` 支撑数万级图库流畅检索、按体积/时间排序与批量整理。
3. **我的相册（本地目录 + macOS 系统自建相册）**
   - 支持挂接多个本地目录 / 移动硬盘 / NAS（增量重扫、自动修剪缺失文件、移除数据源不删原图）；
   - 实时读取 macOS 系统自建相册，支持按相册精确过滤展示真实照片与视频，以及 **Live Photos 转静态图瘦身**。
4. **划一划极速筛选 & 全局高清原比例灯箱**
   - 桌面端打开「偏好设置 → 增强内容分类」，选择「下载并开启」。首次从 Hugging Face 获取约 89 MiB 的 SigLIP 2 图像模型。网络不可用时，可从[固定版本的 Core ML 仓库](https://huggingface.co/Crjstobal/siglip2-base-patch16-256-coreml/tree/29d54f0126e84c6dd21cd20126fdd0e5e6c226dc)取得完整的 `SigLIPImage.mlpackage` 后点击「离线导入」，选择包含该模型包的上级目录。两种方式均会验证文件的 SHA-256。无需下载文本模型。
   - 开启后自动处理已有图片，后续扫描只补齐缺失或变化的编码。进入「划一划 → 分类筛选」可多选标签。点击「找相似」只浏览语义相近的图片，不会自动选中或清理。暂停自动分类会保留已有标签和索引。移除模型会清除应用保存的增强模型、向量和对应标签，保留原图和原有系统分析结果。
   - 模型输入为缩略图，照片和向量均在本机处理。分类结果仅作参考。有关标签、索引和调试命令，见[技术架构方案](./docs/技术架构方案文档.md)。
   - 划一划支持 `← →` 切图、`Space` 保留并标已整理、`↑` 标记待删、`↓` 直接安全删除；
   - **全局高清大图灯箱**：工作台弹窗、智能去重对比、废片审查、虚拟画廊与划一划均支持点击**放大查看**，以真实原始比例展示 `1024px` 高清预览，支持 `← →` 切换候选、`Z` / 点击 `2x` 放大拖拽看细节、`Space` 同步改标待删/保留、`Esc` 分层关闭。

---

## 三、分层架构与工程目录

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
│           ├── ImageIOBridge.swift      # ImageIO 图片与 AVFoundation 视频元数据/封面硬解
│           ├── PhotoKitBridge.swift     # 全量/按相册枚举、高质量预览(4s超时取消)、安全删除
│           ├── VisionBridge.swift       # 单次复合 Vision（FeaturePrint/美学/isUtility/分类/二维码/OCR/人脸）
│           └── FoundationAI.swift       # macOS 26/27 端侧 Foundation Models 语义复核（带版本降级）
├── src-tauri/                           # Tauri 2.0 桌面壳与 Rust 核心引擎
│   ├── build.rs                         # 自动编译 swift-bridge 并静态链接系统 Frameworks
│   ├── tauri.conf.json                  # macOS Overlay 标题栏与 1240×824 桌面窗口配置
│   ├── Info.plist                       # NSPhotoLibraryUsageDescription 隐私声明
│   └── src/
│       ├── protocol/thumb.rs            # thumb://localhost/{id}(?size=hd) 异步预览、4路云端限流与 LRU 缓存
│       ├── scanner/                     # MediaSource 统一抽象（LocalDirectorySource + PhotoKitSource）
│       ├── pipeline/                    # Stage 0 ~ Stage 5 有界并发流式分析流水线
│       ├── engine/                      # 完全去重 / dHash+向量聚类 / 连拍优选打分 / 废片规则引擎
│       ├── db/                          # SQLite (WAL 模式) Schema、分页检索与多数据源清理日志仓储
│       ├── ffi/swift_bridge.rs          # Rust <-> Swift unsafe extern "C" 安全封装
│       └── commands/                    # Tauri IPC 强类型命令层（scan / library / settings）
├── src/                                 # Vue 3 + TypeScript + Tailwind CSS + Pinia 纯桌面前端
│   ├── api/                             # Tauri invoke/listen/opener 强类型封装与演示降级
│   ├── stores/                          # Pinia 状态（library / cleanup / settings / lightbox）
│   ├── components/
│   │   ├── layout/                      # macOS 标题栏与左侧黑金铭牌导航边栏
│   │   ├── mascot/PlushCatBox.vue       # 纸箱黑猫动效吉祥物
│   │   ├── gallery/                     # VirtualGallery(@tanstack/vue-virtual) / SimilarGroupCard / UtilityCleanupView
│   │   └── modals/                      # CleanupModal / PhotoLightboxModal / SettingsModal / ScanSourceModal
│   └── views/                           # 整理工作台 / 照片库分析 / 智能去重审查 / 我的相册 / 划一划
└── docs/                                # 软件效果预览图（preview.png）与技术架构方案文档
```

---

## 四、核心工程红线

1. **零 Base64 缩略图流**：画廊与大图预览统一经 `thumb://localhost/{asset_id}`（支持 `?size=hd` 1024px 高清预览与 `400` 张磁盘 LRU 上限）异步直出，避免 IPC 与 WebView 内存暴涨。
2. **iCloud 默认不下载原图**：系统“照片”图库采用 `PHAssetResource` 无下载体积读取与本地优先高质量预览（仅在本地高清副本缺失时按最高 `1024px` 触发受控 4 路并发、4 秒硬超时取消预览拉取），不使用 `PHImageManagerMaximumSize`。划一划和放大查看会自动播放本地 GIF。仅在用户点击「从 iCloud 加载动图」后读取该张云端 GIF 原文件，最多 32 MiB，超时 30 秒。列表和相邻预加载只使用静态预览。
3. **安全防误删机制**：本地文件通过 `trash` crate 移入 macOS 废纸篓，系统相册通过 `PHAssetChangeRequest.deleteAssets` 移入「最近删除」（保留 30 天），永不静默永久删除；系统弹窗点击「不允许」取消删除时严格保留原队列与记录；文档、白板与小票类仅归类展示、绝不默认勾选。
4. **纯 macOS 桌面端体验**：原生 Overlay 标题栏、侧边栏导航、划一划与高清灯箱快捷键协同，弹窗打开时自动暂停划一划热键并支持 `Esc` 分层关闭。
