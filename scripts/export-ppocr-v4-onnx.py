#!/usr/bin/env python3
"""
打包黑猫相册（KuroBox）Windows 端 PP-OCRv4 ONNX 本地文字识别模型包：
1. 从官方 `rapidocr-onnxruntime` Python 包中提取 PP-OCRv4 中英文检测模型、识别模型与字典文件：
   - `ch_PP-OCRv4_det_infer.onnx`
   - `ch_PP-OCRv4_rec_infer.onnx`
   - `ppocr_keys_v1.txt`（若已内嵌在 rec 模型或包资源中则自动导出）
2. 打包为 `.kurobox/PP-OCRv4-onnx-offline.zip`，打印精确字节数与 SHA-256，供上传至 GitHub Release `ppocr-v4-onnx-v1`

用法：
  pip install rapidocr-onnxruntime onnx
  PYTHONDONTWRITEBYTECODE=1 python3 scripts/export-ppocr-v4-onnx.py
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path

from _model_export_common import zip_dir_with_report

REPO_ROOT = Path(__file__).resolve().parent.parent
OUT_ROOT = REPO_ROOT / ".kurobox"
STAGE_DIR = OUT_ROOT / "PP-OCRv4-onnx"
ZIP_PATH = OUT_ROOT / "PP-OCRv4-onnx-offline.zip"

DET_NAME = "ch_PP-OCRv4_det_infer.onnx"
REC_NAME = "ch_PP-OCRv4_rec_infer.onnx"
DICT_NAME = "ppocr_keys_v1.txt"


def extract_dict_from_onnx(rec_onnx: Path, dest_dict: Path) -> bool:
    try:
        import onnx

        model = onnx.load(str(rec_onnx))
        for prop in model.metadata_props:
            if prop.key == "character" and prop.value.strip():
                dest_dict.write_text(prop.value.strip() + "\n", encoding="utf-8")
                return True
    except Exception as exc:
        print(f"提示：未能从 ONNX metadata 提取字典 ({exc})")
    return False


def main() -> int:
    try:
        import rapidocr_onnxruntime
    except ImportError:
        print("请先安装官方包：pip install rapidocr-onnxruntime onnx")
        return 1

    pkg_root = Path(rapidocr_onnxruntime.__file__).resolve().parent
    det_candidates = list(pkg_root.rglob(DET_NAME))
    rec_candidates = list(pkg_root.rglob(REC_NAME))
    dict_candidates = list(pkg_root.rglob(DICT_NAME))

    if not det_candidates or not rec_candidates:
        print(f"在 {pkg_root} 未找到 {DET_NAME} 或 {REC_NAME}，请确认 rapidocr-onnxruntime 版本 >= 1.3")
        return 1

    if STAGE_DIR.exists():
        shutil.rmtree(STAGE_DIR)
    STAGE_DIR.mkdir(parents=True, exist_ok=True)

    det_dst = STAGE_DIR / DET_NAME
    rec_dst = STAGE_DIR / REC_NAME
    dict_dst = STAGE_DIR / DICT_NAME

    shutil.copy2(det_candidates[0], det_dst)
    shutil.copy2(rec_candidates[0], rec_dst)

    if dict_candidates:
        shutil.copy2(dict_candidates[0], dict_dst)
    elif not extract_dict_from_onnx(rec_dst, dict_dst):
        print(f"错误：未找到 {DICT_NAME} 且无法从 {REC_NAME} 元数据中提取字典")
        return 1

    OUT_ROOT.mkdir(parents=True, exist_ok=True)
    if ZIP_PATH.exists():
        ZIP_PATH.unlink()
    zip_dir_with_report(STAGE_DIR, ZIP_PATH, include_root=False)
    print("请上传至 GitHub Release tag: ppocr-v4-onnx-v1")
    return 0


if __name__ == "__main__":
    sys.exit(main())
