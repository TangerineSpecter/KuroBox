mod index;
pub use index::{clear as clear_index, search_by_vector};
pub mod graph;
mod model;
pub mod text;

use crate::{
    db::repository::{AssetQueryFilter, MediaAssetDto},
    pipeline::{EVENT_SCAN_COMPLETED, EVENT_SCAN_PROGRESS},
    protocol::thumb::generate_and_cache_local_thumbnail,
    state::{AppState, ScanProgress},
};
use half::f16;
use serde::Serialize;
#[cfg(test)]
use std::fs;
use std::{
    sync::{atomic::Ordering, LazyLock},
};
use tauri::{AppHandle, Emitter, State};

pub(crate) const DIM: usize = 768;
const MODEL: &str = "29d54f0126e84c6dd21cd20126fdd0e5e6c226dc";
const ENABLED: &str = "siglip_enabled";
const MATRIX: &[u8] = include_bytes!("../../../resources/siglip-prompts.bin");
pub(crate) static PROMPTS: LazyLock<Vec<(&str, Vec<f32>)>> = LazyLock::new(|| {
    let mut data = MATRIX;
    let mut prompts = Vec::new();
    while !data.is_empty() {
        let end = data.iter().position(|&b| b == 0).unwrap();
        let key = std::str::from_utf8(&data[..end]).unwrap();
        data = &data[end + 1..];
        let vec = data[..DIM * 4]
            .chunks_exact(4)
            .map(|x| f32::from_le_bytes(x.try_into().unwrap()))
            .collect();
        prompts.push((key, vec));
        data = &data[DIM * 4..];
    }
    prompts
});

// 独立标签分数，弱匹配留空，最多保留四个接近最佳分的分类。
fn classify(vector: &[f32]) -> Vec<&'static str> {
    let mut scores: Vec<_> = PROMPTS
        .iter()
        .map(|(key, p)| {
            let score: f32 = vector.iter().zip(p).map(|(x, y)| x * y).sum();
            (*key, score)
        })
        .collect();
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    let best = scores[0].1;
    // 量化双塔的余弦值不是概率。相对中位数无明显优势时保留空标签。
    let baseline = scores[scores.len() / 2].1;
    scores
        .into_iter()
        .filter(|(k, s)| {
            let threshold = match *k {
                "meme" | "avatar" | "sticker" | "cosplay" => 0.10,
                _ => 0.08,
            };
            *s >= threshold && *s >= best - 0.020 && *s >= baseline + 0.045
        })
        .take(4)
        .map(|(key, _)| key)
        .collect()
}

fn progress(state: &AppState, app: Option<&AppHandle>, label: &str, n: usize, total: usize) {
    let snapshot = state.update_progress(|p| {
        p.stage = 3;
        p.stage_label = label.into();
        p.processed = n;
        p.total = total;
    });
    if let Some(app) = app {
        let _ = app.emit(EVENT_SCAN_PROGRESS, snapshot);
    }
}

pub fn enabled(state: &AppState) -> bool {
    state.db.get_setting(ENABLED).ok().flatten().as_deref() == Some("1")
}

pub fn analyze(state: &AppState, app: Option<&AppHandle>, install: bool) -> Result<(), String> {
    let cancelled = || state.scan_cancel.load(Ordering::Relaxed);
    let version = blake3::hash(MATRIX).to_hex().to_string();
    let total: usize = state.db.with_conn(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM assets a LEFT JOIN semantic_vectors v ON a.id=v.asset_id
        WHERE a.media_type='image' AND a.deleted_at IS NULL AND
        (v.asset_id IS NULL OR v.model<>?1 OR v.prompts<>?2)",
            (MODEL, &version),
            |r| r.get(0),
        )
    })?;
    if total == 0 && !install {
        return index::sync(state, app);
    }
    let mut encoder = None;
    if install {
        progress(state, app, "正在检查分类包", 0, 0);
        model::prepare(state, app, true)?;
        if cancelled() {
            return Ok(());
        }
        progress(state, app, "正在准备分类", 0, total);
        encoder = Some(model::Encoder::open(&state.model_dir)?);
        state.db.set_setting(ENABLED, "1")?;
    }
    let mut cursor = 0i64;
    let mut processed = 0;
    let mut failed = 0;
    while !cancelled() {
        let rows = state.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT a.id,a.source_type,a.external_id,CASE WHEN v.model=?1 THEN v.embedding END
                FROM assets a LEFT JOIN semantic_vectors v ON a.id=v.asset_id
                WHERE a.media_type='image' AND a.deleted_at IS NULL AND a.id>?3
                AND (v.asset_id IS NULL OR v.model<>?1 OR v.prompts<>?2) ORDER BY a.id LIMIT 64",
            )?;
            let rows = stmt.query_map((MODEL, &version, cursor), |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<Vec<u8>>>(3)?,
                ))
            })?;
            rows.collect::<Result<Vec<_>, _>>()
        })?;
        if rows.is_empty() {
            break;
        }
        let mut batch_vectors: Vec<(i64, Vec<u8>, String)> = Vec::with_capacity(rows.len());
        for (id, source, external, old) in rows {
            if cancelled() {
                break;
            }
            cursor = id;
            processed += 1;
            if processed == 1 || processed % 8 == 0 || processed == total {
                progress(state, app, "正在为照片分类", processed, total);
            }
            let blob = if let Some(bytes) = old {
                bytes
            } else {
                if encoder.is_none() {
                    model::prepare(state, app, false)?;
                    encoder = Some(model::Encoder::open(&state.model_dir)?);
                }
                let vector = generate_and_cache_local_thumbnail(
                    &source,
                    &external,
                    "image",
                    &state.thumb_cache_path(id),
                )
                .and_then(|bytes| encoder.as_ref()?.encode(&bytes));
                let Some(v) = vector else {
                    failed += 1;
                    continue;
                };
                v.into_iter()
                    .flat_map(|n| f16::from_f32(n).to_le_bytes())
                    .collect()
            };
            let tags = serde_json::to_string(&classify(&index::unpack(&blob)))
                .map_err(|e| e.to_string())?;
            batch_vectors.push((id, blob, tags));
        }
        if !batch_vectors.is_empty() {
            state.db.with_conn(|c| {
                let tx = c.transaction()?;
                {
                    let mut stmt = tx.prepare_cached(
                        "INSERT INTO semantic_vectors(asset_id,model,embedding,prompts,tags)
                         SELECT id,?2,?3,?4,?5 FROM assets WHERE id=?1 AND deleted_at IS NULL
                         ON CONFLICT(asset_id) DO UPDATE SET model=excluded.model,embedding=excluded.embedding,prompts=excluded.prompts,tags=excluded.tags",
                    )?;
                    for (id, blob, tags) in &batch_vectors {
                        stmt.execute((id, MODEL, blob, &version, tags))?;
                    }
                }
                tx.commit()
            })?;
        }
    }
    drop(encoder);
    if cancelled() {
        return Ok(());
    }
    if install {
        crate::engine::ink::backfill_with_progress(state, app, 3, "正在补全画面色彩属性")?;
    }
    state.db.refresh_content_tags(cancelled)?;
    index::sync(state, app)?;
    if failed > 0 && install {
        return Err(format!(
            "已保存成功结果，{failed} 张图片无法读取或分析，可稍后重试"
        ));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    installed: bool,
    count: usize,
    total: usize,
}
#[tauri::command]
pub fn semantic_status(state: State<'_, AppState>) -> Result<Status, String> {
    let (count, total) = state.db.with_conn(|c| {
        c.query_row(
            "SELECT COUNT(v.asset_id),COUNT(*) FROM assets a
            LEFT JOIN semantic_vectors v ON v.asset_id=a.id AND v.model=?1
            WHERE a.deleted_at IS NULL AND a.media_type='image'",
            [MODEL],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    })?;
    Ok(Status {
        enabled: enabled(&state),
        installed: model::installed(&state.model_dir.join("SigLIPImage.mlpackage")),
        count,
        total,
    })
}

#[tauri::command]
pub async fn manage_semantic(
    state: State<'_, AppState>,
    app: AppHandle,
    action: String,
    directory: Option<String>,
) -> Result<(), String> {
    let _task = state.begin_task()?;
    let state = state.inner().clone();
    {
        let mut p = state.scan_progress.lock().map_err(|e| e.to_string())?;
        if p.is_running {
            return Err("请等待当前分析结束".into());
        }
        state.scan_cancel.store(false, Ordering::SeqCst);
        *p = ScanProgress {
            is_running: true,
            stage: 3,
            source_name: "SigLIP 2".into(),
            stage_label: "准备增强分类".into(),
            ..Default::default()
        };
    }
    let worker = state.clone();
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || match action.as_str() {
        "import" => {
            let path = directory.ok_or("请选择分类包文件夹")?;
            model::import(&worker, std::path::Path::new(&path))?;
            analyze(&worker, Some(&handle), true)
        }
        "enable" => analyze(&worker, Some(&handle), true),
        "disable" => worker.db.set_setting(ENABLED, "0"),
        "remove" => {
            #[cfg(target_os = "windows")]
            crate::platform::windows::vision::unload_cached();
            worker.db.set_setting(ENABLED, "0")?;
            worker
                .db
                .with_conn(|c| c.execute("DELETE FROM semantic_vectors", []))?;
            worker.db.refresh_content_tags(|| false)?;
            crate::commands::storage::remove_kind(&worker, crate::commands::storage::Kind::Classifier)?;
            Ok(())
        }
        _ => Err("无法识别的分类操作".into()),
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    let snapshot = state.update_progress(|p| {
        p.is_running = false;
        p.last_error = result.clone().err();
        p.stage_label = if state.scan_cancel.load(Ordering::Relaxed) {
            "已取消增强分类"
        } else if result.is_ok() {
            "分类设置已更新"
        } else {
            "增强分类中断"
        }
        .into();
    });
    let _ = app.emit(EVENT_SCAN_PROGRESS, &snapshot);
    let _ = app.emit(EVENT_SCAN_COMPLETED, &snapshot);
    result
}

#[tauri::command]
pub async fn semantic_neighbors(
    state: State<'_, AppState>,
    asset_id: i64,
) -> Result<Vec<MediaAssetDto>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ids = index::neighbors(&state, asset_id)?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut items = state
            .db
            .query_assets_page(&AssetQueryFilter {
                semantic_ids: Some(ids.clone()),
                ..Default::default()
            })?
            .items;
        items.sort_by_key(|a| ids.iter().position(|id| *id == a.id));
        Ok(items)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use std::path::Path;
    #[test]
    fn prompts_match_ui_and_have_unit_norm() {
        let labels: serde_json::Value =
            serde_json::from_str(include_str!("../../../../src/types/siglip.json")).unwrap();
        assert_eq!(PROMPTS.len(), labels.as_object().unwrap().len());
        for (k, v) in PROMPTS.iter() {
            assert!(labels.get(*k).is_some());
            assert!((v.iter().map(|x| x * x).sum::<f32>() - 1.).abs() < 0.01);
            assert_eq!(classify(v)[0], *k);
        }
    }
    #[test]
    fn snapshot_and_invalidation() {
        let temp = std::env::temp_dir().join(format!("kuro-usearch-{}", std::process::id()));
        let state = AppState::new(
            Database::open(Path::new(":memory:")).unwrap(),
            temp.join("thumbs"),
        );
        fs::create_dir_all(&state.model_dir).unwrap();
        for i in 1..=3 {
            state.db.with_conn(|c|{
                c.execute("INSERT INTO assets(id,external_id,filename,mtime,source_type,file_size) VALUES (?1,?1,'photo',1,'local',2)",[i])?;
                let blob= PROMPTS[0].1.iter().flat_map(|x|f16::from_f32(*x).to_le_bytes()).collect::<Vec<_>>();
                c.execute("INSERT INTO semantic_vectors VALUES (?1,?2,?3,'old','[]')",(i,MODEL,blob))?;
                Ok(())
            }).unwrap();
            index::sync(&state, None).unwrap();
        }
        analyze(&state, None, false).unwrap();
        assert_eq!(index::neighbors(&state, 1).unwrap().len(), 2);
        state
            .db
            .with_conn(|c| c.execute("UPDATE assets SET mtime=2 WHERE id=2", []))
            .unwrap();
        index::sync(&state, None).unwrap();
        assert_eq!(index::neighbors(&state, 1).unwrap(), [3]);
        let filtered = state
            .db
            .query_assets_page(&AssetQueryFilter {
                semantic_ids: Some(vec![2, 3]),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(filtered.items.len(), 1);
        assert_eq!(filtered.items[0].id, 3);
        state.db.reset_library_index().unwrap();
        index::sync(&state, None).unwrap();
        assert!(!state.model_dir.join("photos.usearch").exists());
        fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    #[ignore = "需要设置 KURO_SIGLIP_FIXTURE 指向已下载的图像包所在目录"]
    fn native_image_encoder() {
        let root = std::path::PathBuf::from(std::env::var("KURO_SIGLIP_FIXTURE").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let state = AppState::new(
            Database::open(Path::new(":memory:")).unwrap(),
            temp.path().join("test-cache"),
        );
        model::import(&state, &root).unwrap();
        let paths = [
            "Animals/Owl",
            "Animals/Parrot",
            "Animals/Eagle",
            "Flowers/Dahlia",
            "Flowers/Red Rose",
            "Flowers/Sunflower",
        ];
        for name in paths {
            let path = format!("/Library/User Pictures/{name}.heic");
            state.db.with_conn(|c| c.execute(
                "INSERT INTO assets(external_id,filename,mtime,source_type,file_size) VALUES (?1,?2,1,'local',2)",
                (path,name))).unwrap();
        }
        analyze(&state, None, true).unwrap();
        let page = state
            .db
            .query_assets_page(&AssetQueryFilter::default())
            .unwrap();
        for item in &page.items {
            let blob: Vec<u8> = state
                .db
                .with_conn(|c| {
                    c.query_row(
                        "SELECT embedding FROM semantic_vectors WHERE asset_id=?1",
                        [item.id],
                        |r| r.get(0),
                    )
                })
                .unwrap();
            let expected = if item.filename.starts_with("Animals/") {
                "bird"
            } else {
                "flower"
            };
            assert!(
                item.content_tags.iter().any(|tag| tag == expected),
                "{}",
                item.filename
            );
            let matches = index::neighbors(&state, item.id).unwrap();
            assert!(!matches.is_empty());
            assert!(matches.iter().all(|id| {
                page.items.iter().any(|other| {
                    other.id == *id && other.content_tags.contains(&expected.to_owned())
                })
            }));
            let vec = index::unpack(&blob);
            let mut scores: Vec<_> = PROMPTS
                .iter()
                .map(|(k, v)| (k, vec.iter().zip(v).map(|(x, y)| x * y).sum::<f32>()))
                .collect();
            scores.sort_by(|a, b| b.1.total_cmp(&a.1));
            println!(
                "{} {:?} {:?} {:?}",
                item.filename,
                &scores[..3],
                item.content_tags,
                index::neighbors(&state, item.id)
            );
        }
        assert_eq!(page.items.len(), 6);
        // 无新增数据时保持索引文件不变。
        let before = fs::metadata(state.model_dir.join("photos.usearch"))
            .unwrap()
            .modified()
            .unwrap();
        analyze(&state, None, false).unwrap();
        assert_eq!(
            before,
            fs::metadata(state.model_dir.join("photos.usearch"))
                .unwrap()
                .modified()
                .unwrap()
        );
    }
}
