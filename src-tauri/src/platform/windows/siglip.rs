//! Windows 端 SigLIP 2 图像塔与文本塔 ONNX 推理封装（DirectML 优先，CPU 自动兜底）。

use crate::engine::semantic::DIM;
use crate::platform::windows::ort_util;
use image::imageops::{resize, FilterType::Triangle};
use ort::{session::Session, value::Tensor};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

pub const VISION_ONNX_FILENAME: &str = "siglip2-vision.onnx";
pub const TEXT_ONNX_FILENAME: &str = "siglip2-text-zh-en.onnx";

static SHARED_MODEL_DIR: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(|| Mutex::new(None));

/// 在应用启动时注入 `state.model_dir`，供 `vision.rs` 等按需复用已安装的 SigLIP 2 图像塔。
pub fn set_shared_model_dir(dir: PathBuf) {
    if let Ok(mut guard) = SHARED_MODEL_DIR.lock() {
        *guard = Some(dir);
    }
}

pub fn shared_model_dir() -> Option<PathBuf> {
    SHARED_MODEL_DIR.lock().ok().and_then(|g| g.clone())
}

pub struct VisionOnnxEncoder {
    session: Mutex<Session>,
}

impl VisionOnnxEncoder {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let model_path = dir.join(VISION_ONNX_FILENAME);
        if !model_path.is_file() {
            return Err("未找到 Windows 分类包（siglip2-vision.onnx），请在偏好设置中下载或导入".into());
        }
        let session = ort_util::build_session(&model_path, true)?;
        Ok(Self {
            session: Mutex::new(session),
        })
    }

    pub fn encode(&self, bytes: &[u8]) -> Option<[f32; DIM]> {
        let img = image::load_from_memory(bytes).ok()?.to_rgb8();
        self.encode_rgb(&img)
    }

    /// 复用已解码的 RGB 图像编码为 768 维归一化向量，避免锁内解码与重复解码。
    pub fn encode_rgb(&self, img: &image::RgbImage) -> Option<[f32; DIM]> {
        let resized = resize(img, 256, 256, Triangle);

        // NCHW float32，SigLIP 2 标准归一化：(pixel / 255.0 - 0.5) / 0.5
        let mut data = vec![0.0f32; 3 * 256 * 256];
        let plane = 256 * 256;
        for (idx, px) in resized.pixels().enumerate() {
            data[idx] = (px[0] as f32 / 255.0 - 0.5) * 2.0;
            data[plane + idx] = (px[1] as f32 / 255.0 - 0.5) * 2.0;
            data[2 * plane + idx] = (px[2] as f32 / 255.0 - 0.5) * 2.0;
        }

        let input = Tensor::from_array(([1usize, 3, 256, 256], data)).ok()?;
        let mut session = self.session.lock().ok()?;
        let outputs = session.run(ort::inputs![input]).ok()?;

        // 兼容输出名 "embedding" 或第 0 个输出张量（统一为 &DynValue）
        let val = outputs
            .get("embedding")
            .or_else(|| (outputs.len() > 0).then(|| &outputs[0]))?;
        extract_normalized_vec(val)
    }
}

fn extract_normalized_vec(val: &ort::value::DynValue) -> Option<[f32; DIM]> {
    let (_, slice) = val.try_extract_tensor::<f32>().ok()?;
    if slice.len() < DIM {
        return None;
    }

    let mut out = [0.0f32; DIM];
    out.copy_from_slice(&slice[..DIM]);
    let norm = out.iter().map(|v| v * v).sum::<f32>().sqrt();
    if !norm.is_finite() || norm < 0.001 {
        return None;
    }
    out.iter_mut().for_each(|v| *v /= norm);
    Some(out)
}

fn run_text_i64(session: &mut Session, token_ids: &[i32]) -> Option<[f32; DIM]> {
    let len = token_ids.len();
    let ids_i64: Vec<i64> = token_ids.iter().map(|&v| v as i64).collect();
    let input = Tensor::from_array(([1usize, len], ids_i64)).ok()?;
    let outputs = session.run(ort::inputs![input]).ok()?;
    let val = outputs
        .get("embedding")
        .or_else(|| (outputs.len() > 0).then(|| &outputs[0]))?;
    extract_normalized_vec(val)
}

fn run_text_i32(session: &mut Session, token_ids: &[i32]) -> Option<[f32; DIM]> {
    let len = token_ids.len();
    let ids_i32 = token_ids.to_vec();
    let input = Tensor::from_array(([1usize, len], ids_i32)).ok()?;
    let outputs = session.run(ort::inputs![input]).ok()?;
    let val = outputs
        .get("embedding")
        .or_else(|| (outputs.len() > 0).then(|| &outputs[0]))?;
    extract_normalized_vec(val)
}

pub struct TextOnnxEncoder {
    session: Mutex<Session>,
}

impl TextOnnxEncoder {
    pub fn open(model_path: &Path) -> Result<Self, String> {
        if !model_path.is_file() {
            return Err("未找到自然语言搜图模型（siglip2-text-zh-en.onnx），请先下载或导入".into());
        }
        // 文本塔仅在用户输入搜索词时单次触发，直接走 CPU 避免抢占 GPU 显存
        let session = ort_util::build_session(model_path, false)?;
        Ok(Self {
            session: Mutex::new(session),
        })
    }

    pub fn encode(&self, token_ids: &[i32]) -> Option<[f32; DIM]> {
        if token_ids.is_empty() {
            return None;
        }
        let mut session = self.session.lock().ok()?;
        if let Some(vec) = run_text_i64(&mut session, token_ids) {
            return Some(vec);
        }
        run_text_i32(&mut session, token_ids)
    }
}
