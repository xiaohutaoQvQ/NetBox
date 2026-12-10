use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::error::AppResult;
use crate::models::{UpdateCheckResult, UpdateInstallResult, UpdateProgressEvent};
use crate::modules::updater;
use crate::AppState;

/// 基于 Tauri 官方签名清单（latest.json）检查最新版本
#[tauri::command]
pub async fn updater_check(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<UpdateCheckResult> {
    state.updater.check_for_update(&app).await
}

/// 在线下载、验证 Ed25519 签名并安装更新（通过 Channel 实时推送下载与安装进度）
#[tauri::command]
pub async fn updater_download_and_install(
    app: AppHandle,
    on_progress: Channel<UpdateProgressEvent>,
    state: State<'_, AppState>,
) -> AppResult<UpdateInstallResult> {
    state
        .updater
        .download_and_install(&app, move |progress| {
            let _ = on_progress.send(progress);
        })
        .await
}

/// 更新安装完成后清理连接与落盘数据并优雅重启应用
#[tauri::command]
pub async fn updater_relaunch(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    state.scheduler.stop_all().await;
    state.engine.close_all().await;
    state.storage.flush_frames();
    updater::relaunch_after_update(&app)
}
