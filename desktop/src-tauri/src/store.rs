//! store.py 的 Rust 对应物：SQLite schema/查询语句逐条搬运。
//!
//! 与 Python 版共享 `~/.session-trail/index.sqlite`（不同时运行）：
//! - 建表全部幂等（CREATE IF NOT EXISTS + 逐列 try ALTER）
//! - replace_source 先整 source 标墓碑再 upsert
//! - FTS5 缺失（rusqlite bundled 自带，通常可用）降级 LIKE 扫描
//! - 聊天表建 schema 但 CRUD 归 M2（当前 M1 不触碰聊天数据）

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{SecondsFormat, Utc};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params_from_iter, Connection};
use serde_json::Value;

use crate::models::{ActivitySession, ConversationMessage, SearchHit, SessionFilter};

pub fn utc_now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false)
}

/// store._COLUMNS（顺序不可变：replace_source 的 upsert 依赖列序）
const COLUMNS: &[&str] = &[
    "source",
    "session_id",
    "workdir",
    "workdir_normalized",
    "title",
    "title_source",
    "created_at",
    "updated_at",
    "additions",
    "deletions",
    "files_changed",
    "source_locator",
    "resume_kind",
    "resume_ref",
    "source_missing",
    "archived",
    "adapter_version",
    "source_fingerprint",
    "last_scanned_at",
];

pub struct Store {
    connection: Mutex<Connection>,
    fts_available: bool,
    path_value: Option<PathBuf>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let connection = Connection::open(path)?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        let mut store = Store {
            connection: Mutex::new(connection),
            fts_available: false,
            path_value: Some(path.to_path_buf()),
        };
        store.create_schema()?;
        store.cleanup_empty_assistant_messages()?;
        Ok(store)
    }

    /// 打开只读连接（parity 校验/外部检查用）。
    #[allow(dead_code)]
    pub fn open_readonly(path: &Path) -> Result<Self, rusqlite::Error> {
        let connection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut store = Store {
            connection: Mutex::new(connection),
            fts_available: false,
            path_value: Some(path.to_path_buf()),
        };
        store.fts_available = store.try_create_fts_probe();
        Ok(store)
    }

    fn create_schema(&mut self) -> Result<(), rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                source TEXT NOT NULL,
                session_id TEXT NOT NULL,
                workdir TEXT NOT NULL,
                workdir_normalized TEXT NOT NULL,
                title TEXT,
                title_source TEXT NOT NULL,
                created_at TEXT,
                updated_at TEXT NOT NULL,
                additions INTEGER,
                deletions INTEGER,
                files_changed INTEGER,
                source_locator TEXT NOT NULL,
                resume_kind TEXT NOT NULL,
                resume_ref TEXT,
                source_missing INTEGER NOT NULL,
                archived INTEGER NOT NULL,
                adapter_version INTEGER NOT NULL,
                source_fingerprint TEXT NOT NULL,
                last_scanned_at TEXT NOT NULL,
                PRIMARY KEY (source, session_id)
            );
            CREATE TABLE IF NOT EXISTS adapter_state (
                source TEXT PRIMARY KEY,
                fingerprint TEXT,
                last_scanned_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS sessions_updated_at ON sessions(updated_at DESC);
            CREATE TABLE IF NOT EXISTS content_messages (
                source TEXT NOT NULL,
                session_id TEXT NOT NULL,
                seq INTEGER NOT NULL,
                role TEXT NOT NULL,
                text TEXT NOT NULL,
                timestamp TEXT,
                kind TEXT NOT NULL DEFAULT 'text',
                PRIMARY KEY (source, session_id, seq)
            );
            CREATE TABLE IF NOT EXISTS content_state (
                source TEXT NOT NULL,
                session_id TEXT NOT NULL,
                locator TEXT NOT NULL,
                locator_mtime_ns INTEGER NOT NULL,
                locator_size INTEGER NOT NULL,
                adapter_version INTEGER NOT NULL,
                truncated INTEGER NOT NULL,
                indexed_at TEXT NOT NULL,
                PRIMARY KEY (source, session_id)
            );
            CREATE TABLE IF NOT EXISTS chat_threads (
                id TEXT PRIMARY KEY,
                source TEXT NOT NULL,
                title TEXT NOT NULL,
                workdir TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                session_ref TEXT
            );
            CREATE TABLE IF NOT EXISTS chat_messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                thread_id TEXT NOT NULL,
                role TEXT NOT NULL,
                text TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS chat_messages_thread ON chat_messages(thread_id, id);
            CREATE TABLE IF NOT EXISTS chat_approvals (
                id TEXT PRIMARY KEY,
                thread_id TEXT NOT NULL,
                title TEXT NOT NULL,
                kind TEXT,
                options_json TEXT NOT NULL,
                detail_json TEXT,
                status TEXT NOT NULL,
                option_id TEXT,
                created_at TEXT NOT NULL,
                decided_at TEXT
            );
            CREATE INDEX IF NOT EXISTS chat_approvals_thread ON chat_approvals(thread_id, status);
            CREATE TABLE IF NOT EXISTS session_groups (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS session_overlays (
                source TEXT NOT NULL,
                session_id TEXT NOT NULL,
                title_override TEXT,
                hidden INTEGER NOT NULL DEFAULT 0,
                group_id TEXT,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (source, session_id)
            );
            CREATE INDEX IF NOT EXISTS session_overlays_group ON session_overlays(group_id);
            CREATE TABLE IF NOT EXISTS projects (
                root_path TEXT PRIMARY KEY,
                name TEXT,
                pinned INTEGER NOT NULL DEFAULT 0,
                archived INTEGER NOT NULL DEFAULT 0,
                default_source TEXT,
                manual INTEGER NOT NULL DEFAULT 0,
                hidden INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
        ",
        )?;
        // 旧库追加列（SQLite 无 ADD COLUMN IF NOT EXISTS，重复执行报错即列已存在）
        for column in [
            "mode",
            "model",
            "thinking",
            "acp_session_id",
            "settings_json",
            "parent_ref",
            "overlay_ref",
            "emoji",
        ] {
            let _ = connection.execute(&format!("ALTER TABLE chat_threads ADD COLUMN {column} TEXT"), []);
        }
        for column in ["attachments_json", "thinking", "blocks_json"] {
            let _ = connection.execute(&format!("ALTER TABLE chat_messages ADD COLUMN {column} TEXT"), []);
        }
        // 审批依据（agent 给出的命令/路径等细节）：老库补列
        let _ = connection.execute("ALTER TABLE chat_approvals ADD COLUMN detail_json TEXT", []);
        // 线程软隐藏（0.2.3）：0.2.1 的线程删除是物理删，隐藏可恢复
        let _ = connection.execute("ALTER TABLE chat_threads ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0", []);
        // 线程置顶（P1-3）：置顶是"标记"不是搬家——线程仍留在原项目位置（带 pin 标记），
        // 左栏另设「置顶对话」分区做跨项目汇总，避免会话凭空消失。
        let _ = connection.execute("ALTER TABLE chat_threads ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0", []);
        // 助手回合耗时（毫秒）：回合收束时写入；NULL=旧消息
        let _ = connection.execute("ALTER TABLE chat_messages ADD COLUMN duration_ms INTEGER", []);
        // 插话来源与送达状态：插话行落库后即带标记，消费/回退/撤回时更新，
        // 让前端能如实显示「这条是插话、送没送到 agent、什么时候到的」。
        // 三列均可空：NULL=普通提问（非插话）。
        for column in ["steer_kind", "steer_state", "steer_consumed_at"] {
            let _ = connection.execute(&format!("ALTER TABLE chat_messages ADD COLUMN {column} TEXT"), []);
        }
        // 项目删除（从列表移除、对话归入收件箱的墓碑，可恢复；绝不删磁盘目录）
        let _ = connection.execute("ALTER TABLE projects ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0", []);
        // 清理旧版重试逻辑误写的空会话引用（空串会被 load_session 当成有效 ID）
        connection.execute(
            "UPDATE chat_threads SET acp_session_id = NULL \
             WHERE TRIM(COALESCE(acp_session_id, '')) = ''",
            [],
        )?;
        let timeline_added = connection.execute("ALTER TABLE chat_messages ADD COLUMN timeline_seq INTEGER", []).is_ok();
        let _ = connection.execute("ALTER TABLE chat_messages ADD COLUMN turn_id TEXT", []);
        let _ = connection.execute("ALTER TABLE chat_messages ADD COLUMN segment_closed INTEGER NOT NULL DEFAULT 1", []);
        if timeline_added {
            connection.execute("UPDATE chat_messages SET timeline_seq = id WHERE timeline_seq IS NULL", [])?;
        } else {
            let tx = connection.transaction()?;
            let pending_ids: Vec<i64> = {
                let mut stmt = tx.prepare("SELECT id FROM chat_messages WHERE timeline_seq IS NULL AND steer_kind IS NULL ORDER BY id")?;
                let ids = stmt.query_map([], |row| row.get(0))?.collect::<Result<Vec<_>, _>>()?;
                ids
            };
            for id in pending_ids {
                let seq = next_timeline_seq_tx(&tx)?;
                tx.execute("UPDATE chat_messages SET timeline_seq=? WHERE id=?", rusqlite::params![seq, id])?;
            }
            tx.commit()?;
        }
        connection.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_chat_messages_timeline ON chat_messages(thread_id, timeline_seq) WHERE timeline_seq IS NOT NULL",
            [],
        )?;
        let _ = connection.execute("ALTER TABLE chat_threads ADD COLUMN last_read_timeline_seq INTEGER NOT NULL DEFAULT 0", []);
        let _ = connection.execute("ALTER TABLE chat_threads ADD COLUMN last_turn_outcome TEXT", []);
        self.fts_available = create_fts(&mut connection);
        Ok(())
    }

    #[allow(dead_code)]
    fn try_create_fts_probe(&self) -> bool {
        let mut connection = self.connection.lock().unwrap();
        create_fts(&mut connection)
    }

    pub fn fts_available(&self) -> bool {
        self.fts_available
    }

    /// store.replace_source：先整 source 标墓碑（source_missing=1），再全量 upsert。
    pub fn replace_source(
        &self,
        source: &str,
        sessions: &[ActivitySession],
        fingerprint: Option<&str>,
        scanned_at: &str,
    ) -> Result<(), rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        transaction.execute(
            "UPDATE sessions SET source_missing=1, resume_kind='none', \
             resume_ref=NULL, last_scanned_at=? WHERE source=?",
            params_from_iter([SqlValue::from(scanned_at.to_string()), SqlValue::from(source.to_string())]),
        )?;
        {
            let columns = COLUMNS.join(", ");
            let placeholders = vec!["?"; COLUMNS.len()].join(",");
            let assignments: Vec<String> = COLUMNS[2..]
                .iter()
                .map(|column| format!("{column}=excluded.{column}"))
                .collect();
            let sql = format!(
                "INSERT INTO sessions ({columns}) VALUES ({placeholders}) \
                 ON CONFLICT(source, session_id) DO UPDATE SET {}",
                assignments.join(", ")
            );
            let mut statement = transaction.prepare(&sql)?;
            for record in sessions {
                debug_assert_eq!(record.source, source, "session source does not match adapter");
                statement.execute(params_from_iter(record.sql_values()))?;
            }
        }
        transaction.execute(
            "INSERT INTO adapter_state(source, fingerprint, last_scanned_at) VALUES(?,?,?) \
             ON CONFLICT(source) DO UPDATE SET fingerprint=excluded.fingerprint, \
             last_scanned_at=excluded.last_scanned_at",
            params_from_iter([
                SqlValue::from(source.to_string()),
                SqlValue::from(fingerprint.map(str::to_string)),
                SqlValue::from(scanned_at.to_string()),
            ]),
        )?;
        transaction.commit()
    }

    /// store.mark_unchanged：指纹未变时只刷新 adapter_state。
    pub fn mark_unchanged(
        &self,
        source: &str,
        fingerprint: Option<&str>,
        scanned_at: &str,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "INSERT INTO adapter_state(source, fingerprint, last_scanned_at) VALUES(?,?,?) \
             ON CONFLICT(source) DO UPDATE SET fingerprint=excluded.fingerprint, \
             last_scanned_at=excluded.last_scanned_at",
            params_from_iter([
                SqlValue::from(source.to_string()),
                SqlValue::from(fingerprint.map(str::to_string)),
                SqlValue::from(scanned_at.to_string()),
            ]),
        )?;
        Ok(())
    }

    /// 会话查询：sessions LEFT JOIN session_overlays（用户改名/隐藏/分组覆盖层，
    /// 免疫 replace_source 重扫）。别名 display_title/overlay_group 避开按列名取值的冲突。
    const SESSIONS_FROM: &'static str = "sessions s \
         LEFT JOIN session_overlays o ON o.source = s.source AND o.session_id = s.session_id";
    const SESSIONS_OVERLAY_COLUMNS: &'static str = "s.*, \
         COALESCE(o.title_override, s.title) AS display_title, \
         o.group_id AS overlay_group";

    pub fn list_sessions(&self, filters: &SessionFilter) -> Result<Vec<ActivitySession>, rusqlite::Error> {
        let mut clauses: Vec<String> = vec![if filters.hidden == Some(true) {
            "COALESCE(o.hidden, 0) = 1".to_string()
        } else {
            "COALESCE(o.hidden, 0) = 0".to_string()
        }];
        let mut parameters: Vec<SqlValue> = Vec::new();
        if let Some(since) = &filters.since {
            clauses.push("s.updated_at >= ?".to_string());
            parameters.push(SqlValue::from(since.clone()));
        }
        if let Some(until) = &filters.until {
            clauses.push("s.updated_at < ?".to_string());
            parameters.push(SqlValue::from(until.clone()));
        }
        if !filters.sources.is_empty() {
            let placeholders = vec!["?"; filters.sources.len()].join(",");
            clauses.push(format!("s.source IN ({placeholders})"));
            parameters.extend(filters.sources.iter().map(|s| SqlValue::from(s.clone())));
        }
        if let Some(workdir) = &filters.workdir {
            clauses.push("s.workdir_normalized = ?".to_string());
            parameters.push(SqlValue::from(workdir.clone()));
        }
        if let Some(tree_root) = filters.workdir_tree.as_deref().filter(|r| !r.is_empty()) {
            clauses.push(
                "(s.workdir_normalized = ? OR substr(s.workdir_normalized, 1, length(?)) = ?)".to_string(),
            );
            let root_slash = format!("{tree_root}/");
            parameters.push(SqlValue::from(tree_root.to_string()));
            parameters.push(SqlValue::from(root_slash.clone()));
            parameters.push(SqlValue::from(root_slash));
        }
        if filters.exclude_linked_threads {
            clauses.push(
                "NOT EXISTS (SELECT 1 FROM chat_threads ct WHERE COALESCE(ct.hidden, 0) = 0 \
                 AND ct.source = s.source AND ( \
                 (ct.acp_session_id IS NOT NULL AND ct.acp_session_id != '' AND ct.acp_session_id = s.session_id) OR \
                 (ct.session_ref IS NOT NULL AND ct.session_ref != '' AND ct.session_ref = s.session_id)))"
                    .to_string(),
            );
        }
        if let Some(query) = filters.query.as_deref().filter(|q| !q.is_empty()) {
            let escaped = escape_like(query);
            let pattern = format!("%{escaped}%");
            clauses.push(
                "(COALESCE(o.title_override, s.title) LIKE ? ESCAPE '\\' \
                 OR s.workdir LIKE ? ESCAPE '\\')".to_string(),
            );
            parameters.push(SqlValue::from(pattern.clone()));
            parameters.push(SqlValue::from(pattern));
        }
        // group: None=全部；Some("none")=未分组；其他=指定分组 id
        match filters.group.as_deref() {
            Some("none") => clauses.push("o.group_id IS NULL".to_string()),
            Some(group_id) => {
                clauses.push("o.group_id = ?".to_string());
                parameters.push(SqlValue::from(group_id.to_string()));
            }
            None => {}
        }
        let where_clause = format!("WHERE {}", clauses.join(" AND "));
        parameters.push(SqlValue::from(filters.limit));
        parameters.push(SqlValue::from(filters.offset));
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM {} {where_clause} \
             ORDER BY s.updated_at DESC, s.source, s.session_id LIMIT ? OFFSET ?",
            Self::SESSIONS_OVERLAY_COLUMNS,
            Self::SESSIONS_FROM,
        ))?;
        let rows = statement.query_map(params_from_iter(parameters.iter()), row_to_record_with_overlay)?;
        rows.collect()
    }

    pub fn get_session(
        &self,
        source: &str,
        session_id: &str,
    ) -> Result<Option<ActivitySession>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM {} WHERE s.source=? AND s.session_id=?",
            Self::SESSIONS_OVERLAY_COLUMNS,
            Self::SESSIONS_FROM,
        ))?;
        let mut rows = statement.query_map(
            params_from_iter([SqlValue::from(source.to_string()), SqlValue::from(session_id.to_string())]),
            row_to_record_with_overlay,
        )?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn get_fingerprint(&self, source: &str) -> Result<Option<String>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT fingerprint FROM adapter_state WHERE source=?",
        )?;
        let mut rows = statement.query_map([source], |row| row.get::<_, Option<String>>(0))?;
        match rows.next() {
            Some(row) => Ok(row?),
            None => Ok(None),
        }
    }

    /// store.content_state：返回 (locator_mtime_ns, locator_size, adapter_version, truncated)。
    #[allow(clippy::type_complexity)]
    pub fn content_state(
        &self,
        source: &str,
        session_id: &str,
    ) -> Result<Option<(i64, i64, i64, bool)>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT locator_mtime_ns, locator_size, adapter_version, truncated \
             FROM content_state WHERE source=? AND session_id=?",
        )?;
        let mut rows = statement.query_map(
            params_from_iter([SqlValue::from(source.to_string()), SqlValue::from(session_id.to_string())]),
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)? != 0,
                ))
            },
        )?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    /// store.index_content：delete-then-insert 正文 + FTS，并刷新 content_state。
    pub fn index_content(
        &self,
        source: &str,
        session_id: &str,
        locator: &str,
        locator_mtime_ns: i64,
        locator_size: i64,
        adapter_version: i64,
        messages: &[ConversationMessage],
        truncated: bool,
        indexed_at: &str,
    ) -> Result<(), rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM content_messages WHERE source=? AND session_id=?",
            params_from_iter([SqlValue::from(source.to_string()), SqlValue::from(session_id.to_string())]),
        )?;
        transaction.execute(
            "DELETE FROM message_fts WHERE source=? AND session_id=?",
            params_from_iter([SqlValue::from(source.to_string()), SqlValue::from(session_id.to_string())]),
        )?;
        {
            let mut insert_messages = transaction.prepare(
                "INSERT INTO content_messages (source, session_id, seq, role, text, timestamp, kind) \
                 VALUES (?,?,?,?,?,?,?)",
            )?;
            for (seq, message) in messages.iter().enumerate() {
                insert_messages.execute(params_from_iter([
                    SqlValue::from(source.to_string()),
                    SqlValue::from(session_id.to_string()),
                    SqlValue::from(seq as i64),
                    SqlValue::from(message.role.clone()),
                    SqlValue::from(message.text.clone()),
                    SqlValue::from(message.timestamp.clone()),
                    SqlValue::from(message.kind.clone()),
                ]))?;
            }
        }
        if self.fts_available {
            let mut insert_fts = transaction.prepare(
                "INSERT INTO message_fts (text, source, session_id, seq) VALUES (?,?,?,?)",
            )?;
            for (seq, message) in messages.iter().enumerate() {
                insert_fts.execute(params_from_iter([
                    SqlValue::from(message.text.clone()),
                    SqlValue::from(source.to_string()),
                    SqlValue::from(session_id.to_string()),
                    SqlValue::from(seq as i64),
                ]))?;
            }
        }
        transaction.execute(
            "INSERT INTO content_state (source, session_id, locator, locator_mtime_ns, \
             locator_size, adapter_version, truncated, indexed_at) VALUES (?,?,?,?,?,?,?,?) \
             ON CONFLICT(source, session_id) DO UPDATE SET locator=excluded.locator, \
             locator_mtime_ns=excluded.locator_mtime_ns, locator_size=excluded.locator_size, \
             adapter_version=excluded.adapter_version, truncated=excluded.truncated, \
             indexed_at=excluded.indexed_at",
            params_from_iter([
                SqlValue::from(source.to_string()),
                SqlValue::from(session_id.to_string()),
                SqlValue::from(locator.to_string()),
                SqlValue::from(locator_mtime_ns),
                SqlValue::from(locator_size),
                SqlValue::from(adapter_version),
                SqlValue::from(if truncated { 1_i64 } else { 0_i64 }),
                SqlValue::from(indexed_at.to_string()),
            ]),
        )?;
        transaction.commit()
    }

    pub fn list_messages(
        &self,
        source: &str,
        session_id: &str,
    ) -> Result<Vec<ConversationMessage>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT role, text, timestamp, kind FROM content_messages \
             WHERE source=? AND session_id=? ORDER BY seq",
        )?;
        let rows = statement.query_map(
            params_from_iter([SqlValue::from(source.to_string()), SqlValue::from(session_id.to_string())]),
            |row| {
                Ok(ConversationMessage {
                    role: row.get(0)?,
                    text: row.get(1)?,
                    timestamp: row.get(2)?,
                    kind: row.get(3)?,
                })
            },
        )?;
        rows.collect()
    }

    /// store.search_content：FTS5（token 逐个加引号 AND 连接 + snippet），异常/缺失退 LIKE。
    pub fn search_content(&self, query: &str, limit: i64) -> Result<Vec<SearchHit>, rusqlite::Error> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let connection = self.connection.lock().unwrap();
        if self.fts_available {
            let fts_query = query
                .split_whitespace()
                .map(|token| format!("\"{}\"", token.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(" AND ");
            let Ok(mut statement) = connection.prepare(
                "SELECT message_fts.source, message_fts.session_id, message_fts.seq, message_fts.role, \
                 snippet(message_fts, 0, '<mark>', '</mark>', '…', 16) \
                 FROM message_fts \
                 JOIN sessions s ON s.source = message_fts.source AND s.session_id = message_fts.session_id \
                 LEFT JOIN session_overlays o ON o.source = s.source AND o.session_id = s.session_id \
                 WHERE message_fts MATCH ? AND COALESCE(o.hidden, 0) = 0 \
                 ORDER BY rank LIMIT ?",
            ) else {
                return search_content_like(&connection, query, limit);
            };
            let mapped = statement.query_map(
                params_from_iter([SqlValue::from(fts_query), SqlValue::from(limit)]),
                |row| {
                    Ok(SearchHit {
                        source: row.get(0)?,
                        session_id: row.get(1)?,
                        seq: row.get(2)?,
                        role: row.get(3)?,
                        snippet: row.get(4)?,
                    })
                },
            );
            if let Ok(rows) = mapped {
                let hits: Result<Vec<_>, _> = rows.collect();
                if let Ok(hits) = hits {
                    return Ok(hits);
                }
            }
            // 语法/引擎异常时退回 LIKE（对齐 Python 的 except OperationalError）
        }
        search_content_like(&connection, query, limit)
    }

    /// store.list_workdir_sessions：某工作目录下各 agent 的历史会话。
    pub fn list_workdir_sessions(
        &self,
        workdir: &str,
        normalized: &str,
        limit: i64,
    ) -> Result<Vec<serde_json::Value>, rusqlite::Error> {
        let _ = workdir;
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT source, session_id, title, updated_at, source_missing \
             FROM sessions WHERE workdir_normalized=? \
             ORDER BY updated_at DESC LIMIT ?",
        )?;
        let rows = statement.query_map(
            params_from_iter([SqlValue::from(normalized.to_string()), SqlValue::from(limit)]),
            |row| {
                Ok(serde_json::json!({
                    "source": row.get::<_, String>(0)?,
                    "session_id": row.get::<_, String>(1)?,
                    "title": row.get::<_, Option<String>>(2)?,
                    "updated_at": row.get::<_, String>(3)?,
                    "source_missing": row.get::<_, i64>(4)? != 0,
                }))
            },
        )?;
        rows.collect()
    }

    /// store.list_recent_workdirs：最近活动过的项目目录。
    pub fn list_recent_workdirs(&self, limit: i64) -> Result<Vec<serde_json::Value>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT workdir, MAX(updated_at) AS last_at FROM sessions \
             GROUP BY workdir_normalized ORDER BY last_at DESC LIMIT ?",
        )?;
        let rows = statement.query_map([limit], |row| {
            Ok(serde_json::json!({
                "workdir": row.get::<_, String>(0)?,
                "last_at": row.get::<_, String>(1)?,
            }))
        })?;
        rows.collect()
    }

    /// 最近一次扫描时间（/api/status 的 last_scanned_at）。
    #[allow(dead_code)]
    pub fn last_scanned_at(&self) -> Result<Option<String>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection
            .prepare("SELECT MAX(last_scanned_at) FROM adapter_state")?;
        let mut rows = statement.query_map([], |row| row.get::<_, Option<String>>(0))?;
        match rows.next() {
            Some(row) => Ok(row?),
            None => Ok(None),
        }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.path_value.clone()
    }

    pub fn session_count(&self) -> Result<i64, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(&format!(
            "SELECT COUNT(*) FROM {} WHERE COALESCE(o.hidden, 0) = 0",
            Self::SESSIONS_FROM,
        ))?;
        statement.query_row([], |row| row.get(0))
    }

    /// 各适配器最近扫描状态（/api/status sources；M1-4 由 scanner 充实）。
    #[allow(dead_code)]
    pub fn adapter_statuses(&self) -> Result<Vec<crate::models::AdapterStatus>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT source, last_scanned_at FROM adapter_state ORDER BY source",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(crate::models::AdapterStatus {
                source: row.get(0)?,
                kind: "ok".to_string(),
                message: String::new(),
                record_count: 0,
                error_count: 0,
                last_scanned_at: row.get(1)?,
            })
        })?;
        rows.collect()
    }

    // ---- 会话覆盖层（改名/隐藏/分组；独立于 replace_source 的重扫全列覆盖） ----

    /// 单字段覆盖 upsert：只动本字段 + updated_at，保留其他覆盖字段。
    /// `column` 仅由下方三个方法的字面量传入，无注入面。
    fn upsert_overlay_field(
        &self,
        source: &str,
        session_id: &str,
        column: &str,
        value: SqlValue,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            &format!(
                "INSERT INTO session_overlays (source, session_id, {column}, updated_at) \
                 VALUES (?,?,?,?) \
                 ON CONFLICT(source, session_id) DO UPDATE SET \
                 {column}=excluded.{column}, updated_at=excluded.updated_at"
            ),
            params_from_iter([
                SqlValue::from(source.to_string()),
                SqlValue::from(session_id.to_string()),
                value,
                SqlValue::from(utc_now()),
            ]),
        )?;
        Ok(())
    }

    /// 用户改名：title 覆盖适配器派生标题（list/get 经 COALESCE 应用）。
    pub fn rename_session(&self, source: &str, session_id: &str, title: &str) -> Result<(), rusqlite::Error> {
        self.upsert_overlay_field(source, session_id, "title_override", SqlValue::from(title.to_string()))
    }

    /// 隐藏/恢复会话（删除=隐藏；源文件不动，重扫不复活）。
    pub fn set_session_hidden(&self, source: &str, session_id: &str, hidden: bool) -> Result<(), rusqlite::Error> {
        self.upsert_overlay_field(
            source,
            session_id,
            "hidden",
            SqlValue::from(if hidden { 1_i64 } else { 0_i64 }),
        )
    }

    /// 分配分组（group_id=None 回到未分组）。
    pub fn assign_session_group(
        &self,
        source: &str,
        session_id: &str,
        group_id: Option<&str>,
    ) -> Result<(), rusqlite::Error> {
        self.upsert_overlay_field(
            source,
            session_id,
            "group_id",
            SqlValue::from(group_id.map(str::to_string)),
        )
    }

    /// 分组是否存在（assign 校验用）。
    pub fn group_exists(&self, group_id: &str) -> Result<bool, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare("SELECT 1 FROM session_groups WHERE id=?")?;
        let mut rows = statement.query_map(params_from_iter([SqlValue::from(group_id.to_string())]), |row| {
            row.get::<_, i64>(0)
        })?;
        Ok(rows.next().is_some())
    }

    pub fn create_group(&self, name: &str) -> Result<crate::models::SessionGroup, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let group = crate::models::SessionGroup {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            created_at: utc_now(),
            count: 0,
        };
        connection.execute(
            "INSERT INTO session_groups (id, name, created_at) VALUES (?,?,?)",
            params_from_iter([
                SqlValue::from(group.id.clone()),
                SqlValue::from(group.name.clone()),
                SqlValue::from(group.created_at.clone()),
            ]),
        )?;
        Ok(group)
    }

    /// 分组列表（按创建顺序）；count 只计可见成员（隐藏会话不计入）。
    pub fn list_groups(&self) -> Result<Vec<crate::models::SessionGroup>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT g.id, g.name, g.created_at, COUNT(o.session_id) \
             FROM session_groups g \
             LEFT JOIN session_overlays o ON o.group_id = g.id AND COALESCE(o.hidden, 0) = 0 \
             GROUP BY g.id, g.name, g.created_at \
             ORDER BY g.created_at, g.name",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(crate::models::SessionGroup {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
                count: row.get(3)?,
            })
        })?;
        rows.collect()
    }

    const PROJECT_META_COLUMNS: &'static str =
        "root_path, name, pinned, archived, default_source, manual, created_at, updated_at, hidden";

    fn project_meta_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<crate::projects::ProjectMeta> {
        Ok(crate::projects::ProjectMeta {
            root_path: row.get(0)?,
            name: row.get(1)?,
            pinned: row.get::<_, i64>(2)? != 0,
            archived: row.get::<_, i64>(3)? != 0,
            default_source: row.get(4)?,
            manual: row.get::<_, i64>(5)? != 0,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            hidden: row.get::<_, i64>(8)? != 0,
        })
    }

    pub fn list_project_meta(&self) -> Result<Vec<crate::projects::ProjectMeta>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM projects ORDER BY created_at, root_path",
            Self::PROJECT_META_COLUMNS
        ))?;
        let rows = statement.query_map([], Self::project_meta_from_row)?;
        rows.collect()
    }

    pub fn get_project_meta(
        &self,
        root_path: &str,
    ) -> Result<Option<crate::projects::ProjectMeta>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM projects WHERE root_path = ?",
            Self::PROJECT_META_COLUMNS
        ))?;
        let mut rows = statement.query_map([root_path], Self::project_meta_from_row)?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn upsert_project_meta(
        &self,
        meta: &crate::projects::ProjectMeta,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "INSERT INTO projects (root_path, name, pinned, archived, default_source, manual, created_at, updated_at, hidden) \
             VALUES (?,?,?,?,?,?,?,?,?) \
             ON CONFLICT(root_path) DO UPDATE SET \
             name=excluded.name, pinned=excluded.pinned, archived=excluded.archived, \
             default_source=excluded.default_source, manual=excluded.manual, updated_at=excluded.updated_at, \
             hidden=excluded.hidden",
            params_from_iter([
                SqlValue::from(meta.root_path.clone()),
                SqlValue::from(meta.name.clone()),
                SqlValue::from(if meta.pinned { 1_i64 } else { 0_i64 }),
                SqlValue::from(if meta.archived { 1_i64 } else { 0_i64 }),
                SqlValue::from(meta.default_source.clone()),
                SqlValue::from(if meta.manual { 1_i64 } else { 0_i64 }),
                SqlValue::from(meta.created_at.clone()),
                SqlValue::from(meta.updated_at.clone()),
                SqlValue::from(if meta.hidden { 1_i64 } else { 0_i64 }),
            ]),
        )?;
        Ok(())
    }

    pub fn list_thread_workdir_map(
        &self,
    ) -> Result<std::collections::HashMap<String, String>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare("SELECT id, workdir FROM chat_threads")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.collect()
    }

    pub fn list_workdir_session_stats(
        &self,
    ) -> Result<Vec<(String, i64, String)>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT s.workdir_normalized, COUNT(*), COALESCE(MAX(s.updated_at), '') \
             FROM sessions s \
             LEFT JOIN session_overlays o ON o.source = s.source AND o.session_id = s.session_id \
             WHERE COALESCE(o.hidden, 0) = 0 AND COALESCE(s.workdir_normalized, '') != '' \
             AND NOT EXISTS (SELECT 1 FROM chat_threads ct WHERE COALESCE(ct.hidden, 0) = 0 \
                 AND ct.source = s.source AND ( \
                 (ct.acp_session_id IS NOT NULL AND ct.acp_session_id != '' AND ct.acp_session_id = s.session_id) OR \
                 (ct.session_ref IS NOT NULL AND ct.session_ref != '' AND ct.session_ref = s.session_id))) \
             GROUP BY s.workdir_normalized",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?;
        rows.collect()
    }

    pub fn list_pending_approvals_for_threads(
        &self,
        thread_ids: &[String],
    ) -> Result<Vec<Value>, rusqlite::Error> {
        if thread_ids.is_empty() {
            return Ok(Vec::new());
        }
        let connection = self.connection.lock().unwrap();
        let mut all: Vec<Value> = Vec::new();
        for chunk in thread_ids.chunks(500) {
            let placeholders = vec!["?"; chunk.len()].join(",");
            let mut statement = connection.prepare(&format!(
                "SELECT id, thread_id, title, kind, options_json, detail_json, created_at \
                 FROM chat_approvals WHERE status='pending' AND thread_id IN ({placeholders})"
            ))?;
            let params = chunk.iter().map(|id| SqlValue::from(id.clone()));
            let rows = statement.query_map(params_from_iter(params), |row| {
                let options_json: String = row.get(4)?;
                let detail_json: Option<String> = row.get(5)?;
                Ok(serde_json::json!({
                    "id": row.get::<_, String>(0)?,
                    "thread_id": row.get::<_, String>(1)?,
                    "title": row.get::<_, String>(2)?,
                    "kind": row.get::<_, Option<String>>(3)?,
                    "options": serde_json::from_str::<Value>(&options_json).unwrap_or(Value::Null),
                    "detail": detail_json
                        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                        .unwrap_or(Value::Null),
                    "created_at": row.get::<_, String>(6)?,
                }))
            })?;
            for row in rows {
                all.push(row?);
            }
        }
        all.sort_by(|a, b| {
            let ca = a["created_at"].as_str().unwrap_or("");
            let cb = b["created_at"].as_str().unwrap_or("");
            ca.cmp(cb).then_with(|| a["id"].as_str().cmp(&b["id"].as_str()))
        });
        Ok(all)
    }

    /// 删除线程及其全部消息/审批（应用自有数据，物理删除）；返回删除行数（0=不存在）。
    /// 线程软隐藏/恢复；返回受影响行数（0 = 线程不存在）。
    pub fn set_thread_hidden(&self, thread_id: &str, hidden: bool) -> Result<usize, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_threads SET hidden=? WHERE id=?",
            params_from_iter([
                SqlValue::from(if hidden { 1_i64 } else { 0_i64 }),
                SqlValue::from(thread_id.to_string()),
            ]),
        )
    }

    /// 线程置顶/取消置顶（P1-3）；返回受影响行数（0 = 线程不存在）。
    /// 置顶是"标记"不是搬家：线程仍留在原项目位置，左栏另设「置顶对话」分区汇总。
    pub fn set_thread_pinned(&self, thread_id: &str, pinned: bool) -> Result<usize, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_threads SET pinned=? WHERE id=?",
            params_from_iter([
                SqlValue::from(if pinned { 1_i64 } else { 0_i64 }),
                SqlValue::from(thread_id.to_string()),
            ]),
        )
    }

    /// 设置/清除线程 emoji（P1-3，装饰性标记）；None 或空白表示清除。
    pub fn set_thread_emoji(
        &self,
        thread_id: &str,
        emoji: Option<&str>,
    ) -> Result<usize, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let value = emoji
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_string());
        connection.execute(
            "UPDATE chat_threads SET emoji=? WHERE id=?",
            params_from_iter([
                SqlValue::from(value),
                SqlValue::from(thread_id.to_string()),
            ]),
        )
    }

    /// 可见线程总数（分页 total 用；不含已隐藏线程）。
    pub fn count_visible_threads(&self) -> Result<i64, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.query_row(
            "SELECT COUNT(*) FROM chat_threads WHERE COALESCE(hidden, 0) = 0",
            [],
            |row| row.get(0),
        )
    }

    /// 只列隐藏线程（侧栏「已隐藏对话」恢复面板用）。
    pub fn list_hidden_threads(
        &self,
        limit: i64,
    ) -> Result<Vec<crate::models::ChatThread>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM chat_threads WHERE COALESCE(hidden, 0) = 1 \
             ORDER BY updated_at DESC LIMIT ?",
            Self::THREAD_COLUMNS
        ))?;
        let rows = statement.query_map([limit], Self::thread_from_row)?;
        rows.collect()
    }

    /// 清理历史版本误把 usage_update / available_commands_update 落成的纯空助手行
    /// （text/thinking 为空、blocks 为空且无附件）；不动系统消息或带内容的消息。
    pub fn cleanup_empty_assistant_messages(&self) -> Result<usize, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "DELETE FROM chat_messages WHERE role='assistant'              AND TRIM(COALESCE(text,''))='' AND TRIM(COALESCE(thinking,''))=''              AND (blocks_json IS NULL OR TRIM(blocks_json) IN ('', '[]'))              AND (attachments_json IS NULL OR TRIM(attachments_json) IN ('', '[]'))",
            [],
        )
    }

    pub fn delete_thread(&self, thread_id: &str) -> Result<usize, rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM chat_messages WHERE thread_id=?",
            params_from_iter([SqlValue::from(thread_id.to_string())]),
        )?;
        transaction.execute(
            "DELETE FROM chat_approvals WHERE thread_id=?",
            params_from_iter([SqlValue::from(thread_id.to_string())]),
        )?;
        let deleted = transaction.execute(
            "DELETE FROM chat_threads WHERE id=?",
            params_from_iter([SqlValue::from(thread_id.to_string())]),
        )?;
        transaction.commit()?;
        Ok(deleted)
    }

    /// 分组重命名；返回受影响行数（0 = 组不存在）。
    pub fn rename_group(&self, group_id: &str, name: &str) -> Result<usize, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE session_groups SET name=? WHERE id=?",
            params_from_iter([SqlValue::from(name.to_string()), SqlValue::from(group_id.to_string())]),
        )
    }

    /// 删除分组：成员回到未分组，再删组；返回删除行数（0 = 组不存在）。
    pub fn delete_group(&self, group_id: &str) -> Result<usize, rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        transaction.execute(
            "UPDATE session_overlays SET group_id=NULL, updated_at=? WHERE group_id=?",
            params_from_iter([SqlValue::from(utc_now()), SqlValue::from(group_id.to_string())]),
        )?;
        let deleted = transaction.execute(
            "DELETE FROM session_groups WHERE id=?",
            params_from_iter([SqlValue::from(group_id.to_string())]),
        )?;
        transaction.commit()?;
        Ok(deleted)
    }

    // ---- 应用内聊天线程（chat.py / server 的持久化面） ----

    const THREAD_COLUMNS: &'static str = "id, source, title, workdir, created_at, updated_at, \
         session_ref, mode, model, thinking, acp_session_id, settings_json, parent_ref, overlay_ref, \
         pinned, emoji, last_read_timeline_seq, last_turn_outcome";

    fn thread_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<crate::models::ChatThread> {
        let settings_json: Option<String> = row.get(11)?;
        let config: serde_json::Map<String, Value> = match &settings_json {
            Some(raw) => serde_json::from_str(raw).unwrap_or_default(),
            None => Default::default(),
        };
        Ok(crate::models::ChatThread {
            id: row.get(0)?,
            source: row.get(1)?,
            title: row.get(2)?,
            workdir: row.get(3)?,
            created_at: row.get(4)?,
            updated_at: row.get(5)?,
            session_ref: row.get(6)?,
            mode: row.get(7)?,
            model: row.get(8)?,
            thinking: row.get(9)?,
            acp_session_id: row
                .get::<_, Option<String>>(10)?
                .filter(|id| !id.trim().is_empty()),
            config,
            parent_ref: row.get(12)?,
            overlay_ref: row.get::<_, Option<String>>(13)?.unwrap_or_default(),
            pinned: row.get::<_, i64>(14)? != 0,
            emoji: row.get::<_, Option<String>>(15)?.filter(|e| !e.trim().is_empty()),
            last_read_timeline_seq: row.get(16)?,
            last_turn_outcome: row.get(17)?,
        })
    }

    /// store.create_thread
    pub fn create_thread(
        &self,
        thread: &crate::models::ChatThread,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "INSERT INTO chat_threads (id, source, title, workdir, created_at, updated_at, \
             session_ref, mode, model, thinking, acp_session_id, settings_json, parent_ref, overlay_ref) \
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            params_from_iter([
                SqlValue::from(thread.id.clone()),
                SqlValue::from(thread.source.clone()),
                SqlValue::from(thread.title.clone()),
                SqlValue::from(thread.workdir.clone()),
                SqlValue::from(thread.created_at.clone()),
                SqlValue::from(thread.updated_at.clone()),
                SqlValue::from(thread.session_ref.clone()),
                SqlValue::from(thread.mode.clone()),
                SqlValue::from(thread.model.clone()),
                SqlValue::from(thread.thinking.clone()),
                SqlValue::from(thread.acp_session_id.clone()),
                SqlValue::from(if thread.config.is_empty() {
                    None
                } else {
                    Some(serde_json::to_string(&thread.config).unwrap_or_default())
                }),
                SqlValue::from(thread.parent_ref.clone()),
                SqlValue::from(if thread.overlay_ref.is_empty() {
                    None
                } else {
                    Some(thread.overlay_ref.clone())
                }),
            ]),
        )?;
        Ok(())
    }

    /// store.list_threads
    /// 排序：置顶优先（pinned DESC），组内仍按最近活动（updated_at DESC）。
    pub fn list_threads(
        &self,
        limit: i64,
    ) -> Result<Vec<crate::models::ChatThread>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM chat_threads WHERE COALESCE(hidden, 0) = 0 \
             ORDER BY pinned DESC, updated_at DESC LIMIT ?",
            Self::THREAD_COLUMNS
        ))?;
        let rows = statement.query_map([limit], Self::thread_from_row)?;
        rows.collect()
    }

    /// store.get_thread
    pub fn get_thread(
        &self,
        thread_id: &str,
    ) -> Result<Option<crate::models::ChatThread>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM chat_threads WHERE id=?",
            Self::THREAD_COLUMNS
        ))?;
        let mut rows = statement.query_map([thread_id], Self::thread_from_row)?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    /// store.append_chat_message；返回消息 id（cursor.lastrowid）。
    pub fn max_timeline_seq(&self, thread_id: &str) -> Result<i64, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.query_row("SELECT COALESCE(MAX(timeline_seq),0) FROM chat_messages WHERE thread_id=?", [thread_id], |r| r.get(0))
    }

    pub fn has_unread_assistant_text(&self, thread_id: &str, after_seq: i64) -> Result<bool, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let exists: i64 = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM chat_messages WHERE thread_id=? AND role='assistant' AND TRIM(COALESCE(text,'')) <> '' AND timeline_seq > ?)",
            rusqlite::params![thread_id, after_seq], |r| r.get(0),
        )?;
        Ok(exists != 0)
    }

    pub fn mark_thread_read(&self, thread_id: &str, up_to_seq: Option<i64>) -> Result<(i64, bool), rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let tx = connection.transaction()?;
        let current: i64 = tx.query_row("SELECT COALESCE(last_read_timeline_seq,0) FROM chat_threads WHERE id=?", [thread_id], |r| r.get(0))?;
        let target = match up_to_seq {
            Some(n) => n.max(0),
            None => tx.query_row("SELECT COALESCE(MAX(timeline_seq),0) FROM chat_messages WHERE thread_id=?", [thread_id], |r| r.get(0))?,
        };
        let cursor = current.max(target);
        tx.execute("UPDATE chat_threads SET last_read_timeline_seq=? WHERE id=?", rusqlite::params![cursor, thread_id])?;
        tx.commit()?;
        drop(connection);
        let unread = self.has_unread_assistant_text(thread_id, cursor)?;
        Ok((cursor, unread))
    }

    pub fn set_thread_turn_outcome(&self, thread_id: &str, outcome: &str) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute("UPDATE chat_threads SET last_turn_outcome=? WHERE id=?", rusqlite::params![outcome, thread_id])?;
        Ok(())
    }

    pub fn set_conversation_hidden(
        &self,
        thread_id: Option<&str>,
        native_key: Option<(&str, &str)>,
        hidden: bool,
    ) -> Result<(), rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        if let Some(id) = thread_id {
            transaction.execute("UPDATE chat_threads SET hidden=? WHERE id=?", rusqlite::params![hidden, id])?;
        }
        if let Some((source, session_id)) = native_key {
            transaction.execute(
                "INSERT INTO session_overlays (source, session_id, title_override, hidden, group_id, updated_at) \
                 VALUES (?, ?, NULL, ?, NULL, ?) ON CONFLICT(source, session_id) DO UPDATE SET hidden=excluded.hidden, updated_at=excluded.updated_at",
                rusqlite::params![source, session_id, hidden, utc_now()],
            )?;
        }
        transaction.commit()
    }

    pub fn rename_conversation(
        &self,
        thread_id: Option<&str>,
        native_key: Option<(&str, &str)>,
        title: &str,
        now: &str,
    ) -> Result<(), rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        if let Some(id) = thread_id {
            transaction.execute("UPDATE chat_threads SET title=?, updated_at=? WHERE id=?", rusqlite::params![title, now, id])?;
        }
        if let Some((source, session_id)) = native_key {
            transaction.execute(
                "INSERT INTO session_overlays (source, session_id, title_override, hidden, group_id, updated_at) \
                 VALUES (?, ?, ?, 0, NULL, ?) ON CONFLICT(source, session_id) DO UPDATE SET title_override=excluded.title_override, updated_at=excluded.updated_at",
                rusqlite::params![source, session_id, title, now],
            )?;
        }
        transaction.commit()
    }

    pub fn append_chat_message(
        &self,
        thread_id: &str,
        role: &str,
        text: &str,
        created_at: &str,
        attachments: Option<&Value>,
        thinking: &str,
        blocks: Option<&Value>,
    ) -> Result<i64, rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        let seq = next_timeline_seq_tx(&transaction)?;
        transaction.execute(
            "INSERT INTO chat_messages (thread_id, role, text, created_at, attachments_json, thinking, blocks_json, timeline_seq, segment_closed) \
             VALUES (?,?,?,?,?,?,?,?,1)",
            params_from_iter([
                SqlValue::from(thread_id.to_string()), SqlValue::from(role.to_string()), SqlValue::from(text.to_string()),
                SqlValue::from(created_at.to_string()),
                SqlValue::from(attachments.filter(|v| !v.is_null()).map(|v| serde_json::to_string(v).unwrap_or_default())),
                SqlValue::from(if thinking.is_empty() { None } else { Some(thinking.to_string()) }),
                SqlValue::from(blocks.filter(|v| !v.is_null()).map(|v| serde_json::to_string(v).unwrap_or_default())),
                SqlValue::from(seq),
            ]),
        )?;
        let message_id = transaction.last_insert_rowid();
        transaction.execute("UPDATE chat_threads SET updated_at=? WHERE id=?", rusqlite::params![created_at, thread_id])?;
        transaction.commit()?;
        Ok(message_id)
    }

    pub fn append_steer_message(
        &self,
        thread_id: &str,
        text: &str,
        created_at: &str,
        attachments: Option<&Value>,
    ) -> Result<i64, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "INSERT INTO chat_messages (thread_id, role, text, created_at, attachments_json, thinking, timeline_seq, segment_closed, steer_kind, steer_state) \
             VALUES (?, 'user', ?, ?, ?, '', NULL, 1, 'queue_turn', 'queued')",
            params_from_iter([
                SqlValue::from(thread_id.to_string()), SqlValue::from(text.to_string()), SqlValue::from(created_at.to_string()),
                SqlValue::from(attachments.filter(|v| !v.is_null()).map(|v| serde_json::to_string(v).unwrap_or_default())),
            ]),
        )?;
        Ok(connection.last_insert_rowid())
    }

    pub fn append_segment_message(
        &self,
        thread_id: &str,
        turn_id: &str,
        text: &str,
        created_at: &str,
        thinking: &str,
        blocks: Option<&Value>,
        closed: bool,
    ) -> Result<(i64, i64), rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        let seq = next_timeline_seq_tx(&transaction)?;
        transaction.execute(
            "INSERT INTO chat_messages (thread_id, role, text, created_at, thinking, blocks_json, timeline_seq, turn_id, segment_closed) \
             VALUES (?, 'assistant', ?, ?, ?, ?, ?, ?, ?)",
            params_from_iter([
                SqlValue::from(thread_id.to_string()), SqlValue::from(text.to_string()), SqlValue::from(created_at.to_string()),
                SqlValue::from(if thinking.is_empty() { None } else { Some(thinking.to_string()) }),
                SqlValue::from(blocks.filter(|v| !v.is_null()).map(|v| serde_json::to_string(v).unwrap_or_default())),
                SqlValue::from(seq), SqlValue::from(turn_id.to_string()), SqlValue::from(closed),
            ]),
        )?;
        let id = transaction.last_insert_rowid();
        transaction.commit()?;
        Ok((id, seq))
    }

    pub fn place_message_in_timeline(&self, message_id: i64) -> Result<(i64, bool), rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        let result = place_one_tx(&transaction, message_id)?;
        transaction.commit()?;
        Ok(result)
    }

    pub fn place_messages_in_timeline(&self, message_ids: &[i64]) -> Result<(), rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        for id in message_ids { place_one_tx(&transaction, *id)?; }
        transaction.commit()
    }

    pub fn place_steer_and_close_segment(
        &self,
        steer_message_id: i64,
        open_segment_id: Option<i64>,
    ) -> Result<Option<i64>, rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        let (seq, newly) = place_one_tx(&transaction, steer_message_id)?;
        if !newly { transaction.commit()?; return Ok(None); }
        if let Some(segment_id) = open_segment_id {
            transaction.execute("UPDATE chat_messages SET segment_closed=1 WHERE id=?", [segment_id])?;
        }
        transaction.commit()?;
        Ok(Some(seq))
    }

    pub fn finalize_chat_segment(
        &self,
        message_id: i64,
        text: &str,
        thinking: &str,
        blocks: Option<&Value>,
        duration_ms: i64,
        closed: bool,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_messages SET text=?, thinking=?, blocks_json=?, duration_ms=?, segment_closed=? WHERE id=?",
            params_from_iter([
                SqlValue::from(text.to_string()),
                SqlValue::from(if thinking.is_empty() { None } else { Some(thinking.to_string()) }),
                SqlValue::from(blocks.filter(|v| !v.is_null()).map(|v| serde_json::to_string(v).unwrap_or_default())),
                SqlValue::from(duration_ms), SqlValue::from(closed), SqlValue::from(message_id),
            ]),
        )?;
        Ok(())
    }

    pub fn get_chat_message(&self, message_id: i64) -> Result<Option<crate::models::ChatMessage>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut stmt = connection.prepare(&format!("SELECT {CHAT_MESSAGE_COLS} FROM chat_messages WHERE id=?"))?;
        let mut rows = stmt.query_map([message_id], chat_message_from_row)?;
        match rows.next() { Some(row) => Ok(Some(row?)), None => Ok(None) }
    }

    /// 回合内增量 checkpoint：原地更新该回合 assistant 行的内容
    /// （应用中途退出最多丢最近一个 checkpoint 周期的内容）。
    pub fn update_chat_message_content(
        &self,
        message_id: i64,
        text: &str,
        thinking: &str,
        blocks: Option<&Value>,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_messages SET text=?, thinking=?, blocks_json=? WHERE id=?",
            params_from_iter([
                SqlValue::from(text.to_string()),
                SqlValue::from(if thinking.is_empty() { None } else { Some(thinking.to_string()) }),
                SqlValue::from(blocks
                    .filter(|value| !value.is_null())
                    .map(|value| serde_json::to_string(value).unwrap_or_default())),
                SqlValue::from(message_id),
            ]),
        )?;
        Ok(())
    }

    /// 写插话标记：kind=投递方式（queue_turn/native_steer/native_prompt）、
    /// state=当前状态（queued/sending/consumed/dispatched）、consumed_at=送达时刻。
    ///
    /// 插话行在 send_steer 时先落库（此时 state=queued），随后随投递路径变化更新；
    /// 被 agent 消费时写 consumed + consumed_at。撤回路径整行删除，无需清理。
    ///
    /// kind 传 None 表示「沿用已有值」（COALESCE）——消费时只改状态与时刻，
    /// 不覆盖投递方式（投递方式在入队时已定，回退路径才改写）。
    pub fn set_message_steer(
        &self,
        message_id: i64,
        kind: Option<&str>,
        state: &str,
        consumed_at: Option<&str>,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_messages \
             SET steer_kind=COALESCE(?, steer_kind), steer_state=?, \
             steer_consumed_at=COALESCE(?, steer_consumed_at) \
             WHERE id=?",
            params_from_iter([
                SqlValue::from(kind.map(|value| value.to_string())),
                SqlValue::from(state.to_string()),
                SqlValue::from(consumed_at.map(|value| value.to_string())),
                SqlValue::from(message_id),
            ]),
        )?;
        Ok(())
    }

    /// store.thread_messages：attachments/blocks_json 反序列化为 JSON。
    /// 重启恢复用：仍处于本地排队、尚未分配 timeline_seq 的插话行。
    pub fn list_queued_steer_messages(&self) -> Result<Vec<crate::models::ChatMessage>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let sql = format!(
            "SELECT {CHAT_MESSAGE_COLS} FROM chat_messages WHERE role='user' AND steer_kind IS NOT NULL \
             AND steer_state='queued' AND timeline_seq IS NULL ORDER BY id ASC"
        );
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map([], chat_message_from_row)?;
        rows.collect()
    }

    pub fn thread_messages(
        &self,
        thread_id: &str,
        limit: i64,
    ) -> Result<Vec<crate::models::ChatMessage>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let sql = format!(
            "SELECT {CHAT_MESSAGE_COLS} FROM chat_messages WHERE thread_id=? AND timeline_seq IS NOT NULL \
             AND (role <> 'assistant' OR TRIM(COALESCE(text,'')) <> '' OR (blocks_json IS NOT NULL AND TRIM(blocks_json) NOT IN ('','[]')) OR TRIM(COALESCE(thinking,'')) <> '') \
             ORDER BY timeline_seq ASC LIMIT ?"
        );
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(
            params_from_iter([SqlValue::from(thread_id.to_string()), SqlValue::from(limit)]),
            chat_message_from_row,
        )?;
        rows.collect()
    }

    /// 回合收束：覆盖内容并把 created_at 修正为结束时刻 + 落耗时
    /// （checkpoint 首写的 created_at 是中途时间，直接显示会误导）。
    #[allow(clippy::too_many_arguments)]
    pub fn finalize_chat_message(
        &self,
        message_id: i64,
        text: &str,
        thinking: &str,
        blocks: Option<&Value>,
        ended_at: &str,
        duration_ms: i64,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_messages SET text=?, thinking=?, blocks_json=?, created_at=?, duration_ms=? WHERE id=?",
            params_from_iter([
                SqlValue::from(text.to_string()),
                SqlValue::from(if thinking.is_empty() { None } else { Some(thinking.to_string()) }),
                SqlValue::from(blocks
                    .filter(|value| !value.is_null())
                    .map(|value| serde_json::to_string(value).unwrap_or_default())),
                SqlValue::from(ended_at.to_string()),
                SqlValue::from(duration_ms),
                SqlValue::from(message_id),
            ]),
        )?;
        Ok(())
    }

    /// store.set_thread_session_ref
    pub fn set_thread_session_ref(
        &self,
        thread_id: &str,
        session_ref: Option<&str>,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_threads SET session_ref=? WHERE id=?",
            params_from_iter([
                SqlValue::from(session_ref.map(String::from)),
                SqlValue::from(thread_id.to_string()),
            ]),
        )?;
        Ok(())
    }

    /// store.set_thread_acp_session
    pub fn set_thread_acp_session(
        &self,
        thread_id: &str,
        acp_session_id: Option<&str>,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_threads SET acp_session_id=? WHERE id=?",
            params_from_iter([
                SqlValue::from(
                    acp_session_id
                        .filter(|id| !id.trim().is_empty())
                        .map(String::from),
                ),
                SqlValue::from(thread_id.to_string()),
            ]),
        )?;
        Ok(())
    }

    /// store.rename_thread
    pub fn rename_thread(
        &self,
        thread_id: &str,
        title: &str,
        updated_at: &str,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_threads SET title=?, updated_at=? WHERE id=?",
            params_from_iter([
                SqlValue::from(title.to_string()),
                SqlValue::from(updated_at.to_string()),
                SqlValue::from(thread_id.to_string()),
            ]),
        )?;
        Ok(())
    }

    /// store.set_thread_source（换 Agent 继续）
    pub fn set_thread_source(&self, thread_id: &str, source: &str) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_threads SET source=? WHERE id=?",
            params_from_iter([
                SqlValue::from(source.to_string()),
                SqlValue::from(thread_id.to_string()),
            ]),
        )?;
        Ok(())
    }

    /// store.set_thread_overlay
    #[allow(dead_code)] // overlay M2-6 接入
    pub fn set_thread_overlay(
        &self,
        thread_id: &str,
        overlay_ref: Option<&str>,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_threads SET overlay_ref=? WHERE id=?",
            params_from_iter([
                SqlValue::from(overlay_ref.filter(|value| !value.is_empty()).map(String::from)),
                SqlValue::from(thread_id.to_string()),
            ]),
        )?;
        Ok(())
    }

    /// store.set_thread_settings：合并 settings_json 并同步 mode/model/thinking 列
    pub fn set_thread_settings(
        &self,
        thread_id: &str,
        values: &serde_json::Map<String, Value>,
    ) -> Result<(), rusqlite::Error> {
        if values.is_empty() {
            return Ok(());
        }
        let connection = self.connection.lock().unwrap();
        let merged: serde_json::Map<String, Value> = {
            let mut statement =
                connection.prepare("SELECT settings_json FROM chat_threads WHERE id=?")?;
            let stored: Option<Option<String>> = statement
                .query_row([thread_id], |row| row.get::<_, Option<String>>(0))
                .ok();
            let current: serde_json::Map<String, Value> = stored
                .flatten()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            let mut merged = current;
            for (key, value) in values {
                merged.insert(key.clone(), value.clone());
            }
            merged
        };
        let merged_text = serde_json::to_string(&merged).unwrap_or_default();
        let mut columns = vec!["settings_json=?".to_string()];
        let mut parameters: Vec<SqlValue> = vec![SqlValue::from(merged_text)];
        for key in ["mode", "model", "thinking"] {
            if let Some(value) = values.get(key).and_then(Value::as_str) {
                columns.push(format!("{key}=?"));
                parameters.push(SqlValue::from(if value.is_empty() {
                    None
                } else {
                    Some(value.to_string())
                }));
            }
        }
        parameters.push(SqlValue::from(thread_id.to_string()));
        connection.execute(
            &format!("UPDATE chat_threads SET {} WHERE id=?", columns.join(", ")),
            params_from_iter(parameters),
        )?;
        Ok(())
    }

    /// 删除单条消息（撤回插话队列用）：只删这一行，不动其后的消息。
    /// 与 delete_messages_from 的区别：后者是"回滚重问"，会连带清掉后续回答。
    pub fn delete_message(
        &self,
        thread_id: &str,
        message_id: i64,
        updated_at: &str,
    ) -> Result<usize, rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        let deleted = transaction.execute(
            "DELETE FROM chat_messages WHERE thread_id=? AND id=?",
            params_from_iter([
                SqlValue::from(thread_id.to_string()),
                SqlValue::from(message_id),
            ]),
        )?;
        transaction.execute(
            "UPDATE chat_threads SET updated_at=? WHERE id=?",
            params_from_iter([
                SqlValue::from(updated_at.to_string()),
                SqlValue::from(thread_id.to_string()),
            ]),
        )?;
        transaction.commit()?;
        Ok(deleted)
    }

    /// store.delete_messages_from：删除该消息及其后全部消息
    pub fn delete_messages_from(
        &self,
        thread_id: &str,
        message_id: i64,
        updated_at: &str,
    ) -> Result<usize, rusqlite::Error> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        let deleted = transaction.execute(
            "DELETE FROM chat_messages WHERE thread_id=? AND id>=?",
            params_from_iter([
                SqlValue::from(thread_id.to_string()),
                SqlValue::from(message_id),
            ]),
        )?;
        transaction.execute(
            "UPDATE chat_threads SET updated_at=? WHERE id=?",
            params_from_iter([
                SqlValue::from(updated_at.to_string()),
                SqlValue::from(thread_id.to_string()),
            ]),
        )?;
        transaction.commit()?;
        Ok(deleted)
    }

    /// store.create_approval
    pub fn create_approval(
        &self,
        approval_id: &str,
        thread_id: &str,
        title: &str,
        kind: &str,
        options_json: &str,
        detail_json: &str,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "INSERT INTO chat_approvals (id, thread_id, title, kind, options_json, \
             detail_json, status, created_at) VALUES (?,?,?,?,?,?,?,?)",
            params_from_iter([
                SqlValue::from(approval_id.to_string()),
                SqlValue::from(thread_id.to_string()),
                SqlValue::from(title.to_string()),
                SqlValue::from(kind.to_string()),
                SqlValue::from(options_json.to_string()),
                SqlValue::from(detail_json.to_string()),
                SqlValue::from("pending".to_string()),
                SqlValue::from(utc_now()),
            ]),
        )?;
        Ok(())
    }

    /// store.list_pending_approvals
    pub fn list_pending_approvals(
        &self,
        thread_id: &str,
    ) -> Result<Vec<Value>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT id, thread_id, title, kind, options_json, detail_json, created_at \
             FROM chat_approvals WHERE thread_id=? AND status='pending' ORDER BY created_at",
        )?;
        let rows = statement.query_map([thread_id], |row| {
            let options_json: String = row.get(4)?;
            let detail_json: Option<String> = row.get(5)?;
            Ok(serde_json::json!({
                "id": row.get::<_, String>(0)?,
                "thread_id": row.get::<_, String>(1)?,
                "title": row.get::<_, String>(2)?,
                "kind": row.get::<_, Option<String>>(3)?,
                "options": serde_json::from_str::<Value>(&options_json).unwrap_or(Value::Null),
                "detail": detail_json
                    .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                    .unwrap_or(Value::Null),
                "created_at": row.get::<_, String>(6)?,
            }))
        })?;
        rows.collect()
    }

    /// 线程审批历史（含已决议/超时行）：审批溯源与「为什么自己停了」类问题的
    /// 自助排查数据源（2026-12-08 复盘即靠 chat_approvals 表实锤超时杀回合）。
    /// 生产路径暂未接线（e2e 在用）；未来的审批历史页/导出直接取此查询。
    #[allow(dead_code)]
    pub fn list_thread_approvals(
        &self,
        thread_id: &str,
        limit: i64,
    ) -> Result<Vec<Value>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT id, title, kind, status, option_id, created_at, decided_at \
             FROM chat_approvals WHERE thread_id=? ORDER BY created_at DESC LIMIT ?",
        )?;
        let rows = statement.query_map(
            params_from_iter([
                SqlValue::from(thread_id.to_string()),
                SqlValue::from(limit),
            ]),
            |row| {
                Ok(serde_json::json!({
                    "id": row.get::<_, String>(0)?,
                    "title": row.get::<_, String>(1)?,
                    "kind": row.get::<_, Option<String>>(2)?,
                    "status": row.get::<_, String>(3)?,
                    "option_id": row.get::<_, Option<String>>(4)?,
                    "created_at": row.get::<_, String>(5)?,
                    "decided_at": row.get::<_, Option<String>>(6)?,
                }))
            },
        )?;
        rows.collect()
    }

    /// 每线程待审批计数（侧栏红点用）；无线程挂起审批时返回空表
    pub fn pending_approval_counts(
        &self,
    ) -> Result<std::collections::HashMap<String, i64>, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT thread_id, COUNT(*) FROM chat_approvals \
             WHERE status='pending' GROUP BY thread_id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut counts = std::collections::HashMap::new();
        for row in rows {
            let (thread_id, count) = row?;
            counts.insert(thread_id, count);
        }
        Ok(counts)
    }

    /// 维护统计（设置页展示）：索引与会话/线程/消息规模
    pub fn maintenance_stats(&self) -> Result<Value, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let scalar = |sql: &str| -> i64 {
            connection
                .query_row(sql, [], |row| row.get::<_, i64>(0))
                .unwrap_or(0)
        };
        Ok(serde_json::json!({
            "sessions": scalar("SELECT COUNT(*) FROM sessions"),
            "content_messages": scalar("SELECT COUNT(*) FROM content_messages"),
            "threads": scalar("SELECT COUNT(*) FROM chat_threads"),
            "chat_messages": scalar("SELECT COUNT(*) FROM chat_messages"),
        }))
    }

    /// VACUUM 压缩索引库（设置页「清理」按钮）
    pub fn vacuum(&self) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute("VACUUM", [])?;
        Ok(())
    }

    /// 在线备份索引库到 dest（VACUUM INTO：WAL 一致性安全，dest 须不存在）
    pub fn backup_to(&self, dest: &Path) -> Result<(), String> {
        let connection = self.connection.lock().unwrap();
        connection
            .execute("VACUUM INTO ?1", [dest.to_string_lossy().into_owned()])
            .map_err(|error| format!("backup: {error}"))?;
        Ok(())
    }

    /// store.abandon_pending_approvals：把残留的 pending 审批行收束为 orphaned。
    /// 进程重启后内存等待者已失联，这些行既不会被决策也不会被超时收束——
    /// 前端每 2s 的轮询会把卡片反复加回来（2026-12-23 现场：点掉又弹）。
    pub fn abandon_pending_approvals(&self) -> Result<usize, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let updated = connection.execute(
            "UPDATE chat_approvals SET status='orphaned', decided_at=? WHERE status='pending'",
            params_from_iter([SqlValue::from(utc_now())]),
        )?;
        Ok(updated)
    }

    /// store.resolve_pending_approval：收束一条仍为 pending 的审批行（孤儿行兜底）。
    /// 返回是否确实收束了（已决议或不存在的行返回 false）。
    pub fn resolve_pending_approval(
        &self,
        approval_id: &str,
        option_id: Option<&str>,
    ) -> Result<bool, rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        let updated = connection.execute(
            "UPDATE chat_approvals SET status='decided', option_id=?, decided_at=? \
             WHERE id=? AND status='pending'",
            params_from_iter([
                SqlValue::from(option_id.map(String::from)),
                SqlValue::from(utc_now()),
                SqlValue::from(approval_id.to_string()),
            ]),
        )?;
        Ok(updated > 0)
    }

    /// store.resolve_approval
    pub fn resolve_approval(
        &self,
        approval_id: &str,
        option_id: Option<&str>,
        timeout: bool,
    ) -> Result<(), rusqlite::Error> {
        let connection = self.connection.lock().unwrap();
        connection.execute(
            "UPDATE chat_approvals SET status=?, option_id=?, decided_at=? WHERE id=?",
            params_from_iter([
                SqlValue::from(if timeout { "timeout" } else { "decided" }.to_string()),
                SqlValue::from(option_id.map(String::from)),
                SqlValue::from(utc_now()),
                SqlValue::from(approval_id.to_string()),
            ]),
        )?;
        Ok(())
    }
}

fn create_fts(connection: &mut Connection) -> bool {
    let result = connection.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS message_fts USING fts5(\
         text, source UNINDEXED, session_id UNINDEXED, seq UNINDEXED);",
    );
    if result.is_err() {
        eprintln!("[store] fts5 unavailable: {}", result.as_ref().unwrap_err());
        return false;
    }
    // 对齐 Python 探针语义：SELECT 能编译执行即可（不要求有行）
    connection.prepare("SELECT 1 FROM message_fts LIMIT 1").is_ok()
}

/// store._escape_like
fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// store._search_content_like：LIKE 降级 + 手工 snippet（含 <mark> 标记）。
fn search_content_like(
    connection: &Connection,
    query: &str,
    limit: i64,
) -> Result<Vec<SearchHit>, rusqlite::Error> {
    let pattern = format!("%{}%", escape_like(query));
    // 隐藏会话（session_overlays.hidden=1）的正文不参与命中
    let mut statement = connection.prepare(
        "SELECT cm.source, cm.session_id, cm.seq, cm.role, cm.text \
         FROM content_messages cm \
         JOIN sessions s ON s.source = cm.source AND s.session_id = cm.session_id \
         LEFT JOIN session_overlays o ON o.source = s.source AND o.session_id = s.session_id \
         WHERE cm.text LIKE ? ESCAPE '\\' AND COALESCE(o.hidden, 0) = 0 \
         ORDER BY cm.rowid DESC LIMIT ?",
    )?;
    let rows = statement.query_map(
        params_from_iter([SqlValue::from(pattern), SqlValue::from(limit)]),
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        },
    )?;
    let mut hits = Vec::new();
    for row in rows {
        let (source, session_id, seq, role, text) = row?;
        let query_lower = query.to_lowercase();
        let text_lower = text.to_lowercase();
        let position = text_lower.find(&query_lower).unwrap_or(0);
        // Python 按字符切片；Rust 按字节会撕开 UTF-8，这里转字符边界
        let start_char = char_index(&text, position.saturating_sub(60));
        let end_char = char_index(&text, position + query.len() + 60);
        let mut snippet = String::new();
        if position > 60 {
            snippet.push('…');
        }
        snippet.push_str(&text[start_char..end_char]);
        if end_char < text.len() {
            snippet.push('…');
        }
        snippet = snippet.replace(query, &format!("<mark>{query}</mark>"));
        hits.push(SearchHit {
            source,
            session_id,
            seq,
            role,
            snippet,
        });
    }
    Ok(hits)
}

/// 把字节偏移调整到最近的字符边界（向后），避免切开多字节字符。
fn char_index(text: &str, byte_offset: usize) -> usize {
    let mut offset = byte_offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

/// ActivitySession → store._COLUMNS 顺序的 SQL 值（bool → int）。
trait SqlValues {
    fn sql_values(&self) -> Vec<SqlValue>;
}

impl SqlValues for ActivitySession {
    fn sql_values(&self) -> Vec<SqlValue> {
        vec![
            SqlValue::from(self.source.clone()),
            SqlValue::from(self.session_id.clone()),
            SqlValue::from(self.workdir.clone()),
            // 对齐 models.ActivitySession.__post_init__：空值时按 workdir 归一化
            SqlValue::from(if self.workdir_normalized.is_empty() {
                crate::models::normalize_path(&self.workdir)
            } else {
                self.workdir_normalized.clone()
            }),
            SqlValue::from(self.title.clone()),
            SqlValue::from(self.title_source.clone()),
            SqlValue::from(self.created_at.clone()),
            SqlValue::from(self.updated_at.clone()),
            SqlValue::from(self.additions),
            SqlValue::from(self.deletions),
            SqlValue::from(self.files_changed),
            SqlValue::from(self.source_locator.clone()),
            SqlValue::from(self.resume_kind.clone()),
            SqlValue::from(self.resume_ref.clone()),
            SqlValue::from(if self.source_missing { 1_i64 } else { 0_i64 }),
            SqlValue::from(if self.archived { 1_i64 } else { 0_i64 }),
            SqlValue::from(self.adapter_version),
            SqlValue::from(self.source_fingerprint.clone()),
            SqlValue::from(self.last_scanned_at.clone()),
        ]
    }
}

fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<ActivitySession> {
    Ok(ActivitySession {
        source: row.get("source")?,
        session_id: row.get("session_id")?,
        workdir: row.get("workdir")?,
        workdir_normalized: row.get("workdir_normalized")?,
        title: row.get("title")?,
        title_source: row.get("title_source")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        additions: row.get("additions")?,
        deletions: row.get("deletions")?,
        files_changed: row.get("files_changed")?,
        source_locator: row.get("source_locator")?,
        resume_kind: row.get("resume_kind")?,
        resume_ref: row.get("resume_ref")?,
        source_missing: row.get::<_, i64>("source_missing")? != 0,
        archived: row.get::<_, i64>("archived")? != 0,
        adapter_version: row.get("adapter_version")?,
        source_fingerprint: row.get("source_fingerprint")?,
        last_scanned_at: row.get("last_scanned_at")?,
        group_id: None,
    })
}

/// 带 session_overlays 覆盖层的行映射（list_sessions / get_session 专用）：
/// title 取 COALESCE(override, 原标题)，group_id 取覆盖层。
fn row_to_record_with_overlay(row: &rusqlite::Row<'_>) -> rusqlite::Result<ActivitySession> {
    let mut record = row_to_record(row)?;
    record.title = row.get("display_title")?;
    record.group_id = row.get("overlay_group")?;
    Ok(record)
}

const CHAT_MESSAGE_COLS: &str = "id, thread_id, role, text, created_at, attachments_json, thinking, blocks_json, duration_ms, steer_kind, steer_state, steer_consumed_at, timeline_seq, turn_id, segment_closed";

fn chat_message_from_row(row: &rusqlite::Row<'_>) -> Result<crate::models::ChatMessage, rusqlite::Error> {
    let attachments_json: Option<String> = row.get(5)?;
    let thinking: Option<String> = row.get(6)?;
    let blocks_json: Option<String> = row.get(7)?;
    Ok(crate::models::ChatMessage {
        id: row.get(0)?, thread_id: row.get(1)?, role: row.get(2)?, text: row.get(3)?, created_at: row.get(4)?,
        attachments: attachments_json.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default(),
        thinking: thinking.unwrap_or_default(),
        blocks: blocks_json.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default(),
        duration_ms: row.get(8)?, steer_kind: row.get(9)?, steer_state: row.get(10)?, steer_consumed_at: row.get(11)?,
        timeline_seq: row.get(12)?, turn_id: row.get(13)?, segment_closed: row.get::<_, i64>(14)? != 0,
    })
}

fn next_timeline_seq_tx(tx: &rusqlite::Transaction<'_>) -> Result<i64, rusqlite::Error> {
    tx.query_row("SELECT COALESCE(MAX(timeline_seq),0)+1 FROM chat_messages", [], |row| row.get(0))
}

fn place_one_tx(tx: &rusqlite::Transaction<'_>, message_id: i64) -> Result<(i64, bool), rusqlite::Error> {
    let existing: Option<i64> = tx.query_row("SELECT timeline_seq FROM chat_messages WHERE id=?", [message_id], |row| row.get(0))?;
    if let Some(seq) = existing { return Ok((seq, false)); }
    let seq = next_timeline_seq_tx(tx)?;
    tx.execute("UPDATE chat_messages SET timeline_seq=? WHERE id=? AND timeline_seq IS NULL", rusqlite::params![seq, message_id])?;
    Ok((seq, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = Store::open(&dir.path().join(name)).expect("open store");
        (dir, store)
    }

    fn sample_session(source: &str, session_id: &str, workdir: &str, updated: &str) -> ActivitySession {
        ActivitySession {
            source: source.to_string(),
            session_id: session_id.to_string(),
            workdir: workdir.to_string(),
            updated_at: updated.to_string(),
            workdir_normalized: crate::models::normalize_path(workdir),
            title: Some("示例会话".to_string()),
            title_source: "native".to_string(),
            created_at: None,
            additions: Some(3),
            deletions: None,
            files_changed: Some(1),
            source_locator: format!("/tmp/{session_id}.jsonl"),
            resume_kind: "cli".to_string(),
            resume_ref: Some("abc".to_string()),
            source_missing: false,
            archived: false,
            adapter_version: 1,
            source_fingerprint: "fp".to_string(),
            last_scanned_at: "2026-01-01T00:00:00+00:00".to_string(),
            group_id: None,
        }
    }

    #[test]
    fn schema_and_upsert_tombstone_roundtrip() {
        let (_dir, store) = temp_store("index.sqlite");
        assert!(store.fts_available(), "bundled rusqlite 应带 FTS5");

        let first = sample_session("claude-code", "s1", "/home/u/proj", "2026-01-01T08:00:00+00:00");
        store
            .replace_source("claude-code", &[first], Some("fp1"), "2026-01-01T08:00:00+00:00")
            .unwrap();

        // 第二轮扫描只回传 s2：s1 应被墓碑标记（source_missing=1, resume 置 none）
        let second = sample_session("claude-code", "s2", "/home/u/proj", "2026-01-02T08:00:00+00:00");
        store
            .replace_source("claude-code", &[second], Some("fp2"), "2026-01-02T08:00:00+00:00")
            .unwrap();

        let gone = store.get_session("claude-code", "s1").unwrap().unwrap();
        assert!(gone.source_missing);
        assert_eq!(gone.resume_kind, "none");
        assert!(gone.resume_ref.is_none());

        let alive = store.get_session("claude-code", "s2").unwrap().unwrap();
        assert!(!alive.source_missing);
        assert_eq!(alive.title.as_deref(), Some("示例会话"));
        assert_eq!(alive.additions, Some(3));

        assert_eq!(store.get_fingerprint("claude-code").unwrap().as_deref(), Some("fp2"));
        assert_eq!(store.session_count().unwrap(), 2);
    }

    #[test]
    fn filters_and_like_search() {
        let (_dir, store) = temp_store("index.sqlite");
        let sessions = vec![
            sample_session("claude-code", "s1", "/home/u/proj-a", "2026-01-01T08:00:00+00:00"),
            sample_session("codex", "s2", "/home/u/proj-b", "2026-01-02T08:00:00+00:00"),
        ];
        store.replace_source("claude-code", &sessions[..1], Some("f1"), "t").unwrap();
        store.replace_source("codex", &sessions[1..], Some("f2"), "t").unwrap();

        let filter = SessionFilter {
            sources: vec!["codex".to_string()],
            limit: 10,
            ..Default::default()
        };
        let listed = store.list_sessions(&filter).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].source, "codex");

        let by_title = SessionFilter {
            query: Some("示例".to_string()),
            limit: 10,
            ..Default::default()
        };
        assert_eq!(store.list_sessions(&by_title).unwrap().len(), 2);

        // 正文索引 + LIKE 检索（含 <mark> 标记）
        let messages = vec![ConversationMessage {
            role: "user".to_string(),
            text: "需要实现 inotify 监听与增量索引".to_string(),
            timestamp: None,
            kind: "text".to_string(),
        }];
        store
            .index_content("codex", "s2", "/tmp/s2.jsonl", 1, 2, 1, &messages, false, "t")
            .unwrap();
        let hits = store.search_content("增量索引", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.contains("<mark>"));
        assert_eq!(store.list_messages("codex", "s2").unwrap().len(), 1);
        let state = store.content_state("codex", "s2").unwrap().unwrap();
        assert_eq!(state, (1, 2, 1, false));
    }

    #[test]
    fn workdir_helpers() {
        let (_dir, store) = temp_store("index.sqlite");
        let session = sample_session("zcode", "z1", "/home/u/proj", "2026-02-01T00:00:00+00:00");
        store.replace_source("zcode", &[session], Some("f"), "t").unwrap();

        let normalized = crate::models::normalize_path("/home/u/proj");
        let rows = store.list_workdir_sessions("/home/u/proj", &normalized, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["source"], "zcode");

        let recent = store.list_recent_workdirs(8).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0]["workdir"], "/home/u/proj");
    }

    #[test]
    fn overlay_survives_rescan_and_filters() {
        let (_dir, store) = temp_store("index.sqlite");
        let make = |sid: &str, updated: &str| sample_session("claude-code", sid, "/home/u/proj", updated);

        store.replace_source(
            "claude-code",
            &[make("s1", "2026-01-01T08:00:00+00:00"), make("s2", "2026-01-02T08:00:00+00:00")],
            Some("f1"),
            "t1",
        )
        .unwrap();

        // 用户覆盖：改名 s1、隐藏 s2、建组并分配 s1
        store.rename_session("claude-code", "s1", "我的改名").unwrap();
        store.set_session_hidden("claude-code", "s2", true).unwrap();
        let group = store.create_group("工作").unwrap();
        store.assign_session_group("claude-code", "s1", Some(&group.id)).unwrap();

        // 重扫（全列覆盖 upsert）不得冲掉覆盖层
        store.replace_source(
            "claude-code",
            &[make("s1", "2026-01-03T08:00:00+00:00"), make("s2", "2026-01-04T08:00:00+00:00")],
            Some("f2"),
            "t2",
        )
        .unwrap();

        // get_session 应用改名 + 分组
        let s1 = store.get_session("claude-code", "s1").unwrap().unwrap();
        assert_eq!(s1.title.as_deref(), Some("我的改名"));
        assert_eq!(s1.group_id.as_deref(), Some(group.id.as_str()));
        // 隐藏：列表与计数都不含 s2
        let all = store.list_sessions(&crate::models::SessionFilter::default()).unwrap();
        assert_eq!(all.len(), 1, "hidden s2 不应出现在列表");
        assert_eq!(all[0].session_id, "s1");
        assert_eq!(store.session_count().unwrap(), 1);
        // query LIKE 命中覆盖后的标题（原示例标题已查不到）
        let mut filter = crate::models::SessionFilter::default();
        filter.query = Some("我的改名".to_string());
        assert_eq!(store.list_sessions(&filter).unwrap().len(), 1);
        let mut miss = crate::models::SessionFilter::default();
        miss.query = Some("示例会话".to_string());
        assert_eq!(store.list_sessions(&miss).unwrap().len(), 0, "原标题已被覆盖，不应命中");
        // 分组过滤
        let mut by_group = crate::models::SessionFilter::default();
        by_group.group = Some(group.id.clone());
        assert_eq!(store.list_sessions(&by_group).unwrap().len(), 1);
        let mut ungrouped = crate::models::SessionFilter::default();
        ungrouped.group = Some("none".to_string());
        assert_eq!(store.list_sessions(&ungrouped).unwrap().len(), 0);
        // 分组列表计数（可见成员）
        let groups = store.list_groups().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].count, 1);
        assert!(store.group_exists(&group.id).unwrap());
        // 恢复隐藏
        store.set_session_hidden("claude-code", "s2", false).unwrap();
        assert_eq!(store.session_count().unwrap(), 2);
        // 删组：成员回到未分组；再删返回 0
        assert_eq!(store.delete_group(&group.id).unwrap(), 1);
        assert_eq!(store.delete_group(&group.id).unwrap(), 0);
        let s1 = store.get_session("claude-code", "s1").unwrap().unwrap();
        assert_eq!(s1.group_id, None);
        let mut ungrouped = crate::models::SessionFilter::default();
        ungrouped.group = Some("none".to_string());
        assert_eq!(store.list_sessions(&ungrouped).unwrap().len(), 2);
    }

    /// 插话标记落库与透出：普通提问三列为空（None）；插话行带 kind/state/送达时刻。
    /// 背景：插话消费后内存队列项被移除，若不落库这条消息在历史里就与普通提问同形——
    /// 用户看不出它是否进入了 agent。
    #[test]
    fn steer_marker_is_persisted_and_exposed() {
        let (_dir, store) = temp_store("index.sqlite");
        let thread = crate::models::ChatThread {
            id: "th-steer".to_string(),
            source: "minimax-code".to_string(),
            title: "插话标记".to_string(),
            workdir: "/tmp".to_string(),
            created_at: "2026-12-27T05:20:00+00:00".to_string(),
            updated_at: "2026-12-27T05:20:00+00:00".to_string(),
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        store.create_thread(&thread).unwrap();
        let plain = store
            .append_chat_message("th-steer", "user", "普通提问", "t0", None, "", None)
            .unwrap();
        let steered = store
            .append_chat_message("th-steer", "user", "插话内容", "t1", None, "", None)
            .unwrap();

        // 未标记时三列均为空：前端按「普通提问」渲染
        let rows = store.thread_messages("th-steer", 100).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0].steer_kind.is_none() && rows[0].steer_state.is_none());
        assert!(rows[0].steer_consumed_at.is_none());

        // 落库：投递方式 + 状态
        store
            .set_message_steer(steered, Some("native_prompt"), "sending", None)
            .unwrap();
        let rows = store.thread_messages("th-steer", 100).unwrap();
        assert_eq!(rows[1].steer_kind.as_deref(), Some("native_prompt"));
        assert_eq!(rows[1].steer_state.as_deref(), Some("sending"));
        assert!(rows[1].steer_consumed_at.is_none());

        // 消费：kind 沿用（COALESCE），只改状态与送达时刻
        store
            .set_message_steer(steered, None, "consumed", Some("2026-12-27T06:12:30+00:00"))
            .unwrap();
        let rows = store.thread_messages("th-steer", 100).unwrap();
        assert_eq!(rows[1].steer_kind.as_deref(), Some("native_prompt"));
        assert_eq!(rows[1].steer_state.as_deref(), Some("consumed"));
        assert_eq!(
            rows[1].steer_consumed_at.as_deref(),
            Some("2026-12-27T06:12:30+00:00")
        );
        // 普通提问不受影响
        assert_eq!(plain, rows[0].id);
        assert!(rows[0].steer_kind.is_none());
    }

    /// 迁移幂等：老库（无 steer_* 列）打开时补列，重复打开不报错。
    #[test]
    fn steer_columns_migration_is_idempotent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("index.sqlite");
        {
            let store = Store::open(&path).expect("open store");
            store
                .append_chat_message("th-mig", "user", "迁移前就有的行", "t", None, "", None)
                .unwrap();
        }
        // 第二次打开会再跑一遍迁移（ALTER 重复执行必须静默失败）
        let store = Store::open(&path).expect("reopen store");
        let rows = store.thread_messages("th-mig", 10).unwrap();
        assert_eq!(rows.len(), 1, "迁移不得丢旧行");
        assert!(rows[0].steer_kind.is_none());
        // 补列后仍可写入插话标记
        store
            .set_message_steer(rows[0].id, Some("queue_turn"), "queued", None)
            .unwrap();
        assert_eq!(
            store.thread_messages("th-mig", 10).unwrap()[0].steer_state.as_deref(),
            Some("queued")
        );
    }

    #[test]
    fn delete_thread_removes_messages_and_approvals() {
        let (_dir, store) = temp_store("index.sqlite");
        let thread = crate::models::ChatThread {
            id: "th1".to_string(),
            source: "kimi-code".to_string(),
            title: "待删线程".to_string(),
            workdir: "/tmp".to_string(),
            created_at: "2026-01-01T00:00:00+00:00".to_string(),
            updated_at: "2026-01-01T00:00:00+00:00".to_string(),
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        store.create_thread(&thread).unwrap();
        store
            .append_chat_message("th1", "user", "问题", "t", None, "", None)
            .unwrap();
        store
            .append_chat_message("th1", "assistant", "回答", "t", None, "", None)
            .unwrap();
        assert_eq!(store.thread_messages("th1", 100).unwrap().len(), 2);

        assert_eq!(store.delete_thread("th1").unwrap(), 1);
        assert_eq!(store.delete_thread("th1").unwrap(), 0, "重复删除返回 0");
        assert!(store.thread_messages("th1", 100).unwrap().is_empty());
        assert!(store.get_thread("th1").unwrap().is_none(), "线程行应已删除");
    }

    #[test]
    fn finalize_chat_message_overrides_created_at_and_duration() {
        let (_dir, store) = temp_store("index.sqlite");
        let thread = crate::models::ChatThread {
            id: "th3".to_string(),
            source: "kimi-code".to_string(),
            title: "耗时测试".to_string(),
            workdir: "/tmp".to_string(),
            created_at: "2026-01-01T00:00:00+00:00".to_string(),
            updated_at: "2026-01-01T00:00:00+00:00".to_string(),
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        store.create_thread(&thread).unwrap();
        // 模拟 checkpoint 首写（created_at 为中途时间，无耗时）
        let id = store
            .append_chat_message("th3", "assistant", "半截内容", "2026-01-01T00:01:00+00:00", None, "", None)
            .unwrap();
        // 收束：内容定稿 + created_at 覆盖为结束时刻 + 落耗时
        store
            .finalize_chat_message(
                id,
                "完整回复",
                "思考",
                Some(&serde_json::json!([{ "type": "text", "text": "完整回复" }])),
                "2026-01-01T00:05:00+00:00",
                240_000,
            )
            .unwrap();
        let messages = store.thread_messages("th3", 100).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].created_at, "2026-01-01T00:05:00+00:00");
        assert_eq!(messages[0].duration_ms, Some(240_000));
        assert_eq!(messages[0].text, "完整回复");
        assert_eq!(messages[0].blocks.len(), 1);
    }

    #[test]
    fn thread_soft_hide_roundtrip() {
        let (_dir, store) = temp_store("index.sqlite");
        let thread = crate::models::ChatThread {
            id: "th2".to_string(),
            source: "minimax-code".to_string(),
            title: "待隐藏线程".to_string(),
            workdir: "/tmp".to_string(),
            created_at: "2026-01-01T00:00:00+00:00".to_string(),
            updated_at: "2026-01-01T00:00:00+00:00".to_string(),
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        store.create_thread(&thread).unwrap();
        assert_eq!(store.list_threads(100).unwrap().len(), 1);
        assert!(store.list_hidden_threads(100).unwrap().is_empty());

        assert_eq!(store.set_thread_hidden("th2", true).unwrap(), 1);
        assert!(store.list_threads(100).unwrap().is_empty(), "隐藏后默认列表不含");
        let hidden = store.list_hidden_threads(100).unwrap();
        assert_eq!(hidden.len(), 1);

        assert_eq!(store.set_thread_hidden("th2", false).unwrap(), 1);
        assert_eq!(store.list_threads(100).unwrap().len(), 1);
        assert!(store.list_hidden_threads(100).unwrap().is_empty());
        assert_eq!(store.set_thread_hidden("th_missing", true).unwrap(), 0);
    }

    /// P1-3 置顶与 emoji：置顶排在最近活动之前；emoji 落库/清除。
    #[test]
    fn pinned_threads_sort_before_recent_threads() {
        let (_dir, store) = temp_store("index.sqlite");
        store.create_thread(&sample_thread_row("th-old", "/repo/a")).unwrap();
        store.create_thread(&sample_thread_row("th-new", "/repo/a")).unwrap();
        // th-new 的最近活动更晚（append_chat_message 会同步 updated_at）
        store
            .append_chat_message(
                "th-new",
                "user",
                "晚",
                "2030-01-01T00:00:00+00:00",
                None,
                "",
                None,
            )
            .unwrap();
        let ids = |list: Vec<crate::models::ChatThread>| -> Vec<String> {
            list.into_iter().map(|thread| thread.id).collect()
        };
        assert_eq!(
            ids(store.list_threads(10).unwrap()),
            vec!["th-new", "th-old"],
            "默认按最近活动排序"
        );

        assert_eq!(store.set_thread_pinned("th-old", true).unwrap(), 1);
        assert_eq!(
            ids(store.list_threads(10).unwrap()),
            vec!["th-old", "th-new"],
            "置顶线程必须排在最近活动之前"
        );
        assert!(store.get_thread("th-old").unwrap().unwrap().pinned);

        assert_eq!(store.set_thread_pinned("th-old", false).unwrap(), 1);
        assert_eq!(ids(store.list_threads(10).unwrap()), vec!["th-new", "th-old"]);
        assert_eq!(
            store.set_thread_pinned("nope", true).unwrap(),
            0,
            "不存在的线程不得被置顶"
        );

        // emoji：落库 / 回读 / 清除
        assert_eq!(store.set_thread_emoji("th-old", Some("🔥")).unwrap(), 1);
        assert_eq!(
            store.get_thread("th-old").unwrap().unwrap().emoji.as_deref(),
            Some("🔥")
        );
        assert_eq!(store.set_thread_emoji("th-old", None).unwrap(), 1);
        assert!(store.get_thread("th-old").unwrap().unwrap().emoji.is_none());
        assert_eq!(
            store.set_thread_emoji("nope", Some("🔥")).unwrap(),
            0,
            "不存在的线程不得写 emoji"
        );
        assert_eq!(store.count_visible_threads().unwrap(), 2);
    }

    #[test]
    fn hidden_session_excluded_from_content_search() {
        let (_dir, store) = temp_store("index.sqlite");
        let session = sample_session("codex", "s1", "/home/u/proj", "2026-01-01T08:00:00+00:00");
        store.replace_source("codex", &[session], Some("f"), "t").unwrap();
        let messages = [ConversationMessage {
            role: "user".to_string(),
            text: "雪夜访戴 unique_token".to_string(),
            timestamp: None,
            kind: "text".to_string(),
        }];
        store
            .index_content("codex", "s1", "/tmp/s1.jsonl", 1, 2, 1, &messages, false, "t")
            .unwrap();
        assert_eq!(store.search_content("unique_token", 10).unwrap().len(), 1);
        store.set_session_hidden("codex", "s1", true).unwrap();
        assert_eq!(store.search_content("unique_token", 10).unwrap().len(), 0, "隐藏会话正文不应命中");
    }

    fn sample_thread_row(id: &str, workdir: &str) -> crate::models::ChatThread {
        crate::models::ChatThread {
            id: id.to_string(),
            source: "kimi-code".to_string(),
            title: format!("线程 {id}"),
            workdir: workdir.to_string(),
            created_at: "2026-01-01T00:00:00+00:00".to_string(),
            updated_at: "2026-01-01T00:00:00+00:00".to_string(),
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None,
            last_read_timeline_seq: 0,
            last_turn_outcome: None,
        }
    }

    #[test]
    fn project_meta_table_crud_and_upsert_preserves_created_at() {
        let (_dir, mut store) = temp_store("index.sqlite");
        assert!(store.list_project_meta().unwrap().is_empty());
        assert!(store.get_project_meta("/home/u/proj").unwrap().is_none());

        let meta = crate::projects::ProjectMeta {
            root_path: "/home/u/proj".to_string(),
            name: None,
            pinned: false,
            archived: false,
            default_source: None,
            manual: false,
            hidden: false,
            created_at: "2026-12-24T01:00:00+00:00".to_string(),
            updated_at: "2026-12-24T01:00:00+00:00".to_string(),
        };
        store.upsert_project_meta(&meta).unwrap();
        let got = store.get_project_meta("/home/u/proj").unwrap().unwrap();
        assert_eq!(got, meta);

        let updated = crate::projects::ProjectMeta {
            name: Some("我的项目".to_string()),
            pinned: true,
            archived: true,
            default_source: Some("kimi-code".to_string()),
            created_at: "2099-01-01T00:00:00+00:00".to_string(),
            updated_at: "2026-12-24T02:00:00+00:00".to_string(),
            ..meta.clone()
        };
        store.upsert_project_meta(&updated).unwrap();
        let list = store.list_project_meta().unwrap();
        assert_eq!(list.len(), 1, "同一 root_path 必须 upsert 而不是插重复行");
        assert_eq!(list[0].name.as_deref(), Some("我的项目"));
        assert!(list[0].pinned && list[0].archived);
        assert_eq!(list[0].default_source.as_deref(), Some("kimi-code"));
        assert_eq!(list[0].created_at, "2026-12-24T01:00:00+00:00", "冲突更新必须保留原 created_at");
        assert!(!list[0].manual);

        // 模拟旧库无 projects 表：重建 schema 不影响已有业务表数据
        store.create_thread(&sample_thread_row("keep1", "/home/u/proj")).unwrap();
        {
            let conn = store.connection.lock().unwrap();
            conn.execute("DROP TABLE projects", []).unwrap();
        }
        store.create_schema().unwrap();
        assert!(store.list_project_meta().unwrap().is_empty());
        assert!(store.get_thread("keep1").unwrap().is_some());
        store.upsert_project_meta(&meta).unwrap();
        assert!(store.get_project_meta("/home/u/proj").unwrap().is_some());
    }

    #[test]
    fn workdir_tree_matches_subtree_boundaries_and_unicode() {
        let (_dir, store) = temp_store("index.sqlite");
        let dirs = [
            ("s1", "/repo"),
            ("s2", "/repo/sub"),
            ("s3", "/repo2"),
            ("s4", "/re%po_x"),
            ("s5", "/re%po_x/sub"),
            ("s6", "/tmp/项目甲"),
            ("s7", "/tmp/项目甲/子"),
            ("s8", "/tmp/项目甲二"),
            ("s9", "/reXpoY"),
        ];
        let sessions: Vec<ActivitySession> = dirs
            .iter()
            .enumerate()
            .map(|(i, (sid, dir))| {
                sample_session("codex", sid, dir, &format!("2026-01-{:02}T08:00:00+00:00", i + 1))
            })
            .collect();
        store.replace_source("codex", &sessions, Some("f1"), "t").unwrap();

        let ids_for = |filter: &SessionFilter| -> Vec<String> {
            let mut rows: Vec<String> = store
                .list_sessions(filter)
                .unwrap()
                .into_iter()
                .map(|s| s.session_id)
                .collect();
            rows.sort();
            rows
        };

        let tree_repo = SessionFilter {
            workdir_tree: Some("/repo".to_string()),
            limit: 100,
            ..Default::default()
        };
        assert_eq!(ids_for(&tree_repo), vec!["s1", "s2"]);

        let tree_like_chars = SessionFilter {
            workdir_tree: Some("/re%po_x".to_string()),
            limit: 100,
            ..Default::default()
        };
        assert_eq!(
            ids_for(&tree_like_chars),
            vec!["s4", "s5"],
            "workdir_tree 不得把 % 或 _ 当 LIKE 通配符，也不得匹配 /reXpoY"
        );

        let tree_cn = SessionFilter {
            workdir_tree: Some("/tmp/项目甲".to_string()),
            limit: 100,
            ..Default::default()
        };
        assert_eq!(ids_for(&tree_cn), vec!["s6", "s7"], "中文路径按字符截断且边界为 /");

        let exact = SessionFilter {
            workdir: Some("/repo".to_string()),
            limit: 100,
            ..Default::default()
        };
        assert_eq!(ids_for(&exact), vec!["s1"], "原 workdir 精确匹配语义不变");

        // 项目会话统计：隐藏会话不计入；按 workdir_normalized 预聚合
        let stats = store.list_workdir_session_stats().unwrap();
        let stat_for = |wd: &str| -> (i64, String) {
            let norm = crate::models::normalize_path(wd);
            stats
                .iter()
                .find(|(k, _, _)| k == &norm)
                .map(|(_, c, last)| (*c, last.clone()))
                .unwrap_or((0, String::new()))
        };
        assert_eq!(stat_for("/repo").0, 1, "预聚合按 workdir_normalized 分组而非子树合并");
        assert_eq!(stat_for("/repo/sub").0, 1, "子目录单独成桶，由上层按项目求和");
        assert_eq!(stat_for("/repo2").0, 1);
        assert_eq!(stat_for("/tmp/项目甲").0, 1);
        assert_eq!(stat_for("/tmp/项目甲/子").0, 1);
        store.set_session_hidden("codex", "s1", true).unwrap();
        let stats_after = store.list_workdir_session_stats().unwrap();
        let norm_repo = crate::models::normalize_path("/repo");
        assert!(stats_after.iter().all(|(k, _, _)| k != &norm_repo), "全部隐藏后该桶不计入统计");
    }

    #[test]
    fn thread_workdir_map_and_pending_approvals_for_threads() {
        let (_dir, store) = temp_store("index.sqlite");
        for (id, wd) in [("t1", "/repo/a"), ("t2", "/home/u"), ("t3", "/repo/b")] {
            store.create_thread(&sample_thread_row(id, wd)).unwrap();
        }
        store.set_thread_hidden("t3", true).unwrap();

        let map = store.list_thread_workdir_map().unwrap();
        assert_eq!(map.len(), 3, "workdir map 含隐藏线程");
        assert_eq!(map.get("t3").map(String::as_str), Some("/repo/b"));

        store.create_approval("ap1", "t1", "Bash", "execute", "[]", "{\"texts\":[\"ls -la\"]}").unwrap();
        store.create_approval("ap2", "t3", "Write", "edit", "[]", "{}").unwrap();
        store.create_approval("ap3", "t3", "Bash", "execute", "[]", "{}").unwrap();
        assert!(store.resolve_pending_approval("ap2", Some("opt1")).unwrap());

        assert!(store.list_pending_approvals_for_threads(&[]).unwrap().is_empty());

        let t1_only = store.list_pending_approvals_for_threads(&["t1".to_string()]).unwrap();
        assert_eq!(t1_only.len(), 1);
        assert_eq!(t1_only[0]["id"], "ap1");
        assert_eq!(t1_only[0]["thread_id"], "t1");
        assert_eq!(t1_only[0]["detail"]["texts"][0], "ls -la");

        let ids: Vec<String> = std::iter::once("t1".to_string())
            .chain((0..600).map(|i| format!("missing-{i}")))
            .chain(std::iter::once("t3".to_string()))
            .collect();
        let mut rows = store.list_pending_approvals_for_threads(&ids).unwrap();
        rows.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
        let got_ids: Vec<&str> = rows.iter().map(|r| r["id"].as_str().unwrap()).collect();
        assert_eq!(got_ids, vec!["ap1", "ap3"], "含隐藏线程 t3 的 ap3；已决议 ap2 排除；>500 分批不报错");
    }

    #[test]
    fn timeline_seq_places_old_id_steer_after_newer_assistant() {
        let (_dir, store) = temp_store("index.sqlite");
        let tid = "ts-1";
        store.append_chat_message(tid, "user", "先问", "2026-01-01T00:00:01+00:00", None, "", None).unwrap();
        let steer = store.append_steer_message(tid, "插话", "2026-01-01T00:00:02+00:00", None).unwrap();
        assert!(store.thread_messages(tid, 50).unwrap().iter().all(|m| m.id != steer));
        let a1 = store.append_chat_message(tid, "assistant", "后段甲", "2026-01-01T00:00:03+00:00", None, "", None).unwrap();
        let (seq_before, newly1) = store.place_message_in_timeline(steer).unwrap();
        let (seq_again, newly2) = store.place_message_in_timeline(steer).unwrap();
        assert!(newly1 && !newly2 && seq_before == seq_again);
        let msgs = store.thread_messages(tid, 50).unwrap();
        let pos_a = msgs.iter().position(|m| m.id == a1).unwrap();
        let pos_s = msgs.iter().position(|m| m.id == steer).unwrap();
        assert!(pos_s > pos_a && msgs[pos_s].timeline_seq.unwrap() > msgs[pos_a].timeline_seq.unwrap());
        assert_eq!(msgs.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), vec!["先问", "后段甲", "插话"]);
    }

    #[test]
    fn timeline_seq_batch_placement_uses_given_fifo_order() {
        let (_dir, store) = temp_store("index.sqlite");
        let m1 = store.append_steer_message("ts-2", "第一", "t1", None).unwrap();
        let m2 = store.append_steer_message("ts-2", "第二", "t2", None).unwrap();
        store.place_messages_in_timeline(&[m2, m1]).unwrap();
        let msgs = store.thread_messages("ts-2", 10).unwrap();
        assert_eq!(msgs.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), vec!["第二", "第一"]);
        assert!(msgs[0].timeline_seq.unwrap() < msgs[1].timeline_seq.unwrap());
    }

    #[test]
    fn timeline_seq_empty_segment_hidden_until_filled_and_created_at_kept() {
        let (_dir, store) = temp_store("index.sqlite");
        let steer = store.append_steer_message("ts-3", "插话A", "t0", None).unwrap();
        let (seg, reserved_seq) = store.append_segment_message("ts-3", "turn-x", "", "2026-01-01T00:00:10+00:00", "", None, false).unwrap();
        assert!(store.thread_messages("ts-3", 20).unwrap().is_empty());
        assert!(store.place_steer_and_close_segment(steer, Some(seg)).unwrap().is_some());
        assert_eq!(store.place_steer_and_close_segment(steer, Some(seg)).unwrap(), None);
        store.finalize_chat_segment(seg, "前半", "", None, 120, true).unwrap();
        let msgs = store.thread_messages("ts-3", 20).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].text, "前半");
        assert_eq!(msgs[0].timeline_seq, Some(reserved_seq));
        assert_eq!(msgs[0].created_at, "2026-01-01T00:00:10+00:00");
        assert!(msgs[0].segment_closed);
        assert_eq!(msgs[1].text, "插话A");
        assert!(msgs[1].timeline_seq.unwrap() > msgs[0].timeline_seq.unwrap());
    }

    #[test]
    fn timeline_seq_reopen_does_not_backfill_queued_null() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reopen.sqlite");
        let store = Store::open(&path).unwrap();
        let queued = store.append_steer_message("ts-4", "重启前排队", "t0", None).unwrap();
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.get_chat_message(queued).unwrap().unwrap().timeline_seq, None);
        assert!(reopened.thread_messages("ts-4", 10).unwrap().is_empty());
    }

    #[test]
    fn timeline_seq_unique_index_rejects_duplicate_for_same_thread() {
        let (_dir, store) = temp_store("index.sqlite");
        store.append_chat_message("ts-5", "user", "a", "t1", None, "", None).unwrap();
        store.append_chat_message("ts-5", "user", "b", "t2", None, "", None).unwrap();
        let conn = store.connection.lock().unwrap();
        let result = conn.execute("UPDATE chat_messages SET timeline_seq = 1 WHERE thread_id='ts-5' AND text='b'", []);
        assert!(result.is_err(), "same thread duplicate timeline_seq must violate unique index");
    }

    #[test]
    fn unread_attention_cursor_monotonic_empty_segments_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("unread.sqlite");
        let store = Store::open(&path).unwrap();
        let th: crate::models::ChatThread = serde_json::from_value(serde_json::json!({
            "id":"ur-t","source":"kimi-code","title":"未读","workdir":"/repo","created_at":"t","updated_at":"t"
        })).unwrap();
        store.create_thread(&th).unwrap();
        assert_eq!(store.get_thread("ur-t").unwrap().unwrap().last_read_timeline_seq, 0);
        let (empty_id, _) = store.append_segment_message("ur-t", "turn-empty", "", "t1", "", None, false).unwrap();
        let _ = empty_id;
        assert!(!store.has_unread_assistant_text("ur-t", 0).unwrap(), "空预建段不制造未读");
        let m1 = store.append_chat_message("ur-t", "assistant", "正文一", "t2", None, "", None).unwrap();
        assert!(store.has_unread_assistant_text("ur-t", 0).unwrap());
        let (cursor, unread) = store.mark_thread_read("ur-t", None).unwrap();
        assert!(!unread && cursor > 0);
        let (cursor2, _) = store.mark_thread_read("ur-t", Some(1)).unwrap();
        assert_eq!(cursor2, cursor, "已读游标不可倒退");
        let m2 = store.append_chat_message("ur-t", "assistant", "正文二", "t3", None, "", None).unwrap();
        assert!(m2 > m1 && store.has_unread_assistant_text("ur-t", cursor2).unwrap());
        let (cursor3, _) = store.mark_thread_read("ur-t", None).unwrap();
        store.append_chat_message("ur-t", "user", "我自己又发问", "t4", None, "", None).unwrap();
        assert!(!store.has_unread_assistant_text("ur-t", cursor3).unwrap(), "用户行不制造新回复未读");
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.get_thread("ur-t").unwrap().unwrap().last_read_timeline_seq, cursor3);
        assert!(!reopened.has_unread_assistant_text("ur-t", cursor3).unwrap());
    }
}

#[cfg(test)]
mod linked_filter_tests {
    use crate::models::{normalize_path, ActivitySession, SessionFilter};
    use crate::store::Store;

    #[test]
    fn exclude_linked_threads_filters_by_acp_or_session_ref_same_source_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("linked.sqlite")).unwrap();
        let mk_thread = |id: &str, wd: &str| crate::models::ChatThread {
            id: id.to_string(),
            source: "kimi-code".to_string(),
            title: format!("线程 {id}"),
            workdir: wd.to_string(),
            created_at: "2026-12-24T00:00:00+00:00".to_string(),
            updated_at: "2026-12-24T00:00:00+00:00".to_string(),
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        store.create_thread(&mk_thread("t1", "/repo")).unwrap();
        store.create_thread(&mk_thread("t2", "/repo")).unwrap();
        store.create_thread(&mk_thread("t3-hidden", "/repo")).unwrap();
        store.set_thread_acp_session("t1", Some("native-1")).unwrap();
        store.set_thread_session_ref("t2", Some("native-2")).unwrap();
        store.set_thread_acp_session("t3-hidden", Some("native-3-hidden")).unwrap();
        store.set_thread_hidden("t3-hidden", true).unwrap();

        let mk_session = |sid: &str| ActivitySession {
            source: "kimi-code".to_string(),
            session_id: sid.to_string(),
            workdir: "/repo".to_string(),
            workdir_normalized: normalize_path("/repo"),
            title: Some(sid.to_string()),
            title_source: "native".to_string(),
            created_at: None,
            updated_at: "2026-12-24T01:00:00+00:00".to_string(),
            additions: None,
            deletions: None,
            files_changed: None,
            source_locator: format!("/tmp/{sid}.jsonl"),
            resume_kind: "cli".to_string(),
            resume_ref: Some(sid.to_string()),
            source_missing: false,
            archived: false,
            adapter_version: 1,
            source_fingerprint: "fp".to_string(),
            last_scanned_at: "2026-12-24T01:00:00+00:00".to_string(),
            group_id: None,
        };
        store.replace_source(
            "kimi-code",
            &["native-1", "native-2", "native-3-hidden", "native-unlinked"]
                .iter()
                .map(|sid| mk_session(sid))
                .collect::<Vec<_>>(),
            Some("f"),
            "t",
        ).unwrap();

        let all = store.list_sessions(&SessionFilter {
            workdir_tree: Some(normalize_path("/repo")),
            limit: 50,
            ..Default::default()
        }).unwrap();
        assert_eq!(all.len(), 4);

        let dedup = store.list_sessions(&SessionFilter {
            workdir_tree: Some(normalize_path("/repo")),
            exclude_linked_threads: true,
            limit: 50,
            ..Default::default()
        }).unwrap();
        let mut ids: Vec<String> = dedup.into_iter().map(|s| s.session_id).collect();
        ids.sort();
        assert_eq!(
            ids,
            vec!["native-3-hidden".to_string(), "native-unlinked".to_string()],
            "acp_session_id 与 session_ref 都能去重；已隐藏线程对应的原生会话仍保留"
        );
    }

    #[test]
    fn open_cleans_only_legacy_empty_assistant_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.sqlite");
        let store = Store::open(&path).unwrap();
        let thread = crate::models::ChatThread {
            id: "th-clean".to_string(),
            source: "kimi-code".to_string(),
            title: "t".to_string(),
            workdir: "/tmp".to_string(),
            created_at: "2026-01-01T00:00:00+00:00".to_string(),
            updated_at: "2026-01-01T00:00:00+00:00".to_string(),
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        store.create_thread(&thread).unwrap();
        store.append_chat_message("th-clean", "user", "问题", "t", None, "", None).unwrap();
        store.append_chat_message("th-clean", "assistant", "真实回复", "t", None, "", None).unwrap();
        let blocks_tool = serde_json::json!([{"type": "tool", "toolCallId": "tc1"}]);
        store.append_chat_message("th-clean", "assistant", "", "t", None, "", Some(&blocks_tool)).unwrap();
        store.append_chat_message("th-clean", "assistant", "", "t", None, "", Some(&serde_json::json!([]))).unwrap();
        {
            let conn = store.connection.lock().unwrap();
            conn.execute(
                "INSERT INTO chat_messages (thread_id, role, text, created_at, thinking, blocks_json) VALUES ('th-clean','assistant','  ','t','','[]')",
                [],
            ).unwrap();
            conn.execute(
                "INSERT INTO chat_messages (thread_id, role, text, created_at, thinking, blocks_json) VALUES ('th-clean','system','','t','','[]')",
                [],
            ).unwrap();
        }
        drop(store);
        let reopened = Store::open(&path).unwrap();
        let msgs = reopened.thread_messages("th-clean", 100).unwrap();
        assert_eq!(msgs.len(), 4, "纯空 assistant 行应在打开库时被清理，真实文本/工具块/用户/系统行保留: {msgs:?}");
    }

    #[test]
    fn empty_acp_session_id_is_normalized_and_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.sqlite");
        let store = Store::open(&path).unwrap();
        let thread = crate::models::ChatThread {
            id: "th-empty-sess".to_string(),
            source: "codebuddy".to_string(),
            title: "t".to_string(),
            workdir: "/tmp".to_string(),
            created_at: "2026-01-01T00:00:00+00:00".to_string(),
            updated_at: "2026-01-01T00:00:00+00:00".to_string(),
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        store.create_thread(&thread).unwrap();
        store
            .set_thread_acp_session("th-empty-sess", Some(""))
            .unwrap();
        assert!(
            store
                .get_thread("th-empty-sess")
                .unwrap()
                .unwrap()
                .acp_session_id
                .is_none(),
            "空串会话引用不应写入/读回"
        );
        store
            .set_thread_acp_session("th-empty-sess", Some("valid-sess"))
            .unwrap();
        assert_eq!(
            store
                .get_thread("th-empty-sess")
                .unwrap()
                .unwrap()
                .acp_session_id
                .as_deref(),
            Some("valid-sess")
        );
        // 模拟老库残留的空串（绕过 setter 直接写库）
        {
            let conn = store.connection.lock().unwrap();
            conn.execute(
                "UPDATE chat_threads SET acp_session_id = '' WHERE id = 'th-empty-sess'",
                [],
            )
            .unwrap();
        }
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert!(
            reopened
                .get_thread("th-empty-sess")
                .unwrap()
                .unwrap()
                .acp_session_id
                .is_none(),
            "打开老库时应清理残留的空 acp_session_id"
        );
    }

    #[test]
    fn conversation_hidden_and_rename_sync_both_stores_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let th = serde_json::from_value::<crate::models::ChatThread>(serde_json::json!({
            "id":"ct1","source":"kimi-code","title":"旧线程名","workdir":"/repo",
            "created_at":"2026-01-01T00:00:00+00:00","updated_at":"2026-01-01T00:00:00+00:00","acp_session_id":"ns1"
        })).unwrap();
        store.create_thread(&th).unwrap();
        let s1: crate::models::ActivitySession = serde_json::from_value(serde_json::json!({
            "source":"kimi-code","session_id":"ns1","workdir":"/repo","workdir_normalized":"/repo",
            "updated_at":"2026-01-02T00:00:00+00:00","title":"原生旧名"
        })).unwrap();
        store.replace_source("kimi-code", &[s1], Some("fp"), "2026-01-02T00:00:00+00:00").unwrap();
        {
            let conn = store.connection.lock().unwrap();
            conn.execute("INSERT INTO session_overlays (source,session_id,title_override,hidden,group_id,updated_at) VALUES ('kimi-code','ns1',NULL,0,'grp-keep','t') ON CONFLICT(source,session_id) DO UPDATE SET group_id='grp-keep'", []).unwrap();
        }
        store.set_conversation_hidden(Some("ct1"), Some(("kimi-code", "ns1")), true).unwrap();
        assert!(store.list_threads(100).unwrap().iter().all(|t| t.id != "ct1"));
        assert_eq!(store.list_sessions(&SessionFilter { hidden: Some(true), limit: 50, ..Default::default() }).unwrap().len(), 1);
        store.set_conversation_hidden(Some("ct1"), Some(("kimi-code", "ns1")), false).unwrap();
        assert!(store.list_threads(100).unwrap().iter().any(|t| t.id == "ct1"));
        assert!(store.list_sessions(&SessionFilter { hidden: Some(false), limit: 50, ..Default::default() }).unwrap().iter().any(|s| s.session_id == "ns1"));
        store.rename_conversation(Some("ct1"), Some(("kimi-code", "ns1")), "统一新名", "2026-01-03T00:00:00+00:00").unwrap();
        assert_eq!(store.get_thread("ct1").unwrap().unwrap().title, "统一新名");
        let got = store.get_session("kimi-code", "ns1").unwrap().unwrap();
        assert_eq!(got.title.as_deref(), Some("统一新名"));
        assert_eq!(got.group_id.as_deref(), Some("grp-keep"));
    }

}
