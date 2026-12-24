use super::{progress, DIM};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{atomic::Ordering, LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::AppHandle;

#[cfg(target_os = "windows")]
pub const TEXT_RELEASE_TAG: &str = "siglip2-text-zh-en-onnx-v1";
#[cfg(not(target_os = "windows"))]
pub const TEXT_RELEASE_TAG: &str = "siglip2-text-zh-en-v1";

#[cfg(target_os = "windows")]
pub const TEXT_ARCHIVE_FILENAME: &str = "SigLIP2-text-zh-en-onnx-offline.zip";
#[cfg(not(target_os = "windows"))]
pub const TEXT_ARCHIVE_FILENAME: &str = "SigLIP2-text-zh-en-offline.zip";

#[cfg(target_os = "windows")]
const TEXT_ARCHIVE_SIZE: u64 = 115_307_261;
#[cfg(not(target_os = "windows"))]
const TEXT_ARCHIVE_SIZE: u64 = 114_803_368;

#[cfg(target_os = "windows")]
const TEXT_ARCHIVE_SHA: &str = "d0ec0c4293ba5118f2053e7d55cfb52bf07738513e9ed06864759f5b68446c46";
#[cfg(not(target_os = "windows"))]
const TEXT_ARCHIVE_SHA: &str = "47a99950188977dbffb40dddf9aec26e07bac150e2358c6ca89c354ed0d089ec";

#[cfg(target_os = "windows")]
const TEXT_PKG_NAME: &str = "siglip2-text-zh-en.onnx";
#[cfg(not(target_os = "windows"))]
const TEXT_PKG_NAME: &str = "SigLIPText.mlpackage";

#[cfg(target_os = "windows")]
const TEXT_ONNX_DATA_NAME: &str = "siglip2-text-zh-en.onnx.data";
#[cfg(target_os = "windows")]
const WIN_TEXT_ONNX_SIZE: u64 = 126_680_876;
#[cfg(target_os = "windows")]
const WIN_TEXT_ONNX_SHA: &str = "b9c15e483ea60904259c404fe480fb06e152a2fe4c4f4caf4552d6ee89dddc56";

const TEXT_VOCAB_NAME: &str = "vocab_zh_en.json";
const IDLE_UNLOAD_SECS: u64 = 300;
const MAX_SEQ_LEN: usize = 64;

#[cfg(not(target_os = "windows"))]
const PKG_FILES: &[(&str, u64, &str)] = &[
    (
        "Manifest.json",
        617,
        "44fd52a2d8887f36ed3de99625e685024ef928d268ab84ca7482ad372d8a4475",
    ),
    (
        "Data/com.apple.CoreML/model.mlmodel",
        146_205,
        "ebf224218cabe91613f55ba10fac806fa04fad54405e04748b6da6c6824ca820",
    ),
    (
        "Data/com.apple.CoreML/weights/weight.bin",
        125_947_712,
        "a8824f096ee49f8399a2f4db84ea698c3415c4475ff553d58987ba173cb306d2",
    ),
];
const VOCAB_SIZE_BYTES: u64 = 953_043;
const VOCAB_SHA: &str = "9379c1970394cd911b20d3610efd50e1e553639cb4d2246908f5c0300c4085f9";

pub fn text_archive_url() -> String {
    super::model::ARCHIVE_URL.replace(
        "siglip2-int8-v1/SigLIP2-offline.zip",
        &format!("{TEXT_RELEASE_TAG}/{TEXT_ARCHIVE_FILENAME}"),
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextModelStatus {
    pub installed: bool,
    pub image_index_ready: bool,
    pub image_indexed_count: usize,
    pub vocab_size: usize,
    pub release_url: String,
}

#[derive(Debug, Deserialize)]
struct PrunedVocabFile {
    pieces: Vec<(String, f32)>,
    #[serde(default = "default_eos")]
    eos_id: i32,
    #[serde(default)]
    pad_id: i32,
    #[serde(default = "default_max_len")]
    max_len: usize,
}

fn default_eos() -> i32 {
    1
}
fn default_max_len() -> usize {
    MAX_SEQ_LEN
}

/// 纯 Rust Gemma SentencePiece BPE 分词器，专门加载裁剪后的中英双语词表（含 UTF-8 字节回退）。
pub struct ZhEnTokenizer {
    piece_to_id: HashMap<String, (i32, f32)>,
    byte_to_id: [Option<i32>; 256],
    eos_id: i32,
    pad_id: i32,
    max_len: usize,
    vocab_size: usize,
}

impl ZhEnTokenizer {
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("无法读取词表文件: {e}"))?;
        let parsed: PrunedVocabFile =
            serde_json::from_str(&raw).map_err(|e| format!("词表格式无效: {e}"))?;
        if parsed.pieces.is_empty() {
            return Err("词表为空".into());
        }
        let mut piece_to_id = HashMap::with_capacity(parsed.pieces.len());
        let mut byte_to_id = [None; 256];

        for (idx, (piece, score)) in parsed.pieces.iter().enumerate() {
            let id = idx as i32;
            if piece.len() == 6 && piece.starts_with("<0x") && piece.ends_with('>') {
                if let Ok(b) = u8::from_str_radix(&piece[3..5], 16) {
                    byte_to_id[b as usize] = Some(id);
                }
                continue;
            }
            if id == parsed.eos_id
                || id == parsed.pad_id
                || (piece.starts_with('<') && piece.ends_with('>'))
            {
                continue;
            }
            piece_to_id.insert(piece.clone(), (id, *score));
        }

        Ok(Self {
            piece_to_id,
            byte_to_id,
            eos_id: parsed.eos_id,
            pad_id: parsed.pad_id,
            max_len: parsed.max_len.clamp(16, 128),
            vocab_size: parsed.pieces.len(),
        })
    }

    pub fn vocab_size(&self) -> usize {
        self.vocab_size
    }

    /// SigLIP 2（GemmaTokenizer）BPE 预处理：小写化、压缩内部空白为 `▁`（不加句首 `▁`）、
    /// 未知字符按 UTF-8 字节回退（不参与合并）、按最高分贪心合并相邻对、补齐到 64 token。
    pub fn encode(&self, text: &str) -> Vec<i32> {
        let lowered = text.trim().to_lowercase();
        if lowered.is_empty() {
            let mut out = vec![self.pad_id; self.max_len];
            out[0] = self.eos_id;
            return out;
        }
        let mut normalized = String::with_capacity(lowered.len() + 8);
        let mut prev_space = false;
        for ch in lowered.chars() {
            if ch.is_whitespace() {
                if !prev_space {
                    normalized.push('▁');
                    prev_space = true;
                }
            } else {
                normalized.push(ch);
                prev_space = false;
            }
        }
        if normalized.is_empty() {
            let mut out = vec![self.pad_id; self.max_len];
            out[0] = self.eos_id;
            return out;
        }

        let mut symbols: Vec<(Option<String>, i32)> = Vec::with_capacity(normalized.chars().count());
        let mut ch_buf = [0u8; 4];
        for ch in normalized.chars() {
            let ch_str = ch.encode_utf8(&mut ch_buf);
            if let Some(&(id, _)) = self.piece_to_id.get(ch_str) {
                symbols.push((Some(ch_str.to_string()), id));
            } else {
                for &b in ch_str.as_bytes() {
                    if let Some(bid) = self.byte_to_id[b as usize] {
                        symbols.push((None, bid));
                    }
                }
            }
        }

        let mut merged_buf = String::with_capacity(32);
        while symbols.len() > 1 {
            let mut best_score = f32::NEG_INFINITY;
            let mut best_idx: Option<usize> = None;
            let mut best_id = 0i32;

            for i in 0..(symbols.len() - 1) {
                let (Some(ref left), _) = symbols[i] else {
                    continue;
                };
                let (Some(ref right), _) = symbols[i + 1] else {
                    continue;
                };
                merged_buf.clear();
                merged_buf.push_str(left);
                merged_buf.push_str(right);
                if let Some(&(id, score)) = self.piece_to_id.get(&merged_buf) {
                    if best_idx.is_none() || score > best_score {
                        best_score = score;
                        best_idx = Some(i);
                        best_id = id;
                    }
                }
            }

            let Some(i) = best_idx else {
                break;
            };
            let right = symbols.remove(i + 1).0.unwrap();
            if let Some(ref mut left) = symbols[i].0 {
                left.push_str(&right);
            }
            symbols[i].1 = best_id;
        }

        let mut ids: Vec<i32> = symbols
            .into_iter()
            .take(self.max_len - 1)
            .map(|(_, id)| id)
            .collect();
        ids.push(self.eos_id);
        ids.resize(self.max_len, self.pad_id);
        ids
    }
}

pub fn text_package_dir(model_dir: &Path) -> PathBuf {
    model_dir.join(TEXT_PKG_NAME)
}

pub fn text_vocab_path(model_dir: &Path) -> PathBuf {
    model_dir.join(TEXT_VOCAB_NAME)
}

#[cfg(target_os = "windows")]
pub fn is_installed(model_dir: &Path) -> bool {
    let model = text_package_dir(model_dir);
    let vocab = text_vocab_path(model_dir);
    fs::symlink_metadata(&model).is_ok_and(|m| m.is_file() && m.len() > 1024)
        && fs::symlink_metadata(&vocab).is_ok_and(|m| m.is_file() && m.len() == VOCAB_SIZE_BYTES)
}

#[cfg(not(target_os = "windows"))]
pub fn is_installed(model_dir: &Path) -> bool {
    let pkg = text_package_dir(model_dir);
    let vocab = text_vocab_path(model_dir);
    PKG_FILES.iter().all(|&(file, size, _)| {
        fs::symlink_metadata(pkg.join(file)).is_ok_and(|m| m.is_file() && m.len() == size)
    }) && fs::symlink_metadata(&vocab).is_ok_and(|m| m.is_file() && m.len() == VOCAB_SIZE_BYTES)
}

/// 轻量判断自然语言语义搜图是否可用（避免每次搜索重读词表）。
pub fn is_semantic_search_ready(state: &AppState) -> Result<bool, String> {
    if !is_installed(&state.model_dir) {
        return Ok(false);
    }
    state.db.with_conn(|c| {
        c.query_row(
            "SELECT EXISTS(SELECT 1 FROM semantic_vectors WHERE model = ?1)",
            [super::MODEL],
            |r| r.get(0),
        )
    })
}

static CACHED_VOCAB_SIZE: LazyLock<Mutex<Option<(PathBuf, u64, usize)>>> =
    LazyLock::new(|| Mutex::new(None));

fn resolve_vocab_size(model_dir: &Path) -> usize {
    let vocab_path = text_vocab_path(model_dir);
    let Ok(meta) = fs::symlink_metadata(&vocab_path) else {
        return 0;
    };
    let len = meta.len();
    if let Ok(guard) = CACHED_VOCAB_SIZE.lock() {
        if let Some((ref cached_path, cached_len, size)) = *guard {
            if cached_path == &vocab_path && cached_len == len {
                return size;
            }
        }
    }
    if let Ok(guard) = RUNTIME.lock() {
        if let Some(ref rt) = *guard {
            if rt.model_dir == model_dir {
                let size = rt.tokenizer.vocab_size();
                if let Ok(mut cache) = CACHED_VOCAB_SIZE.lock() {
                    *cache = Some((vocab_path, len, size));
                }
                return size;
            }
        }
    }
    let size = ZhEnTokenizer::load(&vocab_path)
        .map(|t| t.vocab_size())
        .unwrap_or(0);
    if size > 0 {
        if let Ok(mut cache) = CACHED_VOCAB_SIZE.lock() {
            *cache = Some((vocab_path, len, size));
        }
    }
    size
}

pub fn status(state: &AppState) -> Result<TextModelStatus, String> {
    let image_indexed_count: usize = state.db.with_conn(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM semantic_vectors WHERE model = ?1",
            [super::MODEL],
            |r| r.get(0),
        )
    })?;
    let installed = is_installed(&state.model_dir);
    let vocab_size = if installed {
        resolve_vocab_size(&state.model_dir)
    } else {
        0
    };
    Ok(TextModelStatus {
        installed,
        image_index_ready: image_indexed_count > 0,
        image_indexed_count,
        vocab_size,
        release_url: text_archive_url(),
    })
}

fn verify_sha(path: &Path, sha: &str) -> bool {
    if sha.is_empty() {
        return false;
    }
    let Ok(mut input) = fs::File::open(path) else {
        return false;
    };
    let mut digest = Sha256::new();
    std::io::copy(&mut input, &mut digest).is_ok() && format!("{:x}", digest.finalize()) == sha
}

/// 从本地解压目录导入中英双语文本搜索模型包（强校验大小与 SHA-256，拒绝符号链接）。
#[cfg(target_os = "windows")]
pub fn import(state: &AppState, directory: &Path) -> Result<(), String> {
    let root = if fs::symlink_metadata(directory.join(TEXT_PKG_NAME)).is_ok_and(|m| m.is_file()) {
        directory.to_path_buf()
    } else if fs::symlink_metadata(directory.join("SigLIP2-text-zh-en-onnx").join(TEXT_PKG_NAME))
        .is_ok_and(|m| m.is_file())
    {
        directory.join("SigLIP2-text-zh-en-onnx")
    } else if fs::symlink_metadata(directory.join("SigLIP2-text-zh-en").join(TEXT_PKG_NAME))
        .is_ok_and(|m| m.is_file())
    {
        directory.join("SigLIP2-text-zh-en")
    } else {
        return Err(
            "找不到完整的语义搜索模型包（需包含 siglip2-text-zh-en.onnx 与 vocab_zh_en.json）"
                .into(),
        );
    };

    let src_model = root.join(TEXT_PKG_NAME);
    let src_vocab = root.join(TEXT_VOCAB_NAME);
    if !fs::symlink_metadata(&src_model)
        .is_ok_and(|m| m.is_file() && m.len() == WIN_TEXT_ONNX_SIZE)
        || !verify_sha(&src_model, WIN_TEXT_ONNX_SHA)
    {
        return Err("语义搜索 ONNX 模型文件不完整或版本不匹配，请重新下载解压后重试".into());
    }
    if !fs::symlink_metadata(&src_vocab)
        .is_ok_and(|m| m.is_file() && m.len() == VOCAB_SIZE_BYTES)
        || !verify_sha(&src_vocab, VOCAB_SHA)
    {
        return Err("语义搜索词表文件不完整或版本不匹配，请重新下载解压后重试".into());
    }

    let parsed_tok = ZhEnTokenizer::load(&src_vocab)?;
    let vocab_size = parsed_tok.vocab_size();

    if !crate::commands::storage::safe_root(&state.model_dir) {
        return Err("模型目录路径异常".into());
    }
    fs::create_dir_all(&state.model_dir).map_err(|e| e.to_string())?;
    if !state.model_dir.join("LICENSE").is_file() {
        let _ = fs::write(
            state.model_dir.join("LICENSE"),
            include_bytes!("../../../resources/SigLIP-LICENSE"),
        );
    }
    if !state.model_dir.join("NOTICE").is_file() {
        let _ = fs::write(
            state.model_dir.join("NOTICE"),
            include_bytes!("../../../resources/SigLIP-NOTICE"),
        );
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消".into());
    }

    let staging = crate::commands::storage::work(&state.model_dir)?;
    let staged_model = staging.path().join(TEXT_PKG_NAME);
    fs::copy(&src_model, &staged_model).map_err(|e| e.to_string())?;
    if !verify_sha(&staged_model, WIN_TEXT_ONNX_SHA) {
        return Err("导入模型文件校验失败".into());
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消".into());
    }
    let staged_vocab = staging.path().join(TEXT_VOCAB_NAME);
    fs::copy(&src_vocab, &staged_vocab).map_err(|e| e.to_string())?;
    if !verify_sha(&staged_vocab, VOCAB_SHA) {
        return Err("导入词表文件校验失败".into());
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消".into());
    }

    unload_cached_encoder();
    let dst_model = text_package_dir(&state.model_dir);
    let dst_vocab = text_vocab_path(&state.model_dir);
    let _ = fs::remove_file(&dst_model);
    fs::rename(&staged_model, &dst_model).map_err(|e| e.to_string())?;
    let stale_data = state.model_dir.join(TEXT_ONNX_DATA_NAME);
    if fs::symlink_metadata(&stale_data).is_ok_and(|m| m.is_file()) {
        let _ = fs::remove_file(stale_data);
    }
    let _ = fs::remove_file(&dst_vocab);
    fs::rename(&staged_vocab, &dst_vocab).map_err(|e| e.to_string())?;
    if let Ok(mut cache) = CACHED_VOCAB_SIZE.lock() {
        *cache = Some((dst_vocab, VOCAB_SIZE_BYTES, vocab_size));
    }
    Ok(())
}

/// 从本地解压目录导入中英双语文本搜索模型包（白名单校验大小与 SHA-256，拒绝符号链接并原子切换）。
#[cfg(not(target_os = "windows"))]
pub fn import(state: &AppState, directory: &Path) -> Result<(), String> {
    let root = if directory.join(TEXT_PKG_NAME).is_dir() {
        directory.to_path_buf()
    } else if directory.join("SigLIP2-text-zh-en").join(TEXT_PKG_NAME).is_dir() {
        directory.join("SigLIP2-text-zh-en")
    } else {
        return Err("找不到完整的语义搜索模型包（需包含 SigLIPText.mlpackage 与 vocab_zh_en.json）".into());
    };

    let src_pkg = root.join(TEXT_PKG_NAME);
    let src_vocab = root.join(TEXT_VOCAB_NAME);
    for &(file, size, sha) in PKG_FILES {
        let from = src_pkg.join(file);
        if !fs::symlink_metadata(&from).is_ok_and(|m| m.is_file() && m.len() == size)
            || !verify_sha(&from, sha)
        {
            return Err("语义搜索模型包文件不完整或版本不匹配，请重新下载解压后重试".into());
        }
    }
    if !fs::symlink_metadata(&src_vocab)
        .is_ok_and(|m| m.is_file() && m.len() == VOCAB_SIZE_BYTES)
        || !verify_sha(&src_vocab, VOCAB_SHA)
    {
        return Err("语义搜索词表文件不完整或版本不匹配，请重新下载解压后重试".into());
    }

    let parsed_tok = ZhEnTokenizer::load(&src_vocab)?;
    let vocab_size = parsed_tok.vocab_size();

    if !crate::commands::storage::safe_root(&state.model_dir) {
        return Err("模型目录路径异常".into());
    }
    fs::create_dir_all(&state.model_dir).map_err(|e| e.to_string())?;
    if !state.model_dir.join("LICENSE").is_file() {
        let _ = fs::write(
            state.model_dir.join("LICENSE"),
            include_bytes!("../../../resources/SigLIP-LICENSE"),
        );
    }
    if !state.model_dir.join("NOTICE").is_file() {
        let _ = fs::write(
            state.model_dir.join("NOTICE"),
            include_bytes!("../../../resources/SigLIP-NOTICE"),
        );
    }

    let dst_pkg = text_package_dir(&state.model_dir);
    let dst_vocab = text_vocab_path(&state.model_dir);
    if PKG_FILES
        .iter()
        .all(|&(file, size, sha)| {
            let p = dst_pkg.join(file);
            fs::symlink_metadata(&p).is_ok_and(|m| m.is_file() && m.len() == size)
                && verify_sha(&p, sha)
        })
        && fs::symlink_metadata(&dst_vocab)
            .is_ok_and(|m| m.is_file() && m.len() == VOCAB_SIZE_BYTES)
        && verify_sha(&dst_vocab, VOCAB_SHA)
    {
        if let Ok(mut cache) = CACHED_VOCAB_SIZE.lock() {
            *cache = Some((dst_vocab, VOCAB_SIZE_BYTES, vocab_size));
        }
        return Ok(());
    }

    let staging = crate::commands::storage::work(&state.model_dir)?;
    let next_pkg = staging.path().join("model");
    for &(file, _, sha) in PKG_FILES {
        if state.scan_cancel.load(Ordering::Relaxed) {
            return Err("已取消".into());
        }
        let part = next_pkg.join(file);
        fs::create_dir_all(part.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::copy(src_pkg.join(file), &part).map_err(|e| e.to_string())?;
        if !verify_sha(&part, sha) {
            return Err("导入模型文件校验失败".into());
        }
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消".into());
    }
    let next_vocab = staging.path().join(TEXT_VOCAB_NAME);
    fs::copy(&src_vocab, &next_vocab).map_err(|e| e.to_string())?;
    if !verify_sha(&next_vocab, VOCAB_SHA) {
        return Err("导入词表文件校验失败".into());
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消".into());
    }

    unload_cached_encoder();
    crate::commands::storage::publish_package(
        &next_pkg,
        &dst_pkg,
        &PKG_FILES.iter().map(|f| f.0).collect::<Vec<_>>(),
    )?;
    if !crate::commands::storage::safe_root(&dst_vocab) {
        return Err("词表目标路径异常".into());
    }
    fs::rename(&next_vocab, &dst_vocab).map_err(|e| e.to_string())?;
    if let Ok(mut cache) = CACHED_VOCAB_SIZE.lock() {
        *cache = Some((dst_vocab, VOCAB_SIZE_BYTES, vocab_size));
    }
    Ok(())
}

pub fn download_and_install(state: &AppState, app: Option<&AppHandle>) -> Result<(), String> {
    if is_installed(&state.model_dir) {
        return Ok(());
    }
    if !cfg!(any(target_os = "macos", target_os = "windows")) {
        return Err("当前系统暂不支持在线下载自然语言搜图包".into());
    }
    if !crate::commands::storage::safe_root(&state.model_dir) {
        return Err("模型目录路径异常".into());
    }
    fs::create_dir_all(&state.model_dir).map_err(|e| e.to_string())?;
    let temp = crate::commands::storage::work(&state.model_dir)?;
    let archive = temp.path().join("text-model.zip");
    let url = text_archive_url();

    let download_res = crate::platform::net::download_file(
        &url,
        &archive,
        TEXT_ARCHIVE_SIZE,
        |downloaded| {
            if state.scan_cancel.load(Ordering::Relaxed) {
                return false;
            }
            progress(
                state,
                app,
                "正在下载自然语言搜图包",
                downloaded as usize,
                TEXT_ARCHIVE_SIZE as usize,
            );
            true
        },
    );

    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消下载".into());
    }
    download_res.map_err(|_| "自然语言搜图包下载失败，请检查网络或使用离线导入".to_string())?;

    progress(state, app, "正在检查自然语言搜图包", 0, 0);
    if !verify_sha(&archive, TEXT_ARCHIVE_SHA) {
        return Err("自然语言搜图包校验失败，请重新下载".into());
    }
    progress(state, app, "正在解压自然语言搜图包", 0, 0);
    crate::platform::net::extract_zip(&archive, temp.path())
        .map_err(|_| "自然语言搜图包解压失败，请检查磁盘空间".to_string())?;
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Err("已取消下载".into());
    }
    import(state, temp.path())
}

pub fn remove(state: &AppState) -> Result<(), String> {
    unload_cached_encoder();
    crate::commands::storage::remove_kind(state, crate::commands::storage::Kind::TextSearch)
}

struct LoadedTextRuntime {
    model_dir: PathBuf,
    tokenizer: ZhEnTokenizer,
    encoder: TextEncoder,
    last_used: Instant,
}

static RUNTIME: LazyLock<Mutex<Option<LoadedTextRuntime>>> = LazyLock::new(|| Mutex::new(None));

pub fn unload_cached_encoder() {
    if let Ok(mut guard) = RUNTIME.lock() {
        *guard = None;
    }
    if let Ok(mut cache) = CACHED_VOCAB_SIZE.lock() {
        *cache = None;
    }
}

fn spawn_idle_reaper() {
    use std::sync::atomic::AtomicBool;
    static REAPER_STARTED: AtomicBool = AtomicBool::new(false);
    if REAPER_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("kuro-siglip-text-reaper".into())
        .spawn(|| loop {
            std::thread::sleep(Duration::from_secs(60));
            let should_stop = if let Ok(mut guard) = RUNTIME.lock() {
                if guard
                    .as_ref()
                    .is_some_and(|rt| rt.last_used.elapsed() > Duration::from_secs(IDLE_UNLOAD_SECS))
                {
                    *guard = None;
                    true
                } else {
                    guard.is_none()
                }
            } else {
                true
            };
            if should_stop {
                REAPER_STARTED.store(false, Ordering::Release);
                break;
            }
        });
}

/// 将自然语言查询编码为 768 维 L2 归一化向量（懒加载文本塔，5 分钟闲置自动释放）。
pub fn encode_query(state: &AppState, query: &str) -> Result<Option<[f32; DIM]>, String> {
    if !is_installed(&state.model_dir) {
        return Ok(None);
    }
    let mut guard = RUNTIME
        .lock()
        .map_err(|_| "text encoder mutex poisoned".to_string())?;
    let need_reload = guard
        .as_ref()
        .map(|rt| {
            rt.model_dir != state.model_dir
                || rt.last_used.elapsed() > Duration::from_secs(IDLE_UNLOAD_SECS)
        })
        .unwrap_or(true);
    if need_reload {
        *guard = None;
        let tokenizer = ZhEnTokenizer::load(&text_vocab_path(&state.model_dir))?;
        let encoder = TextEncoder::open(&text_package_dir(&state.model_dir))?;
        *guard = Some(LoadedTextRuntime {
            model_dir: state.model_dir.clone(),
            tokenizer,
            encoder,
            last_used: Instant::now(),
        });
        spawn_idle_reaper();
    }
    let rt = guard.as_mut().unwrap();
    rt.last_used = Instant::now();
    let token_ids = rt.tokenizer.encode(query);
    Ok(rt.encoder.encode(&token_ids))
}

#[cfg(target_os = "macos")]
mod native {
    use super::DIM;
    use std::ffi::{c_char, c_void, CString};
    use std::path::Path;

    extern "C" {
        fn kuro_siglip_text_open(path: *const c_char) -> *mut c_void;
        fn kuro_siglip_text_close(handle: *mut c_void);
        fn kuro_siglip_text_encode(
            handle: *mut c_void,
            token_ids: *const i32,
            token_len: usize,
            out: *mut f32,
        ) -> bool;
    }

    pub struct TextEncoder(*mut c_void);
    unsafe impl Send for TextEncoder {}

    impl TextEncoder {
        pub fn open(pkg_path: &Path) -> Result<Self, String> {
            let path = CString::new(pkg_path.as_os_str().as_encoded_bytes())
                .map_err(|e| e.to_string())?;
            let ptr = unsafe { kuro_siglip_text_open(path.as_ptr()) };
            if ptr.is_null() {
                return Err("无法加载自然语言搜图模型包，请检查模型文件是否完整".into());
            }
            Ok(Self(ptr))
        }

        pub fn encode(&self, token_ids: &[i32]) -> Option<[f32; DIM]> {
            let mut out = [0.0f32; DIM];
            if !unsafe {
                kuro_siglip_text_encode(self.0, token_ids.as_ptr(), token_ids.len(), out.as_mut_ptr())
            } {
                return None;
            }
            let norm = out.iter().map(|v| v * v).sum::<f32>().sqrt();
            if !norm.is_finite() || norm < 0.001 {
                return None;
            }
            out.iter_mut().for_each(|v| *v /= norm);
            Some(out)
        }
    }

    impl Drop for TextEncoder {
        fn drop(&mut self) {
            unsafe { kuro_siglip_text_close(self.0) }
        }
    }
}

#[cfg(target_os = "macos")]
use native::TextEncoder;

#[cfg(target_os = "windows")]
struct TextEncoder(crate::platform::windows::siglip::TextOnnxEncoder);
#[cfg(target_os = "windows")]
impl TextEncoder {
    fn open(model_path: &Path) -> Result<Self, String> {
        crate::platform::windows::siglip::TextOnnxEncoder::open(model_path).map(Self)
    }
    fn encode(&self, token_ids: &[i32]) -> Option<[f32; DIM]> {
        self.0.encode(token_ids)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
struct TextEncoder;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl TextEncoder {
    fn open(_: &Path) -> Result<Self, String> {
        Err("当前系统暂不支持该文本搜图模型".into())
    }
    fn encode(&self, _: &[i32]) -> Option<[f32; DIM]> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn bpe_tokenizer_encodes_without_leading_metaspace_and_falls_back_to_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let vocab_path = dir.path().join("vocab.json");
        let vocab = serde_json::json!({
            "eos_id": 1,
            "pad_id": 0,
            "max_len": 64,
            "pieces": [
                ["<pad>", 0],
                ["<eos>", 0],
                ["<bos>", 0],
                ["<unk>", 0],
                ["<0xF0>", 0],
                ["<0x9F>", 0],
                ["<0x90>", 0],
                ["<0xB1>", 0],
                ["a", -10],
                ["▁", -20],
                ["c", -11],
                ["t", -12],
                ["▁c", -5],
                ["at", -3],
                ["▁cat", -2],
                ["▁a", -1],
                ["猫", -50]
            ]
        });
        fs::write(&vocab_path, vocab.to_string()).unwrap();

        let tok = ZhEnTokenizer::load(&vocab_path).unwrap();
        // 验证：小写化、无句首 `▁`（"A" -> "a" 而不是 "▁a"）、内部空格转 `▁` 并按最高分合并、末尾 EOS + PAD
        let ids = tok.encode("A   Cat");
        assert_eq!(ids.len(), 64);
        assert_eq!(&ids[..4], &[8, 14, 1, 0]);
        assert!(ids[3..].iter().all(|&id| id == 0));

        // 验证：未在词表中的字符（🐱 UTF-8: F0 9F 90 B1）回退到 <0xXX> 字节 token 且不参与合并
        let emoji_ids = tok.encode("猫🐱");
        assert_eq!(emoji_ids.len(), 64);
        assert_eq!(&emoji_ids[..7], &[16, 4, 5, 6, 7, 1, 0]);

        // 验证：空字符串返回 [eos, pad, ...]
        let empty_ids = tok.encode("   ");
        assert_eq!(empty_ids.len(), 64);
        assert_eq!(empty_ids[0], 1);
        assert!(empty_ids[1..].iter().all(|&id| id == 0));
    }

    #[test]
    #[ignore = "requires SigLIP2-text-zh-en-offline.zip in .kurobox"]
    fn imports_archive_and_matches_reference_prompts() {
        let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../.kurobox")
            .join(TEXT_ARCHIVE_FILENAME);
        assert!(archive.is_file(), "missing archive: {}", archive.display());
        assert!(
            verify_sha(&archive, TEXT_ARCHIVE_SHA),
            "archive SHA-256 mismatch"
        );

        let dir = tempfile::tempdir().unwrap();
        crate::platform::net::extract_zip(&archive, dir.path()).unwrap();

        let state = AppState::new(
            Database::open(Path::new(":memory:")).unwrap(),
            dir.path().join("thumb"),
        );
        import(&state, dir.path()).unwrap();
        assert!(is_installed(&state.model_dir));

        let labels: serde_json::Value =
            serde_json::from_str(include_str!("../../../../src/types/siglip.json")).unwrap();
        let keys = ["cat", "dog", "sunset", "document", "receipt", "qr", "code"];
        for key in keys {
            let prompt = labels[key][1].as_str().unwrap();
            let vec = encode_query(&state, prompt).unwrap().unwrap();
            let (_, ref_vec) = super::super::PROMPTS
                .iter()
                .find(|(k, _)| *k == key)
                .expect("prompt key present");
            let cos: f32 = vec.iter().zip(ref_vec.iter()).map(|(a, b)| a * b).sum();
            println!("prompt {key}: cos = {cos:.4}");
            assert!(cos >= 0.985, "prompt {key} cosine too low: {cos}");
        }

        let zh_cases: &[(&str, &[&str])] = &[
            ("草坪上的猫", &["cat"]),
            ("海边日落", &["sunset", "sea"]),
        ];
        for (query, expected_any) in zh_cases {
            let vec = encode_query(&state, query).unwrap().unwrap();
            let mut scores: Vec<(&str, f32)> = super::super::PROMPTS
                .iter()
                .map(|(k, ref_vec)| {
                    let s: f32 = vec.iter().zip(ref_vec.iter()).map(|(a, b)| a * b).sum();
                    (*k, s)
                })
                .collect();
            scores.sort_by(|a, b| b.1.total_cmp(&a.1));
            let top3 = &scores[..3];
            println!("zh query 「{query}」 top3 = {:?}", top3);
            assert!(
                top3.iter().any(|(k, _)| expected_any.contains(k)),
                "zh query 「{query}」 top3 {:?} did not contain any of {:?}",
                top3,
                expected_any
            );
        }
    }
}
