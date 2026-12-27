//! acp.py 的 Rust 对应物：ACP（Agent Client Protocol）客户端。
//!
//! JSON-RPC 2.0 over stdio（ndjson）。一个 AcpClient = 一个 agent 子进程
//! + 一个会话。方言要点（kimi 2.8.1 真机实测）：
//! - initialize → session/new → {sessionId, configOptions}
//! - session/prompt 阻塞至 stopReason；更新经通知推送
//! - session/request_permission（需回复 outcome）→ 交互审批
//!
//! Rust 结构：读循环在独立 tokio task；请求-响应用 oneshot 配对；
//! 更新/权限/关闭经 mpsc 通道交 ChatManager 分发；权限决策经
//! `reply_permission` 回写 stdin（绝不能阻塞读循环）。

use std::collections::{BTreeMap, HashMap, VecDeque};

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::sync::oneshot;

pub const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(20);
pub const SESSION_TIMEOUT: Duration = Duration::from_secs(30);
pub const PROTOCOL_VERSION: i64 = 1;
/// 每个 ACP 连接保留的最近 wire 摘要条数（排障用，不落聊天消息）
pub const WIRE_LOG_LIMIT: usize = 400;
const STDERR_TAIL_LIMIT: usize = 20;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct AcpError(pub String);

/// 协议级会话阶段：与 Zed 的 state_update 语义对齐，但只保留我们实际用到的四种。
/// `Unreported` 表示 agent 未上报状态——绝不等同于「空闲」或「无后台任务」。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpPhase {
    Running,
    RequiresAction,
    Idle,
    /// agent 明确报告「已无法再观察这项工作」（ACP v2 unknown 态）。
    /// 它既不是 idle（工作可能还在跑），也不是 Unreported（agent 是主动说的）。
    Unknown,
    Unreported,
}

impl Default for AcpPhase {
    fn default() -> Self {
        AcpPhase::Unreported
    }
}

/// 协议态名称 → 相位。未知名字一律 None（由调用方决定是「未上报」还是别的）。
/// unknown 是 v2 的显式态：必须单独认出来，不能混进 Unreported。
fn phase_from_name(name: &str) -> Option<AcpPhase> {
    match name {
        "running" | "Running" => Some(AcpPhase::Running),
        "requires_action" | "RequiresAction" => Some(AcpPhase::RequiresAction),
        "idle" | "Idle" => Some(AcpPhase::Idle),
        "unknown" | "Unknown" => Some(AcpPhase::Unknown),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AcpBackgroundItem {
    pub kind: String,
    pub id: String,
    pub label: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct AcpSessionState {
    pub phase: AcpPhase,
    pub stop_reason: Option<String>,
    /// None = agent 未上报后台工作列表；Some(vec![]) = 明确报告没有后台工作
    pub background: Option<Vec<AcpBackgroundItem>>,
    pub state_reported: bool,
    /// 客观事实：尚未收到终态的 tool_call（按 tool_call_update 终态实时移除）
    pub unfinished_tools: Vec<AcpBackgroundItem>,
    /// 最近一次 state_update 的到达时刻（界面显示「状态更新于 …」用）
    pub last_state_at: Option<String>,
}

/// initialize 握手拿到的 agent 能力快照（阶段 0 取证 / 后续能力驱动的依据）
#[derive(Clone, Debug, Default, Serialize)]
pub struct AcpCapabilities {
    pub protocol_version: Option<i64>,
    pub agent_capabilities: Value,
    pub session_capabilities: Value,
    pub prompt_capabilities: Value,
}

#[allow(dead_code)] // wire 摘要留待调试视图/导出接入
#[derive(Clone, Debug)]
pub struct WireEvent {
    pub direction: &'static str,
    pub summary: String,
}

impl AcpError {
    /// 把原始 JSON-RPC 错误转换为可展示、可分类的文案，不再把裸 JSON 塞进聊天气泡。
    /// 借鉴 Zed 对 -32603 `data.details` 与取消引发 abort 的分类思路，独立实现。
    pub fn from_rpc_error(error: &Value, cancel_requested: bool) -> Self {
        let code = error.get("code").and_then(Value::as_i64);
        let details = error
            .get("data")
            .and_then(|data| data.get("details"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let text = details.or(message).unwrap_or("unknown error");
        let folded = text.to_ascii_lowercase();
        if cancel_requested
            && (folded.contains("abort")
                || folded.contains("cancel")
                || folded.contains("stop")
                || code == Some(-32603))
        {
            return AcpError("已取消：agent 已中止当前回合".to_string());
        }
        if code == Some(-32002) || folded.contains("session not found") || folded.contains("resource not found") {
            return AcpError("agent 报告会话不存在（Session not found），需重新建立会话".to_string());
        }
        if folded.contains("auth") || folded.contains("unauthorized") || folded.contains("401") {
            return AcpError(format!("agent 认证失败：{}", truncate_chars(text, 160)));
        }
        match code {
            Some(-32603) => AcpError(format!("agent 内部错误：{}", truncate_chars(text, 160))),
            Some(code) => AcpError(format!(
                "agent 返回错误（code={code}）：{}",
                truncate_chars(text, 160)
            )),
            None => AcpError(format!("agent 返回错误：{}", truncate_chars(text, 160))),
        }
    }

    /// 供上层按错误类别做状态决策，而不是解析错误文本
    #[allow(dead_code)]
    pub fn kind_hint(&self) -> Option<&'static str> {
        let text = self.0.as_str();
        if text.starts_with("已取消") {
            Some("cancelled")
        } else if text.contains("会话不存在") {
            Some("session_not_found")
        } else if text.contains("认证失败") {
            Some("auth_required")
        } else {
            None
        }
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// 解析 state_update 的 state 字段，兼容 v1 字符串态与 v2 结构化态
fn parse_state_update(update: &Value) -> Option<(AcpPhase, Option<String>, Option<Vec<AcpBackgroundItem>>)> {
    let state = update.get("state")?;
    let (phase, payload) = match state {
        Value::String(name) => (
            phase_from_name(name.as_str()).unwrap_or(AcpPhase::Unreported),
            update.clone(),
        ),
        Value::Object(map) => {
            // serde 外部标记枚举：{"Idle": {"stopReason": ..., "background": [...]}}
            let (name, body) = map.iter().next()?;
            let phase = phase_from_name(name.as_str()).unwrap_or(AcpPhase::Unreported);
            let mut body = body.clone();
            if !body.is_object() {
                body = Value::Object(serde_json::Map::new());
            }
            // 兼容把 stopReason/background 直接放在 state 对象里的方言
            if body.get("stopReason").is_none() {
                if let Some(reason) = map.get("stopReason") {
                    body["stopReason"] = reason.clone();
                }
            }
            if body.get("background").is_none() {
                if let Some(bg) = map.get("background") {
                    body["background"] = bg.clone();
                }
            }
            (phase, body)
        }
        _ => return None,
    };
    let stop_reason = payload
        .get("stopReason")
        .and_then(|reason| {
            reason.as_str().map(String::from).or_else(|| {
                reason
                    .as_object()
                    .and_then(|obj| obj.keys().next())
                    .cloned()
            })
        })
        .map(|reason| reason.to_ascii_lowercase());
    let background = payload.get("background").and_then(parse_background_items);
    Some((phase, stop_reason, background))
}

/// 解析 background 列表项。兼容三种方言：
/// - v2 扁平：`{"type":"tool_call","toolCallId":"tc1"}`、`{"type":"terminal","terminalId":"t1"}`、
///   `{"type":"subagent","sessionId":"sess_child"}`（子会话用 sessionId 标识）
/// - v1 包装：`{"ToolCall":{"toolCallId":"tc1","title":"…"}}`
/// - 未知类型：`{"type":"whatever", …}`——照样算一项（规范：未知项不使列表失效）
fn parse_background_items(value: &Value) -> Option<Vec<AcpBackgroundItem>> {
    let array = value.as_array()?;
    let mut items = Vec::new();
    for entry in array {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let (kind, body) = if obj.len() == 1 {
            let Some((key, body)) = obj.iter().next() else {
                continue;
            };
            if key == "type" || key == "kind" {
                // 扁平形状但只带类型字段：类型取它自己的值，body 仍是整项
                (body.as_str().unwrap_or("other"), entry)
            } else {
                (key.as_str(), body)
            }
        } else {
            (
                obj.get("kind")
                    .or_else(|| obj.get("type"))
                    .and_then(Value::as_str)
                    .unwrap_or("other"),
                entry,
            )
        };
        let id = body
            .get("toolCallId")
            .or_else(|| body.get("terminalId"))
            .or_else(|| body.get("sessionId"))
            .or_else(|| body.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let label = body
            .get("title")
            .or_else(|| body.get("name"))
            .and_then(Value::as_str)
            .map(String::from);
        items.push(AcpBackgroundItem {
            kind: match kind {
                "ToolCall" | "tool_call" => "tool_call",
                "Terminal" | "terminal" => "terminal",
                "Subagent" | "subagent" => "subagent",
                _ => "other",
            }
            .to_string(),
            id,
            label,
        });
    }
    Some(items)
}

/// agent 登记的子会话（ACP v2 subagent_update）。
///
/// 子会话是「有自己 sessionId 的会话」：它的更新、工具调用、计划都是它自己的，
/// 不能记到父会话头上——父子的 toolCallId 是各自作用域内的（规范：同名的
/// `call_001` 在父会话和子会话里是两个不同的工具调用）。
#[derive(Clone, Debug, Default, Serialize)]
pub struct AcpSubagent {
    /// 子会话自己的 sessionId（连接内唯一）
    pub session_id: String,
    /// 直属父会话（外层 params.sessionId）；嵌套时是子会话的子会话
    pub parent_session_id: String,
    /// 父给子起的显示名（null = 清空，之后由客户端自己取兜底名）
    pub title: Option<String>,
    /// 父对子角色的描述
    pub description: Option<String>,
    /// 子会话的前台态：None = 没有已确认的状态（**不代表 idle**）
    pub phase: Option<AcpPhase>,
    pub stop_reason: Option<String>,
    /// 子会话的工作目录（null = 继承父会话的）
    pub cwd: Option<String>,
    /// 附加目录（null = 继承父会话的；[] = 明确没有）
    pub additional_directories: Option<Vec<String>>,
    /// capabilities.cancel 是否为对象——规范里子会话唯一的能力
    pub can_cancel: bool,
    /// 子会话未收束的工具调用
    pub tools: Vec<AcpBackgroundItem>,
    /// 子会话自己上报的后台工作
    pub background: Option<Vec<AcpBackgroundItem>>,
    /// 子会话的助手正文（节选预览）
    pub preview: String,
    /// 子会话收到的会话间消息（父子互发）
    pub messages: Vec<String>,
    /// 子会话当前模式
    pub current_mode_id: Option<String>,
    /// 子会话上报的执行计划
    pub plans: Vec<AcpPlan>,
    /// 子会话上报的配置列表
    pub config_options: Vec<Value>,
    /// 子会话上报的上下文用量
    pub usage: Option<AcpUsage>,
    /// 子会话是否上报过状态（区分「没报过」与「报过 unknown」）
    pub state_reported: bool,
    /// 最近一次状态上报时刻
    pub last_state_at: Option<String>,
}

/// subagent_update 的补丁：除 sessionId 外，**每个字段都是补丁**
/// ——省略 = 不变，null = 清空，有值 = 整体替换（规范明写，不是增量合并）。
#[derive(Clone, Debug, Default)]
pub struct AcpSubagentPatch {
    pub session_id: String,
    pub parent_session_id: String,
    pub title: Option<Value>,
    pub description: Option<Value>,
    pub state: Option<Value>,
    pub cwd: Option<Value>,
    pub additional_directories: Option<Value>,
    pub capabilities: Option<Value>,
}

/// 补丁里的字符串字段：null 清空，字符串整体替换，其它类型不动。
fn patch_string(current: &mut Option<String>, value: &Value) {
    match value {
        Value::Null => *current = None,
        Value::String(text) => *current = Some(text.clone()),
        _ => {}
    }
}

/// 补丁里的目录列表：null 清空（回到继承父会话），数组整体替换（不合并）。
fn patch_directories(current: &mut Option<Vec<String>>, value: &Value) {
    match value {
        Value::Null => *current = None,
        Value::Array(items) => {
            *current = Some(
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(String::from))
                    .collect(),
            )
        }
        _ => {}
    }
}

impl AcpSubagent {
    /// 把 subagent_update 的补丁落到登记记录上。
    pub fn apply_patch(&mut self, patch: &AcpSubagentPatch) {
        if !patch.session_id.is_empty() {
            self.session_id = patch.session_id.clone();
        }
        if !patch.parent_session_id.is_empty() {
            self.parent_session_id = patch.parent_session_id.clone();
        }
        if let Some(value) = &patch.title {
            patch_string(&mut self.title, value);
        }
        if let Some(value) = &patch.description {
            patch_string(&mut self.description, value);
        }
        if let Some(value) = &patch.state {
            self.apply_state_patch(value);
        }
        if let Some(value) = &patch.cwd {
            patch_string(&mut self.cwd, value);
        }
        if let Some(value) = &patch.additional_directories {
            patch_directories(&mut self.additional_directories, value);
        }
        if let Some(value) = &patch.capabilities {
            self.apply_capabilities(value);
        }
    }

    /// state 整体替换：字段内容是子会话 state_update 的同一份快照（去掉 sessionUpdate）。
    /// 清空 = 「没有已确认的状态」，**不是** idle。
    fn apply_state_patch(&mut self, value: &Value) {
        match value {
            Value::Null => {
                self.phase = None;
                self.stop_reason = None;
            }
            Value::String(name) => {
                self.phase = phase_from_name(name);
                self.stop_reason = None;
            }
            Value::Object(_) => {
                self.phase = value
                    .get("state")
                    .and_then(Value::as_str)
                    .and_then(phase_from_name);
                self.stop_reason = value
                    .get("stopReason")
                    .and_then(Value::as_str)
                    .map(|reason| reason.to_ascii_lowercase());
            }
            _ => {}
        }
    }

    /// capabilities 整体替换、**不合并**：省略或 null 的 cancel = 不支持。
    /// 从未上报过 capabilities 的子会话：什么都不允许。
    fn apply_capabilities(&mut self, value: &Value) {
        match value {
            Value::Null => self.can_cancel = false,
            Value::Object(obj) => {
                self.can_cancel = obj.get("cancel").is_some_and(|item| item.is_object());
            }
            _ => {}
        }
    }

    /// 子会话的可读名字：父给的名字 → 会话 id。
    pub fn display_name(&self) -> String {
        self.title
            .clone()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| self.session_id.clone())
    }
}

/// 解析 subagent_update：外层 sessionId 是父，update.sessionId 是子。
/// 子会话 id 必填——没有它就无从登记。
pub fn parse_subagent_update(
    update: &Value,
    parent_session_id: Option<&str>,
) -> Option<AcpSubagentPatch> {
    let session_id = update
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())?
        .to_string();
    let mut patch = AcpSubagentPatch {
        session_id,
        parent_session_id: parent_session_id.unwrap_or_default().to_string(),
        ..Default::default()
    };
    let Some(obj) = update.as_object() else {
        return Some(patch);
    };
    patch.title = obj.get("title").cloned();
    patch.description = obj.get("description").cloned();
    patch.state = obj.get("state").cloned();
    patch.cwd = obj.get("cwd").cloned();
    patch.additional_directories = obj.get("additionalDirectories").cloned();
    patch.capabilities = obj.get("capabilities").cloned();
    Some(patch)
}

/// 会话间消息（ACP v2 session_message / session_message_chunk）。
/// 父子互发消息靠 senderSessionId / recipientSessionId 归属；
/// messageId 与 senderMessageId 让两个视图能互相引用。
#[derive(Clone, Debug, Default)]
pub struct AcpSessionMessage {
    pub message_id: Option<String>,
    pub sender_session_id: Option<String>,
    pub recipient_session_id: Option<String>,
    pub sender_message_id: Option<String>,
    pub content: Vec<Value>,
}

impl AcpSessionMessage {
    /// 消息正文（只取文本块）
    pub fn text(&self) -> String {
        self.content
            .iter()
            .filter_map(|block| {
                block
                    .get("text")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        block
                            .get("content")
                            .and_then(|inner| inner.get("text"))
                            .and_then(Value::as_str)
                    })
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// 解析 session_message / session_message_chunk。
pub fn parse_session_message(update: &Value) -> Option<AcpSessionMessage> {
    let content = match update.get("content") {
        Some(Value::Array(items)) => items.clone(),
        Some(other) if !other.is_null() => vec![other.clone()],
        _ => Vec::new(),
    };
    let message_id = update
        .get("messageId")
        .and_then(Value::as_str)
        .map(String::from);
    if content.is_empty() && message_id.is_none() {
        return None;
    }
    Some(AcpSessionMessage {
        message_id,
        sender_session_id: update
            .get("senderSessionId")
            .and_then(Value::as_str)
            .map(String::from),
        recipient_session_id: update
            .get("recipientSessionId")
            .and_then(Value::as_str)
            .map(String::from),
        sender_message_id: update
            .get("senderMessageId")
            .and_then(Value::as_str)
            .map(String::from),
        content,
    })
}

/// 会话归属：根会话（前台）还是子会话
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionScope {
    Root,
    Child(String),
}

/// 工具调用的收束：终态移除，未收束的登记 / 改名
fn apply_tool_call(
    items: &mut Vec<AcpBackgroundItem>,
    id: &str,
    status: &str,
    title: Option<String>,
) {
    if matches!(status, "completed" | "cancelled" | "failed") {
        items.retain(|item| item.id != id);
    } else if let Some(existing) = items.iter_mut().find(|item| item.id == id) {
        if title.is_some() {
            existing.label = title;
        }
    } else {
        items.push(AcpBackgroundItem {
            kind: "tool_call".to_string(),
            id: id.to_string(),
            label: title,
        });
    }
}

/// agent 上报的执行计划（ACP v2 plan_update / plan_removed）
#[derive(Clone, Debug, Default, Serialize)]
pub struct AcpPlan {
    pub plan_id: String,
    /// items（条目式）/ markdown（整篇）/ 其它自定义类型（按原样保留）
    pub kind: String,
    pub entries: Vec<AcpPlanEntry>,
    /// markdown 计划的正文（items 计划为 None）
    pub content: Option<String>,
    /// markdown 计划对应的文件路径（可选）
    pub path: Option<String>,
}

/// 计划条目：内容 / 优先级 / 状态
#[derive(Clone, Debug, Default, Serialize)]
pub struct AcpPlanEntry {
    pub content: String,
    pub priority: String,
    pub status: String,
}

/// 解析 plan_update：planId 必填；type 决定是条目式还是 markdown 式。
/// 规范：每次 plan_update 都**整体替换**该 planId 的计划（哪怕 type 变了）；
/// 空 entries 即把这个计划清空。
pub fn parse_plan_update(update: &Value) -> Option<AcpPlan> {
    let plan = update.get("plan")?;
    let plan_id = plan.get("planId").and_then(Value::as_str)?.trim().to_string();
    if plan_id.is_empty() {
        return None;
    }
    let kind = plan
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("items")
        .to_string();
    let entries = plan
        .get("entries")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|entry| {
                    let content = entry
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if content.is_empty() {
                        return None;
                    }
                    Some(AcpPlanEntry {
                        content,
                        priority: entry
                            .get("priority")
                            .and_then(Value::as_str)
                            .unwrap_or("medium")
                            .to_string(),
                        status: entry
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("pending")
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let content = plan.get("content").and_then(Value::as_str).map(String::from);
    let path = plan.get("path").and_then(Value::as_str).map(String::from);
    Some(AcpPlan {
        plan_id,
        kind,
        entries,
        content,
        path,
    })
}

/// plan_removed：只认 planId；未知的 planId 必须忽略
pub fn parse_plan_removed(update: &Value) -> Option<String> {
    let plan_id = update.get("planId").and_then(Value::as_str)?.trim().to_string();
    if plan_id.is_empty() {
        None
    } else {
        Some(plan_id)
    }
}

/// 读循环分发的事件：更新载荷 / 权限请求（需回复 outcome）/ 进程关闭。
#[derive(Debug)]
pub enum AcpEvent {
    #[allow(dead_code)] // session/update 走同步回调时的备用通道
    Update(Value),
    Permission { request_id: i64, params: Value },
    Closed,
}

pub struct AcpClient(Arc<Inner>);

/// 更新回调：(thread 标签, 会话 id, 更新体)
/// 会话 id 是外层 params.sessionId——**必须带着它**，否则子会话的更新会被
/// 算到父会话头上（规范要求「携带子 sessionId 的通知归属该子会话」）。
pub type UpdateCallback = Arc<dyn Fn(&str, Option<&str>, &Value) + Send + Sync>;

/// Agent 上报的上下文用量（P0-2）。
/// 只记录 agent 明确给出的数字：没有上限就不显示上限，绝不估算、绝不臆造。
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct AcpUsage {
    /// 已用 token
    pub used: Option<u64>,
    /// 上下文窗口上限（agent 未上报则缺省）
    pub size: Option<u64>,
}

/// Agent 广播的斜杠命令（ACP available_commands_update）。
///
/// 只保留 agent **自己广告过**的命令：没广播就没有，绝不凭猜测补一份"通用命令表"。
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct AcpCommand {
    /// 命令名（不含前导斜杠）
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// 解析 available_commands_update：字段名各家 agent 不统一
/// （`availableCommands` / `available_commands`），只保留 name 非空的项，
/// 条数封顶防 agent 乱塞。空数组 = 该 agent 没广播任何命令（诚实缺省）。
pub fn parse_available_commands(update: &Value) -> Vec<AcpCommand> {
    const MAX_COMMANDS: usize = 200;
    let source = update
        .get("availableCommands")
        .or_else(|| update.get("available_commands"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    source
        .iter()
        .filter_map(|item| {
            let name = item.get("name").and_then(Value::as_str)?.trim();
            if name.is_empty() {
                return None;
            }
            let description = item
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(String::from);
            Some(AcpCommand {
                name: name.to_string(),
                description,
            })
        })
        .take(MAX_COMMANDS)
        .collect()
}

/// 解析 usage_update：各家 agent 字段名不统一，按已知形态容错取数。
/// 已知形态：`{"usage":{"totalTokens":N}}`、`{"used":N,"size":M}`、
/// `{"usage":{"input_tokens":N,"output_tokens":M}}`。
pub fn parse_usage(update: &Value) -> Option<AcpUsage> {
    let source = update.get("usage").unwrap_or(update);
    let num = |value: Option<&Value>| -> Option<u64> {
        let value = value?;
        value
            .as_u64()
            .or_else(|| value.as_f64().map(|f| f.max(0.0) as u64))
            .or_else(|| value
                .as_str()
                .and_then(|s| s.trim().parse::<u64>().ok()))
    };
    let used = num(source.get("used"))
        .or_else(|| num(source.get("totalTokens")))
        .or_else(|| num(source.get("total_tokens")))
        .or_else(|| {
            let input = num(source.get("input_tokens"))
                .or_else(|| num(source.get("inputTokens")))
                .unwrap_or(0);
            let output = num(source.get("output_tokens"))
                .or_else(|| num(source.get("outputTokens")))
                .unwrap_or(0);
            let cache = num(source.get("cache_read_input_tokens"))
                .or_else(|| num(source.get("cacheReadInputTokens")))
                .unwrap_or(0);
            let total = input + output + cache;
            if total > 0 {
                Some(total)
            } else {
                None
            }
        });
    let size = num(source.get("size"))
        .or_else(|| num(source.get("contextSize")))
        .or_else(|| num(source.get("maxTokens")))
        .or_else(|| num(source.get("max_tokens")));
    if used.is_none() && size.is_none() {
        return None;
    }
    Some(AcpUsage { used, size })
}

struct Inner {
    child: Mutex<Option<Child>>,
    stdin: tokio::sync::Mutex<Option<tokio::process::ChildStdin>>,
    closed: AtomicBool,
    pending: Mutex<HashMap<i64, oneshot::Sender<Value>>>,
    next_id: AtomicI64,
    events: mpsc::UnboundedSender<AcpEvent>,
    /// 读循环内联调用的同步更新回调（保证更新先于响应处理）
    on_update: Mutex<Option<UpdateCallback>>,
    session_id: Mutex<Option<String>>,
    resumed_fallback: AtomicBool,
    /// 本客户端进程是否成功完成过至少一次 prompt（新客户端首回合按恢复注入处理）
    completed_turn: AtomicBool,
    config_options: Mutex<Vec<Value>>,
    modes: Mutex<Option<Value>>,
    permission_reply: mpsc::UnboundedSender<(i64, Value)>,
    cwd: String,
    /// 会话活动计数：每收到 session/update / 审批请求 +1（prompt 看门狗的「进展」信号）
    update_tick: AtomicU64,
    /// 内容活动计数：只有 session/update +1（审批/心跳等控制活动不算）。
    /// 停滞巡检用——agent 把更新攒着不发的窗口（2026-12-08 codebuddy 断流 7 分钟）
    /// 在 update_tick 里被审批请求掩盖，这里才是真实的内容进展。
    content_tick: AtomicU64,
    /// bind_client 绑定线程后设置的 thread_id（读循环同步回调使用）
    on_update_label: Mutex<String>,
    /// initialize 握手能力快照
    capabilities: Mutex<AcpCapabilities>,
    /// 协议级会话状态（由 state_update + tool/terminal 终态驱动）
    state: Mutex<AcpSessionState>,
    /// 子会话登记（subagent_update）：子会话的元数据与它自己的状态都按 sessionId 存，
    /// 不与父会话混在一起
    children: Mutex<BTreeMap<String, AcpSubagent>>,
    /// Agent 最近一次上报的上下文用量（usage_update；只存 agent 明确给出的数字）
    usage: Mutex<Option<AcpUsage>>,
    /// 最近 wire 摘要与 stderr 尾部（排障用，不进聊天消息）
    wire_log: Mutex<VecDeque<WireEvent>>,
    stderr_tail: Mutex<VecDeque<String>>,
    /// 本回合是否已请求取消：用于把 agent 回的 abort 归类为 Cancelled
    cancel_requested: AtomicBool,
    /// 协议状态更新计数（探测 agent 是否上报 state_update 与状态变化频率）
    state_tick: AtomicU64,
}

impl Clone for AcpClient {
    fn clone(&self) -> Self {
        AcpClient(self.0.clone())
    }
}

impl AcpClient {
    /// 启动子进程 + initialize 握手。事件经 `events` 通道交给调用方；
    /// 权限决策经 `reply_permission` 回写。
    pub async fn start(
        command: &[String],
        cwd: &str,
        env: &HashMap<String, String>,
    ) -> Result<(AcpClient, mpsc::UnboundedReceiver<AcpEvent>), AcpError> {
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let (reply_tx, mut reply_rx) = mpsc::unbounded_channel::<(i64, Value)>();

        let mut spawn = Command::new(&command[0]);
        spawn
            .args(&command[1..])
            .current_dir(cwd)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env_clear()
            .envs(env);
        #[cfg(unix)]
        spawn.process_group(0); // 独立进程组：tokio Command 自带方法
        let mut child = spawn
            .spawn()
            .map_err(|error| AcpError(format!("failed to start agent: {error}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AcpError("agent stdin unavailable".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AcpError("agent stdout unavailable".to_string()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| AcpError("agent stderr unavailable".to_string()))?;

        let client = AcpClient(Arc::new(Inner {
            child: Mutex::new(Some(child)),
            stdin: tokio::sync::Mutex::new(Some(stdin)),
            closed: AtomicBool::new(false),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicI64::new(1),
            events: event_tx,
            session_id: Mutex::new(None),
            resumed_fallback: AtomicBool::new(false),
            completed_turn: AtomicBool::new(false),
            config_options: Mutex::new(Vec::new()),
            modes: Mutex::new(None),
            on_update: Mutex::new(None),
            on_update_label: Mutex::new(String::new()),
            capabilities: Mutex::new(AcpCapabilities::default()),
            state: Mutex::new(AcpSessionState::default()),
            children: Mutex::new(BTreeMap::new()),
            usage: Mutex::new(None),
            wire_log: Mutex::new(VecDeque::new()),
            stderr_tail: Mutex::new(VecDeque::new()),
            cancel_requested: AtomicBool::new(false),
            state_tick: AtomicU64::new(0),
            update_tick: AtomicU64::new(0),
            content_tick: AtomicU64::new(0),
            permission_reply: reply_tx,
            cwd: cwd.to_string(),
        }));

        // stderr 泵：Zed 同类做法——agent 崩溃/握手失败时不再只剩 "failed to start"，
        // 可把真实 stderr 尾部带进错误与 wire 日志（不进聊天消息）
        {
            let stderr_inner = client.0.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line).await {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let text = line.trim_end_matches(['\n', '\r']).to_string();
                    if text.is_empty() {
                        continue;
                    }
                    crate::logging::warn(&format!("agent stderr: {}", truncate_chars(&text, 500)));
                    let mut tail = stderr_inner.stderr_tail.lock().unwrap();
                    if tail.len() >= STDERR_TAIL_LIMIT {
                        tail.pop_front();
                    }
                    tail.push_back(text.clone());
                    stderr_inner.record_wire("stderr", truncate_chars(&text, 500));
                }
            });
        }

        // 读循环：响应配对 + 通知分发 + server 请求处理
        let reader_inner = client.0.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    Ok(0) | Err(_) => {
                        #[cfg(test)]
                        eprintln!("[dbg acp] reader EOF");
                        break;
                    }
                    Ok(_) => {}
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(message) = serde_json::from_str::<Value>(trimmed) else {
                    #[cfg(test)]
                    eprintln!("[dbg acp] read non-json: {}", &trimmed[..trimmed.len().min(60)]);
                    continue;
                };
                if !message.is_object() {
                    continue;
                }
                #[cfg(test)]
                eprintln!("[dbg acp] read: method={:?} id={:?}", 
                    message.get("method").and_then(Value::as_str),
                    message.get("id").map(|v| v.to_string()));
                reader_inner.record_wire("in", wire_summary(&message));
                dispatch(&reader_inner, message);
            }
            reader_inner.closed.store(true, Ordering::SeqCst);
            {
                let mut pending = reader_inner.pending.lock().unwrap();
                for (_id, sender) in pending.drain() {
                    let _ = sender.send(Value::Null);
                }
            }
            let _ = reader_inner.events.send(AcpEvent::Closed);
        });

        // 权限决策回写泵：reply 通道 → 写入 stdin
        {
            let pump_inner = client.0.clone();
            tokio::spawn(async move {
                while let Some((request_id, outcome)) = reply_rx.recv().await {
                    let payload = serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": request_id,
                        "result": outcome,
                    });
                    let _ = send_payload(&pump_inner, &payload).await;
                }
            });
        }

        // initialize 握手
        #[cfg(test)]
        eprintln!("[dbg acp] sending initialize");
        let response = client
            .request(
                "initialize",
                &serde_json::json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "clientCapabilities": {
                        "fs": {"readTextFile": false, "writeTextFile": false}
                    },
                }),
                Some(INITIALIZE_TIMEOUT),
            )
            .await?;
        client.0.record_wire("in", wire_summary(&response));
        if response.get("error").is_some_and(|error| !error.is_null()) {
            let detail = AcpError::from_rpc_error(
                response.get("error").unwrap_or(&Value::Null),
                false,
            );
            let stderr_tail = client.stderr_tail_text();
            client.close().await;
            return Err(AcpError(format!(
                "agent initialize failed: {}{}",
                detail.0,
                stderr_tail
                    .map(|tail| format!(" | stderr: {tail}"))
                    .unwrap_or_default()
            )));
        }
        {
            let result = response.get("result").cloned().unwrap_or(Value::Null);
            let mut capabilities = client.0.capabilities.lock().unwrap();
            capabilities.protocol_version = result
                .get("protocolVersion")
                .and_then(Value::as_i64)
                .or(Some(PROTOCOL_VERSION));
            capabilities.agent_capabilities = result
                .get("agentCapabilities")
                .cloned()
                .unwrap_or(Value::Null);
            capabilities.session_capabilities = result
                .get("sessionCapabilities")
                .cloned()
                .unwrap_or(Value::Null);
            capabilities.prompt_capabilities = result
                .get("promptCapabilities")
                .cloned()
                .unwrap_or(Value::Null);
        }
        #[cfg(test)]
        eprintln!("[dbg acp] initialize ok, response null={}", response.is_null());

        Ok((client, event_rx))
    }

    /// 发送请求并等待响应。超时/EOF 返回 `Value::Null`（上层按超时处理）。
    pub async fn request(
        &self,
        method: &str,
        params: &Value,
        timeout: Option<Duration>,
    ) -> Result<Value, AcpError> {
        if self.0.closed.load(Ordering::SeqCst) {
            return Err(AcpError("agent pipe closed".to_string()));
        }
        let request_id = self.0.next_id.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = oneshot::channel();
        self.0.pending.lock().unwrap().insert(request_id, sender);
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "method": method,
            "params": params,
        });
        self.0.record_wire("out", wire_summary(&payload));
        if let Err(error) = send_payload(&self.0, &payload).await {
            self.0.pending.lock().unwrap().remove(&request_id);
            return Err(AcpError(format!("agent pipe closed: {error}")));
        }
        let response = match timeout {
            Some(duration) => match tokio::time::timeout(duration, receiver).await {
                Ok(Ok(result)) => result,
                Ok(Err(_)) | Err(_) => {
                    self.0.pending.lock().unwrap().remove(&request_id);
                    return Ok(Value::Null);
                }
            },
            None => receiver.await.unwrap_or(Value::Null),
        };
        Ok(response)
    }

    /// session/new → adopt_session
    pub async fn new_session(&self, cwd: &str) -> Result<Value, AcpError> {
        let response = self
            .request(
                "session/new",
                &serde_json::json!({"cwd": cwd, "mcpServers": []}),
                Some(SESSION_TIMEOUT),
            )
            .await?;
        self.adopt_session(response, "session/new", None).await
    }

    /// session/load → adopt_session（sessionId 以入参兜底——不少 agent
    /// 响应体不再重复 sessionId，漏兜底会误触发 session/new 丢上下文）
    pub async fn load_session(&self, acp_session_id: &str, cwd: &str) -> Result<Value, AcpError> {
        if acp_session_id.trim().is_empty() {
            return Err(AcpError("load_session requires a non-empty sessionId".to_string()));
        }
        let response = self
            .request(
                "session/load",
                &serde_json::json!({
                    "sessionId": acp_session_id,
                    "cwd": cwd,
                    "mcpServers": [],
                }),
                Some(SESSION_TIMEOUT),
            )
            .await?;
        self.adopt_session(response, "session/load", Some(acp_session_id))
            .await
    }

    async fn adopt_session(
        &self,
        response: Value,
        label: &str,
        fallback_session_id: Option<&str>,
    ) -> Result<Value, AcpError> {
        #[cfg(test)]
        eprintln!("[dbg acp] {label} response null={}", response.is_null());
        if response.is_null() {
            return Err(AcpError(format!("{label} timed out")));
        }
        if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
            let detail = error.to_string();
            return Err(AcpError(format!(
                "{label} failed: {}",
                detail.chars().take(200).collect::<String>()
            )));
        }
        let result = response.get("result").cloned().unwrap_or(Value::Null);
        let result = if result.is_null() { &Value::Object(Default::default()) } else { &result };
        let session_id = result
            .get("sessionId")
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty());
        let session_id = session_id
            .map(String::from)
            .or_else(|| fallback_session_id.filter(|id| !id.trim().is_empty()).map(String::from));
        let session_id = session_id
            .ok_or_else(|| AcpError(format!("{label} returned no valid sessionId")))?;
        *self.0.session_id.lock().unwrap() = Some(session_id);
        let config_options = result
            .get("configOptions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        *self.0.config_options.lock().unwrap() = config_options.clone();
        let modes = result.get("modes").cloned();
        // 旧版规范：agent 用 modes 表达权限模式而没有 configOptions——
        // 合成同形的 mode 选项，前端与设置逻辑无需分辨方言。
        if modes.is_some()
            && !config_options
                .iter()
                .any(|option| option.get("id").and_then(Value::as_str) == Some("mode"))
        {
            if let Some(modes) = &modes {
                let available: Vec<Value> = modes
                    .get("availableModes")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|mode| {
                                let id = mode.get("id").and_then(Value::as_str)?;
                                if id.is_empty() {
                                    return None;
                                }
                                Some(serde_json::json!({
                                    "value": id,
                                    "name": mode.get("name").and_then(Value::as_str).unwrap_or(id),
                                }))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !available.is_empty() {
                    let mut options = self.0.config_options.lock().unwrap();
                    options.push(serde_json::json!({
                        "id": "mode",
                        "name": "Mode",
                        "category": "mode",
                        "currentValue": modes.get("currentModeId"),
                        "options": available,
                    }));
                }
            }
        }
        *self.0.modes.lock().unwrap() = modes;
        Ok(result.clone())
    }

    /// set_config：兼容三种方言（set_config_option → set_mode → set_model）
    pub async fn set_config(&self, config_id: &str, value: &str) -> Result<(), AcpError> {
        let session_id = self
            .0
            .session_id
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| AcpError("session not established".to_string()))?;
        let has_option = self
            .0
            .config_options
            .lock()
            .unwrap()
            .iter()
            .any(|option| option.get("id").and_then(Value::as_str) == Some(config_id));
        if !has_option && config_id != "mode" && config_id != "model" {
            return Err(AcpError(format!("unsupported config: {config_id}")));
        }
        let mut last_error = String::from("timeout");
        if has_option {
            let response = self
                .request(
                    "session/set_config_option",
                    &serde_json::json!({
                        "sessionId": session_id,
                        "configId": config_id,
                        "value": value,
                    }),
                    Some(SESSION_TIMEOUT),
                )
                .await?;
            if response.get("error").is_none_or(Value::is_null) {
                let mut options = self.0.config_options.lock().unwrap();
                for option in options.iter_mut() {
                    if option.get("id").and_then(Value::as_str) == Some(config_id) {
                        option["currentValue"] = Value::from(value);
                    }
                }
                return Ok(());
            }
            last_error = response
                .get("error")
                .map(|error| error.to_string())
                .unwrap_or_default();
        }
        let has_modes = self.0.modes.lock().unwrap().is_some();
        if config_id == "mode" && has_modes {
            let response = self
                .request(
                    "session/set_mode",
                    &serde_json::json!({"sessionId": session_id, "modeId": value}),
                    Some(SESSION_TIMEOUT),
                )
                .await?;
            if response.get("error").is_none_or(Value::is_null) {
                if let Some(modes) = &mut *self.0.modes.lock().unwrap() {
                    modes["currentModeId"] = Value::from(value);
                }
                let mut options = self.0.config_options.lock().unwrap();
                for option in options.iter_mut() {
                    if option.get("id").and_then(Value::as_str) == Some("mode") {
                        option["currentValue"] = Value::from(value);
                    }
                }
                return Ok(());
            }
            last_error = response
                .get("error")
                .map(|error| error.to_string())
                .unwrap_or_default();
        }
        if config_id == "model" {
            let response = self
                .request(
                    "session/set_model",
                    &serde_json::json!({"sessionId": session_id, "modelId": value}),
                    Some(SESSION_TIMEOUT),
                )
                .await?;
            if response.get("error").is_none_or(Value::is_null) {
                let mut options = self.0.config_options.lock().unwrap();
                for option in options.iter_mut() {
                    if option.get("id").and_then(Value::as_str) == Some("model") {
                        option["currentValue"] = Value::from(value);
                    }
                }
                return Ok(());
            }
            last_error = response
                .get("error")
                .map(|error| error.to_string())
                .unwrap_or_default();
        }
        Err(AcpError(format!(
            "set {config_id} failed: {}",
            last_error.chars().take(200).collect::<String>()
        )))
    }

    pub fn current_config(&self, config_id: &str) -> Option<String> {
        self.0
            .config_options
            .lock()
            .unwrap()
            .iter()
            .find(|option| option.get("id").and_then(Value::as_str) == Some(config_id))
            .and_then(|option| {
                option
                    .get("currentValue")
                    .and_then(Value::as_str)
                    .map(String::from)
            })
    }

    pub fn config_options(&self) -> Vec<Value> {
        self.0.config_options.lock().unwrap().clone()
    }

    /// 协议上报的整份配置列表（`config_option_update`：每次都是**完整列表**，整体替换）。
    /// 规范：每次通知都替换整个列表，客户端按到达顺序应用。
    pub fn replace_config_options(&self, options: Vec<Value>) {
        *self.0.config_options.lock().unwrap() = options;
    }

    /// 协议上报的当前模式（`current_mode_update`）。
    /// agent 自己改模式时（如退出 plan 模式）会发这个通知——胶囊必须跟着变，
    /// 否则界面显示的还是用户当初点的那个值。
    pub fn set_current_mode(&self, mode_id: &str) {
        {
            let mut modes = self.0.modes.lock().unwrap();
            if let Some(modes) = modes.as_mut() {
                if modes.is_object() {
                    modes["currentModeId"] = Value::from(mode_id);
                }
            }
        }
        // 旧版方言里 mode 是合成出来的 configOption：currentValue 也要跟着改
        let mut options = self.0.config_options.lock().unwrap();
        for option in options.iter_mut() {
            let is_mode = option.get("id").and_then(Value::as_str) == Some("mode")
                || option.get("category").and_then(Value::as_str) == Some("mode");
            if is_mode {
                option["currentValue"] = Value::from(mode_id);
            }
        }
    }


    pub fn session_id(&self) -> Option<String> {
        self.0.session_id.lock().unwrap().clone()
    }

    /// 内容活动计数（只含 session/update）：manager 停滞巡检读取
    pub fn content_tick(&self) -> u64 {
        self.0.content_tick.load(Ordering::SeqCst)
    }

    pub fn cwd(&self) -> &str {
        &self.0.cwd
    }

    /// session/prompt：发送一轮多模态输入，阻塞到回合结束返回 stopReason。
    pub async fn prompt_blocks(&self, blocks: &[Value]) -> Result<String, AcpError> {
        #[cfg(test)]
        eprintln!("[dbg acp] sending prompt");
        let session_id = self
            .0
            .session_id
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| AcpError("session not established".to_string()))?;
        // 进度看门狗：session/update / 审批请求都算「有进展」并续期等待；
        // 连续 IDLE_LIMIT 无任何通知才算真挂起（发 session/cancel 后报错）。
        // 静态超时会误杀长任务——实测 MiniMax 跑测试 309s 被旧值 300s 掐掉，
        // 而它实际还挂着 pending 工具调用。
        const IDLE_LIMIT: Duration = Duration::from_secs(300);
        const TOTAL_LIMIT: Duration = Duration::from_secs(4 * 3600);
        self.0.cancel_requested.store(false, Ordering::SeqCst);
        // 新回合开始：上一回合遗留的未收束工具/状态不作为本回合证据
        {
            let mut state = self.0.state.lock().unwrap();
            state.unfinished_tools.clear();
            state.stop_reason = None;
        }
        let request_id = self.0.next_id.fetch_add(1, Ordering::SeqCst);
        let (sender, mut receiver) = oneshot::channel();
        self.0.pending.lock().unwrap().insert(request_id, sender);
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "method": "session/prompt",
            "params": {"sessionId": session_id, "prompt": blocks},
        });
        self.0.record_wire("out", wire_summary(&payload));
        if let Err(error) = send_payload(&self.0, &payload).await {
            self.0.pending.lock().unwrap().remove(&request_id);
            return Err(AcpError(format!("agent pipe closed: {error}")));
        }
        let mut last_tick = self.0.update_tick.load(Ordering::SeqCst);
        let started = std::time::Instant::now();
        let response = loop {
            match tokio::time::timeout(IDLE_LIMIT, &mut receiver).await {
                Ok(Ok(result)) => break result,
                Ok(Err(_)) => break Value::Null, // pending 被移除（进程关闭清场）
                Err(_elapsed) => {
                    let now = self.0.update_tick.load(Ordering::SeqCst);
                    if now != last_tick {
                        last_tick = now; // 有进展：续期，pending 保持在册
                        continue;
                    }
                    if started.elapsed() >= TOTAL_LIMIT {
                        self.0.pending.lock().unwrap().remove(&request_id);
                        self.cancel().await;
                        return Err(AcpError(
                            "prompt exceeded absolute limit (4h) — cancelled".to_string(),
                        ));
                    }
                    // 真挂起：IDLE 内无任何活动 → 取消回合并报错（内容有 checkpoint 不丢）
                    crate::logging::warn(&format!(
                        "chat prompt watchdog cancel: session={session_id} \
                         idle={}s total={}s content_tick={}",
                        IDLE_LIMIT.as_secs(),
                        started.elapsed().as_secs(),
                        self.content_tick()
                    ));
                    self.0.pending.lock().unwrap().remove(&request_id);
                    self.cancel().await;
                    return Err(AcpError(
                        "prompt stalled: no agent progress for 300s (cancelled)".to_string(),
                    ));
                }
            }
        };
        #[cfg(test)]
        eprintln!("[dbg acp] prompt response null={}", response.is_null());
        if response.is_null() {
            return Err(AcpError("prompt timed out".to_string()));
        }
        if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
            return Err(AcpError::from_rpc_error(
                error,
                self.0.cancel_requested.load(Ordering::SeqCst),
            ));
        }
        self.0.cancel_requested.store(false, Ordering::SeqCst);
        self.0.completed_turn.store(true, Ordering::SeqCst);
        Ok(response
            .get("result")
            .and_then(|result| result.get("stopReason"))
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| "end_turn".to_string()))
    }

    #[allow(dead_code)] // 便捷构造，后续 image 块复用
    pub fn text_prompt_blocks(text: &str) -> Vec<Value> {
        vec![serde_json::json!({"type": "text", "text": text})]
    }

    /// session/cancel 通知
    pub async fn cancel(&self) {
        self.0.cancel_requested.store(true, Ordering::SeqCst);
        let session_id = self.0.session_id.lock().unwrap().clone();
        let Some(session_id) = session_id else {
            return;
        };
        if !self.alive() {
            return;
        }
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "session/cancel",
            "params": {"sessionId": session_id},
        });
        self.0.record_wire("out", wire_summary(&payload));
        let _ = send_payload(&self.0, &payload).await;
    }

    /// 权限决策回写（approval 通道决策完成后调用）
    pub async fn reply_permission(&self, request_id: i64, outcome: Value) {
        let _ = self.0.permission_reply.send((request_id, outcome));
    }

    pub fn alive(&self) -> bool {
        if self.0.closed.load(Ordering::SeqCst) {
            return false;
        }
        match self.0.child.try_lock() {
            Ok(mut guard) => {
                if let Some(child) = guard.as_mut() {
                    matches!(child.try_wait(), Ok(None))
                } else {
                    false
                }
            }
            Err(_) => true, // close() 正在等它退出：视为存活
        }
    }

    /// 关闭：stdin 关闭 → 等 5s → killpg SIGKILL
    pub async fn close(&self) {
        if self.0.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(mut stdin) = self.0.stdin.lock().await.take() {
            let _ = stdin.shutdown().await;
        }
        let child = self.0.child.lock().unwrap().take();
        if let Some(mut child) = child {
            match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
                Ok(_) => {}
                // 超时：杀整组（agent 会派生工具子进程，只杀主进程不够）
                Err(_) => {
                    #[cfg(unix)]
                    if let Some(pid) = child.id() {
                        let _ = std::process::Command::new("kill")
                            .args(["-9", &format!("-{pid}")])
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .status();
                    }
                    #[cfg(not(unix))]
                    let _ = child.start_kill();
                }
            }
        }
        self.wake_pending();
    }

    fn wake_pending(&self) {
        let mut pending = self.0.pending.lock().unwrap();
        for (_id, sender) in pending.drain() {
            let _ = sender.send(Value::Null);
        }
    }

    /// 设置读循环内联的同步更新回调（bind_client 调用）
    pub fn set_update_callback(&self, callback: UpdateCallback, label: &str) {
        *self.0.on_update.lock().unwrap() = Some(callback);
        *self.0.on_update_label.lock().unwrap() = label.to_string();
    }

    pub fn set_resumed_fallback(&self, value: bool) {
        self.0.resumed_fallback.store(value, Ordering::SeqCst);
    }

    #[allow(dead_code)]
    pub fn take_resumed_fallback(&self) -> bool {
        self.0.resumed_fallback.swap(false, Ordering::SeqCst)
    }

    pub fn resumed_fallback(&self) -> bool {
        self.0.resumed_fallback.load(Ordering::SeqCst)
    }

    /// 新客户端（进程刚起、尚未成功完成过任何 prompt）的恢复注入依据：
    /// session/load 报成功不代表真的恢复了上下文（如 minimax 返回 ok 但给空会话），
    /// 首回合宁可冗余注入 thread-history 也不能让 agent 裸奔。
    pub fn has_completed_turn(&self) -> bool {
        self.0.completed_turn.load(Ordering::SeqCst)
    }

    /// 协议级会话状态快照（phase=Unreported 表示 agent 未上报，不是「已完成」）
    pub fn session_state(&self) -> AcpSessionState {
        self.0.state.lock().unwrap().clone()
    }

    pub fn capabilities(&self) -> AcpCapabilities {
        self.0.capabilities.lock().unwrap().clone()
    }

    /// agent 是否声明支持 image 提示块（ACP promptCapabilities.image）。
    /// 声明了就说明它能吃图片本体 —— 图片附件可以直接内联给它，
    /// 而不是只给一个路径让它自己去打开文件。
    pub fn supports_image_prompt(&self) -> bool {
        self.0
            .capabilities
            .lock()
            .unwrap()
            .prompt_capabilities
            .get("image")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    #[allow(dead_code)] // 能力探测：统计 agent 上报 state_update 的频率
    /// 子会话快照（按 sessionId 排序）
    pub fn subagents(&self) -> Vec<AcpSubagent> {
        self.0.children.lock().unwrap().values().cloned().collect()
    }

    /// 单个子会话
    pub fn subagent(&self, session_id: &str) -> Option<AcpSubagent> {
        self.0.children.lock().unwrap().get(session_id).cloned()
    }

    /// 登记 / 更新子会话（subagent_update 的补丁语义）
    pub fn apply_subagent_update(&self, patch: &AcpSubagentPatch) {
        let mut children = self.0.children.lock().unwrap();
        let child = children
            .entry(patch.session_id.clone())
            .or_insert_with(|| AcpSubagent {
                session_id: patch.session_id.clone(),
                ..Default::default()
            });
        child.apply_patch(patch);
    }

    /// 子会话的计划（按 planId 整体替换）
    pub fn apply_subagent_plan(&self, session_id: &str, plan: AcpPlan) {
        let mut children = self.0.children.lock().unwrap();
        let child = children.entry(session_id.to_string()).or_default();
        child.session_id = session_id.to_string();
        match child.plans.iter_mut().find(|item| item.plan_id == plan.plan_id) {
            Some(slot) => *slot = plan,
            None => child.plans.push(plan),
        }
    }

    /// 子会话的计划删除（未知 planId 忽略——规范明写）
    pub fn remove_subagent_plan(&self, session_id: &str, plan_id: &str) {
        let mut children = self.0.children.lock().unwrap();
        let Some(child) = children.get_mut(session_id) else {
            return;
        };
        child.plans.retain(|item| item.plan_id != plan_id);
    }

    /// 子会话的配置（整体替换——每次通知带的是完整列表）
    pub fn apply_subagent_config(&self, session_id: &str, options: Vec<Value>) {
        let mut children = self.0.children.lock().unwrap();
        let child = children.entry(session_id.to_string()).or_default();
        child.session_id = session_id.to_string();
        child.config_options = options;
    }

    /// 子会话的模式（current_mode_update）
    pub fn apply_subagent_current_mode(&self, session_id: &str, mode_id: &str) {
        let mut children = self.0.children.lock().unwrap();
        let child = children.entry(session_id.to_string()).or_default();
        child.session_id = session_id.to_string();
        child.current_mode_id = Some(mode_id.to_string());
        for option in child.config_options.iter_mut() {
            if option.get("id").and_then(Value::as_str) == Some("mode") {
                option["currentValue"] = Value::from(mode_id);
            }
        }
    }

    /// 子会话收到的会话间消息（记在子会话上，不进父会话正文）
    pub fn append_subagent_message(&self, session_id: &str, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        let mut children = self.0.children.lock().unwrap();
        let child = children.entry(session_id.to_string()).or_default();
        child.session_id = session_id.to_string();
        if child.messages.len() < 50 {
            child.messages.push(text.to_string());
        }
    }

    pub fn state_tick(&self) -> u64 {
        self.0.state_tick.load(Ordering::SeqCst)
    }

    pub fn stderr_tail_text(&self) -> Option<String> {
        self.0.stderr_tail_text()
    }

    #[allow(dead_code)]
    pub fn wire_log(&self) -> Vec<WireEvent> {
        self.0.wire_log.lock().unwrap().iter().cloned().collect()
    }
}

async fn send_payload(inner: &Inner, payload: &Value) -> Result<(), std::io::Error> {
    #[cfg(test)]
    if let Some(method) = payload.get("method") {
        eprintln!("[dbg acp] sending: {}", method.as_str().unwrap_or("?"));
    }
    let mut stdin_guard = inner.stdin.lock().await;
    let Some(stdin) = stdin_guard.as_mut() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotConnected,
            "agent not running",
        ));
    };
    let line = format!("{}\n", serde_json::to_string(payload).unwrap_or_default());
    stdin.write_all(line.as_bytes()).await?;
    stdin.flush().await?;
    Ok(())
}

/// 读循环分发：响应配对 / 权限请求 / ping / 其他请求 -32601 / 更新通知
fn dispatch(inner: &Arc<Inner>, message: Value) {
    let request_id = message.get("id").cloned();
    let method = message.get("method").and_then(Value::as_str).map(String::from);

    if let Some(id_value) = &request_id {
        if method.is_none() && (message.get("result").is_some() || message.get("error").is_some()) {
            let id = id_value.as_i64().unwrap_or(-1);
            let sender = inner.pending.lock().unwrap().remove(&id);
            if let Some(sender) = sender {
                let _ = sender.send(message.clone());
            }
            return;
        }
    }

    match method.as_deref() {
        Some("session/request_permission") => {
            inner.update_tick.fetch_add(1, Ordering::SeqCst); // 等审批也是活动（审批有自身超时）
            // 审批需阻塞等待用户点击（最多 300s）：交由上层任务处理，
            // 绝不能阻塞读循环，否则审批期间 ping/update/cancel 全部卡死。
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            let request_id = request_id.and_then(|value| value.as_i64()).unwrap_or(-1);
            let _ = inner.events.send(AcpEvent::Permission { request_id, params });
        }
        Some("ping") => {
            if let Some(id_value) = &request_id {
                let payload = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id_value,
                    "result": {},
                });
                let inner = inner.clone();
                tokio::spawn(async move {
                    let _ = send_payload(&inner, &payload).await;
                });
            }
        }
        // 通知（method 有值但无 id）：session/update → 同步回调处理。
        // 这里是读循环的关键路径：更新必须先于响应处理（对齐 Python
        // 读线程内联调用 on_update 的行为），否则竞态丢失流式事件。
        Some("session/update") | Some("session/development/update") => {
            inner.update_tick.fetch_add(1, Ordering::SeqCst);
            // 外层 sessionId 必须一起带上去：子会话的更新带着它才能归属到子会话
            let params = message.get("params");
            let session_id = params
                .and_then(|params| params.get("sessionId"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(String::from);
            if let Some(update) = params.and_then(|params| params.get("update")).cloned() {
                inner.observe_update(&update, session_id.as_deref());
                let callback = inner.on_update.lock().unwrap().clone();
                if let Some(callback) = callback {
                    let label = inner.on_update_label.lock().unwrap().clone();
                    callback(&label, session_id.as_deref(), &update);
                }
            }
        }
        Some(method) if request_id.is_some() => {
            // 其余 agent→client 请求（带 id 需要响应）：明确拒绝而不是让对端干等
            if let Some(id_value) = &request_id {
                let payload = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id_value,
                    "error": {"code": -32601, "message": format!("method not supported: {method}")},
                });
                let inner = inner.clone();
                tokio::spawn(async move {
                    let _ = send_payload(&inner, &payload).await;
                });
            }
        }
        _ => {
            // 其他通知：忽略
        }
    }
}

/// 把 JSON-RPC 帧压成单行摘要（wire 日志只留证据，不落聊天消息）
fn wire_summary(message: &Value) -> String {
    let method = message.get("method").and_then(Value::as_str);
    let error = message.get("error");
    let params = message.get("params");
    let update = params.and_then(|p| p.get("update"));
    let kind = update
        .and_then(|u| u.get("sessionUpdate"))
        .and_then(Value::as_str);
    let mut summary = String::new();
    if let Some(method) = method {
        summary.push_str(method);
        if let Some(id) = message.get("id") {
            summary.push_str(&format!(" id={id}"));
        }
    } else if error.is_some_and(|e| !e.is_null()) {
        let code = error.and_then(|e| e.get("code")).map(|c| c.to_string()).unwrap_or_default();
        summary.push_str(&format!("error code={code}"));
    } else {
        summary.push_str("response");
    }
    if let Some(kind) = kind {
        summary.push_str(&format!(" update={kind}"));
        if kind == "state_update" {
            if let Some(state) = update.and_then(|u| u.get("state")) {
                summary.push_str(&format!(" state={state}"));
            }
        } else if let Some(status) = update.and_then(|u| u.get("status")) {
            summary.push_str(&format!(" status={status}"));
        }
    }
    if let Some(reason) = message
        .get("result")
        .and_then(|r| r.get("stopReason"))
        .and_then(Value::as_str)
    {
        summary.push_str(&format!(" stopReason={reason}"));
    }
    if let Some(code) = error.and_then(|e| e.get("code")) {
        summary.push_str(&format!(" code={code}"));
    }
    truncate_chars(&summary, 300)
}

impl Inner {
    fn record_wire(&self, direction: &'static str, summary: String) {
        if std::env::var_os("SESSION_TRAIL_ACP_WIRE_LOG").is_some() {
            crate::logging::info(&format!("acp wire {direction}: {summary}"));
        }
        let mut log = self.wire_log.lock().unwrap();
        if log.len() >= WIRE_LOG_LIMIT {
            log.pop_front();
        }
        log.push_back(WireEvent { direction, summary });
    }

    fn stderr_tail_text(&self) -> Option<String> {
        let tail = self.stderr_tail.lock().unwrap();
        if tail.is_empty() {
            None
        } else {
            Some(tail.iter().cloned().collect::<Vec<_>>().join(" | "))
        }
    }

    /// 按证据类型更新会话状态：协议 state_update / 工具终态 / 内容事件分别计数，
    /// 控制态（usage_update 等）不再冒充「流式内容」。
    ///
    /// 关键：**状态是会话级的**。子会话的 state_update 不能落到父会话头上；
    /// 工具调用 id 也只在各自会话作用域内有效（父子可以各有各的 call_001）。
    fn observe_update(&self, update: &Value, session_id: Option<&str>) {
        let kind = update.get("sessionUpdate").and_then(Value::as_str).unwrap_or("");
        let scope = self.session_scope(session_id);
        match kind {
            "state_update" => {
                self.state_tick.fetch_add(1, Ordering::SeqCst);
                if let Some((phase, stop_reason, background)) = parse_state_update(update) {
                    crate::logging::info(&format!(
                        "chat acp state_update: session={session_id:?} phase={phase:?} \
                         stop_reason={stop_reason:?} background={:?}",
                        background.as_ref().map(Vec::len)
                    ));
                    let now = Some(crate::store::utc_now());
                    match &scope {
                        SessionScope::Root => {
                            let mut state = self.state.lock().unwrap();
                            state.phase = phase;
                            state.stop_reason = stop_reason;
                            // 快照语义：本次没带 background 就算「未上报」，不是「没有后台工作」
                            state.background = background;
                            state.state_reported = true;
                            state.last_state_at = now;
                        }
                        SessionScope::Child(sid) => {
                            let mut children = self.children.lock().unwrap();
                            let child = children.entry(sid.clone()).or_default();
                            child.session_id = sid.clone();
                            child.phase = Some(phase);
                            child.stop_reason = stop_reason;
                            child.background = background;
                            child.state_reported = true;
                            child.last_state_at = now;
                        }
                    }
                }
                // 状态更新是元数据而非内容，不递增 content_tick
            }
            "tool_call" | "tool_call_update" => {
                let id = update
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let status = update.get("status").and_then(Value::as_str).unwrap_or("");
                let title = update
                    .get("title")
                    .and_then(Value::as_str)
                    .map(String::from);
                if !id.is_empty() {
                    match &scope {
                        SessionScope::Root => {
                            let mut state = self.state.lock().unwrap();
                            apply_tool_call(&mut state.unfinished_tools, &id, status, title);
                        }
                        SessionScope::Child(sid) => {
                            let mut children = self.children.lock().unwrap();
                            let child = children.entry(sid.clone()).or_default();
                            child.session_id = sid.clone();
                            apply_tool_call(&mut child.tools, &id, status, title);
                        }
                    }
                }
                self.content_tick.fetch_add(1, Ordering::SeqCst);
            }
            "terminal_update" => {
                if update.get("exitStatus").is_some() {
                    self.content_tick.fetch_add(1, Ordering::SeqCst);
                }
            }
            "agent_message_chunk"
            | "agent_thought_chunk"
            | "user_message_chunk"
            | "agent_message"
            | "agent_thought"
            | "session_message_chunk" => {
                // 子会话的正文不并进父会话的正文——那等于把子会话说的话
                // 当成父会话说的。子会话正文单独记在子会话登记里。
                if let SessionScope::Child(sid) = &scope {
                    if matches!(kind, "agent_message_chunk" | "agent_message") {
                        let text = update
                            .get("content")
                            .and_then(|content| content.get("text"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if !text.is_empty() {
                            let mut children = self.children.lock().unwrap();
                            let child = children.entry(sid.clone()).or_default();
                            child.session_id = sid.clone();
                            if child.preview.len() < 4000 {
                                child.preview.push_str(text);
                            }
                        }
                    }
                }
                self.content_tick.fetch_add(1, Ordering::SeqCst);
            }
            "usage_update" => {
                // 上下文用量：只做记录（用户可见的容量条由此而来），不算内容进展
                if let Some(usage) = parse_usage(update) {
                    match &scope {
                        SessionScope::Root => *self.usage.lock().unwrap() = Some(usage),
                        SessionScope::Child(sid) => {
                            let mut children = self.children.lock().unwrap();
                            let child = children.entry(sid.clone()).or_default();
                            child.session_id = sid.clone();
                            child.usage = Some(usage);
                        }
                    }
                }
            }
            // usage_update / config_options_update / available_commands_update /
            // session_info_update 等纯控制通知：update_tick 已在 dispatch 递增，
            // 但不算内容进展，不重置停滞观察计时。
            _ => {}
        }
    }

    /// 会话归属：这条更新说的是根会话还是子会话。
    ///
    /// 判据是「**已登记的子会话**」，不是「id 不等于根会话 id」：
    /// 规范要求 agent 先发 subagent_update 登记子会话，再发带子 sessionId 的更新，
    /// 所以登记过就是子会话；没登记过的 id 一律当根会话处理——宁可内容混在父会话里，
    /// 也不要凭空吞掉 agent 明明发了的东西（现实中就有 agent 用另一个 id 回报更新）。
    fn session_scope(&self, session_id: Option<&str>) -> SessionScope {
        let Some(sid) = session_id.map(str::trim).filter(|id| !id.is_empty()) else {
            return SessionScope::Root;
        };
        if self.children.lock().unwrap().contains_key(sid) {
            return SessionScope::Child(sid.to_string());
        }
        SessionScope::Root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stub_client() -> AcpClient {
        let (events, _) = mpsc::unbounded_channel();
        let (permission_reply, _) = mpsc::unbounded_channel();
        AcpClient(Arc::new(Inner {
            child: Mutex::new(None),
            stdin: tokio::sync::Mutex::new(None),
            closed: AtomicBool::new(false),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicI64::new(1),
            events,
            on_update: Mutex::new(None),
            session_id: Mutex::new(None),
            resumed_fallback: AtomicBool::new(false),
            completed_turn: AtomicBool::new(false),
            config_options: Mutex::new(vec![]),
            modes: Mutex::new(None),
            permission_reply,
            cwd: String::new(),
            update_tick: AtomicU64::new(0),
            content_tick: AtomicU64::new(0),
            on_update_label: Mutex::new(String::new()),
            capabilities: Mutex::new(AcpCapabilities::default()),
            state: Mutex::new(AcpSessionState::default()),
            children: Mutex::new(BTreeMap::new()),
            usage: Mutex::new(None),
            wire_log: Mutex::new(VecDeque::new()),
            stderr_tail: Mutex::new(VecDeque::new()),
            cancel_requested: AtomicBool::new(false),
            state_tick: AtomicU64::new(0),
        }))
    }

    #[tokio::test]
    async fn adopt_session_rejects_empty_session_id() {
        // CodeBuddy 的 session/load 回 ok 但不带 sessionId：空 fallback 不能被采纳为会话 ID
        let client = stub_client();
        assert!(client
            .adopt_session(serde_json::json!({"result": {}}), "session/load", None)
            .await
            .is_err());
        assert!(client.session_id().is_none());
        assert!(client
            .adopt_session(serde_json::json!({"result": {}}), "session/load", Some(""))
            .await
            .is_err());
        assert!(client.session_id().is_none());

        client
            .adopt_session(serde_json::json!({"result": {}}), "session/load", Some("valid-id"))
            .await
            .unwrap();
        assert_eq!(client.session_id().as_deref(), Some("valid-id"));
    }

    #[tokio::test]
    async fn load_session_rejects_empty_id_without_rpc() {
        let client = stub_client();
        let error = client.load_session("", "/tmp").await.unwrap_err();
        assert!(error.0.contains("sessionId"), "unexpected error: {error}");
        assert!(client.0.pending.lock().unwrap().is_empty(), "不应发出 RPC");
    }

    #[test]
    fn state_update_parses_v1_string_and_v2_background() {
        let v1 = serde_json::json!({"sessionUpdate": "state_update", "state": "requires_action"});
        assert_eq!(parse_state_update(&v1).unwrap().0, AcpPhase::RequiresAction);

        let v2 = serde_json::json!({
            "sessionUpdate": "state_update",
            "state": {
                "Idle": {
                    "stopReason": "end_turn",
                    "background": [
                        {"ToolCall": {"toolCallId": "tc1", "title": "长跑命令"}},
                        {"Terminal": {"terminalId": "term1"}}
                    ]
                }
            }
        });
        let (phase, reason, background) = parse_state_update(&v2).unwrap();
        assert_eq!(phase, AcpPhase::Idle);
        assert_eq!(reason.as_deref(), Some("end_turn"));
        let items = background.unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, "tool_call");
        assert_eq!(items[0].id, "tc1");
        assert_eq!(items[0].label.as_deref(), Some("长跑命令"));
        assert_eq!(items[1].kind, "terminal");
        assert_eq!(items[1].id, "term1");
    }

    #[test]
    fn background_items_parse_v2_flat_shapes_including_subagent() {
        // v2 规范的后台列表是扁平形状：{"type":"tool_call","toolCallId":…} 等，
        // 子会话用 sessionId 标识（之前解析成空 id + 空标签，界面上是空名字）
        let v2 = serde_json::json!({
            "sessionUpdate": "state_update",
            "state": {
                "Idle": {
                    "stopReason": "end_turn",
                    "background": [
                        {"type": "tool_call", "toolCallId": "tc1"},
                        {"type": "terminal", "terminalId": "term1"},
                        {"type": "subagent", "sessionId": "sess_child_1"},
                        {"type": "weird_kind", "id": "x1"}
                    ]
                }
            }
        });
        let (_, _, background) = parse_state_update(&v2).unwrap();
        let items = background.unwrap();
        assert_eq!(items.len(), 4);
        assert_eq!((items[0].kind.as_str(), items[0].id.as_str()), ("tool_call", "tc1"));
        assert_eq!((items[1].kind.as_str(), items[1].id.as_str()), ("terminal", "term1"));
        assert_eq!((items[2].kind.as_str(), items[2].id.as_str()), ("subagent", "sess_child_1"));
        // 未知类型照样算一项（规范：未知项不使列表失效）
        assert_eq!((items[3].kind.as_str(), items[3].id.as_str()), ("other", "x1"));
    }

    #[test]
    fn plan_update_parses_items_and_markdown_plans() {
        let items = serde_json::json!({
            "sessionUpdate": "plan_update",
            "plan": {
                "type": "items",
                "planId": "plan-1",
                "entries": [
                    {"content": "分析代码结构", "priority": "high", "status": "in_progress"},
                    {"content": "写测试", "priority": "medium", "status": "pending"}
                ]
            }
        });
        let plan = parse_plan_update(&items).expect("应解析出计划");
        assert_eq!(plan.plan_id, "plan-1");
        assert_eq!(plan.kind, "items");
        assert_eq!(plan.entries.len(), 2);
        assert_eq!(plan.entries[0].content, "分析代码结构");
        assert_eq!(plan.entries[0].priority, "high");
        assert_eq!(plan.entries[0].status, "in_progress");
        assert_eq!(plan.entries[1].status, "pending");

        let markdown = serde_json::json!({
            "sessionUpdate": "plan_update",
            "plan": {
                "type": "markdown",
                "planId": "md-1",
                "content": "## Steps\n- [ ] Refactor",
                "path": "/tmp/PLAN.md"
            }
        });
        let plan = parse_plan_update(&markdown).expect("应解析出 markdown 计划");
        assert_eq!(plan.kind, "markdown");
        assert_eq!(plan.content.as_deref(), Some("## Steps\n- [ ] Refactor"));
        assert_eq!(plan.path.as_deref(), Some("/tmp/PLAN.md"));
        assert!(plan.entries.is_empty());

        // planId 必填：没有就无从跟踪，必须忽略
        let no_id = serde_json::json!({
            "sessionUpdate": "plan_update",
            "plan": {"type": "items", "entries": []}
        });
        assert!(parse_plan_update(&no_id).is_none());
    }

    #[test]
    fn plan_removed_takes_plan_id() {
        let update = serde_json::json!({"sessionUpdate": "plan_removed", "planId": "plan-1"});
        assert_eq!(parse_plan_removed(&update).as_deref(), Some("plan-1"));
        let empty = serde_json::json!({"sessionUpdate": "plan_removed"});
        assert!(parse_plan_removed(&empty).is_none());
    }

    #[test]
    fn background_absent_means_not_reported_not_empty() {
        // 规范：省略或 null 的 background = 未上报，不是「没有后台工作」
        let no_bg = serde_json::json!({
            "sessionUpdate": "state_update",
            "state": {"Idle": {"stopReason": "end_turn"}}
        });
        assert!(parse_state_update(&no_bg).unwrap().2.is_none());
        let empty = serde_json::json!({
            "sessionUpdate": "state_update",
            "state": {"Idle": {"stopReason": "end_turn", "background": []}}
        });
        assert_eq!(parse_state_update(&empty).unwrap().2, Some(vec![]));
    }

    #[test]
    fn rpc_error_is_classified_without_raw_json() {
        let session_err = serde_json::json!({
            "code": -32603,
            "message": "Internal error",
            "data": {"details": "Session not found: "}
        });
        let err = AcpError::from_rpc_error(&session_err, false);
        assert_eq!(err.kind_hint(), Some("session_not_found"));
        assert!(!err.0.contains('{'), "不应把裸 JSON 塞进气泡: {}", err.0);

        let abort = serde_json::json!({
            "code": -32603,
            "message": "Internal error",
            "data": {"details": "This operation was aborted"}
        });
        let err = AcpError::from_rpc_error(&abort, true);
        assert_eq!(err.kind_hint(), Some("cancelled"));

        let missing = serde_json::json!({"code": -32002, "message": "Resource not found"});
        assert_eq!(AcpError::from_rpc_error(&missing, false).kind_hint(), Some("session_not_found"));
    }

    #[test]
    fn observe_update_tracks_tools_and_distinguishes_control_from_content() {
        let client = stub_client();
        assert_eq!(client.session_state().phase, AcpPhase::Unreported);
        assert_eq!(client.session_state().state_reported, false);

        client.0.observe_update(
            &serde_json::json!({
                "sessionUpdate": "usage_update", "usage": {"totalTokens": 10}
            }),
            None,
        );
        assert_eq!(client.content_tick(), 0, "usage_update 不算内容进展");

        client.0.observe_update(
            &serde_json::json!({
                "sessionUpdate": "tool_call", "toolCallId": "tc1", "title": "Bash"
            }),
            None,
        );
        assert_eq!(client.content_tick(), 1);
        assert_eq!(client.session_state().unfinished_tools.len(), 1);
        assert_eq!(
            client.session_state().unfinished_tools[0].label.as_deref(),
            Some("Bash")
        );

        client.0.observe_update(
            &serde_json::json!({
                "sessionUpdate": "tool_call_update", "toolCallId": "tc1", "status": "completed"
            }),
            None,
        );
        assert!(client.session_state().unfinished_tools.is_empty(), "终态应移除未完成工具");

        client.0.observe_update(
            &serde_json::json!({
                "sessionUpdate": "state_update",
                "state": {"Idle": {"background": []}}
            }),
            None,
        );
        assert_eq!(client.content_tick(), 2, "state_update 不算内容进展");
        assert_eq!(client.state_tick(), 1);
        let state = client.session_state();
        assert!(state.state_reported);
        assert_eq!(state.phase, AcpPhase::Idle);
        assert_eq!(state.background, Some(vec![]), "明确空列表 ≠ 未上报");
    }

    #[test]
    fn parse_usage_reads_known_agent_shapes() {
        // 形态一：usage 包裹 + totalTokens（无上限）
        let usage = parse_usage(&serde_json::json!({
            "sessionUpdate": "usage_update",
            "usage": {"totalTokens": 1200}
        }))
        .expect("应解析出用量");
        assert_eq!(usage.used, Some(1200));
        assert_eq!(usage.size, None, "agent 未报上限就不臆造上限");

        // 形态二：平铺 used/size
        let usage = parse_usage(&serde_json::json!({"used": 800, "size": 32000}))
            .expect("应解析出用量");
        assert_eq!(usage.used, Some(800));
        assert_eq!(usage.size, Some(32000));

        // 形态三：input + output 分项求和
        let usage = parse_usage(&serde_json::json!({
            "usage": {"input_tokens": 100, "output_tokens": 25}
        }))
        .expect("应解析出用量");
        assert_eq!(usage.used, Some(125));

        // 形态四：上限用 contextSize 表述
        let usage = parse_usage(&serde_json::json!({
            "usage": {"totalTokens": 90, "contextSize": 1000}
        }))
        .expect("应解析出用量");
        assert_eq!(usage.used, Some(90));
        assert_eq!(usage.size, Some(1000));

        // 字符串数字也要认（部分 agent 用字符串上报）
        let usage = parse_usage(&serde_json::json!({"usage": {"totalTokens": "4096"}}))
            .expect("应解析出用量");
        assert_eq!(usage.used, Some(4096));

        // 没有任何可用数字：整条缺省，绝不返回假数据
        assert!(parse_usage(&serde_json::json!({"sessionUpdate": "usage_update"})).is_none());
        assert!(parse_usage(&serde_json::json!({"usage": {}})).is_none());
        assert!(parse_usage(&serde_json::json!({})).is_none());
    }

    #[test]
    fn parse_available_commands_reads_only_agent_advertised_entries() {
        // kimi 实测形态：availableCommands（camelCase）
        let commands = parse_available_commands(&serde_json::json!({
            "sessionUpdate": "available_commands_update",
            "availableCommands": [
                {"name": "compact", "description": "Compact the conversation context"},
                {"name": "status"},
                {"name": "   "},
                {"description": "没有 name 的条目"}
            ]
        }));
        assert_eq!(commands.len(), 2, "只保留 name 非空的条目");
        assert_eq!(commands[0].name, "compact");
        assert_eq!(
            commands[0].description.as_deref(),
            Some("Compact the conversation context")
        );
        assert_eq!(commands[1].name, "status");
        assert_eq!(commands[1].description, None, "没给描述就缺省，不编");

        // snake_case 字段名兼容
        let commands = parse_available_commands(&serde_json::json!({
            "available_commands": [{"name": "tasks", "description": "List background tasks"}]
        }));
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].name, "tasks");

        // 没广播 / 形态不对 → 空（诚实缺省，绝不臆造命令）
        assert!(parse_available_commands(&serde_json::json!({
            "sessionUpdate": "available_commands_update"
        }))
        .is_empty());
        assert!(parse_available_commands(&serde_json::json!({})).is_empty());
        assert!(parse_available_commands(&serde_json::json!({"availableCommands": "不是数组"})).is_empty());
    }

    #[test]
    fn unknown_state_is_its_own_phase() {
        let update = serde_json::json!({
            "sessionUpdate": "state_update",
            "state": "unknown"
        });
        let (phase, stop_reason, background) = parse_state_update(&update).expect("应解析出状态");
        assert_eq!(
            phase,
            AcpPhase::Unknown,
            "unknown 是显式态：既不是 idle，也不是从未上报"
        );
        assert_eq!(stop_reason, None);
        assert_eq!(background, None);
        assert_ne!(AcpPhase::Unknown, AcpPhase::Idle);
        assert_ne!(AcpPhase::Unknown, AcpPhase::Unreported);
    }

    #[test]
    fn subagent_update_patch_semantics() {
        let announce = serde_json::json!({
            "sessionUpdate": "subagent_update",
            "sessionId": "sess_child_1",
            "title": "Test investigator",
            "description": "查平台差异",
            "cwd": "/tmp/worktree",
            "additionalDirectories": [],
            "capabilities": {"cancel": {}}
        });
        let patch = parse_subagent_update(&announce, Some("sess_parent")).expect("应解析出子会话");
        let mut child = AcpSubagent::default();
        child.apply_patch(&patch);
        assert_eq!(child.session_id, "sess_child_1");
        assert_eq!(child.parent_session_id, "sess_parent");
        assert_eq!(child.title.as_deref(), Some("Test investigator"));
        assert_eq!(child.description.as_deref(), Some("查平台差异"));
        assert_eq!(child.cwd.as_deref(), Some("/tmp/worktree"));
        assert_eq!(child.additional_directories, Some(Vec::new()));
        assert!(child.can_cancel, "capabilities.cancel 是对象才允许取消");

        // 省略的字段 = 不变
        let patch = parse_subagent_update(
            &serde_json::json!({"sessionUpdate": "subagent_update", "sessionId": "sess_child_1"}),
            Some("sess_parent"),
        )
        .unwrap();
        child.apply_patch(&patch);
        assert_eq!(
            child.title.as_deref(),
            Some("Test investigator"),
            "省略字段应保持原值不变"
        );
        assert!(child.can_cancel, "省略 capabilities 不等于清空能力");

        // null = 清空
        let patch = parse_subagent_update(
            &serde_json::json!({
                "sessionUpdate": "subagent_update",
                "sessionId": "sess_child_1",
                "title": null,
                "description": null,
                "cwd": null,
                "additionalDirectories": null,
                "capabilities": null,
                "state": null
            }),
            Some("sess_parent"),
        )
        .unwrap();
        child.apply_patch(&patch);
        assert_eq!(child.title, None, "null 清空标题");
        assert_eq!(child.description, None);
        assert_eq!(child.cwd, None, "清空后回到继承父会话");
        assert_eq!(child.additional_directories, None);
        assert!(!child.can_cancel, "capabilities: null 表示什么都不允许");
        assert_eq!(child.phase, None, "state 清空 = 没有已确认状态（不是 idle）");

        // capabilities 整体替换、不合并
        let patch = parse_subagent_update(
            &serde_json::json!({
                "sessionUpdate": "subagent_update",
                "sessionId": "sess_child_1",
                "capabilities": {}
            }),
            Some("sess_parent"),
        )
        .unwrap();
        child.apply_patch(&patch);
        assert!(!child.can_cancel, "capabilities 整体替换：空对象里没有 cancel");

        // 没有 sessionId 就无从登记
        assert!(
            parse_subagent_update(
                &serde_json::json!({"sessionUpdate": "subagent_update"}),
                Some("sess_parent")
            )
            .is_none()
        );
    }

    #[test]
    fn subagent_state_mirror_is_replaced_as_a_whole() {
        let patch = parse_subagent_update(
            &serde_json::json!({
                "sessionUpdate": "subagent_update",
                "sessionId": "sess_child_1",
                "state": {"state": "idle", "stopReason": "end_turn"}
            }),
            Some("sess_parent"),
        )
        .unwrap();
        let mut child = AcpSubagent::default();
        child.apply_patch(&patch);
        assert_eq!(child.phase, Some(AcpPhase::Idle));
        assert_eq!(child.stop_reason.as_deref(), Some("end_turn"));

        // 整体替换：新的快照把 stopReason 一起换掉
        let patch = parse_subagent_update(
            &serde_json::json!({
                "sessionUpdate": "subagent_update",
                "sessionId": "sess_child_1",
                "state": {"state": "running"}
            }),
            Some("sess_parent"),
        )
        .unwrap();
        child.apply_patch(&patch);
        assert_eq!(child.phase, Some(AcpPhase::Running));
        assert_eq!(child.stop_reason, None, "state 整体替换，旧快照的 stopReason 不该留着");
    }

    #[test]
    fn session_message_parses_sender_and_recipient() {
        let update = serde_json::json!({
            "sessionUpdate": "session_message",
            "messageId": "msg_from_parent_1",
            "senderSessionId": "sess_parent",
            "recipientSessionId": "sess_child_1",
            "senderMessageId": "msg_to_child_1",
            "content": [{"type": "text", "text": "查一下 Windows 上的失败原因"}]
        });
        let message = parse_session_message(&update).expect("应解析出会话间消息");
        assert_eq!(message.message_id.as_deref(), Some("msg_from_parent_1"));
        assert_eq!(message.sender_session_id.as_deref(), Some("sess_parent"));
        assert_eq!(message.recipient_session_id.as_deref(), Some("sess_child_1"));
        assert_eq!(message.sender_message_id.as_deref(), Some("msg_to_child_1"));
        assert_eq!(message.text(), "查一下 Windows 上的失败原因");
    }
}
