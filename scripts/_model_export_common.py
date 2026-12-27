"""Shared helpers for KuroBox offline model export scripts."""

from __future__ import annotations

import hashlib
import zipfile
from pathlib import Path


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def quantize_weights_dq_int8(model_in: Path, model_out: Path, min_elems: int = 512) -> int:
    """Standard ONNX opset 17 per-channel symmetric INT8 weight-only quantization (DequantizeLinear)."""
    import numpy as np
    import onnx
    from onnx import TensorProto, helper, numpy_helper

    model = onnx.load(str(model_in))
    graph = model.graph
    new_inits, dq_nodes = [], []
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

                q_name, s_name, zp_name, dq_out = (
                    f"{init.name}_int8", f"{init.name}_scale", f"{init.name}_zp", f"{init.name}_dq"
                )
                new_inits.extend([
                    numpy_helper.from_array(q, name=q_name),
                    numpy_helper.from_array(scale, name=s_name),
                    numpy_helper.from_array(np.zeros_like(scale, dtype=np.int8), name=zp_name),
                ])
                dq_nodes.append(
                    helper.make_node("DequantizeLinear", inputs=[q_name, s_name, zp_name], outputs=[dq_out], name=f"{init.name}_DequantizeLinear", axis=axis)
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


def zip_dir_with_report(stage_dir: Path, zip_path: Path, include_root: bool = True) -> None:
    base = stage_dir.parent if include_root else stage_dir
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for p in sorted(stage_dir.rglob("*")):
            if p.is_file():
                zf.write(p, p.relative_to(base))
    print(f"ZIP {zip_path.name}: {zip_path.stat().st_size} bytes sha256={sha256_file(zip_path)}")
