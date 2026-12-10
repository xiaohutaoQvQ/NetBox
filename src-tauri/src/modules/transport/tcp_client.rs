use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

use crate::models::{resolve_framing, ConnectionState, TcpClientParams, TransportKind};
use crate::modules::transport::{spawn_framer_task, CommEngine, TransportCmd};

/// 运行 TCP 客户端连接
pub async fn run(
    engine: Arc<CommEngine>,
    id: String,
    params: TcpClientParams,
    mut cmd_rx: mpsc::Receiver<TransportCmd>,
) -> Result<(), String> {
    let target = format!("{}:{}", params.host.trim(), params.port);
    engine.emit_status(
        &id,
        TransportKind::TcpClient,
        ConnectionState::Connecting,
        Some(target.clone()),
    );

    let stream = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(&target))
        .await
        .map_err(|_| format!("连接超时：{target}"))?
        .map_err(|e| format!("连接失败：{e}"))?;

    let _ = stream.set_nodelay(true);
    let peer_label = stream
        .peer_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|_| target.clone());

    engine.emit_status(
        &id,
        TransportKind::TcpClient,
        ConnectionState::Open,
        Some(target.clone()),
    );

    let strategy = resolve_framing(params.framing, params.idle_ms);
    let framer_tx = spawn_framer_task(engine.clone(), id.clone(), TransportKind::TcpClient, strategy);
    let (mut reader, mut writer) = stream.into_split();

    let mut read_buf = vec![0u8; 8192];
    loop {
        tokio::select! {
            read_res = reader.read(&mut read_buf) => {
                match read_res {
                    Ok(0) => {
                        // 对端正常关闭连接
                        break;
                    }
                    Ok(n) => {
                        let _ = framer_tx.send((read_buf[..n].to_vec(), Some(peer_label.clone()))).await;
                    }
                    Err(e) => {
                        return Err(format!("读取失败：{e}"));
                    }
                }
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(TransportCmd::Send { bytes, reply, .. }) => {
                        let res = writer
                            .write_all(&bytes)
                            .await
                            .map(|_| Some(peer_label.clone()))
                            .map_err(|e| format!("TCP 发送失败：{e}"));
                        let _ = reply.send(res);
                    }
                    Some(TransportCmd::KickClient { reply, .. }) => {
                        let _ = reply.send(Err("TCP 客户端不支持该操作".to_string()));
                    }
                    Some(TransportCmd::Close) | None => {
                        let _ = writer.shutdown().await;
                        break;
                    }
                }
            }
        }
    }

    Ok(())
}
