use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serialport::{DataBits, FlowControl, Parity, SerialPortType, StopBits};
use tokio::sync::mpsc;

use crate::models::{
    resolve_framing, ConnectionState, PortInfo, SerialParams, SerialParity, TransportKind,
};
use crate::modules::transport::{spawn_framer_task, CommEngine, TransportCmd};

/// 枚举当前系统可用串口，自动过滤 macOS 无效蓝牙/调试虚拟端口
pub fn list_ports() -> Result<Vec<PortInfo>, String> {
    let ports = serialport::available_ports().map_err(|e| format!("枚举串口失败：{e}"))?;
    let mut out = Vec::new();
    for port in ports {
        if port.port_name.contains("Bluetooth-Incoming-Port")
            || port.port_name.contains("debug-console")
        {
            continue;
        }
        let manufacturer = match port.port_type {
            SerialPortType::UsbPort(info) => info
                .product
                .or(info.manufacturer)
                .filter(|s| !s.trim().is_empty()),
            SerialPortType::BluetoothPort => Some("Bluetooth".to_string()),
            SerialPortType::PciPort => Some("PCI".to_string()),
            SerialPortType::Unknown => None,
        };
        out.push(PortInfo {
            path: port.port_name,
            manufacturer,
        });
    }
    Ok(out)
}

/// 打开的串口读写对（兼容真实硬件串口与 Unix 虚拟 PTY/socat 串口）
struct SerialPair {
    reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
}

fn open_serial_pair(
    path: &str,
    baud_rate: u32,
    data_bits: DataBits,
    stop_bits: StopBits,
    parity: Parity,
    flow_control: FlowControl,
) -> Result<SerialPair, String> {
    match serialport::new(path, baud_rate)
        .data_bits(data_bits)
        .stop_bits(stop_bits)
        .parity(parity)
        .flow_control(flow_control)
        .timeout(Duration::from_millis(50))
        .open()
    {
        Ok(port) => {
            let reader = port
                .try_clone()
                .map_err(|e| format!("克隆串口读取句柄失败：{e}"))?;
            Ok(SerialPair {
                reader: Box::new(reader),
                writer: Box::new(port),
            })
        }
        Err(err) => {
            #[cfg(unix)]
            {
                // macOS/Linux 上 socat 或 openpty 创建的虚拟串口不支持硬件 ioctl（返回 ENOTTY），
                // 此时优雅回退为非阻塞原始模式文件描述符读写，确保虚拟串口联调畅通。
                if err.description.contains("Not a typewriter")
                    || err.description.contains("Inappropriate ioctl")
                    || err.kind() == serialport::ErrorKind::Io(ErrorKind::Unsupported)
                {
                    if let Ok(pair) = open_unix_pty_fallback(path) {
                        return Ok(pair);
                    }
                }
            }
            Err(format!("打开串口失败（{path}）：{err}"))
        }
    }
}

#[cfg(unix)]
fn open_unix_pty_fallback(path: &str) -> Result<SerialPair, String> {
    use std::fs::OpenOptions;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    // 仅允许对真实终端设备（/dev/tty* 或 /dev/pts/*）启用回退
    if !path.starts_with("/dev/tty") && !path.starts_with("/dev/pts/") {
        return Err("非终端设备".to_string());
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY)
        .open(path)
        .map_err(|e| format!("打开虚拟串口失败：{e}"))?;

    // 将伪终端配置为原始模式（关闭回显与换行转换，确保二进制字节原样透传）
    unsafe {
        let mut tio: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(file.as_raw_fd(), &mut tio) == 0 {
            libc::cfmakeraw(&mut tio);
            let _ = libc::tcsetattr(file.as_raw_fd(), libc::TCSANOW, &tio);
        }
    }

    let reader_file = file
        .try_clone()
        .map_err(|e| format!("克隆虚拟串口句柄失败：{e}"))?;
    Ok(SerialPair {
        reader: Box::new(UnixPollReader::new(reader_file)),
        writer: Box::new(file),
    })
}

/// 为回退的 Unix PTY 读取提供 50ms 轮询超时，确保关闭连接时读取线程可及时退出
#[cfg(unix)]
struct UnixPollReader {
    file: std::fs::File,
}

#[cfg(unix)]
impl UnixPollReader {
    fn new(file: std::fs::File) -> Self {
        Self { file }
    }
}

#[cfg(unix)]
impl Read for UnixPollReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use std::os::fd::AsRawFd;

        let mut pfd = libc::pollfd {
            fd: self.file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, 50) };
        if rc == 0 {
            return Err(std::io::Error::new(ErrorKind::TimedOut, "pty read timeout"));
        }
        if rc < 0 {
            return Err(std::io::Error::last_os_error());
        }
        if (pfd.revents & libc::POLLIN) != 0 {
            self.file.read(buf)
        } else {
            Err(std::io::Error::new(ErrorKind::BrokenPipe, "pty hangup"))
        }
    }
}

/// 运行跨平台串口连接（读写分离，独立阻塞读线程桥接异步分帧器）
pub async fn run(
    engine: Arc<CommEngine>,
    id: String,
    params: SerialParams,
    mut cmd_rx: mpsc::Receiver<TransportCmd>,
) -> Result<(), String> {
    let path = params.path.trim().to_string();
    if path.is_empty() {
        return Err("串口路径不能为空".to_string());
    }
    let detail = format!("{path} @{}", params.baud_rate);
    engine.emit_status(
        &id,
        TransportKind::Serial,
        ConnectionState::Connecting,
        Some(detail.clone()),
    );

    let data_bits = match params.data_bits {
        5 => DataBits::Five,
        6 => DataBits::Six,
        7 => DataBits::Seven,
        _ => DataBits::Eight,
    };
    let stop_bits = match params.stop_bits {
        2 => StopBits::Two,
        _ => StopBits::One,
    };
    let parity = match params.parity {
        SerialParity::Even => Parity::Even,
        SerialParity::Odd => Parity::Odd,
        SerialParity::None => Parity::None,
    };
    let flow_control = if params.flow_control {
        FlowControl::Hardware
    } else {
        FlowControl::None
    };

    let open_path = path.clone();
    let baud_rate = params.baud_rate;
    let pair = tokio::task::spawn_blocking(move || {
        open_serial_pair(
            &open_path,
            baud_rate,
            data_bits,
            stop_bits,
            parity,
            flow_control,
        )
    })
    .await
    .map_err(|e| format!("打开串口任务失败：{e}"))??;

    let mut reader_port = pair.reader;
    let mut writer_port = pair.writer;

    engine.emit_status(
        &id,
        TransportKind::Serial,
        ConnectionState::Open,
        Some(detail),
    );

    let strategy = resolve_framing(params.framing, params.idle_ms);
    let framer_tx = spawn_framer_task(engine.clone(), id.clone(), TransportKind::Serial, strategy);

    let stop_flag = Arc::new(AtomicBool::new(false));
    let reader_stop = stop_flag.clone();
    let reader_path = path.clone();
    let (err_tx, mut err_rx) = mpsc::channel::<String>(2);

    let read_thread = thread::Builder::new()
        .name(format!("serial-read-{}", &id[..id.len().min(8)]))
        .spawn(move || {
            let mut buf = [0u8; 4096];
            while !reader_stop.load(Ordering::Relaxed) {
                match reader_port.read(&mut buf) {
                    Ok(0) => continue,
                    Ok(n) => {
                        if framer_tx
                            .blocking_send((buf[..n].to_vec(), Some(reader_path.clone())))
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(ref e)
                        if e.kind() == ErrorKind::TimedOut
                            || e.kind() == ErrorKind::WouldBlock
                            || e.kind() == ErrorKind::Interrupted =>
                    {
                        continue;
                    }
                    Err(e) => {
                        if !reader_stop.load(Ordering::Relaxed) {
                            let _ = err_tx.blocking_send(format!("串口读取中断：{e}"));
                        }
                        break;
                    }
                }
            }
        })
        .map_err(|e| format!("启动串口读取线程失败：{e}"))?;

    let mut run_error: Option<String> = None;

    loop {
        tokio::select! {
            Some(err) = err_rx.recv() => {
                run_error = Some(err);
                break;
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(TransportCmd::Send { bytes, reply, .. }) => {
                        let write_res = writer_port
                            .write_all(&bytes)
                            .and_then(|_| writer_port.flush())
                            .map(|_| Some(path.clone()))
                            .map_err(|e| format!("串口写入失败：{e}"));
                        let _ = reply.send(write_res);
                    }
                    Some(TransportCmd::KickClient { reply, .. }) => {
                        let _ = reply.send(Err("串口不支持该操作".to_string()));
                    }
                    Some(TransportCmd::Close) | None => {
                        break;
                    }
                }
            }
        }
    }

    stop_flag.store(true, Ordering::Relaxed);
    drop(writer_port);
    let _ = tokio::task::spawn_blocking(move || {
        let _ = read_thread.join();
    })
    .await;

    match run_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}
