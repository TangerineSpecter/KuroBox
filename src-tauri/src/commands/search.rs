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

        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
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
                            swift_bridge::decode_local_thumbnail(external_id, 1280)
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
                        (*asset_id, Some(swift_bridge::recognize_text_only(&bytes)))
                    })
                    .collect()
            });

            for (asset_id, outcome) in results {
                let Some(ocr_res) = outcome else {
                    continue;
                };
                total_done += 1;
                match ocr_res {
                    Ok(text) => {
                        if let Err(err) = worker.db.upsert_asset_ocr_text(asset_id, text.as_deref()) {
                            tracing::warn!("写入 OCR 文本失败 (asset_id={asset_id}): {err}");
                            skipped_errors += 1;
                        }
                    }
                    Err(err) => {
                        tracing::debug!("跳过 OCR 识别失败资产 (asset_id={asset_id}): {err}");
                        skipped_errors += 1;
                    }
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
            swift_bridge::decode_local_thumbnail(&external_id, 1600)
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

        let recognized = swift_bridge::recognize_text_only(&img_bytes)?;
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
