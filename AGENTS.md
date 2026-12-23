# KuroBox 协作与工程指南

## 项目概述与顶层模块

**黑猫相册（KuroBox）** 是面向 **macOS 15+（Apple Silicon）** 的本地离线智能照片清理与整理桌面端，采用 **Tauri 2.0 + Vue 3 + Rust + Swift Bridge** 架构。

- `src/`：Vue 3 + TypeScript + Tailwind CSS + Pinia 纯桌面前端
- `src-tauri/`：Tauri 2.0 桌面壳与 Rust 核心引擎（扫描、去重、AI 调度、SQLite、IPC 命令、`thumb://` 协议）
- `swift-bridge/`：独立 Swift Package（C ABI 静态库 `libMacBridge.a`，封装 PhotoKit / ImageIO / Vision / Foundation Models，由 `src-tauri/build.rs` 自动编译链接）
- `scripts/`：本地开发、环境自检、全链路校验、打包与发版脚本
- `docs/`：技术架构方案、自动更新与发布方案文档

## 核心工程红线

修改任何模块时均须遵守以下约束：

- **零 Base64 缩略图流**：画廊与大图预览统一经 `thumb://localhost/{asset_id}`（支持 `?size=hd` 1024px 高清预览与磁盘 LRU 上限）异步直出，严禁通过 IPC 传输 Base64 图片。
- **iCloud 默认不自动下载原图 / 原视频**：严禁批量调用 `PHImageManagerMaximumSize` 或对云端视频调用 `requestAVAsset` 抽帧；体积统计通过 `PHAssetResource` 元数据无下载读取；扫描与相邻预加载仅用缩略图或静态预览；高清原图、云端 GIF（上限 32 MiB、30 秒超时）与批量导出下载仅在用户主动触发或勾选时执行。
- **安全可逆删除与防误删**：本地文件通过 `trash` crate 移入 macOS 废纸篓，系统“照片”通过 `PHAssetChangeRequest.deleteAssets` 移入「最近删除」，绝不静默永久删除；系统授权弹窗取消删除时必须完整保留原队列与记录；报销单、文档、白板与小票仅归类展示，绝不默认勾选。
- **导出与上色不覆盖原图**：原片另存为、AI 上色保存、添加系统相册副本及批量导出（文件夹 / ZIP）均不得覆盖原图或已有重名文件。
- **本地离线与大文件边界**：照片分析、向量索引与 AI 上色均在本机执行，严禁上传用户照片或特征数据；离线模型与测试夹具统一放在 `.kurobox/`（已加入 `.gitignore`），严禁提交进 Git。
- **桌面交互快捷键隔离**：设置、清理确认、灯箱等弹窗打开时必须暂停划一划热键，并保持 `Esc` 分层关闭。

## 开发与校验命令

环境依赖：Node.js 20+、pnpm、Rust / Cargo、Xcode Command Line Tools（无需完整 Xcode IDE）。

```bash
# 工具链自检
./scripts/doctor.sh

# 启动 Tauri 2.0 macOS 原生桌面端（热更新）
./scripts/dev.sh

# 仅启动 Vite 前端预览（内置演示数据，适合纯 UI 迭代）
./scripts/dev.sh --web

# 标准全链路校验（Swift Bridge + vue-tsc + vite build + cargo check）
./scripts/dev.sh --check

# 本地打包 macOS .app / .dmg
./scripts/dev.sh --build

# 运行 Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml

# 提交前检查空白字符与格式错误
git diff --check
```

当本地 `.kurobox/SigLIP2`、`.kurobox/ColorUNet` 与 `.kurobox/SigLIP2-offline.zip` 就绪时，可在 `src-tauri/` 目录运行离线模型集成测试：

```bash
KURO_SIGLIP_FIXTURE=../.kurobox/SigLIP2 KURO_COLOR_DIR=../.kurobox/ColorUNet cargo test -- --include-ignored
```

## 代码风格与提交规范

- 界面文案、错误提示、文档与提交信息统一使用简体中文；复用现有 CSS 变量与视觉风格。
- 修改跨层契约（Swift C ABI、Rust Tauri Command、前端 `src/api/` 类型）时须三端同步更新，并通过 `./scripts/dev.sh --check`。
- 提交信息采用 `<type>: <简明中文摘要>` 或 `<type>(<scope>): <简明中文摘要>`（如 `feat:`、`feat(gallery):`、`fix:`、`docs:`、`release:`）。
- 发版前先执行 `pnpm release --dry-run` 预览下一版本，避免手改零散版本号。

## 按需查阅文档

涉及以下模块时先阅读对应文档：

- 架构设计、6 阶段分析流水线与持久化方案：`docs/技术架构方案文档.md`
- 签名校验、自动更新与发版流程：`docs/自动更新与发布技术方案.md`
