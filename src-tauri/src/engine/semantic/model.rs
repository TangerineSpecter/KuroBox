use super::{progress, DIM};
use crate::state::AppState;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, sync::atomic::Ordering};
use tauri::AppHandle;

pub(super) const ARCHIVE_URL: &str = "https://github.com/TangerineSpecter/KuroBox/releases/download/siglip2-int8-v1/SigLIP2-offline.zip";
#[cfg(not(target_os = "windows"))]
const ARCHIVE_SIZE: u64 = 81_975_340;
#[cfg(not(target_os = "windows"))]
const ARCHIVE_SHA: &str = "7d1bcdd18b72689856a8c49f0aeac4e681089423b334a9ebf3d27dec8c42af2b";

#[cfg(target_os = "windows")]
const WIN_ARCHIVE_SIZE: u64 = 83_262_133;
#[cfg(target_os = "windows")]
const WIN_ARCHIVE_SHA: &str = "7691771d124629adab2ceeeabaecd81dff7c2385c93fa127a5cab69635e69d26";
#[cfg(target_os = "windows")]
const WIN_ONNX_FILE: &str = "siglip2-vision.onnx";
#[cfg(target_os = "windows")]
const WIN_ONNX_SIZE: u64 = 93_954_083;
#[cfg(target_os = "windows")]
const WIN_ONNX_SHA: &str = "6aa2d9ebf7a98734bcf7178ffd62460ad85d01744f52a0259f77de7972f4a942";
#[cfg(target_os = "windows")]
const WIN_ONNX_DATA_FILE: &str = "siglip2-vision.onnx.data";

#[cfg(target_os = "windows")]
pub fn archive_url() -> String {
    ARCHIVE_URL.replace(
        "siglip2-int8-v1/SigLIP2-offline.zip",
        "siglip2-onnx-v1/SigLIP2-onnx-offline.zip",
    )
}

#[cfg(not(target_os = "windows"))]
pub fn archive_url() -> String {
    ARCHIVE_URL.to_string()
}

#[cfg(not(target_os = "windows"))]
const FILES: &[(&str, u64, &str)] = &[
    (
        "Manifest.json",
        617,
        "21aa4b29e7069137a501106362e914b1e09ae1cd6bc7994f855dd3d94284a6ce",
    ),
    (
        "Data/com.apple.CoreML/model.mlmodel",
        150932,
        "e3e81fff125a6736b0c1cec6ef4005101d926ad5d370b82c0d9c0d43f1762a03",
    ),
    (
        "Data/com.apple.CoreML/weights/weight.bin",
        92668288,
        "5d38b41405771896d180cd6382a924c6a928ff23de369b734891c534cfe6403e",
    ),
];

#[cfg(target_os = "windows")]
pub fn installed(path: &Path) -> bool {
    let dir = if path.file_name().and_then(|v| v.to_str()) == Some("SigLIPImage.mlpackage") {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    fs::symlink_metadata(dir.join(WIN_ONNX_FILE))
        .is_ok_and(|m| m.is_file() && m.len() == WIN_ONNX_SIZE)
}

#[cfg(not(target_os = "windows"))]
pub fn installed(path: &Path) -> bool {
    FILES
        .iter()
        .all(|(file, size, _)| fs::metadata(path.join(file)).is_ok_and(|m| m.len() == *size))
}

fn verify(path: &Path, sha: &str) -> bool {
    if sha.is_empty() {
        return false;
    }
    let Ok(mut input) = fs::File::open(path) else {
        return false;
    };
    let mut digest = Sha256::new();
    std::io::copy(&mut input, &mut digest).is_ok() && format!("{:x}", digest.finalize()) == sha
}

#[cfg(target_os = "windows")]
pub fn import(state: &AppState, directory: &Path) -> Result<(), String> {
    let root = if fs::symlink_metadata(directory.join(WIN_ONNX_FILE)).is_ok_and(|m| m.is_file()) {
        directory.to_path_buf()
    } else if fs::symlink_metadata(directory.join("SigLIP2-onnx").join(WIN_ONNX_FILE))
        .is_ok_and(|m| m.is_file())
    {
        directory.join("SigLIP2-onnx")
    } else if fs::symlink_metadata(directory.join("SigLIP2").join(WIN_ONNX_FILE))
        .is_ok_and(|m| m.is_file())
    {
        directory.join("SigLIP2")
    } else {
        return Err("找不到完整的 Windows 分类包（需包含 siglip2-vision.onnx），请选择解压得到的文件夹".into());
    };

    let src_onnx = root.join(WIN_ONNX_FILE);
    if !fs::symlink_metadata(&src_onnx).is_ok_and(|m| m.is_file() && m.len() == WIN_ONNX_SIZE)
        || !verify(&src_onnx, WIN_ONNX_SHA)
    {
        return Err("分类包模型文件不完整或版本不匹配，请重新下载解压后重试".into());
    }
    if !crate::commands::storage::safe_root(&state.model_dir) {
        return Err("模型目录路径异常".into());
    }
    fs::create_dir_all(&state.model_dir).map_err(|e| e.to_string())?;
    let _ = fs::write(
        state.model_dir.join("LICENSE"),
        include_bytes!("../../../resources/SigLIP-LICENSE"),
    );
    let _ = fs::write(
        state.model_dir.join("NOTICE"),
        include_bytes!("../../../resources/SigLIP-NOTICE"),
    );
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消".into());
    }

    let staging = crate::commands::storage::work(&state.model_dir)?;
    let staged_onnx = staging.path().join(WIN_ONNX_FILE);
    fs::copy(&src_onnx, &staged_onnx).map_err(|e| e.to_string())?;
    if !verify(&staged_onnx, WIN_ONNX_SHA) {
        return Err("导入分类包校验失败".into());
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消".into());
    }

    // 替换前先释放已加载的 ONNX 句柄，避免 Windows 共享冲突
    crate::platform::windows::vision::unload_cached();
    let dst_onnx = state.model_dir.join(WIN_ONNX_FILE);
    let _ = fs::remove_file(&dst_onnx);
    fs::rename(&staged_onnx, &dst_onnx).map_err(|e| e.to_string())?;
    // 清理旧版本可能残留的 .onnx.data 外部权重
    let stale_data = state.model_dir.join(WIN_ONNX_DATA_FILE);
    if fs::symlink_metadata(&stale_data).is_ok_and(|m| m.is_file()) {
        let _ = fs::remove_file(stale_data);
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn import(state: &AppState, directory: &Path) -> Result<(), String> {
    let source = directory.join("SigLIPImage.mlpackage");
    let target = state.model_dir.join("SigLIPImage.mlpackage");
    for &(file, size, sha) in FILES {
        let from = source.join(file);
        if !fs::metadata(&from).is_ok_and(|m| m.is_file() && m.len() == size) || !verify(&from, sha)
        {
            return Err("找不到完整的分类包，请选择解压得到的文件夹".into());
        }
    }
    fs::create_dir_all(&state.model_dir).map_err(|e| e.to_string())?;
    if FILES
        .iter()
        .all(|(file, _, sha)| verify(&target.join(file), sha))
    {
        return Ok(());
    }
    let staging = crate::commands::storage::work(&state.model_dir)?;
    let next = staging.path().join("model");
    for &(file, _, sha) in FILES {
        if state.scan_cancel.load(Ordering::Relaxed) {
            return Err("已取消".into());
        }
        let part = next.join(file);
        fs::create_dir_all(part.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::copy(source.join(file), &part).map_err(|e| e.to_string())?;
        if !verify(&part, sha) {
            return Err("导入文件校验失败".into());
        }
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消".into());
    }
    crate::commands::storage::publish_package(
        &next,
        &target,
        &FILES.iter().map(|f| f.0).collect::<Vec<_>>(),
    )
}

pub fn prepare(state: &AppState, app: Option<&AppHandle>, download: bool) -> Result<(), String> {
    if !crate::commands::storage::safe_root(&state.model_dir) {
        return Err("模型路径异常".into());
    }
    if download {
        fs::create_dir_all(&state.model_dir).map_err(|e| e.to_string())?;
        fs::write(
            state.model_dir.join("LICENSE"),
            include_bytes!("../../../resources/SigLIP-LICENSE"),
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            state.model_dir.join("NOTICE"),
            include_bytes!("../../../resources/SigLIP-NOTICE"),
        )
        .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "windows")]
    {
        if installed(&state.model_dir) || state.scan_cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        if !download {
            return Err("分类包缺失或损坏，请在偏好设置中重新下载".into());
        }
        let temp = crate::commands::storage::work(&state.model_dir)?;
        let part = temp.path().join("download.zip");
        let url = archive_url();
        let download_res = crate::platform::net::download_file(
            &url,
            &part,
            WIN_ARCHIVE_SIZE,
            |downloaded| {
                if state.scan_cancel.load(Ordering::Relaxed) {
                    return false;
                }
                progress(
                    state,
                    app,
                    "正在下载分类包",
                    downloaded as usize,
                    WIN_ARCHIVE_SIZE as usize,
                );
                true
            },
        );
        if state.scan_cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        download_res.map_err(|_| "分类包下载失败，请检查网络后重试或使用离线导入".to_string())?;
        progress(state, app, "正在检查分类包", 0, 0);
        if !verify(&part, WIN_ARCHIVE_SHA) {
            return Err("分类包不完整或版本不匹配，请重新下载".into());
        }
        progress(state, app, "正在解压分类包", 0, 0);
        crate::platform::net::extract_zip(&part, temp.path())
            .map_err(|_| "分类包解压失败，请检查剩余磁盘空间后重试".to_string())?;
        if state.scan_cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        return import(state, temp.path());
    }

    #[cfg(not(target_os = "windows"))]
    {
        let target = state.model_dir.join("SigLIPImage.mlpackage");
        if !crate::commands::storage::safe_root(&target) {
            return Err("模型路径异常".into());
        }
        if FILES
            .iter()
            .all(|(file, _, sha)| verify(&target.join(file), sha))
            || state.scan_cancel.load(Ordering::Relaxed)
        {
            return Ok(());
        }
        if !download {
            return Err("分类包缺失或损坏，请在偏好设置中重新下载".into());
        }
        if !cfg!(target_os = "macos") {
            return Err("当前系统暂不支持在线下载该分类包".into());
        }
        let temp = crate::commands::storage::work(&state.model_dir)?;
        let part = temp.path().join("download.zip");
        let url = archive_url();
        let download_res = crate::platform::net::download_file(
            &url,
            &part,
            ARCHIVE_SIZE,
            |downloaded| {
                if state.scan_cancel.load(Ordering::Relaxed) {
                    return false;
                }
                progress(
                    state,
                    app,
                    "正在下载分类包",
                    downloaded as usize,
                    ARCHIVE_SIZE as usize,
                );
                true
            },
        );
        if state.scan_cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        download_res.map_err(|_| "分类包下载失败，请检查网络后重试或使用离线导入".to_string())?;
        progress(state, app, "正在检查分类包", 0, 0);
        install_archive(state, app, &part, temp.path())
    }
}

#[cfg(not(target_os = "windows"))]
fn install_archive(
    state: &AppState,
    app: Option<&AppHandle>,
    archive: &Path,
    directory: &Path,
) -> Result<(), String> {
    if !verify(archive, ARCHIVE_SHA) {
        return Err("分类包不完整或版本不匹配，请重新下载".into());
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    progress(state, app, "正在解压分类包", 0, 0);
    crate::platform::net::extract_zip(archive, directory)
        .map_err(|_| "分类包解压失败，请检查剩余磁盘空间后重试".to_string())?;
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    import(state, &directory.join("SigLIP2"))
}

#[cfg(all(test, not(target_os = "windows")))]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn rejects_invalid_archive_before_extraction() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(
            Database::open(Path::new(":memory:")).unwrap(),
            dir.path().join("thumb"),
        );
        let archive = dir.path().join("download.zip");
        fs::write(&archive, b"invalid").unwrap();
        assert!(install_archive(&state, None, &archive, dir.path())
            .unwrap_err()
            .contains("版本不匹配"));
        assert!(!state.model_dir.exists());
    }

    #[test]
    #[ignore = "requires the release ZIP in .kurobox"]
    fn imports_release_and_reuses_files_offline() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(
            Database::open(Path::new(":memory:")).unwrap(),
            dir.path().join("thumb"),
        );
        let archive = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.kurobox/SigLIP2-offline.zip");
        install_archive(&state, None, &archive, dir.path()).unwrap();
        prepare(&state, None, false).unwrap();
        prepare(&state, None, true).unwrap();
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use std::ffi::{c_char, c_void, CString};
    extern "C" {
        fn kuro_siglip_open(path: *const c_char) -> *mut c_void;
        fn kuro_siglip_close(handle: *mut c_void);
        fn kuro_siglip_encode(
            handle: *mut c_void,
            bytes: *const u8,
            len: usize,
            out: *mut f32,
        ) -> bool;
    }
    pub struct Encoder(*mut c_void);
    impl Encoder {
        pub fn open(dir: &Path) -> Result<Self, String> {
            let path = CString::new(
                dir.join("SigLIPImage.mlpackage")
                    .as_os_str()
                    .as_encoded_bytes(),
            )
            .map_err(|e| e.to_string())?;
            let p = unsafe { kuro_siglip_open(path.as_ptr()) };
            if p.is_null() {
                return Err("无法打开分类包，请重新下载或检查系统是否兼容".into());
            }
            Ok(Self(p))
        }
        pub fn encode(&self, bytes: &[u8]) -> Option<[f32; DIM]> {
            let mut out = [0.; DIM];
            if !unsafe { kuro_siglip_encode(self.0, bytes.as_ptr(), bytes.len(), out.as_mut_ptr()) }
            {
                return None;
            }
            let norm = out.iter().map(|v| v * v).sum::<f32>().sqrt();
            if !norm.is_finite() || norm < 0.001 {
                return None;
            }
            out.iter_mut().for_each(|x| *x /= norm);
            Some(out)
        }
    }
    impl Drop for Encoder {
        fn drop(&mut self) {
            unsafe { kuro_siglip_close(self.0) }
        }
    }
}
#[cfg(target_os = "macos")]
pub use native::Encoder;

#[cfg(target_os = "windows")]
pub struct Encoder(crate::platform::windows::siglip::VisionOnnxEncoder);
#[cfg(target_os = "windows")]
impl Encoder {
    pub fn open(dir: &Path) -> Result<Self, String> {
        crate::platform::windows::siglip::VisionOnnxEncoder::open(dir).map(Self)
    }
    pub fn encode(&self, bytes: &[u8]) -> Option<[f32; DIM]> {
        self.0.encode(bytes)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub struct Encoder;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl Encoder {
    pub fn open(_: &Path) -> Result<Self, String> {
        Err("当前系统暂不支持该分类模型".into())
    }
    pub fn encode(&self, _: &[u8]) -> Option<[f32; DIM]> {
        None
    }
}
