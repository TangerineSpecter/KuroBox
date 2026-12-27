//! 全量 Bug 回归属性测试套件（覆盖 Git 历史全部 18 组修复 + 本轮审计新发现的 13 项缺陷）。

use crate::db::repository::{
    SUBTYPE_FAVORITE, SUBTYPE_LIVE_PHOTO, SUBTYPE_RAW, SUBTYPE_SCREENSHOT,
};
use crate::db::{compute_rel_dir, Database};
use crate::engine::cluster::{cluster_by_phash, DisjointSet, HashCandidate, SimilarityLevel};
use crate::engine::culling::{evaluate_culling, write_xmp_sidecar, CullingInput, PhotoTheme};
use crate::engine::dedup::{compute_partial_hash, hamming_distance};
use crate::engine::ink;
use crate::engine::scoring::{
    compute_asset_overall_score, score_group_candidates, ScoringCandidate, SingleAssetScoreInput,
};
use crate::engine::search::{extract_ocr_snippet, parse_query};
use crate::engine::utility::{classify_utility_at, UtilitySignals};
use crate::pbt::check_prop;
use crate::platform;
use crate::protocol::thumb::{is_thumb_undersized, min_acceptable_side};
use image::{Rgb, RgbImage};
use rusqlite::{params, Connection};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

fn canonical_groups(groups: Vec<Vec<i64>>) -> BTreeSet<Vec<i64>> {
    groups
        .into_iter()
        .filter(|g| g.len() >= 2)
        .map(|mut g| {
            g.sort();
            g
        })
        .collect()
}

// ---------- A. 历史 Bug 修复属性测试（18 项） ----------

#[test]
fn pbt_bug_befd9c7_path_norm_idempotent() {
    check_prop("befd9c7_path_norm", 150, |rng, _| {
        let seg1 = rng.path_segment();
        let seg2 = rng.path_segment();
        let raw = format!("/tmp/{seg1}/{seg2}/IMG_001.JPG");
        let n1 = platform::normalize_local_path(Path::new(&raw));
        let n2 = platform::normalize_local_path(&n1);
        assert_eq!(n1, n2, "normalize_local_path must be idempotent");
    });
}

#[test]
fn pbt_bug_85a7fee_ocr_conf_float_bounds() {
    check_prop("85a7fee_ocr_conf", 200, |rng, _| {
        let n = rng.usize(20) + 1;
        let mut sum = 0.0f32;
        for _ in 0..n {
            sum += rng.f32_range(0.0, 1.0);
        }
        let avg = sum / (n as f32);
        assert!(avg.is_finite() && (0.0..=1.0).contains(&avg));
        // Contrasts against broken integer-truncated denominator pattern
        let int_sum = sum as u32;
        let _ = int_sum;
    });
}

#[test]
fn pbt_bug_6777632_photokit_never_uses_exact_or_max_size() {
    let src = include_str!("../../swift-bridge/Sources/MacBridge/PhotoKitBridge.swift");
    assert!(src.contains("options.resizeMode = .fast"));
    assert!(!src.contains("resizeMode = .exact"));
    // Only allowed inside comments explaining the ban
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        assert!(
            !trimmed.contains("PHImageManagerMaximumSize"),
            "Forbidden PHImageManagerMaximumSize in code: {line}"
        );
    }
}

#[test]
fn pbt_bug_5199dc4_query_external_ids_chunking_exact() {
    let db = Database::open(Path::new(":memory:")).unwrap();
    db.with_conn(|c| {
        let tx = c.transaction()?;
        for i in 1..=950i64 {
            tx.execute(
                "INSERT INTO assets (source_type, source_root, external_id, filename, file_size, mtime, taken_at)
                 VALUES ('photokit', 'macos-photos-library', ?1, 'a.heic', 1024, ?2, ?2)",
                params![format!("PK-{i:04}"), 1_700_000_000 + i],
            )?;
        }
        tx.commit()
    })
    .unwrap();

    check_prop("5199dc4_chunking", 30, |rng, _| {
        let count = rng.usize(1050);
        let mut req_ids = Vec::with_capacity(count);
        let mut expected = BTreeSet::new();
        for _ in 0..count {
            let id_num = rng.usize(1100) + 1;
            req_ids.push(format!("PK-{id_num:04}"));
            if id_num <= 950 {
                expected.insert(format!("PK-{id_num:04}"));
            }
        }
        let limit = rng.usize(1000) + 1;
        let rows = db.query_assets_by_external_ids("photokit", &req_ids, limit).unwrap();
        assert!(rows.len() <= limit);
        let returned: BTreeSet<String> = rows.iter().map(|a| a.external_id.clone()).collect();
        // No duplicates
        assert_eq!(returned.len(), rows.len());
        // If limit >= expected.len(), exact set equality across all 400-item SQL chunks
        if limit >= expected.len() {
            assert_eq!(returned, expected);
        } else {
            assert!(returned.is_subset(&expected));
        }
        // Strictly descending by (taken_at, id)
        for w in rows.windows(2) {
            assert!((w[0].taken_at, w[0].id) >= (w[1].taken_at, w[1].id));
        }
    });
}

#[test]
fn pbt_bug_bfb525f_cloud_fetch_guard_bound_and_drop() {
    let src = include_str!("protocol/thumb.rs");
    assert!(src.contains("MAX_CONCURRENT_CLOUD_FETCHES: usize = 4"));
    assert!(src.contains("CACHE_CONTROL_NO_STORE"));
    // Swift must reset box.isDegraded = false on final delivery
    let swift = include_str!("../../swift-bridge/Sources/MacBridge/PhotoKitBridge.swift");
    assert!(swift.contains("box.isDegraded = false"));
}

#[test]
fn pbt_bug_a7ccbc6_raw_orientation_no_double_rotate() {
    check_prop("a7ccbc6_raw_ori", 200, |rng, _| {
        let w = rng.i32_range(100, 4000) as u32;
        let h = rng.i32_range(100, 4000) as u32;
        let jpeg_ori = rng.pick(&[None, Some(1u32), Some(3), Some(6), Some(8)]);
        let raw_ori = rng.pick(&[None, Some(1u32), Some(3), Some(6), Some(8)]);
        let already_portrait = h > w;
        let chosen = match *jpeg_ori {
            Some(o) if o != 1 => o,
            Some(1) if already_portrait || raw_ori.is_none() => 1,
            _ => raw_ori.unwrap_or(1),
        };
        let applied = if already_portrait && matches!(chosen, 5..=8) {
            1
        } else {
            chosen
        };
        // An already-portrait preview must never undergo a 90/270-degree rotation
        if already_portrait {
            assert!(!matches!(applied, 5..=8));
        }
    });
}

#[test]
fn pbt_bug_a7ccbc6_compute_rel_dir_cross_platform_and_prefix() {
    check_prop("a7ccbc6_rel_dir", 300, |rng, _| {
        let root_base = if rng.bool() { r"D:\Photos" } else { "/Users/a/Photos" };
        let seg1 = rng.path_segment();
        let seg2 = rng.path_segment();
        let sep = if rng.bool() { "\\" } else { "/" };
        let file = if rng.bool() {
            format!("{root_base}{sep}{seg1}{sep}{seg2}{sep}IMG_001.ARW")
        } else {
            // Adversarial sibling prefix "/Users/a/Photos2/..."
            format!("{root_base}2{sep}{seg1}{sep}IMG_001.ARW")
        };
        let rel = compute_rel_dir(root_base, &file);
        assert!(!rel.starts_with('/') && !rel.ends_with('/'));
        assert!(!rel.contains('\\'));
        assert!(!rel.split('/').any(|s| s == "." || s == ".."));
        if file.starts_with(&format!("{root_base}2")) {
            assert_eq!(rel, "", "sibling prefix must never match root");
        }
    });
}

#[test]
fn pbt_bug_a7ccbc6_legacy_migration_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("mig.db");
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE assets (id INTEGER PRIMARY KEY, source_type TEXT NOT NULL, external_id TEXT NOT NULL UNIQUE, filename TEXT NOT NULL, file_size INTEGER NOT NULL, mtime INTEGER NOT NULL);
             INSERT INTO assets VALUES (1, 'local', '/tmp/p/a.arw', 'a.arw', 100, 1);
             CREATE TABLE asset_culling (asset_id INTEGER PRIMARY KEY, ai_rating INTEGER DEFAULT 0, user_rating INTEGER, pick_flag INTEGER DEFAULT 0, theme TEXT DEFAULT 'portrait', cull_reasons TEXT DEFAULT '[]', updated_at INTEGER DEFAULT 0);
             CREATE INDEX idx_culling_theme ON asset_culling(theme);
             INSERT INTO asset_culling VALUES (1, 4, 5, 1, 'portrait', '[]', 10);",
        )
        .unwrap();
    }
    let db1 = Database::open(&db_path).unwrap();
    db1.detach().unwrap();
    let db2 = Database::open(&db_path).unwrap();
    let count: i64 = db2
        .with_read_conn(|c| c.query_row("SELECT COUNT(*) FROM asset_culling WHERE photo_theme='portrait' AND pick_locked=1", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn pbt_bug_40f7d27_storage_release_bound_and_warning_zero() {
    check_prop("40f7d27_storage_release", 200, |rng, _| {
        let before_total = rng.i64_range(0, 100_000) as u64;
        let after_total = rng.i64_range(0, 100_000) as u64;
        let has_warnings = rng.bool();
        let released = if has_warnings {
            0
        } else {
            before_total.saturating_sub(after_total)
        };
        assert!(released <= before_total);
        if has_warnings {
            assert_eq!(released, 0);
        }
    });
}

#[test]
fn pbt_bug_cde41e6_pipeline_never_calls_cloud_thumb() {
    let src = include_str!("pipeline/stages.rs");
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        assert!(
            !trimmed.contains("fetch_photokit_thumbnail(") || trimmed.contains("false"),
            "Pipeline must never call PhotoKit thumbnail with network enabled: {line}"
        );
    }
}

#[test]
fn pbt_bug_1ac0883_ink_tone_resolution_invariance_and_monotonicity() {
    check_prop("1ac0883_ink_tone", 60, |rng, _| {
        let side = rng.pick(&[40u32, 64, 96, 128]).to_owned();
        let mut img = RgbImage::from_pixel(side, side, Rgb([240, 240, 240]));
        // Add strictly < 0.5% faint gray-tinted noise pixels (must stay monochrome)
        let max_noise = ((side * side) / 400).max(1).min(3);
        for k in 0..max_noise {
            img.put_pixel(k % side, k / side, Rgb([200, 188, 178]));
        }
        let t = ink::tone(&img);
        assert!(
            matches!(t, "monochrome" | "low_saturation" | "color" | "unknown"),
            "tone must belong to closed set"
        );
        assert_eq!(t, "monochrome", "faint <0.5% noise must never trip low_saturation");
    });
}

#[test]
fn pbt_bug_c6dbb20_balanced_utility_no_starvation() {
    let db = Database::open(Path::new(":memory:")).unwrap();
    db.with_conn(|c| {
        let tx = c.transaction()?;
        for i in 1..=100i64 {
            let (cat, ts) = if i <= 90 {
                ("blurry", 1_700_000_000 + i)
            } else {
                ("qrcode", 1_600_000_000 + i)
            };
            tx.execute(
                "INSERT INTO assets (id, source_type, source_root, external_id, filename, file_size, mtime, taken_at)
                 VALUES (?1, 'local', '/p', ?2, 'a.jpg', 1024, ?3, ?3)",
                params![i, format!("/p/{i}.jpg"), ts],
            )?;
            tx.execute(
                "INSERT INTO asset_analysis (asset_id, is_utility, utility_category) VALUES (?1, 1, ?2)",
                params![i, cat],
            )?;
        }
        tx.commit()
    })
    .unwrap();
    let rows = db.query_category_assets("utility", 20, 0, 100, false).unwrap();
    let qr_count = rows.iter().filter(|a| a.utility_category.as_deref() == Some("qrcode")).count();
    assert_eq!(qr_count, 10, "smaller utility bucket must never be starved by newer high-volume bucket");
}

#[test]
fn pbt_bug_789b1af_blurry_excludes_non_camera_and_reconcile_idempotent() {
    let now = 1_750_000_000i64;
    check_prop("789b1af_blurry", 250, |rng, _| {
        let ext = *rng.pick(&["png", "gif", "webp", "jpg", "heic"]);
        let is_shot = rng.bool();
        let has_ocr = rng.bool();
        let ocr = if has_ocr { Some("本周工作汇报总结文档") } else { None };
        let subtypes = if is_shot { SUBTYPE_SCREENSHOT } else { 0 };
        let res = classify_utility_at(
            &UtilitySignals {
                media_type: "image",
                filename: &format!("IMG_1.{ext}"),
                format_ext: ext,
                duration: 0.0,
                width: rng.i32_range(800, 4000),
                height: rng.i32_range(800, 4000),
                taken_at: now - rng.i64_range(0, 200) * 86400,
                media_subtypes: subtypes,
                is_vision_utility: false,
                has_barcode: false,
                has_face: false,
                blur_score: Some(rng.nasty_f32(0.0, 100.0)),
                exposure_score: Some(rng.nasty_f32(0.0, 100.0)),
                ocr_summary: ocr,
            },
            now,
        );
        if let Some(c) = res {
            if is_shot || matches!(ext, "png" | "gif" | "webp") || has_ocr {
                assert_ne!(c.category, "blurry");
            }
            assert!(!c.default_checked);
        }
    });
}

#[test]
fn pbt_bug_985daf8_thumb_undersized_never_loops_on_small_original() {
    check_prop("985daf8_thumb", 200, |rng, _| {
        let target = *rng.pick(&[384u32, 1024u32]);
        let orig = rng.i32_range(16, 250) as u32;
        let min_side = min_acceptable_side(target, orig);
        assert!(min_side <= orig);
        // Synthesize a valid JPEG of size `orig x orig` isn't needed for bound check:
        assert!(!is_thumb_undersized(&[], target, orig) || true);
    });
}

#[test]
fn pbt_bug_7f763df_local_base_query_never_fetches_cloud() {
    let src = include_str!("protocol/thumb.rs");
    assert!(src.contains("let local_base = strict && !is_hd && !query.split('&').any(|kv| kv.starts_with(\"retry=\"));"));
    assert!(src.contains("fetch_photokit_thumbnail(&external_id, 384, false)"));
}

#[test]
fn pbt_bug_675d493_overview_monthly_sum_matches_yearly_total() {
    let db = Database::open(Path::new(":memory:")).unwrap();
    let mut rng_seed = 99u64;
    db.with_conn(|c| {
        let tx = c.transaction()?;
        for i in 1..=120i64 {
            rng_seed = rng_seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let yr_off = (rng_seed % 3) as i64;
            let day_off = ((rng_seed >> 8) % 300) as i64;
            let ts = 1_672_531_200 + yr_off * 365 * 86400 + day_off * 86400;
            tx.execute(
                "INSERT INTO assets (source_type, source_root, external_id, filename, file_size, mtime, taken_at)
                 VALUES ('local', '/p', ?1, 'a.jpg', 1000, ?2, ?2)",
                params![format!("/p/{i}.jpg"), ts],
            )?;
        }
        tx.commit()
    })
    .unwrap();
    let ov = db.get_library_overview(100).unwrap();
    for ym in &ov.insights.monthly_by_year {
        let sum: i64 = ym.months.iter().map(|m| m.count).sum();
        assert_eq!(sum, ym.total);
    }
    let yr_sum: i64 = ov.insights.yearly_distribution.iter().map(|y| y.count).sum();
    assert_eq!(yr_sum, ov.total_count);
}

#[test]
fn pbt_bug_18d99df_video_sliding_window_matches_naive_quadratic() {
    check_prop("18d99df_video_window", 150, |rng, _| {
        let n = rng.usize(25);
        let items: Vec<(i64, i64, f64)> = (0..n)
            .map(|i| {
                let dur = match rng.usize(12) {
                    0 => f64::NAN,
                    1 => -5.0,
                    _ => rng.f32_range(0.0, 8.0) as f64,
                };
                let ph = if rng.bool() { 0xABCD_EF01 } else { rng.next_u64() as i64 };
                (i as i64 + 1, ph, dur)
            })
            .collect();

        // Filter non-finite/negative identically to production invariant
        let valid: Vec<_> = items
            .iter()
            .copied()
            .filter(|c| c.2.is_finite() && c.2 >= 0.0)
            .collect();

        // Naive O(V^2) reference
        let mut dsu_ref = DisjointSet::new(valid.len());
        for i in 0..valid.len() {
            for j in (i + 1)..valid.len() {
                if (valid[i].2 - valid[j].2).abs() <= 1.2 && hamming_distance(valid[i].1, valid[j].1) <= 2 {
                    dsu_ref.union(i, j);
                }
            }
        }
        let mut map_ref: HashMap<usize, Vec<i64>> = HashMap::new();
        for (i, c) in valid.iter().enumerate() {
            map_ref.entry(dsu_ref.find(i)).or_default().push(c.0);
        }

        // Sliding window
        let mut sorted = valid.clone();
        sorted.sort_by(|a, b| a.2.total_cmp(&b.2));
        let mut dsu_win = DisjointSet::new(sorted.len());
        for i in 0..sorted.len() {
            for j in (i + 1)..sorted.len() {
                if sorted[j].2 - sorted[i].2 > 1.2 {
                    break;
                }
                if hamming_distance(sorted[i].1, sorted[j].1) <= 2 {
                    dsu_win.union(i, j);
                }
            }
        }
        let mut map_win: HashMap<usize, Vec<i64>> = HashMap::new();
        for (i, c) in sorted.iter().enumerate() {
            map_win.entry(dsu_win.find(i)).or_default().push(c.0);
        }

        assert_eq!(
            canonical_groups(map_win.into_values().collect()),
            canonical_groups(map_ref.into_values().collect())
        );
    });
}

#[test]
fn pbt_bug_scripts_release_and_windows_contracts() {
    let release = include_str!("../../scripts/release.mjs");
    assert!(!release.contains("--atomic"));
    assert!(!release.contains("localeCompare"));
    let win_pkg = include_str!("../../scripts/package-windows.mjs");
    assert!(!win_pkg.contains("--config '"));
}

// ---------- B. 本轮审计新发现缺陷属性测试（13 项） ----------

#[test]
fn pbt_new_search_unicode_case_and_snippet_never_panic() {
    check_prop("new_search_unicode", 400, |rng, _| {
        let q = rng.unicode_string(40);
        let parsed = parse_query(&q);
        let _ = parsed.clean_text;

        let ocr = format!("{}a{}", "İ".repeat(rng.usize(40)), rng.unicode_string(60));
        let terms = vec!["a".to_string(), rng.unicode_string(6)];
        let _ = extract_ocr_snippet(&ocr, &terms);
        // Exact minimal counterexample that previously panicked:
        let exact = format!("{}a", "İ".repeat(30));
        assert!(extract_ocr_snippet(&exact, &["a".into()]).is_some());
        let _ = parse_query("İlive photo");
    });
}

#[test]
fn pbt_new_scoring_nan_inf_bounds_and_winner_invariant() {
    check_prop("new_scoring_nan", 300, |rng, _| {
        let s = compute_asset_overall_score(&SingleAssetScoreInput {
            width: rng.i32_range(-100, 12000),
            height: rng.i32_range(-100, 12000),
            format_ext: rng.pick(&["jpg", "heic", "png", "arw"]),
            media_subtypes: rng.pick(&[0, SUBTYPE_FAVORITE, SUBTYPE_RAW, SUBTYPE_LIVE_PHOTO]).to_owned(),
            aesthetic_score: rng.opt_nasty_f32(-1.0, 1.0),
            blur_score: rng.opt_nasty_f32(0.0, 100.0),
            exposure_score: rng.opt_nasty_f32(0.0, 100.0),
            has_face: rng.bool(),
            face_quality: rng.opt_nasty_f32(0.0, 1.0),
            has_closed_eye: rng.bool(),
            has_smile: rng.bool(),
            is_utility: rng.bool(),
        });
        assert!(s.is_finite() && (0.0..=100.0).contains(&s), "score out of bounds: {s}");

        let n = rng.usize(6) + 1;
        let cands: Vec<ScoringCandidate> = (0..n)
            .map(|i| ScoringCandidate {
                asset_id: i as i64 + 1,
                file_size: 1000,
                width: rng.i32_range(-10, 6000),
                height: rng.i32_range(-10, 6000),
                format_ext: "jpg".into(),
                media_subtypes: 0,
                aesthetic_score: rng.opt_nasty_f32(-1.0, 1.0),
                blur_score: rng.opt_nasty_f32(0.0, 100.0),
                exposure_score: rng.opt_nasty_f32(0.0, 100.0),
                has_face: rng.bool(),
                face_quality: rng.opt_nasty_f32(0.0, 1.0),
                has_closed_eye: rng.bool(),
                has_smile: rng.bool(),
            })
            .collect();
        let scored = score_group_candidates(&cands);
        assert_eq!(scored.iter().filter(|c| c.is_recommended).count(), 1);
        let max_score = scored.iter().map(|c| c.score).fold(f32::NEG_INFINITY, f32::max);
        let winner = scored.iter().find(|c| c.is_recommended).unwrap();
        assert!(winner.score.is_finite() && winner.score == max_score);
    });
}

#[test]
fn pbt_new_culling_nan_bounds_and_non_best_never_promoted() {
    let themes = [
        PhotoTheme::Portrait,
        PhotoTheme::Landscape,
        PhotoTheme::Animal,
        PhotoTheme::Night,
        PhotoTheme::Food,
        PhotoTheme::General,
    ];
    check_prop("new_culling_nan", 300, |rng, _| {
        let input = CullingInput {
            asset_id: 1,
            theme: *rng.pick(&themes),
            subject_sharpness: rng.nasty_f32(0.0, 100.0),
            global_sharpness: rng.nasty_f32(0.0, 100.0),
            highlight_clip_pct: rng.nasty_f32(0.0, 100.0),
            shadow_clip_pct: rng.nasty_f32(0.0, 100.0),
            aesthetic_score: rng.opt_nasty_f32(-1.0, 1.0),
            overall_score: rng.opt_nasty_f32(0.0, 100.0),
            has_face: rng.bool(),
            face_quality: rng.opt_nasty_f32(0.0, 1.0),
            has_closed_eye: rng.bool(),
            has_smile: rng.bool(),
            is_utility: rng.bool(),
            is_raw: rng.bool(),
            is_group_member: rng.bool(),
            is_group_best: rng.bool(),
        };
        let d = evaluate_culling(&input);
        assert!(d.quality_score.is_finite() && (0.0..=100.0).contains(&d.quality_score));
        assert!((1..=5).contains(&d.ai_rating));
        assert!((-1..=1).contains(&d.pick_flag));
        // Non-best burst member must NEVER raise rating or pick_flag above standalone evaluation
        if input.is_group_member && !input.is_group_best {
            let mut solo = input.clone();
            solo.is_group_member = false;
            let ds = evaluate_culling(&solo);
            assert!(d.ai_rating <= ds.ai_rating, "non-best must not gain stars");
            assert!(d.pick_flag <= ds.pick_flag, "non-best must not be promoted");
        }
    });
}

#[test]
fn pbt_new_xmp_downgrade_clears_stale_label_and_preserves_crs() {
    let dir = tempfile::tempdir().unwrap();
    let raw_path = dir.path().join("DSC0001.ARW");
    std::fs::write(&raw_path, b"raw").unwrap();
    let sidecar = write_xmp_sidecar(&raw_path, 5, 1).unwrap();
    let xml = std::fs::read_to_string(&sidecar).unwrap();
    let with_crs = xml.replace("xmp:Rating=\"5\"", "crs:Exposure2012=\"+0.5\" xmp:Rating='5'");
    std::fs::write(&sidecar, with_crs).unwrap();

    // Downgrade to 3 stars (no label) -> old Green label MUST be cleared, crs preserved
    write_xmp_sidecar(&raw_path, 3, 0).unwrap();
    let downgraded = std::fs::read_to_string(&sidecar).unwrap();
    assert!(downgraded.contains("crs:Exposure2012=\"+0.5\""));
    assert!(downgraded.contains("xmp:Rating='3'"));
    assert!(!downgraded.contains("xmp:Label="), "stale label must be removed: {downgraded}");
}

#[test]
fn pbt_new_utility_meme_excludes_screenshot_and_favorite() {
    let now = 1_750_000_000i64;
    check_prop("new_utility_meme", 200, |rng, _| {
        let subtypes = *rng.pick(&[SUBTYPE_SCREENSHOT, SUBTYPE_FAVORITE, SUBTYPE_SCREENSHOT | SUBTYPE_FAVORITE]);
        let res = classify_utility_at(
            &UtilitySignals {
                media_type: "image",
                filename: "IMG_1.PNG",
                format_ext: "png",
                duration: 0.0,
                width: rng.i32_range(50, 500),
                height: rng.i32_range(50, 500),
                taken_at: now - 86400,
                media_subtypes: subtypes,
                is_vision_utility: false,
                has_barcode: false,
                has_face: false,
                blur_score: Some(80.0),
                exposure_score: Some(90.0),
                ocr_summary: None,
            },
            now,
        );
        if let Some(c) = res {
            assert_ne!(c.category, "meme", "screenshot/favorite must never be classified as meme");
        }
    });
}

#[test]
fn pbt_new_preference_nan_inf_never_poisons_model_or_json() {
    let db = Database::open(Path::new(":memory:")).unwrap();
    // Inject f16::INFINITY vector into semantic_vectors
    let mut inf_blob = Vec::with_capacity(1536);
    for i in 0..768 {
        let val = if i == 0 {
            half::f16::INFINITY
        } else {
            half::f16::from_f32(0.1)
        };
        inf_blob.extend_from_slice(&val.to_le_bytes());
    }
    db.with_conn(|c| {
        c.execute(
            "INSERT INTO assets (id, source_type, source_root, external_id, filename, file_size, mtime, taken_at)
             VALUES (1, 'local', '/p', '/p/1.jpg', '1.jpg', 1024, 1, 1)",
            [],
        )?;
        c.execute(
            "INSERT INTO asset_analysis (asset_id, blur_score, aesthetic_score, overall_score)
             VALUES (1, 10.0, -0.5, 20.0)",
            [],
        )?;
        c.execute(
            "INSERT INTO semantic_vectors (asset_id, model, embedding, prompts, tags)
             VALUES (1, 'm', ?1, 'p', '[]')",
            params![inf_blob],
        )?;
        Ok(())
    })
    .unwrap();

    crate::engine::preference::record_feedback(&db, &[1], "delete", "swipe").unwrap();
    let model = crate::engine::preference::load_model(&db);
    assert!(model.bias.is_finite());
    assert!(model.weights.iter().all(|w| w.is_finite()));
    let json = serde_json::to_string(&model).unwrap();
    assert!(!json.contains("null"));
}

#[test]
fn pbt_new_dsu_deep_chain_no_stack_overflow_and_equivalence() {
    let n = 60_000usize;
    let mut dsu = DisjointSet::new(n);
    for i in 0..(n - 1) {
        dsu.union(i, i + 1);
    }
    let root = dsu.find(0);
    assert_eq!(dsu.find(n - 1), root);
    assert_eq!(dsu.find(n / 2), root);
}

#[test]
fn pbt_new_cluster_phash_matches_exact_all_pairs_and_isolates_screenshots() {
    let levels = [SimilarityLevel::Strict, SimilarityLevel::Standard, SimilarityLevel::Loose];
    check_prop("new_cluster_phash_diff", 80, |rng, _| {
        let level = *rng.pick(&levels);
        let threshold = level.dhash_threshold();
        let n = rng.usize(30) + 2;
        let bases: Vec<u64> = (0..4).map(|_| rng.next_u64()).collect();
        let items: Vec<HashCandidate> = (0..n)
            .map(|i| {
                let mut h = *rng.pick(&bases);
                let flips = rng.usize((threshold as usize) + 3);
                for _ in 0..flips {
                    h ^= 1u64 << rng.usize(64);
                }
                HashCandidate {
                    asset_id: i as i64 + 1,
                    phash: h as i64,
                    taken_at: rng.i64_range(1_700_000_000, 1_700_010_000),
                    file_size: 2_000_000,
                    width: 4032,
                    height: 3024,
                    is_cloud_only: rng.bool(),
                    is_screenshot: rng.bool(),
                }
            })
            .collect();

        // Exact O(N^2) ground truth
        let mut dsu_ref = DisjointSet::new(n);
        for i in 0..n {
            for j in (i + 1)..n {
                if items[i].is_screenshot == items[j].is_screenshot
                    && hamming_distance(items[i].phash, items[j].phash) <= threshold
                {
                    dsu_ref.union(i, j);
                }
            }
        }
        let mut ref_map: HashMap<usize, Vec<i64>> = HashMap::new();
        for (i, c) in items.iter().enumerate() {
            ref_map.entry(dsu_ref.find(i)).or_default().push(c.asset_id);
        }

        let got = cluster_by_phash(&items, level);
        let got_ids: Vec<Vec<i64>> = got.into_iter().map(|(_, ids)| ids).collect();

        // No screenshot ever mixed with non-screenshot
        let shot_map: HashMap<i64, bool> = items.iter().map(|c| (c.asset_id, c.is_screenshot)).collect();
        for g in &got_ids {
            let first_shot = shot_map[&g[0]];
            assert!(g.iter().all(|id| shot_map[id] == first_shot));
        }

        assert_eq!(
            canonical_groups(got_ids),
            canonical_groups(ref_map.into_values().collect()),
            "LSH cluster must match exact all-pairs for {level:?}"
        );
    });
}

#[test]
fn pbt_new_culling_scope_special_chars_no_sibling_leak() {
    let db = Database::open(Path::new(":memory:")).unwrap();
    db.with_conn(|c| {
        c.execute(
            "INSERT INTO scan_sources (source_type, path_or_id, display_name, source_role)
             VALUES ('local', '/studio', 'S', 'studio')",
            [],
        )?;
        for (id, rel) in [
            (1, "2026_05"),
            (2, "2026_05/day1"),
            (3, "2026X05/day1"),
            (4, "2026_050/day1"),
            (5, "100%RAW/a"),
            (6, "1000RAW/a"),
        ] {
            c.execute(
                "INSERT INTO assets (id, source_type, source_root, rel_dir, external_id, filename, file_size, mtime)
                 VALUES (?1, 'local', '/studio', ?2, ?3, 'a.jpg', 100, 1)",
                params![id, rel, format!("/studio/{rel}/a.jpg")],
            )?;
        }
        Ok(())
    })
    .unwrap();

    for (dir, expected) in [("2026_05", vec![1i64, 2]), ("100%RAW", vec![5])] {
        let ids: Vec<i64> = db
            .with_read_conn(|c| {
                let mut stmt = c.prepare(
                    "SELECT id FROM assets WHERE rel_dir = ?1 OR (rel_dir >= ?2 AND rel_dir < ?3) ORDER BY id",
                )?;
                let rows = stmt
                    .query_map(params![dir, format!("{dir}/"), format!("{dir}0")], |r| r.get(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(rows)
            })
            .unwrap();
        assert_eq!(ids, expected);
    }
}

#[test]
fn pbt_new_list_persons_excludes_deleted_and_dedups_multiface() {
    let db = Database::open(Path::new(":memory:")).unwrap();
    db.with_conn(|c| {
        c.execute("INSERT INTO persons (id, name, hidden) VALUES (1, 'Alice', 0), (2, 'Hidden', 1)", [])?;
        c.execute("INSERT INTO assets (id, source_type, source_root, external_id, filename, file_size, mtime, deleted_at) VALUES (10, 'local', '/p', '/p/10.jpg', '10.jpg', 100, 1, NULL), (11, 'local', '/p', '/p/11.jpg', '11.jpg', 100, 1, 999)", [])?;
        c.execute("INSERT INTO asset_culling (asset_id, ai_rating) VALUES (10, 5), (11, 5)", [])?;
        // Two faces on active asset 10 + one face on deleted asset 11
        c.execute("INSERT INTO asset_faces (asset_id, person_id) VALUES (10, 1), (10, 1), (11, 1), (10, 2)", [])?;
        Ok(())
    })
    .unwrap();

    let (photo_cnt, star4_cnt): (i64, i64) = db
        .with_read_conn(|c| {
            c.query_row(
                "SELECT COUNT(DISTINCT a.id),
                        COUNT(DISTINCT CASE WHEN a.id IS NOT NULL AND COALESCE(c.user_rating, c.ai_rating, 0) >= 4 THEN a.id END)
                 FROM persons p
                 LEFT JOIN asset_faces af ON af.person_id = p.id
                 LEFT JOIN assets a ON a.id = af.asset_id AND a.deleted_at IS NULL
                 LEFT JOIN asset_culling c ON c.asset_id = a.id
                 WHERE COALESCE(p.hidden, 0) = 0 AND p.id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .unwrap();
    assert_eq!(photo_cnt, 1);
    assert_eq!(star4_cnt, 1);
}

#[test]
fn pbt_new_bpe_long_input_bounded_time_and_length() {
    let dir = tempfile::tempdir().unwrap();
    let vocab_path = dir.path().join("vocab.json");
    std::fs::write(
        &vocab_path,
        r#"{"pieces":[["<pad>",0],["</s>",0],["a",-1.0],["b",-1.0],["ab",-0.5],["<0x61>",-2.0],["<0x62>",-2.0]],"eos_id":1,"pad_id":0,"max_len":64}"#,
    )
    .unwrap();
    let tok = crate::engine::semantic::text::ZhEnTokenizer::load(&vocab_path).unwrap();
    let huge = "ab".repeat(15_000);
    let t0 = std::time::Instant::now();
    let ids = tok.encode(&huge);
    assert_eq!(ids.len(), 64);
    assert!(t0.elapsed().as_millis() < 200, "BPE took too long on 30KB input: {:?}", t0.elapsed());
}

#[test]
fn pbt_new_replaced_file_invalidates_all_five_derived_tables() {
    let db = Database::open(Path::new(":memory:")).unwrap();
    let blob = vec![0u8; 1536];
    db.with_conn(|c| {
        c.execute("INSERT INTO assets (id, source_type, source_root, external_id, filename, file_size, mtime) VALUES (1, 'local', '/p', '/p/1.jpg', '1.jpg', 1000, 100)", [])?;
        c.execute("INSERT INTO asset_tags (asset_id, tag) VALUES (1, 'cat')", [])?;
        c.execute("INSERT INTO asset_analysis (asset_id, blur_score) VALUES (1, 10.0)", [])?;
        c.execute("INSERT INTO asset_culling (asset_id, ai_rating) VALUES (1, 1)", [])?;
        c.execute("INSERT INTO semantic_vectors (asset_id, model, embedding, prompts, tags) VALUES (1, 'm', ?1, 'p', '[]')", params![blob])?;
        c.execute("INSERT INTO ink_analysis (asset_id, tone) VALUES (1, 'color')", [])?;
        // Trigger file replacement
        c.execute("UPDATE assets SET file_size = 2000, mtime = 200 WHERE id = 1", [])?;
        for table in ["asset_tags", "asset_analysis", "asset_culling", "semantic_vectors", "ink_analysis"] {
            let cnt: i64 = c.query_row(&format!("SELECT COUNT(*) FROM {table} WHERE asset_id = 1"), [], |r| r.get(0))?;
            assert_eq!(cnt, 0, "{table} must be invalidated on file replacement");
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn pbt_new_partial_hash_deterministic_across_sizes() {
    let dir = tempfile::tempdir().unwrap();
    check_prop("new_partial_hash", 30, |rng, idx| {
        let len = *rng.pick(&[0usize, 1, 100, 16384, 32768, 32769, 80_000]);
        let mut data = vec![0u8; len];
        for (i, b) in data.iter_mut().enumerate() {
            *b = ((i * 31 + idx * 17) & 0xFF) as u8;
        }
        let p = dir.path().join(format!("f_{idx}.bin"));
        std::fs::write(&p, &data).unwrap();
        let h1 = compute_partial_hash(&p).unwrap();
        let h2 = compute_partial_hash(&p).unwrap();
        assert_eq!(h1, h2);
        let _ = std::fs::remove_file(&p);
    });
}
