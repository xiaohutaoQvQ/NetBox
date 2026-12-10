use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::mpsc;

use netbox_lib::models::{
    ConnectionState, Direction, FrameRecord, FrameStrategy, KernelEvent, LoopTaskRequest,
    OpenConnectionRequest, SendPayloadRequest, SequenceStep, SequenceTaskRequest, TextEncoding,
    TransportKind,
};
use netbox_lib::modules::encoding::parse_hex;
use netbox_lib::modules::scheduler::SendScheduler;
use netbox_lib::modules::storage::Storage;
use netbox_lib::modules::transport::CommEngine;

struct TestHarness {
    _dir: tempfile::TempDir,
    storage: Storage,
    engine: Arc<CommEngine>,
    scheduler: Arc<SendScheduler>,
    events: mpsc::UnboundedReceiver<KernelEvent>,
}

impl TestHarness {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let storage = Storage::open(dir.path().join("netbox-test.db")).unwrap();
        let engine = CommEngine::new(storage.clone(), &tokio::runtime::Handle::current());
        let scheduler = SendScheduler::new();
        let (tx, rx) = mpsc::unbounded_channel();
        engine.set_event_callback(Arc::new(move |ev| {
            let _ = tx.send(ev);
        }));
        Self {
            _dir: dir,
            storage,
            engine,
            scheduler,
            events: rx,
        }
    }

    async fn wait_event<F>(&mut self, mut pred: F) -> KernelEvent
    where
        F: FnMut(&KernelEvent) -> bool,
    {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let mut seen = Vec::new();
        while tokio::time::Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            match tokio::time::timeout(remaining, self.events.recv()).await {
                Ok(Some(ev)) => {
                    if pred(&ev) {
                        return ev;
                    }
                    seen.push(ev);
                }
                _ => break,
            }
        }
        panic!("未在超时内收到预期事件，已收到：{seen:?}");
    }

    async fn wait_status(&mut self, id: &str, expected: ConnectionState) {
        let target_id = id.to_string();
        self.wait_event(move |ev| {
            matches!(
                ev,
                KernelEvent::Status { id, state, .. } if id == &target_id && *state == expected
            )
        })
        .await;
    }

    async fn wait_frame<F>(&mut self, mut pred: F) -> FrameRecord
    where
        F: FnMut(&FrameRecord) -> bool,
    {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let mut seen = Vec::new();
        while tokio::time::Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            match tokio::time::timeout(remaining, self.events.recv()).await {
                Ok(Some(KernelEvent::FrameBatch { frames })) => {
                    for f in frames {
                        if pred(&f) {
                            return f;
                        }
                        seen.push(f);
                    }
                }
                Ok(Some(KernelEvent::Frame {
                    id,
                    kind,
                    dir,
                    hex,
                    ts,
                    peer,
                })) => {
                    let f = FrameRecord {
                        id,
                        kind,
                        dir,
                        hex,
                        ts,
                        peer,
                    };
                    if pred(&f) {
                        return f;
                    }
                    seen.push(f);
                }
                Ok(Some(_)) => {}
                _ => break,
            }
        }
        panic!("未在超时内收到预期帧，已收到：{seen:?}");
    }
}

#[tokio::test]
async fn test_tcp_client_encodings_hex_idle_framing_and_sqlite_recording() {
    let mut h = TestHarness::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();

    h.engine
        .open(OpenConnectionRequest {
            id: "client".into(),
            kind: TransportKind::TcpClient,
            params: json!({ "host": "127.0.0.1", "port": port, "idleMs": 50 }),
        })
        .await
        .unwrap();

    let (mut peer, _) = listener.accept().await.unwrap();
    h.wait_status("client", ConnectionState::Open).await;

    // 校验 UTF-8 / GBK / GB18030 发送
    for (enc, expected_hex) in [
        (TextEncoding::Utf8, "E5 93 81 E5 90 8D"),
        (TextEncoding::Gbk, "C6 B7 C3 FB"),
        (TextEncoding::Gb18030, "C6 B7 C3 FB"),
    ] {
        h.engine
            .send(SendPayloadRequest {
                id: "client".into(),
                hex: None,
                text: Some("品名".into()),
                encoding: Some(enc),
                client_id: None,
                expand_macros: false,
            })
            .await
            .unwrap();
        let expected = parse_hex(expected_hex).unwrap();
        let mut buf = vec![0u8; expected.len()];
        peer.read_exact(&mut buf).await.unwrap();
        assert_eq!(buf, expected);
    }

    // GBK 无法表示 Emoji，应返回明确错误
    let gbk_err = h
        .engine
        .send(SendPayloadRequest {
            id: "client".into(),
            hex: None,
            text: Some("😀".into()),
            encoding: Some(TextEncoding::Gbk),
            client_id: None,
            expand_macros: false,
        })
        .await
        .unwrap_err();
    assert!(gbk_err.contains("无法表示"));

    // HEX 发送
    h.engine
        .send(SendPayloadRequest {
            id: "client".into(),
            hex: Some("00 7F FF".into()),
            text: None,
            encoding: None,
            client_id: None,
            expand_macros: false,
        })
        .await
        .unwrap();
    let mut hex_buf = [0u8; 3];
    peer.read_exact(&mut hex_buf).await.unwrap();
    assert_eq!(hex_buf, [0x00, 0x7f, 0xff]);

    // 空闲切帧：快速连续发送两段，应合并为一帧
    peer.write_all(b"hello").await.unwrap();
    peer.write_all(b" world").await.unwrap();
    let frame = h
        .wait_frame(|f| f.id == "client" && f.dir == Direction::In)
        .await;
    assert_eq!(parse_hex(&frame.hex).unwrap(), b"hello world");

    h.engine.close("client").await;
    h.wait_status("client", ConnectionState::Closed).await;

    // 校验 SQLite 异步落盘与 JSONL 导出
    h.storage.flush_frames();
    let stored = h
        .storage
        .list_session_frames(h.storage.current_session_id(), 100)
        .unwrap();
    assert!(stored.iter().any(|f| f.dir == Direction::In));
    assert!(stored.iter().any(|f| f.dir == Direction::Out));
    let jsonl = h.storage.export_session_jsonl(None).unwrap();
    assert!(!jsonl.is_empty());
}

#[tokio::test]
async fn test_tcp_server_broadcast_unicast_and_kick() {
    let mut h = TestHarness::new();
    let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    h.engine
        .open(OpenConnectionRequest {
            id: "srv".into(),
            kind: TransportKind::TcpServer,
            params: json!({ "port": port, "idleMs": 50 }),
        })
        .await
        .unwrap();
    h.wait_status("srv", ConnectionState::Open).await;

    let mut a = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut b = TcpStream::connect(("127.0.0.1", port)).await.unwrap();

    // 等待收到包含 2 个在线客户端的事件
    let clients = match h
        .wait_event(|ev| matches!(ev, KernelEvent::Clients { id, clients } if id == "srv" && clients.len() == 2))
        .await
    {
        KernelEvent::Clients { clients, .. } => clients,
        _ => unreachable!(),
    };
    let first_cid = clients[0].client_id.clone();

    // 广播发送：两个客户端都应收到
    h.engine
        .send(SendPayloadRequest {
            id: "srv".into(),
            hex: Some("AB CD".into()),
            text: None,
            encoding: None,
            client_id: None,
            expand_macros: false,
        })
        .await
        .unwrap();
    let mut buf_a = [0u8; 2];
    let mut buf_b = [0u8; 2];
    a.read_exact(&mut buf_a).await.unwrap();
    b.read_exact(&mut buf_b).await.unwrap();
    assert_eq!(buf_a, [0xab, 0xcd]);
    assert_eq!(buf_b, [0xab, 0xcd]);

    // 定向发送给第一个客户端
    h.engine
        .send(SendPayloadRequest {
            id: "srv".into(),
            hex: Some("11 22".into()),
            text: None,
            encoding: None,
            client_id: Some(first_cid.clone()),
            expand_macros: false,
        })
        .await
        .unwrap();

    // 任意其中一个客户端会收到定向消息（顺序由 accept 决定）
    let mut got_a = [0u8; 2];
    let mut got_b = [0u8; 2];
    let received_once = tokio::select! {
        r = a.read_exact(&mut got_a) => { r.unwrap(); got_a }
        r = b.read_exact(&mut got_b) => { r.unwrap(); got_b }
    };
    assert_eq!(received_once, [0x11, 0x22]);

    // 踢掉一个客户端，在线数量应降为 1
    h.engine.kick_client("srv", first_cid).await.unwrap();
    h.wait_event(|ev| matches!(ev, KernelEvent::Clients { id, clients } if id == "srv" && clients.len() == 1))
        .await;

    h.engine.close("srv").await;
    h.wait_status("srv", ConnectionState::Closed).await;
}

#[tokio::test]
async fn test_udp_reply_and_delimiter_framing() {
    let mut h = TestHarness::new();
    let peer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let probe = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let local_port = probe.local_addr().unwrap().port();
    drop(probe);

    h.engine
        .open(OpenConnectionRequest {
            id: "udp1".into(),
            kind: TransportKind::Udp,
            params: json!({
                "localPort": local_port,
                "framing": FrameStrategy::Delimiter { delimiter_hex: "0D 0A".into() }
            }),
        })
        .await
        .unwrap();
    h.wait_status("udp1", ConnectionState::Open).await;

    peer.send_to(b"PING1\r\nPING2\r\n", ("127.0.0.1", local_port))
        .await
        .unwrap();

    let f1 = h
        .wait_frame(|f| f.id == "udp1" && f.dir == Direction::In)
        .await;
    assert_eq!(parse_hex(&f1.hex).unwrap(), b"PING1\r\n");

    // 自动回复最近对端
    h.engine
        .send(SendPayloadRequest {
            id: "udp1".into(),
            hex: None,
            text: Some("PONG".into()),
            encoding: Some(TextEncoding::Utf8),
            client_id: None,
            expand_macros: false,
        })
        .await
        .unwrap();
    let mut recv = [0u8; 16];
    let (n, _) = tokio::time::timeout(Duration::from_secs(3), peer.recv_from(&mut recv))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&recv[..n], b"PONG");

    h.engine.close("udp1").await;
    h.wait_status("udp1", ConnectionState::Closed).await;
}

#[tokio::test]
async fn test_scheduler_loop_and_sequence() {
    let mut h = TestHarness::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();

    h.engine
        .open(OpenConnectionRequest {
            id: "sched-c".into(),
            kind: TransportKind::TcpClient,
            params: json!({ "host": "127.0.0.1", "port": port, "idleMs": 50 }),
        })
        .await
        .unwrap();
    let (mut peer, _) = listener.accept().await.unwrap();
    h.wait_status("sched-c", ConnectionState::Open).await;

    // 测试循环发送：每 30ms 发 2 字节，至少收到 3 次后停止
    h.scheduler
        .start_loop(
            h.engine.clone(),
            LoopTaskRequest {
                task_id: "quick".into(),
                target_id: "sched-c".into(),
                client_id: None,
                mode: "hex".into(),
                content: "AA 55".into(),
                encoding: TextEncoding::Utf8,
                interval_ms: 30,
                expand_macros: false,
            },
        )
        .await
        .unwrap();

    let mut received = vec![0u8; 6];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut received))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(received, vec![0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55]);

    h.scheduler.stop_task("quick", &h.engine).await;

    // 测试顺序发送
    h.scheduler
        .start_sequence(
            h.engine.clone(),
            SequenceTaskRequest {
                task_id: "seq".into(),
                target_id: "sched-c".into(),
                client_id: None,
                gap_ms: 20,
                items: vec![
                    SequenceStep {
                        mode: "hex".into(),
                        content: "01".into(),
                        encoding: TextEncoding::Utf8,
                        expand_macros: false,
                    },
                    SequenceStep {
                        mode: "hex".into(),
                        content: "02".into(),
                        encoding: TextEncoding::Utf8,
                        expand_macros: false,
                    },
                ],
            },
        )
        .await
        .unwrap();

    h.wait_event(|ev| matches!(ev, KernelEvent::TaskState { task_id, running } if task_id == "seq" && !running))
        .await;

    h.engine.close("sched-c").await;
}

#[tokio::test]
async fn test_connection_failure_and_reopen() {
    let mut h = TestHarness::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    h.engine
        .open(OpenConnectionRequest {
            id: "retry".into(),
            kind: TransportKind::TcpClient,
            params: json!({ "host": "127.0.0.1", "port": port }),
        })
        .await
        .unwrap();
    h.wait_status("retry", ConnectionState::Error).await;

    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    h.engine
        .open(OpenConnectionRequest {
            id: "retry".into(),
            kind: TransportKind::TcpClient,
            params: json!({ "host": "127.0.0.1", "port": port }),
        })
        .await
        .unwrap();
    let (_peer, _) = listener.accept().await.unwrap();
    h.wait_status("retry", ConnectionState::Open).await;
    h.engine.close("retry").await;
}

#[cfg(unix)]
#[tokio::test]
async fn test_serial_pty_and_port_enumeration() {
    use std::ffi::CStr;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::FromRawFd;

    let mut h = TestHarness::new();
    let ports = h.engine.list_serial_ports().unwrap();
    // 串口列表枚举应正常返回 Vec（不报错）
    let _ = ports.len();

    // 创建 Unix PTY 伪终端验证串口收发链路
    let mut master_fd: libc::c_int = -1;
    let mut slave_fd: libc::c_int = -1;
    let mut name_buf = [0 as libc::c_char; 256];
    let rc = unsafe {
        libc::openpty(
            &mut master_fd,
            &mut slave_fd,
            name_buf.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(rc, 0, "创建 PTY 伪终端失败");

    let slave_path = unsafe { CStr::from_ptr(name_buf.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    let mut master_file = unsafe { File::from_raw_fd(master_fd) };
    let _slave_keepalive = unsafe { File::from_raw_fd(slave_fd) };

    h.engine
        .open(OpenConnectionRequest {
            id: "pty1".into(),
            kind: TransportKind::Serial,
            params: json!({
                "path": slave_path,
                "baudRate": 9600,
                "dataBits": 8,
                "stopBits": 1,
                "parity": "none",
                "idleMs": 50
            }),
        })
        .await
        .unwrap();
    h.wait_status("pty1", ConnectionState::Open).await;

    // 写入串口 -> 从 PTY master 端读出
    h.engine
        .send(SendPayloadRequest {
            id: "pty1".into(),
            hex: Some("01 02 03".into()),
            text: None,
            encoding: None,
            client_id: None,
            expand_macros: false,
        })
        .await
        .unwrap();

    let read_res = tokio::task::spawn_blocking(move || {
        let mut buf = [0u8; 3];
        master_file.read_exact(&mut buf).unwrap();
        master_file.write_all(b"serial reply").unwrap();
        master_file.flush().unwrap();
        (buf, master_file)
    })
    .await
    .unwrap();
    assert_eq!(read_res.0, [0x01, 0x02, 0x03]);
    let _keep = read_res.1;

    let frame = h
        .wait_frame(|f| f.id == "pty1" && f.dir == Direction::In)
        .await;
    assert_eq!(parse_hex(&frame.hex).unwrap(), b"serial reply");

    h.engine.close("pty1").await;
    h.wait_status("pty1", ConnectionState::Closed).await;
}

#[tokio::test]
async fn test_tcp_server_smart_auto_reply_and_macros() {
    use netbox_lib::models::{AutoReplyRule, MatchMode, ReplyScope};
    use netbox_lib::modules::macros::reset_macro_counter;

    reset_macro_counter();
    let mut h = TestHarness::new();
    h.engine.auto_reply().set_rules(vec![AutoReplyRule {
        id: "auto-1".into(),
        name: "心跳自动应答".into(),
        enabled: true,
        scope: ReplyScope::Server,
        match_mode: MatchMode::Contains,
        match_format: "text".into(),
        match_pattern: "PING".into(),
        reply_format: "text".into(),
        reply_content: "PONG-{{COUNTER}}".into(),
        reply_encoding: TextEncoding::Utf8,
        delay_ms: 0,
    }]);

    let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    h.engine
        .open(OpenConnectionRequest {
            id: "auto-srv".into(),
            kind: TransportKind::TcpServer,
            params: json!({ "port": port, "idleMs": 40 }),
        })
        .await
        .unwrap();
    h.wait_status("auto-srv", ConnectionState::Open).await;

    let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    client.write_all(b"PING").await.unwrap();

    let mut reply = [0u8; 6];
    tokio::time::timeout(Duration::from_secs(3), client.read_exact(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&reply, b"PONG-1");

    h.engine.close("auto-srv").await;
    h.wait_status("auto-srv", ConnectionState::Closed).await;
}
