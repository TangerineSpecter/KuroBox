use crate::db::repository::{SUBTYPE_RAW, SUBTYPE_SCREEN_RECORDING};
use crate::ffi::swift_bridge::{self, PhotoKitAssetRecord};
use crate::scanner::{CachedAssetSnapshot, MediaDescriptor, MediaSource};
use std::collections::HashMap;
use std::path::Path;

pub struct PhotoKitSource {
    limit: u32,
}

impl PhotoKitSource {
    pub fn new(limit: u32) -> Self {
        Self { limit }
    }
}

fn build_known_mtimes_map(
    known: &HashMap<String, CachedAssetSnapshot>,
) -> HashMap<&str, i64> {
    known
        .iter()
        .filter(|(ext_id, snap)| {
            snap.file_size > 0
                && !snap.filename.is_empty()
                && snap.filename != ext_id.as_str()
        })
        .map(|(ext_id, snap)| (ext_id.as_str(), snap.mtime))
        .collect()
}

fn build_descriptor_from_record(
    r: PhotoKitAssetRecord,
    known: &HashMap<String, CachedAssetSnapshot>,
) -> MediaDescriptor {
    if r.resource_skipped {
        if let Some(snap) = known.get(&r.local_id) {
            let media_subtypes = r.media_subtypes
                | (snap.media_subtypes & (SUBTYPE_RAW | SUBTYPE_SCREEN_RECORDING));
            let format_ext = if snap.format_ext.is_empty() {
                Path::new(&snap.filename)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_else(|| {
                        if r.media_type == "video" {
                            "mov".into()
                        } else {
                            "heic".into()
                        }
                    })
            } else {
                snap.format_ext.clone()
            };
            return MediaDescriptor {
                source_type: "photokit".into(),
                source_root: "macos-photos-library".into(),
                external_id: r.local_id,
                filename: snap.filename.clone(),
                format_ext,
                media_type: r.media_type,
                is_cloud_only: snap.is_cloud_only,
                file_size: snap.file_size,
                duration: r.duration,
                mtime: r.mtime,
                taken_at: r.taken_at,
                width: r.width,
                height: r.height,
                media_subtypes,
                content_id: r.content_id,
            };
        }
    }

    let ext = Path::new(&r.filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| {
            if r.media_type == "video" {
                "mov".into()
            } else {
                "heic".into()
            }
        });
    MediaDescriptor {
        source_type: "photokit".into(),
        source_root: "macos-photos-library".into(),
        external_id: r.local_id,
        filename: r.filename,
        format_ext: ext,
        media_type: r.media_type,
        is_cloud_only: r.is_cloud_only,
        file_size: r.file_size,
        duration: r.duration,
        mtime: r.mtime,
        taken_at: r.taken_at,
        width: r.width,
        height: r.height,
        media_subtypes: r.media_subtypes,
        content_id: r.content_id,
    }
}

impl MediaSource for PhotoKitSource {
    fn source_type(&self) -> &'static str {
        "photokit"
    }

    fn source_id(&self) -> String {
        "macos-photos-library".into()
    }

    fn display_name(&self) -> String {
        "系统“照片”图库".into()
    }

    fn enumerate(
        &self,
        known: &HashMap<String, CachedAssetSnapshot>,
    ) -> Result<Vec<MediaDescriptor>, String> {
        let known_mtimes = build_known_mtimes_map(known);
        let records = swift_bridge::enumerate_photokit_assets(self.limit, &known_mtimes)?;
        let items = records
            .into_iter()
            .map(|r| build_descriptor_from_record(r, known))
            .collect();
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repository::SUBTYPE_FAVORITE;

    #[test]
    fn incremental_photokit_snapshot_filters_incomplete_and_merges_subtypes() {
        let mut known = HashMap::new();
        known.insert(
            "complete-id".to_string(),
            CachedAssetSnapshot {
                filename: "IMG_1001.DNG".into(),
                format_ext: "dng".into(),
                is_cloud_only: true,
                file_size: 4096,
                duration: 0.0,
                mtime: 123456,
                taken_at: 123000,
                width: 4032,
                height: 3024,
                media_subtypes: SUBTYPE_RAW | SUBTYPE_SCREEN_RECORDING,
            },
        );
        known.insert(
            "zero-size-id".to_string(),
            CachedAssetSnapshot {
                filename: "IMG_1002.JPG".into(),
                format_ext: "jpg".into(),
                is_cloud_only: false,
                file_size: 0,
                duration: 0.0,
                mtime: 123456,
                taken_at: 123000,
                width: 1000,
                height: 1000,
                media_subtypes: 0,
            },
        );
        known.insert(
            "fallback-name-id".to_string(),
            CachedAssetSnapshot {
                filename: "fallback-name-id".into(),
                format_ext: "heic".into(),
                is_cloud_only: false,
                file_size: 1024,
                duration: 0.0,
                mtime: 123456,
                taken_at: 123000,
                width: 1000,
                height: 1000,
                media_subtypes: 0,
            },
        );

        let mtimes = build_known_mtimes_map(&known);
        assert_eq!(mtimes.len(), 1);
        assert_eq!(mtimes.get("complete-id"), Some(&123456));

        let record = PhotoKitAssetRecord {
            local_id: "complete-id".into(),
            media_type: "image".into(),
            is_cloud_only: false,
            file_size: 0,
            duration: 0.0,
            taken_at: 123000,
            mtime: 123456,
            width: 4032,
            height: 3024,
            media_subtypes: SUBTYPE_FAVORITE,
            content_id: None,
            filename: String::new(),
            resource_skipped: true,
        };
        let desc = build_descriptor_from_record(record, &known);
        assert_eq!(desc.filename, "IMG_1001.DNG");
        assert_eq!(desc.format_ext, "dng");
        assert_eq!(desc.file_size, 4096);
        assert!(desc.is_cloud_only);
        assert_eq!(
            desc.media_subtypes,
            SUBTYPE_FAVORITE | SUBTYPE_RAW | SUBTYPE_SCREEN_RECORDING
        );

        // 历史快照 format_ext 为空时，应从 filename 兜底推导后缀
        known.get_mut("complete-id").unwrap().format_ext.clear();
        let record_empty_ext = PhotoKitAssetRecord {
            local_id: "complete-id".into(),
            media_type: "image".into(),
            is_cloud_only: false,
            file_size: 0,
            duration: 0.0,
            taken_at: 123000,
            mtime: 123456,
            width: 4032,
            height: 3024,
            media_subtypes: SUBTYPE_FAVORITE,
            content_id: None,
            filename: String::new(),
            resource_skipped: true,
        };
        let desc_fallback = build_descriptor_from_record(record_empty_ext, &known);
        assert_eq!(desc_fallback.format_ext, "dng");
    }
}
