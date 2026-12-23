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
   - 桌面端打开「偏好设置 → 增强内容分类」，选择「下载并开启」。首次从 GitHub 下载约 82 MB 的[离线分类包](https://github.com/TangerineSpecter/KuroBox/releases/download/siglip2-int8-v1/SigLIP2-offline.zip)，自动校验并解压。已导入同一版本的用户无需重复下载。也可手动下载并解压，点击「离线导入」，选择解压得到的 `SigLIP2` 文件夹。两种方式均会验证模型文件的 SHA-256。
   - 开启后自动处理已有图片，后续扫描只补齐缺失或变化的编码。进入「划一划 → 分类筛选」可多选标签。点击「找相似」只浏览语义相近的图片，不会自动选中或清理。暂停自动分类会保留已有标签和索引。移除模型会清除应用保存的增强模型、向量和对应标签，保留原图和原有系统分析结果。
   - 模型输入为缩略图，照片和向量均在本机处理。分类结果仅作参考。有关标签、索引和调试命令，见[技术架构方案](./docs/技术架构方案文档.md)。
   - 划一划支持 `← →` 切图、`Space` 保留并标已整理、`↑` 标记待删、`↓` 直接安全删除；
   - **全局高清大图灯箱**：工作台弹窗、智能去重对比、废片审查、虚拟画廊与划一划均支持点击**放大查看**，以真实原始比例展示 `1024px` 高清预览，支持 `← →` 切换候选、`Z` / 点击 `2x` 放大拖拽看细节、`Space` 同步改标待删/保留、`Esc` 分层关闭。

---

## 原图查看与漫画上色

- **原图查看**　桌面版打开静态照片大图，点击「加载高清原图」。默认手动加载。偏好设置还可以选择放大时加载、查看大图时加载或仅本地资源。扫描和相邻预加载仅使用缩略图或预览图。高清查看与上色使用系统“照片”的当前编辑版本，独立备份请选「原片另存为」，它会导出未修改的原片。系统可回收 iCloud 缓存。
- **筛选**　刷新图库后在「划一划 → 分类筛选」查看黑白、低饱和度、局部彩色、彩色和可上色图片。开启增强内容分类可识别线稿、黑白漫画、素描及黑白摄影。已有增强分类的图库会复用图像向量。仅黑白且符合漫画或线稿条件的图片默认可上色，允许手工确认或排除，完整图片检出颜色时跳过。
- **模型**　点击「偏好设置 → 漫画上色」下载或导入 [ColorUNet-Manga-61M](https://huggingface.co/PianoNic/ColorUNet-Manga-61M/tree/effe966e86dcdb563dbdb9bf071a8991d5ccd26e/onnx)（PianoNic，MIT）。基础包需要 `colorizer-ref-fp16.onnx` 和 `null-tokens.bin`，参考封面另需 `ref-encoder-fp16.onnx`。选择包含这些文件的目录，应用会核对 SHA-256。首次编译 Rust 时需要获取 ONNX Runtime 静态库。上色在 CPU 本地执行，SigLIP 使用 Core ML。
- **上色**　大图底部「AI 上色」支持快速预览、原尺寸上色、色彩强度和左右对比。极速与标准的网络输入长边为 512、768 像素，超清在大图上额外融合 1024 像素分块。可从已加载彩页选择封面，本地同目录优先匹配 cover、封面或首张编号彩页。颜色可能与原著有差异。单图解码上限为 6400 万像素，动图和视频不参与。
- **保存**　另存为、保存至原图目录或添加系统相册副本，均不覆盖原图。批量导出使用独立勾选，初始范围为大图列表已加载的静态图片，可加载整个本地扫描目录。可保留目录层级、复制彩页原片、跳过已有导出记录、输出到文件夹或 ZIP。重名文件不会覆盖。批量从 iCloud 下载需单独勾选。导出记录按来源版本保留，外部移动或删除后可取消「跳过已导出」。ZIP 内文件不单独建档。缓存默认保留 7 天、上限 1 GB，执行图片任务时清理，偏好设置可手动清除。
- **本地验证**　将两个离线包放在仓库下的 `.kurobox/SigLIP2`、`.kurobox/ColorUNet`，保留 `.kurobox/SigLIP2-offline.zip`。在 `src-tauri` 目录运行 `KURO_SIGLIP_FIXTURE=../.kurobox/SigLIP2 KURO_COLOR_DIR=../.kurobox/ColorUNet cargo test -- --include-ignored`。模型文件不进入版本库。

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
