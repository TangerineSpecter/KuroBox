//! All destructive operations use the same file inventory as the preview.
//! Paths are derived from AppState, never supplied by the webview.
use crate::state::{AppState, THUMB_CACHE_MARKER_FILE};
use serde::Serialize;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Classifier,
    TextSearch,
    Ocr,
    Paint,
    Database,
    Index,
    Thumb,
    Studio,
    Temp,
    Marker,
    Unknown,
    Web,
}
use Kind::*;
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Classifier => "照片分类模型",
            TextSearch => "自然语言搜图模型",
            Ocr => "图内文字识别模型",
            Paint => "漫画上色模型",
            Database => "扫描记录与设置",
            Index => "照片搜索",
            Thumb => "缩略图",
            Studio => "高清预览与上色",
            Temp => "临时文件",
            Marker => "版本信息",
            Unknown => "其他文件（保留）",
            Web => "网页数据（系统管理）",
        }
    }
    fn cache(self) -> bool {
        matches!(self, Thumb | Studio | Temp)
    }
}
#[derive(Serialize, Default)]
pub struct Report {
    total: u64,
    cache: u64,
    managed: u64,
    search: u64,
    classifier: u64,
    text_search: u64,
    paint: u64,
    details: Vec<Detail>,
    warnings: Vec<String>,
    released: u64,
    reset: bool,
}
#[derive(Serialize)]
struct Detail {
    label: &'static str,
    path: PathBuf,
    bytes: u64,
}
struct Entry {
    path: PathBuf,
    root: PathBuf,
    kind: Kind,
    id: (u64, u64),
    bytes: u64,
    used: SystemTime,
    modified: SystemTime,
    asset: Option<i64>,
}
#[derive(Default)]
struct Inventory {
    files: Vec<Entry>,
    dirs: Vec<PathBuf>,
    warnings: Vec<String>,
}
fn hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())
}
fn rel_posix(rel: &Path) -> String {
    rel.to_string_lossy().replace('\\', "/")
}
fn classify(base: Kind, rel: &Path) -> (Kind, Option<i64>) {
    let posix = rel_posix(rel);
    let name = posix.as_str();
    let first = name.split('/').next().unwrap_or("");
    if matches!(base, Database | Classifier | Ocr | Paint | Studio)
        && first.starts_with(".kuro-work-")
        && first.len() == 17
        && first[11..].bytes().all(|c| c.is_ascii_alphanumeric())
    {
        return (Temp, None);
    }
    let k = match base {
        Thumb if name == THUMB_CACHE_MARKER_FILE => Marker,
        Thumb => {
            if let Some(id) = name
                .strip_prefix("hd/")
                .unwrap_or(name)
                .strip_suffix(".jpg")
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|v| *v > 0)
            {
                return (Thumb, Some(id));
            }
            Unknown
        }
        Studio => {
            if let Some(n) = name.strip_suffix(".png") {
                let mut it = n.split('-');
                if let (Some(id), Some(version), Some(key), None) = (
                    it.next().and_then(|v| v.parse::<i64>().ok()),
                    it.next(),
                    it.next(),
                    it.next(),
                ) {
                    if hex(version) && (key == "original" || hex(key)) {
                        return (Studio, Some(id));
                    }
                }
            }
            Unknown
        }
        Classifier => match name {
            "photos.usearch" => Index,
            "photos.tmp" => Temp,
            "NOTICE"
            | "LICENSE"
            | "SigLIPImage.mlpackage/Manifest.json"
            | "SigLIPImage.mlpackage/Data/com.apple.CoreML/model.mlmodel"
            | "SigLIPImage.mlpackage/Data/com.apple.CoreML/weights/weight.bin"
            | "siglip2-vision.onnx"
            | "siglip2-vision.onnx.data" => Classifier,
            "vocab_zh_en.json"
            | "SigLIPText.mlpackage/Manifest.json"
            | "SigLIPText.mlpackage/Data/com.apple.CoreML/model.mlmodel"
            | "SigLIPText.mlpackage/Data/com.apple.CoreML/weights/weight.bin"
            | "siglip2-text-zh-en.onnx"
            | "siglip2-text-zh-en.onnx.data" => TextSearch,
            "SigLIPImage.mlpackage/Manifest.part"
            | "SigLIPImage.mlpackage/Data/com.apple.CoreML/model.part"
            | "SigLIPImage.mlpackage/Data/com.apple.CoreML/weights/weight.part" => Temp,
            _ => Unknown,
        },
        Ocr if matches!(
            name,
            "ch_PP-OCRv4_det_infer.onnx" | "ch_PP-OCRv4_rec_infer.onnx" | "ppocr_keys_v1.txt"
        ) =>
        {
            Ocr
        }
        Paint
            if matches!(
                name,
                "colorizer-ref-fp16.onnx"
                    | "null-tokens.bin"
                    | "ref-encoder-fp16.onnx"
                    | "meta.json"
            ) =>
        {
            Paint
        }
        Database
            if matches!(
                name,
                "kurobox.db" | "kurobox.db-wal" | "kurobox.db-shm" | "kurobox.db-journal"
            ) =>
        {
            Database
        }
        Web => Web,
        _ => Unknown,
    };
    (k, None)
}
fn warn(list: &mut Vec<String>, path: &Path, err: impl std::fmt::Display) {
    if list.len() < 10 {
        list.push(format!("{} · {err}", path.display()))
    }
}
#[cfg(unix)]
fn identity(m: &fs::Metadata, _path: &Path) -> (u64, u64) {
    (m.dev(), m.ino())
}
#[cfg(windows)]
fn identity(m: &fs::Metadata, path: &Path) -> (u64, u64) {
    use std::hash::{Hash, Hasher};
    use std::os::windows::fs::MetadataExt;
    let mut path_hash = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut path_hash);
    let mut ver_hash = std::collections::hash_map::DefaultHasher::new();
    m.file_size().hash(&mut ver_hash);
    m.creation_time().hash(&mut ver_hash);
    m.last_write_time().hash(&mut ver_hash);
    (path_hash.finish(), ver_hash.finish())
}
#[cfg(not(any(unix, windows)))]
fn identity(m: &fs::Metadata, path: &Path) -> (u64, u64) {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    (hasher.finish(), m.len())
}
#[cfg(unix)]
fn file_bytes(m: &fs::Metadata) -> u64 {
    m.blocks() * 512
}
#[cfg(not(unix))]
fn file_bytes(m: &fs::Metadata) -> u64 {
    m.len()
}
#[cfg(unix)]
fn device_id(m: &fs::Metadata) -> u64 {
    m.dev()
}
#[cfg(not(unix))]
fn device_id(_m: &fs::Metadata) -> u64 {
    0
}
pub(crate) fn safe_root(p: &Path) -> bool {
    p.is_absolute()
        && p.ancestors().all(|a| {
            !a.is_symlink()
                || (a == Path::new("/var")
                    && a.read_link().is_ok_and(|v| v == Path::new("private/var")))
                || (a == Path::new("/tmp")
                    && a.read_link().is_ok_and(|v| v == Path::new("private/tmp")))
        })
}
impl Inventory {
    fn scan(s: &AppState, web: bool) -> Self {
        let mut inv = Self::default();
        let data = s.model_dir.parent().unwrap();
        for (path, k) in [
            (data.to_owned(), Database),
            (s.model_dir.clone(), Classifier),
            (s.model_dir.with_file_name("ppocr"), Ocr),
            (s.model_dir.with_file_name("colorunet"), Paint),
            (s.thumb_cache_dir.clone(), Thumb),
            (s.thumb_cache_dir.with_file_name("studio-v1"), Studio),
        ] {
            inv.root(&path, k);
        }
        if web {
            #[cfg(target_os = "macos")]
            if let Some(home) = dirs::home_dir() {
                for id in ["com.kurobox.photocleaner", "kurobox"] {
                    for sub in [
                        format!("Library/Caches/{id}/WebKit"),
                        format!("Library/WebKit/{id}"),
                        format!("Library/Caches/{id}/com.apple.e5rt.e5bundlecache"),
                        format!("Library/HTTPStorages/{id}"),
                    ] {
                        inv.root(&home.join(sub), Web);
                    }
                }
                let old = home.join("Library/Application Support/KuroBox");
                if old != data && old.join("kurobox.db").is_file() {
                    inv.root(&old, Unknown)
                }
            }
            #[cfg(target_os = "windows")]
            {
                inv.root(&data.join("EBWebView"), Web);
            }
        }
        inv
    }
    fn root(&mut self, p: &Path, k: Kind) {
        if !safe_root(p) {
            warn(&mut self.warnings, p, "跳过链接或非固定路径");
            return;
        }
        match fs::symlink_metadata(p) {
            Ok(m) if m.is_dir() => self.walk(p, p, k, device_id(&m), 0),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => warn(&mut self.warnings, p, "目录不可读"),
        }
    }
    fn walk(&mut self, root: &Path, dir: &Path, k: Kind, dev: u64, depth: u8) {
        if depth > 24 {
            warn(&mut self.warnings, dir, "目录过深");
            return;
        }
        let entries = match fs::read_dir(dir) {
            Ok(v) => v,
            Err(e) => {
                warn(&mut self.warnings, dir, e);
                return;
            }
        };
        for child in entries {
            let p = match child {
                Ok(e) => e.path(),
                Err(e) => {
                    warn(&mut self.warnings, dir, e);
                    continue;
                }
            };
            if k == Database
                && matches!(
                    p.file_name().and_then(|v| v.to_str()),
                    Some(
                        "siglip2"
                            | "colorunet"
                            | "ppocr"
                            | ".cleanup-pending"
                            | "cache"
                            | "EBWebView"
                            | ".instance.lock"
                    )
                )
            {
                continue;
            }
            let m = match fs::symlink_metadata(&p) {
                Ok(v) => v,
                Err(e) => {
                    warn(&mut self.warnings, &p, e);
                    continue;
                }
            };
            if device_id(&m) != dev || m.is_symlink() {
                warn(&mut self.warnings, &p, "已跳过链接或挂载点");
                continue;
            }
            let rel = p.strip_prefix(root).unwrap();
            let rel_str = rel_posix(rel);
            let (kind, asset) = classify(k, rel);
            if m.is_dir() {
                self.walk(root, &p, k, dev, depth + 1);
                if kind == Temp
                    || matches!(
                        rel_str.as_str(),
                        "SigLIPImage.mlpackage"
                            | "SigLIPImage.mlpackage/Data"
                            | "SigLIPImage.mlpackage/Data/com.apple.CoreML"
                            | "SigLIPImage.mlpackage/Data/com.apple.CoreML/weights"
                            | "SigLIPText.mlpackage"
                            | "SigLIPText.mlpackage/Data"
                            | "SigLIPText.mlpackage/Data/com.apple.CoreML"
                            | "SigLIPText.mlpackage/Data/com.apple.CoreML/weights"
                            | "hd"
                    ) && matches!(k, Classifier | TextSearch | Thumb)
                {
                    self.dirs.push(p)
                }
            } else if m.is_file() {
                let modified = m.modified().unwrap_or(SystemTime::now());
                let id = identity(&m, &p);
                self.files.push(Entry {
                    path: p,
                    root: root.to_owned(),
                    kind,
                    id,
                    bytes: file_bytes(&m),
                    modified,
                    used: m.accessed().unwrap_or(modified).max(modified),
                    asset,
                });
            }
        }
    }
    fn report(&self) -> Report {
        let mut r = Report {
            warnings: self.warnings.clone(),
            ..Default::default()
        };
        let mut seen = HashSet::new();
        let mut rows = HashMap::new();
        for f in &self.files {
            if !seen.insert(f.id) {
                continue;
            }
            r.total += f.bytes;
            if !matches!(f.kind, Unknown | Web) {
                r.managed += f.bytes;
            }
            if f.kind == Index {
                r.search += f.bytes;
            }
            if f.kind.cache() {
                r.cache += f.bytes
            }
            match f.kind {
                Classifier => r.classifier += f.bytes,
                TextSearch | Ocr => r.text_search += f.bytes,
                Paint => r.paint += f.bytes,
                _ => (),
            }
            let path = match f.kind {
                Index | Unknown => f.path.clone(),
                _ => f.root.clone(),
            };
            *rows.entry((f.kind.label(), path)).or_insert(0) += f.bytes;
        }
        r.details = rows
            .into_iter()
            .map(|((label, path), bytes)| Detail { label, path, bytes })
            .collect();
        r.details
            .sort_by(|a, b| (&a.label, &a.path).cmp(&(&b.label, &b.path)));
        r
    }
    fn remove(&self, accept: impl Fn(&Entry) -> bool, all: bool) -> Vec<String> {
        let mut errors = vec![];
        // 对同一父目录仅校验一次祖先符号链接，消除 5 万缩略图场景下的 40 万次冗余 lstat
        let mut verified_parents: HashMap<PathBuf, bool> = HashMap::new();
        for f in self.files.iter().filter(|f| accept(f)) {
            let p = &f.path;
            let parent_ok = match p.parent() {
                Some(par) => *verified_parents
                    .entry(par.to_path_buf())
                    .or_insert_with(|| safe_root(par)),
                None => false,
            };
            let check = fs::symlink_metadata(p);
            match check {
                Ok(m)
                    if parent_ok
                        && m.is_file()
                        && !m.file_type().is_symlink()
                        && identity(&m, p) == f.id
                        && m.modified().ok() == Some(f.modified) =>
                {
                    if let Err(e) = fs::remove_file(p) {
                        warn(&mut errors, p, e)
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                _ => warn(&mut errors, p, "文件已变化，已保留"),
            }
        }
        for dir in &self.dirs {
            if (all
                || dir
                    .components()
                    .any(|v| v.as_os_str().to_string_lossy().starts_with(".kuro-work-")))
                && safe_root(dir)
            {
                let _ = fs::remove_dir(dir);
            }
        }
        errors
    }
}
pub(crate) fn remove_kind(s: &AppState, kind: Kind) -> Result<(), String> {
    let mut inv = Inventory::default();
    let (root, scan_kind) = match kind {
        Paint => (s.model_dir.with_file_name("colorunet"), Paint),
        Classifier | TextSearch => (s.model_dir.clone(), Classifier),
        Thumb => (s.thumb_cache_dir.clone(), Thumb),
        Studio => (s.thumb_cache_dir.with_file_name("studio-v1"), Studio),
        _ => return Err("无效的清理范围".into()),
    };
    inv.root(&root, scan_kind);
    let errors = inv.remove(
        |f| f.kind == kind || f.kind == Temp || (kind == Classifier && f.kind == Index),
        true,
    );
    if let Some(e) = errors.first().or(inv.warnings.first()) {
        return Err(e.clone());
    }
    Ok(())
}
pub(crate) fn work(dir: &Path) -> Result<tempfile::TempDir, String> {
    if !safe_root(dir) {
        return Err("请检查应用目录是否包含链接".into());
    }
    tempfile::Builder::new()
        .prefix(".kuro-work-")
        .tempdir_in(dir)
        .map_err(|e| e.to_string())
}

// Stage a complete sibling on the same filesystem. Only a vetted old package may
// end up inside the temporary directory that TempDir removes on return.
pub(crate) fn publish_package(next: &Path, current: &Path, allowed: &[&str]) -> Result<(), String> {
    fn check(dir: &Path, root: &Path, allowed: &[&str]) -> Result<(), String> {
        let dev = device_id(&fs::symlink_metadata(root).map_err(err)?);
        for child in fs::read_dir(dir).map_err(err)? {
            let path = child.map_err(err)?.path();
            let rel = path.strip_prefix(root).map_err(err)?;
            let rel_str = rel_posix(rel);
            let metadata = fs::symlink_metadata(&path).map_err(err)?;
            if device_id(&metadata) == dev
                && metadata.is_dir()
                && allowed
                    .iter()
                    .any(|file| Path::new(file).starts_with(rel) && Path::new(file) != rel)
            {
                check(&path, root, allowed)?;
            } else if !metadata.is_file()
                || device_id(&metadata) != dev
                || !allowed.iter().any(|file| *file == rel_str)
            {
                return Err(format!(
                    "模型目录内有其他文件，已保留原版本 · {}",
                    path.display()
                ));
            }
        }
        Ok(())
    }
    if !safe_root(current) || !safe_root(next) {
        return Err("模型路径异常".into());
    }
    if !current.try_exists().map_err(err)? {
        return fs::rename(next, current).map_err(err);
    }
    check(current, current, allowed)?;
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, CString};
        use std::os::unix::ffi::OsStrExt;
        let src = CString::new(next.as_os_str().as_bytes()).map_err(err)?;
        let dst = CString::new(current.as_os_str().as_bytes()).map_err(err)?;
        extern "C" {
            fn renamex_np(src: *const c_char, dst: *const c_char, flags: u32) -> i32;
        }
        const RENAME_SWAP: u32 = 2;
        // macOS renamex_np exchanges both directory entries or changes neither.
        if unsafe { renamex_np(src.as_ptr(), dst.as_ptr(), RENAME_SWAP) } != 0 {
            return Err(format!(
                "模型切换失败，原版本已保留 · {}",
                std::io::Error::last_os_error()
            ));
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let backup = next.with_file_name(".kuro-old-swap");
        let _ = fs::remove_dir_all(&backup);
        fs::rename(current, &backup).map_err(|e| format!("模型切换失败，原版本已保留 · {e}"))?;
        if let Err(e) = fs::rename(next, current) {
            let _ = fs::rename(&backup, current);
            return Err(format!("模型切换失败，原版本已保留 · {e}"));
        }
        let _ = fs::rename(&backup, next);
    }
    Ok(())
}

fn maintenance(s: &AppState, orphans: bool) -> Result<bool, String> {
    let _guard = s.tasks.try_write().map_err(|_| "忙碌")?;
    if pending(s).exists() {
        return Ok(false);
    }
    let cfg =
        s.db.get_setting("app_settings_v1")?
            .and_then(|v| serde_json::from_str::<super::settings::AppSettingsDto>(&v).ok())
            .unwrap_or_default();
    let budget = match cfg.studio_cache_mb {
        0 => 1024,
        v => v.min(16384),
    } as u64
        * 1024
        * 1024;
    let age = Duration::from_secs(
        86400
            * match cfg.studio_days {
                0 => 7,
                v => v.min(365),
            } as u64,
    );
    let ids = if orphans {
        Some(s.db.with_conn(|c| {
            let mut stmt = c.prepare("SELECT id FROM assets WHERE deleted_at IS NULL")?;
            let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
            rows.collect::<Result<HashSet<_>, _>>()
        })?)
    } else {
        None
    };
    let mut inv = Inventory::scan(s, false);
    inv.files.sort_by_key(|f| std::cmp::Reverse(f.used));
    let mut remaining = budget;
    let mut retry = false;
    let mut discard = HashSet::new();
    for f in &inv.files {
        if !f.kind.cache() {
            continue;
        }
        let orphan = ids
            .as_ref()
            .is_some_and(|ids| f.asset.is_some_and(|id| !ids.contains(&id)));
        let expired = f.kind == Studio && f.modified.elapsed().unwrap_or_default() > age;
        // Avoid evicting the just-created preview before the webview has read it.
        let recent = f.used.elapsed().unwrap_or_default() < Duration::from_secs(60);
        if orphan || f.kind == Temp || (!recent && (expired || f.bytes > remaining)) {
            discard.insert(&f.path);
        } else {
            retry |= recent && (expired || f.bytes > remaining);
            remaining = remaining.saturating_sub(f.bytes)
        }
    }
    let errors = inv.remove(|f| discard.contains(&f.path), false);
    if !errors.is_empty() {
        tracing::warn!("缓存回收未完成，{} 项失败", errors.len())
    }
    Ok(retry)
}

pub(crate) fn schedule(s: &AppState, scan: bool) {
    use std::sync::atomic::Ordering;
    if scan {
        s.orphans.store(true, Ordering::Release)
    }
    if s.maintenance.swap(true, Ordering::AcqRel) {
        return;
    }
    let s = s.clone();
    tauri::async_runtime::spawn(async move {
        let mut busy_backoff_secs: u64 = 3;
        loop {
            tokio::time::sleep(Duration::from_secs(busy_backoff_secs)).await;
            let check = s.orphans.swap(false, Ordering::AcqRel);
            let worker = s.clone();
            let result = tauri::async_runtime::spawn_blocking(move || maintenance(&worker, check))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            match result {
                Err(e) if e == "忙碌" => {
                    if check {
                        s.orphans.store(true, Ordering::Release)
                    }
                    busy_backoff_secs = (busy_backoff_secs * 2).min(30);
                    continue;
                }
                Err(e) => tracing::warn!("缓存回收延后 {e}"),
                Ok(true) => {
                    busy_backoff_secs = 3;
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    continue;
                }
                Ok(false) => (),
            }
            s.maintenance.store(false, Ordering::Release);
            if s.orphans.load(Ordering::Acquire) {
                schedule(&s, false)
            }
            break;
        }
    });
}

pub(crate) fn pending(s: &AppState) -> PathBuf {
    s.model_dir.with_file_name(".cleanup-pending")
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub async fn storage_report(state: State<'_, AppState>) -> Result<Report, String> {
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || Inventory::scan(&s, true).report())
        .await
        .map_err(err)
}

#[tauri::command]
pub fn storage_pending(state: State<'_, AppState>) -> bool {
    pending(&state).exists()
}

#[tauri::command]
pub fn dismiss_cleanup(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let _g = state.tasks.try_write().map_err(|_| "请稍后重试")?;
    let marker = pending(&state);
    if !safe_root(&marker) || fs::read(&marker).map_err(err)? != b"KuroBox cleanup v1" {
        return Err("清理状态异常".into());
    }
    fs::remove_file(marker).map_err(err)?;
    app.restart()
}

#[cfg(target_os = "macos")]
fn clear_web(window: tauri::WebviewWindow, full: bool) -> Result<(), String> {
    use std::sync::mpsc::{channel, Sender};
    extern "C" {
        fn kuro_clear_site_data(
            view: *mut std::ffi::c_void,
            full: bool,
            ctx: *mut std::ffi::c_void,
            done: extern "C" fn(*mut std::ffi::c_void),
        );
    }
    extern "C" fn done(ctx: *mut std::ffi::c_void) {
        // WKWebsiteDataStore calls its completion handler once on the main queue.
        let tx = unsafe { Box::from_raw(ctx.cast::<Sender<()>>()) };
        let _ = tx.send(());
    }
    let (tx, rx) = channel::<()>();
    window
        .with_webview(move |view| unsafe {
            kuro_clear_site_data(
                view.inner().cast(),
                full,
                Box::into_raw(Box::new(tx)).cast(),
                done,
            )
        })
        .map_err(err)?;
    rx.recv_timeout(Duration::from_secs(30))
        .map_err(|_| "未能确认网页数据清理结果，请重试".to_string())
}

fn reset(s: &AppState) -> Result<Option<String>, String> {
    s.db.reset_library_index()?;
    let compact = s.db.with_conn(|conn| {
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        let free: i64 = conn.query_row("PRAGMA freelist_count", [], |row| row.get(0))?;
        if free >= 256 {
            conn.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        }
        Ok(())
    });
    Ok(compact
        .err()
        .map(|e| format!("记录已清空，数据库空间回收延后 · {e}")))
}

fn mark_pending(s: &AppState) -> Result<(), String> {
    let marker = pending(s);
    if !safe_root(&marker) {
        return Err("清理路径异常".into());
    }
    if !marker.exists() {
        use std::io::Write;
        // A crash or ENOSPC must never leave a partial marker that blocks startup.
        let staging = work(marker.parent().ok_or("清理路径异常")?)?;
        let mut file = tempfile::NamedTempFile::new_in(staging.path()).map_err(err)?;
        file.write_all(b"KuroBox cleanup v1").map_err(err)?;
        file.as_file().sync_all().map_err(err)?;
        file.persist_noclobber(&marker).map_err(err)?;
    } else if fs::read(&marker).map_err(err)? != b"KuroBox cleanup v1" {
        return Err("清理状态异常".into());
    }
    Ok(())
}
fn wipe(s: &AppState) -> Result<(), String> {
    mark_pending(s)?;
    let marker = pending(s);
    crate::engine::semantic::text::unload_cached_encoder();
    #[cfg(target_os = "windows")]
    {
        crate::platform::windows::vision::unload_cached();
        crate::platform::windows::ocr::unload_cached();
    }
    super::studio::release_model()?;
    s.db.detach()?;
    let inv = Inventory::scan(s, false);
    let errors = inv.remove(|f| !matches!(f.kind, Unknown | Web), true);
    let after = Inventory::scan(s, false);
    if let Some(e) = errors.first().or(after.warnings.first()) {
        return Err(e.clone());
    }
    if let Some(f) = after.files.iter().find(|f| f.kind != Unknown) {
        return Err(format!("仍有文件未删除 · {}", f.path.display()));
    }
    for dir in [
        s.thumb_cache_dir.clone(),
        s.thumb_cache_dir.with_file_name("studio-v1"),
        s.model_dir.clone(),
        s.model_dir.with_file_name("ppocr"),
        s.model_dir.with_file_name("colorunet"),
    ] {
        if safe_root(&dir) {
            let _ = fs::remove_dir(dir);
        }
    }
    fs::remove_file(marker).map_err(err)?;
    Ok(())
}

#[tauri::command]
pub async fn clean_storage(
    app: AppHandle,
    #[allow(unused_variables)] window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    action: String,
) -> Result<Report, String> {
    if !matches!(action.as_str(), "cache" | "reset" | "wipe") {
        return Err("无效的清理操作".into());
    }
    let s = state.inner().clone();
    let guard = s
        .tasks
        .clone()
        .try_write_owned()
        .map_err(|_| "正在扫描、加载或处理图片，请稍后重试")?;
    tauri::async_runtime::spawn_blocking(move || {
        let _studio = super::studio::exclusive()?;
        let full = action == "wipe";
        if !full && pending(&s).exists() {
            return Err("请先结束上次清理".to_string());
        }
        let before = Inventory::scan(&s, true).report();
        if full {
            mark_pending(&s)?;
        }
        let mut errors = vec![];
        #[cfg(target_os = "macos")]
        if let Err(e) = clear_web(window, full) {
            if full {
                return Err(e);
            }
            errors.push(e);
        }
        if full {
            wipe(&s)?;
            // Do not allow a pending thumbnail or settings write to recreate data before exit.
            std::mem::forget(guard);
            app.exit(0);
            return Ok(Report::default());
        }
        let resetting = action == "reset";
        if resetting {
            if let Some(warning) = reset(&s)? {
                errors.push(warning);
            }
        }
        let inv = Inventory::scan(&s, false);
        errors.extend(inv.remove(|f| f.kind.cache() || (resetting && f.kind == Index), false));
        let mut after = Inventory::scan(&s, true).report();
        after.reset = resetting;
        if !inv.warnings.is_empty() {
            errors.extend(inv.warnings);
        }
        if before.warnings.is_empty() && after.warnings.is_empty() {
            after.released = before.total.saturating_sub(after.total);
        } else {
            errors.extend(before.warnings);
        }
        for error in errors {
            if !after.warnings.contains(&error) {
                after.warnings.push(error);
            }
        }
        drop(guard);
        Ok(after)
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database as Db;
    fn fixture(root: &Path) -> AppState {
        let db = Db::open(&root.join("data/kurobox.db")).unwrap();
        let mut s = AppState::new(db, root.join("cache/thumbs"));
        s.model_dir = root.join("data/siglip2");
        fs::create_dir_all(&s.model_dir).unwrap();
        fs::create_dir_all(root.join("data/colorunet")).unwrap();
        fs::create_dir_all(root.join("cache/studio-v1")).unwrap();
        s.db.with_conn(|c|c.execute_batch("INSERT OR IGNORE INTO assets(id,source_type,external_id,filename,file_size,mtime,reviewed) VALUES(1,'local','sample','sample',4,1,1);
        INSERT OR IGNORE INTO semantic_vectors VALUES(1,'fixture',zeroblob(1536),'version','[]');
        INSERT OR IGNORE INTO asset_analysis(asset_id,feature_vec) VALUES(1,zeroblob(4096));
        INSERT OR IGNORE INTO app_settings VALUES('theme','dark');")).unwrap();
        s
    }
    fn put(p: &Path) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![55u8; 16384]).unwrap();
    }
    #[test]
    fn inventory_and_cache_keep_search_across_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        let s = fixture(d);
        #[cfg(unix)]
        {
            let lock = fs::File::open(d.join("data")).unwrap();
            lock.try_lock().unwrap();
            assert!(fs::File::open(d.join("data")).unwrap().try_lock().is_err());
        }
        let models = [
            d.join("data/colorunet/null-tokens.bin"),
            s.model_dir.join("SigLIPImage.mlpackage/Manifest.json"),
            s.model_dir.join("SigLIPText.mlpackage/Manifest.json"),
            s.model_dir.join("vocab_zh_en.json"),
        ];
        let index = s.model_dir.join("photos.usearch");
        let unknown = d.join("cache/thumbs/user.jpg");
        let pic = d.join(format!("cache/studio-v1/1-{}-original.png", "a".repeat(64)));
        for p in [
            &models[0],
            &models[1],
            &models[2],
            &models[3],
            &index,
            &unknown,
            &pic,
            &s.thumb_cache_path(1),
            &s.thumb_hd_cache_path(1),
        ] {
            put(p)
        }
        let inv = Inventory::scan(&s, false);
        let r = inv.report();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let block = file_bytes(&fs::metadata(&models[1]).unwrap());
        assert_eq!(r.classifier, block);
        assert_eq!(r.text_search, 2 * block);
        assert_eq!(r.cache, 3 * file_bytes(&fs::metadata(&pic).unwrap()));
        assert!(inv.remove(|f| f.kind.cache(), false).is_empty());
        assert_eq!(Inventory::scan(&s, false).report().cache, 0);
        assert!(
            !pic.exists()
                && index.exists()
                && unknown.exists()
                && models.iter().all(|p| p.exists())
        );
        drop(s);
        let db = Db::open(&d.join("data/kurobox.db")).unwrap();
        let n:i64=db.with_conn(|c|c.query_row("SELECT count(*) FROM assets a JOIN semantic_vectors v ON a.id=v.asset_id JOIN asset_analysis b ON b.asset_id=a.id WHERE reviewed=1",[],|r|r.get(0))).unwrap();
        assert_eq!(n, 1);
    }
    #[test]
    fn task_lock_orphans_and_crash_leftovers() {
        let tmp = tempfile::tempdir().unwrap();
        let s = fixture(tmp.path());
        let stale = work(&s.model_dir).unwrap().keep();
        put(&stale.join("download.zip"));
        put(&s.thumb_cache_path(1));
        put(&s.thumb_cache_path(2));
        let task = s.begin_task().unwrap();
        assert!(maintenance(&s, true).is_err());
        assert!(stale.exists());
        drop(task);
        maintenance(&s, false).unwrap();
        assert!(!stale.exists());
        assert!(s.thumb_cache_path(2).exists());
        maintenance(&s, true).unwrap();
        assert!(!s.thumb_cache_path(2).exists());
        assert!(s.thumb_cache_path(1).exists());
    }
    #[test]
    fn replacement_and_symlink_are_never_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let s = fixture(tmp.path());
        let outside = tmp.path().join("user/1.jpg");
        put(&outside);
        put(&s.thumb_cache_path(1));
        let inv = Inventory::scan(&s, false);
        fs::rename(s.thumb_cache_path(1), tmp.path().join("moved")).unwrap();
        put(&s.thumb_cache_path(1));
        assert!(!inv.remove(|f| f.kind.cache(), false).is_empty());
        assert!(s.thumb_cache_path(1).exists());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.parent().unwrap(), s.thumb_cache_dir.join("hd"))
                .unwrap();
            let inv = Inventory::scan(&s, false);
            assert!(!inv.warnings.is_empty());
            inv.remove(|f| f.kind.cache(), false);
            assert!(outside.exists());
        }
    }
    #[test]
    fn reset_rolls_back_and_wipe_resumes() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        let s = fixture(d);
        s.db.with_conn(|c|c.execute_batch("CREATE TRIGGER fail_reset BEFORE DELETE ON assets BEGIN SELECT RAISE(ABORT,'test'); END;")).unwrap();
        assert!(reset(&s).is_err());
        assert_eq!(
            s.db.with_conn(
                |c| c.query_row("SELECT count(*) FROM asset_analysis", [], |r| r
                    .get::<_, i64>(0))
            )
            .unwrap(),
            1
        );
        s.db.with_conn(|c| c.execute_batch("DROP TRIGGER fail_reset"))
            .unwrap();
        reset(&s).unwrap();
        assert_eq!(s.db.get_setting("theme").unwrap().as_deref(), Some("dark"));
        assert_eq!(
            s.db.with_conn(
                |c| c.query_row("SELECT count(*) FROM semantic_vectors", [], |r| r
                    .get::<_, i64>(0))
            )
            .unwrap(),
            0
        );
        let original = d.join("user/原图.jpg");
        let exported = d.join("user/导出.png");
        let imported = d.join("Downloads/ColorUNet-offline.zip");
        let unknown = d.join("data/colorunet/personal.png");
        for p in [
            &original,
            &exported,
            &imported,
            &unknown,
            &s.thumb_cache_path(1),
            &s.model_dir.join("photos.usearch"),
            &s.model_dir.join("SigLIPText.mlpackage/Manifest.json"),
            &s.model_dir.join("vocab_zh_en.json"),
            &d.join("data/colorunet/null-tokens.bin"),
        ] {
            put(p)
        }
        fs::write(pending(&s), b"KuroBox cleanup v1").unwrap();
        maintenance(&s, true).unwrap();
        assert!(s.thumb_cache_path(1).exists());
        wipe(&s).unwrap();
        assert!(!pending(&s).exists());
        assert!(Inventory::scan(&s, false)
            .files
            .iter()
            .all(|f| f.kind == Unknown));
        for p in [original, exported, imported, unknown] {
            assert_eq!(fs::read(p).unwrap(), vec![55u8; 16384]);
        }
    }

    #[test]
    fn package_switch_is_atomic_and_preserves_unknown_files() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("current");
        let next = tmp.path().join("ready");
        for (folder, bytes) in [(&old, b"old"), (&next, b"new")] {
            fs::create_dir(folder).unwrap();
            fs::write(folder.join("model"), bytes).unwrap();
        }
        publish_package(&next, &old, &["model"]).unwrap();
        assert_eq!(fs::read(old.join("model")).unwrap(), b"new");
        assert_eq!(fs::read(next.join("model")).unwrap(), b"old");
        put(&old.join("user.jpg"));
        assert!(publish_package(&next, &old, &["model"]).is_err());
        assert_eq!(fs::read(old.join("model")).unwrap(), b"new");
        assert!(old.join("user.jpg").exists());
    }
    #[test]
    fn budget_and_expiration_apply_only_to_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let s = fixture(tmp.path());
        let cfg = super::super::settings::AppSettingsDto {
            studio_cache_mb: 1,
            studio_days: 1,
            ..Default::default()
        };
        s.db.set_setting("app_settings_v1", &serde_json::to_string(&cfg).unwrap())
            .unwrap();
        let photo = tmp
            .path()
            .join(format!("cache/studio-v1/1-{}-original.png", "f".repeat(64)));
        let index = s.model_dir.join("photos.usearch");
        put(&photo);
        put(&index);
        let old = s.thumb_cache_path(1);
        let new = s.thumb_cache_path(2);
        for file in [&old, &new] {
            fs::write(file, vec![42; 800_000]).unwrap()
        }
        for (file, secs) in [(&photo, 100000), (&old, 300), (&new, 150)] {
            let time = SystemTime::now() - Duration::from_secs(secs);
            fs::File::options()
                .write(true)
                .open(file)
                .unwrap()
                .set_times(fs::FileTimes::new().set_accessed(time).set_modified(time))
                .unwrap();
        }
        maintenance(&s, false).unwrap();
        assert!(index.exists() && new.exists());
        assert!(!old.exists() && !photo.exists());
    }
}
