#!/usr/bin/env python3
"""
导出黑猫相册（KuroBox）Windows 端 SigLIP 2 图像塔 ONNX 模型包：
1. 锁定 `google/siglip2-base-patch16-256` 官方 commit（与 macOS CoreML 图像塔完全对齐，共享 768 维向量空间）
2. 导出 `siglip2-vision.onnx`（输入 `[1, 3, 256, 256]` float32，输出 `embedding [1, 768]` L2 归一化向量）
3. 可选 `--quantize int8` 动态量化，缩小安装包体积
4. 打包为 `.kurobox/SigLIP2-onnx-offline.zip`（含 `siglip2-vision.onnx`、`LICENSE`、`NOTICE`），并打印字节数与 SHA-256

用法：
  pip install "torch<2.7" "transformers>=4.49,<5" onnx onnxruntime "numpy<2"
  HF_HUB_DISABLE_XET=1 PYTHONDONTWRITEBYTECODE=1 python3 scripts/export-siglip-vision-onnx.py
"""

from __future__ import annotations

import argparse
import hashlib
import shutil
import zipfile
from pathlib import Path

MODEL_ID = "google/siglip2-base-patch16-256"
REVISION = "3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab"

REPO_ROOT = Path(__file__).resolve().parent.parent
OUT_ROOT = REPO_ROOT / ".kurobox"
STAGE_DIR = OUT_ROOT / "SigLIP2-onnx"
ZIP_PATH = OUT_ROOT / "SigLIP2-onnx-offline.zip"
LICENSE_FILE = REPO_ROOT / "src-tauri" / "resources" / "SigLIP-LICENSE"
NOTICE_FILE = REPO_ROOT / "src-tauri" / "resources" / "SigLIP-NOTICE"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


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


def main() -> None:
    parser = argparse.ArgumentParser(description="导出 Windows SigLIP 2 图像塔 ONNX 模型包")
    parser.add_argument(
        "--quantize",
        choices=["none", "int8"],
        default="int8",
        help="权重精度策略（默认 int8 动态量化，约 90MB）",
    )
    args = parser.parse_args()

    import numpy as np
    import onnxruntime as ort
    import torch
    from transformers import AutoModel

    print(f">>> 加载官方权重 {MODEL_ID} @ {REVISION} ...")
    model = AutoModel.from_pretrained(
        MODEL_ID,
        revision=REVISION,
        dtype=torch.float32,
        attn_implementation="eager",
    )
    model.eval()

    class VisionWrapper(torch.nn.Module):
        def __init__(self, base_model):
            super().__init__()
            self.vision_model = base_model.vision_model

        def forward(self, pixel_values: torch.Tensor) -> torch.Tensor:
            out = self.vision_model(pixel_values=pixel_values)
            pooled = out.pooler_output
            return pooled / pooled.norm(p=2, dim=-1, keepdim=True).clamp(min=1e-6)

    wrapper = VisionWrapper(model).eval()
    dummy = torch.zeros((1, 3, 256, 256), dtype=torch.float32)

    if STAGE_DIR.exists():
        shutil.rmtree(STAGE_DIR)
    STAGE_DIR.mkdir(parents=True, exist_ok=True)

    raw_onnx = STAGE_DIR / "siglip2-vision-fp32.onnx"
    final_onnx = STAGE_DIR / "siglip2-vision.onnx"

    print(">>> 导出 ONNX 计算图 ...")
    with torch.no_grad():
        torch.onnx.export(
            wrapper,
            (dummy,),
            str(raw_onnx),
            input_names=["pixel_values"],
            output_names=["embedding"],
            opset_version=17,
            do_constant_folding=True,
        )

    if args.quantize == "int8":
        print(">>> 执行 per-channel 对称 INT8 仅权重量化 (DequantizeLinear) ...")
        q_count = quantize_weights_dq_int8(raw_onnx, final_onnx)
        print(f">>> 已量化 {q_count} 个权重张量，ONNX checker 校验通过")
        raw_onnx.unlink(missing_ok=True)
    else:
        raw_onnx.rename(final_onnx)

    # 校验 ONNX 输出与 PyTorch 一致性
    with torch.no_grad():
        test_in = torch.randn((1, 3, 256, 256), dtype=torch.float32)
        ref = wrapper(test_in).numpy()[0]

    sess = ort.InferenceSession(str(final_onnx), providers=["CPUExecutionProvider"])
    got = sess.run(["embedding"], {"pixel_values": test_in.numpy()})[0][0]
    cos = float(np.dot(ref, got) / (np.linalg.norm(ref) * np.linalg.norm(got)))
    print(f">>> 自检通过：PyTorch vs ONNX 余弦相似度 = {cos:.5f}")
    if cos < 0.98:
        raise RuntimeError(f"ONNX 量化精度低于阈值: {cos:.5f}")

    if LICENSE_FILE.is_file():
        shutil.copy2(LICENSE_FILE, STAGE_DIR / "LICENSE")
    if NOTICE_FILE.is_file():
        shutil.copy2(NOTICE_FILE, STAGE_DIR / "NOTICE")

    if ZIP_PATH.exists():
        ZIP_PATH.unlink()
    with zipfile.ZipFile(ZIP_PATH, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for file in sorted(STAGE_DIR.rglob("*")):
            if file.is_file():
                zf.write(file, arcname=f"SigLIP2-onnx/{file.relative_to(STAGE_DIR).as_posix()}")

    print("\n================ 打包完成 ================")
    print(f"文件: {ZIP_PATH}")
    print(f"大小: {ZIP_PATH.stat().st_size:,} bytes")
    print(f"SHA256: {sha256_file(ZIP_PATH)}")
    print("请上传至 GitHub Release tag: siglip2-onnx-v1")


if __name__ == "__main__":
    main()
