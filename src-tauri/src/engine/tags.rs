use crate::db::repository::{SUBTYPE_CAMERA, SUBTYPE_PHONE, SUBTYPE_RAW, SUBTYPE_SCREENSHOT};
use crate::db::Database;
use crate::ffi::swift_bridge::VisionLabel;
use std::collections::BTreeSet;

pub fn device_type(make: &str, model: &str) -> u32 {
    let make = make.trim().to_ascii_lowercase();
    let model = model.trim().to_ascii_lowercase();
    if ["iphone", "pixel ", "sm-", "galaxy ", "xperia "]
        .iter()
        .any(|p| model.starts_with(p))
        || matches!(make.as_str(), "xiaomi" | "oppo" | "vivo" | "oneplus")
    {
        SUBTYPE_PHONE
    } else if [
        "eos ",
        "canon eos",
        "nikon ",
        "ilce-",
        "dsc-",
        "lumix ",
        "pentax ",
    ]
    .iter()
    .any(|p| model.starts_with(p))
        || matches!(
            make.as_str(),
            "canon" | "nikon corporation" | "fujifilm" | "leica camera ag" | "olympus corporation"
        )
    {
        SUBTYPE_CAMERA
    } else {
        0
    }
}

fn classify(
    bits: u32,
    face: bool,
    labels: &[VisionLabel],
    text: &str,
    small: bool,
) -> BTreeSet<&'static str> {
    let mut tags = BTreeSet::new();
    if bits & SUBTYPE_PHONE != 0 {
        tags.insert("phone");
    }
    if bits & SUBTYPE_CAMERA != 0 {
        tags.insert("camera");
    }
    if bits & SUBTYPE_RAW != 0 {
        tags.insert("raw");
    }
    if face {
        tags.insert("people");
    }
    for label in labels.iter().filter(|l| l.confidence >= 0.25) {
        let tag = match label.identifier.as_str() {
            "cat" | "adult_cat" | "kitten" => "cat",
            "dog" | "bulldog" | "husky" | "sheepdog" => "dog",
            "people" | "portrait" | "selfie" | "group" | "wedding" => "people",
            "scenery" | "sunset" | "sea" | "snow" | "flower" | "mountain" | "beach" | "lake"
            | "forest" | "ocean" | "sky" | "blue_sky" | "night_sky" | "night" | "sunset_sunrise"
            | "waterfall" | "river" => "scenery",
            "food" | "drink" | "dessert" | "seafood" | "coffee" | "frozen_dessert" => "food",
            "building" | "street" | "skyscraper" => "building",
            "game" | "gameScore" | "videogame" => "game",
            "illustration" | "illustrations" | "anime" | "comic" | "lineart" | "sketch"
            | "manga_bw" => "illustration",
            "document" | "receipt" | "slides" | "board" | "chart" | "code" => "document",
            "shopping" => "shopping",
            "chat" => "chat",
            "payment" => "payment",
            "meme" | "sticker" => "meme",
            _ => continue,
        };
        tags.insert(tag);
    }
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if has(&[
        "加入购物车",
        "立即购买",
        "订单编号",
        "淘宝",
        "京东",
        "拼多多",
        "商品详情",
    ]) {
        tags.insert("shopping");
    }
    if has(&["游戏设置", "开始游戏", "战斗胜利", "排位赛", "游戏结束"]) {
        tags.insert("game");
    }
    if has(&["微信聊天", "按住说话", "发送消息", "聊天记录"]) {
        tags.insert("chat");
    }
    if has(&["付款成功", "支付成功", "转账成功", "收款金额"]) {
        tags.insert("payment");
    }
    if small
        && bits & (SUBTYPE_CAMERA | SUBTYPE_PHONE | SUBTYPE_RAW | SUBTYPE_SCREENSHOT) == 0
        && (tags.contains("illustration") || !text.trim().is_empty())
    {
        tags.insert("meme");
    }
    tags
}

impl Database {
    pub fn save_classification(
        &self,
        id: i64,
        vision: &crate::ffi::swift_bridge::VisionAnalysis,
        classify: bool,
    ) -> Result<(), String> {
        let labels = if classify {
            Some(serde_json::to_string(&vision.labels).map_err(|e| e.to_string())?)
        } else {
            None
        };
        let ocr_full: Option<String> = vision
            .ocr_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(4000).collect());
        let ocr_short: Option<String> = ocr_full
            .as_deref()
            .map(|s| s.chars().take(240).collect());
        let ocr_status_val: Option<i32> = ocr_full.as_ref().map(|_| 1);
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO asset_analysis(asset_id, top_labels, ocr_summary, ocr_text, ocr_status)
                 VALUES (?1, ?2, ?3, ?4, COALESCE(?5, 0))
                 ON CONFLICT(asset_id) DO UPDATE SET
                   top_labels = excluded.top_labels,
                   ocr_summary = COALESCE(excluded.ocr_summary, asset_analysis.ocr_summary),
                   ocr_text = COALESCE(excluded.ocr_text, asset_analysis.ocr_text),
                   ocr_status = CASE WHEN excluded.ocr_status > 0 THEN excluded.ocr_status ELSE asset_analysis.ocr_status END",
                (id, labels, ocr_short, ocr_full, ocr_status_val),
            )?;
            Ok(())
        })
    }

    pub fn missing_classifications(
        &self,
        enhanced: bool,
    ) -> Result<std::collections::HashSet<i64>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT a.id FROM assets a LEFT JOIN asset_analysis an ON an.asset_id=a.id
                WHERE a.deleted_at IS NULL AND a.media_type='image' AND an.top_labels IS NULL AND (?1=0 OR an.ocr_summary IS NULL)",
            )?;
            let ids = stmt.query_map([enhanced], |row| row.get(0))?.collect();
            ids
        })
    }

    // 复用已有识别结果，分批更新变化的标签，避免长时间持有数据库锁。
    pub fn refresh_content_tags(&self, cancelled: impl Fn() -> bool) -> Result<(), String> {
        self.refresh_tag_range(0, i64::MAX, cancelled)
    }

    pub fn refresh_one_tag_set(&self, id: i64) -> Result<(), String> {
        self.refresh_tag_range(id.saturating_sub(1), id, || false)
    }

    fn refresh_tag_range(
        &self,
        mut cursor: i64,
        end: i64,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), String> {
        while !cancelled() {
            let next = self.with_conn(|conn| {
                let tx = conn.transaction()?;
                let mut last = None;
                {
                    let mut stmt = tx.prepare_cached("SELECT a.id, a.media_subtypes, COALESCE(an.has_face, 0),
                        COALESCE(an.top_labels, '[]'), COALESCE(an.ocr_summary, ''),
                        MAX(a.width, a.height) BETWEEN 1 AND 599,
                        (SELECT group_concat(tag, ',') FROM (SELECT tag FROM asset_tags WHERE asset_id=a.id ORDER BY tag)),
                        sv.tags,
                        ia.tone,
                        ia.manual,
                        EXISTS(SELECT 1 FROM ink_outputs WHERE target=a.external_id), a.filename,
                        COALESCE(an.has_barcode,0)
                        FROM assets a
                        LEFT JOIN asset_analysis an ON an.asset_id=a.id
                        LEFT JOIN semantic_vectors sv ON sv.asset_id=a.id
                        LEFT JOIN ink_analysis ia ON ia.asset_id=a.id
                        WHERE a.deleted_at IS NULL AND a.media_type='image' AND a.id>?1 AND a.id<=?2 ORDER BY a.id LIMIT 256")?;
                    let mut rows = stmt.query([cursor, end])?;
                    let mut delete_tags = tx.prepare_cached("DELETE FROM asset_tags WHERE asset_id=?1")?;
                    let mut insert = tx.prepare_cached("INSERT INTO asset_tags(asset_id, tag) VALUES (?1, ?2)")?;
                    while let Some(row) = rows.next()? {
                        let id: i64 = row.get(0)?;
                        last = Some(id);
                        let labels: Vec<VisionLabel> = serde_json::from_str(&row.get::<_, String>(3)?).unwrap_or_default();
                        let mut tags: BTreeSet<String> = classify(row.get(1)?, row.get(2)?, &labels, &row.get::<_, String>(4)?, row.get(5)?)
                            .into_iter().map(str::to_owned).collect();
                        if let Some(json) = row.get::<_, Option<String>>(7)? {
                            tags.extend(serde_json::from_str::<Vec<String>>(&json).unwrap_or_default());
                        }
                        if let Some(tone) = row.get::<_, Option<String>>(8)? {
                            if tone != "unknown" {
                                if tone != "monochrome" { tags.remove("manga_bw"); }
                                tags.insert(tone);
                            }
                        }
                        if row.get::<_, bool>(10)? {
                            tags.insert("colorized".into());
                        }
                        let manual = row.get::<_, Option<bool>>(9)?;
                        if !row.get::<_, String>(11)?.to_lowercase().ends_with(".gif")
                            && !row.get::<_, bool>(12)? && super::ink::eligible(&tags, manual) {
                            tags.insert("colorable".into());
                        }
                        if tags.iter().map(String::as_str).collect::<Vec<_>>().join(",") == row.get::<_, Option<String>>(6)?.unwrap_or_default() {
                            continue;
                        }
                        delete_tags.execute([id])?;
                        for tag in tags { insert.execute((id, tag))?; }
                    }
                }
                tx.commit()?;
                Ok(last)
            })?;
            match next {
                Some(id) => cursor = id,
                None => break,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repository::AssetQueryFilter;
    use std::path::Path;

    #[test]
    fn device_and_content_signals_stay_independent() {
        assert_eq!(device_type("Apple", "iPhone 15 Pro"), SUBTYPE_PHONE);
        assert_eq!(device_type("Canon", "EOS 5D Mark IV"), SUBTYPE_CAMERA);
        assert_eq!(device_type("Sony", "ILCE-7M4"), SUBTYPE_CAMERA);
        assert_eq!(device_type("", ""), 0);
        let labels = [VisionLabel {
            identifier: "illustrations".into(),
            confidence: 0.85,
        }];
        assert!(classify(0, false, &labels, "", true).contains("meme"));
        assert!(!classify(0, false, &[], "", true).contains("meme"));
        let tags = classify(
            SUBTYPE_SCREENSHOT,
            false,
            &labels,
            "订单编号 支付成功",
            true,
        );
        assert_eq!(
            tags,
            BTreeSet::from(["illustration", "shopping", "payment"])
        );
        assert_eq!(
            classify(SUBTYPE_RAW | SUBTYPE_PHONE, false, &[], "", false),
            BTreeSet::from(["phone", "raw"])
        );
    }

    #[test]
    fn filter_before_paging_union_and_refresh() {
        let db = Database::open(Path::new(":memory:")).unwrap();
        db.with_conn(|c| {
            c.execute_batch(
                r#"
          WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<605)
          INSERT INTO assets(id,external_id,source_type,filename,file_size,mtime,scan_stage)
          SELECT i, i, 'local','sample.jpg',1,i,3 FROM n;
          INSERT INTO asset_analysis(asset_id,top_labels,ocr_summary) VALUES
          (1,'[{"identifier":"cat","confidence":0.96}]','开始游戏'),
          (2,'[{"identifier":"videogame","confidence":0.82}]',NULL),
          (3,'[{"identifier":"kitten","confidence":0.9}]',NULL);
          UPDATE assets SET reviewed=1 WHERE id=3;
        "#,
            )
        })
        .unwrap();
        assert_eq!(db.missing_classifications(false).unwrap().len(), 602);
        db.refresh_content_tags(|| false).unwrap();
        let mut filter = AssetQueryFilter {
            content_tags: Some(vec!["cat".into(), "game".into()]),
            category: Some("unreviewed".into()),
            limit: Some(1),
            offset: Some(1),
            ..Default::default()
        };
        let page = db.query_assets_page(&filter).unwrap();
        assert_eq!(page.total_count, 2);
        assert_eq!(page.items[0].id, 1);
        assert_eq!(page.items[0].content_tags, ["cat", "game"]);
        db.with_conn(|c| {
            c.execute_batch(
                "UPDATE asset_analysis SET top_labels='[]',ocr_summary=NULL WHERE asset_id=1",
            )
        })
        .unwrap();
        db.refresh_content_tags(|| false).unwrap();
        filter.offset = None;
        assert_eq!(db.query_assets_page(&filter).unwrap().total_count, 1);
        filter.content_tags = Some(vec![]);
        assert_eq!(db.query_assets_page(&filter).unwrap().total_count, 604);
    }
}
