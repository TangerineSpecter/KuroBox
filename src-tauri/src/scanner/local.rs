use crate::db::repository::{
    SUBTYPE_LIVE_PHOTO, SUBTYPE_RAW, SUBTYPE_SCREENSHOT, SUBTYPE_SCREEN_RECORDING,
};
use crate::platform;
use crate::scanner::{CachedAssetSnapshot, MediaDescriptor, MediaSource};
use jwalk::WalkDir;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const IMAGE_EXTS: &[&str] = &[
    "heic", "heif", "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff",
];
const RAW_EXTS: &[&str] = &["dng", "arw", "cr2", "cr3", "nef", "raf", "orf", "rw2"];
const VIDEO_EXTS: &[&str] = &["mov", "mp4", "m4v", "avi", "mkv"];

pub struct LocalDirectorySource {
    root: PathBuf,
}

impl LocalDirectorySource {
    pub fn new(root: PathBuf) -> Self {
        let normalized = platform::normalize_local_path(&root);
        Self { root: normalized }
    }
}

impl MediaSource for LocalDirectorySource {
    fn source_type(&self) -> &'static str {
        "local"
    }

    fn source_id(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    fn display_name(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.source_id())
    }

    fn enumerate(
        &self,
        known: &HashMap<String, CachedAssetSnapshot>,
    ) -> Result<Vec<MediaDescriptor>, String> {
        if !self.root.exists() {
            return Err(format!("目录不存在: {}", self.root.display()));
        }

        // 严禁直接穿透读取 ~/Pictures/Photos Library.photoslibrary 内部文件（架构红线 3.0）
        if is_photos_library_path(&self.root) {
            return Err("不支持直接扫描 .photoslibrary 内部包，请改用「系统照片图库」数据源接入".into());
        }

        let source_root = self.source_id();
        let mut raw_paths: Vec<PathBuf> = Vec::new();
        let mut mov_stems: HashSet<(PathBuf, String)> = HashSet::new();
        let mut raw_stems: HashSet<(PathBuf, String)> = HashSet::new();

        for entry in WalkDir::new(&self.root)
            .skip_hidden(true)
            .process_read_dir(|_depth, _path, _state, children| {
                children.retain(|child_res| match child_res {
                    Ok(entry) => {
                        let name = entry.file_name.to_string_lossy();
                        !name.ends_with(".photoslibrary")
                            && !name.ends_with(".photolibrary")
                            && !name.ends_with(".app")
                            && name != "node_modules"
                            && name != ".git"
                    }
                    Err(_) => false,
                });
            })
        {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let Some(ext) = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
            else {
                continue;
            };

            if ext == "mov" {
                if let (Some(parent), Some(stem)) = (
                    path.parent(),
                    path.file_stem().and_then(|s| s.to_str()),
                ) {
                    mov_stems.insert((parent.to_path_buf(), stem.to_ascii_lowercase()));
                }
            }
            if RAW_EXTS.contains(&ext.as_str()) {
                if let (Some(parent), Some(stem)) = (
                    path.parent(),
                    path.file_stem().and_then(|s| s.to_str()),
                ) {
                    raw_stems.insert((parent.to_path_buf(), stem.to_ascii_lowercase()));
                }
            }

            if is_supported_ext(&ext) {
                raw_paths.push(path);
            }
        }

        let descriptors: Vec<MediaDescriptor> = raw_paths
            .par_iter()
            .filter_map(|path| {
                let meta = std::fs::metadata(path).ok()?;
                let file_size = meta.len() as i64;
                if file_size <= 0 {
                    return None;
                }

                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let created = meta
                    .created()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(mtime);
                let fallback_ts = if created > 0 { created.min(mtime) } else { mtime };

                let filename = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let lower_name = filename.to_ascii_lowercase();

                let is_raw = RAW_EXTS.contains(&ext.as_str());
                let is_video = VIDEO_EXTS.contains(&ext.as_str());
                let media_type = if is_video { "video" } else { "image" }.to_string();

                let ext_id = platform::normalize_local_path(path)
                    .to_string_lossy()
                    .into_owned();
                let is_cloud_only = platform::is_cloud_placeholder(path);
                let (width, height, duration, taken_at, mut subtypes) = match known.get(&ext_id) {
                    Some(snap)
                        if snap.file_size == file_size
                            && snap.mtime == mtime
                            && (snap.width > 0 || (is_video && snap.duration > 0.0)) =>
                    {
                        (
                            snap.width,
                            snap.height,
                            snap.duration,
                            snap.taken_at,
                            snap.media_subtypes & !SUBTYPE_LIVE_PHOTO,
                        )
                    }
                    _ => {
                        // OneDrive 占位文件跳过原生元数据打开，防止触发云端自动回源下载
                        let native_meta = if is_cloud_only {
                            Default::default()
                        } else {
                            platform::read_media_metadata(&ext_id, is_video).unwrap_or_default()
                        };
                        let taken_at = if native_meta.taken_at > 0 {
                            native_meta.taken_at
                        } else {
                            fallback_ts
                        };

                        let mut subtypes: u32 = if is_video {
                            0
                        } else {
                            crate::engine::tags::device_type(
                                native_meta.make.as_deref().unwrap_or_default(),
                                native_meta.model.as_deref().unwrap_or_default(),
                            )
                        };
                        if is_raw {
                            subtypes |= SUBTYPE_RAW;
                        }
                        if !is_video
                            && (is_screenshot_filename(&lower_name, &ext)
                                || (ext == "png"
                                    && !native_meta.has_camera_exif
                                    && is_screen_like_dims(native_meta.width, native_meta.height)))
                        {
                            subtypes |= SUBTYPE_SCREENSHOT;
                        }
                        if is_video && is_screen_recording_filename(&lower_name) {
                            subtypes |= SUBTYPE_SCREEN_RECORDING;
                        }
                        (
                            native_meta.width,
                            native_meta.height,
                            native_meta.duration,
                            taken_at,
                            subtypes,
                        )
                    }
                };

                // 同目录同名图片 + .mov 识别为本地 Live Photo；同目录同名 RAW + JPG/HEIC 记录配对标识
                let mut content_id = None;
                if let (Some(parent), Some(stem)) = (
                    path.parent(),
                    path.file_stem().and_then(|s| s.to_str()),
                ) {
                    let key = (parent.to_path_buf(), stem.to_ascii_lowercase());
                    if !is_video && !is_raw && mov_stems.contains(&key) {
                        subtypes |= SUBTYPE_LIVE_PHOTO;
                        content_id = Some(format!("live:{}", key.1));
                    } else if !is_video && raw_stems.contains(&key) {
                        content_id = Some(format!("raw:{}:{}", parent.to_string_lossy(), key.1));
                    }
                }

                Some(MediaDescriptor {
                    source_type: "local".into(),
                    source_root: source_root.clone(),
                    external_id: ext_id,
                    filename,
                    format_ext: ext,
                    media_type,
                    is_cloud_only,
                    file_size,
                    duration,
                    mtime,
                    taken_at,
                    width,
                    height,
                    media_subtypes: subtypes,
                    content_id,
                })
            })
            .collect();

        Ok(descriptors)
    }
}

fn is_supported_ext(ext: &str) -> bool {
    IMAGE_EXTS.contains(&ext) || RAW_EXTS.contains(&ext) || VIDEO_EXTS.contains(&ext)
}

fn is_photos_library_path(path: &Path) -> bool {
    path.components().any(|c| {
        let s = c.as_os_str().to_string_lossy().to_ascii_lowercase();
        s.ends_with(".photoslibrary") || s.ends_with(".photolibrary")
    })
}

fn is_screenshot_filename(lower_name: &str, ext: &str) -> bool {
    lower_name.starts_with("screenshot")
        || lower_name.starts_with("screen shot")
        || lower_name.contains("截屏")
        || lower_name.contains("截图")
        || (ext == "png" && lower_name.starts_with("img_") && lower_name.contains("shot"))
}

fn is_screen_like_dims(width: i32, height: i32) -> bool {
    if width <= 0 || height <= 0 {
        return false;
    }
    let long = width.max(height);
    let short = width.min(height);
    // 常见 iPhone/Mac 屏幕比例且分辨率 >= 1000px
    long >= 1000 && short >= 600 && (long * 10 / short) >= 15
}

fn is_screen_recording_filename(lower_name: &str) -> bool {
    lower_name.starts_with("rpreplay")
        || lower_name.starts_with("screen recording")
        || lower_name.contains("录屏")
        || lower_name.contains("屏幕录制")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_enumerate_reuses_snapshot_for_unchanged_file_and_refreshes_on_change() {
        let dir = tempfile::tempdir().unwrap();
        let img_path = dir.path().join("sample.jpg");
        let img = image::RgbImage::from_pixel(320, 240, image::Rgb([100, 120, 140]));
        img.save(&img_path).unwrap();

        let meta = std::fs::metadata(&img_path).unwrap();
        let mtime = meta
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let ext_id = platform::normalize_local_path(&img_path)
            .to_string_lossy()
            .into_owned();

        let mut known = HashMap::new();
        known.insert(
            ext_id.clone(),
            CachedAssetSnapshot {
                filename: "sample.jpg".into(),
                format_ext: "jpg".into(),
                is_cloud_only: false,
                file_size: meta.len() as i64,
                duration: 0.0,
                mtime,
                taken_at: 999_888,
                width: 4000,
                height: 3000,
                media_subtypes: SUBTYPE_LIVE_PHOTO,
            },
        );

        let src = LocalDirectorySource::new(dir.path().to_path_buf());
        let first = src.enumerate(&known).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].width, 4000);
        assert_eq!(first[0].height, 3000);
        assert_eq!(first[0].taken_at, 999_888);
        // 没有同名 .mov 文件，SUBTYPE_LIVE_PHOTO 应被实时清除
        assert_eq!(first[0].media_subtypes & SUBTYPE_LIVE_PHOTO, 0);

        // 文件尺寸变化后应重新读取真实元数据
        let img2 = image::RgbImage::from_pixel(640, 480, image::Rgb([10, 20, 30]));
        img2.save(&img_path).unwrap();
        let second = src.enumerate(&known).unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].width, 640);
        assert_eq!(second[0].height, 480);
    }
}
