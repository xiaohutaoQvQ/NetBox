use serde::{Deserialize, Serialize};

use super::transport::{TextEncoding, TransportKind};

/// 自动回复作用范围
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReplyScope {
    /// 仅作用于 TCP 服务端与 UDP（默认）
    #[default]
    Server,
    /// 仅作用于 TCP 客户端
    Client,
    /// 仅作用于串口
    Serial,
    /// 作用于全部连接类型
    All,
}

impl ReplyScope {
    pub fn matches_kind(self, kind: TransportKind) -> bool {
        match self {
            Self::Server => matches!(kind, TransportKind::TcpServer | TransportKind::Udp),
            Self::Client => matches!(kind, TransportKind::TcpClient),
            Self::Serial => matches!(kind, TransportKind::Serial),
            Self::All => true,
        }
    }
}

/// 自动回复匹配方式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MatchMode {
    #[default]
    Contains,
    Exact,
    Any,
}

/// 单条智能自动回复规则
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoReplyRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default)]
    pub scope: ReplyScope,
    #[serde(default)]
    pub match_mode: MatchMode,
    /// "hex" | "text"
    pub match_format: String,
    pub match_pattern: String,
    /// "hex" | "text"
    pub reply_format: String,
    pub reply_content: String,
    #[serde(default)]
    pub reply_encoding: TextEncoding,
    #[serde(default)]
    pub delay_ms: u64,
}

/// 用户自定义宏变量条目
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomMacroVar {
    pub id: String,
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub description: String,
}

/// 本机网络地址信息
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAddressInfo {
    pub ip: String,
    pub family: String,
    pub label: String,
}
