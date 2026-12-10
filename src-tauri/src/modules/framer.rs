use std::time::Duration;

use crate::models::{FrameStrategy, DEFAULT_IDLE_MS, MAX_FRAME_BYTES, MIN_IDLE_MS};
use crate::modules::encoding::parse_hex;

/// 分帧器产出的一帧完整数据
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramedChunk {
    pub data: Vec<u8>,
    pub peer: Option<String>,
}

/// 可插拔字节分帧器：支持空闲超时、分隔符、固定长度三种策略
#[derive(Debug)]
pub struct Framer {
    mode: ParsedMode,
    buf: Vec<u8>,
    peer: Option<String>,
}

#[derive(Debug, Clone)]
enum ParsedMode {
    Idle { idle: Duration },
    Delimiter { needle: Vec<u8> },
    FixedLength { length: usize },
}

impl Framer {
    /// 根据协议策略创建分帧器
    pub fn new(strategy: &FrameStrategy) -> Self {
        let mode = match strategy {
            FrameStrategy::Idle { idle_ms } => {
                let ms = if *idle_ms >= MIN_IDLE_MS {
                    *idle_ms
                } else {
                    DEFAULT_IDLE_MS
                };
                ParsedMode::Idle {
                    idle: Duration::from_millis(ms),
                }
            }
            FrameStrategy::Delimiter { delimiter_hex } => {
                let needle = parse_hex(delimiter_hex).unwrap_or_else(|_| vec![0x0A]);
                ParsedMode::Delimiter { needle }
            }
            FrameStrategy::FixedLength { length } => {
                let len = (*length).clamp(1, MAX_FRAME_BYTES);
                ParsedMode::FixedLength { length: len }
            }
        };
        Self {
            mode,
            buf: Vec::new(),
            peer: None,
        }
    }

    /// 返回空闲超时切帧时长（仅 Idle 模式需要定时器）
    pub fn idle_duration(&self) -> Option<Duration> {
        match &self.mode {
            ParsedMode::Idle { idle } => Some(*idle),
            _ => None,
        }
    }

    /// 缓冲中是否存在待冲刷数据
    pub fn has_pending(&self) -> bool {
        !self.buf.is_empty()
    }

    /// 喂入新收到的字节块，返回可立即产出的完整帧
    pub fn push(&mut self, data: &[u8], from: Option<String>) -> Vec<FramedChunk> {
        if data.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        // 如果来源对端切换（例如多客户端同时发包），先冲刷上一对端残留缓冲，避免串包
        if self.peer.is_some() && from.is_some() && self.peer != from && !self.buf.is_empty() {
            if let Some(chunk) = self.flush() {
                out.push(chunk);
            }
        }
        if from.is_some() {
            self.peer = from;
        }
        self.buf.extend_from_slice(data);

        match self.mode.clone() {
            ParsedMode::Idle { .. } => {
                if self.buf.len() >= MAX_FRAME_BYTES {
                    if let Some(chunk) = self.flush() {
                        out.push(chunk);
                    }
                }
            }
            ParsedMode::Delimiter { needle } => {
                while let Some(pos) = find_subslice(&self.buf, &needle) {
                    let end = pos + needle.len();
                    let frame: Vec<u8> = self.buf.drain(..end).collect();
                    out.push(FramedChunk {
                        data: frame,
                        peer: self.peer.clone(),
                    });
                }
                if self.buf.len() >= MAX_FRAME_BYTES {
                    if let Some(chunk) = self.flush() {
                        out.push(chunk);
                    }
                }
            }
            ParsedMode::FixedLength { length } => {
                while self.buf.len() >= length {
                    let frame: Vec<u8> = self.buf.drain(..length).collect();
                    out.push(FramedChunk {
                        data: frame,
                        peer: self.peer.clone(),
                    });
                }
            }
        }

        out
    }

    /// 强制冲刷当前缓冲区（空闲超时或连接关闭时调用）
    pub fn flush(&mut self) -> Option<FramedChunk> {
        if self.buf.is_empty() {
            return None;
        }
        let data = std::mem::take(&mut self.buf);
        let peer = self.peer.take();
        Some(FramedChunk { data, peer })
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_idle_framer_merges_and_separates_peers() {
        let mut framer = Framer::new(&FrameStrategy::Idle { idle_ms: 50 });
        assert!(framer.push(b"hello", Some("a".into())).is_empty());
        assert!(framer.push(b" world", Some("a".into())).is_empty());
        // 切换对端时自动冲刷旧数据
        let flushed = framer.push(b"next", Some("b".into()));
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].data, b"hello world");
        assert_eq!(flushed[0].peer.as_deref(), Some("a"));
        let tail = framer.flush().unwrap();
        assert_eq!(tail.data, b"next");
        assert_eq!(tail.peer.as_deref(), Some("b"));
    }

    #[test]
    fn test_delimiter_framer() {
        let mut framer = Framer::new(&FrameStrategy::Delimiter {
            delimiter_hex: "0D 0A".into(),
        });
        let chunks = framer.push(b"AT+OK\r\nAT+VER\r\nPART", None);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].data, b"AT+OK\r\n");
        assert_eq!(chunks[1].data, b"AT+VER\r\n");
        assert!(framer.has_pending());
        let tail = framer.flush().unwrap();
        assert_eq!(tail.data, b"PART");
    }

    #[test]
    fn test_fixed_length_framer() {
        let mut framer = Framer::new(&FrameStrategy::FixedLength { length: 4 });
        let chunks = framer.push(&[1, 2, 3, 4, 5, 6, 7, 8, 9], None);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].data, vec![1, 2, 3, 4]);
        assert_eq!(chunks[1].data, vec![5, 6, 7, 8]);
        assert_eq!(framer.flush().unwrap().data, vec![9]);
    }
}
