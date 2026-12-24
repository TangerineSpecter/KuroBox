//! 跨平台网络下载、ZIP 解压（带 Zip Slip 防护）与目录打包工具。
//! 彻底替代 `/usr/bin/curl`、`/usr/bin/unzip`、`/usr/bin/zip`，在 macOS 与 Windows 上行为一致。

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// 通过 HTTPS 流式下载文件到 `dest`，支持取消回调、逐跳 HTTPS 重定向校验与字节上限保护。
pub fn download_file(
    url: &str,
    dest: &Path,
    max_bytes: u64,
    mut on_progress: impl FnMut(u64) -> bool,
) -> Result<u64, String> {
    if !url.starts_with("https://") {
        return Err("仅允许通过 HTTPS 下载模型文件".into());
    }
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("重定向次数过多")
        } else if attempt.url().scheme() != "https" {
            attempt.error("重定向目标非 HTTPS，已拒绝下载")
        } else {
            attempt.follow()
        }
    });
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .redirect(redirect_policy)
        .build()
        .map_err(|e| format!("初始化下载客户端失败: {e}"))?;

    let mut resp = client
        .get(url)
        .send()
        .map_err(|e| format!("网络请求失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("下载失败，服务器返回 HTTP {}", resp.status()));
    }
    if resp.url().scheme() != "https" {
        return Err("重定向目标非 HTTPS，已拒绝下载".into());
    }
    if let Some(len) = resp.content_length() {
        if len > max_bytes {
            return Err("远端文件超出安全大小限制".into());
        }
    }

    let mut file = File::create(dest).map_err(|e| format!("创建临时下载文件失败: {e}"))?;
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    let mut last_report = std::time::Instant::now();
    let mut last_reported_bytes: u64 = 0;
    const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(120);
    const PROGRESS_MIN_BYTES: u64 = 512 * 1024;

    if !on_progress(0) {
        drop(file);
        let _ = fs::remove_file(dest);
        return Err("已取消".into());
    }

    let download_result: Result<u64, String> = (|| loop {
        let n = resp
            .read(&mut buf)
            .map_err(|e| format!("读取下载数据失败: {e}"))?;
        if n == 0 {
            break Ok(total);
        }
        total = total.saturating_add(n as u64);
        if total > max_bytes {
            return Err("下载文件超出安全大小限制".into());
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("写入临时文件失败: {e}"))?;
        if last_report.elapsed() >= PROGRESS_MIN_INTERVAL
            || total.saturating_sub(last_reported_bytes) >= PROGRESS_MIN_BYTES
        {
            last_report = std::time::Instant::now();
            last_reported_bytes = total;
            if !on_progress(total) {
                return Err("已取消".into());
            }
        }
    })();
    match download_result {
        Ok(bytes) => {
            if let Err(e) = file.flush() {
                drop(file);
                let _ = fs::remove_file(dest);
                return Err(format!("刷新临时文件失败: {e}"));
            }
            let _ = on_progress(bytes);
            Ok(bytes)
        }
        Err(err) => {
            drop(file);
            let _ = fs::remove_file(dest);
            Err(err)
        }
    }
}

const MAX_ZIP_ENTRIES: usize = 4096;
const MAX_ZIP_BYTES: u64 = 512 * 1024 * 1024;

/// 安全解压 ZIP 压缩包至目标目录（防 Zip Slip、符号链接覆写与 Zip Bomb）。
pub fn extract_zip(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = File::open(archive_path).map_err(|e| format!("无法打开压缩包: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("压缩包格式无效: {e}"))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err("压缩包条目数量超出安全限制，已拒绝解压".into());
    }

    let mut total_extracted: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("读取压缩包条目失败: {e}"))?;
        let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            return Err("压缩包包含非法路径，已拒绝解压".into());
        };
        if entry.is_symlink() {
            continue;
        }
        let out_path = dest_dir.join(&enclosed);

        // 检查目标路径各父级组件是否含有符号链接，防止穿越出 dest_dir
        let mut cur = dest_dir.to_path_buf();
        if let Some(parent_rel) = enclosed.parent() {
            for comp in parent_rel.components() {
                cur.push(comp);
                if let Ok(meta) = fs::symlink_metadata(&cur) {
                    if meta.file_type().is_symlink() {
                        return Err("解压路径包含非法符号链接，已拒绝解压".into());
                    }
                }
            }
        }

        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("创建目录失败: {e}"))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建父目录失败: {e}"))?;
        }
        if fs::symlink_metadata(&out_path).is_ok() {
            // 含悬空符号链接在内，与原先 `unzip -n` 语义保持一致：不覆盖已存在项
            continue;
        }

        let remaining = MAX_ZIP_BYTES.saturating_sub(total_extracted);
        let mut out_file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&out_path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("创建解压文件失败: {e}")),
        };
        let written = io::copy(&mut entry.take(remaining.saturating_add(1)), &mut out_file)
            .map_err(|e| {
                let _ = fs::remove_file(&out_path);
                format!("解压写入失败: {e}")
            })?;
        if written > remaining {
            drop(out_file);
            let _ = fs::remove_file(&out_path);
            return Err("压缩包解压体积超出安全限制，已拒绝解压".into());
        }
        total_extracted = total_extracted.saturating_add(written);
    }
    Ok(())
}

/// 将 `base_dir` 目录下的全部常规文件递归打包为 ZIP（使用相对 POSIX 路径，双端兼容）。
pub fn zip_directory(base_dir: &Path, dest_path: &Path) -> Result<(), String> {
    let dest_file = File::create(dest_path).map_err(|e| format!("创建压缩包文件失败: {e}"))?;
    let mut writer = ZipWriter::new(dest_file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    fn add_dir(
        base: &Path,
        dir: &Path,
        writer: &mut ZipWriter<File>,
        options: SimpleFileOptions,
    ) -> Result<(), String> {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .map_err(|e| format!("读取导出目录失败: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("遍历导出目录失败: {e}"))?;
        entries.sort_by_key(|e| e.file_name());

        for entry in entries {
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| format!("读取文件属性失败: {e}"))?;
            if meta.is_symlink() {
                continue;
            }
            let rel = path
                .strip_prefix(base)
                .map_err(|e| format!("计算相对路径失败: {e}"))?;
            let zip_name = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");

            if meta.is_dir() {
                add_dir(base, &path, writer, options)?;
            } else if meta.is_file() {
                writer
                    .start_file(&zip_name, options)
                    .map_err(|e| format!("写入压缩条目失败: {e}"))?;
                let mut src = File::open(&path).map_err(|e| format!("打开导出文件失败: {e}"))?;
                io::copy(&mut src, writer).map_err(|e| format!("压缩数据失败: {e}"))?;
            }
        }
        Ok(())
    }

    add_dir(base_dir, base_dir, &mut writer, options)?;
    writer
        .finish()
        .map_err(|e| format!("完成压缩包写入失败: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_and_extract_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(src.join("nested")).unwrap();
        fs::write(src.join("a.txt"), b"hello kurobox").unwrap();
        fs::write(src.join("nested/b.txt"), b"world").unwrap();

        let archive_path = dir.path().join("out.zip");
        zip_directory(&src, &archive_path).unwrap();

        let dst = dir.path().join("dst");
        fs::create_dir_all(&dst).unwrap();
        extract_zip(&archive_path, &dst).unwrap();

        assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"hello kurobox");
        assert_eq!(fs::read(dst.join("nested/b.txt")).unwrap(), b"world");
    }
}
