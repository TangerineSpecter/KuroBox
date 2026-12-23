# 黑猫相册 · KuroBox（macOS 桌面端）

![Version](https://img.shields.io/github/v/release/TangerineSpecter/KuroBox?color=A95140&label=version&style=flat-square)
![Platform](https://img.shields.io/badge/macOS-15%2B%20%7C%20Apple%20Silicon-1C1B17?style=flat-square&logo=apple&logoColor=F7F3E9)
![Tauri](https://img.shields.io/badge/Tauri-2.0-3C5D7A?style=flat-square&logo=tauri&logoColor=white)
![Vue](https://img.shields.io/badge/Vue-3%20%2B%20TypeScript-4B7A5E?style=flat-square&logo=vuedotjs&logoColor=white)
![Rust](https://img.shields.io/badge/Engine-Rust%20%2B%20Swift%20Bridge-C57B45?style=flat-square&logo=rust&logoColor=white)
![Offline](https://img.shields.io/badge/Photo%20analysis-%E6%9C%AC%E5%9C%B0%E7%A6%BB%E7%BA%BF-D6B86C?style=flat-square&labelColor=1C1B17)
![License](https://img.shields.io/badge/License-MIT-8C8577?style=flat-square)

**黑猫相册（KuroBox）** 是一款专为 **macOS（Apple Silicon）** 打造的本地离线智能照片清理与整理工作台。支持系统“照片”图库全量索引与多本地目录 / 移动硬盘扫描，提供智能去重、废片审查、极速筛选与可选的本地 AI 漫画上色能力，所有照片分析均在本机完成。

![黑猫相册桌面端预览](./docs/preview.png)

---

## 安装与使用

### 系统要求

- **硬件**：Apple Silicon（M 系列芯片）Mac
- **系统**：macOS 15 及以上版本

### 安装步骤

1. 前往 [GitHub Releases](https://github.com/TangerineSpecter/KuroBox/releases) 下载最新版本的 `KuroBox-aarch64.dmg`。
2. 打开 `.dmg` 安装镜像，将 `KuroBox.app` 拖入「应用程序」文件夹。
3. 从「应用程序」或启动台打开黑猫相册即可开始使用。

### 首次使用说明

- **照片访问权限**：首次扫描系统“照片”图库时，请按系统弹窗提示授予访问权限；若暂时不想连接系统图库，也可以直接添加本地文件夹、移动硬盘或 NAS 目录开始整理。
- **自动检查更新**：桌面端默认在启动 8 秒后及每 6 小时访问 GitHub 检查新版本，可在「偏好设置」中随时关闭。照片分析与 AI 推理全程在本机离线完成。

---

## 核心功能

### 1. 整理工作台与图库分析

- 汇总真实图库统计，直观展示本地与 iCloud 云端占比、已安全释放空间、往年今日，以及本周 / 本月 / 本年待整理事项。
- 提供「照片库小发现」与历年逐月拍摄活跃度分析，支持按年份自由切换，对比当年各月拍摄峰值并联动查看分布。

### 2. 智能去重与废片审查

- **四维聚类去重**：自动识别完全重复文件、同目录同名 `RAW + JPG` 双份配对、连拍抓拍（含闭眼 / 微笑人脸优选推荐）、视觉相似照片以及同封面重复视频。
- **低价值废片分流**：结合离线规则与 Apple Silicon Vision AI 识别严重模糊、二维码及过期取件码等废片；**报销单、文档、白板与小票仅归类展示，默认不勾选保护**。
- **大规模图库流畅管理**：支持数万级图库高速检索，按文件体积或拍摄时间排序，并可进行批量整理与清理确认。

### 3. 我的相册（本地目录 + 系统相册）

- 支持挂接多个本地目录、移动硬盘或 NAS，支持增量重扫与自动修剪缺失记录，移除数据源不会删除原始文件。
- 实时读取 macOS 系统自建相册，支持按相册精确筛选浏览照片与视频，并提供 **Live Photos 转静态图瘦身** 功能。

### 4. 划一划极速筛选与高清大图灯箱

- **划一划快捷操作**：支持 `←` / `→` 切换照片、`Space` 保留并标为已整理、`↑` 标记待删、`↓` 安全删除。弹窗打开时自动暂停划一划快捷键。
- **全局高清灯箱**：在工作台弹窗、智能去重对比、废片审查、画廊与划一划中均可放大查看原比例高清预览，支持 `←` / `→` 切换候选、`Z` 或点击 `2x` 放大拖拽查看细节、`Space` 同步改标待删 / 保留、`Esc` 分层关闭。
- **原图与动图按需加载**：静态照片默认手动点击「加载高清原图」（可在偏好设置中改为放大时加载、查看大图时加载或仅本地资源）；本地 GIF 自动播放，云端 GIF 仅在点击「从 iCloud 加载动图」后按需读取。

### 5. 增强内容分类与漫画 AI 上色

- **内容分类与语义找相似**：开启增强内容分类后，可在「划一划 → 分类筛选」按黑白、低饱和度、局部彩色、彩色、可上色，以及线稿、黑白漫画、素描、黑白摄影等多标签筛选；支持点击「找相似」浏览语义相近的图片（仅浏览，不会自动选中或清理）。
- **本地 AI 漫画上色**：在大图底部打开「AI 上色」，支持极速 / 标准 / 超清预览与原尺寸上色、色彩强度调节、参考彩色封面统一色调及左右对比；支持另存为、保存至原图目录、添加系统相册副本，或将勾选图片批量导出为文件夹 / ZIP（可选保留目录层级、复制彩页原片、跳过已导出记录），所有导出操作均不会覆盖原图。

---

## 可选离线 AI 模型

以下模型均为可选组件，仅在开启对应功能时下载或导入，安装时均自动校验 SHA-256，照片与向量均在本机处理：

### 增强内容分类（SigLIP2）

- 打开「偏好设置 → 增强内容分类」，点击「下载并开启」，将自动从 GitHub 下载约 82 MB 的 [SigLIP2-offline.zip](https://github.com/TangerineSpecter/KuroBox/releases/download/siglip2-int8-v1/SigLIP2-offline.zip) 并解压启用。
- 也可提前下载并解压，通过「离线导入」选择得到的 `SigLIP2` 文件夹。
- 开启后会自动处理已有图片，后续扫描仅补齐新增或变更项；暂停自动分类会保留已有标签和索引；移除模型仅清除已保存的模型、向量与对应标签，保留原图和原有系统分析结果。

### 漫画上色（ColorUNet）

- 打开「偏好设置 → 漫画上色」，点击下载即可从 [GitHub 模型发布页](https://github.com/TangerineSpecter/KuroBox/releases/tag/colorunet-fp16-v1) 获取约 113 MB 的 [ColorUNet-offline.zip](https://github.com/TangerineSpecter/KuroBox/releases/download/colorunet-fp16-v1/ColorUNet-offline.zip) 并自动校验解压。
- 也可手动下载解压后，通过离线导入选择 `ColorUNet` 目录。
- 可按需开关「含封面编码器」（用于参考彩色封面统一色调；关闭后仅安装基础模型）。

---

## 隐私与安全保障

- **100% 本地离线分析**：图库扫描、重复检测、视觉分类、内容向量与漫画上色全部在本机运行，照片及特征数据不会上传至任何服务器。
- **iCloud 默认不自动下载原图**：容量统计与日常浏览默认使用本地缓存或轻量缩略图，不会自动下载云端原图与原视频；仅在你主动点击「加载高清原图」、「从 iCloud 加载动图」或批量导出勾选下载时，才按需读取。
- **安全可逆的清理机制**：本地文件移入 macOS 废纸篓，系统“照片”移入「最近删除」（保留 30 天），绝不静默永久删除。在系统删除确认弹窗中选择取消时，原有待清理队列和记录会完整保留；文档、白板与小票类默认不勾选。

---

## 本地开发与构建

### 环境要求

- Node.js 20+
- pnpm
- Rust / Cargo
- Xcode Command Line Tools（无需安装完整 Xcode IDE）

### 常用命令

```bash
# 1. 环境自检
./scripts/doctor.sh

# 2. 启动 Tauri 2.0 macOS 原生桌面端（含热更新）
./scripts/dev.sh

# 仅启动前端桌面界面预览（不编译 Rust，内置演示数据，适合纯 UI 迭代）
./scripts/dev.sh --web

# 执行 Swift + TypeScript + Vite + Rust 全链路构建校验
./scripts/dev.sh --check

# 本地打包 macOS .app / .dmg（未注入正式更新公钥）
./scripts/dev.sh --build
```

> **开发模式权限提示**：通过 `./scripts/dev.sh` 直接运行开发二进制时，macOS 相册访问权限会归属到启动它的终端或 IDE；如需以独立 `KuroBox.app` 身份触发系统授权弹窗，请执行 `./scripts/dev.sh --build` 并打开生成的 `.app` 应用。

### 进阶文档

- 系统架构、工程目录、核心流水线与实现细节见 [技术架构方案文档](./docs/技术架构方案文档.md)
- 版本发布、签名校验与自动更新流程见 [自动更新与发布技术方案](./docs/自动更新与发布技术方案.md)（可使用 `pnpm release --dry-run` 预览下一版本）

---

## 致谢与开源协议

- 漫画上色模型基于 [ColorUNet-Manga-61M](https://huggingface.co/PianoNic/ColorUNet-Manga-61M/tree/effe966e86dcdb563dbdb9bf071a8991d5ccd26e/onnx)（PianoNic，MIT License）。
- 本项目基于 [MIT License](./LICENSE) 开源。
