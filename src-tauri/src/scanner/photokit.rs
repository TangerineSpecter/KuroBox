use crate::ffi::swift_bridge;
use crate::scanner::{MediaDescriptor, MediaSource};
use std::path::Path;

pub struct PhotoKitSource {
    limit: u32,
}

impl PhotoKitSource {
    pub fn new(limit: u32) -> Self {
        Self { limit }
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

    fn enumerate(&self) -> Result<Vec<MediaDescriptor>, String> {
        let records = swift_bridge::enumerate_photokit_assets(self.limit)?;
        let items = records
            .into_iter()
            .map(|r| {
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
            })
            .collect();
        Ok(items)
    }
}
