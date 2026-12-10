use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::RwLock;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::models::{KernelEvent, LoopTaskRequest, SequenceTaskRequest, TextEncoding};
use crate::modules::encoding::resolve_payload_bytes;
use crate::modules::macros::expand_macros;
use crate::modules::transport::CommEngine;

/// 最小循环发送间隔（毫秒）
pub const MIN_LOOP_INTERVAL_MS: u64 = 20;

struct RunningTask {
    target_id: String,
    handle: JoinHandle<()>,
}

/// 后端高精度发送调度器：接管循环发送和顺序发送，不受前端渲染和后台节流影响
pub struct SendScheduler {
    tasks: Arc<RwLock<HashMap<String, RunningTask>>>,
}

impl SendScheduler {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            tasks: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    /// 启动循环发送任务
    pub async fn start_loop(
        self: &Arc<Self>,
        engine: Arc<CommEngine>,
        req: LoopTaskRequest,
    ) -> Result<(), String> {
        if req.interval_ms < MIN_LOOP_INTERVAL_MS {
            return Err(format!("循环间隔需 ≥ {MIN_LOOP_INTERVAL_MS}ms"));
        }
        // 启动前先校验一次格式合法性
        let static_bytes = parse_step_bytes(&req.mode, &req.content, req.encoding, req.expand_macros)?;

        // 先停掉同名旧任务
        self.stop_task(&req.task_id, &engine).await;

        let task_id = req.task_id.clone();
        let target_id = req.target_id.clone();
        let client_id = req.client_id.clone();
        let interval_ms = req.interval_ms;
        let mode = req.mode.clone();
        let content = req.content.clone();
        let encoding = req.encoding;
        let use_macros = req.expand_macros && mode == "text" && content.contains("{{");
        let tasks_map = Arc::clone(&self.tasks);
        let engine_task = Arc::clone(&engine);

        engine.emit_event(KernelEvent::TaskState {
            task_id: task_id.clone(),
            running: true,
        });

        let handle = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(interval_ms));
            ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);

            loop {
                ticker.tick().await;
                let payload = if use_macros {
                    match parse_step_bytes(&mode, &content, encoding, true) {
                        Ok(b) => b,
                        Err(err) => {
                            engine_task.emit_event(KernelEvent::Error { message: err });
                            break;
                        }
                    }
                } else {
                    static_bytes.clone()
                };
                if let Err(err) = engine_task
                    .send_bytes(&target_id, payload, client_id.clone())
                    .await
                {
                    engine_task.emit_event(KernelEvent::Error { message: err });
                    break;
                }
            }

            {
                let mut map = tasks_map.write().await;
                map.remove(&task_id);
            }
            engine_task.emit_event(KernelEvent::TaskState {
                task_id,
                running: false,
            });
        });

        {
            let mut map = self.tasks.write().await;
            map.insert(
                req.task_id,
                RunningTask {
                    target_id: req.target_id,
                    handle,
                },
            );
        }
        Ok(())
    }

    /// 启动顺序发送任务
    pub async fn start_sequence(
        self: &Arc<Self>,
        engine: Arc<CommEngine>,
        req: SequenceTaskRequest,
    ) -> Result<(), String> {
        if req.items.is_empty() {
            return Err("没有可发送的报文".to_string());
        }
        let mut prepared = Vec::with_capacity(req.items.len());
        for step in &req.items {
            if step.content.trim().is_empty() {
                continue;
            }
            prepared.push(parse_step_bytes(
                &step.mode,
                &step.content,
                step.encoding,
                step.expand_macros,
            )?);
        }
        if prepared.is_empty() {
            return Err("报文内容均为空".to_string());
        }

        self.stop_task(&req.task_id, &engine).await;

        let task_id = req.task_id.clone();
        let target_id = req.target_id.clone();
        let client_id = req.client_id.clone();
        let gap = Duration::from_millis(req.gap_ms);
        let tasks_map = Arc::clone(&self.tasks);
        let engine_task = Arc::clone(&engine);

        engine.emit_event(KernelEvent::TaskState {
            task_id: task_id.clone(),
            running: true,
        });

        let handle = tokio::spawn(async move {
            let total = prepared.len();
            for (idx, bytes) in prepared.into_iter().enumerate() {
                if let Err(err) = engine_task
                    .send_bytes(&target_id, bytes, client_id.clone())
                    .await
                {
                    engine_task.emit_event(KernelEvent::Error { message: err });
                    break;
                }
                if idx + 1 < total && !gap.is_zero() {
                    tokio::time::sleep(gap).await;
                }
            }

            {
                let mut map = tasks_map.write().await;
                map.remove(&task_id);
            }
            engine_task.emit_event(KernelEvent::TaskState {
                task_id,
                running: false,
            });
        });

        {
            let mut map = self.tasks.write().await;
            map.insert(
                req.task_id,
                RunningTask {
                    target_id: req.target_id,
                    handle,
                },
            );
        }
        Ok(())
    }

    /// 停止指定任务
    pub async fn stop_task(&self, task_id: &str, engine: &CommEngine) {
        let removed = {
            let mut map = self.tasks.write().await;
            map.remove(task_id)
        };
        if let Some(task) = removed {
            task.handle.abort();
            engine.emit_event(KernelEvent::TaskState {
                task_id: task_id.to_string(),
                running: false,
            });
        }
    }

    /// 连接关闭时自动停止绑定在该连接上的所有定时任务
    pub async fn stop_tasks_for_target(&self, target_id: &str, engine: &CommEngine) {
        let removed_ids: Vec<(String, JoinHandle<()>)> = {
            let mut map = self.tasks.write().await;
            let keys: Vec<String> = map
                .iter()
                .filter(|(_, task)| task.target_id == target_id)
                .map(|(k, _)| k.clone())
                .collect();
            keys.into_iter()
                .filter_map(|k| map.remove(&k).map(|t| (k, t.handle)))
                .collect()
        };
        for (task_id, handle) in removed_ids {
            handle.abort();
            engine.emit_event(KernelEvent::TaskState {
                task_id,
                running: false,
            });
        }
    }

    /// 停止全部任务
    pub async fn stop_all(&self) {
        let mut map = self.tasks.write().await;
        for (_, task) in map.drain() {
            task.handle.abort();
        }
    }
}

fn parse_step_bytes(
    mode: &str,
    content: &str,
    encoding: TextEncoding,
    use_macros: bool,
) -> Result<Vec<u8>, String> {
    if mode == "text" {
        let final_text = if use_macros {
            expand_macros(content)
        } else {
            content.to_string()
        };
        resolve_payload_bytes(None, Some(&final_text), encoding)
    } else {
        resolve_payload_bytes(Some(content), None, encoding)
    }
}
