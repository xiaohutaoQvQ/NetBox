use tauri::State;

use crate::models::{AutoReplyRule, CustomMacroVar, LocalAddressInfo};
use crate::modules::{macros, net_tools};
use crate::AppState;

/// 更新并持久化智能自动回复规则
#[tauri::command]
pub fn auto_reply_set_rules(
    rules: Vec<AutoReplyRule>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let val = serde_json::to_value(&rules).map_err(|e| e.to_string())?;
    state.storage.set_preference("autoReplyRules", &val)?;
    state.engine.auto_reply().set_rules(rules);
    Ok(())
}

/// 重置动态变量宏计数器
#[tauri::command]
pub fn macro_reset_counter() {
    macros::reset_macro_counter();
}

/// 更新并持久化自定义宏变量表（写入独立 custom_macros 表并热更新内存引擎）
#[tauri::command]
pub fn macro_set_custom_vars(
    vars: Vec<CustomMacroVar>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.storage.save_custom_macros(&vars)?;
    macros::set_custom_macros(vars);
    Ok(())
}

/// 获取本机活跃局域网 IP 地址列表
#[tauri::command]
pub fn net_list_local_addresses() -> Vec<LocalAddressInfo> {
    net_tools::list_local_addresses()
}

/// 发送 Wake-on-LAN 局域网唤醒魔术包
#[tauri::command]
pub fn net_send_wol(
    mac: String,
    broadcast_addr: Option<String>,
    port: Option<u16>,
) -> Result<String, String> {
    net_tools::send_wol_packet(
        &mac,
        broadcast_addr.as_deref().unwrap_or("255.255.255.255"),
        port.unwrap_or(9),
    )
}
