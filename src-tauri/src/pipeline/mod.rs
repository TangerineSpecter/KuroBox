pub mod stages;

use crate::scanner::MediaSource;
use crate::state::{AppState, ScanProgress};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};

pub const EVENT_SCAN_PROGRESS: &str = "kurobox://scan-progress";
pub const EVENT_SCAN_COMPLETED: &str = "kurobox://scan-completed";
pub const EVENT_LIBRARY_UPDATED: &str = "kurobox://library-updated";

/// 触发多阶段流式扫描分析流水线（支持单个或多个数据源顺序执行，严禁阻塞主线程）。
pub fn spawn_scan_pipeline(
    app: AppHandle,
    state: AppState,
    sources: Vec<Box<dyn MediaSource>>,
    enable_vision_ai: bool,
    similarity_level: String,
) -> Result<(), String> {
    let _task = state.begin_task()?;
    if sources.is_empty() {
        return Err("没有可扫描的数据源".into());
    }

    let first_name = if sources.len() == 1 {
        sources[0].display_name()
    } else {
        format!("共 {} 个数据源", sources.len())
    };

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
            source_name: first_name,
            processed: 0,
            total: 0,
            duplicates_found: 0,
            similar_groups_found: 0,
            last_error: None,
        };
    }

    state.scan_cancel.store(false, Ordering::SeqCst);

    tauri::async_runtime::spawn_blocking(move || {
        let _task = _task;
        let mut outcome: Result<(), String> = Ok(());
        for source in &sources {
            if state.scan_cancel.load(Ordering::SeqCst) {
                break;
            }
            state.update_progress(|p| p.source_name = source.display_name());
            if let Err(err) = stages::run_all_stages(
                Some(&app),
                &state,
                source.as_ref(),
                enable_vision_ai,
                &similarity_level,
            ) {
                outcome = Err(err);
                break;
            }
        }

        if outcome.is_ok() && !state.scan_cancel.load(Ordering::Relaxed)
            && crate::engine::semantic::enabled(&state)
        {
            outcome = crate::engine::semantic::analyze(&state, Some(&app), false);
        }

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

        if outcome.is_ok() && !state.scan_cancel.load(Ordering::SeqCst) {
            crate::commands::storage::schedule(&state, true);
        }
        let _ = app.emit(EVENT_SCAN_PROGRESS, &final_progress);
        let _ = app.emit(EVENT_SCAN_COMPLETED, &final_progress);
    });

    Ok(())
}

/// 异步后台批量执行 Apple Silicon Vision 美学评分，每批实时回写 0~100 分与刷新统计。
pub fn spawn_vision_scoring_task(
    app: AppHandle,
    state: AppState,
    max_count: usize,
    similarity_level: String,
) -> Result<ScanProgress, String> {
    let _task = state.begin_task()?;
    {
        let mut progress = state
            .scan_progress
            .lock()
            .map_err(|_| "scan progress lock poisoned".to_string())?;
        if progress.is_running {
            return Err("当前已有分析任务正在运行，请等待完成或先取消".into());
        }
        *progress = ScanProgress {
            is_running: true,
            stage: 3,
            stage_label: "Apple Vision 美学评分中".into(),
            source_name: "Apple Silicon Vision NPU".into(),
            processed: 0,
            total: 0,
            duplicates_found: 0,
            similar_groups_found: 0,
            last_error: None,
        };
    }

    state.scan_cancel.store(false, Ordering::SeqCst);
    let initial_snapshot = state.current_progress();

    tauri::async_runtime::spawn_blocking(move || {
        let _task = _task;
        let outcome = stages::run_batch_vision_scoring(
            Some(&app),
            &state,
            max_count,
            &similarity_level,
        );

        let final_progress = state.update_progress(|p| {
            p.is_running = false;
            match &outcome {
                Ok((groups, dups)) => {
                    if state.scan_cancel.load(Ordering::SeqCst) {
                        p.stage_label = "已取消 Apple Vision 评分".into();
                    } else {
                        p.stage = 5;
                        p.stage_label = "Apple Vision 美学评分完成".into();
                        p.similar_groups_found = *groups;
                        p.duplicates_found = *dups;
                    }
                }
                Err(err) => {
                    p.stage_label = "美学评分中断".into();
                    p.last_error = Some(err.clone());
                }
            }
        });

        let _ = app.emit(EVENT_SCAN_PROGRESS, &final_progress);
        let _ = app.emit(EVENT_SCAN_COMPLETED, &final_progress);
    });

    Ok(initial_snapshot)
}
