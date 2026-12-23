//! Windows 端 ONNX Runtime Session 构建工具：优先尝试 DirectML（GPU/NPU 加速），失败自动降级至 CPU。

use ort::session::Session;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;

static ORT_ENV: LazyLock<Result<ort::environment::Environment, String>> = LazyLock::new(|| {
    ort::init()
        .with_telemetry(false)
        .build()
        .map_err(|e| e.to_string())
});

static DIRECTML_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn active_backend_name() -> &'static str {
    if DIRECTML_ACTIVE.load(Ordering::Relaxed) {
        "ort-directml"
    } else {
        "ort-cpu"
    }
}

fn cpu_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(2, 8))
        .unwrap_or(4)
}

/// 创建 ONNX Session：`prefer_gpu = true` 时显式尝试 DirectML EP，失败自动回退 CPU EP 并准确记录后端状态。
pub fn build_session(model_path: &Path, prefer_gpu: bool) -> Result<Session, String> {
    let env = ORT_ENV.as_ref().map_err(Clone::clone)?;

    if prefer_gpu {
        let gpu_attempt: Result<Session, String> = (|| {
            let mut builder = Session::builder(env).map_err(|e| e.to_string())?;
            builder = builder
                .with_execution_providers([ort::ep::DirectML::default().build().error_on_failure()])
                .map_err(|e| e.to_string())?;
            builder
                .commit_from_file(model_path)
                .map_err(|e| e.to_string())
        })();
        match gpu_attempt {
            Ok(session) => {
                DIRECTML_ACTIVE.store(true, Ordering::Relaxed);
                return Ok(session);
            }
            Err(err) => {
                tracing::warn!(
                    path = %model_path.display(),
                    %err,
                    "DirectML 加速初始化失败，自动降级为 CPU 推理"
                );
            }
        }
    }

    let mut builder = Session::builder(env).map_err(|e| e.to_string())?;
    builder = builder
        .with_execution_providers([ort::ep::CPU::default().build()])
        .map_err(|e| e.to_string())?;
    builder = builder
        .with_intra_threads(cpu_threads())
        .map_err(|e| e.to_string())?;
    builder
        .commit_from_file(model_path)
        .map_err(|e| e.to_string())
}
