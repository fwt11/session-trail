//! adapters/mimo_code.py 的 Rust 对应物（逐条对齐解析语义）。
//!
//! MiMo Code（小米 mimocode）真机 0.1.18 探测（2026-12-26）：
//! - 数据根：`MIMOCODE_HOME`（绝对路径）→ `<home>/data`；否则 XDG data home
//!   → `~/.local/share/mimocode`（Windows：`%LOCALAPPDATA%/mimocode`）。
//!   与 mimocode 自身 `Path.data` 解析一致（探针 `mimo debug paths`）。
//! - 库：`<data>/mimocode.db`（SQLite）；`MIMOCODE_DB` 可覆盖。
//! - 表：`session`（元数据）/ `message`（role 在 data JSON）/ `part`（正文分片）。
//! - `parent_id` 非空的是 agent 内部子代理的子会话，不是用户对话 → 跳过。
//!
//! 正文只取 `type=text` 且非 synthetic 的部件（synthetic 是 CLI 注入的
//! system-reminder，属于系统噪声）。

use std::path::{Path, PathBuf};

use rusqlite::types::Value as SqlValue;
use serde_json::Value;

use crate::models::{
    ActivitySession, AdapterStatus, ConversationContent, ConversationMessage, ResumePlan,
};
use super::jsonl_utils::{fingerprint_paths, to_utc_iso};
use super::sqlite_utils::{open_readonly, sqlite_error_status, sql_to_json};
use super::{Adapter, ScanResult};

pub struct MimoCodeAdapter {
    home: PathBuf,
    /// 测试注入的数据根（生产恒为 None → 走环境/平台默认解析）。
    root_override: Option<PathBuf>,
}

impl MimoCodeAdapter {
    pub fn new(home: &Path) -> Self {
        MimoCodeAdapter {
            home: home.to_path_buf(),
            root_override: None,
        }
    }

    /// 测试专用：固定数据根（避开本机 XDG_DATA_HOME 等环境变量）。
    #[cfg(test)]
    pub(crate) fn with_root(home: &Path, root: PathBuf) -> Self {
        MimoCodeAdapter {
            home: home.to_path_buf(),
            root_override: Some(root),
        }
    }

    /// 数据根（<data>）：MIMOCODE_HOME → XDG_DATA_HOME → 平台默认。
    fn root(&self) -> PathBuf {
        if let Some(root) = &self.root_override {
            return root.clone();
        }
        resolve_root(
            &self.home,
            std::env::var("MIMOCODE_HOME").ok().as_deref(),
            std::env::var("XDG_DATA_HOME").ok().as_deref(),
        )
    }

    fn database_path(&self) -> PathBuf {
        resolve_database_path(
            &self.root(),
            std::env::var("MIMOCODE_DB").ok().as_deref(),
        )
    }

    /// 会话行 → ActivitySession（缺 workdir 或 updated_at 视为坏行）
    #[allow(clippy::too_many_arguments)]
    fn build_record(
        &self,
        session_id: &str,
        workdir: Option<String>,
        title: Option<String>,
        created: Option<SqlValue>,
        updated: Option<SqlValue>,
        additions: Option<i64>,
        deletions: Option<i64>,
        files_changed: Option<i64>,
        archived: bool,
        fingerprint: &str,
        now: &str,
    ) -> Result<ActivitySession, ()> {
        let workdir = workdir.filter(|value| !value.is_empty());
        let updated_raw = updated.clone();
        let (Some(workdir), Some(updated_raw)) = (workdir, updated_raw) else {
            return Err(());
        };
        let updated = to_utc_iso(&sql_to_json(&updated_raw)).ok_or(())?;
        let created = created
            .as_ref()
            .filter(|value| !matches!(value, SqlValue::Null))
            .map(sql_to_json)
            .and_then(|value| to_utc_iso(&value));
        let title = title.filter(|value| !value.is_empty());
        Ok(ActivitySession {
            group_id: None,
            source: self.source().to_string(),
            session_id: session_id.to_string(),
            workdir,
            title: title.clone(),
            title_source: if title.is_some() { "native" } else { "fallback" }.to_string(),
            created_at: created,
            updated_at: updated,
            additions,
            deletions,
            files_changed,
            source_locator: self.database_path().to_string_lossy().into_owned(),
            resume_kind: "cli".to_string(),
            resume_ref: Some(session_id.to_string()),
            archived,
            adapter_version: self.adapter_version(),
            source_fingerprint: fingerprint.to_string(),
            last_scanned_at: now.to_string(),
            workdir_normalized: String::new(),
            source_missing: false,
        })
    }

    /// message/part 两表 → 正文（role 在 message.data，正文在 part.data）
    fn messages_from_database(&self, session_id: &str) -> Option<ConversationContent> {
        let connection = open_readonly(&self.database_path()).ok()?;
        let mut statement = connection
            .prepare(
                "SELECT id, time_created, data FROM message \
                 WHERE session_id=? ORDER BY time_created",
            )
            .ok()?;
        let rows = statement
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, SqlValue>(0)?,
                    row.get::<_, Option<SqlValue>>(1)?,
                    row.get::<_, SqlValue>(2)?,
                ))
            })
            .ok()?;
        let rows = rows.collect::<Result<Vec<_>, _>>().ok()?;
        let mut part_statement = connection
            .prepare("SELECT message_id, data FROM part WHERE session_id=? ORDER BY time_created")
            .ok()?;
        let part_rows = part_statement
            .query_map([session_id], |row| {
                Ok((row.get::<_, SqlValue>(0)?, row.get::<_, SqlValue>(1)?))
            })
            .ok()?;
        let part_rows = part_rows.collect::<Result<Vec<_>, _>>().ok()?;
        let mut parts: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for (message_id, raw) in part_rows {
            let Some(payload) = load_json(&raw) else { continue };
            let text = part_text(&payload);
            if !text.is_empty() {
                let key = sql_to_json(&message_id).to_string().trim_matches('"').to_string();
                parts.entry(key).or_default().push(text);
            }
        }
        let mut messages: Vec<ConversationMessage> = Vec::new();
        for (message_id, created, raw) in rows {
            let Some(payload) = load_json(&raw) else { continue };
            let Some(role) = payload.get("role").and_then(Value::as_str) else {
                continue;
            };
            if role != "user" && role != "assistant" {
                continue;
            }
            let key = sql_to_json(&message_id).to_string().trim_matches('"').to_string();
            let text = parts.get(&key).map(|items| items.join("\n")).unwrap_or_default();
            if text.is_empty() {
                continue;
            }
            messages.push(ConversationMessage {
                role: role.to_string(),
                text,
                timestamp: created
                    .as_ref()
                    .map(sql_to_json)
                    .and_then(|value| to_utc_iso(&value)),
                kind: "text".to_string(),
            });
        }
        Some(ConversationContent {
            messages,
            truncated: false,
        })
    }
}

/// 数据根解析（对齐 mimocode 自身 `Path.data`）：
/// MIMOCODE_HOME（必须是绝对路径）→ <home>/data；否则 XDG data home → <xdg>/mimocode；
/// 否则平台默认（Linux/macOS `~/.local/share/mimocode`，Windows `%LOCALAPPDATA%/mimocode`）。
fn resolve_root(home: &Path, mimocode_home: Option<&str>, xdg_data_home: Option<&str>) -> PathBuf {
    if let Some(value) = mimocode_home.filter(|value| !value.is_empty()) {
        let candidate = PathBuf::from(value);
        if candidate.is_absolute() {
            return candidate.join("data");
        }
    }
    if let Some(value) = xdg_data_home.filter(|value| !value.is_empty()) {
        return PathBuf::from(value).join("mimocode");
    }
    #[cfg(windows)]
    {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| home.join("AppData").join("Local"));
        return base.join("mimocode");
    }
    #[cfg(not(windows))]
    {
        home.join(".local/share/mimocode")
    }
}

/// 库路径解析：MIMOCODE_DB（绝对路径直接用，相对路径相对 <data>）→ <data>/mimocode.db
fn resolve_database_path(root: &Path, mimocode_db: Option<&str>) -> PathBuf {
    if let Some(value) = mimocode_db.filter(|value| !value.is_empty()) {
        let candidate = PathBuf::from(value);
        return if candidate.is_absolute() {
            candidate
        } else {
            root.join(candidate)
        };
    }
    root.join("mimocode.db")
}

fn load_json(raw: &SqlValue) -> Option<Value> {
    match raw {
        SqlValue::Text(text) => serde_json::from_str::<Value>(text).ok(),
        other => {
            let value = sql_to_json(other);
            if value.is_object() {
                Some(value)
            } else {
                None
            }
        }
    }
}

/// synthetic 部件是 CLI 注入的系统文本，不属于对话正文。
fn part_text(payload: &Value) -> String {
    if payload.get("type").and_then(Value::as_str) != Some("text")
        || payload.get("synthetic").and_then(Value::as_bool).unwrap_or(false)
    {
        return String::new();
    }
    payload
        .get("text")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_default()
        .to_string()
}

impl Adapter for MimoCodeAdapter {
    fn source(&self) -> &'static str {
        "mimo-code"
    }

    fn watch_roots(&self) -> Vec<(PathBuf, bool)> {
        vec![(
            self.database_path()
                .parent()
                .unwrap_or(Path::new("/"))
                .to_path_buf(),
            false,
        )]
    }

    fn discover(&self) -> AdapterStatus {
        AdapterStatus {
            source: self.source().to_string(),
            kind: if self.database_path().is_file() {
                "ok"
            } else {
                "unavailable"
            }
            .to_string(),
            message: String::new(),
            record_count: 0,
            error_count: 0,
            last_scanned_at: None,
        }
    }

    fn scan(&self, previous_fingerprint: Option<&str>, now: &str) -> Result<ScanResult, String> {
        let discovery = self.discover();
        if discovery.kind == "unavailable" {
            return Ok(ScanResult {
                status: discovery,
                fingerprint: None,
                sessions: Vec::new(),
                changed: true,
            });
        }
        let database_path = self.database_path();
        let wal = PathBuf::from(format!("{}-wal", database_path.to_string_lossy()));
        let mut fingerprint_inputs: Vec<PathBuf> = Vec::new();
        if database_path.is_file() {
            fingerprint_inputs.push(database_path.clone());
        }
        if wal.is_file() {
            fingerprint_inputs.push(wal);
        }
        let fingerprint = fingerprint_paths(&fingerprint_inputs, self.adapter_version())
            .ok_or_else(|| "fingerprint stat failed".to_string())?;
        if Some(fingerprint.as_str()) == previous_fingerprint {
            return Ok(ScanResult::unchanged(discovery, Some(fingerprint)));
        }
        let read_result = (|| -> rusqlite::Result<Vec<ActivitySession>> {
            let connection = open_readonly(&database_path)?;
            let mut statement = connection.prepare(
                "SELECT id, directory, title, time_created, time_updated, \
                 summary_additions, summary_deletions, summary_files, time_archived, \
                 parent_id FROM session",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, SqlValue>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<SqlValue>>(3)?,
                    row.get::<_, Option<SqlValue>>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                    row.get::<_, Option<SqlValue>>(8)?,
                    row.get::<_, Option<SqlValue>>(9)?,
                ))
            })?;
            let rows = rows.collect::<Result<Vec<_>, _>>()?;
            // 消息数为 0 的会话不是一次对话（ACP 预建会在库里留下空会话行）→ 不入列表。
            let mut count_statement = connection
                .prepare("SELECT session_id, COUNT(*) FROM message GROUP BY session_id")?;
            let message_counts: std::collections::HashMap<String, i64> = count_statement
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))?
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .collect();
            let mut built = Vec::new();
            for (
                id,
                directory,
                title,
                created,
                updated,
                additions,
                deletions,
                files_changed,
                archived,
                parent_id,
            ) in rows
            {
                // 子代理会话（parent_id 非空）不是用户对话，跳过。
                if !matches!(parent_id, None | Some(SqlValue::Null)) {
                    continue;
                }
                let session_id = sql_to_json(&id).to_string().trim_matches('"').to_string();
                if message_counts.get(&session_id).copied().unwrap_or(0) == 0 {
                    continue; // 空会话：不是一次对话
                }
                if let Ok(session) = self.build_record(
                    &session_id,
                    directory,
                    title,
                    created,
                    updated,
                    additions,
                    deletions,
                    files_changed,
                    !matches!(archived, None | Some(SqlValue::Null)),
                    &fingerprint,
                    now,
                ) {
                    built.push(session);
                }
            }
            Ok(built)
        })();
        let sessions = match read_result {
            Ok(built) => built,
            Err(error) => {
                return Ok(ScanResult {
                    status: sqlite_error_status(self.source(), &error),
                    fingerprint: None,
                    sessions: Vec::new(),
                    changed: true,
                });
            }
        };
        Ok(ScanResult {
            status: AdapterStatus {
                source: self.source().to_string(),
                kind: "ok".to_string(),
                message: String::new(),
                record_count: sessions.len() as u64,
                error_count: 0,
                last_scanned_at: None,
            },
            fingerprint: Some(fingerprint),
            sessions,
            changed: true,
        })
    }

    fn resume_plan(&self, session: &ActivitySession) -> ResumePlan {
        if session.source_missing
            || session.resume_kind != "cli"
            || session.resume_ref.as_deref().is_none_or(str::is_empty)
        {
            return ResumePlan {
                kind: "none".to_string(),
                workdir: session.workdir.clone(),
                executable: None,
                args: Vec::new(),
                reason: "source unavailable".to_string(),
            };
        }
        ResumePlan {
            kind: "cli".to_string(),
            executable: Some("mimo".to_string()),
            args: vec!["--session".to_string(), session.resume_ref.clone().unwrap_or_default()],
            workdir: session.workdir.clone(),
            reason: String::new(),
        }
    }

    fn read_messages(&self, session: &ActivitySession) -> Option<ConversationContent> {
        if session.source_locator.is_empty() {
            return None;
        }
        self.messages_from_database(&session.session_id)
    }

    fn supports_content(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::fs;

    #[test]
    fn scans_sessions_and_reads_messages() {
        let home = tempfile::tempdir().unwrap();
        let db = home.path().join(".local/share/mimocode/mimocode.db");
        fs::create_dir_all(db.parent().unwrap()).unwrap();
        let adapter = MimoCodeAdapter::with_root(home.path(), db.parent().unwrap().to_path_buf());
        let connection = Connection::open(&db).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE session (id TEXT, directory TEXT, title TEXT, time_created INTEGER,
                     time_updated INTEGER, summary_additions INTEGER, summary_deletions INTEGER,
                     summary_files INTEGER, time_archived INTEGER, parent_id TEXT);
                CREATE TABLE message (id TEXT, session_id TEXT, time_created INTEGER, data TEXT);
                CREATE TABLE part (message_id TEXT, session_id TEXT, time_created INTEGER, data TEXT);
                INSERT INTO session VALUES ('mm1', '/home/u/mm', 'MiMo 会话', 1767225600000,
                    1767229200000, 5, 2, 3, NULL, NULL);
                INSERT INTO session VALUES ('mm2', '/home/u/mm', '子代理会话', 1767225600000,
                    1767229300000, NULL, NULL, NULL, NULL, 'mm1');
                INSERT INTO session VALUES ('mm3', '/home/u/mm', 'Untitled', 1767225600000,
                    1767229400000, NULL, NULL, NULL, NULL, NULL);
                INSERT INTO message VALUES ('m1', 'mm1', 1767225600000, '{\"role\":\"user\"}');
                INSERT INTO part VALUES ('m1', 'mm1', 1767225600000, '{\"type\":\"text\",\"text\":\"提问\"}');
                INSERT INTO message VALUES ('m2', 'mm1', 1767225601000, '{\"role\":\"assistant\"}');
                INSERT INTO part VALUES ('m2', 'mm1', 1767225601000, '{\"type\":\"text\",\"synthetic\":true,\"text\":\"注入\"}');
                INSERT INTO part VALUES ('m2', 'mm1', 1767225602000, '{\"type\":\"text\",\"text\":\"回答\"}');",
            )
            .unwrap();

        let result = adapter.scan(None, "now").unwrap();
        // 子代理会话（parent_id）与空会话（0 消息）都跳过
        assert_eq!(result.sessions.len(), 1);
        let session = &result.sessions[0];
        assert_eq!(session.session_id, "mm1");
        assert_eq!(session.workdir, "/home/u/mm");
        assert_eq!(session.title.as_deref(), Some("MiMo 会话"));
        assert_eq!(session.additions, Some(5));
        assert_eq!(session.files_changed, Some(3));
        assert_eq!(session.resume_kind, "cli");

        let content = adapter.read_messages(session).unwrap();
        assert_eq!(content.messages.len(), 2);
        assert_eq!(content.messages[0].text, "提问");
        assert_eq!(content.messages[1].text, "回答"); // synthetic 跳过

        let plan = adapter.resume_plan(session);
        assert_eq!(plan.executable.as_deref(), Some("mimo"));
        assert_eq!(plan.args, vec!["--session".to_string(), "mm1".to_string()]);
    }

    #[test]
    fn resolves_paths_like_mimocode() {
        let home = PathBuf::from("/home/u");
        // MIMOCODE_HOME 必须是绝对路径 → <home>/data
        assert_eq!(
            resolve_root(&home, Some("/opt/mimo"), None),
            PathBuf::from("/opt/mimo/data")
        );
        // 相对路径的 MIMOCODE_HOME 被忽略（mimocode 自身会抛错）
        assert_eq!(
            resolve_root(&home, Some("relative"), None),
            PathBuf::from("/home/u/.local/share/mimocode")
        );
        // XDG_DATA_HOME 优先于平台默认
        assert_eq!(
            resolve_root(&home, None, Some("/data")),
            PathBuf::from("/data/mimocode")
        );
        // 库路径：MIMOCODE_DB 绝对/相对
        assert_eq!(
            resolve_database_path(Path::new("/data/mimocode"), Some("/tmp/x.db")),
            PathBuf::from("/tmp/x.db")
        );
        assert_eq!(
            resolve_database_path(Path::new("/data/mimocode"), Some("other.db")),
            PathBuf::from("/data/mimocode/other.db")
        );
        assert_eq!(
            resolve_database_path(Path::new("/data/mimocode"), None),
            PathBuf::from("/data/mimocode/mimocode.db")
        );
    }
}
