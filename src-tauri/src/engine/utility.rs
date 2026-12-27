use crate::db::repository::{
    SUBTYPE_FAVORITE, SUBTYPE_LIVE_PHOTO, SUBTYPE_RAW, SUBTYPE_SCREENSHOT,
};
use chrono::Utc;
use std::path::Path;

pub const OLD_SCREENSHOT_MIN_DAYS: i64 = 90;

const SOCIAL_WEB_PREFIXES: &[&str] = &[
    "mmexport",
    "wx_camera_",
    "micromsg",
    "qq_pic_",
    "qqimage",
    "weibo_",
    "xhs_",
    "redbook_",
    "douyin_",
    "bili_",
];

const VOUCHER_KEYWORDS: &[&str] = &[
    "取件码",
    "取餐号",
    "验证码",
    "核销码",
    "物流单号",
    "支付成功",
    "快递",
    "订单编号",
    "入场码",
];

const NON_CAMERA_IMAGE_EXTS: &[&str] = &["png", "gif", "webp", "bmp", "svg", "ico", "avif"];

fn is_non_camera_image_format(format_ext: &str, filename: &str) -> bool {
    let trimmed_ext = format_ext.trim().trim_start_matches('.');
    let normalized = if !trimmed_ext.is_empty() {
        trimmed_ext.to_ascii_lowercase()
    } else {
        std::path::Path::new(filename)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
            .unwrap_or_default()
    };
    NON_CAMERA_IMAGE_EXTS.contains(&normalized.as_str())
}

fn has_meaningful_ocr_text(ocr_summary: Option<&str>) -> bool {
    let Some(text) = ocr_summary else {
        return false;
    };
    text.chars().filter(|c| !c.is_whitespace()).count() >= 6
}

fn is_alnum_cdn_stem(stem: &str) -> bool {
    stem.len() >= 24
        && stem.bytes().all(|b| b.is_ascii_alphanumeric())
        && stem.bytes().any(|b| b.is_ascii_alphabetic())
        && stem.bytes().any(|b| b.is_ascii_digit())
}

/// 识别「长截图与网图」（排除系统收藏；小尺寸图交给 `meme` 处理）。
pub fn detect_long_or_web_reason(
    filename: &str,
    width: i32,
    height: i32,
    media_subtypes: u32,
) -> Option<String> {
    if (media_subtypes & SUBTYPE_FAVORITE) != 0 {
        return None;
    }

    // 仅检测纵向长截图，避免误判相机横向全景图
    if width >= 200 && height > width && (height as f64) / (width as f64) >= 3.5 {
        return Some(format!("纵向滚动长截图 / 超长拼接图（{width}×{height}）"));
    }

    if (media_subtypes & (SUBTYPE_LIVE_PHOTO | SUBTYPE_RAW)) != 0 {
        return None;
    }

    let long_edge = width.max(height);
    if long_edge > 0 && long_edge < 600 {
        return None;
    }

    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    let lower_stem = stem.to_ascii_lowercase();

    if SOCIAL_WEB_PREFIXES
        .iter()
        .any(|prefix| lower_stem.starts_with(prefix))
    {
        return Some("社交平台或网页保存网图".into());
    }

    if is_alnum_cdn_stem(stem) {
        return Some("网页/CDN 哈希命名网图".into());
    }

    None
}

#[derive(Debug, Clone)]
pub struct UtilitySignals<'a> {
    pub media_type: &'a str,
    pub filename: &'a str,
    pub format_ext: &'a str,
    pub duration: f64,
    pub width: i32,
    pub height: i32,
    pub taken_at: i64,
    pub media_subtypes: u32,
    pub is_vision_utility: bool,
    pub has_barcode: bool,
    pub has_face: bool,
    pub blur_score: Option<f32>,
    pub exposure_score: Option<f32>,
    pub ocr_summary: Option<&'a str>,
}

#[derive(Debug, Clone)]
pub struct UtilityClassification {
    pub is_utility: bool,
    pub category: String,
    pub reason: String,
    pub default_checked: bool,
}

/// 低价值内容（废片）多信号识别矩阵（对齐架构方案 5.3 节，带时间衰减因子）
pub fn classify_utility(sig: &UtilitySignals<'_>) -> Option<UtilityClassification> {
    classify_utility_at(sig, Utc::now().timestamp())
}

/// 可注入时间戳的纯函数入口，供属性测试与确定性重算使用。
pub fn classify_utility_at(sig: &UtilitySignals<'_>, now: i64) -> Option<UtilityClassification> {
    let age_days = if sig.taken_at > 0 && now > sig.taken_at {
        (now - sig.taken_at) / 86400
    } else {
        0
    };

    // 1. 误触短视频（<= 2 秒）
    if sig.media_type == "video" && sig.duration > 0.0 && sig.duration <= 2.0 {
        return Some(UtilityClassification {
            is_utility: true,
            category: "short_video".into(),
            reason: format!("误触短视频（仅 {:.1} 秒）", sig.duration),
            default_checked: false,
        });
    }

    // 2. 过期凭证与临时截图（OCR 命中关键词 + 拍摄超过 30 天）
    if let Some(ocr) = sig.ocr_summary {
        if let Some(keyword) = VOUCHER_KEYWORDS.iter().find(|&&kw| ocr.contains(kw)) {
            if age_days >= 30 {
                return Some(UtilityClassification {
                    is_utility: true,
                    category: "expired_voucher".into(),
                    reason: format!("命中过期凭证关键词「{keyword}」（已超过 {age_days} 天）"),
                    default_checked: false,
                });
            }
        }
    }

    // 3. 二维码与临时备忘（条码/二维码 + 无人脸 + 超过 14 天）
    if sig.has_barcode && !sig.has_face && age_days >= 14 {
        return Some(UtilityClassification {
            is_utility: true,
            category: "qrcode".into(),
            reason: format!("大占比二维码/条码截图（拍摄已 {age_days} 天）"),
            default_checked: false,
        });
    }

    // 4. 口袋误拍与严重模糊/过曝欠曝废片（仅针对实拍照片，排除系统截图、非相机格式及明显文字截图）
    let is_camera_photo_candidate = sig.media_type == "image"
        && (sig.media_subtypes & SUBTYPE_SCREENSHOT) == 0
        && !is_non_camera_image_format(sig.format_ext, sig.filename)
        && !has_meaningful_ocr_text(sig.ocr_summary);
    if is_camera_photo_candidate {
        if let (Some(blur), Some(exp)) = (
            sig.blur_score.filter(|v| v.is_finite()),
            sig.exposure_score.filter(|v| v.is_finite()),
        ) {
            if blur < 14.0 || exp < 20.0 {
                return Some(UtilityClassification {
                    is_utility: true,
                    category: "blurry".into(),
                    reason: if blur < 14.0 {
                        format!("严重失焦或运动模糊（清晰度 {:.0}）", blur)
                    } else {
                        "画面严重过曝/纯黑疑似口袋误拍".into()
                    },
                    default_checked: false,
                });
            }
        }
    }

    // 5. 长截图与网图（纵向滚动长截图 / 社交平台保存网图 / CDN 哈希网图，排除收藏）
    if sig.media_type == "image" {
        if let Some(reason) =
            detect_long_or_web_reason(sig.filename, sig.width, sig.height, sig.media_subtypes)
        {
            return Some(UtilityClassification {
                is_utility: true,
                category: "long_or_web".into(),
                reason,
                default_checked: false,
            });
        }
    }

    // 6. 超期普通截图（超过 90 天且未收藏的系统截图）
    if sig.media_type == "image"
        && (sig.media_subtypes & SUBTYPE_SCREENSHOT) != 0
        && (sig.media_subtypes & SUBTYPE_FAVORITE) == 0
        && age_days >= OLD_SCREENSHOT_MIN_DAYS
    {
        return Some(UtilityClassification {
            is_utility: true,
            category: "old_screenshot".into(),
            reason: format!("超过 {OLD_SCREENSHOT_MIN_DAYS} 天的历史截图（已存放 {age_days} 天）"),
            default_checked: false,
        });
    }

    // 7. 文档、白板与小票（防误删报销单/合同）
    if sig.is_vision_utility && (sig.media_subtypes & SUBTYPE_SCREENSHOT == 0) {
        return Some(UtilityClassification {
            is_utility: true,
            category: "document".into(),
            reason: "疑似文档、白板或小票（请人工确认）".into(),
            default_checked: false,
        });
    }

    // 8. 低清表情包与梗图（长边 < 600px 且排除系统截图与收藏）
    let long_edge = sig.width.max(sig.height);
    if sig.media_type == "image"
        && (sig.media_subtypes & (SUBTYPE_SCREENSHOT | SUBTYPE_FAVORITE)) == 0
        && long_edge > 0
        && long_edge < 600
    {
        return Some(UtilityClassification {
            is_utility: true,
            category: "meme".into(),
            reason: format!("低清小图或表情包（{}×{}）", sig.width, sig.height),
            default_checked: false,
        });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_voucher_is_checked_while_document_is_protected() {
        let old_ts = Utc::now().timestamp() - 45 * 86400;
        let voucher = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_1001.PNG",
            format_ext: "png",
            duration: 0.0,
            width: 1179,
            height: 2556,
            taken_at: old_ts,
            media_subtypes: SUBTYPE_SCREENSHOT,
            is_vision_utility: true,
            has_barcode: false,
            has_face: false,
            blur_score: Some(80.0),
            exposure_score: Some(85.0),
            ocr_summary: Some("驿站取件码 4-2-1088"),
        })
        .expect("should classify expired voucher");

        assert_eq!(voucher.category, "expired_voucher");
        assert!(!voucher.default_checked);

        let doc = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_1002.JPG",
            format_ext: "jpg",
            duration: 0.0,
            width: 3000,
            height: 4000,
            taken_at: old_ts,
            media_subtypes: 0,
            is_vision_utility: true,
            has_barcode: false,
            has_face: false,
            blur_score: Some(75.0),
            exposure_score: Some(85.0),
            ocr_summary: None,
        })
        .expect("should classify document");

        assert_eq!(doc.category, "document");
        assert!(!doc.default_checked);
    }

    #[test]
    fn non_camera_screenshots_gifs_and_ocr_images_are_excluded_from_blurry() {
        let now_ts = Utc::now().timestamp();

        // 1. 白底大尺寸 PNG 截图：不应归为 blurry，也不落入 meme
        let white_png_shot = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_8083.PNG",
            format_ext: "png",
            duration: 0.0,
            width: 1179,
            height: 2556,
            taken_at: now_ts,
            media_subtypes: SUBTYPE_SCREENSHOT,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(68.0),
            exposure_score: Some(5.0),
            ocr_summary: None,
        });
        assert!(white_png_shot.is_none());

        // 2. 白底小尺寸 GIF 表情包：不应落入默认待删 blurry，应自然分流至 meme（默认不勾选）
        let white_gif_meme = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_8137.GIF",
            format_ext: "gif",
            duration: 0.0,
            width: 480,
            height: 480,
            taken_at: now_ts,
            media_subtypes: 0,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(42.0),
            exposure_score: Some(2.0),
            ocr_summary: None,
        })
        .expect("small gif should fall back to meme");
        assert_eq!(white_gif_meme.category, "meme");
        assert!(!white_gif_meme.default_checked);

        // 3. 含明显 OCR 文字的白底 JPG：不应误判为 blurry
        let ocr_jpg = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_8088.JPG",
            format_ext: "jpg",
            duration: 0.0,
            width: 1200,
            height: 1800,
            taken_at: now_ts,
            media_subtypes: 0,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(55.0),
            exposure_score: Some(8.0),
            ocr_summary: Some("本周工作汇报总结文档"),
        });
        assert!(ocr_jpg.is_none());
    }

    #[test]
    fn dark_camera_jpg_without_ocr_is_classified_as_blurry() {
        let now_ts = Utc::now().timestamp();
        let dark_photo = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_9001.JPG",
            format_ext: "jpg",
            duration: 0.0,
            width: 4032,
            height: 3024,
            taken_at: now_ts,
            media_subtypes: 0,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(4.0),
            exposure_score: Some(0.0),
            ocr_summary: None,
        })
        .expect("dark camera photo should classify as blurry");

        assert_eq!(dark_photo.category, "blurry");
        assert!(!dark_photo.default_checked);
    }

    #[test]
    fn old_screenshots_and_long_or_web_images_respect_favorites_and_never_default_check() {
        let old_ts = Utc::now().timestamp() - 120 * 86400;
        let recent_ts = Utc::now().timestamp() - 10 * 86400;

        // 1. 超过 90 天的普通截图 -> old_screenshot 且不默认勾选
        let old_shot = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_7001.PNG",
            format_ext: "png",
            duration: 0.0,
            width: 1179,
            height: 2556,
            taken_at: old_ts,
            media_subtypes: SUBTYPE_SCREENSHOT,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(72.0),
            exposure_score: Some(90.0),
            ocr_summary: None,
        })
        .expect("old screenshot should classify");
        assert_eq!(old_shot.category, "old_screenshot");
        assert!(!old_shot.default_checked);

        // 2. 收藏的 90 天以上截图 / 90 天内近期截图 -> 均不命中
        assert!(classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_7002.PNG",
            format_ext: "png",
            duration: 0.0,
            width: 1179,
            height: 2556,
            taken_at: old_ts,
            media_subtypes: SUBTYPE_SCREENSHOT | SUBTYPE_FAVORITE,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(72.0),
            exposure_score: Some(90.0),
            ocr_summary: None,
        })
        .is_none());
        assert!(classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_7003.PNG",
            format_ext: "png",
            duration: 0.0,
            width: 1179,
            height: 2556,
            taken_at: recent_ts,
            media_subtypes: SUBTYPE_SCREENSHOT,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(72.0),
            exposure_score: Some(90.0),
            ocr_summary: None,
        })
        .is_none());

        // 3. 纵向长截图 + 微信命名网图 + CDN 哈希命名网图 -> long_or_web 且不默认勾选
        let tall_shot = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_7010.PNG",
            format_ext: "png",
            duration: 0.0,
            width: 1179,
            height: 5200,
            taken_at: recent_ts,
            media_subtypes: SUBTYPE_SCREENSHOT,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(75.0),
            exposure_score: Some(90.0),
            ocr_summary: None,
        })
        .expect("tall screenshot should classify");
        assert_eq!(tall_shot.category, "long_or_web");
        assert!(!tall_shot.default_checked);

        let mm_web = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "mmexport1700000000.jpg",
            format_ext: "jpg",
            duration: 0.0,
            width: 1080,
            height: 1920,
            taken_at: recent_ts,
            media_subtypes: 0,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(65.0),
            exposure_score: Some(90.0),
            ocr_summary: None,
        })
        .expect("mmexport image should classify");
        assert_eq!(mm_web.category, "long_or_web");
        assert!(!mm_web.default_checked);

        let cdn_web = classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "a00370667d7f4b9a2ecf4f0f91234567.png",
            format_ext: "png",
            duration: 0.0,
            width: 1080,
            height: 1440,
            taken_at: recent_ts,
            media_subtypes: 0,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(65.0),
            exposure_score: Some(90.0),
            ocr_summary: None,
        })
        .expect("cdn hash image should classify");
        assert_eq!(cdn_web.category, "long_or_web");
        assert!(!cdn_web.default_checked);

        // 4. 横向相机全景图和普通相机命名不应误判为 long_or_web
        assert!(classify_utility(&UtilitySignals {
            media_type: "image",
            filename: "IMG_9999.JPG",
            format_ext: "jpg",
            duration: 0.0,
            width: 10800,
            height: 2800,
            taken_at: recent_ts,
            media_subtypes: 0,
            is_vision_utility: false,
            has_barcode: false,
            has_face: false,
            blur_score: Some(80.0),
            exposure_score: Some(90.0),
            ocr_summary: None,
        })
        .is_none());
    }
}

