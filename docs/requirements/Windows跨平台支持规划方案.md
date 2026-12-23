# 黑猫相册（KuroBox）Windows 跨平台支持规划方案

> 适用范围：基于 **KuroBox v1.0.3+** 代码现状，在保持现有 **macOS 15+（Apple Silicon）** 原生体验与性能红线不变的前提下，为 KuroBox 增加 **Windows 10 / 11（x64）** 桌面端支持。  
> 文档定位：架构抽象、模型与系统能力映射（含图文混合搜图与全文 OCR）、模型分发策略、CI/CD 自动打包与兼容性排查清单。

---

## 一、总体目标与架构原则

1. **双端同源、核心复用**：前端（Vue 3 + TypeScript + Tailwind + Pinia）、桌面壳（Tauri 2.0）与 Rust 核心引擎（扫描调度、SQLite + FTS5 全文索引、`usearch` 向量索引、`engine/search.rs` 图文混合 RRF 检索、去重/聚类/偏好学习、`ZhEnTokenizer` 纯 Rust 分词器、`trash` 回收站、`ort` ONNX Runtime）保持 100% 共享代码。
2. **平台后端抽象，不破坏 macOS 红利**：保留 `swift-bridge` 在 macOS 上的 Apple Silicon NPU / Vision / PhotoKit 零额外体积优势；通过 Rust `PlatformBackend` 抽象层将平台差异收敛在 `src-tauri/src/platform/`，macOS 走 Swift Bridge，Windows 走 Win32/WIC + ONNX Runtime（DirectML / CPU）。
3. **Windows 定位为纯本地目录模式**：Windows 端不接入系统相册，统一通过「添加本地文件夹 / 外接硬盘 / 同步目录」扫描管理，前端按平台隐藏「系统照片（PhotoKit）」「Live Photo 瘦身」与「iCloud 原图策略」等 macOS 专属入口。
4. **离线隐私与可逆删除红线一致**：所有 AI 推理（SigLIP 2 图像/文本双塔、PP-OCRv4、ColorUNet、轻量人脸/美学）均在本地离线执行；删除统一通过 `trash` crate 移入 Windows 回收站，绝不静默永久删除。

---

## 二、跨平台抽象层设计（替代直接调用 `swift_bridge`）

目前 `src-tauri/src/ffi/swift_bridge.rs` 已具备 `#[cfg(target_os = "macos")]` 与 `#[cfg(not(target_os = "macos"))]` 的隔离，但非 macOS 分支全为 stub。建议重构为清晰的模块目录：

```text
src-tauri/src/
├── platform/
│   ├── mod.rs            # 统一对外暴露的跨平台接口与能力结构体 PlatformCapabilities
│   ├── macos.rs          # 转发至现有 ffi/swift_bridge.rs（保持行为零回归）
│   └── windows/
│       ├── mod.rs        # Windows 平台总入口
│       ├── media.rs      # EXIF 读取、WIC / image 缩略图、Shell 视频封面
│       ├── ocr.rs        # PP-OCRv4 / RapidOCR ONNX（支持 recognize_text_only 全文提字）
│       ├── vision.rs     # SigLIP 2 图像/文本 ONNX、rxing 条码、人脸/美学
│       ├── icon.rs       # resvg SVG 光栅化 + Tauri 窗口/任务栏动态图标
│       └── fs.rs         # 文件管理器定位、OneDrive 占位文件检测、单实例锁
```

### 前端能力协商（`get_system_capabilities` 扩展）

在 `SystemCapabilitiesDto` 中明确返回平台能力标记，前端据此决定 UI 展示、快捷键风格与文案，而不是写死 `navigator.platform`：

- `os`: `"macos" | "windows"`
- `supportsSystemPhotos`: macOS 为 `true`，Windows 为 `false`（隐藏系统照片图库与相册页签）
- `supportsLivePhotoSlim`: macOS 为 `true`，Windows 为 `false`
- `supportsCloudThumbnails`: macOS 为 `true`，Windows 为 `false`（隐藏 iCloud 原图下载策略设置）
- `supportsDynamicIcon`: 双端均为 `true`（Windows 端生效于运行期窗口与任务栏图标）
- `aiBackend`: `"coreml-vision"` | `"ort-directml"` | `"ort-cpu"`

---

## 三、AI 模型与视觉能力逐项映射方案

### 3.1 能力映射总表

| 能力模块 | macOS 现状（`swift-bridge` / `ort`） | Windows 实现方案 | 加速方式与兜底 |
| :--- | :--- | :--- | :--- |
| **漫画/黑白上色** | `colorunet.rs`（`ort` + ONNX，CPU） | 直接复用现有 `ColorUNet` ONNX 模型 | 优先 CPU（避免动态池化算子兼容问题），后续按算子测试决定是否开 DirectML |
| **语义图像塔（768 维）** | `Siglip.swift`（CoreML `SigLIPImage.mlpackage`） | `ort` 加载 **SigLIP 2 Vision ONNX**（`google/siglip2-base-patch16-256`） | 优先 **DirectML**（支持 NVIDIA / AMD / Intel 核显），初始化失败自动回退 CPU |
| **自然语言搜图文本塔（768 维）** | `semantic/text.rs` + `Siglip.swift`（CoreML `SigLIPText.mlpackage` + `ZhEnTokenizer`） | **直接复用纯 Rust `ZhEnTokenizer` 与 `vocab_zh_en.json`**，`TextEncoder` 切换为 `ort` 加载 **SigLIP 2 Text ONNX**（输入 `input_ids: [1, 64]`，输出 768 维 L2 归一化向量） | 仅在搜索时单次触发且 5 分钟闲置释放，直接走 **CPU EP** 即可达到 20–50ms 响应，不抢占显存 |
| **相似图特征向量** | `VNGenerateImageFeaturePrintRequest` | **直接复用 SigLIP 2 图像塔 768 维 L2 归一化向量**（结合现有 pHash 粗筛） | 零额外模型开销，与语义搜索共用一次前向推理 |
| **场景/物体分类标签** | `VNClassifyImageRequest` | **复用 SigLIP 2 零样本匹配**：直接复用 `src/types/siglip.json` 与 `semantic/mod.rs` 内置的预计算文本向量 `PROMPTS`，与图片向量做余弦相似度取 Top-5 | 零额外推理耗时，标签体系与自然语言搜图完全一致 |
| **全文 OCR 与按需提字** | `VisionBridge.swift`（`VNRecognizeTextRequest` + 独立 `mac_recognize_text_only`） | **PP-OCRv4（RapidOCR ONNX 方案）**：同时对接 `analyze_image_vision` 与独立的 `recognize_text_only`，输出 `\n` 拼接、上限 4000 字符全文 | `ort` 推理（CPU 单图约 40–120ms，支持后台全量 OCR 补全队列与灯箱按需提字） |
| **美学评分 / 工具图判定** | `VNCalculateImageAestheticsScoresRequest`（`overallScore` + `isUtility`） | **混合轻量方案**：基于 SigLIP 2 768 维特征接极小线性/MLP 美学回归头（< 100 KB）+ 传统 CV 清晰度（Laplacian 方差）/曝光指标；`isUtility` 结合无相机 EXIF、常见屏幕分辨率、OCR 字符密度与条码命中综合判定 | 几乎零额外耗时，复用同一套特征提取管线 |
| **二维码 / 条码检测** | `VNDetectBarcodesRequest` | 纯 Rust `rxing` crate（ZXing 的 Rust 移植） | 纯 CPU，无模型体积 |
| **人脸质量 / 闭眼微笑** | `VNDetectFaceCaptureQualityRequest` + `CIDetector` | **仅对相似组候选图按需触发**：轻量 `SCRFD-500M`（带 5 点关键点，约 2.5 MB）检测人脸与尺寸/置信度；二期可补轻量关键点计算眼部纵横比（EAR）与微笑弧度 | 按需触发，不影响全量扫描吞吐 |
| **可疑废片语义说明** | `FoundationAI.swift`（Apple Intelligence + 规则兜底） | 直接使用现有确定性本地规则引擎 | 零依赖、零耗时 |

### 3.2 PP-OCRv4 / RapidOCR ONNX 集成细节（对齐 v1.0.3 全文搜图契约）

v1.0.3 的图文混合搜图已将 OCR 契约升级为**按换行拼接、上限 4000 字符的完整文本**（供 SQLite FTS5 全文搜索与 240 字废片摘要共用），并新增了独立接口 `recognize_text_only(image_bytes)` 用于后台全量 OCR 补全与灯箱大图按需提字。Windows 端 `src-tauri/src/platform/windows/ocr.rs` 须严格对齐该契约：

1. **模型组件**（Apache-2.0，来自 RapidOCR / PaddleOCR 官方导出）：
   - `ch_PP-OCRv4_det_infer.onnx`（约 4.5 MB）：DBNet 文本框检测，支持多角度与中英混排。
   - `ch_PP-OCRv4_rec_infer.onnx`（约 10.5 MB）：SVTR-LCNet 文本识别，覆盖简体中文、英文与数字。
   - `ch_ppocr_mobile_v2.0_cls_infer.onnx`（约 0.5 MB，可选）：180° 倒置文本方向矫正。
   - `ppocr_keys_v1.txt`（约 25 KB）：6623 字符字典表。
2. **预处理、后处理与输出契约**：
   - 输入图长边限缩至 960px（后台补全复用 384px/1024px 缩略图，灯箱按需提字使用高清图），DBNet 概率图经二值化（`thresh=0.3`）、连通域提取与 `unclip_ratio=1.6` 扩展后裁切文本框。
   - 识别阶段将裁切框等比缩放到高度 `48px` 做 Batch 推理（每批 4–8 行），CTC Greedy 解码后按阅读顺序（从上到下、同行从左到右）用 `\n` 拼接，截断上限 **4000 字符**，与 `VisionBridge.swift` 的 `mac_recognize_text_only` 行为完全一致。
3. **内存管理**：与 `semantic/text.rs` 的 `IDLE_UNLOAD_SECS = 300` 保持一致，OCR Session 闲置 5 分钟后自动释放内存。

### 3.3 `ort`（ONNX Runtime）在 `Cargo.toml` 的平台条件依赖

当前 `Cargo.toml` 写死了 `features = ["coreml"]`，在 Windows 下无法编译。需改为按平台声明：

```toml
[target.'cfg(target_os = "macos")'.dependencies]
ort = { version = "=2.0.0-rc.15", features = ["coreml"] }

[target.'cfg(target_os = "windows")'.dependencies]
ort = { version = "=2.0.0-rc.15", features = ["directml"] }
windows = { version = "0.58", features = [
    "Win32_Foundation",
    "Win32_Storage_FileSystem",
    "Win32_System_Com",
    "Win32_Graphics_Imaging",
    "Win32_UI_Shell",
    "Win32_Graphics_Gdi",
] }
kamadak-exif = "0.5"
resvg = "0.45"
rxing = "0.7"
```

> **DirectML 兼容性兜底**：部分老旧核显、无独显办公机或远程桌面/虚拟机环境可能不支持 DirectML。创建 `ort::Session` 时必须遵循「先尝试 DirectML EP → 捕获初始化错误并记录日志 → 自动降级为 CPU EP（`with_intra_threads(num_cpus / 2)`）」的双级回退机制，保证任何 Windows 机器都能稳定运行。

---

## 四、多平台模型分发与 GitHub Releases 链接策略

### 4.1 分系统模型包清单

全部走 GitHub Releases，保持与现有 SHA-256 强校验和离线 ZIP 导入机制一致：

| 模型包 | 是否区分系统 | GitHub Release Tag 与资产名 | 目标平台 | 预估体积 |
| :--- | :--- | :--- | :--- | :--- |
| **ColorUNet 上色包** | **双端共用** | `colorunet-fp16-v1/ColorUNet-offline.zip`（沿用现有） | macOS + Windows | ~107 MB |
| **SigLIP 2 图像塔（CoreML）** | macOS 专用 | `siglip2-int8-v1/SigLIP2-offline.zip`（沿用现有） | macOS | ~78 MB |
| **SigLIP 2 文本塔（CoreML）** | macOS 专用 | `siglip2-text-zh-en-v1/SigLIP2-text-zh-en-offline.zip`（沿用现有） | macOS | ~109 MB |
| **SigLIP 2 图像塔（ONNX）** | Windows 专用 | `siglip2-onnx-v1/SigLIP2-onnx-offline.zip`（**待打包上传**） | Windows | ~90–170 MB（INT8 / FP16） |
| **SigLIP 2 文本塔（ONNX）** | Windows 专用 | `siglip2-text-zh-en-onnx-v1/SigLIP2-text-zh-en-onnx-offline.zip`（**待打包上传**） | Windows | ~120–140 MB（复用同一份 `vocab_zh_en.json`） |
| **PP-OCRv4 ONNX** | Windows 必选（未来可双端复用） | `ppocr-v4-onnx-v1/PPOCRv4-onnx-offline.zip`（**待打包上传**） | Windows | ~16 MB |
| **Windows 视觉辅助包**（二期：人脸 + 美学线性头） | Windows 专用 | `vision-win-v1/VisionWin-onnx-offline.zip`（**待打包上传**） | Windows | ~3–5 MB |

### 4.2 代码侧如何自动对应

在 `src-tauri/src/engine/semantic/model.rs`、`src-tauri/src/engine/semantic/text.rs`（以及新建的 `ocr_model.rs`）中通过 `#[cfg(target_os = "macos")]` / `#[cfg(target_os = "windows")]` 分别定义 `ARCHIVE_URL`、`ARCHIVE_SIZE`、`ARCHIVE_SHA` 与内部 `FILES` 校验表：

- 现有 macOS 用户的 `siglip2-int8-v1`、`siglip2-text-zh-en-v1` 链接与本地已下载模型完全不受影响。
- Windows 端自动拉取对应的 ONNX Release 包，沿用相同的「临时目录下载 → SHA-256 校验 → 解压 → 原子替换 `publish_package` → 离线 ZIP 导入兜底」流程，并且 `storage.rs` 的存储统计与清理恢复逻辑（`Kind::TextSearch` 等）无缝兼容。
- **文本塔导出脚本复用**：可以直接扩展现有的 `scripts/export-siglip-text.py` 增加 `--format onnx` 选项，用完全相同的中英词表裁剪逻辑生成 `siglip2-text-zh-en.onnx` + `vocab_zh_en.json`，确保 Windows 与 macOS 的语义向量空间 100% 一致（余弦相似度 >= 0.985）。

### 4.3 开发阶段模型上传提醒清单

后续进入 Windows 编码阶段时，需要你按以下步骤导出并上传到 GitHub Releases（开发到对应模块时我会提前提醒并提供导出命令与校验和）：

1. **`siglip2-onnx-v1`**：从 `google/siglip2-base-patch16-256` 导出 Vision Encoder 为 ONNX（推荐 FP16 或静态 INT8 量化，输入 `[1, 3, 256, 256]`、`[0.5, 0.5, 0.5]` 归一化，输出 768 维 `embedding`），与 `LICENSE`、`NOTICE` 打包为 `SigLIP2-onnx-offline.zip`。
2. **`siglip2-text-zh-en-onnx-v1`**：使用扩展后的 `scripts/export-siglip-text.py --format onnx` 导出裁剪词表后的文本塔 ONNX（INT8/FP16）与 `vocab_zh_en.json`，打包为 `SigLIP2-text-zh-en-onnx-offline.zip`。
3. **`ppocr-v4-onnx-v1`**：打包 `ch_PP-OCRv4_det_infer.onnx`、`ch_PP-OCRv4_rec_infer.onnx`、`ch_ppocr_mobile_v2.0_cls_infer.onnx`、`ppocr_keys_v1.txt` 及 Apache-2.0 协议文件为 `PPOCRv4-onnx-offline.zip`。
4. **`vision-win-v1`**（二期）：打包 `scrfd_500m_bnkps.onnx` 与美学线性头权重为 `VisionWin-onnx-offline.zip`。

---

## 五、本地目录预览、缩略图解码与 EXIF 读取方案

### 5.1 本地目录预览与云盘占位符边界

Windows 端通过「添加文件夹」扫描本地照片，绝大多数本地磁盘文件都可直接生成 384px / 1024px 预览，不需要 iCloud 下载交互。但有一个必须防住的 **Windows 隐藏边界**：

- **OneDrive / iCloud for Windows 按需文件（Files On-Demand）**：很多 Windows 用户的 `图片` 目录默认开启了 OneDrive 同步，云端文件在本地只存一个占位符。如果直接调用 `std::fs::File::open` 读取，Windows 文件系统驱动会**同步阻塞并触发后台把几十 GB 原图全部下载到本地**。
- **防护策略**：扫描枚举文件时，调用 Win32 `GetFileAttributesW` 检查是否带有 `FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN` 标志位：
  - 命中占位符标记时，标记 `is_cloud_only = true`，扫描与缩略图阶段**绝不直接 `open` 原文件**，而是通过 Windows Shell `IShellItemImageFactory::GetImage(..., SIIGBF_INCACHEONLY | SIIGBF_THUMBNAILONLY)` 仅读取系统本地缩略图缓存；无缓存时显示轻量占位图，由用户显式查看原图时再触发读取。

### 5.2 缩略图与视频封面解码策略（分层提速 + 零 FFmpeg 体积）

| 媒体类型 | 推荐 Windows 解码链路 | 说明 |
| :--- | :--- | :--- |
| **JPG / PNG / WebP / GIF / BMP / TIFF** | **主链路**：`image` crate（配合 `kamadak-exif` 自动扶正 Orientation）<br>**备选加速**：WIC（`IWICImagingFactory`） | 注意：当前 `protocol/thumb.rs` 的 `fallback_rust_decode_thumbnail` 用 `image::open` **没有处理 EXIF Orientation**，竖拍手机照片会横置！必须封装 `decode_with_orientation()` 自动旋转/翻转后再缩略。 |
| **HEIC / HEIF / AVIF / 相机 RAW（CR2/CR3/NEF/ARW/DNG）** | **主链路**：Windows 原生 **WIC（Windows Imaging Component）** 或 `IShellItemImageFactory` | 只要用户系统安装了微软商店的免费「HEIF 图像扩展」或「原始图像扩展」，WIC 即可硬件加速直出缩略图并自动处理方向，无需打包大型解码库；未安装扩展导致解码失败时记录状态并回退占位图，在设置页提供一键跳转微软商店安装扩展的提示。 |
| **本地视频（MP4 / MOV / MKV / AVI）** | **主链路**：Win32 `IShellItemImageFactory::GetImage`（复用 Windows 资源管理器硬件帧提取）<br>**兜底**：检测系统已安装的 `ffmpeg` 或回退视频占位 SVG | 相比内置 60MB+ 的 FFmpeg 二进制，调用 Windows 原生 Shell 缩略图工厂几乎零体积、支持常见视频封装且只抽单帧，完全符合「绝不整片解码」的工程红线。 |

### 5.3 EXIF 与媒体元数据读取方案

建议按媒体类型采用轻量纯 Rust + 原生 API 混合策略，兼顾速度与覆盖率：

1. **图片 EXIF（`kamadak-exif`）**：
   - 纯 Rust 实现，零 C/C++ 依赖，只需读取文件头部几 KB 元数据块（零全图解码），速度极快。
   - 支持从 **JPEG、TIFF、WebP、PNG、HEIF/HEIC** 容器中解析：
     - `DateTimeOriginal` / `DateTimeDigitized` / `DateTime` → 转为 Unix 时间戳 `taken_at`（解析失败则回退文件系统 `mtime`）。
     - `Make`、`Model`、`LensModel` → 填充 `make`、`model` 与 `has_camera_exif`（区分相机实拍与截图/网图的关键信号）。
     - `Orientation`（1–8）→ 宽高互换（Orientation 5–8 时交换 `width` 和 `height`，与现有 `ImageIOBridge.swift` 逻辑完全对齐）并供缩略图解码扶正像素。
   - 图片尺寸宽高优先通过 `imagesize` crate 或 `image::ImageReader::into_dimensions()` 零解码读取文件头获取。
2. **视频元数据**：
   - 使用 Win32 Shell Property System（`SHGetPropertyStoreFromParsingName` 读取 `System.Media.Duration`、`System.Video.FrameWidth`、`System.Video.FrameHeight`、`System.Media.DateEncoded`），与 macOS 的 `AVURLAsset` 读取字段一一对应，且不引入额外动态库。

---

## 六、动态图标适配方案（`AppIconBridge`）

当前 `src-tauri/src/commands/settings.rs` 已经在 Rust 层通过 `build_app_icon_svg(icon_key, backdrop_key)` 动态拼接出 1024×1024 的完整 SVG（4 套主体 × 8 种底色），macOS 端通过 `AppIconBridge.swift` 将 SVG 光栅化为 `NSImage` 并赋给 `NSApplication.shared.applicationIconImage`。

### Windows 端实现方案

1. **同源 SVG 光栅化**：在 Rust 侧引入纯 Rust 渲染库 **`resvg`**（配合 `tiny-skia`），直接将 `build_app_icon_svg()` 生成的同一份 SVG 渲染为 `256×256` RGBA 位图（`resvg` 完整支持当前 SVG 中用到的 `linearGradient`、`clipPath` 和 `feDropShadow` 滤镜）。
2. **运行时替换窗口与任务栏图标**：调用 Tauri 2 原生 API：
   ```rust
   let icon = tauri::image::Image::new_owned(rgba_bytes, 256, 256);
   if let Some(win) = app.get_webview_window("main") {
       let _ = win.set_icon(icon);
   }
   ```
   > 需要将 `apply_app_icon` 的签名增加 `app: &AppHandle` 参数（在 `lib.rs` 的 `setup` 和 `save_app_settings` 中均可直接拿到 `AppHandle`）。
3. **Windows 平台已知边界与体验说明**：
   - 运行期间，任务栏正在运行的图标、Alt+Tab 切换器图标和窗口标题栏左上角图标会**立即生效**。
   - 但 Windows 桌面快捷方式（`.lnk`）和「固定到任务栏」的静态图标由 `.exe` 内嵌的 `icon.ico` 决定，无法像 macOS Dock 那样在运行期覆盖静态快捷方式；应用每次启动时 `setup` 会重新应用用户保存的图标配置。在 Windows 设置页的图标选择区加一行轻量提示即可。
   - `src-tauri/icons/` 目录需补充生成标准多尺寸 `icon.ico`（包含 16/24/32/48/64/128/256px）供 Windows 可执行文件与安装器使用。

---

## 七、GitHub Actions 自动打包与多平台自动更新配置

### 7.1 Tauri 配置文件拆分

当前 `src-tauri/tauri.conf.json` 包含 macOS 专属字段（`titleBarStyle: "Overlay"`、`hiddenTitle: true`、`targets: ["app", "dmg"]`）。建议拆分为**公共配置 + 平台覆盖配置**（Tauri 2 原生支持自动合并 `tauri.macos.conf.json` 与 `tauri.windows.conf.json`）：

- `src-tauri/tauri.conf.json`：保留公共 `productName`、`version`、`identifier`、`build`、`csp`、`updater` 与公共窗口宽高。
- `src-tauri/tauri.macos.conf.json`：保留 `titleBarStyle: "Overlay"`、`hiddenTitle: true`、`targets: ["app", "dmg"]`、`minimumSystemVersion: "15.0"`。
- `src-tauri/tauri.windows.conf.json`：
  - `targets: ["nsis"]`（生成单文件安装器 `KuroBox_{version}_x64-setup.exe`，Tauri v2 updater 原生支持 NSIS 静默增量/覆盖更新）。
  - `windows.nsis.installMode: "currentUser"`（默认用户级安装，免 UAC 管理员弹窗、与自动更新配合最顺畅）。
  - `icon` 包含 `icons/icon.ico`。
  - 窗口使用 Windows 原生标题栏（或后续单独做自定义无边框标题栏 + 最小化/最大化/关闭按钮），避免 `Overlay` 在 Windows 上导致顶部按钮缺失或遮挡。

### 7.2 自动更新 `updates.rs` 与 `latest.json` 适配

当前 `src-tauri/src/updates.rs` 中的 `valid_asset` 硬编码了 `KuroBox-{arch}.app.tar.gz`，需要按平台放开白名单校验：

- **macOS**：`KuroBox-{arch}.app.tar.gz`
- **Windows**：`KuroBox-{arch}-setup.exe`（与 CI 产物名严格保持一致）

GitHub Release 的 `latest.json` 由 CI 的最终汇聚 Job 合并生成，同时包含两个平台条目（`<release-base-url>` 对应仓库的 Releases 下载前缀）：

```json
{
  "version": "1.1.0",
  "notes": "...",
  "pub_date": "2026-12-23T00:00:00Z",
  "platforms": {
    "darwin-aarch64": {
      "signature": "...",
      "url": "<release-base-url>/v1.1.0/KuroBox-aarch64.app.tar.gz"
    },
    "windows-x86_64": {
      "signature": "...",
      "url": "<release-base-url>/v1.1.0/KuroBox-x86_64-setup.exe"
    }
  }
}
```

### 7.3 GitHub Actions 工作流规划（`.github/workflows/release.yml`）

触发条件：推送 `v*.*.*` 标签（或手动 `workflow_dispatch` 试跑）：

1. **Job 1：`build-macos`**（`runs-on: macos-15`）
   - 安装 Node 20 + pnpm + Rust `aarch64-apple-darwin`
   - 执行 `pnpm install --frozen-lockfile`
   - 执行 `pnpm tauri build --target aarch64-apple-darwin`（自动编译 `swift-bridge` 并通过 `TAURI_SIGNING_PRIVATE_KEY` 生成 `.app.tar.gz` 与 `.sig`）
   - 重命名并上传构建产物（`.dmg`、`.app.tar.gz`、`.app.tar.gz.sig`）到 workflow artifact。
2. **Job 2：`build-windows`**（`runs-on: windows-latest`）
   - 安装 Node 20 + pnpm + Rust `x86_64-pc-windows-msvc`
   - 执行 `pnpm install --frozen-lockfile`
   - 执行 `pnpm tauri build --target x86_64-pc-windows-msvc`（自动带上 `onnxruntime.dll` / `DirectML.dll` 并生成 NSIS `-setup.exe` 与 `.sig`）
   - 重命名并上传构建产物（`-setup.exe`、`-setup.exe.sig`）到 workflow artifact。
3. **Job 3：`publish-release`**（`needs: [build-macos, build-windows]`，`runs-on: ubuntu-latest`）
   - 下载双端 artifact，校验签名文件完整性
   - 运行脚本合并生成统一的 `latest.json`
   - 创建/更新 GitHub Release 并上传所有安装包与 `latest.json`。

> 另外建议同步配置一个轻量 `.github/workflows/ci.yml`（PR / Push 触发），分别在 `macos-15` 和 `windows-latest` 上跑 `vue-tsc` + `cargo check` + `cargo test`，防止后续改 macOS 功能时不小心破坏 Windows 编译。

---

## 八、重点排查出的潜在兼容性问题清单

结合 v1.0.3 最新代码库实际扫描结果，以下 **10 处隐藏坑点**必须在改造时一并处理：

1. **单实例目录锁在 Windows 必然启动崩溃（高危）**  
   `src-tauri/src/lib.rs` 第 55 行使用了 `std::fs::File::open(app_root)?.try_lock()`。Windows 不允许对目录句柄直接 `File::open` 并加锁（会返回 `PermissionDenied`）。  
   **修复**：改为锁定固定文件 `app_root.join(".instance.lock")`（`OpenOptions::new().create(true).write(true).open(...)`），双端通用。

2. **`commands/storage.rs` 存储管理与原子切换模块的 Unix/macOS 硬绑定（高危，直接阻断编译）**  
   - 使用了 `std::os::unix::fs::MetadataExt`（`m.dev()`、`m.ino()`、`m.blocks() * 512`）与 `std::os::unix::ffi::OsStrExt`，在 Windows 上会直接编译失败。Windows 需按平台条件编译替换为 `m.len()`（或 Win32 文件占用查询）及跨平台文件标识。
   - `publish_package()` 调用了 macOS 独有的 `renamex_np(..., RENAME_SWAP)` 交换目录，Windows 不存在该系统调用，需改为两阶段安全替换（`current` → `backup`，`next` → `current`，失败回滚 `backup` → `current`）。
   - `classify()` 中硬编码了 `/` 分隔符（`name.split('/')`、`strip_prefix("hd/")`）及 `.mlpackage` 文件清单，Windows 下反斜杠 `\` 会导致缩略图与模型全部被误判为 `Unknown`；需先将相对路径统一转为 `/` 匹配，并补充 Windows ONNX 模型白名单（SigLIP 2 ONNX、PP-OCRv4 ONNX）。
   - `Inventory::scan` 里的 Web 缓存目录硬编码了 macOS `Library/Caches/.../WebKit`，Windows 需对应 `%LOCALAPPDATA%\com.kurobox.photocleaner\EBWebView` 并通过 WebView2 接口清理；单元测试中的 `std::os::unix::fs::symlink` 需加 `#[cfg(unix)]`。

3. **10 处硬编码 Unix 外部命令调用（高危）**  
   当前代码存在多处 `Command::new("/usr/bin/...")`：
   - `engine/colorunet.rs`、`engine/semantic/model.rs` 与新增的 `engine/semantic/text.rs`：共 6 处 `/usr/bin/curl`、`/usr/bin/unzip` → 统一抽取公共 `net::download_and_extract()`，改为 `reqwest` + `zip` crate。
   - `commands/studio/export.rs`：`/usr/bin/open`、`/usr/bin/zip`、`/usr/bin/unzip` → 改为 `tauri-plugin-opener` + `zip` crate。
   - `commands/library.rs`：`reveal_in_finder` 调用 `Command::new("open").arg("-R")` → Windows 下改为 `tauri-plugin-opener` 的 `reveal_item_in_dir` 或 `Command::new("explorer").arg(format!("/select,{}", path))`。

4. **自定义协议 `thumb://` 在 Windows WebView2 的 URL 差异（高危）**  
   Tauri 2 在 macOS 下使用 `thumb://localhost/{asset_id}`，而在 Windows WebView2 下自定义协议默认映射为 **`http://thumb.localhost/{asset_id}`**（`tauri.conf.json` 的 CSP 里已提前配置了 `http://thumb.localhost`）。  
   **修复**：前端生成缩略图 URL 时必须统一封装 `buildThumbUrl(assetId, query)` helper，根据平台生成正确前缀，否则 Windows 上画廊和灯箱会全部裂图。

5. **新增的自定义搜索快捷键强绑定 macOS `Meta` 键（中高危，v1.0.3 新增）**  
   `src/utils/shortcut.ts` 与 `src-tauri/src/commands/settings.rs` 当前默认快捷键写死为 `Meta+K`（Windows 上 `Meta` 是 Win 键，按下会弹出开始菜单），预设列表全为 `Meta+*`，系统保留键黑名单仅包含 `Meta+Q/W/C/V...`，显示格式化硬编码了 `⌘/⌃/⌥/⇧`。  
   **修复**：
   - 按平台设置默认值与预设（Windows 默认 `Ctrl+K`，预设 `Ctrl+K` / `Ctrl+F` / `Ctrl+Shift+K` / `Alt+K` / `Ctrl+/`）；
   - `formatShortcutForDisplay` 在 Windows 渲染为 `Ctrl+K` / `Ctrl+Shift+K` 风格，录制提示文案替换为 `Ctrl / Alt`；
   - Windows 系统保留键黑名单补充 `Ctrl+C/V/X/A/Z/W`、`Alt+F4`、`Alt+Tab`，并禁止单独使用 `Meta`（Win）键作为主修饰键。

6. **Windows 文件路径格式与长路径归一化（中高危）**  
   Windows 路径含反斜杠 `\`、盘符大小写不敏感，且 `std::fs::canonicalize` 在 Windows 上会自动加上 `\\?\C:\...` 前缀，可能导致前端展示难看或与用户选择的路径不匹配导致重复入库。  
   **修复**：引入 `dunce` crate 替代 `std::fs::canonicalize`（自动剥离不必要的 `\\?\` 前缀），并统一在入库前规范化路径分隔符与盘符大写。

7. **Windows 文件占用锁导致移入回收站失败（中危）**  
   macOS 允许删除正在被其他线程读取的文件，但 Windows 上如果缩略图解码线程或文件句柄尚未关闭，调用 `trash::delete` 会报共享冲突（`ERROR_SHARING_VIOLATION`）。  
   **修复**：确保读取文件后及时 drop `File` 句柄；在 `cleanup_assets` 执行 `trash::delete` 时，对 Windows 偶发占用增加 2–3 次短间隔（100ms）重试，仍失败则给出「文件正被其他程序占用」的清晰提示。

8. **ONNX Runtime 与 DirectML 动态库打包（中危）**  
   Windows 下 `ort`（`directml`）依赖 `onnxruntime.dll`（及系统自带或附带的 `DirectML.dll`）。构建配置需确保 `ort` 正确将 DLL 复制到可执行文件同级目录，并被 NSIS 安装器打包进去；同时在 CI 中增加启动冒烟测试，避免用户打开报错「找不到 onnxruntime.dll」。

9. **窗口样式与文案本地化（低中危）**  
   - 顶栏布局：macOS 顶部左侧需要给红绿灯按钮留白（`Overlay` 样式），Windows 下顶部不再需要左侧红绿灯避让，应按平台调整顶部导航栏内边距。
   - 文案替换：Windows 上将「访达」替换为「资源管理器」、「废纸篓」替换为「回收站」。

10. **Windows SmartScreen 与杀毒软件提示（发布期注意）**  
    未购买 EV/OV 代码签名证书的 Windows `.exe` 安装包在首次下载运行时会触发 Windows Defender SmartScreen「未知发布者」蓝色拦截弹窗。  
    **建议**：初期开源阶段在 GitHub Release 说明中提示「点击更多信息 → 仍要运行」；后续若分发量增大，可接入 Azure Trusted Signing（按月订阅，成本远低于传统 EV 证书）集成进 GitHub Actions 自动签名。

---

## 九、分阶段实施路线

| 阶段 | 核心目标 | 交付成果 |
| :--- | :--- | :--- |
| **Phase 1：跨平台编译与本地浏览跑通（MVP）** | 拆除 macOS 硬绑定，让 Windows 版能编译、启动、扫描本地目录、看图、去重、移入回收站、导出 | 1. 修复单实例锁、`storage.rs`（`MetadataExt`/`renamex_np`/分隔符）、10 处 `Command::new`、`thumb://` URL 适配、搜索快捷键 `Ctrl` 适配与 `tauri.windows.conf.json`<br>2. 实现 `kamadak-exif` + `image`（带 Orientation 扶正）+ WIC/Shell 缩略图<br>3. 实现 `resvg` 动态图标与 Windows 专属 UI 隐藏<br>4. 跑通双端 CI 编译与本地文件夹端到端浏览/清理 |
| **Phase 2：Windows 离线 AI 与图文混合搜图接入** | 补齐核心智能清理、全文 OCR 与自然语言搜图 | 1. 接入 `ort`（DirectML + CPU 兜底）<br>2. 接入 **SigLIP 2 图像塔 ONNX + 文本塔 ONNX**（复用纯 Rust `ZhEnTokenizer`，打通语义搜索、零样本场景标签与相似图聚类）<br>3. 接入 **PP-OCRv4 ONNX**（对齐 4000 字符 `\n` 拼接全文契约与 `recognize_text_only`）及 `rxing` 条码检测<br>4. 跑通 ColorUNet 上色与 GitHub Releases 分平台模型下载/离线导入 |
| **Phase 3：美学/人脸精调与正式发布** | 追平 macOS 智能选优体验并上线双端自动更新 | 1. 接入基于 SigLIP 2 特征的美学评分头 + 传统 CV 清晰度/工具图规则<br>2. 接入相似组轻量人脸检测（SCRFD）<br>3. 上线 `.github/workflows/release.yml` 双端打包与合并 `latest.json` 自动更新 |
