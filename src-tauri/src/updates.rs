use crate::state::AppState;
use serde::Serialize;
use std::time::Duration;
use tauri::{ipc::Channel, AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Serialize)]
pub struct Release {
    version: String,
    notes: String,
}

#[derive(Clone, Serialize)]
#[serde(tag = "stage", rename_all = "lowercase")]
pub enum Progress {
    Downloading { received: u64, total: Option<u64> },
    Verifying,
    Installing,
}

async fn latest(app: &AppHandle) -> Result<Option<Update>, String> {
    app.updater_builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("更新配置无效：{e}"))?
        .check()
        .await
        .map_err(|e| format!("无法获取版本信息，请检查网络或前往发布页。{e}"))
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<Release>, String> {
    Ok(latest(&app).await?.map(|update| Release {
        version: update.version,
        notes: update.body.unwrap_or_default(),
    }))
}

fn valid_asset(version: &str, url: &str) -> bool {
    let expected = if cfg!(target_os = "windows") {
        format!(
            "https://github.com/TangerineSpecter/KuroBox/releases/download/v{version}/KuroBox-{}-setup.exe",
            std::env::consts::ARCH
        )
    } else {
        format!(
            "https://github.com/TangerineSpecter/KuroBox/releases/download/v{version}/KuroBox-{}.app.tar.gz",
            std::env::consts::ARCH
        )
    };
    url == expected
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
    progress: Channel<Progress>,
) -> Result<(), String> {
    if cfg!(debug_assertions)
        || app.config().plugins.0["updater"]["pubkey"]
            .as_str()
            .unwrap_or("")
            .is_empty()
    {
        return Err("当前构建未启用签名更新，请从发布页下载安装包".into());
    }
    // 只接受用户已确认的版本。下载地址和签名由后端重新取得。
    let mut update = latest(&app)
        .await?
        .filter(|u| u.version == version && valid_asset(&version, u.download_url.as_str()))
        .ok_or("发布信息已变化或下载地址异常，请重新检查更新")?;
    update.timeout = Some(Duration::from_secs(300));
    let mut received = 0;
    let bytes = update
        .download(
            |size, total| {
                received += size as u64;
                let _ = progress.send(Progress::Downloading { received, total });
            },
            || {
                let _ = progress.send(Progress::Verifying);
            },
        )
        .await
        .map_err(|e| format!("下载或签名校验失败：{e}"))?;

    let tasks = state.tasks.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _exclusive = tasks
            .try_write()
            .map_err(|_| "图库任务正在进行，请完成后再更新")?;
        let _ = progress.send(Progress::Installing);
        update
            .install(bytes)
            .map_err(|e| format!("安装失败，请检查应用目录写入权限。{e}"))?;
        app.restart()
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_is_pinned_to_release_and_native_arch() {
        let suffix = if cfg!(target_os = "windows") {
            "-setup.exe"
        } else {
            ".app.tar.gz"
        };
        let url = format!(
            "https://github.com/TangerineSpecter/KuroBox/releases/download/v1.2.0/KuroBox-{}{}",
            std::env::consts::ARCH,
            suffix
        );
        assert!(valid_asset("1.2.0", &url));
        assert!(!valid_asset("1.2.1", &url));
        assert!(!valid_asset(
            "1.2.0",
            &url.replace("github.com", "example.com")
        ));
        assert!(!valid_asset(
            "1.2.0",
            &url.replace(std::env::consts::ARCH, "other")
        ));
    }
}
