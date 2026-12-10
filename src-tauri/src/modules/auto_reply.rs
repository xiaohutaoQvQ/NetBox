use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub use crate::models::{AutoReplyRule, MatchMode, ReplyScope};
#[cfg(test)]
use crate::models::TextEncoding;
use crate::models::TransportKind;
use crate::modules::encoding::{encode_text, format_hex, parse_hex};
use crate::modules::macros::expand_macros;

/// 防循环风暴窗口与阈值：单连接 2 秒内连续自动回复超过 12 次触发熔断
const STORM_WINDOW: Duration = Duration::from_secs(2);
const STORM_MAX_HITS: usize = 12;
/// 本机互测防回环窗口：若本进程刚由自动回复发出相同字节，另一端在短时间内收到该字节不再触发回环
const ECHO_GUARD_WINDOW: Duration = Duration::from_millis(300);

/// 自动回复匹配判定结果
#[derive(Debug, Clone)]
pub enum AutoReplyDecision {
    /// 命中规则，执行自动回复
    Reply { bytes: Vec<u8>, delay_ms: u64 },
    /// 检测到高频循环风暴，已自动熔断并暂停所有规则，需提示用户
    CircuitBroken(String),
    /// 未命中或被跳过
    None,
}

/// 自动回复规则引擎（线程安全，内置作用范围隔离、本机互测防乒乓与高频熔断保护）
#[derive(Default)]
pub struct AutoReplyEngine {
    rules: RwLock<Vec<AutoReplyRule>>,
    /// 记录每条连接最近自动回复的时间戳，用于检测高频死循环风暴
    recent_hits: Mutex<HashMap<String, VecDeque<Instant>>>,
    /// 记录最近由自动回复发出的载荷，避免本机客户端与本机服务端互测时彼此无限乒乓
    recent_auto_sent: Mutex<VecDeque<(Instant, String, Vec<u8>)>>,
}

impl AutoReplyEngine {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            rules: RwLock::new(Vec::new()),
            recent_hits: Mutex::new(HashMap::new()),
            recent_auto_sent: Mutex::new(VecDeque::new()),
        })
    }

    /// 替换当前生效的自动回复规则，同时重置熔断统计窗口
    pub fn set_rules(&self, rules: Vec<AutoReplyRule>) {
        if let Ok(mut guard) = self.rules.write() {
            *guard = rules;
        }
        if let Ok(mut hits) = self.recent_hits.lock() {
            hits.clear();
        }
        if let Ok(mut sent) = self.recent_auto_sent.lock() {
            sent.clear();
        }
    }

    /// 获取当前所有规则
    pub fn get_rules(&self) -> Vec<AutoReplyRule> {
        self.rules.read().map(|g| g.clone()).unwrap_or_default()
    }

    /// 停用全部规则（循环风暴熔断时调用）
    pub fn disable_all(&self) {
        if let Ok(mut guard) = self.rules.write() {
            for r in guard.iter_mut() {
                r.enabled = false;
            }
        }
    }

    /// 按连接类型与规则顺序匹配收到的数据帧
    pub fn match_incoming(
        &self,
        conn_id: &str,
        kind: TransportKind,
        incoming_bytes: &[u8],
    ) -> AutoReplyDecision {
        let rules = match self.rules.read() {
            Ok(g) => g,
            Err(_) => return AutoReplyDecision::None,
        };
        if rules.is_empty() {
            return AutoReplyDecision::None;
        }
        // 本机互测防回环：若其他连接刚通过自动回复发出了相同内容，本次接收不再二次触发自动回复
        if self.is_recent_peer_auto_reply(conn_id, incoming_bytes) {
            return AutoReplyDecision::None;
        }
        let incoming_hex = format_hex(incoming_bytes);
        let incoming_text = String::from_utf8_lossy(incoming_bytes);

        for rule in rules.iter() {
            if !rule.enabled || rule.reply_content.trim().is_empty() {
                continue;
            }
            if !rule.scope.matches_kind(kind) {
                continue;
            }
            if !rule_matches(rule, incoming_bytes, &incoming_hex, &incoming_text) {
                continue;
            }
            let Ok(reply_bytes) = build_reply_bytes(rule) else {
                continue;
            };
            if reply_bytes.is_empty() {
                continue;
            }

            // 防高频乒乓死循环风暴检测
            if self.record_hit_and_check_storm(conn_id) {
                drop(rules);
                self.disable_all();
                return AutoReplyDecision::CircuitBroken(
                    "检测到自动回复高频循环（可能触发了双向回环），已自动暂停所有规则".to_string(),
                );
            }

            self.remember_auto_sent(conn_id, &reply_bytes);
            return AutoReplyDecision::Reply {
                bytes: reply_bytes,
                delay_ms: rule.delay_ms.min(30_000),
            };
        }
        AutoReplyDecision::None
    }

    fn remember_auto_sent(&self, conn_id: &str, bytes: &[u8]) {
        let Ok(mut queue) = self.recent_auto_sent.lock() else {
            return;
        };
        let now = Instant::now();
        while let Some((ts, _, _)) = queue.front() {
            if now.duration_since(*ts) > ECHO_GUARD_WINDOW {
                queue.pop_front();
            } else {
                break;
            }
        }
        queue.push_back((now, conn_id.to_string(), bytes.to_vec()));
        while queue.len() > 32 {
            queue.pop_front();
        }
    }

    fn is_recent_peer_auto_reply(&self, conn_id: &str, incoming: &[u8]) -> bool {
        let Ok(mut queue) = self.recent_auto_sent.lock() else {
            return false;
        };
        let now = Instant::now();
        while let Some((ts, _, _)) = queue.front() {
            if now.duration_since(*ts) > ECHO_GUARD_WINDOW {
                queue.pop_front();
            } else {
                break;
            }
        }
        queue
            .iter()
            .any(|(_, src_id, payload)| src_id != conn_id && payload.as_slice() == incoming)
    }

    fn record_hit_and_check_storm(&self, conn_id: &str) -> bool {
        let Ok(mut map) = self.recent_hits.lock() else {
            return false;
        };
        let now = Instant::now();
        let queue = map.entry(conn_id.to_string()).or_default();
        while let Some(&front) = queue.front() {
            if now.duration_since(front) > STORM_WINDOW {
                queue.pop_front();
            } else {
                break;
            }
        }
        queue.push_back(now);
        queue.len() > STORM_MAX_HITS
    }
}

fn rule_matches(
    rule: &AutoReplyRule,
    incoming_bytes: &[u8],
    incoming_hex: &str,
    incoming_text: &str,
) -> bool {
    if rule.match_mode == MatchMode::Any {
        return !incoming_bytes.is_empty();
    }
    let pattern = rule.match_pattern.trim();
    if pattern.is_empty() {
        return false;
    }
    if rule.match_format == "hex" {
        let Ok(pat_bytes) = parse_hex(pattern) else {
            return false;
        };
        let pat_hex = format_hex(&pat_bytes);
        match rule.match_mode {
            MatchMode::Exact => incoming_bytes == pat_bytes.as_slice(),
            MatchMode::Contains => incoming_hex.contains(&pat_hex),
            MatchMode::Any => true,
        }
    } else {
        match rule.match_mode {
            MatchMode::Exact => incoming_text.trim_end_matches(['\r', '\n']) == pattern,
            MatchMode::Contains => incoming_text.contains(pattern),
            MatchMode::Any => true,
        }
    }
}

fn build_reply_bytes(rule: &AutoReplyRule) -> Result<Vec<u8>, String> {
    if rule.reply_format == "hex" {
        parse_hex(&rule.reply_content)
    } else {
        let expanded = expand_macros(&rule.reply_content);
        encode_text(&expanded, rule.reply_encoding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_reply_scope_prevents_client_ping_pong() {
        let engine = AutoReplyEngine::new();
        engine.set_rules(vec![
            AutoReplyRule {
                id: "r1".into(),
                name: "心跳应答".into(),
                enabled: true,
                scope: ReplyScope::Server,
                match_mode: MatchMode::Contains,
                match_format: "text".into(),
                match_pattern: "PING".into(),
                reply_format: "text".into(),
                reply_content: "PING-OK-{{COUNTER}}".into(),
                reply_encoding: TextEncoding::Utf8,
                delay_ms: 0,
            },
            AutoReplyRule {
                id: "r2".into(),
                name: "HEX 应答".into(),
                enabled: true,
                scope: ReplyScope::All,
                match_mode: MatchMode::Exact,
                match_format: "hex".into(),
                match_pattern: "01 03".into(),
                reply_format: "hex".into(),
                reply_content: "01 03 02 00 64".into(),
                reply_encoding: TextEncoding::Utf8,
                delay_ms: 10,
            },
        ]);

        // TCP 服务端收到包含 PING 的报文正常回复
        match engine.match_incoming("srv", TransportKind::TcpServer, b"PING\r\n") {
            AutoReplyDecision::Reply { bytes, .. } => {
                assert!(String::from_utf8_lossy(&bytes).starts_with("PING-OK-"));
            }
            other => panic!("预期回复，实际：{other:?}"),
        }

        // TCP 客户端收到包含 PING 的回复时，因 scope=Server 不会再次触发，避免乒乓死循环
        assert!(matches!(
            engine.match_incoming("cli", TransportKind::TcpClient, b"PING-OK-1"),
            AutoReplyDecision::None
        ));

        match engine.match_incoming("cli", TransportKind::TcpClient, &[0x01, 0x03]) {
            AutoReplyDecision::Reply { bytes, delay_ms } => {
                assert_eq!(bytes, vec![0x01, 0x03, 0x02, 0x00, 0x64]);
                assert_eq!(delay_ms, 10);
            }
            other => panic!("预期 HEX 回复，实际：{other:?}"),
        }
    }

    #[test]
    fn test_auto_reply_storm_circuit_breaker() {
        let engine = AutoReplyEngine::new();
        engine.set_rules(vec![AutoReplyRule {
            id: "storm".into(),
            name: "风暴测试".into(),
            enabled: true,
            scope: ReplyScope::All,
            match_mode: MatchMode::Any,
            match_format: "text".into(),
            match_pattern: String::new(),
            reply_format: "text".into(),
            reply_content: "ECHO".into(),
            reply_encoding: TextEncoding::Utf8,
            delay_ms: 0,
        }]);

        let mut broke = false;
        for _ in 0..20 {
            if let AutoReplyDecision::CircuitBroken(_) =
                engine.match_incoming("c1", TransportKind::TcpServer, b"A")
            {
                broke = true;
                break;
            }
        }
        assert!(broke, "高频自动回复应触发熔断保护");
        assert!(engine.get_rules().iter().all(|r| !r.enabled));
    }
}
