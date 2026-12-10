use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::automation::AutoReplyRule;

/// 应用版本号（与 Cargo.toml 保持一致）
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 默认空闲切帧时长（毫秒）
pub const DEFAULT_IDLE_MS: u64 = 300;
/// 最小空闲切帧时长（毫秒）
pub const MIN_IDLE_MS: u64 = 30;
/// 单帧最大缓存字节数（防止持续流把内存撑爆）
pub const MAX_FRAME_BYTES: usize = 65_536;

/// 传输连接类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransportKind {
    TcpClient,
    TcpServer,
    Udp,
    Serial,
}

/// 连接生命周期状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConnectionState {
    Connecting,
    Open,
    Closed,
    Error,
}

/// 数据流向
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    In,
    Out,
}

/// 文本编码类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextEncoding {
    #[default]
    #[serde(rename = "utf-8", alias = "utf8")]
    Utf8,
    Gbk,
    Gb18030,
}

/// 分帧策略配置
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum FrameStrategy {
    /// 按接收空闲时间切帧
    Idle {
        #[serde(rename = "idleMs", default = "default_idle_ms")]
        idle_ms: u64,
    },
    /// 按分隔符字节切帧（支持十六进制，如 "0D 0A"）
    Delimiter {
        #[serde(rename = "delimiterHex")]
        delimiter_hex: String,
    },
    /// 按固定字节长度切帧
    FixedLength {
        #[serde(rename = "length")]
        length: usize,
    },
}

fn default_idle_ms() -> u64 {
    DEFAULT_IDLE_MS
}

impl Default for FrameStrategy {
    fn default() -> Self {
        Self::Idle {
            idle_ms: DEFAULT_IDLE_MS,
        }
    }
}

/// TCP 客户端参数
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TcpClientParams {
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub idle_ms: Option<u64>,
    #[serde(default)]
    pub framing: Option<FrameStrategy>,
}

/// TCP 服务端参数
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TcpServerParams {
    pub port: u16,
    #[serde(default)]
    pub idle_ms: Option<u64>,
    #[serde(default)]
    pub framing: Option<FrameStrategy>,
}

/// UDP 参数
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UdpParams {
    pub local_port: u16,
    #[serde(default)]
    pub remote_host: Option<String>,
    #[serde(default)]
    pub remote_port: Option<u16>,
    #[serde(default)]
    pub idle_ms: Option<u64>,
    #[serde(default)]
    pub framing: Option<FrameStrategy>,
}

/// 串口校验位
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SerialParity {
    #[default]
    None,
    Even,
    Odd,
}

/// 串口参数
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerialParams {
    pub path: String,
    #[serde(default = "default_baud_rate")]
    pub baud_rate: u32,
    #[serde(default = "default_data_bits")]
    pub data_bits: u8,
    #[serde(default = "default_stop_bits")]
    pub stop_bits: u8,
    #[serde(default)]
    pub parity: SerialParity,
    #[serde(default)]
    pub flow_control: bool,
    #[serde(default)]
    pub idle_ms: Option<u64>,
    #[serde(default)]
    pub framing: Option<FrameStrategy>,
}

fn default_baud_rate() -> u32 {
    115_200
}

fn default_data_bits() -> u8 {
    8
}

fn default_stop_bits() -> u8 {
    1
}

/// 打开连接请求
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenConnectionRequest {
    pub id: String,
    pub kind: TransportKind,
    pub params: Value,
}

/// 发送数据请求
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendPayloadRequest {
    pub id: String,
    #[serde(default)]
    pub hex: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub encoding: Option<TextEncoding>,
    /// TCP 服务端可选指定单个客户端 ID；为空时向所有已连接客户端广播
    #[serde(default)]
    pub client_id: Option<String>,
    /// 是否展开文本中的动态变量宏（如 {{DATE}}、{{COUNTER}}）
    #[serde(default)]
    pub expand_macros: bool,
}

/// 串口设备信息
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortInfo {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
}

/// TCP 服务端在线客户端信息
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerClientInfo {
    pub client_id: String,
    pub addr: String,
    pub connected_at: i64,
}

/// 通信报文帧事件
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameRecord {
    pub id: String,
    pub kind: TransportKind,
    pub dir: Direction,
    pub hex: String,
    pub ts: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer: Option<String>,
}

/// 后端推送给前端的内核事件
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum KernelEvent {
    Hello {
        version: String,
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    Status {
        id: String,
        kind: TransportKind,
        state: ConnectionState,
        #[serde(skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    Clients {
        id: String,
        clients: Vec<PeerClientInfo>,
    },
    Frame {
        id: String,
        kind: TransportKind,
        dir: Direction,
        hex: String,
        ts: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        peer: Option<String>,
    },
    /// 批量帧推送，降低高频收发时的 IPC 频率
    FrameBatch {
        frames: Vec<FrameRecord>,
    },
    TaskState {
        #[serde(rename = "taskId")]
        task_id: String,
        running: bool,
    },
    AutoReplyRules {
        rules: Vec<AutoReplyRule>,
    },
    Error {
        message: String,
    },
}

/// 循环发送任务请求
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopTaskRequest {
    pub task_id: String,
    pub target_id: String,
    #[serde(default)]
    pub client_id: Option<String>,
    pub mode: String,
    pub content: String,
    #[serde(default)]
    pub encoding: TextEncoding,
    pub interval_ms: u64,
    #[serde(default)]
    pub expand_macros: bool,
}

/// 顺序发送单条报文
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SequenceStep {
    pub mode: String,
    pub content: String,
    #[serde(default)]
    pub encoding: TextEncoding,
    #[serde(default)]
    pub expand_macros: bool,
}

/// 顺序发送任务请求
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SequenceTaskRequest {
    pub task_id: String,
    pub target_id: String,
    #[serde(default)]
    pub client_id: Option<String>,
    pub gap_ms: u64,
    pub items: Vec<SequenceStep>,
}

/// 解析连接参数中的分帧策略（兼容旧版仅传 idleMs 的参数格式）
pub fn resolve_framing(framing: Option<FrameStrategy>, idle_ms: Option<u64>) -> FrameStrategy {
    match framing {
        Some(FrameStrategy::Idle { idle_ms: ms }) => FrameStrategy::Idle {
            idle_ms: if ms >= MIN_IDLE_MS { ms } else { DEFAULT_IDLE_MS },
        },
        Some(other) => other,
        None => {
            let ms = idle_ms.unwrap_or(DEFAULT_IDLE_MS);
            FrameStrategy::Idle {
                idle_ms: if ms >= MIN_IDLE_MS { ms } else { DEFAULT_IDLE_MS },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_text_encoding_serde_roundtrip() {
        assert_eq!(serde_json::to_string(&TextEncoding::Utf8).unwrap(), "\"utf-8\"");
        assert_eq!(serde_json::from_str::<TextEncoding>("\"utf-8\"").unwrap(), TextEncoding::Utf8);
        assert_eq!(serde_json::from_str::<TextEncoding>("\"utf8\"").unwrap(), TextEncoding::Utf8);
        assert_eq!(serde_json::from_str::<TextEncoding>("\"gbk\"").unwrap(), TextEncoding::Gbk);
        assert_eq!(serde_json::from_str::<TextEncoding>("\"gb18030\"").unwrap(), TextEncoding::Gb18030);
    }
}
