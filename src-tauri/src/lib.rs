pub mod commands;
pub mod error;
pub mod models;
pub mod modules;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{Manager, WindowEvent};

use crate::models::AutoReplyRule;
use crate::modules::macros;
use crate::modules::scheduler::SendScheduler;
use crate::modules::storage::Storage;
use crate::modules::transport::CommEngine;
use crate::modules::tray;
use crate::modules::updater::UpdaterService;

/// 桌面端共享应用状态
pub struct AppState {
    pub storage: Storage,
    pub engine: Arc<CommEngine>,
    pub scheduler: Arc<SendScheduler>,
    pub updater: UpdaterService,
    /// 关闭主窗口时是否最小化到系统托盘（false 表示直接退出应用）
    pub close_to_tray: Arc<AtomicBool>,
}

/// 启动时从本地持久化记录恢复自动回复规则、自定义宏变量表及窗口关闭偏好
fn restore_persisted_state(storage: &Storage, engine: &CommEngine) -> bool {
    let mut close_to_tray = false;
    if let Ok(prefs) = storage.list_preferences() {
        if let Some(raw_rules) = prefs.get("autoReplyRules") {
            if let Ok(rules) = serde_json::from_value::<Vec<AutoReplyRule>>(raw_rules.clone()) {
                engine.auto_reply().set_rules(rules);
            }
        }
        if let Some(val) = prefs.get("closeToTray").and_then(|v| v.as_bool()) {
            close_to_tray = val;
        }
    }
    if let Ok(vars) = storage.list_custom_macros() {
        macros::set_custom_macros(vars);
    }
    close_to_tray
}

/// 启动 NetBox Tauri 桌面应用
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let db_path = Storage::default_db_path();
            let storage = Storage::open(db_path)
                .map_err(|e| std::io::Error::other(format!("初始化本地数据失败：{e}")))?;
            let runtime_handle = tauri::async_runtime::handle();
            let engine = CommEngine::new(storage.clone(), runtime_handle.inner());
            let close_to_tray = restore_persisted_state(&storage, &engine);
            let scheduler = SendScheduler::new();
            let updater = UpdaterService::new();

            app.manage(AppState {
                storage,
                engine,
                scheduler,
                updater,
                close_to_tray: Arc::new(AtomicBool::new(close_to_tray)),
            });
            tray::setup_tray(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let minimize = window
                    .try_state::<AppState>()
                    .is_some_and(|s| s.close_to_tray.load(Ordering::Relaxed));
                if minimize {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            // 通信连接与串口
            commands::transport::subscribe_events,
            commands::transport::conn_open,
            commands::transport::conn_close,
            commands::transport::conn_send,
            commands::transport::conn_kick_client,
            commands::transport::serial_list_ports,
            // 定时与顺序发送调度
            commands::scheduler::task_start_loop,
            commands::scheduler::task_start_sequence,
            commands::scheduler::task_stop,
            // 离线存储与导入导出
            commands::storage::storage_bootstrap,
            commands::storage::storage_has_migrated,
            commands::storage::storage_upsert_profile,
            commands::storage::storage_replace_profiles,
            commands::storage::storage_delete_profile,
            commands::storage::storage_save_send_items,
            commands::storage::storage_set_preference,
            commands::storage::storage_export_bundle,
            commands::storage::storage_export_bundle_to_file,
            commands::storage::storage_import_bundle,
            commands::storage::storage_import_bundle_from_file,
            commands::storage::storage_list_sessions,
            commands::storage::storage_list_session_frames,
            commands::storage::storage_export_session_jsonl,
            commands::storage::storage_export_session_to_file,
            commands::storage::storage_delete_session,
            // 自动回复、宏与网络工具
            commands::automation::auto_reply_set_rules,
            commands::automation::macro_reset_counter,
            commands::automation::macro_set_custom_vars,
            commands::automation::net_list_local_addresses,
            commands::automation::net_send_wol,
            // 系统目录与外部链接
            commands::system::app_data_overview,
            commands::system::app_open_data_dir,
            commands::system::app_open_url,
            // 官方签名在线更新
            commands::updater::updater_check,
            commands::updater::updater_download_and_install,
            commands::updater::updater_relaunch,
        ])
        .build(tauri::generate_context!())
        .expect("无法启动 NetBox 桌面应用");

    app.run(|handle, event| match event {
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen {
            has_visible_windows,
            ..
        } => {
            if !has_visible_windows {
                tray::show_main_window(handle);
            }
        }
        tauri::RunEvent::Exit => {
            if let Some(state) = handle.try_state::<AppState>() {
                let scheduler = Arc::clone(&state.scheduler);
                let engine = Arc::clone(&state.engine);
                let storage = state.storage.clone();
                tauri::async_runtime::block_on(async move {
                    scheduler.stop_all().await;
                    engine.close_all().await;
                });
                storage.flush_frames();
            }
        }
        _ => {}
    });
}
