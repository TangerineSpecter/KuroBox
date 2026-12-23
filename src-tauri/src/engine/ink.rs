use crate::state::AppState;
use image::RgbImage;
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};

// 使用通道极差近似色度。强色像素独立计数，避免大面积白纸稀释局部颜色。
pub fn tone(image: &RgbImage) -> &'static str {
    let mut strong = 0usize;
    let mut weak = 0usize;
    for chunk in image.as_raw().chunks_exact(3) {
        let (r, g, b) = (chunk[0], chunk[1], chunk[2]);
        let spread = r.max(g).max(b) - r.min(g).min(b);
        strong += usize::from(spread >= 28);
        weak += usize::from(spread >= 6);
    }
    let n = image.len() / 3;
    if n == 0 {
        return "unknown";
    }
    if strong * 5 >= n {
        "color"
    } else if strong >= 4 {
        "partial_color"
    } else if strong > 0 || weak >= n.div_ceil(200).max(4) {
        // 微弱偏色需覆盖至少 0.5%，避免灰阶线条的压缩噪点随分辨率累积。
        "low_saturation"
    } else {
        "monochrome"
    }
}

pub fn eligible(tags: &BTreeSet<String>, manual: Option<bool>) -> bool {
    let any = |names: &[&str]| names.iter().any(|k| tags.contains(*k));
    tags.contains("monochrome")
        && !tags.contains("colorized")
        && manual.unwrap_or_else(|| {
            any(&["lineart", "comic", "manga_bw", "illustration", "anime"])
                && !any(&[
                    "document", "screen", "chat", "payment", "shopping", "camera", "phone", "raw",
                    "sketch", "portrait", "selfie", "photo_bw", "qr",
                ])
        })
}

// 补齐缺失色彩并复查旧版低饱和度结果。复用扫描缩略图，不另行请求云端资源。
pub fn backfill(state: &AppState) -> Result<(), String> {
    backfill_with_progress(state, None, 2, "Stage 2 · 画面色彩属性分析")
}

fn emit_backfill_progress(
    state: &AppState,
    app: Option<&AppHandle>,
    stage: u8,
    label: &str,
    processed: usize,
    total: usize,
) {
    let snapshot = state.update_progress(|p| {
        p.stage = stage;
        p.stage_label = label.to_string();
        p.processed = processed;
        p.total = total;
    });
    if let Some(app_handle) = app {
        let _ = app_handle.emit(crate::pipeline::EVENT_SCAN_PROGRESS, &snapshot);
    }
}

pub fn backfill_with_progress(
    state: &AppState,
    app: Option<&AppHandle>,
    stage: u8,
    label: &str,
) -> Result<(), String> {
    let total: usize = state.db.with_conn(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM assets a LEFT JOIN ink_analysis i ON i.asset_id=a.id
             WHERE a.deleted_at IS NULL AND a.media_type='image'
             AND (i.asset_id IS NULL OR (i.tone='low_saturation' AND i.tone_version=1))",
            [],
            |r| r.get(0),
        )
    })?;
    if total == 0 {
        return Ok(());
    }

    emit_backfill_progress(state, app, stage, label, 0, total);

    let mut cursor = 0i64;
    let mut processed = 0usize;
    loop {
        if state.scan_cancel.load(Ordering::Relaxed) {
            return Ok(());
        }

        let ids: Vec<(i64, String, String, i64, i64, bool)> = state.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT a.id,a.source_type,a.external_id,a.mtime,a.file_size,i.asset_id IS NOT NULL
                 FROM assets a LEFT JOIN ink_analysis i ON i.asset_id=a.id
                 WHERE a.id>?1 AND a.deleted_at IS NULL AND a.media_type='image'
                 AND (i.asset_id IS NULL OR (i.tone='low_saturation' AND i.tone_version=1))
                 ORDER BY a.id LIMIT 64",
            )?;
            let rows = stmt.query_map([cursor], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, bool>(5)?,
                ))
            })?;
            rows.collect::<Result<Vec<_>, _>>()
        })?;
        if ids.is_empty() {
            break;
        }
        cursor = ids.last().map(|r| r.0).unwrap_or(cursor);
        let batch_len = ids.len();

        let updates: Vec<(i64, bool, &'static str)> = ids
            .par_iter()
            .filter_map(|(id, source, external, mtime, file_size, stale)| {
                if state.scan_cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let id = *id;
                let stale = *stale;
                if stale {
                    let Ok(original_path) = crate::commands::studio::cached_original_path(
                        state, id, source, external, *mtime, *file_size,
                    ) else {
                        return None;
                    };
                    let paths = [
                        original_path,
                        state.thumb_hd_cache_path(id),
                        state.thumb_cache_path(id),
                    ];
                    let img = paths.iter().find_map(|p| image::open(p).ok()).or_else(|| {
                        let bytes = if source == "local" {
                            crate::protocol::thumb::generate_and_cache_thumbnail(
                                source,
                                external,
                                "image",
                                &paths[2],
                            )
                        } else {
                            crate::ffi::swift_bridge::fetch_photokit_thumbnail(
                                external, 384, false,
                            )
                            .ok()
                        };
                        bytes.and_then(|v| image::load_from_memory(&v).ok())
                    });
                    let value = img
                        .map(|i| tone(&i.into_rgb8()))
                        .unwrap_or("low_saturation");
                    Some((id, true, value))
                } else {
                    let path = state.thumb_cache_path(id);
                    let bytes = std::fs::read(&path).ok().or_else(|| {
                        if source == "local" {
                            crate::protocol::thumb::generate_and_cache_thumbnail(
                                source, external, "image", &path,
                            )
                        } else {
                            crate::ffi::swift_bridge::fetch_photokit_thumbnail(
                                external, 384, false,
                            )
                            .ok()
                        }
                    });
                    let value = bytes
                        .and_then(|v| image::load_from_memory(&v).ok())
                        .map(|img| tone(&img.to_rgb8()))
                        .unwrap_or("unknown");
                    Some((id, false, value))
                }
            })
            .collect();

        if state.scan_cancel.load(Ordering::Relaxed) {
            return Ok(());
        }

        if !updates.is_empty() {
            state.db.with_conn(|c| {
                let tx = c.transaction()?;
                {
                    let mut insert_stmt = tx.prepare_cached(
                        "INSERT OR IGNORE INTO ink_analysis(asset_id,tone,tone_version)
                         SELECT id,?2,2 FROM assets WHERE id=?1 AND deleted_at IS NULL",
                    )?;
                    let mut update_stmt = tx.prepare_cached(
                        "UPDATE ink_analysis SET tone=?2,tone_version=2
                         WHERE asset_id=?1 AND tone='low_saturation' AND tone_version=1",
                    )?;
                    for (id, stale, value) in updates {
                        if stale {
                            update_stmt.execute((id, value))?;
                        } else {
                            insert_stmt.execute((id, value))?;
                        }
                    }
                }
                tx.commit()?;
                Ok(())
            })?;
        }

        processed = (processed + batch_len).min(total);
        emit_backfill_progress(state, app, stage, label, processed, total);
    }

    if processed < total && !state.scan_cancel.load(Ordering::Relaxed) {
        emit_backfill_progress(state, app, stage, label, total, total);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn faint_edge_noise_is_not_a_color_fill() {
        let mut page = RgbImage::from_pixel(966, 1016, image::Rgb([255; 3]));
        for i in 0..248 {
            page.put_pixel(i, i, image::Rgb([150, 150, 158]));
        }
        assert_eq!(tone(&page), "monochrome");
        for y in 0..100 {
            for x in 0..100 {
                page.put_pixel(x, y, image::Rgb([228, 222, 220]));
            }
        }
        assert_eq!(tone(&page), "low_saturation");
    }

    #[test]
    fn sparse_color_and_exclusions() {
        let mut img = RgbImage::from_pixel(300, 300, image::Rgb([244; 3]));
        assert_eq!(tone(&img), "monochrome");
        for x in 0..4 {
            img.put_pixel(x, 1, image::Rgb([245, 80, 40]));
        }
        assert_eq!(tone(&img), "partial_color");
        assert_eq!(
            tone(&RgbImage::from_pixel(16, 16, image::Rgb([228, 222, 220]))),
            "low_saturation"
        );
        assert_eq!(
            tone(&RgbImage::from_pixel(16, 16, image::Rgb([228, 22, 20]))),
            "color"
        );
        let mut tags = BTreeSet::from(["monochrome".to_owned(), "comic".to_owned()]);
        assert!(eligible(&tags, None));
        tags.insert("document".into());
        assert!(!eligible(&tags, None));
        tags.remove("monochrome");
        assert!(!eligible(&tags, Some(true)));
    }

    #[test]
    fn backfill_marks_unreadable_as_unknown_and_skips_on_rerun() {
        use crate::db::Database;
        use std::path::Path;

        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(
            Database::open(Path::new(":memory:")).unwrap(),
            dir.path().join("thumbs"),
        );
        state
            .db
            .with_conn(|c| {
                c.execute(
                    "INSERT INTO assets(id,source_type,external_id,filename,mtime,file_size)
                     VALUES (1,'local','/nonexistent/kurobox_missing_image.jpg','missing.jpg',1,10)",
                    [],
                )?;
                c.execute(
                    "INSERT INTO semantic_vectors VALUES (1,'test',zeroblob(1536),'v','[\"manga_bw\"]')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        backfill_with_progress(&state, None, 2, "Stage 2 · 画面色彩属性分析").unwrap();

        let (val, ver): (String, i64) = state
            .db
            .with_conn(|c| {
                c.query_row(
                    "SELECT tone, tone_version FROM ink_analysis WHERE asset_id=1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
            })
            .unwrap();
        assert_eq!(val, "unknown");
        assert_eq!(ver, 2);

        let prog = state.current_progress();
        assert_eq!(prog.stage, 2);
        assert_eq!(prog.stage_label, "Stage 2 · 画面色彩属性分析");
        assert_eq!(prog.processed, 1);
        assert_eq!(prog.total, 1);

        // 验证 refresh_content_tags 不写入 unknown 且保留 manga_bw
        state.db.refresh_content_tags(|| false).unwrap();
        let tags: Vec<String> = state
            .db
            .with_conn(|c| {
                let mut stmt =
                    c.prepare("SELECT tag FROM asset_tags WHERE asset_id=1 ORDER BY tag")?;
                let rows = stmt.query_map([], |r| r.get(0))?;
                rows.collect()
            })
            .unwrap();
        assert!(tags.contains(&"manga_bw".to_string()));
        assert!(!tags.contains(&"unknown".to_string()));

        // 二次调用应直接跳过，不改写进度
        state.update_progress(|p| {
            p.stage = 9;
            p.stage_label = "sentinel".into();
            p.processed = 42;
            p.total = 42;
        });
        backfill_with_progress(&state, None, 2, "Stage 2 · 画面色彩属性分析").unwrap();
        let prog2 = state.current_progress();
        assert_eq!(prog2.stage, 9);
        assert_eq!(prog2.stage_label, "sentinel");
        assert_eq!(prog2.processed, 42);
        assert_eq!(prog2.total, 42);
    }

    #[test]
    fn backfill_upgrades_legacy_low_saturation_with_progress() {
        use crate::db::Database;
        use std::path::Path;

        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(
            Database::open(Path::new(":memory:")).unwrap(),
            dir.path().join("thumbs"),
        );

        let file = dir.path().join("page.png");
        let mut page = RgbImage::from_pixel(300, 300, image::Rgb([255; 3]));
        // 少量轻微偏色像素：新版 tone 判定应为 monochrome
        for i in 0..20 {
            page.put_pixel(i, i, image::Rgb([150, 150, 158]));
        }
        page.save(&file).unwrap();
        page.save(state.thumb_cache_path(1)).unwrap();
        let meta = std::fs::metadata(&file).unwrap();
        let ts = meta
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        state
            .db
            .with_conn(|c| {
                c.execute(
                    "INSERT INTO assets(id,source_type,external_id,filename,mtime,file_size)
                     VALUES (1,'local',?1,'page.png',?2,?3)",
                    (file.to_str(), ts, meta.len() as i64),
                )?;
                c.execute(
                    "INSERT INTO ink_analysis(asset_id,tone,tone_version)
                     VALUES (1,'low_saturation',1)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        backfill_with_progress(&state, None, 2, "Stage 2 · 画面色彩属性分析").unwrap();

        let (val, ver): (String, i64) = state
            .db
            .with_conn(|c| {
                c.query_row(
                    "SELECT tone, tone_version FROM ink_analysis WHERE asset_id=1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
            })
            .unwrap();
        assert_eq!(val, "monochrome");
        assert_eq!(ver, 2);

        let prog = state.current_progress();
        assert_eq!(prog.stage, 2);
        assert_eq!(prog.stage_label, "Stage 2 · 画面色彩属性分析");
        assert_eq!(prog.processed, 1);
        assert_eq!(prog.total, 1);
    }
}
