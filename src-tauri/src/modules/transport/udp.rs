use std::net::SocketAddr;
use std::sync::Arc;

use tokio::net::UdpSocket;
use tokio::sync::mpsc;

use crate::models::{resolve_framing, ConnectionState, TransportKind, UdpParams};
use crate::modules::transport::{spawn_framer_task, CommEngine, TransportCmd};

/// 运行 UDP 通道（支持指定默认远端目标，或自动回复最近收包的对端）
pub async fn run(
    engine: Arc<CommEngine>,
    id: String,
    params: UdpParams,
    mut cmd_rx: mpsc::Receiver<TransportCmd>,
) -> Result<(), String> {
    let bind_addr = format!("0.0.0.0:{}", params.local_port);
    let socket = UdpSocket::bind(&bind_addr).await.map_err(|e| {
        match e.kind() {
            std::io::ErrorKind::AddrInUse => {
                format!("绑定 UDP 端口 {} 失败：端口已被其他程序占用，请更换端口", params.local_port)
            }
            std::io::ErrorKind::PermissionDenied => {
                format!("绑定 UDP 端口 {} 失败：权限不足，请使用 1024 以上端口", params.local_port)
            }
            _ => format!("绑定 UDP 端口 {} 失败：{e}", params.local_port),
        }
    })?;
    // 允许 UDP 向 255.255.255.255 或局域网子网广播地址发包
    let _ = socket.set_broadcast(true);

    let actual_port = socket
        .local_addr()
        .map(|a| a.port())
        .unwrap_or(params.local_port);

    engine.emit_status(
        &id,
        TransportKind::Udp,
        ConnectionState::Open,
        Some(format!("udp :{actual_port}")),
    );

    let configured_remote: Option<String> = match (&params.remote_host, params.remote_port) {
        (Some(host), Some(port)) if !host.trim().is_empty() && port > 0 => {
            Some(format!("{}:{}", host.trim(), port))
        }
        _ => None,
    };

    let strategy = resolve_framing(params.framing, params.idle_ms);
    let framer_tx = spawn_framer_task(engine.clone(), id.clone(), TransportKind::Udp, strategy);

    let mut last_peer: Option<SocketAddr> = None;
    let mut recv_buf = vec![0u8; 65_535];

    loop {
        tokio::select! {
            recv_res = socket.recv_from(&mut recv_buf) => {
                match recv_res {
                    Ok((n, addr)) => {
                        last_peer = Some(addr);
                        let _ = framer_tx.send((recv_buf[..n].to_vec(), Some(addr.to_string()))).await;
                    }
                    Err(e) => {
                        return Err(format!("UDP 接收失败：{e}"));
                    }
                }
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(TransportCmd::Send { bytes, reply, .. }) => {
                        let res = if let Some(ref dest) = configured_remote {
                            socket
                                .send_to(&bytes, dest)
                                .await
                                .map(|_| Some(dest.clone()))
                                .map_err(|e| format!("UDP 发送失败：{e}"))
                        } else if let Some(peer) = last_peer {
                            socket
                                .send_to(&bytes, peer)
                                .await
                                .map(|_| Some(peer.to_string()))
                                .map_err(|e| format!("UDP 回复失败：{e}"))
                        } else {
                            Err("UDP 发送需要配置目标地址或先收到数据".to_string())
                        };
                        let _ = reply.send(res);
                    }
                    Some(TransportCmd::KickClient { reply, .. }) => {
                        let _ = reply.send(Err("UDP 不支持该操作".to_string()));
                    }
                    Some(TransportCmd::Close) | None => {
                        break;
                    }
                }
            }
        }
    }

    Ok(())
}
