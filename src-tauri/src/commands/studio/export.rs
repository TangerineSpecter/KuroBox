use super::*;
use std::io::{BufWriter, Write};
use tempfile::NamedTempFile;

fn save_dialog(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    let path = app
        .dialog()
        .file()
        .set_file_name(name)
        .blocking_save_file()
        .ok_or("已取消")?
        .into_path()
        .map_err(err)?;
    if path.exists() {
        return Err("文件已存在，请选择其他名称，原文件不会被覆盖".into());
    }
    if path.extension().map(|x| x.to_ascii_lowercase())
        != Path::new(name).extension().map(|x| x.to_ascii_lowercase())
    {
        return Err("请保留原有扩展名".into());
    }
    Ok(path)
}
fn publish(tmp: NamedTempFile, dest: &Path) -> Result<String, String> {
    check()?;
    tmp.persist_noclobber(dest)
        .map_err(|e| format!("保存失败（不会覆盖已有文件）：{}", e.error))?;
    Ok(dest.to_string_lossy().into_owned())
}
fn encode(png: &Path, tmp: &Path, format: &str, q: u8) -> Result<(), String> {
    if format == "png" {
        fs::copy(png, tmp).map_err(err)?;
        return Ok(());
    }
    let img = image::open(png).map_err(err)?;
    if format == "webp" {
        return img
            .save_with_format(tmp, image::ImageFormat::WebP)
            .map_err(err);
    }
    let rgb = img.into_rgb8();
    {
        let mut dest = BufWriter::new(fs::File::create(tmp).map_err(err)?);
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut dest, q.clamp(1, 100))
            .encode_image(&rgb)
            .map_err(err)?;
        dest.flush().map_err(err)
    }
}
fn parent(base: &Path, a: &Asset, tree: bool) -> Result<PathBuf, String> {
    let mut dir = base.to_owned();
    if tree && a.source == "local" {
        let root = Path::new(&a.root);
        let rel = Path::new(&a.path)
            .strip_prefix(root)
            .map_err(err)?
            .parent()
            .ok_or("目录无效")?;
        for part in rel.components() {
            if let std::path::Component::Normal(name) = part {
                dir.push(name)
            } else {
                return Err("目录无效".into());
            }
            if dir.is_symlink() {
                return Err("跳过符号链接目录".into());
            }
            if !dir.exists() {
                fs::create_dir(&dir).map_err(err)?
            }
        }
    }
    Ok(dir)
}
fn record(s: &AppState, a: &Asset, target: &str) -> Result<(), String> {
    s.db.with_conn(|c| c.execute(
        "INSERT OR REPLACE INTO ink_outputs(target,source,version,created) VALUES(?1,?2,?3,unixepoch())",
        (target,&a.path,&a.version),
    ))?;
    Ok(())
}
pub(super) fn one(
    s: &AppState,
    app: Option<&AppHandle>,
    r: &Request,
    a: &Asset,
    base: Option<&Path>,
) -> Result<Option<String>, String> {
    let original = r.action == Action::Raw;
    let automatic = r.action == Action::Folder && !r.repaint_ids.contains(&a.id);
    let copy = automatic
        && !a.has("colorable")
        && r.copy_color
        && base.is_some()
        && (a.has("color") || a.has("partial_color") || a.has("low_saturation"));
    if automatic && !copy && (!a.has("colorable") || r.skip_done && a.done) {
        return Ok(None);
    }
    let name = Path::new(&a.name);
    let stem = name
        .file_stem()
        .and_then(|v| v.to_str())
        .ok_or("文件名无效")?;
    let format = match r.format.as_deref() {
        Some("jpg") => "jpg",
        Some("webp") => "webp",
        _ => "png",
    };
    let filename = if original || copy {
        name.file_name()
            .ok_or("文件名无效")?
            .to_string_lossy()
            .into_owned()
    } else if base.is_some() {
        format!("{stem}.{format}")
    } else {
        format!("{stem}_上色.{format}")
    };
    if r.action == Action::Photos {
        #[cfg(target_os = "macos")]
        {
            let (_, png) = render(s, a, r)?;
            let tmp = crate::commands::storage::work(&cache(s))?;
            let file = tmp.path().join(filename);
            encode(&png, &file, format, r.quality.unwrap_or(95))?;
            let path = CString::new(file.as_os_str().as_encoded_bytes()).map_err(err)?;
            let mut id = [0i8; 1024];
            check()?;
            if !unsafe { kuro_save_copy(path.as_ptr(), id.as_mut_ptr(), id.len()) } {
                return Err("相册保存失败，请检查写入权限".into());
            }
            let key = unsafe { CStr::from_ptr(id.as_ptr()) }.to_string_lossy();
            record(s, a, &key)?;
            return Ok(Some("已保存到系统相册".into()));
        }
        #[cfg(not(target_os = "macos"))]
        {
            return Err("当前平台不支持保存到系统相册".into());
        }
    }
    let dest = if let Some(root) = base {
        parent(root, a, r.tree)?.join(filename)
    } else if r.action == Action::Adjacent && a.source == "local" {
        Path::new(&a.path).with_file_name(filename)
    } else {
        save_dialog(app.ok_or("未指定输出位置")?, &filename)?
    };
    if dest.exists() {
        return Err("已有同名文件，未覆盖".into());
    }
    let tmp = NamedTempFile::new_in(dest.parent().ok_or("目录无效")?).map_err(err)?;
    if original || copy {
        load(a, tmp.path(), r, true)?
    } else {
        let (_, png) = render(s, a, r)?;
        encode(&png, tmp.path(), format, r.quality.unwrap_or(95))?;
    }
    let target = publish(tmp, &dest)?;
    if automatic && !copy && !r.zip {
        record(s, a, &target)?
    }
    Ok(Some(target))
}

pub(super) fn run(s: &AppState, app: &AppHandle, r: &Request) -> Result<Reply, String> {
    if r.ids.is_empty() {
        return Err("没有选择图片".into());
    }
    let mut out = Reply::default();
    if r.action != Action::Folder {
        let a = asset(s, r.ids[0])?;
        let target = one(s, Some(app), r, &a, None)?.ok_or("未生成导出文件")?;
        out.message = if r.action == Action::Photos {
            target
        } else {
            format!("已保存至 {target}")
        };
        return Ok(out);
    }
    let zip = if r.zip {
        Some(save_dialog(app, "彩色漫画.zip")?)
    } else {
        None
    };
    let staging = if r.zip {
        Some(crate::commands::storage::work(&cache(s))?)
    } else {
        None
    };
    let base = if let Some(tmp) = &staging {
        tmp.path().to_owned()
    } else {
        app.dialog()
            .file()
            .blocking_pick_folder()
            .ok_or("已取消")?
            .into_path()
            .map_err(err)?
    };
    let mut count = 0;
    let mut skip = 0;
    for (i, &id) in r.ids.iter().enumerate() {
        if !active() {
            break;
        }
        let a = match asset(s, id) {
            Ok(a) => a,
            Err(e) => {
                out.errors.push(e);
                continue;
            }
        };
        notify(
            &format!("第 {} / {} 张 · {}", i + 1, r.ids.len(), a.name),
            i as f64 / r.ids.len() as f64,
        );
        let had_original = a.file(s, "original").exists();
        match one(s, Some(app), r, &a, Some(&base)) {
            Ok(None) => skip += 1,
            Ok(Some(_)) => count += 1,
            Err(e) => out.errors.push(format!("{}：{e}", a.name)),
        }
        if !had_original {
            let _ = fs::remove_file(a.file(s, "original"));
        }
        prune(s);
    }
    if let Some(dest) = zip {
        check()?;
        if count > 0 {
            archive(&base, &dest)?;
        }
    } else if r.reveal {
        crate::platform::open_directory(&base);
    }
    out.message = format!(
        "{}保存 {count} 张，跳过 {skip} 张，失败 {} 张",
        if active() { "" } else { "已取消 · " },
        out.errors.len()
    );
    Ok(out)
}

fn archive(base: &Path, dest: &Path) -> Result<(), String> {
    let tmp = NamedTempFile::new_in(dest.parent().ok_or("目录无效")?).map_err(err)?;
    crate::platform::net::zip_directory(base, tmp.path())?;
    publish(tmp, dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_and_zip() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("pages");
        fs::create_dir(&folder).unwrap();
        let src = folder.join("page.png");
        image::RgbImage::from_pixel(23, 35, image::Rgb([80, 52, 144]))
            .save(&src)
            .unwrap();
        for format in ["jpg", "webp", "png"] {
            let dest = folder.join(format!("copy.{format}"));
            encode(&src, &dest, format, 95).unwrap();
            assert_eq!(image::image_dimensions(&dest).unwrap(), (23, 35));
        }
        let dest = dir.path().join("pages.zip");
        archive(&folder, &dest).unwrap();
        let archive_file = fs::File::open(&dest).unwrap();
        let mut reader = zip::ZipArchive::new(archive_file).unwrap();
        assert_eq!(reader.len(), 4);
        for i in 0..reader.len() {
            let mut entry = reader.by_index(i).unwrap();
            let mut buf = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut buf).unwrap();
            assert!(!buf.is_empty());
        }
    }
    #[test]
    fn no_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("page.png");
        fs::write(&file, b"original").unwrap();
        assert!(publish(NamedTempFile::new_in(dir.path()).unwrap(), &file).is_err());
        assert_eq!(fs::read(file).unwrap(), b"original");
    }
}
