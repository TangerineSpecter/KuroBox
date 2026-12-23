// PianoNic/ColorUNet-Manga-61M (MIT), reference graph + null tokens.
use image::{
    imageops::{resize, FilterType::Triangle},
    GrayImage, RgbImage,
};
use ort::{session::Session, value::Tensor};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command, thread, time::Duration};

const ARCHIVE_URL: &str = "https://github.com/TangerineSpecter/KuroBox/releases/download/colorunet-fp16-v1/ColorUNet-offline.zip";
const ARCHIVE_SIZE: u64 = 112_737_615;
const ARCHIVE_SHA: &str = "a571c4018fbcda44af3aabcd813eec781c19f023c6e8b11ecd4093b0292cd583";
const FILES: [(&str, u64, &str); 3] = [
    (
        "colorizer-ref-fp16.onnx",
        66122218,
        "c8014245e7554be78849da3013dbf6c1d4603bce2acc4b873e061a46bb91f44e",
    ),
    (
        "null-tokens.bin",
        65536,
        "37523a2703eb1fdf9e2a78c0df34314a39cfb3d0cb737aea8c9075fb6317c402",
    ),
    (
        "ref-encoder-fp16.onnx",
        56158765,
        "bde42069e084eb6991ddf9dc0e6782dffc9b2c2b8239bb718663a120b5049a18",
    ),
];

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn valid(path: &Path, sha: &str) -> bool {
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut hash = Sha256::new();
    std::io::copy(&mut f, &mut hash).is_ok() && format!("{:x}", hash.finalize()) == sha
}
pub fn installed(dir: &Path, reference: bool) -> bool {
    FILES[..if reference { 3 } else { 2 }]
        .iter()
        .all(|(name, size, _)| fs::metadata(dir.join(name)).is_ok_and(|m| m.len() == *size))
}
pub fn prepare(
    dir: &Path,
    reference: bool,
    import: Option<&Path>,
    progress: impl Fn(f64) -> bool,
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(err)?;
    let files = &FILES[..if reference { 3 } else { 2 }];
    if files
        .iter()
        .all(|(name, _, sha)| valid(&dir.join(name), sha))
    {
        return Ok(());
    }
    let staging = crate::commands::storage::work(dir.parent().ok_or("模型路径异常")?)?;
    let source = if let Some(from) = import {
        from.to_path_buf()
    } else {
        let archive = staging.path().join("download.zip");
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
                "--max-filesize",
                &ARCHIVE_SIZE.to_string(),
                "-o",
            ])
            .arg(&archive)
            .arg(ARCHIVE_URL)
            .spawn()
            .map_err(err)?;
        loop {
            let bytes = archive.metadata().map_or(0, |m| m.len());
            if !progress(0.95 * bytes as f64 / ARCHIVE_SIZE as f64) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("已取消".into());
            }
            if let Some(status) = child.try_wait().map_err(err)? {
                if !status.success() {
                    return Err("GitHub 下载失败，可从偏好设置导入离线模型".into());
                }
                break;
            }
            thread::sleep(Duration::from_millis(200));
        }
        if !valid(&archive, ARCHIVE_SHA) {
            return Err("上色模型压缩包校验失败，请重新下载".into());
        }
        if !progress(0.96) {
            return Err("已取消".into());
        }
        let status = Command::new("/usr/bin/unzip")
            .args(["-qq", "-n"])
            .arg(&archive)
            .arg("-d")
            .arg(staging.path())
            .status()
            .map_err(err)?;
        if !status.success() {
            return Err("上色模型解压失败，请检查剩余磁盘空间".into());
        }
        staging.path().join("ColorUNet")
    };
    let next = staging.path().join("model");
    fs::create_dir(&next).map_err(err)?;
    for &(name, _, sha) in &FILES {
        if !progress(if import.is_some() { 0.0 } else { 0.99 }) {
            return Err("已取消".into());
        }
        let existing = dir.join(name);
        let src = if valid(&existing, sha) {
            existing
        } else if !reference && name == FILES[2].0 {
            continue;
        } else {
            source.join(name)
        };
        let temp = next.join(name);
        fs::copy(src, &temp).map_err(err)?;
        if !valid(&temp, sha) {
            return Err(format!("{name} 校验失败，请重新获取模型"));
        }
    }
    if !progress(0.99) {
        return Err("已取消".into());
    }
    crate::commands::storage::publish_package(
        &next,
        dir,
        &[FILES[0].0, FILES[1].0, FILES[2].0, "meta.json"],
    )?;
    progress(1.0);
    Ok(())
}
fn session(dir: &Path, i: usize) -> Result<Session, String> {
    let p = dir.join(FILES[i].0);
    if !valid(&p, FILES[i].2) {
        return Err("请先安装或修复上色模型".into());
    }
    static ENV: std::sync::LazyLock<Result<ort::environment::Environment, String>> =
        std::sync::LazyLock::new(|| ort::init().with_telemetry(false).build().map_err(err));
    // ColorUNet 的动态池化不能交给 macOS 自动选择的 Core ML EP。
    Session::builder(ENV.as_ref().map_err(Clone::clone)?)
        .map_err(err)?
        .with_auto_device(ort::session::builder::AutoDevicePolicy::PreferCPU)
        .map_err(err)?
        .with_intra_threads(4)
        .map_err(err)?
        .commit_from_file(p)
        .map_err(err)
}

pub struct Model {
    net: Session,
    encoder: Option<Session>,
    reference: Option<(String, Vec<f32>, f32)>,
    null: Vec<f32>,
}
impl Model {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILES[1].0);
        if !valid(&path, FILES[1].2) {
            return Err("请安装或修复上色模型".into());
        }
        let null = fs::read(path)
            .map_err(err)?
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        Ok(Self {
            net: session(dir, 0)?,
            encoder: None,
            reference: None,
            null,
        })
    }
    pub fn cover(&mut self, dir: &Path, key: &str, img: &RgbImage) -> Result<(), String> {
        if self.reference.as_ref().is_some_and(|x| x.0 == key) {
            return Ok(());
        }
        if self.encoder.is_none() {
            self.encoder = Some(session(dir, 2)?)
        }
        let input = resize(img, 256, 256, Triangle);
        let mut rgb = Vec::with_capacity(3 * 65536);
        for i in 0..3 {
            rgb.extend(input.pixels().map(|p| p[i] as f32 / 255.))
        }
        let x = Tensor::from_array(([1, 3, 256, 256], rgb)).map_err(err)?;
        let out = self
            .encoder
            .as_mut()
            .unwrap()
            .run(ort::inputs![x])
            .map_err(err)?;
        let tokens = out["tokens"]
            .try_extract_tensor::<f32>()
            .map_err(err)?
            .1
            .to_vec();
        let brake = out["brake"].try_extract_tensor::<f32>().map_err(err)?.1[0];
        self.reference = Some((key.into(), tokens, brake));
        Ok(())
    }
    fn infer(&mut self, img: &GrayImage, side: u32, reference: bool) -> Result<RgbImage, String> {
        let (w, h) = img.dimensions();
        let dim =
            |x: u32| ((x as f64 / w.max(h) as f64 * side as f64 / 32.).round() as u32).max(2) * 32;
        let small = resize(img, dim(w), dim(h), Triangle);
        fn tensor(img: &GrayImage) -> Result<Tensor<f32>, String> {
            let data = img.iter().map(|x| *x as f32 / 255.).collect::<Vec<_>>();
            Tensor::from_array(([1, 1, img.height() as usize, img.width() as usize], data))
                .map_err(err)
        }
        let (tokens, brake) = if reference {
            let (_, v, b) = self.reference.as_ref().ok_or("缺少封面")?;
            (v.clone(), *b)
        } else {
            (self.null.clone(), 1.)
        };
        let out = self
            .net
            .run(ort::inputs![
                tensor(img)?,
                tensor(&small)?,
                Tensor::from_array(([1, 64, 256], tokens)).map_err(err)?,
                Tensor::from_array(([1], vec![brake])).map_err(err)?
            ])
            .map_err(err)?;
        let (shape, values) = out["rgb"].try_extract_tensor::<f32>().map_err(err)?;
        let n = img.len();
        if **shape != [1, 3, h as i64, w as i64] || !values.iter().all(|v| v.is_finite()) {
            return Err("模型输出异常".into());
        }
        let mut rgb = RgbImage::new(w, h);
        for (i, p) in rgb.pixels_mut().enumerate() {
            for c in 0..3 {
                p[c] = (values[i + n * c] * 255.).round() as u8
            }
        }
        Ok(rgb)
    }
    pub fn paint(
        &mut self,
        gray: &GrayImage,
        side: u32,
        reference: bool,
        strength: u8,
        active: impl Fn() -> bool,
    ) -> Result<RgbImage, String> {
        let (w, h) = gray.dimensions();
        // 输出分支的 Lab 合并会创建多份 float 张量，限制工作尺寸，再按原像素亮度还原。
        let scale = (1280. / w.max(h) as f64).min(1.);
        let base = resize(
            gray,
            ((w as f64 * scale) as u32).max(1),
            ((h as f64 * scale) as u32).max(1),
            Triangle,
        );
        let mut result = self.infer(&base, side.min(768), reference)?;
        if !active() {
            return Err("已取消".into());
        }
        result = resize(&result, w, h, Triangle);
        if side == 1024 && w.max(h) > 768 {
            // 超清：重叠窗口在边缘渐变到全页配色，降低分块接缝。
            for y in (0..h).step_by(896) {
                for x in (0..w).step_by(896) {
                    if !active() {
                        return Err("已取消".into());
                    }
                    let (tw, th) = ((w - x).min(1024), (h - y).min(1024));
                    if tw < 128 || th < 128 {
                        continue;
                    }
                    let tile = image::imageops::crop_imm(gray, x, y, tw, th).to_image();
                    let rgb = self.infer(&tile, 1024, reference)?;
                    for (i, j, p) in rgb.enumerate_pixels() {
                        let a = i.min(j).min(tw - i - 1).min(th - j - 1).min(64) as f32 / 128.;
                        let dest = result.get_pixel_mut(x + i, y + j);
                        for k in 0..3 {
                            dest[k] = (dest[k] as f32 * (1. - a) + p[k] as f32 * a).round() as u8
                        }
                    }
                }
            }
        }
        for (p, &v) in result.pixels_mut().zip(gray.iter()) {
            let y = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            for c in &mut p.0 {
                *c = (v as f32 + (*c as f32 - y) * strength as f32 / 100.).round() as u8
            }
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "downloads the published ColorUNet release"]
    fn install_github_release() {
        let dir = tempfile::tempdir().unwrap();
        prepare(dir.path(), true, None, |_| true).unwrap();
        assert!(installed(dir.path(), true));
        assert!(FILES
            .iter()
            .all(|(n, _, sha)| valid(&dir.path().join(n), sha)));
        prepare(dir.path(), true, None, |_| panic!("重复下载")).unwrap();
    }

    #[test]
    #[ignore = "requires verified ColorUNet files"]
    fn real_model() {
        let root = std::env::var("KURO_COLOR_DIR").unwrap();
        let dir = Path::new(&root);
        let mut m = Model::open(dir).unwrap();
        let g = GrayImage::from_fn(385, 513, |x, y| {
            image::Luma([if x % 47 < 3 || y % 78 < 4 { 0 } else { 215 }])
        });
        let a = m.paint(&g, 512, false, 100, || true).unwrap();
        assert_eq!(a.dimensions(), g.dimensions());
        assert!(a.pixels().any(|p| p[0].abs_diff(p[2]) > 4));
        m.cover(
            dir,
            "test",
            &RgbImage::from_pixel(64, 64, image::Rgb([244, 120, 99])),
        )
        .unwrap();
        let b = m.paint(&g, 768, true, 100, || true).unwrap();
        assert_ne!(a, b);
    }
}
