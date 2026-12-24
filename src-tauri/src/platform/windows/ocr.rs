//! Windows 端 PP-OCRv4 / RapidOCR ONNX 本地离线中英文文字识别引擎。
//! 对齐 v1.0.3 `VisionBridge.swift` 契约：按阅读顺序 `\n` 拼接，上限 4000 字符，5 分钟闲置自动释放。

use crate::platform::windows::ort_util;
use image::imageops::{crop_imm, resize, FilterType::Triangle};
use image::{DynamicImage, RgbImage};
use ort::{session::Session, value::Tensor};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const OCR_DET_FILE: &str = "ch_PP-OCRv4_det_infer.onnx";
pub const OCR_REC_FILE: &str = "ch_PP-OCRv4_rec_infer.onnx";
pub const OCR_DICT_FILE: &str = "ppocr_keys_v1.txt";
const IDLE_UNLOAD_SECS: u64 = 300;
const MAX_OCR_CHARS: usize = 4000;

static OCR_MODEL_DIR: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(|| Mutex::new(None));

pub fn set_ocr_model_dir(dir: PathBuf) {
    if let Ok(mut guard) = OCR_MODEL_DIR.lock() {
        *guard = Some(dir);
    }
}

pub fn ocr_model_dir() -> Option<PathBuf> {
    OCR_MODEL_DIR.lock().ok().and_then(|g| g.clone())
}

pub fn is_installed(dir: &Path) -> bool {
    dir.join(OCR_DET_FILE).is_file()
        && dir.join(OCR_REC_FILE).is_file()
        && dir.join(OCR_DICT_FILE).is_file()
}

struct OcrRuntime {
    dir: PathBuf,
    det: Session,
    rec: Session,
    dict: Vec<String>,
    last_used: Instant,
}

static RUNTIME: LazyLock<Mutex<Option<OcrRuntime>>> = LazyLock::new(|| Mutex::new(None));

pub fn unload_cached() {
    if let Ok(mut guard) = RUNTIME.lock() {
        *guard = None;
    }
}

fn load_dict(path: &Path) -> Result<Vec<String>, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("读取 OCR 字典失败: {e}"))?;
    let mut dict = Vec::with_capacity(7000);
    dict.push(String::new()); // index 0 = CTC blank
    for (idx, line) in raw.lines().enumerate() {
        let cleaned = if idx == 0 {
            line.trim_start_matches('\u{FEFF}')
        } else {
            line
        };
        dict.push(cleaned.to_string());
    }
    dict.push(" ".to_string()); // 空格补位
    Ok(dict)
}

#[derive(Clone, Copy)]
struct TextBox {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

fn detect_boxes(det: &mut Session, img: &RgbImage) -> Result<Vec<TextBox>, String> {
    let (orig_w, orig_h) = img.dimensions();
    if orig_w < 8 || orig_h < 8 {
        return Ok(Vec::new());
    }

    let max_side = 960.0f32;
    let scale = (max_side / orig_w.max(orig_h) as f32).min(1.0);
    let rw = (((orig_w as f32 * scale) / 32.0).round() as u32).max(1) * 32;
    let rh = (((orig_h as f32 * scale) / 32.0).round() as u32).max(1) * 32;
    let resized = resize(img, rw, rh, Triangle);

    // PaddleOCR / RapidOCR DBNet 标准 BGR 均值方差归一化
    let mean = [0.485f32, 0.456, 0.406];
    let std = [0.229f32, 0.224, 0.225];
    let plane = (rw * rh) as usize;
    let mut data = vec![0.0f32; 3 * plane];
    for (i, px) in resized.pixels().enumerate() {
        data[i] = (px[2] as f32 / 255.0 - mean[0]) / std[0];
        data[plane + i] = (px[1] as f32 / 255.0 - mean[1]) / std[1];
        data[2 * plane + i] = (px[0] as f32 / 255.0 - mean[2]) / std[2];
    }

    let input = Tensor::from_array(([1usize, 3, rh as usize, rw as usize], data))
        .map_err(|e| e.to_string())?;
    let outputs = det.run(ort::inputs![input]).map_err(|e| e.to_string())?;
    let (_, val) = outputs.iter().next().ok_or("DBNet 无输出")?;
    let (shape, prob) = val.try_extract_tensor::<f32>().map_err(|e| e.to_string())?;

    let (map_h, map_w) = if shape.len() == 4 && shape[2] > 0 && shape[3] > 0 {
        (shape[2] as usize, shape[3] as usize)
    } else if shape.len() == 3 && shape[1] > 0 && shape[2] > 0 {
        (shape[1] as usize, shape[2] as usize)
    } else {
        return Ok(Vec::new());
    };
    let expected = match map_h.checked_mul(map_w) {
        Some(n) if n > 0 && prob.len() >= n => n,
        _ => return Ok(Vec::new()),
    };
    let _ = expected;

    // 二值化 + BFS 连通域外接框提取（纯 Rust 零 OpenCV 依赖）
    let thresh = 0.3f32;
    let mut visited = vec![false; map_h * map_w];
    let mut boxes = Vec::new();
    let mut queue = VecDeque::new();

    for y in 0..map_h {
        for x in 0..map_w {
            let idx = y * map_w + x;
            if visited[idx] || prob[idx] < thresh {
                continue;
            }
            visited[idx] = true;
            queue.clear();
            queue.push_back((x, y));

            let (mut min_x, mut max_x, mut min_y, mut max_y) = (x, x, y, y);
            let mut sum_score = 0.0f32;
            let mut count = 0usize;

            while let Some((cx, cy)) = queue.pop_front() {
                let cidx = cy * map_w + cx;
                sum_score += prob[cidx];
                count += 1;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);

                for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let ny = cy as isize + dy;
                    if nx >= 0 && nx < map_w as isize && ny >= 0 && ny < map_h as isize {
                        let nidx = ny as usize * map_w + nx as usize;
                        if !visited[nidx] && prob[nidx] >= thresh {
                            visited[nidx] = true;
                            queue.push_back((nx as usize, ny as usize));
                        }
                    }
                }
            }

            if count < 12 || (sum_score / count as f32) < 0.5 {
                continue;
            }
            let bw = (max_x - min_x + 1) as f32;
            let bh = (max_y - min_y + 1) as f32;
            if bw < 3.0 || bh < 3.0 {
                continue;
            }

            // 近似 DBNet unclip 扩展，给字符边缘留足上下文（纵向 r=0.4 需更大扩展避免裁切上下笔画）
            let pad_x = (bh * 0.40).max(2.0);
            let pad_y = (bh * 0.48).max(3.0);
            let sx = orig_w as f32 / map_w as f32;
            let sy = orig_h as f32 / map_h as f32;

            let x0 = ((min_x as f32 - pad_x).max(0.0) * sx).floor() as u32;
            let y0 = ((min_y as f32 - pad_y).max(0.0) * sy).floor() as u32;
            let x1 = (((max_x + 1) as f32 + pad_x) * sx).ceil().min(orig_w as f32) as u32;
            let y1 = (((max_y + 1) as f32 + pad_y) * sy).ceil().min(orig_h as f32) as u32;

            if x1 > x0 + 4 && y1 > y0 + 4 {
                boxes.push(TextBox { x0, y0, x1, y1 });
            }
        }
    }

    // 严格全序排序：先按 (y0, x0) 排序，再按行容差 12px 分组并对同行按 x0 排序（防止 driftsort panic）
    boxes.sort_by_key(|b| (b.y0, b.x0));
    let mut ordered: Vec<TextBox> = Vec::with_capacity(boxes.len());
    let mut row: Vec<TextBox> = Vec::new();
    let mut row_y: Option<u32> = None;
    for b in boxes {
        match row_y {
            Some(ry) if b.y0.saturating_sub(ry) <= 12 => row.push(b),
            _ => {
                if !row.is_empty() {
                    row.sort_by_key(|r| r.x0);
                    ordered.append(&mut row);
                }
                row_y = Some(b.y0);
                row.push(b);
            }
        }
    }
    if !row.is_empty() {
        row.sort_by_key(|r| r.x0);
        ordered.append(&mut row);
    }
    ordered.truncate(120);
    Ok(ordered)
}

fn recognize_line(rec: &mut Session, dict: &[String], crop: &RgbImage) -> Option<String> {
    let (cw, ch) = crop.dimensions();
    if cw < 4 || ch < 4 {
        return None;
    }
    let target_h: u32 = 48;
    let target_w = (((cw as f32 / ch as f32) * target_h as f32).round() as u32).clamp(16, 2048);
    let resized = resize(crop, target_w, target_h, Triangle);

    // PaddleOCR / RapidOCR Rec 标准 BGR 归一化
    let plane = (target_w * target_h) as usize;
    let mut data = vec![0.0f32; 3 * plane];
    for (i, px) in resized.pixels().enumerate() {
        data[i] = (px[2] as f32 / 255.0 - 0.5) / 0.5;
        data[plane + i] = (px[1] as f32 / 255.0 - 0.5) / 0.5;
        data[2 * plane + i] = (px[0] as f32 / 255.0 - 0.5) / 0.5;
    }

    let input = Tensor::from_array(([1usize, 3, target_h as usize, target_w as usize], data)).ok()?;
    let outputs = rec.run(ort::inputs![input]).ok()?;
    let (_, val) = outputs.iter().next()?;
    let (shape, probs) = val.try_extract_tensor::<f32>().ok()?;
    if shape.len() != 3 || shape[1] <= 0 || shape[2] <= 0 {
        return None;
    }

    let steps = shape[1] as usize;
    let classes = shape[2] as usize;
    let needed = steps.checked_mul(classes)?;
    if probs.len() < needed {
        return None;
    }
    let mut text = String::new();
    let mut prev_idx = 0usize;
    let mut conf_sum = 0.0f32;
    let mut conf_cnt = 0usize;

    for t in 0..steps {
        let row = &probs[t * classes..(t + 1) * classes];
        let mut best_idx = 0usize;
        let mut best_val = f32::NEG_INFINITY;
        for (c, &v) in row.iter().enumerate() {
            if v > best_val {
                best_val = v;
                best_idx = c;
            }
        }
        if best_idx != 0 && best_idx != prev_idx {
            if let Some(ch) = dict.get(best_idx) {
                text.push_str(ch);
                conf_sum += best_val;
                conf_cnt += 1;
            }
        }
        prev_idx = best_idx;
    }

    let trimmed = text.trim();
    if trimmed.is_empty() || (conf_cnt > 0 && conf_sum / (conf_cnt as f32) < 0.45) {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn spawn_idle_reaper() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static REAPER_STARTED: AtomicBool = AtomicBool::new(false);
    if REAPER_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("kuro-ocr-reaper".into())
        .spawn(|| loop {
            std::thread::sleep(Duration::from_secs(60));
            let should_stop = if let Ok(mut guard) = RUNTIME.lock() {
                if guard
                    .as_ref()
                    .is_some_and(|rt| rt.last_used.elapsed() > Duration::from_secs(IDLE_UNLOAD_SECS))
                {
                    *guard = None;
                    true
                } else {
                    guard.is_none()
                }
            } else {
                true
            };
            if should_stop {
                REAPER_STARTED.store(false, Ordering::Release);
                break;
            }
        });
}

/// 复用已解码 RGB 图像执行 PP-OCRv4 文字识别（避免重复解码）。
pub fn recognize_rgb_only(rgb: &RgbImage) -> Result<Option<String>, String> {
    let Some(dir) = ocr_model_dir() else {
        return Err("OCR 模型目录尚未初始化".into());
    };
    if !is_installed(&dir) {
        return Err("尚未安装 Windows OCR 模型包（PP-OCRv4 ONNX），请在偏好设置中下载或导入".into());
    }

    let mut guard = RUNTIME
        .lock()
        .map_err(|_| "OCR runtime mutex poisoned".to_string())?;

    let need_reload = guard
        .as_ref()
        .map(|rt| {
            rt.dir != dir || rt.last_used.elapsed() > Duration::from_secs(IDLE_UNLOAD_SECS)
        })
        .unwrap_or(true);

    if need_reload {
        *guard = None;
        let det = ort_util::build_session(&dir.join(OCR_DET_FILE), false)?;
        let rec = ort_util::build_session(&dir.join(OCR_REC_FILE), false)?;
        let dict = load_dict(&dir.join(OCR_DICT_FILE))?;
        *guard = Some(OcrRuntime {
            dir,
            det,
            rec,
            dict,
            last_used: Instant::now(),
        });
        spawn_idle_reaper();
    }

    let rt = guard.as_mut().unwrap();
    rt.last_used = Instant::now();

    let boxes = detect_boxes(&mut rt.det, rgb)?;
    if boxes.is_empty() {
        return Ok(None);
    }

    let mut lines = Vec::new();
    let mut total_chars = 0usize;
    for b in boxes {
        let sub = crop_imm(rgb, b.x0, b.y0, b.x1 - b.x0, b.y1 - b.y0).to_image();
        if let Some(line) = recognize_line(&mut rt.rec, &rt.dict, &sub) {
            total_chars += line.chars().count();
            lines.push(line);
            if total_chars >= MAX_OCR_CHARS {
                break;
            }
        }
    }

    if lines.is_empty() {
        return Ok(None);
    }
    let joined = lines.join("\n");
    let full: String = joined.chars().take(MAX_OCR_CHARS).collect();
    let trimmed = full.trim();
    if trimmed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(trimmed.to_string()))
    }
}

/// 执行单图 PP-OCRv4 文字识别（中英双语），按换行拼接并截断至 4000 字符。
pub fn recognize_text_only(image_bytes: &[u8]) -> Result<Option<String>, String> {
    let img: DynamicImage =
        image::load_from_memory(image_bytes).map_err(|e| format!("解码待识别图片失败: {e}"))?;
    recognize_rgb_only(&img.to_rgb8())
}
