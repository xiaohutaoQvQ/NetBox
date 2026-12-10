use std::sync::atomic::Ordering;

use chrono::Local;
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::models::{
    AppStorageSnapshot, ExportBundle, FrameRecord, ImportFileResult, SessionSummary,
    StoredProfile, StoredSendItem, TransportKind,
};
use crate::AppState;

/// 读取启动快照
#[tauri::command]
pub fn storage_bootstrap(state: State<'_, AppState>) -> Result<AppStorageSnapshot, String> {
    state.storage.load_snapshot()
}

/// 查询是否已执行过旧版 localStorage 迁移
#[tauri::command]
pub fn storage_has_migrated(state: State<'_, AppState>) -> Result<bool, String> {
    state.storage.has_migrated_flag()
}

/// 保存单条连接配置
#[tauri::command]
pub fn storage_upsert_profile(
    profile: StoredProfile,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.storage.upsert_profile(&profile)
}

/// 按类型替换全部连接配置
#[tauri::command]
pub fn storage_replace_profiles(
    kind: TransportKind,
    profiles: Vec<StoredProfile>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.storage.replace_profiles_by_kind(kind, &profiles)
}

/// 删除单条连接配置
#[tauri::command]
pub fn storage_delete_profile(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.storage.delete_profile(&id)
}

/// 保存常用报文列表
#[tauri::command]
pub fn storage_save_send_items(
    items: Vec<StoredSendItem>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.storage.save_send_items(&items)
}

/// 保存单项偏好设置
#[tauri::command]
pub fn storage_set_preference(
    key: String,
    value: Value,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.storage.set_preference(&key, &value)?;
    if key == "closeToTray" {
        state
            .close_to_tray
            .store(value.as_bool().unwrap_or(false), Ordering::Relaxed);
    }
    Ok(())
}

/// 导出配置与常用报文包（JSON 数据）
#[tauri::command]
pub fn storage_export_bundle(state: State<'_, AppState>) -> Result<ExportBundle, String> {
    state.storage.export_bundle()
}

/// 弹出系统保存对话框并将配置与常用报文导出为本地 JSON 文件
#[tauri::command]
pub async fn storage_export_bundle_to_file(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let bundle = state.storage.export_bundle()?;
    let content =
        serde_json::to_string_pretty(&bundle).map_err(|e| format!("序列化配置失败：{e}"))?;
    let default_name = format!("netbox-config-{}.json", Local::now().format("%Y%m%d"));

    let Some(path) = pick_save_path(&app, "导出连接配置与常用报文", &default_name, "JSON 配置文件", &["json"]).await? else {
        return Ok(None);
    };
    std::fs::write(&path, content).map_err(|e| format!("写入导出文件失败：{e}"))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// 弹出系统文件选择框并从 JSON 配置文件导入连接配置与常用报文
#[tauri::command]
pub async fn storage_import_bundle_from_file(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<ImportFileResult>, String> {
    let Some(path) = pick_open_path(&app, "导入连接配置与常用报文", "JSON 配置文件", &["json"]).await? else {
        return Ok(None);
    };
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("读取配置文件失败：{e}"))?;
    let bundle: ExportBundle =
        serde_json::from_str(&raw).map_err(|e| format!("配置文件格式不正确：{e}"))?;
    let profiles_count = bundle.profiles.len();
    let send_items_count = bundle.send_items.len();
    let snapshot = state.storage.import_bundle(&bundle)?;
    if let Some(val) = snapshot.preferences.get("closeToTray").and_then(|v| v.as_bool()) {
        state.close_to_tray.store(val, Ordering::Relaxed);
    }
    Ok(Some(ImportFileResult {
        snapshot,
        profiles_count,
        send_items_count,
        path: path.to_string_lossy().into_owned(),
    }))
}

/// 导入配置与常用报文包（直接传入 JSON 结构，供自动迁移使用）
#[tauri::command]
pub fn storage_import_bundle(
    bundle: ExportBundle,
    state: State<'_, AppState>,
) -> Result<AppStorageSnapshot, String> {
    let snapshot = state.storage.import_bundle(&bundle)?;
    if let Some(val) = snapshot.preferences.get("closeToTray").and_then(|v| v.as_bool()) {
        state.close_to_tray.store(val, Ordering::Relaxed);
    }
    Ok(snapshot)
}

/// 列出历史会话摘要
#[tauri::command]
pub fn storage_list_sessions(
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<SessionSummary>, String> {
    state.storage.list_sessions(limit.unwrap_or(30))
}

/// 加载指定会话的报文帧
#[tauri::command]
pub fn storage_list_session_frames(
    session_id: String,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<FrameRecord>, String> {
    state
        .storage
        .list_session_frames(&session_id, limit.unwrap_or(5000))
}

/// 导出指定会话（默认当前会话）为 JSONL 文本
#[tauri::command]
pub fn storage_export_session_jsonl(
    session_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state.storage.export_session_jsonl(session_id.as_deref())
}

/// 弹出系统保存对话框并将指定会话导出为本地 JSONL 文件
#[tauri::command]
pub async fn storage_export_session_to_file(
    app: AppHandle,
    session_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let target_id = session_id
        .as_deref()
        .unwrap_or_else(|| state.storage.current_session_id());
    let content = state.storage.export_session_jsonl(Some(target_id))?;
    let default_name = format!("{target_id}.jsonl");

    let Some(path) = pick_save_path(&app, "导出会话日志（JSONL）", &default_name, "JSONL 日志文件", &["jsonl"]).await? else {
        return Ok(None);
    };
    std::fs::write(&path, content).map_err(|e| format!("写入日志文件失败：{e}"))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// 删除指定历史会话
#[tauri::command]
pub fn storage_delete_session(
    session_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.storage.delete_session(&session_id)
}

async fn pick_save_path(
    app: &AppHandle,
    title: &str,
    default_name: &str,
    filter_name: &str,
    extensions: &[&str],
) -> Result<Option<std::path::PathBuf>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    app.dialog()
        .file()
        .set_title(title)
        .set_file_name(default_name)
        .add_filter(filter_name, extensions)
        .save_file(move |picked| {
            let _ = tx.send(picked);
        });
    let Some(file_path) = rx.await.map_err(|_| "保存对话框异常关闭".to_string())? else {
        return Ok(None);
    };
    file_path
        .into_path()
        .map(Some)
        .map_err(|e| format!("无效的保存路径：{e}"))
}

async fn pick_open_path(
    app: &AppHandle,
    title: &str,
    filter_name: &str,
    extensions: &[&str],
) -> Result<Option<std::path::PathBuf>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    app.dialog()
        .file()
        .set_title(title)
        .add_filter(filter_name, extensions)
        .pick_file(move |picked| {
            let _ = tx.send(picked);
        });
    let Some(file_path) = rx.await.map_err(|_| "文件选择对话框异常关闭".to_string())? else {
        return Ok(None);
    };
    file_path
        .into_path()
        .map(Some)
        .map_err(|e| format!("无效的文件路径：{e}"))
}
