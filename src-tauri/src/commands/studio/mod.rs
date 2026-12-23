mod export;
use crate::{
    engine::{
        colorunet::{self, Model},
        ink,
    },
    protocol::thumb,
    state::AppState,
};
use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

static LOCK: Mutex<()> = Mutex::new(());
static JOB: Mutex<Option<(u64, AppHandle)>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);
static MODEL: Mutex<Option<Model>> = Mutex::new(None);
pub(super) fn exclusive() -> Result<MutexGuard<'static, ()>, String> {
    LOCK.try_lock()
        .map_err(|_| "正在处理其他图片，请稍后重试".into())
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn active() -> bool {
    !CANCEL.load(Ordering::Acquire)
}
fn check() -> Result<(), String> {
    if active() {
        Ok(())
    } else {
        Err("已取消".into())
    }
}
fn notify(label: &str, fraction: f64) {
    if let Ok(job) = JOB.lock() {
        if let Some((id, app)) = job.as_ref() {
            let _ = app.emit("studio-progress", (*id, label, fraction));
        }
    }
}
#[cfg(target_os = "macos")]
extern "C" fn progress(id: u64, fraction: f64) -> bool {
    let Ok(job) = JOB.lock() else { return false };
    let Some((current, app)) = job.as_ref() else {
        return false;
    };
    if id != *current || !active() {
        return false;
    }
    if fraction >= 0. {
        let _ = app.emit("studio-progress", (id, "从 iCloud 加载", fraction));
    }
    true
}
struct Cleanup;
impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Ok(mut slot) = JOB.lock() {
            *slot = None
        }
    }
}

#[tauri::command]
pub fn studio_cancel(job: u64) {
    if let Ok(slot) = JOB.lock() {
        if slot.as_ref().is_some_and(|x| x.0 == job) {
            CANCEL.store(true, Ordering::Release)
        }
    }
}
#[derive(Deserialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum Action {
    Original,
    Raw,
    Preview,
    Paint,
    Save,
    Photos,
    Folder,
    Adjacent,
    Install,
    Import,
    Clear,
    Remove,
    Manual,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    job: u64,
    action: Action,
    ids: Vec<i64>,
    #[serde(default)]
    network: bool,
    #[serde(default)]
    reference: bool,
    cover: Option<i64>,
    manual: Option<bool>,
    side: Option<u32>,
    strength: Option<u8>,
    format: Option<String>,
    quality: Option<u8>,
    #[serde(default)]
    copy_color: bool,
    #[serde(default)]
    repaint_ids: std::collections::HashSet<i64>,
    #[serde(default)]
    skip_done: bool,
    #[serde(default)]
    tree: bool,
    #[serde(default)]
    zip: bool,
    #[serde(default)]
    reveal: bool,
}
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    key: String,
    message: String,
    errors: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    installed: bool,
    encoder: bool,
    bytes: u64,
    tags: Vec<String>,
    loaded: Option<String>,
    history: Vec<String>,
    done: bool,
    manual: Option<bool>,
}
fn cache(s: &AppState) -> PathBuf {
    s.thumb_cache_dir.with_file_name("studio-v1")
}
fn models(s: &AppState) -> PathBuf {
    s.model_dir.with_file_name("colorunet")
}
pub(super) fn clear_cache(s: &AppState) -> Result<(), String> {
    super::storage::remove_kind(s, super::storage::Kind::Studio)
}
pub(crate) fn release_model() -> Result<(), String> {
    *MODEL.lock().map_err(err)? = None;
    Ok(())
}
fn prune(s: &AppState) {
    super::storage::schedule(s, false);
}
struct Asset {
    id: i64,
    source: String,
    path: String,
    name: String,
    root: String,
    version: String,
    tags: Vec<String>,
    done: bool,
    manual: Option<bool>,
}
fn asset(s: &AppState, id: i64) -> Result<Asset, String> {
    s.db.with_conn(|c| {
        c.query_row(
            "SELECT a.source_type,a.external_id,a.filename,COALESCE(a.source_root,''),a.mtime,a.file_size,
             (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id=a.id),
             (SELECT manual FROM ink_analysis WHERE asset_id=a.id)
             FROM assets a WHERE a.id=?1 AND a.deleted_at IS NULL AND a.media_type='image'
             AND lower(a.filename) NOT LIKE '%.gif'",
            [id],|r| {
                let path:String=r.get(1)?;
                let version = blake3::hash(format!("{path}:{}:{}", r.get::<_,i64>(4)?, r.get::<_,i64>(5)?).as_bytes()).to_hex().to_string();
                let done = c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM ink_outputs WHERE source=?1 AND version=?2)",
                    (&path,&version), |r|r.get(0),
                )?;
                Ok(Asset {
                    id, source:r.get(0)?,path,name:r.get(2)?,root:r.get(3)?,version,
                    tags:serde_json::from_str(&r.get::<_,String>(6)?).unwrap_or_default(),
                    done,manual:r.get(7)?,
                })
            }
        )
    }).map_err(|_|"图片不存在或格式不支持".into())
}
impl Asset {
    fn has(&self, t: &str) -> bool {
        self.tags.iter().any(|v| v == t)
    }
    fn verify(&self) -> Result<(), String> {
        if self.source == "local" {
            let meta = fs::metadata(&self.path).map_err(err)?;
            let mtime = meta
                .modified()
                .map_err(err)?
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let version = blake3::hash(format!("{}:{mtime}:{}", self.path, meta.len()).as_bytes());
            if !meta.is_file() || version.to_hex().as_str() != self.version {
                return Err("原图已变化，请先刷新图库".into());
            }
        }
        Ok(())
    }
    fn file(&self, s: &AppState, key: &str) -> PathBuf {
        cache(s).join(format!("{}-{}-{key}.png", self.id, self.version))
    }
}
pub fn read_preview(s: &AppState, id: i64, key: &str) -> Option<Vec<u8>> {
    if key != "original" && (key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    let a = asset(s, id).ok()?;
    a.verify().ok()?;
    fs::read(a.file(s, key)).ok()
}
#[tauri::command]
pub async fn studio_status(state: State<'_, AppState>, id: Option<i64>) -> Result<Status, String> {
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _task = s.begin_task()?;
        status(&s, id)
    })
    .await
    .map_err(err)?
}
pub(crate) fn cached_original_path(
    s: &AppState,
    id: i64,
    source: &str,
    path: &str,
    mtime: i64,
    file_size: i64,
) -> Result<PathBuf, ()> {
    if source == "local" {
        let meta = fs::metadata(path).map_err(|_| ())?;
        let disk_mtime = meta
            .modified()
            .map_err(|_| ())?
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if !meta.is_file() || disk_mtime != mtime as u64 || meta.len() != file_size as u64 {
            return Err(());
        }
    }
    let version = blake3::hash(format!("{path}:{mtime}:{file_size}").as_bytes())
        .to_hex()
        .to_string();
    Ok(cache(s).join(format!("{id}-{version}-original.png")))
}

// 旧版仅四个轻微偏色像素就会拦截。优先复查已缓存的原图，不触发 iCloud 下载。
pub(crate) fn recheck_cached_tone(s: &AppState, id: i64) -> Result<bool, String> {
    let stale: bool = s.db.with_conn(|c| {
        c.query_row(
            "SELECT EXISTS(SELECT 1 FROM ink_analysis WHERE asset_id=?1
             AND (tone='unknown' OR (tone='low_saturation' AND tone_version=1)))",
            [id],
            |r| r.get(0),
        )
    })?;
    if !stale {
        return Ok(false);
    }
    let Ok(a) = asset(s, id) else { return Ok(true) };
    if a.verify().is_err() {
        return Ok(true);
    }
    let paths = [
        a.file(s, "original"),
        s.thumb_hd_cache_path(id),
        s.thumb_cache_path(id),
    ];
    if let Some(img) = paths.iter().find_map(|p| image::open(p).ok()) {
        let tone = ink::tone(&img.into_rgb8());
        s.db.with_conn(|c| {
            c.execute(
                "UPDATE ink_analysis SET tone=?2,tone_version=2 WHERE asset_id=?1
             AND (tone='unknown' OR (tone='low_saturation' AND tone_version=1))",
                (id, tone),
            )
        })?;
        s.db.refresh_one_tag_set(id)?;
    }
    Ok(true)
}

fn status(s: &AppState, id: Option<i64>) -> Result<Status, String> {
    if let Some(id) = id {
        recheck_cached_tone(s, id)?;
    }
    let a = id.map(|i| asset(s, i)).transpose()?;
    if let Some(item) = &a {
        item.verify()?;
    }
    let history = if id.is_none() {
        s.db.with_conn(|c| {
            let mut q =
                c.prepare("SELECT target FROM ink_outputs ORDER BY created DESC LIMIT 20")?;
            let rows = q.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()
        })?
    } else {
        vec![]
    };
    Ok(Status {
        installed: colorunet::installed(&models(s), false),
        encoder: colorunet::installed(&models(s), true),
        bytes: if id.is_some() {
            0
        } else {
            fs::read_dir(cache(s))
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum()
        },
        loaded: a
            .as_ref()
            .filter(|a| a.file(s, "original").is_file())
            .map(|_| "original".to_owned()),
        done: a.as_ref().is_some_and(|x| x.done),
        manual: a.as_ref().and_then(|x| x.manual),
        tags: a.map(|a| a.tags).unwrap_or_default(),
        history,
    })
}

#[cfg(target_os = "macos")]
extern "C" {
    fn kuro_original(
        src: *const i8,
        dest: *const i8,
        local: bool,
        network: bool,
        raw: bool,
        id: u64,
        progress: extern "C" fn(u64, f64) -> bool,
    ) -> i32;
    fn kuro_save_copy(path: *const i8, out: *mut i8, len: usize) -> bool;
}

#[cfg(target_os = "macos")]
fn load(a: &Asset, dest: &Path, r: &Request, raw: bool) -> Result<(), String> {
    a.verify()?;
    let src = CString::new(a.path.as_bytes()).map_err(err)?;
    let file = CString::new(dest.as_os_str().as_encoded_bytes()).map_err(err)?;
    let network = r.network && !thumb::offline();
    check()?;
    let code = unsafe {
        kuro_original(
            src.as_ptr(),
            file.as_ptr(),
            a.source == "local",
            network,
            raw,
            r.job,
            progress,
        )
    };
    check()?;
    match code {
        0 => Ok(()),
        -2 => Err("需从 iCloud 下载，请允许联网加载原图".into()),
        -3 => Err("加载超时或已取消".into()),
        -4 => Err("写入失败，请检查剩余空间".into()),
        -5 => Err("无法完整解码或超过 6400 万像素限制".into()),
        _ => Err("无法读取原图，请检查网络、文件及相册权限".into()),
    }
}

#[cfg(not(target_os = "macos"))]
fn load(a: &Asset, dest: &Path, r: &Request, raw: bool) -> Result<(), String> {
    a.verify()?;
    if a.source != "local" {
        return Err("当前平台仅支持本地文件夹图片".into());
    }
    let src_path = Path::new(&a.path);
    if crate::platform::is_cloud_placeholder(src_path) && (!r.network || thumb::offline()) {
        return Err("该文件位于云端按需目录，请允许联网加载原图".into());
    }
    check()?;
    if raw {
        fs::copy(src_path, dest).map_err(|_| "写入失败，请检查剩余空间".to_string())?;
        check()?;
        return Ok(());
    }
    let img = crate::platform::exif_util::open_image_oriented_checked(src_path, 64_000_000)
        .map_err(|e| {
            if e.contains("过高") {
                "无法完整解码或超过 6400 万像素限制".to_string()
            } else {
                "无法完整解码原图，请检查文件格式".to_string()
            }
        })?;
    check()?;
    img.save_with_format(dest, image::ImageFormat::Png)
        .map_err(|_| "写入失败，请检查剩余空间".to_string())?;
    check()?;
    Ok(())
}
fn original(s: &AppState, a: &Asset, r: &Request) -> Result<PathBuf, String> {
    a.verify()?;
    let dest = a.file(s, "original");
    if !dest.is_file() {
        let staging = super::storage::work(&cache(s))?;
        let tmp = tempfile::Builder::new()
            .suffix(".png")
            .tempfile_in(staging.path())
            .map_err(err)?;
        load(a, tmp.path(), r, false)?;
        tmp.persist(&dest).map_err(err)?;
    }
    Ok(dest)
}
fn thumbnail(s: &AppState, a: &Asset) -> Result<Vec<u8>, String> {
    fs::read(s.thumb_hd_cache_path(a.id))
        .ok()
        .or_else(|| {
            thumb::generate_and_cache_thumbnail(
                &a.source,
                &a.path,
                "image",
                &s.thumb_cache_path(a.id),
            )
        })
        .ok_or_else(|| "没有可用的预览图".into())
}
fn render(s: &AppState, a: &Asset, r: &Request) -> Result<(String, PathBuf), String> {
    // 只有自动批处理需要按颜色筛选，单张与逐页指定的上色遵循用户选择。
    let automatic = r.action == Action::Folder && !r.repaint_ids.contains(&a.id);
    if automatic && !a.has("colorable") {
        return Err("仅支持已确认的黑白漫画或线稿".into());
    }
    a.verify()?;
    let preview = r.action == Action::Preview;
    let side = r
        .side
        .filter(|v| matches!(v, 512 | 768 | 1024))
        .unwrap_or(768);
    let strength = r.strength.unwrap_or(100).min(100);
    let cover = r.cover.map(|id| asset(s, id)).transpose()?;
    if let Some(c) = &cover {
        c.verify()?;
    }
    let refkey = cover.as_ref().map(|v| v.version.as_str()).unwrap_or("");
    let key = blake3::hash(format!("v1:{preview}:{side}:{strength}:{refkey}").as_bytes())
        .to_hex()
        .to_string();
    let dest = a.file(s, &key);
    if !automatic && dest.is_file() {
        return Ok((key, dest));
    }
    let img = if preview {
        image::load_from_memory(&thumbnail(s, a)?)
    } else {
        image::open(original(s, a, r)?)
    }
    .map_err(err)?;
    if automatic {
        let tone = ink::tone(&img.to_rgb8());
        if tone != "monochrome" {
            s.db.with_conn(|c| {
                c.execute(
                    "UPDATE ink_analysis SET tone=?2,tone_version=2,manual=NULL WHERE asset_id=?1",
                    (a.id, tone),
                )
            })?;
            s.db.refresh_one_tag_set(a.id)?;
            return Err("检测到已有颜色，已跳过。可在批量列表指定重新上色".into());
        }
        // 单张手动生成的缓存也需要经过批处理的原图检测。
        if dest.is_file() {
            return Ok((key, dest));
        }
    }
    let alpha = img
        .color()
        .has_alpha()
        .then(|| img.to_rgba8().pixels().map(|p| p[3]).collect::<Vec<_>>());
    let mut gray = img.into_luma8();
    if let Some(mask) = &alpha {
        for (v, &a) in gray.iter_mut().zip(mask) {
            *v = 255 - ((255 - *v) as u16 * a as u16 / 255) as u8;
        }
    }
    let dir = models(s);
    let mut guard = MODEL.lock().map_err(err)?;
    if guard.is_none() {
        *guard = Some(Model::open(&dir)?)
    }
    let m = guard.as_mut().unwrap();
    if let Some(c) = &cover {
        let img = image::load_from_memory(&thumbnail(s, c)?)
            .map_err(err)?
            .to_rgb8();
        m.cover(&dir, refkey, &img)?;
    }
    check()?;
    notify("本地上色中", -1.);
    let rgb = m.paint(&gray, side, !refkey.is_empty(), strength, active)?;
    check()?;
    let staging = super::storage::work(&cache(s))?;
    let tmp = tempfile::NamedTempFile::new_in(staging.path()).map_err(err)?;
    if let Some(mask) = alpha.filter(|m| m.iter().any(|&v| v < 255)) {
        let mut rgba = image::DynamicImage::ImageRgb8(rgb).into_rgba8();
        for (p, a) in rgba.pixels_mut().zip(mask) {
            p[3] = a;
        }
        rgba.save_with_format(tmp.path(), image::ImageFormat::Png)
            .map_err(err)?;
    } else {
        rgb.save_with_format(tmp.path(), image::ImageFormat::Png)
            .map_err(err)?;
    }
    check()?;
    tmp.persist(&dest).map_err(err)?;
    Ok((key, dest))
}
fn execute(s: &AppState, app: &AppHandle, r: &Request) -> Result<Reply, String> {
    let mut out = Reply::default();
    fs::create_dir_all(cache(s)).map_err(err)?;
    prune(s);
    match r.action {
        Action::Clear => {
            clear_cache(s)?;
            out.message = "已清理预览缓存".into()
        }
        Action::Remove => {
            release_model()?;
            super::storage::remove_kind(s, super::storage::Kind::Paint)?;
            out.message = "已移除上色模型".into()
        }
        Action::Install | Action::Import => {
            let from = if r.action == Action::Import {
                Some(
                    app.dialog()
                        .file()
                        .blocking_pick_folder()
                        .ok_or("已取消")?
                        .into_path()
                        .map_err(err)?,
                )
            } else {
                None
            };
            colorunet::prepare(&models(s), r.reference, from.as_deref(), |v| {
                notify("下载上色模型", v);
                active()
            })?;
            release_model()?;
            out.message = "模型校验通过".into()
        }
        Action::Folder | Action::Adjacent | Action::Save | Action::Photos | Action::Raw => {
            return export::run(s, app, r)
        }
        _ => {
            let a = asset(s, *r.ids.first().ok_or("未选择图片")?)?;
            match r.action {
                Action::Original => {
                    original(s, &a, r)?;
                    out.key = "original".into()
                }
                Action::Manual => {
                    let tone = ink::tone(
                        &image::load_from_memory(&thumbnail(s, &a)?)
                            .map_err(err)?
                            .to_rgb8(),
                    );
                    if r.manual == Some(true) && tone != "monochrome" {
                        return Err("图片已有颜色".into());
                    }
                    s.db.with_conn(|c| c.execute(
                        "INSERT INTO ink_analysis(asset_id,tone,manual,tone_version) VALUES (?1,?2,?3,2)
                         ON CONFLICT(asset_id) DO UPDATE SET tone=excluded.tone,tone_version=2,manual=excluded.manual",
                        (a.id,tone,r.manual),
                    ))?;
                    s.db.refresh_one_tag_set(a.id)?;
                    out.message = "已更新分类".into()
                }
                _ => out.key = render(s, &a, r)?.0,
            }
        }
    }
    Ok(out)
}
#[tauri::command]
pub async fn studio_run(
    state: State<'_, AppState>,
    app: AppHandle,
    request: Request,
) -> Result<Reply, String> {
    let s = state.inner().clone();
    let task = s.begin_task()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _task = task;
        // 翻页后给刚取消的 PhotoKit 请求留出退出时间。
        let _lock = match exclusive() {
            Ok(lock) => lock,
            Err(_) if !active() => {
                std::thread::sleep(Duration::from_millis(180));
                exclusive()?
            }
            Err(e) => return Err(e),
        };
        CANCEL.store(false, Ordering::Release);
        *JOB.lock().map_err(err)? = Some((request.job, app.clone()));
        let _clear = Cleanup;
        let result = execute(&s, &app, &request);
        if request.action != Action::Clear {
            prune(&s);
        }
        result
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use image::{Rgb, RgbImage};

    fn setup(dir: &Path) -> (AppState, Request) {
        let s = AppState::new(
            Database::open(Path::new(":memory:")).unwrap(),
            dir.join("thumbs"),
        );
        fs::create_dir_all(cache(&s)).unwrap();
        let file = dir.join("page.png");
        let page = RgbImage::from_fn(389, 521, |x, y| {
            Rgb([if x % 50 == 0 || y % 67 == 0 { 0 } else { 204 }; 3])
        });
        page.save(&file).unwrap();
        page.save(s.thumb_cache_path(1)).unwrap();
        let meta = fs::metadata(&file).unwrap();
        let ts = meta
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        s.db.with_conn(|c|{
            c.execute("INSERT INTO assets(id,source_type,external_id,filename,mtime,file_size) VALUES (1,'local',?1,'page.png',?2,?3)",(file.to_str(),ts,meta.len()))?;
            c.execute("INSERT INTO semantic_vectors VALUES(1,'test',zeroblob(1536),'v','[\"comic\"]')",[])?;
            Ok(())
        }).unwrap();
        ink::backfill(&s).unwrap();
        s.db.refresh_content_tags(|| false).unwrap();
        let req = serde_json::from_value(
            serde_json::json!({"job":1,"ids":[1],"action":"paint","side":512}),
        )
        .unwrap();
        (s, req)
    }

    #[test]
    fn reopen_recovers_legacy_false_positive() {
        let d = tempfile::tempdir().unwrap();
        let (s, _) = setup(d.path());
        s.db.with_conn(|c| {
            c.execute(
                "UPDATE ink_analysis SET tone='low_saturation',tone_version=1 WHERE asset_id=1",
                [],
            )
        })
        .unwrap();
        s.db.refresh_one_tag_set(1).unwrap();
        assert!(!asset(&s, 1).unwrap().has("colorable"));
        let tags = status(&s, Some(1)).unwrap().tags;
        assert!(tags.iter().any(|t| t == "colorable"));
        assert!(!recheck_cached_tone(&s, 1).unwrap());
    }

    #[test]
    fn original_and_color_gate() {
        let d = tempfile::tempdir().unwrap();
        let (s, mut r) = setup(d.path());
        r.action = Action::Folder;
        let a = asset(&s, 1).unwrap();
        assert!(a.has("colorable"));
        assert!(read_preview(&s, 1, "../page").is_none());
        let raw = d.path().join("raw.png");
        load(&a, &raw, &r, true).unwrap();
        assert_eq!(fs::read(&raw).unwrap(), fs::read(&a.path).unwrap());
        let full = original(&s, &a, &r).unwrap();
        assert_eq!(image::image_dimensions(&full).unwrap(), (389, 521));
        let mut page = image::open(&full).unwrap().to_rgb8();
        for i in 0..8 {
            page.put_pixel(i, 2, Rgb([255, 1, 0]));
        }
        page.save(&full).unwrap();
        assert!(render(&s, &a, &r).unwrap_err().contains("已有颜色"));
        let corrected = asset(&s, 1).unwrap();
        assert!(corrected.has("partial_color") && !corrected.has("colorable"));
        fs::write(&a.path, b"replaced").unwrap();
        assert!(original(&s, &a, &r).is_err());
        s.db.with_conn(|c| c.execute("UPDATE assets SET mtime=mtime+1", []))
            .unwrap();
        assert!(read_preview(&s, 1, "original").is_none());
        assert!(!asset(&s, 1).unwrap().has("colorable"));
        clear_cache(&s).unwrap();
        assert!(!full.exists());
    }

    #[test]
    #[ignore = "requires verified ColorUNet files"]
    fn manual_color_render_and_batch_selection() {
        let d = tempfile::tempdir().unwrap();
        let (s, mut r) = setup(d.path());
        let root = std::env::var("KURO_COLOR_DIR").unwrap();
        colorunet::prepare(&models(&s), true, Some(Path::new(&root)), |_| true).unwrap();
        let a = asset(&s, 1).unwrap();
        let full = original(&s, &a, &r).unwrap();
        let mut page = image::open(&full).unwrap().into_rgb8();
        for x in 0..100 {
            page.put_pixel(x, 1, Rgb([255, 0, 0]));
        }
        page.save(&full).unwrap();
        fs::create_dir_all(s.thumb_hd_cache_path(1).parent().unwrap()).unwrap();
        page.save(s.thumb_hd_cache_path(1)).unwrap();
        let raw = fs::read(&full).unwrap();
        render(&s, &a, &r).unwrap();
        r.action = Action::Folder;
        assert!(render(&s, &a, &r).unwrap_err().contains("已有颜色"));
        let a = asset(&s, 1).unwrap();
        assert!(a.has("partial_color"));
        r.action = Action::Preview;
        render(&s, &a, &r).unwrap();
        r.action = Action::Adjacent;
        assert!(export::one(&s, None, &r, &a, None).unwrap().is_some());
        r.action = Action::Folder;
        let folder = d.path().join("batch");
        fs::create_dir(&folder).unwrap();
        assert!(export::one(&s, None, &r, &a, Some(&folder))
            .unwrap()
            .is_none());
        r.repaint_ids.insert(1);
        r.copy_color = true;
        r.skip_done = true;
        let saved = export::one(&s, None, &r, &a, Some(&folder))
            .unwrap()
            .unwrap();
        assert_eq!(
            fs::read(saved).unwrap(),
            fs::read(d.path().join("page_上色.png")).unwrap()
        );
        assert_eq!(fs::read(full).unwrap(), raw);
    }

    #[test]
    #[ignore = "requires verified ColorUNet files"]
    fn local_full_resolution_and_cache() {
        let d = tempfile::tempdir().unwrap();
        let (s, mut r) = setup(d.path());
        let root = std::env::var("KURO_COLOR_DIR").unwrap();
        colorunet::prepare(&models(&s), true, Some(Path::new(&root)), |_| true).unwrap();
        let a = asset(&s, 1).unwrap();
        let raw = fs::read(&a.path).unwrap();
        let (key, path) = render(&s, &a, &r).unwrap();
        assert_eq!(image::image_dimensions(&path).unwrap(), (389, 521));
        let stamp = fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(render(&s, &a, &r).unwrap().0, key);
        assert_eq!(stamp, fs::metadata(&path).unwrap().modified().unwrap());
        let folder = d.path().join("output");
        fs::create_dir(&folder).unwrap();
        r.action = Action::Folder;
        let saved = export::one(&s, None, &r, &a, Some(&folder))
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(&saved).unwrap(), fs::read(&path).unwrap());
        assert!(asset(&s, 1).unwrap().done);
        r.skip_done = true;
        assert!(
            export::one(&s, None, &r, &asset(&s, 1).unwrap(), Some(&folder))
                .unwrap()
                .is_none()
        );
        r.action = Action::Preview;
        let (quick, _) = render(&s, &a, &r).unwrap();
        assert_ne!(quick, key);
        assert_eq!(fs::read(&a.path).unwrap(), raw);
    }
}
