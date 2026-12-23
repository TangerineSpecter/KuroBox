use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    GetFileAttributesW, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
    FILE_ATTRIBUTE_RECALL_ON_OPEN, INVALID_FILE_ATTRIBUTES,
};

fn long_path_wide(path: &Path) -> Vec<u16> {
    let raw = path.to_string_lossy();
    let adjusted = if raw.len() >= 248 && !raw.starts_with(r"\\?\") {
        if let Some(rest) = raw.strip_prefix(r"\\") {
            format!(r"\\?\UNC\{rest}")
        } else {
            format!(r"\\?\{raw}")
        }
    } else {
        raw.into_owned()
    };
    std::ffi::OsStr::new(&adjusted)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// 检测文件是否为 OneDrive / iCloud for Windows 按需云端占位符，避免扫描时误触发原图下载。
pub fn is_cloud_placeholder(path: &Path) -> bool {
    let wide = long_path_wide(path);
    let attrs = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return false;
    }
    let cloud_mask = FILE_ATTRIBUTE_OFFLINE.0
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0
        | FILE_ATTRIBUTE_RECALL_ON_OPEN.0;
    (attrs & cloud_mask) != 0
}

/// 在 Windows 资源管理器中定位并高亮指定文件（使用 raw_arg 兼容空格路径并避免命令阻塞）。
pub fn reveal_in_file_manager(path: &str) -> Result<(), String> {
    if path.contains(['"', '\0', '\r', '\n']) {
        return Err("文件路径包含非法字符".into());
    }
    let normalized = path.replace('/', "\\");
    let explorer = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
        .join("explorer.exe");
    Command::new(explorer)
        .raw_arg(format!("/select,\"{normalized}\""))
        .spawn()
        .map_err(|e| format!("无法打开资源管理器: {e}"))?;
    Ok(())
}
