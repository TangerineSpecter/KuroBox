use crate::engine::search::{
    hybrid_search, AssetOcrTextDto, OcrIndexStatusDto, SearchRequest, SearchResponseDto,
};
use crate::engine::semantic;
use crate::ffi::swift_bridge;
use crate::pipeline::{EVENT_SCAN_COMPLETED, EVENT_SCAN_PROGRESS};
use crate::protocol::thumb::generate_and_cache_local_thumbnail;
use crate::state::{AppState, ScanProgress};
use rayon::prelude::*;
use std::path::Path;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn hybrid_search_assets(
    state: State<'_, AppState>,
    request: SearchRequest,
) -> Result<SearchResponseDto, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || hybrid_search(&state, &request))
        .await
        .map_err(|e| format!("search task failed: {e}"))?
}

#[tauri::command]
pub fn get_ocr_index_status(state: State<'_, AppState>) -> Result<OcrIndexStatusDto, String> {
    let (total_images, indexed_count, with_text_count, pending_local_count) =
        state.db.get_ocr_index_counts()?;
    Ok(OcrIndexStatusDto {
        total_images,
        indexed_count,
        with_text_count,
        pending_local_count,
    })
}

/// 后台批量补建全库 OCR 文字索引（优先截图，跳过纯云端原图，不触发 iCloud 下载，可随时取消）。
#[tauri::command]
pub async fn start_ocr_backfill(
    state: State<'_, AppState>,
    app: AppHandle,
    screenshots_only: Option<bool>,
) -> Result<OcrIndexStatusDto, String> {
    let _task = state.begin_task()?;
    let state = state.inner().clone();
    let only_shots = screenshots_only.unwrap_or(false);

    {
        let mut p = state.scan_progress.lock().map_err(|e| e.to_string())?;
        if p.is_running {
            return Err("当前已有后台分析任务运行中，请稍后再试".into());
        }
        state.scan_cancel.store(false, Ordering::SeqCst);
        *p = ScanProgress {
            is_running: true,
            stage: 3,
            source_name: "OCR 文字索引".into(),
            stage_label: "正在准备图片文字识别…".into(),
            ..Default::default()
        };
    }

    let worker = state.clone();
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<usize, String> {
        let queue = worker.db.load_images_for_ocr_backfill(only_shots)?;
        let total_target = queue.len();
        if total_target == 0 {
            return Ok(0);
        }

        let ocr_threads = if cfg!(target_os = "windows") { 2 } else { 4 };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(ocr_threads)
            .build()
            .map_err(|e| format!("无法创建 OCR 识别线程池: {e}"))?;

        let mut total_done = 0usize;
        let mut skipped_errors = 0usize;

        for chunk in queue.chunks(16) {
            if worker.scan_cancel.load(Ordering::Relaxed) {
                break;
            }
            let snapshot = worker.update_progress(|p| {
                p.stage = 3;
                p.stage_label = "正在建立图内文字索引".into();
                p.processed = total_done.min(total_target);
                p.total = total_target;
            });
            let _ = handle.emit(EVENT_SCAN_PROGRESS, snapshot);

            let results: Vec<(i64, Option<Result<Option<String>, String>>)> = pool.install(|| {
                chunk
                    .par_iter()
                    .map(|(asset_id, source_type, external_id)| {
                        if worker.scan_cancel.load(Ordering::Relaxed) {
                            return (*asset_id, None);
                        }
                        // 优先读取本地高质量缩略图（本地文件直接解码 1280px，PhotoKit 仅读本地缓存不走网络）
                        let img_bytes = if source_type == "local" {
                            crate::platform::decode_local_thumbnail(external_id, 1280)
                                .ok()
                                .or_else(|| {
                                    generate_and_cache_local_thumbnail(
                                        source_type,
                                        external_id,
                                        "image",
                                        &worker.thumb_cache_path(*asset_id),
                                    )
                                })
                        } else {
                            swift_bridge::fetch_photokit_thumbnail(external_id, 1280, false)
                                .ok()
                                .or_else(|| {
                                    generate_and_cache_local_thumbnail(
                                        source_type,
                                        external_id,
                                        "image",
                                        &worker.thumb_cache_path(*asset_id),
                                    )
                                })
                        };

                        let Some(bytes) = img_bytes else {
                            return (*asset_id, Some(Err("无法读取本地图片预览".into())));
                        };
                        (*asset_id, Some(crate::platform::recognize_text_only(&bytes)))
                    })
                    .collect()
            });

            let mut batch_to_save: Vec<(i64, Option<String>)> = Vec::with_capacity(results.len());
            for (asset_id, outcome) in results {
                let Some(ocr_res) = outcome else {
                    continue;
                };
                total_done += 1;
                match ocr_res {
                    Ok(text) => batch_to_save.push((asset_id, text)),
                    Err(err) => {
                        tracing::debug!("跳过 OCR 识别失败资产 (asset_id={asset_id}): {err}");
                        skipped_errors += 1;
                    }
                }
            }
            if !batch_to_save.is_empty() {
                if let Err(err) = worker.db.upsert_asset_ocr_text_batch(&batch_to_save) {
                    tracing::warn!("批量写入 OCR 文本失败 ({} 项): {err}", batch_to_save.len());
                    skipped_errors += batch_to_save.len();
                }
            }
        }

        let final_snapshot = worker.update_progress(|p| {
            p.stage = 3;
            p.processed = total_done.min(total_target);
            p.total = total_target;
        });
        let _ = handle.emit(EVENT_SCAN_PROGRESS, final_snapshot);
        Ok(skipped_errors)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));

    let cancelled = state.scan_cancel.load(Ordering::Relaxed);
    let skipped = result.as_ref().copied().unwrap_or(0);
    let snapshot = state.update_progress(|p| {
        p.is_running = false;
        p.last_error = result.clone().err();
        p.stage_label = if cancelled {
            "已暂停图内文字索引".into()
        } else if result.is_ok() {
            if skipped > 0 {
                format!("图内文字索引已完成（跳过 {skipped} 项异常）")
            } else {
                "图内文字索引已完成".into()
            }
        } else {
            "图内文字索引中断".into()
        };
    });
    let _ = app.emit(EVENT_SCAN_PROGRESS, &snapshot);
    let _ = app.emit(EVENT_SCAN_COMPLETED, &snapshot);
    result?;

    let (total_images, indexed_count, with_text_count, pending_local_count) =
        state.db.get_ocr_index_counts()?;
    Ok(OcrIndexStatusDto {
        total_images,
        indexed_count,
        with_text_count,
        pending_local_count,
    })
}

/// 灯箱按需提取/查看单张照片的完整 OCR 文字（已缓存则瞬时返回，未识别则即时识别并落盘）。
#[tauri::command]
pub async fn get_asset_ocr_text(
    state: State<'_, AppState>,
    asset_id: i64,
    force_refresh: Option<bool>,
) -> Result<AssetOcrTextDto, String> {
    let state = state.inner().clone();
    let force = force_refresh.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        if !force {
            let (cached_text, status) = state.db.get_asset_ocr_cached(asset_id)?;
            if status > 0 {
                return Ok(AssetOcrTextDto {
                    asset_id,
                    text: cached_text,
                    status,
                    freshly_recognized: false,
                });
            }
        }

        let Some((source_type, external_id, media_type, _is_cloud, _max_dim)) =
            state.db.get_asset_source_info(asset_id)?
        else {
            return Err("未找到对应的媒体记录".into());
        };
        if media_type != "image" {
            return Ok(AssetOcrTextDto {
                asset_id,
                text: None,
                status: 2,
                freshly_recognized: false,
            });
        }

        let bytes = if source_type == "local" {
            crate::platform::decode_local_thumbnail(&external_id, 1600)
                .ok()
                .or_else(|| {
                    generate_and_cache_local_thumbnail(
                        &source_type,
                        &external_id,
                        "image",
                        &state.thumb_cache_path(asset_id),
                    )
                })
        } else {
            swift_bridge::fetch_photokit_thumbnail(&external_id, 1600, false)
                .ok()
                .or_else(|| {
                    generate_and_cache_local_thumbnail(
                        &source_type,
                        &external_id,
                        "image",
                        &state.thumb_cache_path(asset_id),
                    )
                })
        };

        let Some(img_bytes) = bytes else {
            return Err("无法读取该图片本地预览，请确认文件存在或已下载到本地".into());
        };

        let recognized = crate::platform::recognize_text_only(&img_bytes)?;
        state.db.upsert_asset_ocr_text(asset_id, recognized.as_deref())?;
        let status = if recognized.is_some() { 1 } else { 2 };
        Ok(AssetOcrTextDto {
            asset_id,
            text: recognized,
            status,
            freshly_recognized: true,
        })
    })
    .await
    .map_err(|e| format!("ocr task failed: {e}"))?
}

#[tauri::command]
pub fn semantic_text_status(
    state: State<'_, AppState>,
) -> Result<semantic::text::TextModelStatus, String> {
    semantic::text::status(&state)
}

#[tauri::command]
pub async fn manage_semantic_text(
    state: State<'_, AppState>,
    app: AppHandle,
    action: String,
    directory: Option<String>,
) -> Result<semantic::text::TextModelStatus, String> {
    let _task = state.begin_task()?;
    let state = state.inner().clone();
    {
        let mut p = state.scan_progress.lock().map_err(|e| e.to_string())?;
        if p.is_running {
            return Err("请等待当前任务完成".into());
        }
        state.scan_cancel.store(false, Ordering::SeqCst);
        *p = ScanProgress {
            is_running: true,
            stage: 3,
            source_name: "SigLIP 2 文本搜图".into(),
            stage_label: "正在处理自然语言搜图包…".into(),
            ..Default::default()
        };
    }

    let worker = state.clone();
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || match action.as_str() {
        "download" => semantic::text::download_and_install(&worker, Some(&handle)),
        "import" => {
            let dir = directory.ok_or("请选择解压后的自然语言搜图包文件夹")?;
            semantic::text::import(&worker, Path::new(&dir))
        }
        "remove" => semantic::text::remove(&worker),
        _ => Err("不支持的文本搜图包操作".into()),
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));

    let cancelled = state.scan_cancel.load(Ordering::Relaxed);
    let snapshot = state.update_progress(|p| {
        p.is_running = false;
        p.last_error = result.clone().err();
        p.stage_label = if cancelled {
            "已取消搜图包操作"
        } else if result.is_ok() {
            "自然语言搜图包已更新"
        } else {
            "自然语言搜图包操作失败"
        }
        .into();
    });
    let _ = app.emit(EVENT_SCAN_PROGRESS, &snapshot);
    let _ = app.emit(EVENT_SCAN_COMPLETED, &snapshot);
    result?;

    semantic::text::status(&state)
}

const OCR_ARCHIVE_SIZE: u64 = 14_390_836;
const OCR_ARCHIVE_SHA: &str = "c260872436adb75aee57bcbce1b5dd1b0ae3eb3c2313cb3ea54416d47892bf44";
const OCR_FILES: &[(&str, u64, &str)] = &[
    (
        "ch_PP-OCRv4_det_infer.onnx",
        4_745_517,
        "d2a7720d45a54257208b1e13e36a8479894cb74155a5efe29462512d42f49da9",
    ),
    (
        "ch_PP-OCRv4_rec_infer.onnx",
        10_857_958,
        "48fc40f24f6d2a207a2b1091d3437eb3cc3eb6b676dc3ef9c37384005483683b",
    ),
    (
        "ppocr_keys_v1.txt",
        26_250,
        "a1c84d9bdb9ab29043c58896224d32941783eb821629618416dcb08f12886492",
    ),
];

fn verify_archive_sha(path: &Path, expected: &str) -> bool {
    if expected.is_empty() {
        return false;
    }
    use sha2::{Digest, Sha256};
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).is_ok() && format!("{:x}", hasher.finalize()) == expected
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrModelStatusDto {
    pub required: bool,
    pub installed: bool,
    pub release_url: String,
}

fn ocr_model_dir(state: &AppState) -> std::path::PathBuf {
    state.model_dir.with_file_name("ppocr")
}

fn ocr_release_url() -> String {
    let base = semantic::text::text_archive_url();
    if let Some(pos) = base.find("/releases/download/") {
        format!(
            "{}/releases/download/ppocr-v4-onnx-v1/PP-OCRv4-onnx-offline.zip",
            &base[..pos]
        )
    } else {
        String::new()
    }
}

fn is_ocr_model_installed(dir: &Path) -> bool {
    OCR_FILES
        .iter()
        .all(|&(file, size, _)| {
            std::fs::symlink_metadata(dir.join(file))
                .is_ok_and(|m| m.is_file() && m.len() == size)
        })
}

fn import_ocr_model_from_dir(state: &AppState, src_dir: &Path) -> Result<(), String> {
    let root = if is_ocr_model_installed(src_dir) {
        src_dir.to_path_buf()
    } else if is_ocr_model_installed(&src_dir.join("PP-OCRv4-onnx")) {
        src_dir.join("PP-OCRv4-onnx")
    } else {
        return Err(
            "找不到完整的 OCR 模型包（需包含 ch_PP-OCRv4_det_infer.onnx、ch_PP-OCRv4_rec_infer.onnx 与 ppocr_keys_v1.txt）"
                .into(),
        );
    };

    for &(file, size, sha) in OCR_FILES {
        let from = root.join(file);
        if !std::fs::symlink_metadata(&from).is_ok_and(|m| m.is_file() && m.len() == size)
            || !verify_archive_sha(&from, sha)
        {
            return Err("OCR 模型包文件不完整或版本不匹配，请重新下载解压后重试".into());
        }
    }

    let dst_dir = ocr_model_dir(state);
    if !crate::commands::storage::safe_root(&dst_dir) {
        return Err("OCR 模型目录路径异常".into());
    }
    let parent = dst_dir.parent().ok_or("OCR 模型目录路径异常")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let staging = crate::commands::storage::work(parent)?;
    let next_dir = staging.path().join("ppocr");
    std::fs::create_dir_all(&next_dir).map_err(|e| e.to_string())?;

    for &(file, _, sha) in OCR_FILES {
        if state.scan_cancel.load(Ordering::Relaxed) {
            return Err("已取消".into());
        }
        let staged = next_dir.join(file);
        std::fs::copy(root.join(file), &staged).map_err(|e| e.to_string())?;
        if !verify_archive_sha(&staged, sha) {
            return Err("导入 OCR 模型文件校验失败".into());
        }
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消".into());
    }

    // 切换前先释放已加载的 OCR Session，防止 Windows 文件句柄占用
    #[cfg(target_os = "windows")]
    crate::platform::windows::ocr::unload_cached();

    crate::commands::storage::publish_package(
        &next_dir,
        &dst_dir,
        &OCR_FILES.iter().map(|f| f.0).collect::<Vec<_>>(),
    )?;

    #[cfg(target_os = "windows")]
    crate::platform::windows::ocr::set_ocr_model_dir(dst_dir);
    Ok(())
}

#[tauri::command]
pub fn ocr_model_status(state: State<'_, AppState>) -> Result<OcrModelStatusDto, String> {
    let required = cfg!(target_os = "windows");
    let installed = if required {
        is_ocr_model_installed(&ocr_model_dir(&state))
    } else {
        true
    };
    Ok(OcrModelStatusDto {
        required,
        installed,
        release_url: ocr_release_url(),
    })
}

#[tauri::command]
pub async fn manage_ocr_model(
    state: State<'_, AppState>,
    app: AppHandle,
    action: String,
    directory: Option<String>,
) -> Result<OcrModelStatusDto, String> {
    let _task = state.begin_task()?;
    let state = state.inner().clone();
    {
        let mut p = state.scan_progress.lock().map_err(|e| e.to_string())?;
        if p.is_running {
            return Err("请等待当前任务完成".into());
        }
        state.scan_cancel.store(false, Ordering::SeqCst);
        *p = ScanProgress {
            is_running: true,
            stage: 3,
            source_name: "OCR 文字识别包".into(),
            stage_label: "正在处理 OCR 文字识别扩展包…".into(),
            ..Default::default()
        };
    }

    let worker = state.clone();
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || match action.as_str() {
        "download" => {
            let dst_dir = ocr_model_dir(&worker);
            if !crate::commands::storage::safe_root(&dst_dir) {
                return Err("OCR 模型目录路径异常".into());
            }
            // 临时下载与解压目录必须位于 dst_dir 的父级目录，避免 publish_package 检查 dst_dir 白名单时被 .kuro-work-* 阻塞。
            let parent = dst_dir.parent().ok_or("OCR 模型目录路径异常")?;
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            let temp = crate::commands::storage::work(parent)?;
            let archive = temp.path().join("ppocr-v4.zip");
            let url = ocr_release_url();
            let dl = crate::platform::net::download_file(&url, &archive, OCR_ARCHIVE_SIZE, |n| {
                if worker.scan_cancel.load(Ordering::Relaxed) {
                    return false;
                }
                let snap = worker.update_progress(|p| {
                    p.stage_label = "正在下载 OCR 文字识别包".into();
                    p.processed = n as usize;
                    p.total = OCR_ARCHIVE_SIZE as usize;
                });
                let _ = handle.emit(EVENT_SCAN_PROGRESS, snap);
                true
            });
            if worker.scan_cancel.load(Ordering::Relaxed) {
                return Err("已取消下载".into());
            }
            dl.map_err(|_| "OCR 模型包下载失败，请检查网络或使用离线导入".to_string())?;
            let check_snap = worker.update_progress(|p| {
                p.stage_label = "正在检查 OCR 文字识别包".into();
                p.processed = 0;
                p.total = 0;
            });
            let _ = handle.emit(EVENT_SCAN_PROGRESS, check_snap);
            if !verify_archive_sha(&archive, OCR_ARCHIVE_SHA) {
                return Err("OCR 模型包校验失败，请重新下载".into());
            }
            let unzip_snap = worker.update_progress(|p| {
                p.stage_label = "正在解压 OCR 文字识别包".into();
            });
            let _ = handle.emit(EVENT_SCAN_PROGRESS, unzip_snap);
            crate::platform::net::extract_zip(&archive, temp.path())
                .map_err(|_| "OCR 模型包解压失败，请检查磁盘空间".to_string())?;
            import_ocr_model_from_dir(&worker, temp.path())
        }
        "import" => {
            let dir = directory.ok_or("请选择解压后的 OCR 模型包文件夹")?;
            import_ocr_model_from_dir(&worker, Path::new(&dir))
        }
        "remove" => {
            #[cfg(target_os = "windows")]
            crate::platform::windows::ocr::unload_cached();
            let dst_dir = ocr_model_dir(&worker);
            for file in [
                "ch_PP-OCRv4_det_infer.onnx",
                "ch_PP-OCRv4_rec_infer.onnx",
                "ppocr_keys_v1.txt",
            ] {
                let _ = std::fs::remove_file(dst_dir.join(file));
            }
            Ok(())
        }
        _ => Err("不支持的 OCR 模型包操作".into()),
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));

    let cancelled = state.scan_cancel.load(Ordering::Relaxed);
    let snapshot = state.update_progress(|p| {
        p.is_running = false;
        p.last_error = result.clone().err();
        p.stage_label = if cancelled {
            "已取消 OCR 模型包操作".into()
        } else if result.is_ok() {
            "OCR 文字识别包已更新".into()
        } else {
            "OCR 文字识别包操作失败".into()
        };
    });
    let _ = app.emit(EVENT_SCAN_PROGRESS, &snapshot);
    let _ = app.emit(EVENT_SCAN_COMPLETED, &snapshot);
    result?;

    let required = cfg!(target_os = "windows");
    Ok(OcrModelStatusDto {
        required,
        installed: if required {
            is_ocr_model_installed(&ocr_model_dir(&state))
        } else {
            true
        },
        release_url: ocr_release_url(),
    })
}
