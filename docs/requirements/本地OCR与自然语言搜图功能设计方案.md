# 黑猫相册（KuroBox）本地 OCR 与自然语言搜图功能设计方案

> **文档状态**：规划设计稿（v1.0）  
> **适用架构**：macOS Apple Silicon · Tauri 2.0 + Vue 3 + TypeScript + Rust + Swift Bridge (Vision / CoreML) + SQLite WAL + USearch HNSW  
> **核心原则**：100% 本地离线、零云端上传、Apple Silicon NPU 加速、零重算复用现有语义向量索引、严守安全删除与 iCloud 零静默下载红线

---

## 1. 背景与设计目标

黑猫相册目前已经具备**重复/相似聚类、废片识别、语义图谱、划一划与 AI 清理偏好学习**等「面向清理」的核心能力，但在日常高频的**「找图」**场景中仍存在两个明显缺口：

1. **找文字图难**：截图里的快递单号、发票抬头、聊天记录、报错信息、拍下来的 PPT / 书页 / 白板，只能靠人工翻相册或凭文件名盲猜。
2. **按画面描述找图难**：虽然已经引入 SigLIP 2 图像编码器和 USearch 向量索引，但目前只能做「46 类预设标签筛选」和「以图搜图」，无法直接输入一句自然语言（如「海边日落」「穿红衣服的猫」「深夜咖啡馆」）检索照片。

本方案旨在构建一套**完全本地运行的双路混合搜图系统（Hybrid Photo Search）**，将 **OCR 全文搜图** 与 **SigLIP 2 自然语言文搜图** 统一在同一搜索入口下，并与黑猫相册的**批量清理、冷却保留、永久锁定、访达定位**形成完整闭环。

### 1.1 核心设计目标

| 维度 | 目标指标 |
| :--- | :--- |
| **隐私与离线** | 全部 OCR、分词、文本向量化与索引检索均在本地 Mac 完成，零外网 API 调用 |
| **检索延迟** | 单次混合搜图总耗时 `< 50 ms`（OCR FTS5 `< 10 ms` + 文本编码 `~15 ms` + HNSW 检索 `< 5 ms` + 融合排序 `< 5 ms`） |
| **零重算复用** | 接入自然语言搜图时，**100% 复用**已有 `semantic_vectors` 与 `photos.usearch`，无需重新跑全库图像向量 |
| **包体积友好** | OCR 搜图零新增模型体积；SigLIP 2 文本塔作为**独立按需扩展包**下载/导入，不影响轻量用户 |
| **系统安全** | 不下载 iCloud 仅云端原图；后台补全任务支持暂停/取消与 NPU 并发节流；严禁自动删除 |

---

## 2. 现有能力盘点与差距分析

对照当前代码库，两项能力的底座现状如下：

| 能力模块 | 已有实现 | 当前缺口 |
| :--- | :--- | :--- |
| **底层 OCR 引擎** | `swift-bridge/Sources/MacBridge/VisionBridge.swift` 已集成 `VNRecognizeTextRequest`（`.accurate`，支持 `zh-Hans` / `en-US`），存入 `asset_analysis.ocr_summary` | ① 仅截断前 240 字，长截图/PPT 丢尾字；② `pipeline/stages.rs` 仅对**截图与 `< 600px` 小图**触发，普通实拍图未覆盖；③ 无 `ocr_status` 标记，难以区分“未识别”与“识别过但无字” |
| **文本检索与索引** | `repository.rs` 支持 `filter.search` | 仅执行 `a.filename LIKE ?`，未检索 OCR 文本，且未建立 SQLite FTS5 全文索引 |
| **图像向量与索引** | `engine/semantic/mod.rs` + `index.rs` 已运行 `SigLIPImage.mlpackage`（768 维 f16，commit `29d54f01...`）和 `photos.usearch`（USearch HNSW Cos 索引） | 离线包 `SigLIP2-offline.zip`（82 MB）仅含图像塔，46 类分类使用静态矩阵 `resources/siglip-prompts.bin`，**缺少 SigLIP 2 文本编码器与分词器**，无法对自由输入文本编码 |
| **前端搜索体验** | 仅「废片卡片」展示 `OCR：...` 摘要，无全局搜图入口 | 缺少统一搜图框（`⌘K`）、搜索结果网格/片段高亮、大图内查看与复制完整 OCR 文本 |

---

## 3. 核心功能需求（PRD）

### 3.1 全局统一搜索入口（搜图工作台 / `⌘K`）

- **唤起方式**：
  - 侧边栏新增「搜图」一级视图，或在顶部工具栏常驻搜索框，同时支持全局快捷键 `⌘K` 聚焦搜索。
- **检索模式切换（默认「智能混合」）**：
  - **智能混合（默认）**：同时查 OCR 文字 + 画面语义（若已装文本塔）+ 文件名/标签，通过 RRF 融合排序。
  - **仅搜文字（OCR）**：精确查图内文字与文件名，适合查单号、发票号、聊天关键词、代码报错。
  - **仅搜画面（语义）**：纯自然语言描述画面内容，适合「雪地里的猫」「咖啡拉花」「复古胶片夜景」。
- **组合筛选条件**：
  - 支持与**时间范围**（本周 / 本月 / 本年 / 自定义年份）、**媒体类型**（全部 / 照片 / 截图 / 视频）、**数据来源目录**、**已有分类标签**叠加过滤。
- **快捷搜索建议**：
  - 搜索框为空时展示最近搜索历史（本地存储，可清空）与场景快捷胶囊（如「取件码 / 发票」「聊天截图」「猫咪」「日落风景」）。

### 3.2 OCR 搜图与看图提字

- **命中高亮**：结果卡片底部展示命中的 OCR 文本片段（如 `…菜鸟驿站 取件码 [4-2-1088]…`），并标出 `OCR 命中` 徽标。
- **大图提字与复制**：
  - 在 Lightbox 大图预览和「划一划」中增加「查看文字」按钮（仅在图片有 OCR 文本或支持即时识别时显示）。
  - 点击展开右侧/底部抽屉展示完整识别文本，支持**一键复制全文**或手动框选复制；若当前图尚未跑过 OCR（如未开启全量补全的实拍图），点击后可按需触发单张实时 Vision OCR（`< 80 ms`）并顺手回写缓存。
- **全库后台 OCR 补全**：
  - 在「偏好设置」与搜图页顶部提供「全库文字识别补全」入口与进度条，支持一键开启、随时暂停/取消，默认仅处理本地可用图片，绝不触发 iCloud 原图下载。

### 3.3 自然语言文搜图

- **中英文自由描述**：
  - 依托 SigLIP 2 原生多语言能力，直接支持中文、英文及中英混输（如「白猫趴在键盘上」「night street neon」「手绘线稿漫画」）。
- **轻量意图解析（零 LLM）**：
  - 对常见时间/类型限定词做轻量规则解析，例如输入「去年 截图 发票」自动拆解为：时间=`去年` + 类型=`截图` + 检索词=`发票`，并在搜索栏下方以可点击取消的筛选胶囊呈现，用户随时可还原为纯文本检索。
- **相关性展示与门槛**：
  - 结果卡片展示匹配来源徽标（`画面匹配` / `OCR + 画面`），并自动过滤低相关性噪声，避免输入冷门词时返回一堆无关照片。

### 3.4 搜后动作闭环

搜索结果页复用现有的多选与预览交互，支持直接对命中照片执行：
- **批量移入废纸篓**（走统一 `cleanup_assets` 安全删除通道，并同步写入偏好学习反馈）。
- **批量标记保留（进冷却）** 或 **一键永久锁定**。
- **在访达中显示**（本地文件）或 **找相似 / 进入语义图谱**。

### 3.5 状态引导与平滑降级

| 用户当前环境 | 搜图行为 | 界面提示 |
| :--- | :--- | :--- |
| 未开启全量 OCR、未装文本塔 | 可搜文件名 + 已识别的截图/小图 OCR + 已有 46 类标签中英文别名 | 顶部轻量提示条：「开启全库文字识别或安装语义搜索包，可搜实拍图文字与任意画面」 |
| 已完成 OCR、未装文本塔 | 完整 OCR 全文搜图 + 标签/文件名搜索 | 切换到「仅搜画面」时引导下载/离线导入 `SigLIP 2 文本搜索包` |
| 已装图像包 + 文本塔、未完成全部图片向量化 | 已向量化照片参与语义搜图，同时叠加 OCR 全文检索 | 提示当前语义覆盖率（如 `已覆盖 8,240 / 10,000 张`），提供「补全索引」按钮 |

---

## 4. 技术架构与核心算法设计

### 4.1 总体检索流水线

```
用户输入 Query（如："2025 咖啡馆 拿铁"）
        │
        ▼
┌───────────────────────────────────────┐
│  1. 轻量 Query 解析器（Rust 规则引擎）  │
│  提取：时间条件 / 媒体类型 / 过滤标签   │
│  输出：structured_filter + clean_query │
└──────────────────┬────────────────────┘
                   │
     ┌─────────────┼─────────────┐
     ▼             ▼             ▼
┌─────────┐  ┌───────────┐  ┌──────────┐
│ Recall1 │  │  Recall2  │  │ Recall3  │
│ OCR全文 │  │ SigLIP 2  │  │ 文件名与  │
│  FTS5   │  │ 文本向量  │  │ 标签匹配  │
│(trigram)│  │  HNSW索引 │  │(alias词典)│
└────┬────┘  └─────┬─────┘  └────┬─────┘
     └─────────────┼─────────────┘
                   ▼
┌───────────────────────────────────────┐
│  2. 过滤交集 + RRF 多路融合重排        │
│  - 合并结构化过滤条件（时间/类型/目录） │
│  - 计算 RRF 融合分 + 精确字面加权      │
│  - 生成命中原因与 OCR 高亮片段         │
└──────────────────┬────────────────────┘
                   ▼
         返回分页 HybridSearchResult
```

### 4.2 Recall 1：OCR 全文存储与 SQLite FTS5 索引

#### 4.2.1 为什么用 FTS5 `trigram` 而不是 `LIKE '%kw%'`
- 中文没有空格分词，SQLite 默认 `unicode61` 分词器无法做中文子串匹配；
- `LIKE '%kw%'` 在 5 万张照片、每张 500~2000 字的场景下必须全表扫描，延迟可达数百毫秒；
- SQLite 原生内置 **FTS5 `tokenize='trigram'`**（`rusqlite` 开启 `bundled` 特性默认自带 FTS5），对 3 个及以上字符的中英文子串检索是倒排索引级（`< 10 ms`）；对于 1~2 个字符的极短查询（如 `"猫"`、`"发票"`），自动降级走 `INSTR(ocr_text, ?)` 或命中标签别名，兼顾速度与召回率。

#### 4.2.2 Schema 扩展（`src-tauri/src/db/schema.sql` & `db/mod.rs`）

在 `asset_analysis` 表新增字段（通过 `ensure_migrations` 幂等迁移）：

```sql
ALTER TABLE asset_analysis ADD COLUMN ocr_text TEXT;          -- 完整 OCR 文本（截断上限 4000 字符）
ALTER TABLE asset_analysis ADD COLUMN ocr_status INTEGER NOT NULL DEFAULT 0;
-- ocr_status: 0 = 未执行 OCR, 1 = 已执行且有文字, 2 = 已执行但无文字
```

新增 FTS5 外部内容虚表与同步触发器：

```sql
CREATE VIRTUAL TABLE IF NOT EXISTS assets_ocr_fts USING fts5(
    filename,
    ocr_text,
    content='',
    tokenize='trigram case_sensitive 0'
);
```

> 说明：采用无内容表（contentless）或独立映射表由 Rust 在写入 `asset_analysis`、删除 `assets` 时显式维护 `assets_ocr_fts`，避免与现有 `ON CONFLICT DO UPDATE` 触发器产生复杂锁冲突；同时提供一次性迁移函数，将现有 `ocr_summary` 自动回填进 `ocr_text` 与 `assets_ocr_fts`。

#### 4.2.3 Vision OCR 策略优化
- **Swift 侧**（`VisionBridge.swift`）：
  - 保留 `ocr_summary`（前 240 字）兼容旧逻辑，同时新增返回完整 `ocr_text`（最多 4000 字，按行 `\n` 拼接，保留段落结构便于大图复制）。
  - 新增轻量化单用途 FFI `mac_recognize_text_only(imageBytes, imageLen, outTextPtr)`：用于**后台全量 OCR 补全**与**大图按需提字**，避免重复跑 FeaturePrint / 美学 / 分类推理，单张耗时可压到 `25–50 ms`。
- **补全优先级与节流**：
  - 扫描 Stage 3 保持现有快路径（截图与 `< 600px` 小图同步跑 OCR）。
  - 后台全量补全按「截图/文档标签优先 → 拍摄时间倒序」分批（`batch = 16`，并发度 `2`）处理 `ocr_status = 0` 的本地就绪图片；对超过 2560px 的图片直接读取已缓存的 HD 缩略图（或缩放至长边 1600px）送入 Vision，既保证小字清晰可读，又避免大原图内存抖动。

### 4.3 Recall 2：SigLIP 2 自然语言文本编码与向量检索

#### 4.3.1 严格对齐现有图像向量空间
当前项目图像编码器锁定在 HuggingFace `google/siglip2-base-patch16-256` 的 commit `29d54f0126e84c6dd21cd20126fdd0e5e6c226dc`（768 维输出，L2 归一化后以 `f16` 存入 `semantic_vectors` 并同步到 `photos.usearch`）。

文本侧必须严格对齐以下 4 个约束，否则向量空间会错位：
1. **同一模型权重版本**：必须从相同 commit 导出 `text_model`（含 `text_projection` 与 L2 Normalize 输出层），最终输出 `float32[1, 768]` 单位向量。
2. **一致的分词与预处理**：与 `scripts/siglip-prompts.py` 保持一致——输入文本先执行 `.to_lowercase()`，使用对应 `tokenizer.json` 编码并 pad/truncate 到固定长度 `64`（`EOS = 1`）。
3. **文本侧 CoreML 量化**：SigLIP 2 使用多语言 Gemma 256k 词表，Embedding 矩阵占大头；采用 `coremltools` 的 `int8` / `palettize 6-bit` 权重量化，可将 `SigLIPText.mlpackage` 体积压到约 **140–190 MB**，冷启动加载 `< 300 ms`，单次文本推理 `10–20 ms`。
4. **独立可选扩展包**：发布为独立 `SigLIP2-text-offline.zip`（含 `SigLIPText.mlpackage` + `tokenizer.json` + SHA-256 校验清单），复用现有 `model.rs` 的下载、进度上报、取消与离线导入机制。

#### 4.3.2 跨塔余弦分数校准（关键细节）
在 SigLIP 2 量化双塔中：
- **图-图余弦相似度**通常高达 `0.75 ~ 0.95`（所以 `semantic_neighbors` 用 `max_distance = 0.25`）。
- **文-图余弦相似度**分布明显偏低且随 query 长度变化，真实相关图通常落在 **`0.09 ~ 0.24`**（与 `semantic/mod.rs` 中 `classify()` 使用的 `0.08 ~ 0.10` 阈值一致）。

因此，`index.rs` 新增 `search_by_vector` 时不能用固定高阈值，而应采用**相对基线 + 绝对下限双截断**：
1. 在 `photos.usearch` 中以 `query_vec` 检索 Top-240 候选，计算余弦相似度 `sim = 1.0 - dist`。
2. 统计本批候选的最高分 `best` 与中位分 `p50`（近似代表当前 query 在用户图库中的随机背景噪声水平）。
3. 仅保留同时满足以下条件的图片：
   - `sim >= 0.085`（绝对下限，过滤明显无关结果）
   - `sim >= best - 0.045`（防止长尾稀释）
   - `sim >= p50 + 0.025`（相对背景显著高于随机图）
4. 若最高分 `best < 0.095`，直接判定“画面语义无显著命中”，不强行拼凑凑数结果。

#### 4.3.3 文本编码器懒加载与内存回收
- 仅在用户首次发起语义搜索时打开 `SigLIPText.mlpackage` 并缓存在 `AppState` 的 `Mutex<Option<(TextEncoder, Instant)>>` 中。
- 连续 5 分钟无搜索请求时自动释放 CoreML 模型句柄，平时零常驻内存占用。

### 4.4 Recall 3 & RRF 多路融合重排

对于同时启用 OCR、向量与元数据的「智能混合」模式，采用 **加权 Reciprocal Rank Fusion（RRF）**：

$$\text{Score}(d) = \frac{w_{\text{ocr}}}{k + r_{\text{ocr}}(d)} + \frac{w_{\text{vec}}}{k + r_{\text{vec}}(d)} + \frac{w_{\text{meta}}}{k + r_{\text{meta}}(d)}$$

默认参数：`k = 40`，并根据 Query 形态自适应微调权重：
- **数字/单号/代码型 Query**（含连续数字 `>= 4` 位或明显英文标识符，如 `4-2-1088`、`IMG_2025`、`ERR_502`）：`w_ocr = 2.0, w_meta = 1.5, w_vec = 0.4`（字面精确命中绝对优先）。
- **自然语言描述型 Query**（如「海边日落」「穿毛衣的小猫」）：`w_vec = 1.6, w_ocr = 1.2, w_meta = 1.0`。
- **双路共同命中奖励**：若同一张图同时命中 OCR 和画面语义（例如搜「猫粮发票」），两条通路分数自然叠加，自动排到最前面，前端展示 `OCR + 画面匹配` 双重理由。

---

## 5. 模块与接口设计

### 5.1 Rust 后端新增模块与命令

| 文件路径 | 职责 |
| :--- | :--- |
| `src-tauri/src/engine/search.rs`（新增） | Query 规则解析、FTS5 OCR 检索、调用 `semantic::search_by_text`、RRF 多路融合、片段高亮提取 |
| `src-tauri/src/engine/semantic/text.rs`（新增） | `SigLIPText.mlpackage` + `tokenizer.json` 下载/校验/离线导入、Tokenize(64)、懒加载与空闲释放 |
| `src-tauri/src/engine/semantic/index.rs`（扩展） | 新增 `search_by_vector(state, query_vec, limit)`，直接复用 `photos.usearch` |
| `src-tauri/src/commands/search.rs`（新增） | 暴露搜图、OCR 补全、单图提字、文本模型管理命令 |

**Tauri Command 契约**：

```ts
// 1. 混合搜图主入口
hybrid_search_assets(request: {
  query: string;
  mode: "hybrid" | "ocr" | "semantic";
  category?: CategoryKey;
  mediaType?: "all" | "image" | "video" | "screenshot";
  sourceRoot?: string;
  contentTags?: ContentTag[];
  takenStart?: number;
  takenEnd?: number;
  limit?: number;
  offset?: number;
}): Promise<{
  items: SearchHitDto[];       // 包含 asset, matchSources("ocr"|"semantic"|"filename"|"tag"), ocrSnippet, semanticScore
  totalCount: number;
  parsedChips: ParsedFilterChip[]; // 自动解析出的时间/类型胶囊
  capabilities: {
    ocrIndexedCount: number;
    ocrTotalImages: number;
    semanticReady: boolean;
    textModelInstalled: boolean;
  };
  tookMs: number;
}>

// 2. 获取/按需识别单张图片的完整 OCR 文本（用于大图提字复制）
get_asset_ocr_text(assetId: number, recognizeIfMissing: boolean): Promise<{
  text: string;
  fromCache: boolean;
}>

// 3. 查询与启动全库后台 OCR 补全
get_ocr_index_status(): Promise<{ indexed: number; withText: number; total: number }>
start_ocr_backfill(): Promise<ScanProgress>

// 4. 管理 SigLIP 2 文本搜索包（下载 / 离线导入 / 移除）
manage_text_search_model(action: "enable" | "import" | "remove", directory?: string): Promise<void>
```

### 5.2 Swift Bridge 扩展

| 文件 | 新增 FFI 函数 | 说明 |
| :--- | :--- | :--- |
| `swift-bridge/Sources/MacBridge/VisionBridge.swift` | `mac_recognize_text_only` | 单纯执行 `VNRecognizeTextRequest`，返回完整文本（上限 4000 字），不触发美学/特征向量 |
| `swift-bridge/Sources/MacBridge/SigLIPBridge.swift` | `kuro_siglip_text_open` / `kuro_siglip_text_encode` / `kuro_siglip_text_close` | 加载 `SigLIPText.mlpackage`，输入 `int32[64]` token IDs，输出归一化 `float32[768]` |

### 5.3 前端组件与状态设计

| 文件 | 变更内容 |
| :--- | :--- |
| `src/types/media.ts` | `DesktopViewKey` 新增 `"search"`；新增 `SearchHitDto`、`HybridSearchResultDto`、`OcrIndexStatusDto` |
| `src/stores/search.ts`（新增） | 管理搜索词、模式切换、防抖查询（250ms）、最近搜索历史、多选清理状态与解析胶囊 |
| `src/views/SearchView.vue`（新增） | 统一搜图工作台：大搜索框 + 模式切换 + 筛选栏 + 结果瀑布/网格（含 OCR 高亮摘要与匹配来源徽标）+ 底部批量操作栏 |
| `src/components/gallery/LightboxModal.vue` | 增加「识别文字 / 复制文本」按钮与可折叠文本面板 |
| `src/components/modals/SettingsModal.vue` | 在「增强内容分类」下方新增「全库文字识别（OCR）」补全卡片与「自然语言搜图包（SigLIP 2 Text）」安装/离线导入/移除卡片 |

---

## 6. 离线文本塔导出脚本规划

为确保 `SigLIPText.mlpackage` 与现有 `SigLIPImage.mlpackage` 完全对齐，需在 `scripts/` 下补充 `export-siglip-text.py`（研发构建期脚本，不打包进 App）：

1. 固定拉取 `google/siglip2-base-patch16-256` 指定 revision `29d54f0126e84c6dd21cd20126fdd0e5e6c226dc`。
2. 包装 `get_text_features(input_ids)` 并末尾接 `F.normalize(dim=-1)`，以固定 shape `(1, 64)` `int32` 导出为 CoreML `mlprogram`（`minimum_deployment_target=macOS14`）。
3. 执行 `ct.optimize.coreml.linear_quantize_weights`（int8 / 6-bit palettize）压缩体积。
4. 用 `scripts/siglip-prompts.py` 中的 46 个标签做一致性回归验证：新导出 CoreML 文本塔输出的向量与现有 `resources/siglip-prompts.bin` 的逐项余弦相似度必须 **`>= 0.985`**，验证通过后打包 `SigLIP2-text-offline.zip` 并输出 SHA-256。

---

## 7. 性能、存储与工程红线

- **存储增量估算（以 10,000 张照片为例）**：
  - `ocr_text` + `assets_ocr_fts`：假设 35% 图片含文字、平均每张 180 字，约占 **4–8 MB** SQLite 空间。
  - `SigLIPText.mlpackage` + `tokenizer.json`：按需安装，约 **140–190 MB**（存于 `model_dir`，可在设置中一键移除）。
- **并发与温控**：
  - 后台 OCR 补全限定 `concurrency = 2`、每批 16 张，支持随时取消且断点续跑（靠 `ocr_status` 字段）。
- **红线坚守**：
  - 严禁下载 iCloud 云端原图来跑 OCR（仅对本地文件或已缓存本地缩略图执行）。
  - 严禁返回 Base64 缩略图（所有搜索结果沿用 `thumb://localhost/{id}`）。
  - 所有搜后清理均走 `cleanup_assets` 安全通道（本地进废纸篓，PhotoKit 进最近删除）。

---

## 8. 分阶段实施路线与验收标准

### Phase 1：OCR 全文搜图 + 统一搜图工作台 + 大图提字（零新模型，优先落地）
- **交付范围**：
  1. SQLite 新增 `ocr_text`、`ocr_status` 与 `assets_ocr_fts`（FTS5 trigram）及旧数据自动迁移。
  2. Swift Bridge 放宽 OCR 全文截断至 4000 字，新增 `mac_recognize_text_only`；Rust 实现后台全量 OCR 补全与 `hybrid_search_assets`（OCR + 文件名 + 标签别名 + 轻量时间/类型解析）。
  3. 前端落地 `SearchView.vue`、`⌘K` 快捷键、OCR 命中片段高亮、搜后批量清理/锁定，以及 Lightbox 大图提字复制。
- **验收标准**：
  - 1 万张图库中，中文 3 字以上 OCR 搜索响应 `< 30 ms`；
  - 对一张普通实拍带文字的照片（非截图）执行后台补全或大图提字后，能准确检索到并一键复制全文；
  - 现有单元测试与新增 FTS5 / 融合排序单元测试全部通过。

### Phase 2：SigLIP 2 自然语言文搜图 + 多路 RRF 融合
- **交付范围**：
  1. 编写并运行 `scripts/export-siglip-text.py` 导出对齐版 `SigLIPText.mlpackage`，验证与 `siglip-prompts.bin` 余弦一致度 `>= 0.985`，上传 Release 包。
  2. Swift Bridge 接入 `kuro_siglip_text_*`；Rust 实现 `semantic/text.rs`（分词、模型下载/离线导入、5 分钟空闲释放）与 `index.rs::search_by_vector`。
  3. 在 `engine/search.rs` 中打通 RRF 融合与双截断校准；设置弹窗新增文本搜索包管理卡片。
- **验收标准**：
  - 无需重算已有 `semantic_vectors`，安装文本包后立即支持中英文自然语言搜图；
  - 单次文搜图端到端耗时 `< 60 ms`；
  - 输入冷门无关词时不会返回满屏低相关噪声；输入混合词（如「猫 快递单号」）时双路命中项排在最前。

### Phase 3：体验增强（可选迭代）
- 搜图结果一键转入「划一划」逐张整理；
- 搜索结果支持「以该词作为筛选条件」跳入语义图谱；
- 支持按拍摄设备/相机型号/地点（若后续接入反地理编码）组合自然语言检索。
