use half::f16;
use image::{DynamicImage, Rgb, RgbImage};
use kurobox_lib::db::repository::MediaAssetDto;
use kurobox_lib::db::Database;
use kurobox_lib::engine::cluster::{cluster_by_phash, HashCandidate, SimilarityLevel};
use kurobox_lib::engine::culling::analyze_optical_metrics;
use kurobox_lib::engine::dedup::{compute_dhash_64, compute_quality_metrics};
use kurobox_lib::engine::preference::build_smart_swipe_deck;
use kurobox_lib::engine::search::{hybrid_search, SearchRequest};
use kurobox_lib::engine::semantic::graph::{build_overview_graph, build_topic_graph};
use kurobox_lib::platform::raw_preview::extract_raw_preview_jpeg;
use kurobox_lib::state::AppState;
use std::time::Instant;

struct Rng(u64);
impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

fn make_unit_f16_blob(rng: &mut Rng, dim: usize) -> Vec<u8> {
    let mut v = vec![0.0f32; dim];
    for x in &mut v {
        *x = ((rng.next_u64() & 0xFFFF) as f32 / 32768.0) - 1.0;
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
    v.into_iter()
        .flat_map(|x| f16::from_f32(x / norm).to_le_bytes())
        .collect()
}

fn make_unit_f32_blob(rng: &mut Rng, dim: usize) -> Vec<u8> {
    let mut v = vec![0.0f32; dim];
    for x in &mut v {
        *x = ((rng.next_u64() & 0xFFFF) as f32 / 32768.0) - 1.0;
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
    v.into_iter()
        .flat_map(|x| (x / norm).to_le_bytes())
        .collect()
}

fn make_test_state() -> (tempfile::TempDir, AppState) {
    let tmp = tempfile::tempdir().unwrap();
    let db = Database::open(&tmp.path().join("bench.db")).unwrap();
    let state = AppState::new(db, tmp.path().join("thumbs"));
    (tmp, state)
}

#[test]
#[ignore]
fn bench_all_hot_paths() {
    let mut rng = Rng(42);
    println!("=== KUROBOX PERF BENCH ===");

    // 1. cluster_by_phash with 5,000 same-timestamp items (O(N^2) stress)
    {
        let items: Vec<HashCandidate> = (0..5_000)
            .map(|i| HashCandidate {
                asset_id: i,
                phash: rng.next_u64() as i64,
                taken_at: 1_700_000_000, // all identical timestamp!
                file_size: 2_000_000 + (i % 500),
                width: 4032,
                height: 3024,
                is_cloud_only: false,
                is_screenshot: (i % 10) == 0,
            })
            .collect();
        let t0 = Instant::now();
        let groups = cluster_by_phash(&items, SimilarityLevel::Standard);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "BENCH cluster_phash_same_ts_5k: {:.2} ms (groups={})",
            ms,
            groups.len()
        );
    }

    // 2. Stage 2 image metrics (500 x 384x384 images)
    {
        let mut img = RgbImage::new(384, 384);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let v = (((x * 13 + y * 7) ^ (x.wrapping_mul(y))) & 0xFF) as u8;
            *p = Rgb([v, v.wrapping_add(37), v.wrapping_add(91)]);
        }
        let dyn_img = DynamicImage::ImageRgb8(img);
        let t0 = Instant::now();
        let mut sink = 0u64;
        for _ in 0..500 {
            let h = compute_dhash_64(&dyn_img);
            let (b, e) = compute_quality_metrics(&dyn_img);
            let opt = analyze_optical_metrics(&dyn_img);
            sink ^= (h as u64)
                .wrapping_add(b as u64)
                .wrapping_add(e as u64)
                .wrapping_add(opt.subject_sharpness as u64);
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("BENCH stage2_and_culling_metrics_500: {:.2} ms (sink={})", ms, sink);
    }

    // 3. RAW preview extraction from 32 MiB simulated TIFF/ARW with embedded JPEG
    {
        let tmp = tempfile::tempdir().unwrap();
        let raw_path = tmp.path().join("mock_32mb.arw");
        let mut jpeg_buf = Vec::new();
        let small = DynamicImage::ImageRgb8(RgbImage::from_fn(320, 240, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
        }));
        small
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg_buf),
                image::ImageFormat::Jpeg,
            )
            .unwrap();

        let total_size = 32 * 1024 * 1024usize;
        let mut raw_bytes = vec![0u8; total_size];
        // Little-endian TIFF header + IFD0 with JPEGInterchangeFormat (0x0201) and Length (0x0202)
        raw_bytes[0..2].copy_from_slice(b"II");
        raw_bytes[2..4].copy_from_slice(&42u16.to_le_bytes());
        raw_bytes[4..8].copy_from_slice(&8u32.to_le_bytes());
        // IFD0 at offset 8 with 2 entries
        raw_bytes[8..10].copy_from_slice(&2u16.to_le_bytes());
        let jpeg_offset = 24 * 1024 * 1024u32;
        let jpeg_len = jpeg_buf.len() as u32;
        // Entry 0: tag 0x0201, type LONG(4), count 1, value jpeg_offset
        raw_bytes[10..12].copy_from_slice(&0x0201u16.to_le_bytes());
        raw_bytes[12..14].copy_from_slice(&4u16.to_le_bytes());
        raw_bytes[14..18].copy_from_slice(&1u32.to_le_bytes());
        raw_bytes[18..22].copy_from_slice(&jpeg_offset.to_le_bytes());
        // Entry 1: tag 0x0202, type LONG(4), count 1, value jpeg_len
        raw_bytes[22..24].copy_from_slice(&0x0202u16.to_le_bytes());
        raw_bytes[24..26].copy_from_slice(&4u16.to_le_bytes());
        raw_bytes[26..30].copy_from_slice(&1u32.to_le_bytes());
        raw_bytes[30..34].copy_from_slice(&jpeg_len.to_le_bytes());
        // Next IFD = 0
        raw_bytes[34..38].copy_from_slice(&0u32.to_le_bytes());
        raw_bytes[jpeg_offset as usize..jpeg_offset as usize + jpeg_buf.len()]
            .copy_from_slice(&jpeg_buf);
        std::fs::write(&raw_path, &raw_bytes).unwrap();

        let t0 = Instant::now();
        let mut total_out = 0usize;
        for _ in 0..10 {
            let out = extract_raw_preview_jpeg(&raw_path, 640).unwrap();
            total_out += out.len();
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "BENCH raw_preview_32mb_x10: {:.2} ms (bytes={})",
            ms, total_out
        );
    }

    // 4. SQLite heavy benchmark (20,000 assets, 5,000 group rows, 10,000 semantic vectors, 2,000 feedback rows)
    let (_tmp, state) = make_test_state();
    let sample_tags = [
        "cat", "dog", "food", "portrait", "scenery", "night", "street", "flower", "car", "chat",
    ];
    let dense_zero = vec![0u8; 18 * 4];
    let mut vec_blobs_f16: Vec<Vec<u8>> = (0..64)
        .map(|_| make_unit_f16_blob(&mut rng, 768))
        .collect();
    let _vec_blobs_f32: Vec<Vec<u8>> = (0..16)
        .map(|_| make_unit_f32_blob(&mut rng, 768))
        .collect();

    // Seed 20,000 assets
    state
        .db
        .with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO assets (source_type, source_root, rel_dir, external_id, filename, format_ext, media_type, is_cloud_only, file_size, duration, mtime, taken_at, width, height, media_subtypes, scan_stage, reviewed)
                     VALUES ('local', '/photos', ?1, ?2, ?3, 'jpg', 'image', 0, ?4, 0, ?5, ?5, 4032, 3024, ?6, 3, 0)",
                )?;
                for i in 1..=20_000i64 {
                    let dir = format!("2025/d{}", i % 20);
                    let ext_id = format!("/photos/{dir}/IMG_{i:05}.jpg");
                    let fname = format!("IMG_{i:05}.jpg");
                    let size = 1_500_000 + (i % 4000) * 512;
                    let ts = 1_700_000_000 + i * 3600;
                    let subtype = if i % 10 == 0 { 2 } else { 0 };
                    stmt.execute((dir, ext_id, fname, size, ts, subtype))?;
                }
            }
            tx.commit()
        })
        .unwrap();

    // Measure asset_analysis insert with FTS5 triggers (5,000 non-OCR rows)
    {
        let t0 = Instant::now();
        state
            .db
            .with_conn(|conn| {
                let tx = conn.transaction()?;
                {
                    let mut stmt = tx.prepare_cached(
                        "INSERT INTO asset_analysis (asset_id, blur_score, exposure_score, overall_score, aesthetic_score, is_utility, utility_category, ocr_status, ocr_text)
                         VALUES (?1, 65.0, 80.0, 72.0, 0.35, ?2, ?3, ?4, ?5)",
                    )?;
                    for i in 1..=5_000i64 {
                        let is_util = if i % 8 == 0 { 1 } else { 0 };
                        let cat = if is_util == 1 {
                            Some(match i % 3 {
                                0 => "blurry",
                                1 => "old_screenshot",
                                _ => "document",
                            })
                        } else {
                            None
                        };
                        // 0 OCR text (mimics Stage 2 write!)
                        stmt.execute((i, is_util, cat, 0, Option::<&str>::None))?;
                    }
                }
                tx.commit()
            })
            .unwrap();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("BENCH fts_trigger_insert_5k_no_ocr: {:.2} ms", ms);
    }

    // Add 2,000 OCR rows (10% of 20k) for search bench
    state
        .db
        .with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO asset_analysis (asset_id, blur_score, exposure_score, overall_score, ocr_status, ocr_text)
                     VALUES (?1, 70.0, 80.0, 75.0, 1, ?2)",
                )?;
                for i in 5_001..=7_000i64 {
                    let txt = if i % 5 == 0 {
                        "发票报销金额 2025 年 12 月"
                    } else {
                        "普通文档内容记录示例文字"
                    };
                    stmt.execute((i, txt))?;
                }
            }
            tx.commit()
        })
        .unwrap();

    // Seed 5,000 asset_groups rows
    state
        .db
        .with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO asset_groups (group_id, asset_id, group_type, best_score, is_recommended, reason_tags)
                     VALUES (?1, ?2, 'similar', 80.0, ?3, '[]')",
                )?;
                for i in 1..=5_000i64 {
                    stmt.execute((i / 3 + 1, i, if i % 3 == 0 { 1 } else { 0 }))?;
                }
            }
            tx.commit()
        })
        .unwrap();

    // Seed 10,000 semantic_vectors & asset_tags
    state
        .db
        .with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut v_stmt = tx.prepare_cached(
                    "INSERT INTO semantic_vectors (asset_id, model, embedding, prompts, tags)
                     VALUES (?1, '29d54f0126e84c6dd21cd20126fdd0e5e6c226dc', ?2, 'p', ?3)",
                )?;
                let mut t_stmt = tx.prepare_cached(
                    "INSERT OR IGNORE INTO asset_tags (asset_id, tag) VALUES (?1, ?2)",
                )?;
                for i in 1..=10_000i64 {
                    let t1 = sample_tags[(i as usize) % sample_tags.len()];
                    let t2 = sample_tags[(i as usize + 3) % sample_tags.len()];
                    let tags_json = format!("[\"{t1}\",\"{t2}\"]");
                    let blob = &vec_blobs_f16[(i as usize) % vec_blobs_f16.len()];
                    v_stmt.execute((i, blob, tags_json))?;
                    t_stmt.execute((i, t1))?;
                    t_stmt.execute((i, t2))?;
                }
            }
            tx.commit()
        })
        .unwrap();

    // Seed 2,000 preference_feedback rows
    state
        .db
        .with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO preference_feedback (asset_id, action, source_view, dense_features, sparse_labels, vec_space, vec_blob, created_at)
                     VALUES (?1, ?2, 'swipe', ?3, '[]', 'siglip2', ?4, ?5)",
                )?;
                for i in 1..=2_000i64 {
                    let action = if i % 3 == 0 { "delete" } else { "keep" };
                    let blob = &vec_blobs_f16[(i as usize) % vec_blobs_f16.len()];
                    stmt.execute((i, action, &dense_zero, blob, 1_700_000_000 + i * 100))?;
                }
            }
            tx.commit()
        })
        .unwrap();
    vec_blobs_f16.clear();

    // 4a. load_images_for_vision_scoring(600)
    {
        let t0 = Instant::now();
        let rows = state.db.load_images_for_vision_scoring(600).unwrap();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("BENCH load_images_for_vision_scoring_600: {:.2} ms (rows={})", ms, rows.len());
    }

    // 4b. get_library_overview (cold + warm)
    {
        let t0 = Instant::now();
        let ov1 = state.db.get_library_overview(100).unwrap();
        let cold_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = Instant::now();
        let _ov2 = state.db.get_library_overview(100).unwrap();
        let warm_ms = t1.elapsed().as_secs_f64() * 1000.0;
        println!(
            "BENCH library_overview_20k: cold={:.2} ms warm={:.2} ms (total={})",
            cold_ms, warm_ms, ov1.total_count
        );
    }

    // 4c. build_smart_swipe_deck (1,500 candidates x 2,000 feedback pool x 768 dim)
    {
        let t0 = Instant::now();
        let deck: Vec<MediaAssetDto> = build_smart_swipe_deck(&state.db, 30, None).unwrap();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("BENCH smart_swipe_deck_20k_x_2k: {:.2} ms (deck={})", ms, deck.len());
    }

    // 4d. semantic graph overview + topic
    {
        let t0 = Instant::now();
        let g1 = build_overview_graph(&state, Some(2), Some(64), None).unwrap();
        let ms1 = t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = Instant::now();
        let g2 = build_topic_graph(&state, "cat", Some(48), None, None).unwrap();
        let ms2 = t1.elapsed().as_secs_f64() * 1000.0;
        println!(
            "BENCH semantic_graph_10k: overview={:.2} ms ({} nodes) topic={:.2} ms ({} nodes)",
            ms1,
            g1.nodes.len(),
            ms2,
            g2.nodes.len()
        );
    }

    // 4e. short CJK search (2 chars: "发票")
    {
        let t0 = Instant::now();
        let resp = hybrid_search(
            &state,
            &SearchRequest {
                query: "发票".into(),
                mode: "ocr".into(),
                limit: Some(120),
                media_type: None,
                source_root: None,
            },
        )
        .unwrap();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "BENCH search_short_cjk_20k: {:.2} ms (hits={})",
            ms, resp.total
        );
    }

    // 4f. query_balanced_utility_assets
    {
        let t0 = Instant::now();
        let rows = state.db.query_category_assets("utility", 120, 0, 100, false).unwrap();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("BENCH balanced_utility_20k: {:.2} ms (rows={})", ms, rows.len());
    }
}
