use std::path::{Path, PathBuf};
use std::sync::{mpsc as std_mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::models::{
    AppStorageSnapshot, CustomMacroVar, Direction, ExportBundle, FrameRecord, SessionSummary,
    StoredProfile, StoredSendItem, TextEncoding, TransportKind, APP_VERSION,
};

/// 异步写入命令
enum WriteCmd {
    Frame {
        session_id: String,
        record: FrameRecord,
    },
    Flush(std_mpsc::SyncSender<()>),
    Shutdown,
}

/// SQLite 离线存储引擎（同步配置读写 + 后台异步批量帧落盘）
#[derive(Clone)]
pub struct Storage {
    db_path: PathBuf,
    conn: Arc<Mutex<Connection>>,
    writer_tx: std_mpsc::SyncSender<WriteCmd>,
    current_session_id: String,
    _writer_guard: Arc<WriterDropGuard>,
}

struct WriterDropGuard {
    tx: std_mpsc::SyncSender<WriteCmd>,
    handle: Mutex<Option<thread::JoinHandle<()>>>,
}

impl Drop for WriterDropGuard {
    fn drop(&mut self) {
        let _ = self.tx.send(WriteCmd::Shutdown);
        if let Ok(mut guard) = self.handle.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Storage {
    /// 打开或初始化 SQLite 数据库，并创建本次运行的新会话
    pub fn open(db_path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建数据目录失败：{e}"))?;
        }
        let conn = open_connection(&db_path)?;
        init_schema(&conn)?;

        let session_id = format!(
            "sess-{}-{}",
            Utc::now().format("%Y%m%d-%H%M%S"),
            &Uuid::new_v4().simple().to_string()[..6]
        );
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO sessions (id, started_at) VALUES (?1, ?2)",
            params![&session_id, now],
        )
        .map_err(|e| format!("创建会话记录失败：{e}"))?;

        let (writer_tx, writer_rx) = std_mpsc::sync_channel::<WriteCmd>(4096);
        let writer_path = db_path.clone();
        let handle = thread::Builder::new()
            .name("sqlite-frame-writer".to_string())
            .spawn(move || run_frame_writer(writer_path, writer_rx))
            .map_err(|e| format!("启动日志写入线程失败：{e}"))?;

        let guard = Arc::new(WriterDropGuard {
            tx: writer_tx.clone(),
            handle: Mutex::new(Some(handle)),
        });

        Ok(Self {
            db_path,
            conn: Arc::new(Mutex::new(conn)),
            writer_tx,
            current_session_id: session_id,
            _writer_guard: guard,
        })
    }

    /// 默认数据库路径（统一存放在用户主目录下的 .netbox/netbox.db）
    pub fn default_db_path() -> PathBuf {
        let base = dirs::home_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join(".netbox").join("netbox.db")
    }

    pub fn current_session_id(&self) -> &str {
        &self.current_session_id
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// 异步写入通信报文帧（非阻塞有界队列，绝不拖慢网络/串口 IO）
    pub fn record_frame(&self, record: FrameRecord) {
        let _ = self.writer_tx.try_send(WriteCmd::Frame {
            session_id: self.current_session_id.clone(),
            record,
        });
    }

    /// 等待异步队列中的所有帧完成落盘（主要用于测试与导出前）
    pub fn flush_frames(&self) {
        let (tx, rx) = std_mpsc::sync_channel(1);
        if self.writer_tx.send(WriteCmd::Flush(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(5));
        }
    }

    /// 读取启动快照（配置、常用报文、自定义宏变量表、偏好设置）
    pub fn load_snapshot(&self) -> Result<AppStorageSnapshot, String> {
        Ok(AppStorageSnapshot {
            profiles: self.list_profiles()?,
            send_items: self.list_send_items()?,
            custom_macros: self.list_custom_macros()?,
            preferences: self.list_preferences()?,
            current_session_id: self.current_session_id.clone(),
            db_path: self.db_path.to_string_lossy().into_owned(),
        })
    }

    /// 读取全部连接配置
    pub fn list_profiles(&self) -> Result<Vec<StoredProfile>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, name, config_json, sort_order FROM profiles ORDER BY sort_order ASC, updated_at ASC",
            )
            .map_err(|e| format!("查询连接配置失败：{e}"))?;
        let rows = stmt
            .query_map([], |row| {
                let id: String = row.get(0)?;
                let kind_str: String = row.get(1)?;
                let name: String = row.get(2)?;
                let config_json: String = row.get(3)?;
                let sort_order: i64 = row.get(4)?;
                Ok((id, kind_str, name, config_json, sort_order))
            })
            .map_err(|e| format!("读取连接配置失败：{e}"))?;

        let mut list = Vec::new();
        for item in rows {
            let (id, kind_str, name, config_json, sort_order) =
                item.map_err(|e| format!("解析连接配置行失败：{e}"))?;
            let Some(kind) = parse_kind(&kind_str) else {
                continue;
            };
            let config = serde_json::from_str(&config_json).unwrap_or(Value::Null);
            list.push(StoredProfile {
                id,
                kind,
                name,
                config,
                sort_order,
            });
        }
        Ok(list)
    }

    /// 新增或更新连接配置
    pub fn upsert_profile(&self, profile: &StoredProfile) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        let config_json = serde_json::to_string(&profile.config).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO profiles (id, kind, name, config_json, sort_order, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
               kind = excluded.kind,
               name = excluded.name,
               config_json = excluded.config_json,
               sort_order = excluded.sort_order,
               updated_at = excluded.updated_at",
            params![
                &profile.id,
                kind_to_str(profile.kind),
                &profile.name,
                &config_json,
                profile.sort_order,
                now
            ],
        )
        .map_err(|e| format!("保存连接配置失败：{e}"))?;
        Ok(())
    }

    /// 批量替换某类型的连接配置（兼容批量保存和迁移）
    pub fn replace_profiles_by_kind(
        &self,
        kind: TransportKind,
        profiles: &[StoredProfile],
    ) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        tx.execute(
            "DELETE FROM profiles WHERE kind = ?1",
            params![kind_to_str(kind)],
        )
        .map_err(|e| format!("清理旧连接配置失败：{e}"))?;
        for (idx, p) in profiles.iter().enumerate() {
            let config_json = serde_json::to_string(&p.config).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO profiles (id, kind, name, config_json, sort_order, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    &p.id,
                    kind_to_str(kind),
                    &p.name,
                    &config_json,
                    idx as i64,
                    now
                ],
            )
            .map_err(|e| format!("写入连接配置失败：{e}"))?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// 删除单条连接配置
    pub fn delete_profile(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM profiles WHERE id = ?1", params![id])
            .map_err(|e| format!("删除连接配置失败：{e}"))?;
        Ok(())
    }

    /// 读取全部常用报文
    pub fn list_send_items(&self) -> Result<Vec<StoredSendItem>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, label, category, mode, content, encoding, loop_ms, sort_order
                 FROM send_items ORDER BY sort_order ASC, updated_at ASC",
            )
            .map_err(|e| format!("查询常用报文失败：{e}"))?;
        let rows = stmt
            .query_map([], |row| {
                let encoding_str: String = row.get(5)?;
                Ok(StoredSendItem {
                    id: row.get(0)?,
                    label: row.get(1)?,
                    category: row.get(2)?,
                    mode: row.get(3)?,
                    content: row.get(4)?,
                    encoding: parse_encoding(&encoding_str),
                    loop_ms: row.get::<_, i64>(6)?.max(0) as u64,
                    sort_order: row.get(7)?,
                })
            })
            .map_err(|e| format!("读取常用报文失败：{e}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    /// 整体保存常用报文列表（保持顺序）
    pub fn save_send_items(&self, items: &[StoredSendItem]) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        tx.execute("DELETE FROM send_items", [])
            .map_err(|e| format!("清空旧常用报文失败：{e}"))?;
        for (idx, item) in items.iter().enumerate() {
            tx.execute(
                "INSERT INTO send_items (id, label, category, mode, content, encoding, loop_ms, sort_order, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    &item.id,
                    &item.label,
                    &item.category,
                    &item.mode,
                    &item.content,
                    encoding_to_str(item.encoding),
                    item.loop_ms as i64,
                    idx as i64,
                    now
                ],
            )
            .map_err(|e| format!("保存常用报文失败：{e}"))?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// 读取全部自定义宏变量（独立 custom_macros 表）
    pub fn list_custom_macros(&self) -> Result<Vec<CustomMacroVar>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, key, value, description
                 FROM custom_macros ORDER BY sort_order ASC, updated_at ASC",
            )
            .map_err(|e| format!("查询自定义宏变量失败：{e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(CustomMacroVar {
                    id: row.get(0)?,
                    key: row.get(1)?,
                    value: row.get(2)?,
                    description: row.get(3)?,
                })
            })
            .map_err(|e| format!("读取自定义宏变量失败：{e}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    /// 整体保存自定义宏变量表（事务写入独立 custom_macros 表）
    pub fn save_custom_macros(&self, vars: &[CustomMacroVar]) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        tx.execute("DELETE FROM custom_macros", [])
            .map_err(|e| format!("清空旧自定义宏变量失败：{e}"))?;
        for (idx, item) in vars.iter().enumerate() {
            tx.execute(
                "INSERT INTO custom_macros (id, key, value, description, sort_order, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    &item.id,
                    item.key.trim(),
                    &item.value,
                    &item.description,
                    idx as i64,
                    now
                ],
            )
            .map_err(|e| format!("保存自定义宏变量失败：{e}"))?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// 读取全部偏好设置
    pub fn list_preferences(&self) -> Result<Map<String, Value>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT key, value_json FROM kv_store")
            .map_err(|e| format!("查询偏好设置失败：{e}"))?;
        let rows = stmt
            .query_map([], |row| {
                let k: String = row.get(0)?;
                let v: String = row.get(1)?;
                Ok((k, v))
            })
            .map_err(|e| e.to_string())?;
        let mut map = Map::new();
        for item in rows {
            let (k, v) = item.map_err(|e| e.to_string())?;
            if let Ok(parsed) = serde_json::from_str::<Value>(&v) {
                map.insert(k, parsed);
            }
        }
        Ok(map)
    }

    /// 设置单条偏好键值
    pub fn set_preference(&self, key: &str, value: &Value) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        let value_json = serde_json::to_string(value).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO kv_store (key, value_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![key, value_json, now],
        )
        .map_err(|e| format!("保存偏好失败：{e}"))?;
        Ok(())
    }

    /// 导出全部配置与常用报文为 JSON 包
    pub fn export_bundle(&self) -> Result<ExportBundle, String> {
        Ok(ExportBundle {
            version: APP_VERSION.to_string(),
            exported_at: Utc::now().timestamp_millis(),
            profiles: self.list_profiles()?,
            send_items: self.list_send_items()?,
            custom_macros: self.list_custom_macros()?,
            preferences: self.list_preferences()?,
        })
    }

    /// 导入配置包（合并更新 profiles、send_items 和 preferences）
    pub fn import_bundle(&self, bundle: &ExportBundle) -> Result<AppStorageSnapshot, String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();

        for (idx, p) in bundle.profiles.iter().enumerate() {
            let config_json = serde_json::to_string(&p.config).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO profiles (id, kind, name, config_json, sort_order, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(id) DO UPDATE SET
                   kind = excluded.kind,
                   name = excluded.name,
                   config_json = excluded.config_json,
                   sort_order = excluded.sort_order,
                   updated_at = excluded.updated_at",
                params![
                    &p.id,
                    kind_to_str(p.kind),
                    &p.name,
                    &config_json,
                    idx as i64,
                    now
                ],
            )
            .map_err(|e| format!("导入连接配置失败：{e}"))?;
        }

        for (idx, item) in bundle.send_items.iter().enumerate() {
            tx.execute(
                "INSERT INTO send_items (id, label, category, mode, content, encoding, loop_ms, sort_order, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                   label = excluded.label,
                   category = excluded.category,
                   mode = excluded.mode,
                   content = excluded.content,
                   encoding = excluded.encoding,
                   loop_ms = excluded.loop_ms,
                   sort_order = excluded.sort_order,
                   updated_at = excluded.updated_at",
                params![
                    &item.id,
                    &item.label,
                    &item.category,
                    &item.mode,
                    &item.content,
                    encoding_to_str(item.encoding),
                    item.loop_ms as i64,
                    idx as i64,
                    now
                ],
            )
            .map_err(|e| format!("导入常用报文失败：{e}"))?;
        }

        for (idx, item) in bundle.custom_macros.iter().enumerate() {
            tx.execute(
                "INSERT INTO custom_macros (id, key, value, description, sort_order, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(id) DO UPDATE SET
                   key = excluded.key,
                   value = excluded.value,
                   description = excluded.description,
                   sort_order = excluded.sort_order,
                   updated_at = excluded.updated_at",
                params![
                    &item.id,
                    item.key.trim(),
                    &item.value,
                    &item.description,
                    idx as i64,
                    now
                ],
            )
            .map_err(|e| format!("导入自定义宏变量失败：{e}"))?;
        }

        for (k, v) in &bundle.preferences {
            let value_json = serde_json::to_string(v).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO kv_store (key, value_json, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
                params![k, value_json, now],
            )
            .map_err(|e| format!("导入偏好设置失败：{e}"))?;
        }

        tx.commit().map_err(|e| e.to_string())?;
        drop(conn);
        self.load_snapshot()
    }

    /// 列出最近的通信会话摘要
    pub fn list_sessions(&self, limit: usize) -> Result<Vec<SessionSummary>, String> {
        self.flush_frames();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT s.id, s.started_at, COUNT(f.id) AS frame_count
                 FROM sessions s
                 LEFT JOIN frames f ON f.session_id = s.id
                 GROUP BY s.id
                 ORDER BY s.started_at DESC
                 LIMIT ?1",
            )
            .map_err(|e| format!("查询会话列表失败：{e}"))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(SessionSummary {
                    id: row.get(0)?,
                    started_at: row.get(1)?,
                    frame_count: row.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    /// 读取指定会话的报文帧列表
    pub fn list_session_frames(
        &self,
        session_id: &str,
        limit: usize,
    ) -> Result<Vec<FrameRecord>, String> {
        self.flush_frames();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT conn_id, kind, dir, hex, ts, peer
                 FROM frames
                 WHERE session_id = ?1
                 ORDER BY id ASC
                 LIMIT ?2",
            )
            .map_err(|e| format!("查询会话日志失败：{e}"))?;
        let rows = stmt
            .query_map(params![session_id, limit as i64], |row| {
                let kind_str: String = row.get(1)?;
                let dir_str: String = row.get(2)?;
                Ok(FrameRecord {
                    id: row.get(0)?,
                    kind: parse_kind(&kind_str).unwrap_or(TransportKind::TcpClient),
                    dir: if dir_str == "out" {
                        Direction::Out
                    } else {
                        Direction::In
                    },
                    hex: row.get(3)?,
                    ts: row.get(4)?,
                    peer: row.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    /// 将指定会话导出为 JSONL 文本
    pub fn export_session_jsonl(&self, session_id: Option<&str>) -> Result<String, String> {
        let target = session_id.unwrap_or(&self.current_session_id);
        let frames = self.list_session_frames(target, 100_000)?;
        let mut lines = Vec::with_capacity(frames.len());
        for frame in frames {
            lines.push(serde_json::to_string(&frame).map_err(|e| e.to_string())?);
        }
        Ok(lines.join("\n"))
    }

    /// 清理历史空会话或删除指定会话
    pub fn delete_session(&self, session_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM frames WHERE session_id = ?1", params![session_id])
            .map_err(|e| e.to_string())?;
        if session_id != self.current_session_id {
            conn.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// 检查数据库中是否已经存在任意配置数据（用于判断是否需要从旧版 localStorage 迁移）
    pub fn has_migrated_flag(&self) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let val: Option<String> = conn
            .query_row(
                "SELECT value_json FROM kv_store WHERE key = 'system.migrated_from_local_storage'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(val.is_some())
    }
}

fn open_connection(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| format!("打开 SQLite 数据库失败：{e}"))?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(|e| format!("设置 SQLite 超时失败：{e}"))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;",
    )
    .map_err(|e| format!("配置 SQLite 参数失败：{e}"))?;
    Ok(conn)
}

fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS profiles (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            name TEXT NOT NULL,
            config_json TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_profiles_kind ON profiles(kind, sort_order);

        CREATE TABLE IF NOT EXISTS send_items (
            id TEXT PRIMARY KEY,
            label TEXT NOT NULL,
            category TEXT NOT NULL DEFAULT '',
            mode TEXT NOT NULL,
            content TEXT NOT NULL,
            encoding TEXT NOT NULL,
            loop_ms INTEGER NOT NULL DEFAULT 0,
            sort_order INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS custom_macros (
            id TEXT PRIMARY KEY,
            key TEXT NOT NULL,
            value TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            sort_order INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS kv_store (
            key TEXT PRIMARY KEY,
            value_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY,
            started_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS frames (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id TEXT NOT NULL,
            conn_id TEXT NOT NULL,
            kind TEXT NOT NULL,
            dir TEXT NOT NULL,
            hex TEXT NOT NULL,
            ts INTEGER NOT NULL,
            peer TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_frames_session ON frames(session_id, id);",
    )
    .map_err(|e| format!("初始化 SQLite 表结构失败：{e}"))?;

    // 兼容旧版数据库表结构：若 send_items 缺少 category 列则自动补齐
    let mut stmt = conn
        .prepare("PRAGMA table_info(send_items)")
        .map_err(|e| format!("检查表结构失败：{e}"))?;
    let has_category = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .any(|col| col == "category");
    if !has_category {
        conn.execute(
            "ALTER TABLE send_items ADD COLUMN category TEXT NOT NULL DEFAULT ''",
            [],
        )
        .map_err(|e| format!("升级常用报文表结构失败：{e}"))?;
    }

    // 若早期版本曾把 customMacros 存在 kv_store 中，自动迁移至独立的 custom_macros 表
    let existing_count: i64 = conn
        .query_row("SELECT COUNT(1) FROM custom_macros", [], |row| row.get(0))
        .unwrap_or(0);
    if existing_count == 0 {
        if let Ok(Some(legacy_json)) = conn
            .query_row(
                "SELECT value_json FROM kv_store WHERE key = 'customMacros'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
        {
            if let Ok(vars) = serde_json::from_str::<Vec<CustomMacroVar>>(&legacy_json) {
                let now = Utc::now().timestamp_millis();
                for (idx, item) in vars.iter().enumerate() {
                    let _ = conn.execute(
                        "INSERT OR REPLACE INTO custom_macros (id, key, value, description, sort_order, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            &item.id,
                            item.key.trim(),
                            &item.value,
                            &item.description,
                            idx as i64,
                            now
                        ],
                    );
                }
            }
            let _ = conn.execute("DELETE FROM kv_store WHERE key = 'customMacros'", []);
        }
    }
    Ok(())
}

/// 后台批量写帧线程：每满 128 条或间隔 80ms 统一一个事务提交，极大降低 I/O 开销
fn run_frame_writer(db_path: PathBuf, rx: std_mpsc::Receiver<WriteCmd>) {
    let Ok(mut conn) = open_connection(&db_path) else {
        return;
    };
    let mut batch: Vec<(String, FrameRecord)> = Vec::with_capacity(128);
    let mut last_flush = Instant::now();

    loop {
        let timeout = if batch.is_empty() {
            Duration::from_millis(200)
        } else {
            Duration::from_millis(80).saturating_sub(last_flush.elapsed())
        };
        match rx.recv_timeout(timeout) {
            Ok(WriteCmd::Frame { session_id, record }) => {
                batch.push((session_id, record));
                if batch.len() >= 128 || last_flush.elapsed() >= Duration::from_millis(80) {
                    commit_frame_batch(&mut conn, &mut batch);
                    last_flush = Instant::now();
                }
            }
            Ok(WriteCmd::Flush(ack)) => {
                commit_frame_batch(&mut conn, &mut batch);
                last_flush = Instant::now();
                let _ = ack.send(());
            }
            Ok(WriteCmd::Shutdown) => {
                commit_frame_batch(&mut conn, &mut batch);
                break;
            }
            Err(std_mpsc::RecvTimeoutError::Timeout) => {
                if !batch.is_empty() {
                    commit_frame_batch(&mut conn, &mut batch);
                    last_flush = Instant::now();
                }
            }
            Err(std_mpsc::RecvTimeoutError::Disconnected) => {
                commit_frame_batch(&mut conn, &mut batch);
                break;
            }
        }
    }
}

fn commit_frame_batch(conn: &mut Connection, batch: &mut Vec<(String, FrameRecord)>) {
    if batch.is_empty() {
        return;
    }
    if let Ok(tx) = conn.transaction() {
        {
            if let Ok(mut stmt) = tx.prepare_cached(
                "INSERT INTO frames (session_id, conn_id, kind, dir, hex, ts, peer)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            ) {
                for (session_id, frame) in batch.iter() {
                    let _ = stmt.execute(params![
                        session_id,
                        &frame.id,
                        kind_to_str(frame.kind),
                        dir_to_str(frame.dir),
                        &frame.hex,
                        frame.ts,
                        &frame.peer
                    ]);
                }
            }
        }
        let _ = tx.commit();
    }
    batch.clear();
}

fn kind_to_str(kind: TransportKind) -> &'static str {
    match kind {
        TransportKind::TcpClient => "tcp-client",
        TransportKind::TcpServer => "tcp-server",
        TransportKind::Udp => "udp",
        TransportKind::Serial => "serial",
    }
}

fn parse_kind(s: &str) -> Option<TransportKind> {
    match s {
        "tcp-client" => Some(TransportKind::TcpClient),
        "tcp-server" => Some(TransportKind::TcpServer),
        "udp" => Some(TransportKind::Udp),
        "serial" => Some(TransportKind::Serial),
        _ => None,
    }
}

fn dir_to_str(dir: Direction) -> &'static str {
    match dir {
        Direction::In => "in",
        Direction::Out => "out",
    }
}

fn encoding_to_str(enc: TextEncoding) -> &'static str {
    match enc {
        TextEncoding::Utf8 => "utf-8",
        TextEncoding::Gbk => "gbk",
        TextEncoding::Gb18030 => "gb18030",
    }
}

fn parse_encoding(s: &str) -> TextEncoding {
    match s {
        "gbk" => TextEncoding::Gbk,
        "gb18030" => TextEncoding::Gb18030,
        _ => TextEncoding::Utf8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::tempdir;

    #[test]
    fn test_sqlite_profiles_items_preferences_and_frames() {
        let dir = tempdir().unwrap();
        let db = Storage::open(dir.path().join("test.db")).unwrap();

        let p = StoredProfile {
            id: "p1".into(),
            kind: TransportKind::TcpClient,
            name: "测试打印机".into(),
            config: json!({ "host": "127.0.0.1", "port": 9100 }),
            sort_order: 0,
        };
        db.upsert_profile(&p).unwrap();
        assert_eq!(db.list_profiles().unwrap().len(), 1);

        let item = StoredSendItem {
            id: "i1".into(),
            label: "心跳".into(),
            category: "TCP".into(),
            mode: "hex".into(),
            content: "01 02 03".into(),
            encoding: TextEncoding::Utf8,
            loop_ms: 1000,
            sort_order: 0,
        };
        db.save_send_items(&[item]).unwrap();
        assert_eq!(db.list_send_items().unwrap().len(), 1);

        let macro_var = CustomMacroVar {
            id: "m1".into(),
            key: "DEVICE_ID".into(),
            value: "DEV-01".into(),
            description: "设备号".into(),
        };
        db.save_custom_macros(&[macro_var]).unwrap();
        let macros = db.list_custom_macros().unwrap();
        assert_eq!(macros.len(), 1);
        assert_eq!(macros[0].key, "DEVICE_ID");
        assert_eq!(macros[0].value, "DEV-01");

        db.set_preference("theme", &json!("dark")).unwrap();
        assert_eq!(db.list_preferences().unwrap().get("theme"), Some(&json!("dark")));

        db.record_frame(FrameRecord {
            id: "c1".into(),
            kind: TransportKind::TcpClient,
            dir: Direction::In,
            hex: "41 42".into(),
            ts: 1700000000000,
            peer: Some("127.0.0.1:9100".into()),
        });
        db.flush_frames();

        let frames = db.list_session_frames(db.current_session_id(), 100).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].hex, "41 42");

        let jsonl = db.export_session_jsonl(None).unwrap();
        assert!(jsonl.contains("\"41 42\""));

        let bundle = db.export_bundle().unwrap();
        assert_eq!(bundle.profiles.len(), 1);
        assert_eq!(bundle.send_items.len(), 1);
    }
}
