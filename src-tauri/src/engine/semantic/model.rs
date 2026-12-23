use super::{progress, DIM};
use crate::state::AppState;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command, sync::atomic::Ordering, time::Duration};
use tauri::AppHandle;

pub(super) const ARCHIVE_URL: &str = "https://github.com/TangerineSpecter/KuroBox/releases/download/siglip2-int8-v1/SigLIP2-offline.zip";
const ARCHIVE_SIZE: u64 = 81_975_340;
const ARCHIVE_SHA: &str = "7d1bcdd18b72689856a8c49f0aeac4e681089423b334a9ebf3d27dec8c42af2b";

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

pub fn installed(path: &Path) -> bool {
    FILES
        .iter()
        .all(|(file, size, _)| fs::metadata(path.join(file)).is_ok_and(|m| m.len() == *size))
}

fn verify(path: &Path, sha: &str) -> bool {
    let Ok(mut input) = fs::File::open(path) else {
        return false;
    };
    let mut digest = Sha256::new();
    std::io::copy(&mut input, &mut digest).is_ok() && format!("{:x}", digest.finalize()) == sha
}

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
    let target = state.model_dir.join("SigLIPImage.mlpackage");
    if !crate::commands::storage::safe_root(&target) {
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
        return Err("仅支持 macOS".into());
    }
    let temp = crate::commands::storage::work(&state.model_dir)?;
    let part = temp.path().join("download.zip");
    let mut child = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "20",
            "--max-time",
            "600",
            "--retry",
            "2",
            "--retry-all-errors",
            "--max-filesize",
            &ARCHIVE_SIZE.to_string(),
            "-o",
        ])
        .arg(&part)
        .arg(ARCHIVE_URL)
        .spawn()
        .map_err(|e| e.to_string())?;
    let status = loop {
        if state.scan_cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(());
        }
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        progress(
            state,
            app,
            "正在下载分类包",
            fs::metadata(&part).map(|m| m.len()).unwrap_or(0) as usize,
            ARCHIVE_SIZE as usize,
        );
        std::thread::sleep(Duration::from_millis(250));
    };
    if !status.success() {
        return Err("分类包下载失败，请检查网络后重试或使用离线导入".into());
    }
    progress(state, app, "正在检查分类包", 0, 0);
    install_archive(state, app, &part, temp.path())
}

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
    let status = Command::new("/usr/bin/unzip")
        .args(["-qq", "-n"])
        .arg(archive)
        .arg("-d")
        .arg(directory)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("分类包解压失败，请检查剩余磁盘空间后重试".into());
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    import(state, &directory.join("SigLIP2"))
}

#[cfg(test)]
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

#[cfg(not(target_os = "macos"))]
pub struct Encoder;
#[cfg(not(target_os = "macos"))]
impl Encoder {
    pub fn open(_: &Path) -> Result<Self, String> {
        Err("仅支持 macOS".into())
    }
    pub fn encode(&self, _: &[u8]) -> Option<[f32; DIM]> {
        None
    }
}
