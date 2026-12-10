use tauri::State;

use crate::error::{AppError, AppResult};
use crate::models::DataOverview;
use crate::modules::system;
use crate::AppState;

/// 获取本地数据目录与占用大小
#[tauri::command]
pub fn app_data_overview(state: State<'_, AppState>) -> DataOverview {
    state.storage.flush_frames();
    system::inspect_data_overview(state.storage.db_path())
}

/// 在系统文件管理器中打开数据目录
#[tauri::command]
pub fn app_open_data_dir(state: State<'_, AppState>) -> AppResult<()> {
    let dir = state
        .storage
        .db_path()
        .parent()
        .ok_or_else(|| AppError::System("无法定位数据目录".to_string()))?;
    std::fs::create_dir_all(dir)?;
    system::open_target_in_os(&dir.to_string_lossy())
}

/// 使用系统默认浏览器打开官方外部链接
#[tauri::command]
pub fn app_open_url(url: String) -> AppResult<()> {
    system::open_external_url(&url)
}
