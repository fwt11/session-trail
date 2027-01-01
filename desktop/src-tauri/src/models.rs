//! models.py 的 Rust 对应物：JSON 字段名与 Python `asdict()` 一一对应，
//! 保证同形 API 输出（前端零改动）。

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// models.ActivitySession
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivitySession {
    pub source: String,
    pub session_id: String,
    pub workdir: String,
    pub updated_at: String,
    #[serde(default)]
    pub workdir_normalized: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default = "default_missing")]
    pub title_source: String, // native | fallback | missing
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub additions: Option<i64>,
    #[serde(default)]
    pub deletions: Option<i64>,
    #[serde(default)]
    pub files_changed: Option<i64>,
    #[serde(default)]
    pub source_locator: String,
    #[serde(default = "default_none_kind")]
    pub resume_kind: String, // cli | deep_link | none
    #[serde(default)]
    pub resume_ref: Option<String>,
    #[serde(default)]
    pub source_missing: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default = "default_adapter_version")]
    pub adapter_version: i64,
    #[serde(default)]
    pub source_fingerprint: String,
    #[serde(default)]
    pub last_scanned_at: String,
    /// 用户分组（session_overlays 覆盖层；不属于适配器派生数据）
    #[serde(default)]
    pub group_id: Option<String>,
}

fn default_missing() -> String {
    "missing".to_string()
}

/// 会话分组（session_groups 表行 + 可见成员计数；Rust 版专属功能）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionGroup {
    pub id: String,
    pub name: String,
    pub created_at: String,
    #[serde(default)]
    pub count: i64,
}
fn default_none_kind() -> String {
    "none".to_string()
}
fn default_adapter_version() -> i64 {
    1
}

/// models.AdapterStatus
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterStatus {
    pub source: String,
    pub kind: String, // ok | unavailable | experimental | error | incompatible
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub record_count: u64,
    #[serde(default)]
    pub error_count: u64,
    #[serde(default)]
    pub last_scanned_at: Option<String>,
}

/// models.ConversationMessage
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationMessage {
    pub role: String, // user | assistant | system | tool
    pub text: String,
    #[serde(default)]
    pub timestamp: Option<String>,
    #[serde(default = "default_text_kind")]
    pub kind: String,
}

fn default_text_kind() -> String {
    "text".to_string()
}

/// models.SearchHit
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub source: String,
    pub session_id: String,
    pub seq: i64,
    pub role: String,
    pub snippet: String,
}

/// models.ResumePlan
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumePlan {
    pub kind: String, // cli | deep_link | none
    pub workdir: String,
    #[serde(default)]
    pub executable: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub reason: String,
}

/// models.ConversationContent
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationContent {
    pub messages: Vec<ConversationMessage>,
    #[serde(default)]
    pub truncated: bool,
}

/// models.ChatThread
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatThread {
    pub id: String,
    pub source: String,
    pub title: String,
    pub workdir: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub session_ref: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thinking: Option<String>,
    #[serde(default)]
    pub acp_session_id: Option<String>,
    /// 通用配置选择（ACP configOptions 的 id→value）
    #[serde(default)]
    pub config: serde_json::Map<String, Value>,
    /// 交接溯源："source:session_id" / "source:thread_id"
    #[serde(default)]
    pub parent_ref: Option<String>,
    /// 会话视图（overlay）声明 JSON；"" 表示无视图
    #[serde(default)]
    pub overlay_ref: String,
    /// 置顶标记（P1-3）：true = 该线程在左栏「置顶对话」分区汇总；仍留在原项目位置。
    #[serde(default)]
    pub pinned: bool,
    /// 装饰性 emoji 标记（P1-3）：纯装饰，不影响功能识别。
    #[serde(default)]
    pub emoji: Option<String>,
    #[serde(default)]
    pub last_read_timeline_seq: i64,
    #[serde(default)]
    pub last_turn_outcome: Option<String>,
}

/// models.ChatMessage
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: i64,
    pub thread_id: String,
    pub role: String,
    pub text: String,
    pub created_at: String,
    /// 附件清单：[{name, path, mime, kind}]（kind: image | file）
    #[serde(default)]
    pub attachments: Vec<Value>,
    /// 思考过程原文
    #[serde(default)]
    pub thinking: String,
    /// 按时间顺序交错的回合块：[{type: "thought"|"tool"|"text", ...}]
    #[serde(default)]
    pub blocks: Vec<Value>,
    /// 助手回合耗时（毫秒；收束时写入；旧消息/null → 前端省略耗时）
    #[serde(default)]
    pub duration_ms: Option<i64>,
    /// 插话投递方式（queue_turn/native_steer/native_prompt）；None=普通提问
    #[serde(default)]
    pub steer_kind: Option<String>,
    /// 插话状态（queued/sending/consumed/dispatched）；None=普通提问
    #[serde(default)]
    pub steer_state: Option<String>,
    /// 插话被 agent 接收的时刻（ISO）；None=尚未送达
    #[serde(default)]
    pub steer_consumed_at: Option<String>,
    #[serde(default)]
    pub timeline_seq: Option<i64>,
    #[serde(default)]
    pub turn_id: Option<String>,
    #[serde(default)]
    pub segment_closed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationSummary {
    pub key: String,
    pub thread_id: Option<String>,
    pub native_session_id: Option<String>,
    pub native: Option<ActivitySession>,
    pub source: String,
    pub origin: String,
    pub title: String,
    pub workdir: String,
    pub project_root: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub hidden: bool,
    pub pinned: bool,
    pub emoji: Option<String>,
    pub group_id: Option<String>,
    pub additions: Option<i64>,
    pub deletions: Option<i64>,
    pub files_changed: Option<i64>,
    pub approvals_pending: i64,
    pub is_running: bool,
    #[serde(default)]
    pub unread: bool,
    #[serde(default)]
    pub last_turn_outcome: Option<String>,
    #[serde(default)]
    pub attention_reasons: Vec<String>,
}

/// models.SessionFilter
#[derive(Debug, Clone, Deserialize)]
pub struct SessionFilter {
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub workdir: Option<String>,
    /// 项目子树过滤：匹配 workdir_normalized == root 或以 "root/" 开头的目录
    #[serde(default)]
    pub workdir_tree: Option<String>,
    /// 排除已被可见应用内对话（acp_session_id / session_ref）覆盖的原生会话
    #[serde(default)]
    pub exclude_linked_threads: bool,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    /// None=默认（只看可见）；Some(true)=只看隐藏；Some(false)=显式只看可见
    #[serde(default)]
    pub hidden: Option<bool>,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

// 手写 Default：limit 须与 serde 默认一致（200）；derive(Default) 会给 0，
// 导致 LIMIT 0 查空——Python SessionFilter() 的默认即 200。
impl Default for SessionFilter {
    fn default() -> Self {
        Self {
            since: None,
            until: None,
            sources: Vec::new(),
            workdir: None,
            workdir_tree: None,
            exclude_linked_threads: false,
            query: None,
            group: None,
            hidden: None,
            limit: default_limit(),
            offset: 0,
        }
    }
}

fn default_limit() -> i64 {
    200
}

/// models._normalize_path：规范化工作目录（POSIX 语义；Windows 追加小写归一）。
/// 对齐 os.path.normpath(os.path.expanduser(value)) 的可观察行为。
pub fn normalize_path(value: &str) -> String {
    let expanded = if value == "~" {
        dirs::home_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| value.to_string())
    } else if let Some(rest) = value.strip_prefix("~/") {
        match dirs::home_dir() {
            Some(home) => format!("{}/{}", home.to_string_lossy(), rest),
            None => value.to_string(),
        }
    } else {
        value.to_string()
    };
    #[allow(unused_mut)] // windows 分支转小写需要 mut
    let mut normalized = normpath_posix(&expanded);
    #[cfg(windows)]
    {
        normalized = normalized.to_lowercase();
    }
    normalized
}

/// posixpath.normpath 的等价实现：折叠 `//`、去除 `.`、解析 `..`、去尾斜杠。
/// 根相对路径（不以 / 开头）不去掉前导 `..`。
fn normpath_posix(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for component in path.split('/') {
        match component {
            "" | "." => continue,
            ".." => {
                match parts.last() {
                    Some(&"..") if !absolute => parts.push(".."),
                    Some(_) => {
                        parts.pop();
                    }
                    None if !absolute => parts.push(".."),
                    None => {}
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normpath_matches_posix_semantics() {
        assert_eq!(normpath_posix("/a/b/../c"), "/a/c");
        assert_eq!(normpath_posix("/a//b///c/"), "/a/b/c");
        assert_eq!(normpath_posix("./a/./b"), "a/b");
        assert_eq!(normpath_posix("../a"), "../a");
        assert_eq!(normpath_posix("/.."), "/");
        assert_eq!(normpath_posix(""), ".");
        assert_eq!(normpath_posix("."), ".");
    }

    #[test]
    fn normalize_path_expands_home() {
        if let Some(home) = dirs::home_dir() {
            assert_eq!(normalize_path("~/work"), format!("{}/work", home.to_string_lossy()));
        }
    }
}
