#!/usr/bin/env python3
"""
导出黑猫相册（KuroBox）中英双语裁剪版 SigLIP 2 文本塔 CoreML 模型包：
1. 锁定 google/siglip2-base-patch16-256 官方 commit (`3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab`)
   —— 对应图像塔社区 CoreML 包 `Crjstobal/siglip2-base-patch16-256-coreml @ 29d54f0126e84c6dd21cd20126fdd0e5e6c226dc`
2. 使用 BPE 合并树闭包策略将 256,000 维 Gemma 多语言词表裁剪为中英双语词表（约 51.8k 词，减少约 79.8%）：
   - 保留特殊 token（0..3）与全部 256 个字节回退 `<0x00>..<0xFF>`（ID 217..472）
   - 保留全部单字符可打印 ASCII 与 `'▁'`
   - 剔除所有含大写 ASCII 字母（A-Z）的词条（SigLIP 2 输入全小写）
   - 全量保留所有中文字词（约 22.2k，中文零损失）
   - 保留 id < 55000 的高频小写英文/数字/常用符号词条
   - 必留 `src/types/siglip.json` 全部 50 条英文 prompt 的 token 及其 BPE 合并祖先词条
3. 切片 `text_model.embeddings.token_embedding` 并同步重映射词表 ID
4. 导出 FP16 计算 + INT8 权重量化的 `SigLIPText.mlpackage` + `vocab_zh_en.json`（含 `LICENSE`、`NOTICE`）
5. 与现有 `src-tauri/resources/siglip-prompts.bin` 基准向量及未裁剪 PyTorch 参考模型做余弦相似度自检（要求 >= 0.985）
6. 打包为 `.kurobox/SigLIP2-text-zh-en-offline.zip` 并打印精确字节数、SHA-256 与 Release 上传指引

用法（需本机安装 Python 3.10+ 与依赖）：
  pip install "torch<2.7" "transformers>=4.49,<5" "coremltools>=8.0" sentencepiece protobuf "numpy<2"
  HF_HUB_DISABLE_XET=1 PYTHONDONTWRITEBYTECODE=1 python3 scripts/export-siglip-text.py
"""

from __future__ import annotations

import hashlib
import json
import shutil
import struct
import sys
import zipfile
from pathlib import Path

MODEL_ID = "google/siglip2-base-patch16-256"
# 对应 Crjstobal/siglip2-base-patch16-256-coreml @ 29d54f0126e84c6dd21cd20126fdd0e5e6c226dc 的官方源权重
REVISION = "3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab"
MAX_SEQ_LEN = 64
DIM = 768
ASCII_RANK_CAP = 55000
MIN_COSINE = 0.985

REPO_ROOT = Path(__file__).resolve().parent.parent
OUT_ROOT = REPO_ROOT / ".kurobox"
STAGE_DIR = OUT_ROOT / "SigLIP2-text-zh-en"
ZIP_PATH = OUT_ROOT / "SigLIP2-text-zh-en-offline.zip"
PROMPTS_BIN = REPO_ROOT / "src-tauri" / "resources" / "siglip-prompts.bin"
SIGLIP_JSON = REPO_ROOT / "src" / "types" / "siglip.json"
LICENSE_FILE = REPO_ROOT / "src-tauri" / "resources" / "SigLIP-LICENSE"
NOTICE_FILE = REPO_ROOT / "src-tauri" / "resources" / "SigLIP-NOTICE"


def is_cjk_char(ch: str) -> bool:
    code = ord(ch)
    return (
        0x4E00 <= code <= 0x9FFF
        or 0x3400 <= code <= 0x4DBF
        or 0x3000 <= code <= 0x303F  # CJK 标点
        or 0xFF00 <= code <= 0xFFEF  # 全角标点与字符
    )


def bpe_encode(
    text: str,
    piece_to_id: dict[str, tuple[int, float]],
    byte_to_id: dict[int, int],
    eos_id: int,
    pad_id: int,
    max_len: int = MAX_SEQ_LEN,
) -> list[int]:
    """与 Rust `ZhEnTokenizer::encode` 完全一致的 Gemma SentencePiece BPE 编码。

    注意：SigLIP 2 的 GemmaTokenizer 不在句首添加 `▁`，仅将内部连续空白替换为单个 `▁`。
    未命中的字符回退为 UTF-8 字节 token `<0xXX>`，且字节回退 token 不参与合并。
    """
    normalized = " ".join(text.strip().lower().split()).replace(" ", "▁")
    if not normalized:
        return [eos_id] + [pad_id] * (max_len - 1)

    symbols: list[tuple[str | None, int]] = []
    for ch in normalized:
        info = piece_to_id.get(ch)
        if info is not None:
            symbols.append((ch, info[0]))
        else:
            for b in ch.encode("utf-8"):
                bid = byte_to_id.get(b)
                if bid is not None:
                    symbols.append((None, bid))

    while len(symbols) > 1:
        best_score: float | None = None
        best_idx = -1
        best_merged = ""
        best_id = -1
        for i in range(len(symbols) - 1):
            left, _ = symbols[i]
            right, _ = symbols[i + 1]
            if left is None or right is None:
                continue
            merged = left + right
            info = piece_to_id.get(merged)
            if info is not None:
                tid, sc = info
                if best_score is None or sc > best_score:
                    best_score = sc
                    best_idx = i
                    best_merged = merged
                    best_id = tid
        if best_idx < 0:
            break
        symbols[best_idx : best_idx + 2] = [(best_merged, best_id)]

    ids = [tid for _, tid in symbols][: max_len - 1]
    ids.append(eos_id)
    ids.extend([pad_id] * (max_len - len(ids)))
    return ids


def build_pruned_vocab(tokenizer):
    """基于 BPE 合并树闭包裁剪中英双语词表。

    返回 (keep_old_ids, pieces_with_scores, new_eos_id, new_pad_id)。
    """
    sp = getattr(tokenizer, "sp_model", None)
    if sp is None:
        raise RuntimeError("当前 tokenizer 缺少 sp_model，请确认已安装 sentencepiece 并使用 slow tokenizer")

    vocab_size = sp.get_piece_size()
    full_p2i = {sp.id_to_piece(i): (i, float(sp.get_score(i))) for i in range(vocab_size)}

    eos_old = tokenizer.eos_token_id if tokenizer.eos_token_id is not None else 1
    pad_old = tokenizer.pad_token_id if tokenizer.pad_token_id is not None else 0

    # 1. 基础特殊 token 与全部 256 个 UTF-8 字节回退 token（Gemma 中位于 217..472）
    keep: set[int] = {0, 1, 2, 3, eos_old, pad_old}
    for i in range(vocab_size):
        p = sp.id_to_piece(i)
        if len(p) == 6 and p.startswith("<0x") and p.endswith(">"):
            keep.add(i)

    # 2. 必留 src/types/siglip.json 全部英文 prompt 编码出的 token
    siglip_labels: dict[str, list[str]] = {}
    if SIGLIP_JSON.is_file():
        siglip_labels = json.loads(SIGLIP_JSON.read_text(encoding="utf-8"))
        for _, (_, prompt) in siglip_labels.items():
            for tid in tokenizer(prompt.lower(), add_special_tokens=False)["input_ids"]:
                keep.add(tid)

    # 3. 按规则筛选单字符 ASCII、全部 CJK 词条、高频小写英文词条
    for old_id in range(vocab_size):
        if old_id in keep:
            continue
        p = sp.id_to_piece(old_id)
        if p.startswith("<") and p.endswith(">"):
            continue
        if len(p) == 1 and (ord(p) < 128 or p == "▁"):
            keep.add(old_id)
            continue
        s = p.replace("▁", "")
        if not s:
            if len(p) <= 2:
                keep.add(old_id)
            continue
        # SigLIP 2 输入全小写，剔除所有含大写 ASCII 字母的词条
        if any("A" <= ch <= "Z" for ch in s):
            continue
        if any(is_cjk_char(ch) for ch in s):
            if all(is_cjk_char(ch) or ord(ch) < 128 for ch in s):
                keep.add(old_id)
        elif (
            old_id < ASCII_RANK_CAP
            and all(("a" <= ch <= "z") or ("0" <= ch <= "9") or ch in "-'.,:/" for ch in s)
            and len(s) <= 20
        ):
            keep.add(old_id)

    # 4. 为所有保留的多字符普通词条补全 BPE 合并祖先，确保贪心合并可达
    def add_ancestors(piece_str: str) -> None:
        syms = list(piece_str)
        while len(syms) > 1:
            best_score: float | None = None
            best_i = -1
            for idx in range(len(syms) - 1):
                merged = syms[idx] + syms[idx + 1]
                info = full_p2i.get(merged)
                if info is not None and (best_score is None or info[1] > best_score):
                    best_score = info[1]
                    best_i = idx
            if best_i < 0:
                break
            merged = syms[best_i] + syms[best_i + 1]
            keep.add(full_p2i[merged][0])
            syms[best_i : best_i + 2] = [merged]

    for old_id in list(keep):
        p = sp.id_to_piece(old_id)
        if not (p.startswith("<") and p.endswith(">")) and len(p) > 1:
            add_ancestors(p)

    keep_old_ids = sorted(keep)
    pieces: list[list[object]] = []
    for old_id in keep_old_ids:
        piece = sp.id_to_piece(old_id)
        score = float(sp.get_score(old_id))
        score_val: int | float = int(score) if score.is_integer() else round(score, 1)
        pieces.append([piece, score_val])

    old_to_new = {old: new for new, old in enumerate(keep_old_ids)}
    return keep_old_ids, pieces, old_to_new[eos_old], old_to_new[pad_old]


def load_reference_prompts() -> dict[str, list[float]]:
    """读取仓库内已有的 siglip-prompts.bin，用于校验裁剪量化后的余弦精度。"""
    if not PROMPTS_BIN.is_file():
        return {}
    data = PROMPTS_BIN.read_bytes()
    refs: dict[str, list[float]] = {}
    pos = 0
    while pos < len(data):
        end = data.index(0, pos)
        key = data[pos:end].decode("utf-8")
        pos = end + 1
        vec = list(struct.unpack(f"<{DIM}f", data[pos : pos + DIM * 4]))
        refs[key] = vec
        pos += DIM * 4
    return refs


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def build_lookup_tables(
    pieces: list[list[object]], eos_id: int, pad_id: int
) -> tuple[dict[str, tuple[int, float]], dict[int, int]]:
    piece_to_id: dict[str, tuple[int, float]] = {}
    byte_to_id: dict[int, int] = {}
    for idx, (piece_raw, score_raw) in enumerate(pieces):
        piece = str(piece_raw)
        score = float(score_raw)
        if len(piece) == 6 and piece.startswith("<0x") and piece.endswith(">"):
            byte_to_id[int(piece[3:5], 16)] = idx
            continue
        if idx == eos_id or idx == pad_id or (piece.startswith("<") and piece.endswith(">")):
            continue
        piece_to_id[piece] = (idx, score)
    return piece_to_id, byte_to_id


def main() -> int:
    try:
        import coremltools as ct
        import numpy as np
        import torch
        from transformers import AutoModel, AutoTokenizer
    except ImportError as exc:
        print(f"缺少必要依赖: {exc}")
        print('请先运行: pip install "torch<2.7" "transformers>=4.49,<5" "coremltools>=8.0" sentencepiece protobuf "numpy<2"')
        return 1

    print(f"[1/6] 加载 SigLIP 2 模型 ({MODEL_ID} @ {REVISION[:10]})...")
    tokenizer = AutoTokenizer.from_pretrained(MODEL_ID, revision=REVISION, use_fast=False)
    model = AutoModel.from_pretrained(
        MODEL_ID,
        revision=REVISION,
        dtype=torch.float32,
        attn_implementation="eager",
    )
    model.eval()

    class SigLIPTextWrapper(torch.nn.Module):
        def __init__(self, inner):
            super().__init__()
            self.inner = inner

        def forward(self, input_ids: torch.Tensor) -> torch.Tensor:
            out = self.inner(input_ids=input_ids)
            pooled = out.pooler_output
            return pooled / pooled.norm(p=2, dim=-1, keepdim=True).clamp(min=1e-6)

    # 先计算未裁剪原版 PyTorch 模型在测试查询上的参考向量
    test_queries = [
        "a photo of a cat on grass",
        "sunset on the beach",
        "草坪上的猫",
        "海边日落",
        "微信聊天记录截图",
        "快递取件码发票",
    ]
    full_wrapper = SigLIPTextWrapper(model.text_model).eval()
    orig_ref_vecs: dict[str, np.ndarray] = {}
    with torch.no_grad():
        for q in test_queries:
            orig_ids = tokenizer(
                q.lower(), padding="max_length", truncation=True, max_length=MAX_SEQ_LEN
            )["input_ids"]
            vec = full_wrapper(torch.tensor([orig_ids], dtype=torch.long)).numpy()[0]
            orig_ref_vecs[q] = vec / max(float(np.linalg.norm(vec)), 1e-6)

    print("[2/6] 按 BPE 合并树闭包裁剪 256k 多语言词表 -> 中英双语词表...")
    keep_old_ids, pieces, new_eos_id, new_pad_id = build_pruned_vocab(tokenizer)
    print(
        f"      原始词表: {tokenizer.vocab_size:,} -> 裁剪后词表: {len(keep_old_ids):,} "
        f"(减少 {(1 - len(keep_old_ids) / tokenizer.vocab_size) * 100:.1f}%)"
    )

    # 切片 token_embedding 权重
    text_model = model.text_model
    old_emb = text_model.embeddings.token_embedding
    keep_idx_tensor = torch.tensor(keep_old_ids, dtype=torch.long)
    new_weight = old_emb.weight.data.index_select(0, keep_idx_tensor).clone()
    new_emb = torch.nn.Embedding(len(keep_old_ids), old_emb.embedding_dim)
    new_emb.weight.data.copy_(new_weight)
    text_model.embeddings.token_embedding = new_emb

    wrapper = SigLIPTextWrapper(text_model).eval()

    print("[3/6] 追踪并导出 CoreML 模型 (FP16 + INT8 权重量化)...")
    example_ids = torch.zeros((1, MAX_SEQ_LEN), dtype=torch.int32)
    example_ids[0, 0] = new_eos_id
    with torch.no_grad():
        traced = torch.jit.trace(wrapper, (example_ids,))

    mlmodel = ct.convert(
        traced,
        convert_to="mlprogram",
        minimum_deployment_target=ct.target.macOS14,
        compute_precision=ct.precision.FLOAT16,
        inputs=[ct.TensorType(name="input_ids", shape=(1, MAX_SEQ_LEN), dtype=np.int32)],
        outputs=[ct.TensorType(name="embedding", dtype=np.float32)],
    )

    op_config = ct.optimize.coreml.OpLinearQuantizerConfig(
        mode="linear_symmetric",
        dtype="int8",
        weight_threshold=512,
    )
    opt_config = ct.optimize.coreml.OptimizationConfig(global_config=op_config)
    quantized_model = ct.optimize.coreml.linear_quantize_weights(mlmodel, config=opt_config)

    print("[4/6] 写入 SigLIPText.mlpackage、vocab_zh_en.json、LICENSE 与 NOTICE...")
    if STAGE_DIR.exists():
        shutil.rmtree(STAGE_DIR)
    STAGE_DIR.mkdir(parents=True, exist_ok=True)

    pkg_path = STAGE_DIR / "SigLIPText.mlpackage"
    quantized_model.save(str(pkg_path))

    vocab_path = STAGE_DIR / "vocab_zh_en.json"
    vocab_payload = {
        "model": MODEL_ID,
        "revision": REVISION,
        "tokenizer_type": "gemma_bpe",
        "eos_id": new_eos_id,
        "pad_id": new_pad_id,
        "max_len": MAX_SEQ_LEN,
        "pieces": pieces,
    }
    vocab_path.write_text(json.dumps(vocab_payload, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")

    if LICENSE_FILE.is_file():
        shutil.copy2(LICENSE_FILE, STAGE_DIR / "LICENSE")
    if NOTICE_FILE.is_file():
        shutil.copy2(NOTICE_FILE, STAGE_DIR / "NOTICE")

    print("[5/6] 校验量化前后与 siglip-prompts.bin 基准余弦相似度...")
    piece_to_id, byte_to_id = build_lookup_tables(pieces, new_eos_id, new_pad_id)

    def predict_text(text: str) -> np.ndarray:
        ids = bpe_encode(text, piece_to_id, byte_to_id, new_eos_id, new_pad_id, MAX_SEQ_LEN)
        inp = np.array([ids], dtype=np.int32)
        pred_vec = quantized_model.predict({"input_ids": inp})["embedding"].reshape(-1)
        return pred_vec / max(float(np.linalg.norm(pred_vec)), 1e-6)

    min_query_cos = 1.0
    for q in test_queries:
        pred_vec = predict_text(q)
        cos = float(np.dot(orig_ref_vecs[q], pred_vec))
        min_query_cos = min(min_query_cos, cos)
        print(f"      查询「{q}」 vs 原版 PyTorch -> cosine = {cos:.4f}")

    ref_prompts = load_reference_prompts()
    siglip_labels = json.loads(SIGLIP_JSON.read_text(encoding="utf-8")) if SIGLIP_JSON.is_file() else {}
    min_ref_cos = 1.0
    ref_cos_list: list[tuple[str, float]] = []
    if ref_prompts and siglip_labels:
        for key, ref_vec_raw in sorted(ref_prompts.items()):
            if key not in siglip_labels:
                continue
            prompt_text = siglip_labels[key][1]
            pred_vec = predict_text(prompt_text)
            ref_vec = np.array(ref_vec_raw, dtype=np.float32)
            ref_vec = ref_vec / max(float(np.linalg.norm(ref_vec)), 1e-6)
            cos = float(np.dot(ref_vec, pred_vec))
            ref_cos_list.append((key, cos))
            min_ref_cos = min(min_ref_cos, cos)
        avg_ref_cos = sum(c for _, c in ref_cos_list) / len(ref_cos_list)
        worst = sorted(ref_cos_list, key=lambda x: x[1])[:5]
        print(
            f"      siglip-prompts.bin 基准 ({len(ref_cos_list)} 条): "
            f"avg = {avg_ref_cos:.4f}, min = {min_ref_cos:.4f}, "
            f"最低 5 项 = {[(k, round(c, 4)) for k, c in worst]}"
        )
    else:
        print("      未找到 siglip-prompts.bin 或 siglip.json，跳过基准校验")

    if min_query_cos < MIN_COSINE or (ref_cos_list and min_ref_cos < MIN_COSINE):
        print(
            f"错误: 余弦相似度低于阈值 {MIN_COSINE:.3f} "
            f"(queries min={min_query_cos:.4f}, refs min={min_ref_cos:.4f})"
        )
        return 2

    print(f"[6/6] 打包 {ZIP_PATH} ...")
    OUT_ROOT.mkdir(parents=True, exist_ok=True)
    if ZIP_PATH.exists():
        ZIP_PATH.unlink()
    with zipfile.ZipFile(ZIP_PATH, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        for file_path in sorted(STAGE_DIR.rglob("*")):
            if file_path.is_file():
                arcname = file_path.relative_to(OUT_ROOT)
                zf.write(file_path, arcname)

    zip_size = ZIP_PATH.stat().st_size
    zip_sha = sha256_file(ZIP_PATH)
    print("\n============================================================")
    print(f"导出完成: {ZIP_PATH}")
    print(f"压缩包大小: {zip_size / (1024 * 1024):.2f} MB ({zip_size:,} bytes)")
    print(f"SHA-256:    {zip_sha}")
    print("============================================================")
    print("下一步：")
    print("1. 可直接在黑猫相册 -> 偏好设置 -> 本地智能搜图 -> 离线导入，选择:")
    print(f"   {STAGE_DIR}")
    print("2. 上传到 GitHub Release (tag: siglip2-text-zh-en-v1) 附件：")
    print(f"   附件文件名保持为: {ZIP_PATH.name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
