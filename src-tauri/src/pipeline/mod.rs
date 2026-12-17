pub mod stages;

use crate::scanner::MediaSource;
use crate::state::{AppState, ScanProgress};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};

pub const EVENT_SCAN_PROGRESS: &str = "kurobox://scan-progress";
pub const EVENT_SCAN_COMPLETED: &str = "kurobox://scan-completed";

/// 触发多阶段流式扫描分析流水线（在独立后台线程运行，严禁阻塞 Tauri 主线程）。
pub fn spawn_scan_pipeline(
    app: AppHandle,
    state: AppState,
    source: Box<dyn MediaSource>,
    enable_vision_ai: bool,
    similarity_level: String,
) -> Result<(), String> {
    {
        let mut progress = state
            .scan_progress
            .lock()
            .map_err(|_| "scan progress lock poisoned".to_string())?;
        if progress.is_running {
            return Err("当前已有扫描任务正在运行，请等待完成或先取消".into());
        }
        *progress = ScanProgress {
            is_running: true,
            stage: 0,
            stage_label: "Stage 0 · 极速资产建库".into(),
            source_name: source.display_name(),
            processed: 0,
            total: 0,
            duplicates_found: 0,
            similar_groups_found: 0,
            last_error: None,
        };
    }

    state.scan_cancel.store(false, Ordering::SeqCst);

    tauri::async_runtime::spawn_blocking(move || {
        let outcome = stages::run_all_stages(
            &app,
            &state,
            source.as_ref(),
            enable_vision_ai,
            &similarity_level,
        );

        let final_progress = state.update_progress(|p| {
            p.is_running = false;
            match &outcome {
                Ok(_) => {
                    if state.scan_cancel.load(Ordering::SeqCst) {
                        p.stage_label = "已取消扫描".into();
                    } else {
                        p.stage = 5;
                        p.stage_label = "分析完成".into();
                    }
                }
                Err(err) => {
                    p.stage_label = "扫描中断".into();
                    p.last_error = Some(err.clone());
                }
            }
        });

        let _ = app.emit(EVENT_SCAN_PROGRESS, &final_progress);
        let _ = app.emit(EVENT_SCAN_COMPLETED, &final_progress);
    });

    Ok(())
}
