//! 离线 AI 模型包公共校验辅助（统一 SHA-256 与文件大小校验）。

use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

/// 流式计算文件 SHA-256 并与预期十六进制摘要（小写）比对。
pub fn verify_file_sha256(path: &Path, expected_sha256: &str) -> bool {
    if expected_sha256.is_empty() {
        return false;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).is_ok()
        && format!("{:x}", hasher.finalize()) == expected_sha256
}

/// 校验路径为普通文件（非符号链接）且大小与 SHA-256 均匹配。
#[allow(dead_code)]
pub fn verify_regular_file(path: &Path, expected_size: u64, expected_sha256: &str) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == expected_size)
        && verify_file_sha256(path, expected_sha256)
}
