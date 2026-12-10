use std::sync::Arc;

use tauri::State;

use crate::models::{LoopTaskRequest, SequenceTaskRequest};
use crate::AppState;

/// 启动后端高精度循环发送任务
#[tauri::command]
pub async fn task_start_loop(
    req: LoopTaskRequest,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .scheduler
        .start_loop(Arc::clone(&state.engine), req)
        .await
}

/// 启动后端顺序发送任务
#[tauri::command]
pub async fn task_start_sequence(
    req: SequenceTaskRequest,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .scheduler
        .start_sequence(Arc::clone(&state.engine), req)
        .await
}

/// 停止指定发送任务
#[tauri::command]
pub async fn task_stop(task_id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.scheduler.stop_task(&task_id, &state.engine).await;
    Ok(())
}
