use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::State;

use crate::models::{
    KernelEvent, OpenConnectionRequest, PortInfo, SendPayloadRequest, APP_VERSION,
};
use crate::AppState;

/// 前端订阅内核实时事件流（采用 Tauri v2 Channel，支持高效批量推帧）
#[tauri::command]
pub fn subscribe_events(
    on_event: Channel<KernelEvent>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let channel = on_event.clone();
    state.engine.set_event_callback(Arc::new(move |event| {
        let _ = channel.send(event);
    }));
    let _ = on_event.send(KernelEvent::Hello {
        version: APP_VERSION.to_string(),
        session_id: state.storage.current_session_id().to_string(),
    });
    Ok(())
}

/// 打开 TCP / UDP / 串口连接
#[tauri::command]
pub async fn conn_open(
    req: OpenConnectionRequest,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.engine.open(req).await
}

/// 关闭指定连接并自动停止其关联的定时任务
#[tauri::command]
pub async fn conn_close(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.scheduler.stop_tasks_for_target(&id, &state.engine).await;
    state.engine.close(&id).await;
    Ok(())
}

/// 发送一次数据报文
#[tauri::command]
pub async fn conn_send(
    req: SendPayloadRequest,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.engine.send(req).await
}

/// 断开 TCP 服务端的指定客户端
#[tauri::command]
pub async fn conn_kick_client(
    id: String,
    client_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.engine.kick_client(&id, client_id).await
}

/// 枚举当前系统可用串口设备
#[tauri::command]
pub async fn serial_list_ports(state: State<'_, AppState>) -> Result<Vec<PortInfo>, String> {
    let engine = Arc::clone(&state.engine);
    tokio::task::spawn_blocking(move || engine.list_serial_ports())
        .await
        .map_err(|e| format!("枚举串口失败：{e}"))?
}
