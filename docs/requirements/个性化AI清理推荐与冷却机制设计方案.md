# 个性化 AI 清理推荐与保留冷却机制设计方案

> 适用项目：黑猫相册（KuroBox · macOS 桌面端）  
> 文档状态：需求与技术规划方案（Draft v1）  
> 创建日期：2026-12-23

---

## 一、背景与设计目标

### 1.1 现有痛点
1. **推荐缺少个性化学习**：当前「划一划（`SwipeView`）」中的「待整理」与「随机 10 项」仅按固定顺序或纯随机抽样，无法感知用户的个人保留/删除习惯；「废片审查」依赖全局静态规则与阈值，对不同用户的宽容度（如是否保留聊天截图、表情包、某类宠物/二次元图）缺乏自适应能力。
2. **「保留」状态是一次性永久屏蔽**：当前 `assets.reviewed` 仅支持 `0 / 1` 二元标记。用户当下选择保留的照片，隔 1～3 个月心态可能变化，永久隐藏会导致图库长期沉淀“半舍不得”的冗余照片；而如果完全不记录保留状态，又会反复刷到同一批照片造成疲劳。
3. **预设分类词表有天花板**：`src/types/siglip.json` 中的 50 个预设分类标签适合给用户做手动筛选，但无法覆盖个人图库里极细粒度的私人偏好（例如“自家橘猫 vs 路边猫”“某款手游结算页”“拍糊的电梯广告”）。

### 1.2 核心设计目标
- **零大模型、零新增安装包体积**：完全基于现有 Rust 后端 + SQLite 已有数据（`assets`、`asset_analysis`、`semantic_vectors`）运行，不引入 LLM 或额外神经网络权重。
- **多特征归因解耦**：将“画面内容偏好”与“画质/物理属性偏好”拆进同一联合决策模型。例如用户通常保留猫咪照片，但删掉了一张模糊失焦的猫咪照片时，模型能将删除归因于“模糊 / 低美学”，而不会误伤“猫咪”的保留倾向。
- **无预设词表限制**：模型内部吃连续数值特征 + 768 维向量局部相似度 + Vision 1300+ 动态原始词表，不依赖人工穷举标签。
- **间隔重复冷却机制**：用「保留次数 + 指数退避冷却期 + 可选永久锁定」替代粗暴的永久屏蔽。
- **毫秒级响应与安全红线**：单次划动权重更新耗时 `< 1ms`，十万级图库候选打分 `< 15ms`；仅做推荐排序与理由提示，**永不自动删除任何文件**。

---

## 二、产品交互与体验设计

### 2.1 「划一划（`SwipeView.vue`）」体验升级
1. **新增/增强抽牌模式**
   - 在切片切换条（`sliceOptions`）中新增 **「AI 猜你想删」**（或在现有「随机 10 项」旁提供智能模式切换），默认每次抽取 20 张高价值候选，刷完支持「换一批」。
   - 与现有的「分类筛选（多选标签）」正交兼容：用户可先筛选“截图”或“二次元”，再在子集内按个性化删除概率排序。
2. **卡片顶部可解释理由条（Reason Pill）**
   - 在当前照片下方元数据栏旁展示 1～2 个简短原因标签，让用户明确知道“黑猫为什么把这张拎出来”，例如：
     - 物理特征主导：`猜你想删 · 画面偏糊 · 旧截图`
     - 向量相似主导：`与此前清理的 4 张图画面相似`
     - 边界探索项：`犹豫项 · 内容偏向保留，但画面失焦`
   - 当理由由向量相似度触发时，可选提供「看相似记录」小提示，展示触发该判断的近期已删/已留特征摘要（不强行编造生硬的中文标签）。
3. **保留冷却与永久锁定快捷键**
   - `Space`（保留）：`keep_count + 1`，按冷却曲线计算 `cooldown_until`，轻提示反馈如 `已保留（第 1 次）· 30 天内不再推荐`。
   - `L`（新增，永久锁定保护）：设置 `is_locked = 1`，该照片永久不再进入「AI 猜你想删」与「随机整理」，但仍在「全部」「我的相册」「搜索」中正常可见；再次按 `L` 可解锁。
   - `↑`（标记待删） / `↓`（移入废纸篓）：仅在真正执行清理成功（非取消）时写入负样本反馈，避免误触污染模型。
   - `←` / `→`（跳过浏览）：不写入强正负反馈，仅用于翻看。

### 2.2 「偏好设置（`SettingsModal.vue`）」透明度与可控性
在偏好设置中增加「智能清理偏好」小节：
- **学习状态概览**：展示已学习样本数（保留 `N` 次 / 删除 `M` 次）、当前阶段（`冷启动先验` → `融合学习中` → `个性化生效`）。
- **保留冷却周期设置**：默认 `30 天 → 90 天 → 365 天`，允许切换为「紧凑（14/45/180 天）」或「宽松（60/180/永久）」。
- **重置偏好学习**：一键清空行为反馈日志与学到的权重（恢复初始规则先验），不影响原图、不影响已锁定的保护照片。

---

## 三、保留冷却机制（指数退避 / 间隔重复）

将现有 `assets.reviewed`（二元标记）升级为带次数与冷却时间的渐进式保护机制：

| 累计保留次数 (`keep_count`) | 默认冷却期 (`cooldown_until`) | 行为表现 |
| --- | --- | --- |
| `0`（从未整理） | 无 | 正常参与「待整理」「AI 推荐」「随机」 |
| `1` | `now + 30 天` | 30 天内不出现在推荐与随机队列；到期后以较低权重重新进入候选池 |
| `2` | `now + 90 天` | 90 天内不再打扰 |
| `>= 3` | `now + 365 天` | 进入高信任保留状态，一年内不再推荐（用户可在设置中改为 `>= 3` 自动锁定） |
| 任意（`is_locked = 1`） | 永久 | 永不进入推荐与随机清理队列 |

**向后兼容处理**：
- 保留 `assets.reviewed` 字段并保持语义兼容（首次保留时同时置 `reviewed = 1`，保证现有工作台「本周/本月/本年待整理」统计口径不突变）。
- 「AI 猜你想删」与「随机整理」查询条件统一改为：
  `deleted_at IS NULL AND is_locked = 0 AND (cooldown_until IS NULL OR cooldown_until <= :now)`。

---

## 四、无预设特征体系设计（三层特征架构）

模型不依赖 `siglip.json` 的固定 50 个分类，而是直接复用 KuroBox 已落库的三层特征：

### 4.1 第一层：客观物理与元数据连续特征（18 维，全量可用）
全部取自现有 `assets` 与 `asset_analysis` 表，经 Z-Score / Min-Max 归一化到 `[-1, 1]` 或 `[0, 1]`，负责刻画“画质好坏”和“文件形态”：

| 维度分组 | 特征项 | 数据来源 | 作用说明 |
| --- | --- | --- | --- |
| 画质清晰度 | `blur_norm`、`blur_low_flag` | `asset_analysis.blur_score` | 识别模糊、手抖、失焦 |
| 美学与曝光 | `aesthetic_norm`、`exposure_norm`、`overall_norm` | `asset_analysis.aesthetic_score / exposure_score / overall_score` | 识别构图与观感好坏 |
| 人像状态 | `has_face`、`face_quality`、`has_closed_eye`、`has_smile` | `asset_analysis` | 识别闭眼废片与优质笑脸人像 |
| 工具图特征 | `is_utility`、`has_barcode`、`ocr_len_log` | `asset_analysis` | 识别二维码、文字截图、凭证 |
| 媒体属性 | `is_screenshot`、`is_favorite`、`is_raw`、`is_live`、`is_video` | `assets.media_subtypes / media_type` | 区分收藏/RAW 保护倾向与截图倾向 |
| 体积与形态 | `file_size_log`、`age_days_log`、`extreme_aspect_flag` | `assets.file_size / taken_at / width / height` | 区分长截图、陈年旧图、超大文件 |

> **缺省降级处理**：对于尚未跑过 Vision AI 的照片，画质特征填中性均值 `0.0` 并附带 `has_vision_flag = 0`，避免未分析照片被错误惩罚。

### 4.2 第二层：768 维连续向量局部相似度（核心无预设特征，4 维标量）
这是突破预设词表的核心设计——**不给向量强行贴中文标签，直接在连续语义空间里做局部近邻匹配**：

- **向量来源**：优先使用 `semantic_vectors.embedding`（SigLIP2 768 维 f16）；若未开启 SigLIP2，自动回退到 `asset_analysis.feature_vec`（Apple Vision FeaturePrint 768 维 f32）。两套向量空间严格隔离，各自维护独立的近邻池。
- **反馈向量池（Feedback Pool）**：
  - 记录用户近期最多 $N = 3000$ 条有效表态（`keep` / `delete`）的 768 维向量快照与时间戳。
  - **关键工程细节**：`schema.sql` 中触发器 `invalidate_semantic_photo` 会在照片标记 `deleted_at IS NOT NULL` 时自动删除 `semantic_vectors` 记录。因此**必须在删除触发前，把该照片的向量快照写入 `preference_feedback` 表**，否则系统会“删完就忘”。
- **实时特征计算**：
  - 对每张候选图向量 $v$，与反馈池中「历史删除向量」和「历史保留向量」分别计算余弦相似度，叠加时间衰减权重 $\gamma(t) = e^{-\Delta t / 180\text{天}}$，取 Top-$K$（$K = 5$）聚合出 4 个标量特征：
    1. `sim_del_top1`：与最像的一张已删图的相似度；
    2. `sim_del_top5`：与最像的 5 张已删图的加权平均相似度；
    3. `sim_keep_top1`：与最像的一张已留图的相似度；
    4. `sim_margin = sim_del_top5 - sim_keep_top5`：内容净倾向差值。
  - **为何不直接拿 768 维喂逻辑回归？** 个人用户冷启动阶段只有几十到几百次操作，768 维直接回归极易过拟合；先压缩成 4 个局部近邻相似度标量，小样本下极稳，且天然支持“同图库多兴趣中心”（既留猫、又留美食、又留风景，不会因为均值向量互相抵消）。

### 4.3 第三层：Vision 1300+ 动态稀疏词表（可选加分项）
`asset_analysis.top_labels` 已经完整存储了 Apple Vision `VNClassifyImageRequest` 返回的原始英文 `identifier`（覆盖 1300+ 物体与场景），目前 `tags.rs` 仅映射了约 20 个。
- 在决策模型中可直接对 `top_labels`（置信度 $\ge 0.30$）与 `asset_tags` 建立**动态稀疏权重表（`HashMap<String, f32>`）**，无需手工维护映射关系。
- 为防止冷启动噪声，稀疏词表仅在累计有效反馈 $\ge 30$ 条、且单个词在历史反馈中出现 $\ge 3$ 次时才激活参与打分，并施加更强的 L2 正则约束。

---

## 五、轻量化高速决策模型（纯 Rust 在线学习引擎）

### 5.1 模型选型：先验锚定的 L2 正则在线逻辑回归
不采用 GBDT / 随机森林（几十条样本易过拟合、无法单步在线更新）或 LLM（延迟高、耗电）：

$$P(\text{删除} \mid x) = \sigma\left(w^\top x + w_{\text{sparse}}^\top s + b\right), \quad \sigma(z) = \frac{1}{1 + e^{-z}}$$

**核心机制**：
1. **先验锚定（Prior-Anchored Regularization）**
   - 构造初始先验权重 $w_0$：直接对齐现有 `scoring.rs` 与 `utility.rs` 经验（例如 `blur_low_flag`、`has_closed_eye`、`is_utility`、`is_screenshot` 给正先验；`is_favorite`、`aesthetic_norm`、`overall_norm` 给负先验）。
   - 优化目标不是把权重拉向 $0$，而是拉向先验 $w_0$：
     $$\mathcal{L}(w) = -\alpha_y \left[ y \log \hat{p} + (1 - y)\log(1 - \hat{p}) \right] + \frac{\lambda}{2} \|w - w_0\|^2 + \frac{\lambda_s}{2} \|w_{\text{sparse}}\|^2$$
   - 这样在 **0 条反馈（冷启动）** 时模型即具备良好的基础排序；随着用户操作增多，数据梯度平滑覆盖先验，不会出现“删了 1 张图权重就剧烈震荡”的问题。
2. **类别不平衡校正（$\alpha_y$）**
   - 用户通常“保留”远多于“删除”（或反之）。按近期滑动窗口统计正负样本比例动态设置 $\alpha_y$（并限幅在 `[0.5, 2.5]`），防止模型退化成“全预测保留”。
3. **双轨更新机制（毫秒级实时 + 轻量回放）**
   - **实时单步更新**：每次 `keep (y=0)` 或 `delete (y=1)` 后，立即执行 1 步 AdaGrad / SGD 更新并写回内存与 SQLite（耗时 `< 0.5ms`）。
   - **轻量周期重校准**：每累计 20 条新反馈，在后台线程用最近 1000 条反馈记录做 8 轮全量 Mini-Batch 校准（纯 Rust 浮点运算，耗时 `< 5ms`），避免纯在线学习的时序遗忘问题，并保证删除某条误操作反馈后模型可干净回滚。

### 5.2 “模糊的猫”归因解耦推演
假设用户此前保留过 20 张清晰的猫（`sim_keep_top5 = 0.86`, `blur_low = 0`, `aesthetic = +0.6`），删除过 15 张模糊废片（`blur_low = 1`, `aesthetic = -0.5`）：
- 模型学得典型权重：$w_{\text{sim\_keep}} \approx -2.4$，$w_{\text{blur\_low}} \approx +3.1$，$w_{\text{aesthetic}} \approx -1.6$。
- **场景 A（新拍的清晰猫）**：$z \approx -2.4(0.85) + 3.1(0) - 1.6(0.6) = -3.0 \Rightarrow P(\text{删除}) \approx 4.7\%$（几乎不会被推出来）。
- **场景 B（新拍的模糊失焦猫）**：$z \approx -2.4(0.80) + 3.1(1) - 1.6(-0.5) = +1.98 \Rightarrow P(\text{删除}) \approx 87.9\%$（依然会被推荐出来供确认，且理由条展示 `画面偏糊 · 尽管内容偏向保留`）。
- 当用户删掉场景 B 后，因为 `blur_low = 1` 和 `aesthetic = -0.5` 处于激活状态，联合回归的梯度主要归因到画质与失焦维度，不会大幅破坏 `sim_keep` 的负权重。

---

## 六、抽牌混排与性能预算

### 6.1 7 : 2 : 1 混排策略（防信息茧房 + 主动学习）
每次生成 20 张「AI 猜你想删」牌组时，不按删除概率 100% 死板截取，而是按比例分层抽样并打散：
- **70% 高概率待删（Exploitation）**：从删除概率最高的候选池中采样，保证清理效率与爽感；
- **20% 边界不确定样本（Active Learning）**：抽取 $P(\text{删除}) \in [0.40, 0.60]$ 的照片（例如“拍了猫但有点糊”），用户每表态一次对模型决策边界的信息增益最大；
- **10% 纯随机探索（Exploration）**：从剩余未冷却及刚结束冷却的老照片中随机抽取，防止模型陷入单一品类（例如只推截图），持续发现新的兴趣边界。

### 6.2 同组防扎堆（Diversity Guard）
同一连拍组（相同 `asset_groups.group_id`）或同 2 分钟时间窗内的近似照片，在单次 20 张牌组中最多只选 1 张（选删除分最高者），避免用户连续划到 10 张几乎一样的照片。

### 6.3 性能与内存预算（以 10 万张图库为基准）
- **候选预筛**：SQLite 通过 `idx_assets_cooldown` 索引直接筛掉 `deleted_at IS NOT NULL`、`is_locked = 1` 与冷却中的照片，每次抽牌先拉取最多 2,000～3,000 条候选元数据与特征（或全库分批扫描），耗时 `< 8ms`。
- **向量相似度计算**：反馈池上限 3,000 条 × 768 维 f16 ≈ `4.6 MB` 常驻内存（懒加载，进入划一划时加载）；在 Apple Silicon 上利用 Rust SIMD / 自动向量化做点积，2,000 候选 × 3,000 反馈样本可用简易簇心预筛（先比对 16 个删/留 Mini-Cluster 中心，再精算 Top-K），单次抽牌总耗时控制在 **`10～20ms`** 内。

---

## 七、数据库 Schema 变更设计

基于现有 `src-tauri/src/db/schema.sql`，以幂等迁移方式新增字段与两张表：

```sql
-- 1. 扩展 assets 表：支持保留次数、冷却期与永久锁定
ALTER TABLE assets ADD COLUMN keep_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE assets ADD COLUMN last_reviewed_at INTEGER;
ALTER TABLE assets ADD COLUMN cooldown_until INTEGER;
ALTER TABLE assets ADD COLUMN is_locked INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_assets_cooldown
    ON assets(deleted_at, is_locked, cooldown_until);

-- 2. 用户整理行为反馈表（保存删除前的向量与特征快照，避免删除触发器清掉向量）
CREATE TABLE IF NOT EXISTS preference_feedback (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id        INTEGER,                    -- 删除后仍保留历史记录，不级联删除
    action          TEXT NOT NULL,              -- 'keep' | 'delete' | 'lock'
    source_view     TEXT NOT NULL DEFAULT 'swipe',
    dense_features  BLOB NOT NULL,              -- 18 维 f32 LE 物理特征快照（72 字节）
    sparse_labels   TEXT DEFAULT '[]',          -- JSON 数组：触发的 top_labels / tags
    vec_space       TEXT,                       -- 'siglip2' | 'vision_fp' | NULL
    vec_blob        BLOB,                       -- 768 维 f16/f32 向量快照（供 kNN 相似度池）
    created_at      INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_pref_feedback_time ON preference_feedback(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_pref_feedback_action ON preference_feedback(action, created_at DESC);

-- 3. 模型权重持久化（也可复用现有 app_settings 表，键名 'cleanup_pref_model_v1'）
-- JSON 结构包含：version, sample_keep, sample_delete, bias, dense_weights[22], sparse_weights{}, updated_at
```

---

## 八、Rust 后端与前端改造清单

### 8.1 Rust 后端（`src-tauri/src/`）
1. **新增引擎模块 `engine/preference.rs`**
   - `extract_dense_features(row) -> [f32; 18]`：从 SQLite 行构造归一化物理特征向量。
   - `FeedbackVectorPool`：内存缓存近期保留/删除向量快照，提供 `compute_knn_signals(vec_space, vec) -> KnnSignals`（含 Top-K 相似度与最相似历史 ID）。
   - `PreferenceModel`：封装先验权重 $w_0$、在线单步更新 `update_one()`、周期校准 `recalibrate()`、预测打分与归因提取 `score_with_reasons()`。
   - `build_smart_swipe_deck()`：实现 7:2:1 混排与同组去重逻辑。
2. **接入现有写路径（`commands/library.rs`）**
   - `cleanup_assets`：仅对 `succeeded` 列表（排除 `USER_CANCELLED` 和失败项），在调用 `mark_assets_deleted` **之前**提取特征与向量快照，写入 `preference_feedback(action='delete')` 并触发模型更新。
   - `mark_asset_reviewed` / `mark_assets_reviewed`：当 `reviewed == true` 时，递增 `keep_count`、写入 `last_reviewed_at` 与 `cooldown_until`，记录 `preference_feedback(action='keep')` 并更新模型。
3. **新增 Tauri IPC 命令（`commands/library.rs` & `lib.rs`）**
   - `get_smart_swipe_deck(limit, content_tags)`：返回带预测分与理由标签的 `SmartSwipeItemDto[]`。
   - `set_asset_locked(asset_id, locked)`：切换永久保护锁定状态。
   - `get_preference_model_stats()`：返回模型阶段、样本数、Top 正负权重特征摘要。
   - `reset_preference_model()`：清空反馈日志并重置权重为先验。

### 8.2 前端改造（`src/`）
- **`src/types/media.ts`**：扩展 `CategoryKey` 增加 `'smart_recommend'`；扩展 `MediaAssetDto` 增加可选字段 `keepCount`、`cooldownUntil`、`isLocked`、`recommendScore`、`recommendReasons`、`recommendMode`（`high_risk` / `boundary` / `explore`）。
- **`src/stores/cleanup.ts`**：
  - `refreshSwipeDeck` 对接 `get_smart_swipe_deck`；
  - `swipeKeepCurrent` 展示本次冷却天数提示；
  - 新增 `swipeToggleLockCurrent`。
- **`src/views/SwipeView.vue`**：
  - 顶部切片条增加「AI 猜你想删」入口；
  - 照片信息区增加可解释理由标签与「已锁定」徽标；
  - 底部快捷键栏增加 `L 永久锁定`。
- **`src/components/modals/SettingsModal.vue`**：增加「智能清理偏好」卡片（状态展示、冷却梯度选择、一键重置）。

---

## 九、分阶段实施路线与验收标准

### Phase 1：冷却机制 + 物理特征在线学习（MVP）
- **范围**：完成 `assets` 冷却/锁定字段迁移、`preference_feedback` 表、18 维物理特征在线逻辑回归、7:2:1 抽牌、`SwipeView`「AI 猜你想删」与 `L` 锁定键。
- **验收标准**：
  - 保留 1 次后 30 天内不再出现在智能推荐/随机队列，锁定后永不出现；
  - 连续删除 10 张模糊截图、保留 10 张高美学清晰图后，下一批推荐中模糊/截图占比显著提升；
  - 单步更新 `< 1ms`，20 张抽牌 `< 15ms`。

### Phase 2：768 维向量局部相似度 + 动态词表（完全去预设化）
- **范围**：接入 `semantic_vectors`（SigLIP2）与 `feature_vec`（Vision FeaturePrint）双空间反馈向量池 + Top-K 相似度特征 + `top_labels` 动态稀疏词表；前端展示「与此前清理的 N 张图画面相似」提示。
- **验收标准**：
  - 在 Rust 单元测试中构造「保留 20 张清晰猫 + 删除 15 张模糊图 + 删除 1 张模糊猫」仿真场景，验证新清晰猫删除概率 `< 0.15`，新模糊猫删除概率 `> 0.70`；
  - 对未出现在 `siglip.json` 中的自定义重复视觉类型（如某款特定软件界面），连续删除 5 张后同类型新图排序明显跃升。

### Phase 3：偏好面板与调优
- **范围**：`SettingsModal` 偏好状态卡片、自定义冷却档位、一键重置偏好模型、清理统计与边界样本解释文案打磨。
- **验收标准**：重置后立即恢复初始先验排序且不误删锁定标记；离线/未开 SigLIP2 模式下全流程无报错优雅降级。
