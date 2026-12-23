use crate::state::AppState;
use image::RgbImage;
use std::collections::BTreeSet;

// 使用通道极差近似色度。强色像素独立计数，避免大面积白纸稀释局部颜色。
pub fn tone(image: &RgbImage) -> &'static str {
    let mut strong = 0usize;
    let mut weak = 0usize;
    for pixel in image.pixels() {
        let [r, g, b] = pixel.0;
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
    let mut cursor = 0;
    loop {
        let ids = state.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT a.id,a.source_type,a.external_id,i.asset_id IS NOT NULL
                 FROM assets a LEFT JOIN ink_analysis i ON i.asset_id=a.id
                 WHERE a.id>?1 AND a.deleted_at IS NULL AND a.media_type='image'
                 AND (i.asset_id IS NULL OR (i.tone='low_saturation' AND i.tone_version=1))
                 ORDER BY id LIMIT 128",
            )?;
            let rows = stmt.query_map([cursor], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            })?;
            rows.collect::<Result<Vec<_>, _>>()
        })?;
        if ids.is_empty() {
            return Ok(());
        }
        for (id, source, external, stale) in ids {
            if state.scan_cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return Ok(());
            }
            cursor = id;
            if stale {
                crate::commands::studio::recheck_cached_tone(state, id)?;
                continue;
            }
            let path = state.thumb_cache_path(id);
            let bytes = std::fs::read(&path).ok().or_else(|| {
                if source == "local" {
                    crate::protocol::thumb::generate_and_cache_thumbnail(
                        &source, &external, "image", &path,
                    )
                } else {
                    crate::ffi::swift_bridge::fetch_photokit_thumbnail(&external, 384, false).ok()
                }
            });
            if let Some(img) = bytes.and_then(|v| image::load_from_memory(&v).ok()) {
                let value = tone(&img.to_rgb8());
                state.db.with_conn(|c| c.execute("INSERT OR IGNORE INTO ink_analysis(asset_id,tone,tone_version) SELECT id,?2,2 FROM assets WHERE id=?1 AND deleted_at IS NULL",(id,value)))?;
            }
        }
    }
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
}
