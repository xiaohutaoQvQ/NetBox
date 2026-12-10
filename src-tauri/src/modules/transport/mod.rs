pub mod serial;
pub mod tcp_client;
pub mod tcp_server;
pub mod udp;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use tokio::sync::{mpsc, oneshot, RwLock};
use tokio::time::{Instant, Sleep};

use crate::models::{
    ConnectionState, Direction, FrameRecord, FrameStrategy, KernelEvent, OpenConnectionRequest,
    PeerClientInfo, PortInfo, SendPayloadRequest, SerialParams, TcpClientParams, TcpServerParams,
    TransportKind, UdpParams,
};
use crate::modules::auto_reply::{AutoReplyDecision, AutoReplyEngine};
use crate::modules::encoding::{format_hex, resolve_payload_bytes};
use crate::modules::framer::Framer;
use crate::modules::macros::expand_macros;
use crate::modules::storage::Storage;

/// 事件回调类型
pub type EventCallback = Arc<dyn Fn(KernelEvent) + Send + Sync>;

/// 内部发送命令
pub enum TransportCmd {
    Send {
        bytes: Vec<u8>,
        client_id: Option<String>,
        reply: oneshot::Sender<Result<Option<String>, String>>,
    },
    KickClient {
        client_id: String,
        reply: oneshot::Sender<Result<(), String>>,
    },
    Close,
}

/// 活动连接句柄
struct ActiveConnection {
    kind: TransportKind,
    cmd_tx: mpsc::Sender<TransportCmd>,
}

/// 通信引擎：管理所有活动的 TCP/UDP/串口连接、分帧、自动回复、批量推送与落盘
pub struct CommEngine {
    connections: Arc<RwLock<HashMap<String, ActiveConnection>>>,
    storage: Storage,
    sink: Arc<Mutex<Option<EventCallback>>>,
    frame_tx: mpsc::Sender<FrameRecord>,
    auto_reply: Arc<AutoReplyEngine>,
}

impl CommEngine {
    pub fn new(storage: Storage, runtime_handle: &tokio::runtime::Handle) -> Arc<Self> {
        let sink: Arc<Mutex<Option<EventCallback>>> = Arc::new(Mutex::new(None));
        let (frame_tx, frame_rx) = mpsc::channel::<FrameRecord>(4096);

        let engine = Arc::new(Self {
            connections: Arc::new(RwLock::new(HashMap::new())),
            storage,
            sink: sink.clone(),
            frame_tx,
            auto_reply: AutoReplyEngine::new(),
        });

        spawn_frame_batcher(runtime_handle, frame_rx, sink);
        engine
    }

    pub fn auto_reply(&self) -> &Arc<AutoReplyEngine> {
        &self.auto_reply
    }

    /// 绑定或替换事件接收回调（例如 Tauri Channel）
    pub fn set_event_callback(&self, cb: EventCallback) {
        if let Ok(mut guard) = self.sink.lock() {
            *guard = Some(cb);
        }
    }

    pub fn emit_event(&self, event: KernelEvent) {
        if let Ok(guard) = self.sink.lock() {
            if let Some(cb) = guard.as_ref() {
                cb(event);
            }
        }
    }

    pub fn emit_status(
        &self,
        id: &str,
        kind: TransportKind,
        state: ConnectionState,
        detail: Option<String>,
    ) {
        self.emit_event(KernelEvent::Status {
            id: id.to_string(),
            kind,
            state,
            detail,
        });
    }

    pub fn emit_clients(&self, id: &str, clients: Vec<PeerClientInfo>) {
        self.emit_event(KernelEvent::Clients {
            id: id.to_string(),
            clients,
        });
    }

    /// 记录并推送单帧数据（异步进入 SQLite 队列 + 批量 UI 推送队列）
    pub fn record_and_emit_frame(
        &self,
        id: &str,
        kind: TransportKind,
        dir: Direction,
        bytes: &[u8],
        peer: Option<String>,
    ) {
        let record = FrameRecord {
            id: id.to_string(),
            kind,
            dir,
            hex: format_hex(bytes),
            ts: Utc::now().timestamp_millis(),
            peer,
        };
        self.storage.record_frame(record.clone());
        let _ = self.frame_tx.try_send(record);
    }

    /// 枚举可用串口设备
    pub fn list_serial_ports(&self) -> Result<Vec<PortInfo>, String> {
        serial::list_ports()
    }

    /// 打开新连接（若同 ID 已存在则先关闭旧连接）
    pub async fn open(self: &Arc<Self>, req: OpenConnectionRequest) -> Result<(), String> {
        if req.id.trim().is_empty() {
            return Err("缺少连接标识".to_string());
        }
        // 若已有同 ID 连接，先关闭
        self.close(&req.id).await;

        let (cmd_tx, cmd_rx) = mpsc::channel::<TransportCmd>(256);
        {
            let mut map = self.connections.write().await;
            map.insert(
                req.id.clone(),
                ActiveConnection {
                    kind: req.kind,
                    cmd_tx,
                },
            );
        }

        let engine = Arc::clone(self);
        let id = req.id.clone();
        let kind = req.kind;
        let params = req.params;

        tokio::spawn(async move {
            let result = match kind {
                TransportKind::TcpClient => {
                    match serde_json::from_value::<TcpClientParams>(params) {
                        Ok(p) => tcp_client::run(engine.clone(), id.clone(), p, cmd_rx).await,
                        Err(e) => Err(format!("TCP 客户端参数错误：{e}")),
                    }
                }
                TransportKind::TcpServer => {
                    match serde_json::from_value::<TcpServerParams>(params) {
                        Ok(p) => tcp_server::run(engine.clone(), id.clone(), p, cmd_rx).await,
                        Err(e) => Err(format!("TCP 服务端参数错误：{e}")),
                    }
                }
                TransportKind::Udp => match serde_json::from_value::<UdpParams>(params) {
                    Ok(p) => udp::run(engine.clone(), id.clone(), p, cmd_rx).await,
                    Err(e) => Err(format!("UDP 参数错误：{e}")),
                },
                TransportKind::Serial => match serde_json::from_value::<SerialParams>(params) {
                    Ok(p) => serial::run(engine.clone(), id.clone(), p, cmd_rx).await,
                    Err(e) => Err(format!("串口参数错误：{e}")),
                },
            };

            if let Err(err) = result {
                engine.emit_status(&id, kind, ConnectionState::Error, Some(err.clone()));
                engine.emit_event(KernelEvent::Error { message: err });
            }
            engine.remove_if_closed(&id, kind).await;
        });

        Ok(())
    }

    /// 内部清理已结束的连接（若尚在表中则移除并发出 closed 状态）
    async fn remove_if_closed(&self, id: &str, kind: TransportKind) {
        let removed = {
            let mut map = self.connections.write().await;
            map.remove(id).is_some()
        };
        if removed {
            if kind == TransportKind::TcpServer {
                self.emit_clients(id, Vec::new());
            }
            self.emit_status(id, kind, ConnectionState::Closed, None);
        }
    }

    /// 主动关闭连接
    pub async fn close(&self, id: &str) {
        let entry = {
            let mut map = self.connections.write().await;
            map.remove(id)
        };
        if let Some(conn) = entry {
            let _ = conn.cmd_tx.send(TransportCmd::Close).await;
            if conn.kind == TransportKind::TcpServer {
                self.emit_clients(id, Vec::new());
            }
            self.emit_status(id, conn.kind, ConnectionState::Closed, None);
        }
    }

    /// 关闭所有活动连接（应用退出时调用）
    pub async fn close_all(&self) {
        let entries: Vec<(String, ActiveConnection)> = {
            let mut map = self.connections.write().await;
            map.drain().collect()
        };
        for (_, conn) in entries {
            let _ = conn.cmd_tx.send(TransportCmd::Close).await;
        }
    }

    /// 向指定连接发送数据
    pub async fn send(&self, req: SendPayloadRequest) -> Result<(), String> {
        let expanded_text = req.text.as_deref().map(|t| {
            if req.expand_macros {
                expand_macros(t)
            } else {
                t.to_string()
            }
        });
        let bytes = resolve_payload_bytes(
            req.hex.as_deref(),
            expanded_text.as_deref(),
            req.encoding.unwrap_or_default(),
        )?;
        self.send_bytes(&req.id, bytes, req.client_id).await
    }

    /// 检查接收帧是否命中自动回复规则，命中则异步按延迟自动应答（含防死循环熔断）
    pub fn trigger_auto_reply(
        self: &Arc<Self>,
        conn_id: &str,
        kind: TransportKind,
        incoming_bytes: &[u8],
        peer: Option<String>,
    ) {
        let (reply_bytes, delay_ms) = match self.auto_reply.match_incoming(conn_id, kind, incoming_bytes) {
            AutoReplyDecision::Reply { bytes, delay_ms } => (bytes, delay_ms),
            AutoReplyDecision::CircuitBroken(msg) => {
                // 同步将熔断后的停用状态写入存储并通知前端
                let disabled_rules = self.auto_reply.get_rules();
                if let Ok(val) = serde_json::to_value(&disabled_rules) {
                    let _ = self.storage.set_preference("autoReplyRules", &val);
                }
                self.emit_event(KernelEvent::AutoReplyRules {
                    rules: disabled_rules,
                });
                self.emit_event(KernelEvent::Error { message: msg });
                return;
            }
            AutoReplyDecision::None => return,
        };
        let engine = Arc::clone(self);
        let id = conn_id.to_string();
        let target_client = if kind == TransportKind::TcpServer {
            peer
        } else {
            None
        };
        tokio::spawn(async move {
            if delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            let _ = engine.send_bytes(&id, reply_bytes, target_client).await;
        });
    }

    /// 直接发送原始字节（供前端发送和后台定时调度器共用）
    pub async fn send_bytes(
        &self,
        id: &str,
        bytes: Vec<u8>,
        client_id: Option<String>,
    ) -> Result<(), String> {
        let (kind, cmd_tx) = {
            let map = self.connections.read().await;
            let conn = map
                .get(id)
                .ok_or_else(|| format!("连接不存在或已关闭：{id}"))?;
            (conn.kind, conn.cmd_tx.clone())
        };

        let (reply_tx, reply_rx) = oneshot::channel();
        cmd_tx
            .send(TransportCmd::Send {
                bytes: bytes.clone(),
                client_id,
                reply: reply_tx,
            })
            .await
            .map_err(|_| "连接已关闭".to_string())?;

        let peer = reply_rx
            .await
            .map_err(|_| "连接发送中断".to_string())??;

        self.record_and_emit_frame(id, kind, Direction::Out, &bytes, peer);
        Ok(())
    }

    /// 断开 TCP 服务端的某个指定客户端
    pub async fn kick_client(&self, id: &str, client_id: String) -> Result<(), String> {
        let cmd_tx = {
            let map = self.connections.read().await;
            let conn = map
                .get(id)
                .ok_or_else(|| format!("连接不存在：{id}"))?;
            if conn.kind != TransportKind::TcpServer {
                return Err("仅 TCP 服务端支持断开指定客户端".to_string());
            }
            conn.cmd_tx.clone()
        };
        let (reply_tx, reply_rx) = oneshot::channel();
        cmd_tx
            .send(TransportCmd::KickClient {
                client_id,
                reply: reply_tx,
            })
            .await
            .map_err(|_| "连接已关闭".to_string())?;
        reply_rx.await.map_err(|_| "操作中断".to_string())?
    }
}

/// 批量合帧推送协程：每满 64 帧或间隔 16ms 批量发一次 FrameBatch，高频压测下界面依然丝滑
fn spawn_frame_batcher(
    handle: &tokio::runtime::Handle,
    mut rx: mpsc::Receiver<FrameRecord>,
    sink: Arc<Mutex<Option<EventCallback>>>,
) {
    handle.spawn(async move {
        let mut batch: Vec<FrameRecord> = Vec::with_capacity(64);
        loop {
            let first = match rx.recv().await {
                Some(f) => f,
                None => break,
            };
            batch.push(first);
            let deadline = Instant::now() + Duration::from_millis(16);

            while batch.len() < 64 {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                match tokio::time::timeout(remaining, rx.recv()).await {
                    Ok(Some(f)) => batch.push(f),
                    Ok(None) => {
                        flush_batch(&sink, &mut batch);
                        return;
                    }
                    Err(_) => break,
                }
            }
            flush_batch(&sink, &mut batch);
        }
    });
}

fn flush_batch(sink: &Arc<Mutex<Option<EventCallback>>>, batch: &mut Vec<FrameRecord>) {
    if batch.is_empty() {
        return;
    }
    let frames = std::mem::take(batch);
    if let Ok(guard) = sink.lock() {
        if let Some(cb) = guard.as_ref() {
            cb(KernelEvent::FrameBatch { frames });
        }
    }
}

/// 通用异步分帧协程：接收底层原始字节块，按策略切帧并提交给 CommEngine
pub fn spawn_framer_task(
    engine: Arc<CommEngine>,
    conn_id: String,
    kind: TransportKind,
    strategy: FrameStrategy,
) -> mpsc::Sender<(Vec<u8>, Option<String>)> {
    let (tx, mut rx) = mpsc::channel::<(Vec<u8>, Option<String>)>(512);
    tokio::spawn(async move {
        let mut framer = Framer::new(&strategy);
        let idle_dur = framer.idle_duration();
        let sleep: std::pin::Pin<Box<Sleep>> = Box::pin(tokio::time::sleep(Duration::from_secs(3600)));
        let mut sleep = sleep;
        let mut timer_active = false;

        loop {
            tokio::select! {
                maybe = rx.recv() => {
                    match maybe {
                        Some((data, peer)) => {
                            let chunks = framer.push(&data, peer);
                            for chunk in chunks {
                                engine.record_and_emit_frame(
                                    &conn_id,
                                    kind,
                                    Direction::In,
                                    &chunk.data,
                                    chunk.peer.clone(),
                                );
                                engine.trigger_auto_reply(&conn_id, kind, &chunk.data, chunk.peer);
                            }
                            if let Some(dur) = idle_dur {
                                if framer.has_pending() {
                                    sleep.as_mut().reset(Instant::now() + dur);
                                    timer_active = true;
                                } else {
                                    timer_active = false;
                                }
                            }
                        }
                        None => {
                            if let Some(chunk) = framer.flush() {
                                engine.record_and_emit_frame(
                                    &conn_id,
                                    kind,
                                    Direction::In,
                                    &chunk.data,
                                    chunk.peer,
                                );
                            }
                            break;
                        }
                    }
                }
                _ = &mut sleep, if timer_active => {
                    timer_active = false;
                    if let Some(chunk) = framer.flush() {
                        engine.record_and_emit_frame(
                            &conn_id,
                            kind,
                            Direction::In,
                            &chunk.data,
                            chunk.peer.clone(),
                        );
                        engine.trigger_auto_reply(&conn_id, kind, &chunk.data, chunk.peer);
                    }
                }
            }
        }
    });
    tx
}
