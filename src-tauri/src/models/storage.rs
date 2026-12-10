use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::automation::CustomMacroVar;
use super::transport::{TextEncoding, TransportKind};

/// 离线存储：连接配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredProfile {
    pub id: String,
    pub kind: TransportKind,
    pub name: String,
    pub config: Value,
    #[serde(default)]
    pub sort_order: i64,
}

/// 离线存储：常用报文条目
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSendItem {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub category: String,
    pub mode: String,
    pub content: String,
    pub encoding: TextEncoding,
    pub loop_ms: u64,
    #[serde(default)]
    pub sort_order: i64,
}

/// 离线存储：会话摘要
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub id: String,
    pub started_at: i64,
    pub frame_count: i64,
}

/// 离线存储：应用启动快照
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStorageSnapshot {
    pub profiles: Vec<StoredProfile>,
    pub send_items: Vec<StoredSendItem>,
    #[serde(default)]
    pub custom_macros: Vec<CustomMacroVar>,
    pub preferences: serde_json::Map<String, Value>,
    pub current_session_id: String,
    pub db_path: String,
}

/// 配置导出/导入数据结构
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBundle {
    pub version: String,
    pub exported_at: i64,
    pub profiles: Vec<StoredProfile>,
    pub send_items: Vec<StoredSendItem>,
    #[serde(default)]
    pub custom_macros: Vec<CustomMacroVar>,
    #[serde(default)]
    pub preferences: serde_json::Map<String, Value>,
}

/// 从文件导入配置的结果摘要
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFileResult {
    pub snapshot: AppStorageSnapshot,
    pub profiles_count: usize,
    pub send_items_count: usize,
    pub path: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_export_bundle_with_utf8_encoding() {
        let raw = r#"{
            "version": "0.4.0",
            "exportedAt": 1700000000000,
            "profiles": [],
            "sendItems": [
                {
                    "id": "item-1",
                    "label": "示例",
                    "mode": "hex",
                    "content": "01 03",
                    "encoding": "utf-8",
                    "loopMs": 0
                }
            ],
            "preferences": {}
        }"#;
        let bundle: ExportBundle = serde_json::from_str(raw).unwrap();
        assert_eq!(bundle.send_items.len(), 1);
        assert_eq!(bundle.send_items[0].encoding, TextEncoding::Utf8);
    }
}
