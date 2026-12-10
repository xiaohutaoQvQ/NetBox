use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use crate::models::{
    resolve_framing, ConnectionState, PeerClientInfo, TcpServerParams, TransportKind,
};
use crate::modules::transport::{spawn_framer_task, CommEngine, TransportCmd};

enum ClientWriteCmd {
    Write {
        bytes: Vec<u8>,
        reply: oneshot::Sender<Result<(), String>>,
    },
    Close,
}

struct ClientHandle {
    info: PeerClientInfo,
    write_tx: mpsc::Sender<ClientWriteCmd>,
}

/// 运行 TCP 服务端（支持在线客户端管理、定向发送、广播发送与单客户端断开）
pub async fn run(
    engine: Arc<CommEngine>,
    id: String,
    params: TcpServerParams,
    mut cmd_rx: mpsc::Receiver<TransportCmd>,
) -> Result<(), String> {
    let bind_addr = format!("0.0.0.0:{}", params.port);
    let listener = TcpListener::bind(&bind_addr).await.map_err(|e| {
        match e.kind() {
            std::io::ErrorKind::AddrInUse => {
                format!("监听端口 {} 失败：端口已被其他程序占用，请更换端口", params.port)
            }
            std::io::ErrorKind::PermissionDenied => {
                format!("监听端口 {} 失败：权限不足，请使用 1024 以上端口", params.port)
            }
            _ => format!("监听端口 {} 失败：{e}", params.port),
        }
    })?;

    let local_port = listener
        .local_addr()
        .map(|a| a.port())
        .unwrap_or(params.port);

    engine.emit_status(
        &id,
        TransportKind::TcpServer,
        ConnectionState::Open,
        Some(format!(":{local_port} 等待客户端连入")),
    );
    engine.emit_clients(&id, Vec::new());

    let strategy = resolve_framing(params.framing, params.idle_ms);
    let framer_tx =
        spawn_framer_task(engine.clone(), id.clone(), TransportKind::TcpServer, strategy);

    let mut clients: HashMap<String, ClientHandle> = HashMap::new();
    let (disconnect_tx, mut disconnect_rx) = mpsc::channel::<String>(64);

    loop {
        tokio::select! {
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((stream, addr)) => {
                        let _ = stream.set_nodelay(true);
                        let client_id = format!("c-{}", &Uuid::new_v4().simple().to_string()[..8]);
                        let addr_str = addr.to_string();
                        let info = PeerClientInfo {
                            client_id: client_id.clone(),
                            addr: addr_str.clone(),
                            connected_at: Utc::now().timestamp_millis(),
                        };

                        let (write_tx, mut write_rx) = mpsc::channel::<ClientWriteCmd>(128);
                        clients.insert(client_id.clone(), ClientHandle { info, write_tx });
                        notify_clients(&engine, &id, local_port, &clients);

                        let (mut reader, mut writer) = stream.into_split();
                        let framer_clone = framer_tx.clone();
                        let disc_tx = disconnect_tx.clone();
                        let cid = client_id.clone();

                        tokio::spawn(async move {
                            let mut buf = vec![0u8; 8192];
                            loop {
                                tokio::select! {
                                    read_res = reader.read(&mut buf) => {
                                        match read_res {
                                            Ok(0) | Err(_) => break,
                                            Ok(n) => {
                                                let _ = framer_clone.send((buf[..n].to_vec(), Some(addr_str.clone()))).await;
                                            }
                                        }
                                    }
                                    wcmd = write_rx.recv() => {
                                        match wcmd {
                                            Some(ClientWriteCmd::Write { bytes, reply }) => {
                                                let res = writer
                                                    .write_all(&bytes)
                                                    .await
                                                    .map_err(|e| format!("写入客户端 {addr_str} 失败：{e}"));
                                                let failed = res.is_err();
                                                let _ = reply.send(res);
                                                if failed {
                                                    break;
                                                }
                                            }
                                            Some(ClientWriteCmd::Close) | None => {
                                                let _ = writer.shutdown().await;
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            let _ = disc_tx.send(cid).await;
                        });
                    }
                    Err(e) => {
                        return Err(format!("接收 TCP 客户端失败：{e}"));
                    }
                }
            }
            Some(gone_id) = disconnect_rx.recv() => {
                if clients.remove(&gone_id).is_some() {
                    notify_clients(&engine, &id, local_port, &clients);
                }
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(TransportCmd::Send { bytes, client_id, reply }) => {
                        if clients.is_empty() {
                            let _ = reply.send(Err("尚无客户端连入，无法发送".to_string()));
                            continue;
                        }
                        if let Some(target_cid) = client_id {
                            // 同时支持按 client_id 或远端地址（供自动回复精准定向应答）查找客户端
                            let matched_key = if clients.contains_key(&target_cid) {
                                Some(target_cid.clone())
                            } else {
                                clients
                                    .iter()
                                    .find(|(_, h)| h.info.addr == target_cid)
                                    .map(|(k, _)| k.clone())
                            };
                            if let Some(key) = matched_key {
                                let client = &clients[&key];
                                let addr = client.info.addr.clone();
                                let (tx, rx) = oneshot::channel();
                                if client.write_tx.send(ClientWriteCmd::Write { bytes, reply: tx }).await.is_err() {
                                    clients.remove(&key);
                                    notify_clients(&engine, &id, local_port, &clients);
                                    let _ = reply.send(Err("目标客户端已断开".to_string()));
                                } else {
                                    let res = rx.await.unwrap_or(Err("客户端写入中断".to_string())).map(|_| Some(addr));
                                    let _ = reply.send(res);
                                }
                            } else {
                                let _ = reply.send(Err("指定的客户端不存在或已断开".to_string()));
                            }
                        } else {
                            // 广播发送：单个客户端失败不影响其他客户端
                            let targets: Vec<(String, String, mpsc::Sender<ClientWriteCmd>)> = clients
                                .iter()
                                .map(|(cid, h)| (cid.clone(), h.info.addr.clone(), h.write_tx.clone()))
                                .collect();
                            let mut ok_count = 0usize;
                            let mut dead = Vec::new();
                            let mut last_err = None;
                            for (cid, _addr, tx) in targets {
                                let (rtx, rrx) = oneshot::channel();
                                if tx.send(ClientWriteCmd::Write { bytes: bytes.clone(), reply: rtx }).await.is_err() {
                                    dead.push(cid);
                                    continue;
                                }
                                match rrx.await {
                                    Ok(Ok(())) => ok_count += 1,
                                    Ok(Err(e)) => {
                                        last_err = Some(e);
                                        dead.push(cid);
                                    }
                                    Err(_) => dead.push(cid),
                                }
                            }
                            if !dead.is_empty() {
                                for cid in dead {
                                    clients.remove(&cid);
                                }
                                notify_clients(&engine, &id, local_port, &clients);
                            }
                            if ok_count > 0 {
                                let _ = reply.send(Ok(Some(format!("广播 ({ok_count} 个客户端)"))));
                            } else {
                                let _ = reply.send(Err(last_err.unwrap_or_else(|| "所有客户端写入失败".to_string())));
                            }
                        }
                    }
                    Some(TransportCmd::KickClient { client_id, reply }) => {
                        if let Some(client) = clients.remove(&client_id) {
                            let _ = client.write_tx.send(ClientWriteCmd::Close).await;
                            notify_clients(&engine, &id, local_port, &clients);
                            let _ = reply.send(Ok(()));
                        } else {
                            let _ = reply.send(Err("客户端不存在或已断开".to_string()));
                        }
                    }
                    Some(TransportCmd::Close) | None => {
                        for (_, client) in clients.drain() {
                            let _ = client.write_tx.send(ClientWriteCmd::Close).await;
                        }
                        break;
                    }
                }
            }
        }
    }

    Ok(())
}

fn notify_clients(
    engine: &CommEngine,
    id: &str,
    port: u16,
    clients: &HashMap<String, ClientHandle>,
) {
    let mut list: Vec<PeerClientInfo> = clients.values().map(|c| c.info.clone()).collect();
    list.sort_by_key(|c| c.connected_at);
    let count = list.len();
    engine.emit_clients(id, list);
    let detail = if count == 0 {
        format!(":{port} 等待客户端连入")
    } else {
        format!(":{port} 客户端 {count} 个")
    };
    engine.emit_status(id, TransportKind::TcpServer, ConnectionState::Open, Some(detail));
}
