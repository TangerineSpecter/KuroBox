#!/usr/bin/env python3
"""
导出黑猫相册（KuroBox）Windows 端中英双语裁剪版 SigLIP 2 文本塔 ONNX 模型包：
1. 与 `scripts/export-siglip-text.py` 完全共享词表裁剪逻辑与 `vocab_zh_en.json`
2. 导出 `siglip2-text-zh-en.onnx`（INT8 动态量化，输入 `input_ids [1, 64]` int64，输出 `embedding [1, 768]`）
3. 与 `src-tauri/resources/siglip-prompts.bin` 基准向量做余弦相似度校验（>= 0.985）
4. 打包为 `.kurobox/SigLIP2-text-zh-en-onnx-offline.zip`，供上传至 GitHub Release `siglip2-text-zh-en-onnx-v1`

用法：
  pip install "torch<2.7" "transformers>=4.49,<5" onnx onnxruntime sentencepiece protobuf "numpy<2"
  HF_HUB_DISABLE_XET=1 PYTHONDONTWRITEBYTECODE=1 python3 scripts/export-siglip-text-onnx.py
"""

from __future__ import annotations

import importlib.util
import json
import shutil
import sys
import zipfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
OUT_ROOT = REPO_ROOT / ".kurobox"
STAGE_DIR = OUT_ROOT / "SigLIP2-text-zh-en-onnx"
ZIP_PATH = OUT_ROOT / "SigLIP2-text-zh-en-onnx-offline.zip"


def load_base_module():
    base_script = Path(__file__).resolve().parent / "export-siglip-text.py"
    spec = importlib.util.spec_from_file_location("export_siglip_text_base", base_script)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def quantize_weights_dq_int8(model_in: Path, model_out: Path, min_elems: int = 512) -> int:
    """标准 ONNX opset 17 per-channel 对称 INT8 仅权重量化（DequantizeLinear + FP32 算子）。

    与 macOS CoreML `linear_quantize_weights` 数学等价，避免动态激活量化带来的精度退化，
    且 100% 为标准 ONNX 算子，兼容 Windows DirectML GPU 与 CPU。
    """
    import numpy as np
    import onnx
    from onnx import TensorProto, helper, numpy_helper

    model = onnx.load(str(model_in))
    graph = model.graph
    new_inits = []
    dq_nodes = []
    replaced: dict[str, str] = {}
    q_count = 0

    for init in graph.initializer:
        if init.data_type == TensorProto.FLOAT and len(init.dims) >= 2:
            arr = numpy_helper.to_array(init)
            if arr.size >= min_elems:
                axis = 0
                for node in graph.node:
                    if init.name in node.input:
                        if node.op_type == "MatMul" and len(node.input) > 1 and node.input[1] == init.name and arr.ndim == 2:
                            axis = 1
                        break
                reduce_axes = tuple(i for i in range(arr.ndim) if i != axis)
                max_abs = np.max(np.abs(arr), axis=reduce_axes)
                scale = np.where(max_abs > 1e-12, max_abs / 127.0, 1.0).astype(np.float32)
                bcast_shape = [1] * arr.ndim
                bcast_shape[axis] = arr.shape[axis]
                q = np.clip(np.round(arr / scale.reshape(bcast_shape)), -127, 127).astype(np.int8)

                q_name = f"{init.name}_int8"
                s_name = f"{init.name}_scale"
                zp_name = f"{init.name}_zp"
                dq_out = f"{init.name}_dq"

                new_inits.append(numpy_helper.from_array(q, name=q_name))
                new_inits.append(numpy_helper.from_array(scale, name=s_name))
                new_inits.append(numpy_helper.from_array(np.zeros_like(scale, dtype=np.int8), name=zp_name))
                dq_nodes.append(
                    helper.make_node(
                        "DequantizeLinear",
                        inputs=[q_name, s_name, zp_name],
                        outputs=[dq_out],
                        name=f"{init.name}_DequantizeLinear",
                        axis=axis,
                    )
                )
                replaced[init.name] = dq_out
                q_count += 1
                continue
        new_inits.append(init)

    for node in graph.node:
        for i, inp in enumerate(node.input):
            if inp in replaced:
                node.input[i] = replaced[inp]

    del graph.initializer[:]
    graph.initializer.extend(new_inits)
    for idx, dq in enumerate(dq_nodes):
        graph.node.insert(idx, dq)

    onnx.save(model, str(model_out))
    onnx.checker.check_model(str(model_out))
    return q_count


def main() -> int:
    base = load_base_module()

    import numpy as np
    import onnxruntime as ort
    import torch
    from transformers import AutoModel, AutoTokenizer

    print(f"[1/5] 加载模型与词表 {base.MODEL_ID} @ {base.REVISION} ...")
    tokenizer = AutoTokenizer.from_pretrained(base.MODEL_ID, revision=base.REVISION, use_fast=False)

    model = AutoModel.from_pretrained(
        base.MODEL_ID,
        revision=base.REVISION,
        dtype=torch.float32,
        attn_implementation="eager",
    )
    model.eval()
    text_model = model.text_model

    print("[2/5] 裁剪中英双语词表并切片 Embedding ...")
    keep_ids, pieces, new_eos_id, new_pad_id = base.build_pruned_vocab(tokenizer)
    print(
        f"      原始词表: {tokenizer.vocab_size:,} -> 裁剪后词表: {len(keep_ids):,} "
        f"(减少 {(1 - len(keep_ids) / tokenizer.vocab_size) * 100:.1f}%)"
    )
    with torch.no_grad():
        old_weight = text_model.embeddings.token_embedding.weight.data
        new_weight = old_weight[keep_ids].clone()
        new_emb = torch.nn.Embedding(len(keep_ids), old_weight.shape[1])
        new_emb.weight.data.copy_(new_weight)
        text_model.embeddings.token_embedding = new_emb

    class TextWrapper(torch.nn.Module):
        def __init__(self, tm):
            super().__init__()
            self.text_model = tm

        def forward(self, input_ids: torch.Tensor) -> torch.Tensor:
            out = self.text_model(input_ids=input_ids)
            pooled = out.pooler_output
            return pooled / pooled.norm(p=2, dim=-1, keepdim=True).clamp(min=1e-6)

    wrapper = TextWrapper(text_model).eval()

    if STAGE_DIR.exists():
        shutil.rmtree(STAGE_DIR)
    STAGE_DIR.mkdir(parents=True, exist_ok=True)

    raw_onnx = STAGE_DIR / "siglip2-text-zh-en-fp32.onnx"
    final_onnx = STAGE_DIR / "siglip2-text-zh-en.onnx"
    dummy = torch.zeros((1, base.MAX_SEQ_LEN), dtype=torch.int64)

    print("[3/5] 导出并执行 per-channel 对称 INT8 仅权重量化 (DequantizeLinear) ...")
    with torch.no_grad():
        torch.onnx.export(
            wrapper,
            (dummy,),
            str(raw_onnx),
            input_names=["input_ids"],
            output_names=["embedding"],
            opset_version=17,
            do_constant_folding=True,
        )

    q_count = quantize_weights_dq_int8(raw_onnx, final_onnx)
    print(f"      已量化 {q_count} 个权重张量，ONNX checker 校验通过")
    raw_onnx.unlink(missing_ok=True)

    vocab_payload = {
        "model": base.MODEL_ID,
        "revision": base.REVISION,
        "tokenizer_type": "gemma_bpe",
        "eos_id": new_eos_id,
        "pad_id": new_pad_id,
        "max_len": base.MAX_SEQ_LEN,
        "pieces": pieces,
    }
    vocab_path = STAGE_DIR / "vocab_zh_en.json"
    vocab_path.write_text(
        json.dumps(vocab_payload, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )
    print(f"      vocab_zh_en.json: {vocab_path.stat().st_size:,} bytes, SHA256: {base.sha256_file(vocab_path)}")
    if base.LICENSE_FILE.is_file():
        shutil.copy2(base.LICENSE_FILE, STAGE_DIR / "LICENSE")
    if base.NOTICE_FILE.is_file():
        shutil.copy2(base.NOTICE_FILE, STAGE_DIR / "NOTICE")

    print("[4/5] 校验 ONNX 文本塔与基准向量一致性 ...")
    sess = ort.InferenceSession(str(final_onnx), providers=["CPUExecutionProvider"])
    piece_to_id, byte_to_id = base.build_lookup_tables(pieces, new_eos_id, new_pad_id)

    def predict(text: str) -> np.ndarray:
        ids = base.bpe_encode(text, piece_to_id, byte_to_id, new_eos_id, new_pad_id, base.MAX_SEQ_LEN)
        inp = np.array([ids], dtype=np.int64)
        vec = sess.run(["embedding"], {"input_ids": inp})[0].reshape(-1)
        return vec / max(float(np.linalg.norm(vec)), 1e-6)

    ref_prompts = base.load_reference_prompts()
    siglip_labels = (
        json.loads(base.SIGLIP_JSON.read_text(encoding="utf-8"))
        if base.SIGLIP_JSON.is_file()
        else {}
    )
    if ref_prompts and siglip_labels:
        scores = []
        for key, raw in sorted(ref_prompts.items()):
            if key not in siglip_labels:
                continue
            pred = predict(siglip_labels[key][1])
            ref = np.array(raw, dtype=np.float32)
            ref = ref / max(float(np.linalg.norm(ref)), 1e-6)
            scores.append(float(np.dot(ref, pred)))
        min_cos = min(scores)
        avg_cos = sum(scores) / len(scores)
        print(f"      基准向量 ({len(scores)} 条): avg = {avg_cos:.4f}, min = {min_cos:.4f}")
        if min_cos < base.MIN_COSINE:
            print(f"错误: 最低余弦相似度 {min_cos:.4f} 低于阈值 {base.MIN_COSINE}")
            return 2

    print(f"[5/5] 打包 {ZIP_PATH} ...")
    if ZIP_PATH.exists():
        ZIP_PATH.unlink()
    with zipfile.ZipFile(ZIP_PATH, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        for file_path in sorted(STAGE_DIR.rglob("*")):
            if file_path.is_file():
                zf.write(file_path, arcname=file_path.relative_to(OUT_ROOT))

    print("\n================ 打包完成 ================")
    print(f"文件: {ZIP_PATH}")
    print(f"大小: {ZIP_PATH.stat().st_size:,} bytes")
    print(f"SHA256: {base.sha256_file(ZIP_PATH)}")
    print("请上传至 GitHub Release tag: siglip2-text-zh-en-onnx-v1")
    return 0


if __name__ == "__main__":
    sys.exit(main())
