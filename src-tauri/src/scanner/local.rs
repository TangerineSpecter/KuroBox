use crate::db::repository::{
    SUBTYPE_LIVE_PHOTO, SUBTYPE_RAW, SUBTYPE_SCREENSHOT, SUBTYPE_SCREEN_RECORDING,
};
use crate::scanner::{MediaDescriptor, MediaSource};
use jwalk::WalkDir;
use std::collections::HashSet;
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
        Self { root }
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

    fn enumerate(&self) -> Result<Vec<MediaDescriptor>, String> {
        if !self.root.exists() {
            return Err(format!("目录不存在: {}", self.root.display()));
        }

        // 严禁直接穿透读取 ~/Pictures/Photos Library.photoslibrary 内部文件（架构红线 3.0）
        if is_photos_library_path(&self.root) {
            return Err("不支持直接扫描 .photoslibrary 内部包，请改用「系统照片图库」数据源接入".into());
        }

        let mut raw_paths: Vec<PathBuf> = Vec::new();
        let mut mov_stems: HashSet<(PathBuf, String)> = HashSet::new();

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

            if is_supported_ext(&ext) {
                raw_paths.push(path);
            }
        }

        let mut descriptors = Vec::with_capacity(raw_paths.len());
        for path in raw_paths {
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let file_size = meta.len() as i64;
            if file_size <= 0 {
                continue;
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
            let taken_at = if created > 0 { created.min(mtime) } else { mtime };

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

            let mut subtypes: u32 = 0;
            if is_raw {
                subtypes |= SUBTYPE_RAW;
            }
            if !is_video && is_screenshot_filename(&lower_name, &ext) {
                subtypes |= SUBTYPE_SCREENSHOT;
            }
            if is_video && is_screen_recording_filename(&lower_name) {
                subtypes |= SUBTYPE_SCREEN_RECORDING;
            }

            // 同目录同名图片 + .mov 识别为本地 Live Photo 候选对
            let mut content_id = None;
            if !is_video && !is_raw {
                if let (Some(parent), Some(stem)) = (
                    path.parent(),
                    path.file_stem().and_then(|s| s.to_str()),
                ) {
                    let key = (parent.to_path_buf(), stem.to_ascii_lowercase());
                    if mov_stems.contains(&key) {
                        subtypes |= SUBTYPE_LIVE_PHOTO;
                        content_id = Some(format!("live:{}", key.1));
                    }
                }
            }

            descriptors.push(MediaDescriptor {
                source_type: "local".into(),
                external_id: path.to_string_lossy().into_owned(),
                filename,
                format_ext: ext,
                media_type,
                is_cloud_only: false,
                file_size,
                duration: 0.0,
                mtime,
                taken_at,
                width: 0,
                height: 0,
                media_subtypes: subtypes,
                content_id,
            });
        }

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

fn is_screen_recording_filename(lower_name: &str) -> bool {
    lower_name.starts_with("rpreplay")
        || lower_name.starts_with("screen recording")
        || lower_name.contains("录屏")
        || lower_name.contains("屏幕录制")
}
