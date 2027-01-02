//! chat.py 的 Rust 对应物：应用内聊天总控。
//!
//! - ACP 通道（主路径）：一个线程对应一个 ACP 会话，真流式/思考流/工具
//!   步骤/模型与思考强度与模式切换/应用内多轮上下文/交互审批
//! - one-shot 通道（回退）：无头 `-p` 模式单轮驱动
//!
//! 安全模型（与 launcher.rs 同源）：argv 数组启动白名单可执行文件，
//! prompt 经 stdin 或单个 argv 元素直传，绝不经过 shell；并发任务上限 4；
//! one-shot 600s 墙钟超时；ACP 子进程独立进程组；空闲 10 分钟自动回收。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio::sync::{oneshot, Notify};

use crate::chat::acp::{AcpClient, AcpError, AcpEvent, AcpPhase, AcpSessionState, SessionScope};
use crate::chat::parsers::{chat_backends, resolve_executable, ChatBackend, PromptVia};
use crate::models::ChatThread;
use crate::store::Store;

pub const MAX_CONCURRENT_TASKS: usize = 4;
pub const MAX_USER_ATTACHMENTS: usize = 8;
pub const TASK_TIMEOUT_SECONDS: f64 = 1800.0; // 600→1800：真实任务（跑测试/构建）常超 10 分钟，卡死由用户主动取消
/// 交接润色（源 agent one-shot 写简报）的超时
pub const POLISH_TIMEOUT_SECONDS: u64 = 60;
pub const CANCEL_GRACE_SECONDS: f64 = 8.0;
pub const DEFAULT_MAX_PROMPT_CHARS: usize = 8000;
pub const TITLE_MAX_CHARS: usize = 60;
/// 系统自动注入的上下文附件文件名（与用户本轮附件区分，不滚雪球）
pub const SYSTEM_SEED_NAMES: &[&str] = &[
    "handoff.md",
    "transcript.md",
    "overlay-context.md",
    "thread-history.md",
    "context-map.md",
    "agent-index.md",
];
/// 系统交接提示（起始页 handoff / 会话视图 / 换 Agent）的共同标记：
/// 这类提示只落库展示、不单独发模型，start_turn 并入 prompt 时靠它识别。
pub const HANDOFF_NOTE_MARK: &str = "请先阅读附件";
/// 已结束任务在注册表里保留一段时间：SSE 晚到也能重放（断线重连同理）
pub const TASK_RETENTION_SECONDS: f64 = 900.0;
pub const TASK_RETENTION_MAX: usize = 64;
/// ACP 会话空闲回收：线程 10 分钟无活动即关闭 agent 子进程
pub const ACP_IDLE_SECONDS: f64 = 600.0;
pub const ACP_REAP_INTERVAL: f64 = 60.0;
pub const APPROVAL_TIMEOUT_SECONDS: f64 = 300.0;
/// 回合外活动的静默判定窗口（秒）：最后一次收到回合外更新后静默多久算「agent 停了」。
///
/// 不能取小值：2026-12-23 现场 kimi 的 detached 后台任务最长静默近 5 分钟
/// （23:07:45 → 23:12:25 之间一条 session/update 都没有），窗口太小会把
/// 「还在跑」误判成「跑完了」，用户照旧会以为没事而关掉软件。
pub const POST_TURN_IDLE_SECONDS: u64 = 600;
/// 内容流停滞巡检：回合进行中连续 N 秒无 session/update 即告警（日志）/提示（对话流）。
/// 权限请求、心跳等控制活动不算内容进展——2026-12-08 codebuddy 把更新攒着等权限
/// 解决才冲刷，断流 7 分钟而看门狗零告警（update_tick 被审批请求续期掩盖）。
pub const STALL_SWEEP_INTERVAL: u64 = 15;
pub const CONTENT_STALL_WARN_SECS: u64 = 60;
pub const CONTENT_STALL_HINT_SECS: u64 = 120;

/// 停滞/状态观察：区分协议上报态与客观观测，避免用二选一猜谜文案
#[derive(Clone)]
struct StallWatch {
    tick: u64,
    quiet_since: Instant,
    level: u8,
}
/// 长会话治理：单线程消息超过该数量后打 compaction 触发点标记
pub const HISTORY_COMPACTION_THRESHOLD: usize = 200;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ChatError(pub String);

/// 审批待处理桌面通知钩子：(线程标题, 审批标题)。
/// runtime 装配真实桌面通知；测试注入记录桩（无 OS 依赖）。
pub type NotifyHook = Arc<dyn Fn(&str, &str) + Send + Sync>;

struct PersistSegmentState {
    row_id: Option<i64>,
    row_seq: Option<i64>,
    last_sig: (usize, usize, usize),
}

/// 一个聊天回合的共享事件流：按游标重放，不消费元素（SSE 断线重连安全）。
pub struct Turn {
    pub task_id: String,
    pub thread_id: Mutex<String>,
    events: Mutex<Vec<Value>>,
    notify: Notify,
    finished: AtomicBool,
    finished_at: Mutex<Option<Instant>>,
    assistant_text: Mutex<Vec<String>>,
    thought_text: Mutex<Vec<String>>,
    blocks: Mutex<Vec<Value>>,
    cancel: AtomicBool,
    persist_state: Mutex<PersistSegmentState>,
    segment_gate: Mutex<()>,
    store_ref: std::sync::OnceLock<Arc<Store>>,
    last_content_at: Mutex<Instant>,
}

pub type TurnHandle = Arc<Turn>;

fn segment_text_parts(blocks: &[Value]) -> (String, String) {
    let mut texts = Vec::new();
    let mut thoughts = String::new();
    for block in blocks {
        let kind = block.get("type").and_then(Value::as_str).unwrap_or("");
        let value = block.get("text").and_then(Value::as_str).unwrap_or("");
        if value.is_empty() { continue; }
        if kind == "text" { texts.push(value.to_string()); }
        else if kind == "thought" { thoughts.push_str(value); }
    }
    (texts.join("\n\n"), thoughts)
}

impl Turn {
    pub fn new() -> TurnHandle {
        Arc::new(Turn {
            task_id: uuid::Uuid::new_v4().simple().to_string(),
            thread_id: Mutex::new(String::new()),
            events: Mutex::new(Vec::new()),
            notify: Notify::new(),
            finished: AtomicBool::new(false),
            finished_at: Mutex::new(None),
            assistant_text: Mutex::new(Vec::new()),
            thought_text: Mutex::new(Vec::new()),
            blocks: Mutex::new(Vec::new()),
            cancel: AtomicBool::new(false),
            persist_state: Mutex::new(PersistSegmentState { row_id: None, row_seq: None, last_sig: (0, 0, 0) }),
            segment_gate: Mutex::new(()),
            store_ref: std::sync::OnceLock::new(),
            last_content_at: Mutex::new(Instant::now()),
        })
    }

    pub fn quiet_secs(&self) -> u64 {
        self.last_content_at.lock().unwrap_or_else(|e| e.into_inner()).elapsed().as_secs()
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::SeqCst)
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// _record_block：按时间顺序记录 thought / tool（按 toolCallId 原地更新）/ text / system
    fn record_block_locked(&self, event: &Value) {
        let kind = event.get("type").and_then(Value::as_str);
        match kind {
            Some("system") => {
                let text = event.get("text").and_then(Value::as_str).unwrap_or("");
                if text.is_empty() {
                    return;
                }
                self.blocks.lock().unwrap().push(json!({
                    "type": "system",
                    "code": event.get("code").cloned().unwrap_or(Value::Null),
                    "title": event.get("title").cloned().unwrap_or(Value::Null),
                    "n": event.get("n").cloned().unwrap_or(Value::Null),
                    "text": text,
                }));
            }
            Some("thought") => {
                let chunk = event.get("text").and_then(Value::as_str).unwrap_or("");
                if chunk.is_empty() {
                    return;
                }
                self.thought_text.lock().unwrap().push(chunk.to_string());
                let mut blocks = self.blocks.lock().unwrap();
                if let Some(last) = blocks.last_mut() {
                    if last.get("type").and_then(Value::as_str) == Some("thought") {
                        let merged = format!(
                            "{}{chunk}",
                            last.get("text").and_then(Value::as_str).unwrap_or("")
                        );
                        last["text"] = Value::from(merged);
                        return;
                    }
                }
                blocks.push(json!({"type": "thought", "text": chunk}));
            }
            Some("tool") => {
                let Some(tool) = event.get("tool").filter(|tool| tool.is_object()) else {
                    return;
                };
                let call_id = tool
                    .get("toolCallId")
                    .map(|id| match id {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                let mut blocks = self.blocks.lock().unwrap();
                let existing = blocks.iter_mut().find(|block| {
                    block.get("type").and_then(Value::as_str) == Some("tool")
                        && block
                            .get("toolCallId")
                            .map(|id| {
                                id.as_str() == Some(call_id.as_str())
                                    || id.to_string() == call_id
                            })
                            .unwrap_or(false)
                });
                if let Some(existing) = existing {
                    for field in ["title", "kind", "status", "args"] {
                        if let Some(value) = tool.get(field).and_then(Value::as_str) {
                            if !value.is_empty() {
                                existing[field] = Value::from(value);
                            }
                        }
                    }
                } else {
                    blocks.push(json!({
                        "type": "tool",
                        "toolCallId": call_id,
                        "title": tool.get("title").and_then(Value::as_str).unwrap_or(""),
                        "kind": tool.get("kind").and_then(Value::as_str).unwrap_or(""),
                        "status": tool.get("status").and_then(Value::as_str).unwrap_or("pending"),
                        "args": tool.get("args").and_then(Value::as_str).unwrap_or(""),
                    }));
                }
            }
            Some("text") => {
                let chunk = event.get("text").and_then(Value::as_str).unwrap_or("");
                if chunk.is_empty() {
                    return;
                }
                let replace = event.get("replace").and_then(Value::as_bool).unwrap_or(false);
                let delta = event.get("delta").and_then(Value::as_bool).unwrap_or(false);
                let mut blocks = self.blocks.lock().unwrap();
                if let Some(last) = blocks.last_mut() {
                    if last.get("type").and_then(Value::as_str) == Some("text") {
                        let merged = if replace {
                            chunk.to_string()
                        } else if delta {
                            format!(
                                "{}{chunk}",
                                last.get("text").and_then(Value::as_str).unwrap_or("")
                            )
                        } else {
                            format!(
                                "{}\n\n{chunk}",
                                last.get("text").and_then(Value::as_str).unwrap_or("")
                            )
                        };
                        last["text"] = Value::from(merged);
                        return;
                    }
                }
                blocks.push(json!({"type": "text", "text": chunk}));
            }
            _ => {}
        }
    }

    /// _emit：记录块 + 追加事件 + 唤醒 SSE 订阅者
    pub fn attach_store(&self, store: Arc<Store>) {
        let _ = self.store_ref.set(store);
    }

    /// 只发实时事件，不写 blocks/assistant_text（供协议态等瞬时状态使用）。
    pub fn emit_live_only(&self, event: Value) {
        self.events.lock().unwrap().push(event);
        self.notify.notify_waiters();
    }

    /// 先持久当前段、后推带 segment_message_id/timeline_seq 的 SSE 事件。
    pub fn emit(&self, mut event: Value) {
        let kind = event.get("type").and_then(Value::as_str).map(str::to_string);
        let contentful = match kind.as_deref() {
            Some("text" | "thought") => event.get("text").and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false),
            Some("tool") => true,
            _ => false,
        };
        if contentful {
            *self.last_content_at.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        }
        let is_block = matches!(kind.as_deref(), Some("text" | "thought" | "tool" | "system"));
        {
            let _gate = self.segment_gate.lock().unwrap();
            if is_block { self.record_block_locked(&event); }
            let mut ids = None;
            if let Some(store) = self.store_ref.get() {
                if is_block {
                    let blocks = self.blocks.lock().unwrap().clone();
                    if !blocks.is_empty() {
                        let (text, thinking) = segment_text_parts(&blocks);
                        let tid = self.thread_id.lock().unwrap().clone();
                        if !tid.is_empty() && self.persist_into_locked(store, &tid, &text, &thinking, Some(&blocks), false, None) {
                            let st = self.persist_state.lock().unwrap();
                            ids = st.row_id.zip(st.row_seq);
                        }
                    }
                }
            }
            if let (Some((rid, rseq)), Some(obj)) = (ids, event.as_object_mut()) {
                obj.insert("segment_message_id".into(), json!(rid));
                obj.insert("timeline_seq".into(), json!(rseq));
            }
            self.events.lock().unwrap().push(event);
        }
        self.notify.notify_waiters();
    }

    pub fn emit_text(&self, text: &str, replace: bool, delta: bool) {
        self.emit(json!({
            "type": "text",
            "text": text,
            "replace": replace,
            "delta": delta,
        }));
    }

    pub fn emit_error(&self, text: &str) {
        self.emit(json!({"type": "error", "text": text}));
    }

    pub fn emit_done(&self, extra: Option<Value>) {
        let mut event = json!({"type": "done"});
        if let Some(extra_object) = extra.as_ref().and_then(Value::as_object) {
            if let Some(map) = event.as_object_mut() {
                for (key, value) in extra_object {
                    map.insert(key.clone(), value.clone());
                }
            }
        }
        self.emit(event);
    }

    pub fn finish(&self) {
        *self.finished_at.lock().unwrap() = Some(Instant::now());
        self.finished.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    /// 事件快照（游标之后的部分）+ 是否已结束；SSE 按此重放。
    pub fn snapshot_from(&self, cursor: usize) -> (Vec<Value>, bool) {
        let events = self.events.lock().unwrap();
        (
            events.iter().skip(cursor).cloned().collect(),
            self.is_finished(),
        )
    }

    /// 等待新事件或结束；15s 超时返回（SSE 发 ping）。
    pub async fn wait(&self) {
        let notified = self.notify.notified();
        tokio::time::timeout(Duration::from_secs(15), notified).await.ok();
    }

    fn clear_buffers_locked(&self) {
        self.assistant_text.lock().unwrap().clear();
        self.thought_text.lock().unwrap().clear();
        self.blocks.lock().unwrap().clear();
    }

    fn clear_buffers(&self) {
        let _gate = self.segment_gate.lock().unwrap();
        self.clear_buffers_locked();
    }

    fn persist_into_locked(
        &self,
        store: &Store,
        thread_id: &str,
        text: &str,
        thinking: &str,
        blocks: Option<&Vec<Value>>,
        finalize: bool,
        duration_ms: Option<i64>,
    ) -> bool {
        let blocks_value = blocks.filter(|b| !b.is_empty()).map(|b| Value::Array(b.clone()));
        let empty = text.trim().is_empty() && thinking.trim().is_empty()
            && blocks_value.as_ref().and_then(|v| v.as_array()).map(Vec::is_empty).unwrap_or(true);
        let now = crate::store::utc_now();
        let mut state = self.persist_state.lock().unwrap();
        let ok = if let Some(id) = state.row_id {
            if finalize {
                store.finalize_chat_segment(id, text, thinking, blocks_value.as_ref(), duration_ms.unwrap_or(0), true).is_ok()
            } else {
                store.update_chat_message_content(id, text, thinking, blocks_value.as_ref()).is_ok()
            }
        } else {
            if empty { return false; }
            match store.append_segment_message(thread_id, &self.task_id, text, &now, thinking, blocks_value.as_ref(), finalize) {
                Ok((id, seq)) => { state.row_id = Some(id); state.row_seq = Some(seq); true }
                Err(_) => false,
            }
        };
        if ok {
            if let Some(id) = state.row_id {
                if state.row_seq.is_none() {
                    state.row_seq = store.get_chat_message(id).ok().flatten().and_then(|m| m.timeline_seq);
                }
            }
            state.last_sig = (text.len(), thinking.len(), blocks_value.as_ref().and_then(|v| v.as_array()).map(Vec::len).unwrap_or(0));
        }
        ok
    }

    pub fn persist_into(
        &self,
        store: &Store,
        thread_id: &str,
        text: &str,
        thinking: &str,
        blocks: Option<&Vec<Value>>,
        finalize: bool,
        duration_ms: Option<i64>,
    ) -> bool {
        let _gate = self.segment_gate.lock().unwrap();
        self.persist_into_locked(store, thread_id, text, thinking, blocks, finalize, duration_ms)
    }

    fn flush_persist_locked(&self, store: &Store, thread_id: &str, finalize: bool, duration_ms: Option<i64>) -> bool {
        let (text, thinking) = segment_text_parts(&self.blocks.lock().unwrap());
        let blocks = self.blocks.lock().unwrap().clone();
        self.persist_into_locked(store, thread_id, &text, &thinking, Some(&blocks), finalize, duration_ms)
    }

    pub fn flush_persist(&self, store: &Store, thread_id: &str, finalize: bool, duration_ms: Option<i64>) -> bool {
        let _gate = self.segment_gate.lock().unwrap();
        self.flush_persist_locked(store, thread_id, finalize, duration_ms)
    }

    pub fn checkpoint_tick(&self, store: &Store, thread_id: &str) {
        if self.is_finished() { return; }
        let _gate = self.segment_gate.lock().unwrap();
        let (text, thinking) = segment_text_parts(&self.blocks.lock().unwrap());
        let blocks = self.blocks.lock().unwrap().clone();
        let sig = (text.len(), thinking.len(), blocks.len());
        {
            let state = self.persist_state.lock().unwrap();
            if state.last_sig == sig && state.row_id.is_some() { return; }
        }
        if self.persist_into_locked(store, thread_id, &text, &thinking, Some(&blocks), false, None) {
            self.persist_state.lock().unwrap().last_sig = sig;
        }
    }

    pub fn reset_persist_row(&self) {
        let _gate = self.segment_gate.lock().unwrap();
        if let Some(store) = self.store_ref.get() {
            let tid = self.thread_id.lock().unwrap().clone();
            if !tid.is_empty() { self.flush_persist_locked(store, &tid, true, Some(0)); }
        }
        self.clear_buffers_locked();
        *self.persist_state.lock().unwrap() = PersistSegmentState { row_id: None, row_seq: None, last_sig: (0, 0, 0) };
    }

    pub fn place_steer_and_roll_segment(&self, store: &Store, thread_id: &str, steer_message_id: i64) -> bool {
        let _gate = self.segment_gate.lock().unwrap();
        self.flush_persist_locked(store, thread_id, false, None);
        let current_row = self.persist_state.lock().unwrap().row_id;
        let placed = match store.place_steer_and_close_segment(steer_message_id, current_row) {
            Ok(Some(_)) => true,
            Ok(None) | Err(_) => false,
        };
        if !placed { return false; }
        self.clear_buffers_locked();
        *self.persist_state.lock().unwrap() = PersistSegmentState { row_id: None, row_seq: None, last_sig: (0, 0, 0) };
        if let Ok(Some(msg)) = store.get_chat_message(steer_message_id) {
            if let Ok(value) = serde_json::to_value(msg) {
                self.events.lock().unwrap().push(json!({ "type": "segment_boundary", "message": value }));
            }
        }
        drop(_gate);
        self.notify.notify_waiters();
        true
    }

    /// 回合异常收束：先冲刷已流式吐出的内容；缓冲为空时把错误文本落成一条
    /// 助手消息（对齐 Python/oneshot 的「所有路径结尾无条件 persist」语义）。
    fn settle_turn(
        turn: &TurnHandle,
        store: &Store,
        thread_id: &str,
        error_text: Option<&str>,
        duration_ms: Option<i64>,
    ) {
        if !turn.flush_persist(store, thread_id, true, duration_ms) {
            if let Some(text) = error_text.filter(|text| !text.trim().is_empty()) {
                turn.persist_into(store, thread_id, text, "", None, true, duration_ms);
            }
        }
    }
}

/// 审批等待通道：decide_approval 发送决策，等待方 300s 超时按取消处理。
struct ApprovalEntry {
    thread_id: String,
    sender: oneshot::Sender<Option<String>>,
}

/// 回合外活动：agent 在 ACP prompt 返回之后仍在继续工作的那段时间。
///
/// 2026-12-23 现场（kimi）：长跑命令被放进 detached 后台任务，ACP 的
/// session/prompt 回了 end_turn，但 agent 之后仍会继续发 session/update
/// （后续回合由后台任务完成通知驱动）。我们此前把「没有活动回合」当成
/// 「没有活动」——那些更新整段被丢弃（现场 2600+ 条），界面却显示
/// 「完成于 07:07」，用户完全不知道 agent 还在干活，很可能直接关掉软件。
///
/// 这里把回合外到达的更新接住：留痕、落库，并对外暴露「该线程仍在活动」。
pub(crate) fn is_meaningful_post_turn_update(update: &Value) -> bool {
    match update.get("sessionUpdate").and_then(Value::as_str).unwrap_or("") {
        "agent_message_chunk" | "agent_thought_chunk" => update
            .get("content")
            .and_then(|content| content.get("text"))
            .and_then(Value::as_str)
            .map(|text| !text.is_empty())
            .unwrap_or(false),
        "tool_call" | "tool_call_update" => update
            .get("toolCallId")
            .and_then(Value::as_str)
            .map(|id| !id.is_empty())
            .unwrap_or(false),
        _ => false,
    }
}

/// 静默时要不要打断用户：只有 agent 进程真的退了才是故障。
///
/// 「进程活着但长时间没内容」= 这轮还在跑（长命令、后台任务），不是故障。
/// 2026-12-27 用户反馈：这种提示看着像坏了，反而干扰——界面上让 Running 的圈
/// 一直转就够了，用户自己知道对话没结束、会等（参考客户端即如此）。
fn stall_fault_text(quiet_secs: u64, alive: bool) -> Option<String> {
    if alive {
        return None;
    }
    Some(format!(
        "agent 进程已退出，但这一回合还没收束（{quiet_secs} 秒无响应）"
    ))
}

/// 协议态去重签名：同一状态只向对话流推送一次事实说明。
/// 后台工作列表参与签名——规范要求「列表变了 agent 就重发状态」，
/// 那是同一次状态变化的新快照，必须当成新事实再陈述一次。
fn state_signature(state: &AcpSessionState) -> String {
    let background = match state.background.as_ref() {
        Some(items) => items
            .iter()
            .map(|item| format!("{}:{}", item.kind, item.id))
            .collect::<Vec<_>>()
            .join(","),
        // 未上报 ≠ 没有：两种情况必须落在不同的签名上
        None => "?".to_string(),
    };
    match state.phase {
        AcpPhase::Running => format!("running:{background}"),
        AcpPhase::RequiresAction => format!("requires_action:{background}"),
        AcpPhase::Unreported => "unreported".to_string(),
        // unknown 与 unreported 必须落在不同的签名上：一个是 agent 明说
        // 「观察不到了」，一个是它压根没说过
        AcpPhase::Unknown => format!("unknown:{background}"),
        AcpPhase::Idle => format!(
            "idle:{}:{background}",
            state.stop_reason.as_deref().unwrap_or("")
        ),
    }
}

/// 后台工作项的可读名字（agent 给了 title 就用 title，否则用 id）
fn background_names(state: &AcpSessionState) -> Vec<String> {
    state
        .background
        .as_ref()
        .map(|items| {
            items
                .iter()
                .map(|item| item.label.clone().unwrap_or_else(|| item.id.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// 把 agent 明确上报的状态转成可核实的事实文案（不推测原因）
fn factual_state_text(state: &AcpSessionState) -> Option<String> {
    let reason = state
        .stop_reason
        .as_deref()
        .map(|r| format!("（{r}）"))
        .unwrap_or_default();
    let names = background_names(state);
    match state.phase {
        // 前台在跑时不打扰用户；但「后台还有活」是协议明确的事实，值得说一句
        AcpPhase::Running => {
            if names.is_empty() {
                None
            } else {
                Some(format!(
                    "agent 正在工作，后台有 {} 项工作在运行：{}",
                    names.len(),
                    names.join("、")
                ))
            }
        }
        AcpPhase::Unreported => None,
        // agent 明说「已无法观察这项工作」：不能继续把旧的 running
        // 当成确认中的活动，但也别替它说「已完成」
        AcpPhase::Unknown => {
            if names.is_empty() {
                Some("agent 已无法再观察这项工作（状态未知）".to_string())
            } else {
                Some(format!(
                    "agent 已无法再观察这项工作（状态未知）；此前报告的后台有 {} 项工作：{}",
                    names.len(),
                    names.join("、")
                ))
            }
        }
        AcpPhase::RequiresAction => {
            let base = "agent 正在等待审批或输入".to_string();
            if names.is_empty() {
                Some(base)
            } else {
                Some(format!(
                    "{base}；后台仍有 {} 项工作在运行：{}",
                    names.len(),
                    names.join("、")
                ))
            }
        }
        AcpPhase::Idle => match state.background.as_ref() {
            Some(items) if !items.is_empty() => Some(format!(
                "agent 已报告回合结束{reason}，后台仍有 {} 项工作在运行：{}",
                items.len(),
                names.join("、")
            )),
            Some(_) => Some(format!("agent 已报告回合结束{reason}，无后台工作")),
            None => Some(format!(
                "agent 已报告回合结束{reason}（未报告后台工作列表）"
            )),
        },
    }
}

#[derive(Clone)]
pub struct PostTurnActivity {
    /// 助手正文（回合外说的话）
    pub text: String,
    /// 思考内容
    pub thinking: String,
    /// 过程块（与回合同构：thought / tool / text）
    pub blocks: Vec<Value>,
    /// 未收束的工具调用（kimi 的 detached 任务不给终态，标题是唯一线索）
    pub tools: Vec<Value>,
    /// 落库的助手消息 id（首条回合外更新时创建）
    pub message_id: Option<i64>,
    /// 上次落库时的内容指纹（没变就不重复写）
    pub persisted_signature: (usize, usize, usize),
    /// 成功落库/原地更新的次数：前端据此知道「库里这条消息又变了」该补拉消息流
    pub persisted_revision: u64,
    pub started_at: Instant,
    pub started_at_iso: String,
    pub last_update: Instant,
    pub last_update_at: String,
}

impl PostTurnActivity {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            text: String::new(),
            thinking: String::new(),
            blocks: Vec::new(),
            tools: Vec::new(),
            message_id: None,
            persisted_signature: (0, 0, 0),
            persisted_revision: 0,
            started_at: now,
            started_at_iso: crate::store::utc_now(),
            last_update: now,
            last_update_at: crate::store::utc_now(),
        }
    }

    /// 与 Turn::record_block 同构：按时间顺序记录 thought / tool（按 toolCallId
    /// 原地更新）/ text。块形状必须与前端 appendStreamBlock 对得上。
    fn record(&mut self, update: &Value) {
        let kind = update.get("sessionUpdate").and_then(Value::as_str).unwrap_or("");
        match kind {
            "agent_thought_chunk" => {
                let chunk = update
                    .get("content")
                    .and_then(|content| content.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if chunk.is_empty() {
                    return;
                }
                self.thinking.push_str(chunk);
                if let Some(last) = self.blocks.last_mut() {
                    if last.get("type").and_then(Value::as_str) == Some("thought") {
                        let mut text = last.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                        text.push_str(chunk);
                        last["text"] = json!(text);
                        return;
                    }
                }
                self.blocks.push(json!({"type": "thought", "text": chunk}));
            }
            "agent_message_chunk" => {
                let chunk = update
                    .get("content")
                    .and_then(|content| content.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if chunk.is_empty() {
                    return;
                }
                self.text.push_str(chunk);
                if let Some(last) = self.blocks.last_mut() {
                    if last.get("type").and_then(Value::as_str) == Some("text") {
                        let mut text = last.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                        text.push_str(chunk);
                        last["text"] = json!(text);
                        return;
                    }
                }
                self.blocks.push(json!({"type": "text", "text": chunk}));
            }
            "tool_call" | "tool_call_update" => {
                let call_id = update
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let title = update.get("title").and_then(Value::as_str).map(String::from);
                let tool_kind = update.get("kind").and_then(Value::as_str).map(String::from);
                let status = update.get("status").and_then(Value::as_str).map(String::from);
                // 未收束工具清单：kimi 的 detached 任务不会给终态，
                // 「Starting background: …」这类标题是唯一能告诉用户「还在跑什么」的线索。
                // 同时缓存命令与最新输出尾部供「点图标看详情」弹窗使用（空更新不覆盖旧值）。
                if !call_id.is_empty() {
                    let existing_idx = self
                        .tools
                        .iter()
                        .position(|item| item.get("id").and_then(Value::as_str) == Some(call_id.as_str()));
                    let existing = existing_idx.map(|i| &self.tools[i]);
                    let title_owned = title
                        .clone()
                        .or_else(|| existing.and_then(|e| e.get("title").and_then(Value::as_str)).map(String::from))
                        .unwrap_or_default();
                    let kind_owned = tool_kind
                        .clone()
                        .or_else(|| existing.and_then(|e| e.get("kind").and_then(Value::as_str)).map(String::from))
                        .unwrap_or_default();
                    let status_owned = status
                        .clone()
                        .or_else(|| existing.and_then(|e| e.get("status").and_then(Value::as_str)).map(String::from))
                        .unwrap_or_else(|| "pending".to_string());
                    let raw_input_owned = update
                        .get("rawInput")
                        .filter(|v| v.is_object() && v.as_object().map(|o| !o.is_empty()).unwrap_or(false))
                        .cloned()
                        .or_else(|| {
                            existing
                                .and_then(|e| e.get("detail"))
                                .and_then(|d| d.get("raw_input"))
                                .filter(|v| v.is_object() && v.as_object().map(|o| !o.is_empty()).unwrap_or(false))
                                .cloned()
                        });
                    let is_subagent = existing
                        .and_then(|e| e.get("is_subagent"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                        || detect_subagent_tool(&title_owned, &kind_owned, raw_input_owned.as_ref());

                    let command = if is_subagent {
                        None
                    } else {
                        update
                            .get("rawInput")
                            .and_then(|raw| raw.get("command"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                    };
                    let mut out_texts: Vec<String> = Vec::new();
                    if let Some(items) = update.get("content").and_then(Value::as_array) {
                        for item in items {
                            let text = item
                                .get("content")
                                .and_then(|inner| inner.get("text"))
                                .and_then(Value::as_str)
                                .or_else(|| item.get("text").and_then(Value::as_str));
                            if let Some(t) = text.map(str::trim).filter(|s| !s.is_empty()) {
                                out_texts.push(t.to_string());
                            }
                        }
                    }
                    let raw_out = update
                        .get("rawOutput")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let is_terminal = matches!(status_owned.as_str(), "completed" | "failed" | "cancelled");
                    // 子 agent 流式 content 常是半截参数 JSON（或 Claude 的 prompt 回显），
                    // 只在终态采信文本输出；后台子 agent 永不给终态时由前端回落最新汇报 preview。
                    let output_tail = if is_subagent {
                        if let Some(raw) = raw_out {
                            Some(clean_subagent_summary(raw))
                        } else if is_terminal && !out_texts.is_empty() {
                            Some(clean_subagent_summary(&out_texts.join("\n")))
                        } else {
                            None
                        }
                    } else if !out_texts.is_empty() {
                        Some(tail_chars(&out_texts.join("\n"), 2000))
                    } else {
                        raw_out.map(|s| tail_chars(s, 2000))
                    };
                    let detail_val = approval_detail(update);
                    let has_detail = detail_val
                        .get("texts")
                        .and_then(Value::as_array)
                        .map(|a| !a.is_empty())
                        .unwrap_or(false)
                        || detail_val
                            .get("raw_input")
                            .map(|v| !v.is_null() && v.as_object().map(|o| !o.is_empty()).unwrap_or(true))
                            .unwrap_or(false);
                    let detail_json = if has_detail { Some(detail_val) } else { None };
                    let now_iso = crate::store::utc_now();

                    let mut entry = existing_idx
                        .map(|i| self.tools[i].clone())
                        .unwrap_or_else(|| json!({
                            "id": call_id,
                            "title": "",
                            "kind": "",
                            "status": "pending",
                            "command": "",
                            "output": "",
                            "detail": Value::Null,
                            "updated_at": "",
                        }));
                    if let Some(t) = title.as_ref().filter(|s| !s.is_empty()) {
                        entry["title"] = json!(t);
                    }
                    if let Some(k) = tool_kind.as_ref().filter(|s| !s.is_empty()) {
                        entry["kind"] = json!(k);
                    }
                    entry["status"] = json!(status_owned);

                    if is_subagent {
                        let (title_stype, title_desc) = subagent_meta_from_title(&title_owned);
                        let prev_str = |key: &str| {
                            existing
                                .and_then(|e| e.get(key))
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .map(String::from)
                        };
                        let raw_str = |key: &str| {
                            raw_input_owned
                                .as_ref()
                                .and_then(|r| r.get(key))
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(String::from)
                        };
                        let stype = raw_str("subagent_type").or(title_stype).or_else(|| prev_str("subagent_type")).unwrap_or_default();
                        let desc = raw_str("description").or(title_desc).or_else(|| prev_str("description")).unwrap_or_default();
                        let prompt = raw_str("prompt")
                            .map(|s| s.chars().take(8000).collect::<String>())
                            .or_else(|| prev_str("prompt"))
                            .unwrap_or_default();
                        let run_bg = raw_input_owned
                            .as_ref()
                            .and_then(|r| r.get("run_in_background"))
                            .and_then(Value::as_bool)
                            .or_else(|| existing.and_then(|e| e.get("run_in_background")).and_then(Value::as_bool))
                            .or_else(|| {
                                if title_owned.to_ascii_lowercase().starts_with("launching background ") {
                                    Some(true)
                                } else {
                                    None
                                }
                            });
                        entry["is_subagent"] = json!(true);
                        entry["command"] = json!("");
                        entry["subagent_type"] = json!(stype);
                        entry["description"] = json!(desc);
                        entry["prompt"] = json!(prompt);
                        entry["run_in_background"] = json!(run_bg);
                        if let Some(out) = output_tail.as_ref() {
                            entry["output"] = json!(out);
                        }
                    } else {
                        if let Some(c) = command.as_ref() {
                            entry["command"] = json!(c);
                        }
                        if let Some(out) = output_tail.as_ref() {
                            entry["output"] = json!(out);
                        }
                    }
                    if let Some(mut detail) = detail_json {
                        if is_subagent {
                            let missing_raw = detail
                                .get("raw_input")
                                .map(|v| !v.is_object() || v.as_object().map(|o| o.is_empty()).unwrap_or(false))
                                .unwrap_or(true);
                            if missing_raw {
                                if let Some(prev_raw) = raw_input_owned.as_ref() {
                                    detail["raw_input"] = prev_raw.clone();
                                }
                            }
                        }
                        entry["detail"] = detail;
                    }
                    entry["updated_at"] = json!(now_iso);
                    if let Some(i) = existing_idx {
                        self.tools[i] = entry;
                    } else {
                        self.tools.push(entry);
                    }
                }
                // 过程块：按 toolCallId 原地更新
                if let Some(existing) = self.blocks.iter_mut().find(|block| {
                    block.get("type").and_then(Value::as_str) == Some("tool")
                        && block.get("toolCallId").and_then(Value::as_str) == Some(call_id.as_str())
                }) {
                    if let Some(title) = title {
                        existing["title"] = json!(title);
                    }
                    if let Some(kind) = tool_kind {
                        existing["kind"] = json!(kind);
                    }
                    if let Some(status) = status {
                        existing["status"] = json!(status);
                    }
                    let args = tool_args_summary(update.get("rawInput"));
                    if !args.is_empty() {
                        existing["args"] = json!(args);
                    }
                } else {
                    self.blocks.push(json!({
                        "type": "tool",
                        "toolCallId": call_id,
                        "title": title.unwrap_or_default(),
                        "kind": tool_kind.unwrap_or_default(),
                        "status": status.unwrap_or_else(|| "pending".to_string()),
                        "args": tool_args_summary(update.get("rawInput")),
                    }));
                }
            }
            _ => {}
        }
    }

    /// 记一条系统事实（system 块）：回合外的事实也要落库，刷新后仍在
    fn record_system_fact(&mut self, code: &str, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let already = self.blocks.iter().any(|block| {
            block.get("type").and_then(Value::as_str) == Some("system")
                && block.get("text").and_then(Value::as_str) == Some(text)
        });
        if already {
            return;
        }
        self.blocks.push(json!({
            "type": "system",
            "code": code,
            "title": Value::Null,
            "n": Value::Null,
            "text": text,
        }));
    }

    fn unfinished_tools(&self) -> Vec<Value> {
        self.tools
            .iter()
            .filter(|item| {
                let status = item.get("status").and_then(Value::as_str).unwrap_or("");
                !matches!(status, "completed" | "failed" | "cancelled")
            })
            .cloned()
            .collect()
    }

    /// 给界面看的一行摘要（最近一次说的话）
    fn preview(&self) -> String {
        let text = self.text.trim();
        if text.is_empty() {
            return String::new();
        }
        let mut preview: String = text.chars().take(200).collect();
        if text.chars().count() > 200 {
            preview.push('…');
        }
        preview
    }
}

/// 预建待复用会话（权限自动取消泵随预建任务存续；bind 复用后登记进注册表）
pub struct PendingSession {
    pub client: AcpClient,
    pub last_used: Instant,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SteerItem {
    pub id: String,
    pub thread_id: String,
    pub text: String,
    pub attachments: Vec<Value>,
    pub state: String,
    pub kind: String,
    pub created_at: String,
    /// 落库的用户消息 id：前端在插话消费前只展示队列卡，不把它重复渲染进聊天历史
    pub message_id: Option<i64>,
}

pub struct ChatManager {
    self_weak: Mutex<std::sync::Weak<ChatManager>>,
    #[cfg(test)]
    pub test_acp_override: Mutex<Option<Vec<String>>>,
    #[cfg(test)]
    pub test_polish_exe_override: Mutex<Option<String>>,
    pub store: Arc<Store>,
    pub uploads_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    #[allow(dead_code)] // M2-6 handoff 驱动项目记忆初始化时读取
    pub memory_enabled: bool,
    /// 单元测试置 false：stub 隔离环境里探测真实 agent 会串台
    #[allow(dead_code)]
    pub probe_configs: bool,
    turns: Mutex<HashMap<String, TurnHandle>>,
    steers: Mutex<HashMap<String, Vec<SteerItem>>>,
    starting_threads: Mutex<HashSet<String>>,
    acp_clients: Mutex<HashMap<String, (AcpClient, Instant)>>,
    thread_init_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    needs_history_recovery: Mutex<HashSet<String>>,
    approvals: Mutex<HashMap<String, ApprovalEntry>>,
    /// 每个来源最近一次会话的 configOptions（起始页 chips 数据源）
    config_cache: Mutex<HashMap<String, Vec<Value>>>,
    config_cache_path: PathBuf,
    /// 起始页选中 agent 即预建的 ACP 会话（cwd=home）
    pending_sessions: Mutex<HashMap<String, PendingSession>>,
    prefetching: Mutex<HashSet<String>>,
    /// 审批等待上限（默认 APPROVAL_TIMEOUT_SECONDS；测试注入短值）
    approval_timeout: Mutex<Duration>,
    /// 审批待处理桌面通知钩子（runtime 装配真实通知；测试注入记录桩）
    approval_notify: Mutex<Option<NotifyHook>>,
    /// 内容流停滞巡检状态：thread → (上次 content_tick, 上次变化时刻, 已告警档位)
    stall_state: Mutex<HashMap<String, StallWatch>>,
    /// 回合外活动：agent 在 ACP prompt 返回之后仍在继续工作的那段时间
    post_turn: Mutex<HashMap<String, PostTurnActivity>>,
    /// 回合外收到的 session/update 计数（排障留痕：这些更新此前整段被丢弃）
    post_turn_updates: Mutex<HashMap<String, u64>>,
    /// 每个线程最近一次 agent 上报的上下文用量（P0-2；只存 agent 明确给出的数字）
    usage: Mutex<HashMap<String, crate::chat::acp::AcpUsage>>,
    /// 每个线程 agent 广播的斜杠命令（P1-2；只存 agent 自己广告过的条目）
    available_commands: Mutex<HashMap<String, Vec<crate::chat::acp::AcpCommand>>>,
    /// agent 上报的执行计划（thread → plans；ACP v2 plan_update / plan_removed）
    plans: Mutex<HashMap<String, Vec<crate::chat::acp::AcpPlan>>>,
    /// 每个线程最近一次「已陈述的协议态」（签名 + 文案）
    /// 签名含后台工作列表——列表变了就是新事实，必须再说一次。
    reported_state_signatures: Mutex<HashMap<String, (String, String)>>,
}

impl ChatManager {
    pub fn new(
        store: Arc<Store>,
        uploads_dir: Option<PathBuf>,
        memory_enabled: bool,
        probe_configs: bool,
    ) -> Arc<Self> {
        let data_dir = uploads_dir
            .as_ref()
            .and_then(|dir| dir.parent().map(Path::to_path_buf));
        let config_cache_path = data_dir
            .clone()
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".session-trail")
            })
            .join("config-cache.json");
        let manager = Arc::new(ChatManager {
            self_weak: Mutex::new(std::sync::Weak::new()),
            #[cfg(test)]
            test_acp_override: Mutex::new(None),
            #[cfg(test)]
            test_polish_exe_override: Mutex::new(None),
            store: store.clone(),
            uploads_dir,
            data_dir,
            memory_enabled,
            probe_configs,
            turns: Mutex::new(HashMap::new()),
            steers: Mutex::new(HashMap::new()),
            starting_threads: Mutex::new(HashSet::new()),
            acp_clients: Mutex::new(HashMap::new()),
            thread_init_locks: Mutex::new(HashMap::new()),
            needs_history_recovery: Mutex::new(HashSet::new()),
            approvals: Mutex::new(HashMap::new()),
            config_cache: Mutex::new(HashMap::new()),
            config_cache_path,
            pending_sessions: Mutex::new(HashMap::new()),
            prefetching: Mutex::new(HashSet::new()),
            approval_timeout: Mutex::new(Duration::from_secs_f64(APPROVAL_TIMEOUT_SECONDS)),
            approval_notify: Mutex::new(None),
            stall_state: Mutex::new(HashMap::new()),
            post_turn: Mutex::new(HashMap::new()),
            post_turn_updates: Mutex::new(HashMap::new()),
            usage: Mutex::new(HashMap::new()),
            available_commands: Mutex::new(HashMap::new()),
            plans: Mutex::new(HashMap::new()),
            reported_state_signatures: Mutex::new(HashMap::new()),
        });
        *manager.self_weak.lock().unwrap() = Arc::downgrade(&manager);
        manager.load_config_cache();
        // 重启恢复未 drain 的本地排队插话：只回内存队列卡，不回填主历史（timeline_seq 仍 NULL）。
        if let Ok(rows) = manager.store.list_queued_steer_messages() {
            let mut steers = manager.steers.lock().unwrap();
            for msg in rows {
                let thread_id = msg.thread_id.clone();
                steers.entry(thread_id).or_default().push(SteerItem {
                    id: format!("db-queued-{}", msg.id),
                    thread_id: msg.thread_id,
                    text: msg.text,
                    attachments: msg.attachments,
                    state: "queued".to_string(),
                    kind: msg.steer_kind.unwrap_or_else(|| "queue_turn".to_string()),
                    created_at: msg.created_at,
                    message_id: Some(msg.id),
                });
            }
        }
        // 进程重启后残留的 pending 审批行：内存等待者已随进程消失，这些行既不会
        // 被决策也不会被超时收束——前端每 2s 的轮询把卡片反复加回来（点了又弹，
        // 2026-12-23 现场）。启动即收束为 orphaned，侧栏徽标同步消失。
        match manager.store.abandon_pending_approvals() {
            Ok(count) if count > 0 => {
                crate::logging::info(&format!(
                    "abandoned {count} orphan pending approvals (left over from a previous run)"
                ));
            }
            Ok(_) => {}
            Err(error) => {
                crate::logging::warn(&format!("abandon pending approvals failed: {error}"));
            }
        }
        manager
    }

    /// 启动空闲回收循环 + 内容停滞巡检 + 配置预取（必须在 tokio runtime 上下文内调用一次）。
    pub fn start_background(&self) {
        self.cleanup_stale_tmp_dirs();
        {
            let manager = self.arc();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(ACP_REAP_INTERVAL as u64)).await;
                    manager.reap_idle_clients().await;
                }
            });
        }
        {
            let manager = self.arc();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(STALL_SWEEP_INTERVAL)).await;
                    manager.sweep_stream_stalls();
                }
            });
        }
        self.prefetch_all_configs();
    }

    /// 会话状态巡检（每 STALL_SWEEP_INTERVAL 秒）：
    /// 1) agent 上报 state_update 时，直接按协议态（Running / RequiresAction /
    ///    Idle + background）陈述事实，不再用计时器猜「后台任务还是挂起」；
    /// 2) agent 未上报状态时，静默超过 120s **只记日志，不打断用户**——
    ///    回合没结束就说明这轮还在跑，界面上转着的圈已经说清楚了（2026-12-27
    ///    用户反馈：「无流式内容」那种提示看着像坏了，反而干扰；参考客户端就是让
    ///    Running 的圈一直转）。只有 agent 进程真的退了才提示——那是故障，不是「在等」。
    ///    控制活动（usage_update 等）不算内容进展。
    fn sweep_stream_stalls(&self) {
        // 回合外活动的落库与收束（每 15s 一次）
        self.flush_post_turn_activities();
        let clients = self.acp_clients.lock().unwrap().clone();
        let mut state = self.stall_state.lock().unwrap();
        let mut live_threads: HashSet<String> = HashSet::new();
        for (thread_id, (client, _since)) in &clients {
            let Some(turn) = self.active_turn_for(thread_id) else {
                continue;
            };
            if turn.is_finished() {
                continue;
            }
            live_threads.insert(thread_id.clone());
            let session = client.session_state();
            if session.state_reported {
                // 已上报协议态：不再用「120 秒没动静」猜谜。
                // 事实本身由事件驱动路径陈述（收到 state_update 即刻说），
                // 这里只负责「不要在已有事实时再叠一层猜测」。
                continue;
            }
            let tick = client.content_tick();
            let entry = state.entry(thread_id.clone()).or_insert_with(|| StallWatch {
                tick,
                quiet_since: Instant::now(),
                level: 0,
            });
            if entry.tick != tick {
                *entry = StallWatch {
                    tick,
                    quiet_since: Instant::now(),
                    level: 0,
                };
                continue;
            }
            let quiet_secs = entry.quiet_since.elapsed().as_secs();
            if quiet_secs >= CONTENT_STALL_HINT_SECS && entry.level < 2 {
                entry.level = 2;
                let tools = &session.unfinished_tools;
                let tool_names: Vec<String> = tools
                    .iter()
                    .map(|item| item.label.clone().unwrap_or_else(|| item.id.clone()))
                    .collect();
                let tools_text = if tool_names.is_empty() {
                    "无未完成工具".to_string()
                } else {
                    format!("未完成工具 {} 项：{}", tool_names.len(), tool_names.join("、"))
                };
                let alive = client.alive();
                crate::logging::warn(&format!(
                    "chat stream observation: thread={thread_id} quiet={quiet_secs}s \
                     {tools_text} agent_alive={alive} state_reported=false"
                ));
                // 回合还在跑就不打断：圈转着就够了，用户知道这轮没结束、会等。
                // 「进程活着但安静」不是故障；只有进程真退了才提示，那是真故障。
                if let Some(text) = stall_fault_text(quiet_secs, alive) {
                    turn.emit(json!({
                        "type": "system",
                        "code": "stream_stall",
                        "n": quiet_secs,
                        "text": text,
                        "unfinished_tools": tool_names,
                        "process_alive": false,
                        "state_reported": false,
                    }));
                }
            } else if quiet_secs >= CONTENT_STALL_WARN_SECS && entry.level < 1 {
                entry.level = 1;
                crate::logging::warn(&format!(
                    "chat stream quiet: thread={thread_id} no content for {quiet_secs}s \
                     (state unreported)"
                ));
            }
        }
        // 已无进行中回合的线程清状态（下次新回合从零计时）
        state.retain(|thread_id, _| live_threads.contains(thread_id));
    }

    fn arc(&self) -> Arc<ChatManager> {
        self.self_weak
            .lock()
            .unwrap()
            .upgrade()
            .expect("ChatManager Arc dropped")
    }

    pub fn uploads_root(&self) -> PathBuf {
        self.uploads_dir.clone().unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".session-trail/chat_uploads")
        })
    }

    // ---- configOptions 磁盘缓存（切换 agent 时 chips 立即显示） ----

    fn load_config_cache(&self) {
        let Ok(raw) = std::fs::read_to_string(&self.config_cache_path) else {
            return;
        };
        let Ok(data) = serde_json::from_str::<Value>(&raw) else {
            return;
        };
        if let Some(object) = data.as_object() {
            let mut cache = self.config_cache.lock().unwrap();
            for (source, options) in object {
                if let Some(options) = options.as_array() {
                    cache.insert(source.clone(), options.clone());
                }
            }
        }
    }

    fn store_config_cache(&self, source: &str, options: Vec<Value>) {
        let mut cache = self.config_cache.lock().unwrap();
        cache.insert(source.to_string(), options);
        self.save_config_cache(&cache);
    }

    fn save_config_cache(&self, cache: &HashMap<String, Vec<Value>>) {
        if let Some(parent) = self.config_cache_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let data = serde_json::to_string(&cache).unwrap_or_default();
        let _ = std::fs::write(&self.config_cache_path, data);
    }

    // ---- 能力盘点 ----

    pub fn capabilities(&self) -> Vec<Value> {
        let backends = chat_backends();
        let mut capabilities: Vec<Value> = Vec::new();
        for source in [
            "claude-code",
            "codex",
            "opencode",
            "kimi-code",
            "minimax-code",
            "mimo-code",
            "codebuddy",
            "zcode",
        ] {
            let Some(backend) = backends.get(source) else {
                continue;
            };
            capabilities.push(json!({
                "source": source,
                "executable": backend.executable,
                "available": backend.resolve_executable().is_some(),
                "acp": backend.resolve_acp_command().is_some(),
            }));
        }
        capabilities
    }

    fn backend(&self, source: &str) -> Result<ChatBackend, ChatError> {
        chat_backends()
            .remove(source)
            .ok_or_else(|| ChatError("chat unsupported for source".to_string()))
    }

    /// 只读解析 workdir 所属项目根（供 HTTP 门禁预判 ensure_handoff_memory 实际写入根）。
    pub fn project_root_for_workdir(&self, workdir: &str) -> Option<String> {
        self.project_root_of_workdir(workdir)
    }

    fn project_root_of_workdir(&self, workdir: &str) -> Option<String> {
        let manual = crate::projects::load_manual_roots(&self.store).unwrap_or_default();
        let hidden = crate::projects::load_hidden_roots(&self.store).unwrap_or_default();
        let mut cache = std::collections::HashMap::new();
        crate::projects::resolve_project_root_filtered(
            workdir,
            &crate::projects::home_normalized(),
            &manual,
            &hidden,
            &mut cache,
        )
    }

    /// 真·额度避让：preferred 优先、其余可执行 CLI 候选排后，交给 prefer_not_limited 选首个未受限者。
    pub fn pick_available_agent(&self, preferred: &str) -> Result<String, ChatError> {
        self.backend(preferred)?;
        let mut candidates: Vec<String> = Vec::new();
        if let Ok(b) = self.backend(preferred) {
            if b.resolve_executable().is_some() {
                candidates.push(preferred.to_string());
            }
        }
        let mut others: Vec<String> = chat_backends()
            .into_iter()
            .filter(|(key, b)| *key != preferred && b.resolve_executable().is_some())
            .map(|(key, _)| key.to_string())
            .collect();
        others.sort();
        candidates.extend(others);
        if candidates.is_empty() {
            return Err(ChatError("executable not found".to_string()));
        }
        if let Some(data_dir) = &self.data_dir {
            let refs: Vec<&str> = candidates.iter().map(String::as_str).collect();
            return crate::quota::prefer_not_limited(&refs, data_dir)
                .ok_or_else(|| ChatError("all available agents are currently rate-limited".to_string()));
        }
        Ok(candidates[0].clone())
    }

    /// 回合收束回写：若本线程被项目 TASKS.md 任务关联，把最近助手结论写进任务子条目。
    pub fn writeback_task_progress(&self, thread_id: &str) {
        if !self.memory_enabled {
            return;
        }
        let Ok(Some(thread)) = self.store.get_thread(thread_id) else {
            return;
        };
        let Some(root) = self.project_root_of_workdir(&thread.workdir) else {
            return;
        };
        let tasks = crate::project_memory::read_tasks(std::path::Path::new(&root));
        if !tasks.iter().any(|t| t.thread_id.as_deref() == Some(thread_id)) {
            return;
        }
        let Ok(msgs) = self.store.thread_messages(thread_id, 10_000) else {
            return;
        };
        let Some(last_reply) = msgs
            .iter()
            .rev()
            .find(|m| m.role == "assistant" && !m.text.trim().is_empty())
        else {
            return;
        };
        crate::project_memory::writeback_task_conclusion(
            std::path::Path::new(&root),
            thread_id,
            &last_reply.text,
        );
    }

    pub fn max_prompt_chars(&self, source: &str) -> usize {
        // 对齐 adapters.chat_support：claude 100k，其余 8000
        if source == "claude-code" {
            100_000
        } else {
            DEFAULT_MAX_PROMPT_CHARS
        }
    }

    pub fn source_config(&self, source: &str) -> Vec<Value> {
        self.config_cache
            .lock()
            .unwrap()
            .get(source)
            .cloned()
            .unwrap_or_default()
    }

    // ---- 线程管理 ----

    pub fn create_thread(
        &self,
        source: &str,
        workdir: Option<&str>,
        title: Option<&str>,
        config: &serde_json::Map<String, Value>,
        respect_quota: bool,
    ) -> Result<ChatThread, ChatError> {
        let source_owned = if respect_quota {
            self.pick_available_agent(source)?
        } else {
            source.to_string()
        };
        let source = source_owned.as_str();
        let backend = self.backend(source)?;
        if backend.resolve_executable().is_none() {
            return Err(ChatError("executable not found".to_string()));
        }
        let directory = match workdir {
            Some(workdir) => expand_user(workdir),
            None => dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")),
        };
        if !directory.is_dir() {
            return Err(ChatError("workdir does not exist".to_string()));
        }
        let now = crate::store::utc_now();
        let title_text = (title.unwrap_or("")).trim().to_string();
        let truncated: String = title_text.chars().take(TITLE_MAX_CHARS).collect();
        let thread = ChatThread {
            id: uuid::Uuid::new_v4().simple().to_string(),
            source: source.to_string(),
            title: if truncated.is_empty() {
                "New chat".to_string()
            } else {
                truncated
            },
            workdir: directory.to_string_lossy().into_owned(),
            created_at: now.clone(),
            updated_at: now,
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: config.clone(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        self.store
            .create_thread(&thread)
            .map_err(|error| ChatError(error.to_string()))?;
        Ok(thread)
    }

    /// None=可见线程；Some(true)=只看隐藏（侧栏恢复面板用）
    pub fn list_threads(&self, hidden: Option<bool>) -> Result<Vec<ChatThread>, ChatError> {
        let result = if hidden == Some(true) {
            self.store.list_hidden_threads(1_000_000)
        } else {
            self.store.list_threads(1_000_000)
        };
        result.map_err(|error| ChatError(error.to_string()))
    }

    /// 分页取可见线程（P1-3）：返回 (本页线程, 可见线程总数)。
    /// limit=None ⇒ 不限条数（与现状等价）；offset 越界时返回空页。
    /// 注意：project_root 是派生值（按 workdir 反查项目），只能在 API 层过滤，
    /// 因此这里的分页是「先取全量再切片」——收益在响应体积与 DOM 节点数，不是 DB 层分页。
    pub fn list_threads_page(
        &self,
        limit: Option<i64>,
        offset: i64,
    ) -> Result<(Vec<ChatThread>, i64), ChatError> {
        let all = self
            .store
            .list_threads(1_000_000)
            .map_err(|error| ChatError(error.to_string()))?;
        let total = self
            .store
            .count_visible_threads()
            .map_err(|error| ChatError(error.to_string()))?;
        let start = offset.max(0) as usize;
        let page: Vec<ChatThread> = match limit {
            Some(limit) => all
                .into_iter()
                .skip(start)
                .take(limit.max(0) as usize)
                .collect(),
            None => all.into_iter().skip(start).collect(),
        };
        Ok((page, total))
    }

    /// 置顶/取消置顶（P1-3）。置顶是"标记"不是搬家：线程仍留在原项目位置。
    pub fn set_thread_pinned(&self, thread_id: &str, pinned: bool) -> Result<(), ChatError> {
        let changed = self
            .store
            .set_thread_pinned(thread_id, pinned)
            .map_err(|error| ChatError(error.to_string()))?;
        if changed == 0 {
            return Err(ChatError("thread not found".to_string()));
        }
        Ok(())
    }

    /// 设置/清除线程 emoji（P1-3，装饰性标记）。
    pub fn set_thread_emoji(&self, thread_id: &str, emoji: Option<&str>) -> Result<(), ChatError> {
        let changed = self
            .store
            .set_thread_emoji(thread_id, emoji)
            .map_err(|error| ChatError(error.to_string()))?;
        if changed == 0 {
            return Err(ChatError("thread not found".to_string()));
        }
        Ok(())
    }

    pub fn get_thread(&self, thread_id: &str) -> Result<ChatThread, ChatError> {
        self.store
            .get_thread(thread_id)
            .map_err(|error| ChatError(error.to_string()))?
            .ok_or_else(|| ChatError("thread not found".to_string()))
    }

    pub fn save_upload(
        &self,
        thread_id: &str,
        name: &str,
        data: &[u8],
    ) -> Result<PathBuf, ChatError> {
        // safe_name：非 [\w.\-\u4e00-\u9fff] 折叠为 "_"，截 120 字符
        let source_name = if name.is_empty() { "file" } else { name };
        let mut safe_name = String::new();
        for ch in source_name.chars() {
            let keep = ch.is_alphanumeric()
                || matches!(ch, '.' | '-' | '_')
                || ('\u{4e00}'..='\u{9fff}').contains(&ch);
            safe_name.push(if keep { ch } else { '_' });
            if safe_name.chars().count() >= 120 {
                break;
            }
        }
        let safe_name = if safe_name.is_empty() {
            "file".to_string()
        } else {
            safe_name
        };
        let directory = self.uploads_root().join(thread_id);
        std::fs::create_dir_all(&directory).map_err(|error| ChatError(error.to_string()))?;
        let id = uuid::Uuid::new_v4().simple().to_string();
        let short: String = id.chars().take(8).collect();
        let target = directory.join(format!("{short}-{safe_name}"));
        std::fs::write(&target, data).map_err(|error| ChatError(error.to_string()))?;
        Ok(target)
    }

    // ---- start_turn 编排 ----

    pub fn start_turn(
        &self,
        thread_id: &str,
        prompt: &str,
        attachments: &[Value],
    ) -> Result<String, ChatError> {
        self.start_turn_with_options(thread_id, prompt, attachments, true)
    }

    fn start_turn_with_options(
        &self,
        thread_id: &str,
        prompt: &str,
        attachments: &[Value],
        record_user: bool,
    ) -> Result<String, ChatError> {
        self.start_turn_with_options_internal(thread_id, prompt, attachments, record_user, &[])
    }

    fn start_turn_with_options_internal(
        &self,
        thread_id: &str,
        prompt: &str,
        attachments: &[Value],
        record_user: bool,
        initial_steer_ids: &[i64],
    ) -> Result<String, ChatError> {
        let thread = self.get_thread(thread_id)?;
        let backend = self.backend(&thread.source)?;
        let executable = backend
            .resolve_executable()
            .ok_or_else(|| ChatError(format!("{} not found", backend.executable)))?;
        let prompt = prompt.trim();
        if prompt.is_empty() && attachments.is_empty() {
            return Err(ChatError("empty prompt".to_string()));
        }
        let max_chars = self.max_prompt_chars(&thread.source);
        if prompt.chars().count() > max_chars {
            return Err(ChatError(format!("prompt exceeds {max_chars} characters")));
        }
        // 附件统一为路径引用：kind=path（零拷贝）与 kind=upload（已落盘）
        // 在 agent 视角等价——都是本机可读的文件路径。
        let mut user_attachments: Vec<Value> = Vec::new();
        for att in attachments {
            let Some(path_value) = att
                .get("path")
                .and_then(Value::as_str)
                .filter(|path| !path.is_empty())
            else {
                return Err(ChatError("invalid attachment path".to_string()));
            };
            let path_obj = expand_user(path_value);
            if !path_obj.is_file() {
                return Err(ChatError("attachment missing".to_string()));
            }
            let fallback = path_obj
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let display_name: String = att
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&fallback)
                .chars()
                .take(200)
                .collect();
            user_attachments.push(json!({
                "kind": att.get("kind").and_then(Value::as_str).unwrap_or("upload"),
                "name": display_name,
                "path": path_obj.to_string_lossy(),
                "mime": att.get("mime").and_then(Value::as_str).unwrap_or(""),
            }));
        }
        if user_attachments.len() > MAX_USER_ATTACHMENTS {
            return Err(ChatError("too many attachments".to_string()));
        }

        // 并发限流 + 同线程防重入 + 清理已过期任务（写库前原子占位）
        {
            let mut turns = self.turns.lock().unwrap();
            prune_locked(&mut turns);
            let active = turns.values().filter(|turn| !turn.is_finished()).count();
            let starting = self.starting_threads.lock().unwrap();
            let thread_busy = turns.values().any(|turn| {
                !turn.is_finished() && turn.thread_id.lock().unwrap().as_str() == thread_id
            });
            if starting.contains(thread_id) || thread_busy {
                return Err(ChatError("thread already running".to_string()));
            }
            if active + starting.len() >= MAX_CONCURRENT_TASKS {
                return Err(ChatError("too many running chats".to_string()));
            }
        }
        // 新回合接管同一 ACP 会话：回合外活动（agent 在上一回合结束后仍在
        // 继续的工作）就此收束——内容先落库，不能因为用户又发了一条就抹掉痕迹
        self.close_post_turn_activity(thread_id);
        self.starting_threads
            .lock()
            .unwrap()
            .insert(thread_id.to_string());

        let result = self.begin_turn(&thread, &backend, executable, prompt, user_attachments, record_user, initial_steer_ids);
        if result.is_err() {
            self.starting_threads.lock().unwrap().remove(thread_id);
        }
        result
    }

    fn begin_turn(
        &self,
        thread: &ChatThread,
        backend: &ChatBackend,
        executable: String,
        prompt: &str,
        user_attachments: Vec<Value>,
        record_user: bool,
        initial_steer_ids: &[i64],
    ) -> Result<String, ChatError> {
        let thread_id = thread.id.clone();
        // 区分「用户本轮附件」与「系统上下文种子附件」：
        // - chat_messages 只保存用户本轮附件，避免旧附件滚雪球；
        // - 系统种子（交接说明 + 交接文件）只在 agent 还没就它开口时并入
        //   （首启 / 交接首轮 / 视图首轮 / 换 Agent 首轮），判据见
        //   pending_system_seeds。判据不能是「线程有没有 ACP 会话」——
        //   选中线程时前端要拉一次配置项，那次探测就会建出会话并落库
        //   acp_session_id，首轮的种子并入会被误跳过（2026-12-22 22:09 现场：
        //   新 agent 只收到「继续」两个字，交接文件从未送达）。
        let mut prompt_attachments = user_attachments.clone();
        let mut handoff_notes: Vec<String> = Vec::new();
        let existing = self
            .store
            .thread_messages(thread_id.as_str(), 10_000)
            .map_err(|error| ChatError(error.to_string()))?;
        let pending_seeds = Self::pending_system_seeds(&existing);
        // 交接提示语（“你刚接手本线程…请先阅读附件 thread-history.md…”）
        // 只落库、不随回合发出——agent 实际只收到用户的下一句话便以为
        // 对话从零开始。这里把全部提示语并入本回合 prompt。
        for seed in &pending_seeds {
            if seed.text.contains(HANDOFF_NOTE_MARK) && !handoff_notes.contains(&seed.text) {
                handoff_notes.push(seed.text.clone());
            }
        }
        // 换 Agent 首轮：把资料地图里的内联速览段（最近主线 + 三件套/底稿/索引路径）
        // 直接拼进发往 agent 的 prompt；只写内存变量、不落 chat_messages，下一轮不再重复。
        for seed in &pending_seeds {
            for att in &seed.attachments {
                if att.get("name").and_then(Value::as_str)
                    != Some(crate::chat::context_map::CONTEXT_MAP_FILENAME)
                {
                    continue;
                }
                let Some(path) = att.get("path").and_then(Value::as_str) else {
                    continue;
                };
                let Ok(raw) = std::fs::read_to_string(path) else {
                    continue;
                };
                if let Some(inline) = crate::chat::context_map::extract_inline_section(&raw) {
                    if !handoff_notes.contains(&inline) {
                        handoff_notes.push(inline);
                    }
                }
            }
        }
        for seed in &pending_seeds {
            for att in &seed.attachments {
                let Some(name) = att.get("name").and_then(Value::as_str) else {
                    continue;
                };
                if !SYSTEM_SEED_NAMES.contains(&name) {
                    continue;
                }
                let Some(path) = att.get("path").and_then(Value::as_str) else {
                    continue;
                };
                if !Path::new(path).is_file() {
                    continue;
                }
                if !prompt_attachments
                    .iter()
                    .any(|item| item.get("path").and_then(Value::as_str) == Some(path))
                {
                    let truncated: String = name.chars().take(200).collect();
                    prompt_attachments.push(json!({
                        "kind": att.get("kind").and_then(Value::as_str).unwrap_or("upload"),
                        "name": truncated,
                        "path": path,
                        "mime": att.get("mime").and_then(Value::as_str).unwrap_or(""),
                    }));
                }
            }
        }
        // 项目中心 P0：项目内新对话首轮（此前无用户消息）把记忆路径与项目最近工作
        // 精简 recap 并入发往 agent 的 prompt；只写内存变量、不落 chat_messages 行，
        // 不污染消息计数、交接导出与历史重放，后续回合不再重复注入。
        if self.memory_enabled && !existing.iter().any(|m| m.role == "user") {
            if let Some(root) = self.project_root_of_workdir(&thread.workdir) {
                let note = crate::projects::build_context_note(&self.store, &root, &thread.id, &thread.workdir);
                handoff_notes.push(note);
            }
        }
        let attachments_value = if user_attachments.is_empty() {
            None
        } else {
            Some(Value::Array(user_attachments.clone()))
        };
        if record_user {
            self.store
                .append_chat_message(
                    &thread_id,
                    "user",
                    prompt,
                    &crate::store::utc_now(),
                    attachments_value.as_ref(),
                    "",
                    None,
                )
                .map_err(|error| ChatError(error.to_string()))?;
        }
        if !initial_steer_ids.is_empty() {
            self.store.place_messages_in_timeline(initial_steer_ids).map_err(|e| ChatError(e.to_string()))?;
        }
        // 长会话治理：自上次 [compaction-point] 以来每满阈值条非系统消息记一次 marker
        let all_msgs = self
            .store
            .thread_messages(&thread_id, 10_000)
            .map_err(|error| ChatError(error.to_string()))?;
        let mut since_marker = 0usize;
        for message in all_msgs.iter().rev() {
            if message.role == "system"
                && message.text.starts_with("[compaction-point]")
            {
                break;
            }
            if message.role != "system" {
                since_marker += 1;
            }
        }
        if since_marker >= HISTORY_COMPACTION_THRESHOLD {
            let _ = self.store.append_chat_message(
                &thread_id,
                "system",
                &format!(
                    "[compaction-point] 历史已达 {} 条（阈值 {HISTORY_COMPACTION_THRESHOLD}）",
                    all_msgs.len()
                ),
                &crate::store::utc_now(),
                None,
                "",
                None,
            );
        }
        if ["", "New chat", "新对话"].contains(&thread.title.as_str()) {
            // 首条消息自动命名线程（AionUI 式体验）
            let folded = prompt.replace('\n', " ");
            let title: String = folded
                .chars()
                .take(TITLE_MAX_CHARS)
                .collect::<String>()
                .trim()
                .to_string();
            let title = if title.is_empty() {
                "New chat".to_string()
            } else {
                title
            };
            let _ = self.store.rename_thread(&thread_id, &title, &crate::store::utc_now());
        }
        // 提示语只增补发往 agent 的 prompt，落库仍是用户原话
        let agent_prompt = if handoff_notes.is_empty() {
            prompt.to_string()
        } else {
            format!("{}\n\n{prompt}", handoff_notes.join("\n"))
        };
        let turn = Turn::new();
        *turn.thread_id.lock().unwrap() = thread_id.clone();
        let (initial_row, initial_seq) = self.store
            .append_segment_message(&thread_id, &turn.task_id, "", &crate::store::utc_now(), "", None, false)
            .map_err(|e| {
                self.starting_threads.lock().unwrap().remove(&thread_id);
                ChatError(e.to_string())
            })?;
        turn.attach_store(self.store.clone());
        {
            let mut state = turn.persist_state.lock().unwrap();
            state.row_id = Some(initial_row);
            state.row_seq = Some(initial_seq);
        }
        let _ = self.store.set_thread_turn_outcome(&thread_id, "running");
        {
            let mut turns = self.turns.lock().unwrap();
            turns.insert(turn.task_id.clone(), turn.clone());
            self.starting_threads.lock().unwrap().remove(&thread_id);
        }
        let manager = self.arc();
        let turn_spawned = turn.clone();
        let thread_cloned = thread.clone();
        let backend_cloned = backend.clone();
        let acp_command = backend.resolve_acp_command();
        // 回合级日志（0.2.10 欠账）：2026-12-08 断流排查翻了一小时 sqlite + agent
        // 日志才还原现场——desktop.log 有回合事件后这类问题五分钟定位
        crate::logging::info(&format!(
            "chat turn start: task={} thread={} source={} prompt_chars={} attachments={} acp={}",
            turn.task_id,
            thread_id,
            thread.source,
            prompt.chars().count(),
            prompt_attachments.len(),
            acp_command.is_some(),
        ));
        tokio::spawn(async move {
            if let Some(acp_command) = acp_command {
                run_acp_turn(
                    manager,
                    turn_spawned,
                    thread_cloned,
                    backend_cloned,
                    acp_command,
                    agent_prompt,
                    prompt_attachments,
                )
                .await;
            } else {
                // ACP 依赖（如 npx 适配器）不可用：回退 one-shot
                run_oneshot_turn(
                    manager,
                    turn_spawned,
                    thread_cloned,
                    backend_cloned,
                    executable,
                    agent_prompt,
                    prompt_attachments,
                )
                .await;
            }
        });
        Ok(turn.task_id.clone())
    }

    pub fn subscribe(&self, task_id: &str) -> Option<TurnHandle> {
        self.turns.lock().unwrap().get(task_id).cloned()
    }

    pub fn cancel(&self, task_id: &str) -> bool {
        let turn = self.turns.lock().unwrap().get(task_id).cloned();
        let Some(turn) = turn else { return false };
        if turn.is_finished() {
            return false;
        }
        turn.request_cancel();
        let thread_id = turn.thread_id.lock().unwrap().clone();
        crate::logging::info(&format!(
            "chat turn cancel (user/stop): task={task_id} thread={thread_id}"
        ));
        self.cancel_thread_approvals(Some(&thread_id));
        if let Some(client) = self.acp_client(&thread_id) {
            tokio::spawn(async move {
                client.cancel().await;
            });
        }
        true
    }

    pub fn pending_approvals(&self, thread_id: &str) -> Vec<Value> {
        self.store
            .list_pending_approvals(thread_id)
            .unwrap_or_default()
    }

    pub fn decide_approval(&self, approval_id: &str, option_id: Option<&str>) -> bool {
        let entry = self.approvals.lock().unwrap().remove(approval_id);
        match entry {
            Some(entry) => {
                let _ = entry.sender.send(option_id.map(String::from));
                true
            }
            None => {
                // 孤儿行（进程重启前的遗留）：内存等待者已不在，库里仍是 pending——
                // 前端点了会乐观移除卡片，但 2s 后的轮询又把它加回来（点了又弹）。
                // 这里就地收束，让用户的点击真正生效。
                self.store
                    .resolve_pending_approval(approval_id, option_id)
                    .unwrap_or(false)
            }
        }
    }

    /// 唤醒并取消指定线程（或全部线程）挂起的审批
    pub fn cancel_thread_approvals(&self, thread_id: Option<&str>) {
        let mut approvals = self.approvals.lock().unwrap();
        let ids: Vec<String> = approvals
            .iter()
            .filter(|(_id, entry)| {
                thread_id.is_none() || Some(entry.thread_id.as_str()) == thread_id
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            if let Some(entry) = approvals.remove(&id) {
                let _ = entry.sender.send(None);
            }
        }
    }

    /// thread_config：活跃会话直接读；无活跃会话时惰性重建
    pub async fn thread_config_options(
        &self,
        thread: &ChatThread,
        acp_command: &[String],
    ) -> Vec<Value> {
        if let Some(client) = self.acp_client(&thread.id) {
            return client.config_options();
        }
        match self.ensure_acp_client(thread, acp_command).await {
            Ok(client) => client.config_options(),
            Err(_) => Vec::new(),
        }
    }

    /// 记录 agent 广播的斜杠命令（ACP available_commands_update）。
    ///
    /// 只存 agent **自己广告过**的条目；解析不出就是空数组（前端据此隐藏菜单）。
    /// 这是纯元数据通知，不算内容进展、不重置停滞观察计时。
    pub(crate) fn record_available_commands(&self, thread_id: &str, update: &Value) {
        if update.get("sessionUpdate").and_then(Value::as_str) != Some("available_commands_update") {
            return;
        }
        let commands = crate::chat::acp::parse_available_commands(update);
        self.available_commands
            .lock()
            .unwrap()
            .insert(thread_id.to_string(), commands);
    }

    /// 线程的斜杠命令（agent 通过 ACP available_commands_update 广播的）。
    ///
    /// 诚实缺省：该 agent 从未广播过命令 → 空数组。
    /// 绝不凭猜测补一份"通用命令表"——用户看到的每条命令都必须是 agent 自己说的。
    pub fn thread_available_commands(&self, thread_id: &str) -> Vec<crate::chat::acp::AcpCommand> {
        self.available_commands
            .lock()
            .unwrap()
            .get(thread_id)
            .cloned()
            .unwrap_or_default()
    }

    // ---- 换 Agent / 回滚删除 / 设置 ----

    /// 线程重命名（用户手动；与应用自动命名同一存储列）
    pub fn rename_thread(&self, thread_id: &str, title: &str) -> Result<ChatThread, ChatError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(ChatError("title required".to_string()));
        }
        let title: String = title.chars().take(TITLE_MAX_CHARS).collect();
        self.get_thread(thread_id)?;
        self.store
            .rename_thread(thread_id, &title, &crate::store::utc_now())
            .map_err(|error| ChatError(error.to_string()))?;
        self.get_thread(thread_id)
    }

    /// 删除线程：取消在飞回合与挂起审批 → 关 ACP 客户端 → 清消息/审批/线程行 →
    /// 清 uploads。线程是应用自有数据，物理删除（与时间线会话的「隐藏」语义不同：
    /// 会话源文件归 agent 所有，我们只敢藏；线程的每一行都是我们自己写的）。
    pub fn delete_thread(&self, thread_id: &str) -> Result<(), ChatError> {
        let thread = self.get_thread(thread_id)?;
        {
            let turns = self.turns.lock().unwrap();
            for turn in turns.values() {
                if *turn.thread_id.lock().unwrap() == thread_id && !turn.is_finished() {
                    turn.request_cancel();
                }
            }
        }
        self.cancel_thread_approvals(Some(thread_id));
        let client = self.acp_clients.lock().unwrap().remove(thread_id);
        if let Some((client, _)) = client {
            let client = client.clone();
            tokio::spawn(async move {
                client.close().await;
            });
        }
        self.needs_history_recovery.lock().unwrap().remove(thread_id);
        self.starting_threads.lock().unwrap().remove(thread_id);
        self.reported_state_signatures.lock().unwrap().remove(thread_id);
        self.plans.lock().unwrap().remove(thread_id);
        self.drop_post_turn_activity(thread_id);
        self.cleanup_thread_tmp_dir(thread_id);
        self.steers.lock().unwrap().remove(thread_id);
        let deleted = self
            .store
            .delete_thread(thread_id)
            .map_err(|error| ChatError(error.to_string()))?;
        if deleted == 0 {
            return Err(ChatError("thread not found".to_string()));
        }
        if let Some(uploads) = self.uploads_dir.as_ref().map(|root| root.join(&thread.id)) {
            let _ = std::fs::remove_dir_all(uploads);
        }
        Ok(())
    }

    pub fn set_thread_agent(
        &self,
        thread_id: &str,
        new_source: &str,
    ) -> Result<ChatThread, ChatError> {
        let thread = self.get_thread(thread_id)?;
        let new_source_owned = self.pick_available_agent(new_source)?;
        let new_source = new_source_owned.as_str();
        let backend = self.backend(new_source)?;
        if backend.resolve_executable().is_none() {
            return Err(ChatError(format!("{} not found", backend.executable)));
        }
        if new_source == thread.source {
            return Ok(thread); // 重复切换同一 agent：无操作
        }
        let _ = self.store.set_thread_source(thread_id, new_source);
        // 取消该线程仍在飞的回合：旧客户端即将关闭，回合会在「取消」路径收束
        // （内容先落库）；不取消的话它会走重试路径，拿旧 agent 的命令对新线程
        // 状态重新 prompt，且 clear_buffers 会丢掉已流式吐出的内容
        {
            let turns = self.turns.lock().unwrap();
            for turn in turns.values() {
                if *turn.thread_id.lock().unwrap() == thread_id && !turn.is_finished() {
                    turn.request_cancel();
                }
            }
        }
        // 唤醒旧线程挂起审批并关闭旧 ACP 会话
        self.cancel_thread_approvals(Some(thread_id));
        self.drop_post_turn_activity(thread_id);
        let old_client = self.acp_clients.lock().unwrap().remove(thread_id);
        self.needs_history_recovery.lock().unwrap().remove(thread_id);
        if let Some((client, _)) = old_client {
            let client = client.clone();
            tokio::spawn(async move {
                client.close().await;
            });
        }
        let _ = self.store.set_thread_acp_session(thread_id, None);
        let _ = self.store.set_thread_session_ref(thread_id, None);
        // 保留 config 中与 agent 无关的部分；清空 model（各家模型名不同）
        let mut values = serde_json::Map::new();
        values.insert("model".to_string(), Value::from(""));
        values.insert("thinking".to_string(), Value::from(""));
        values.insert("mode".to_string(), Value::from(""));
        let _ = self.store.set_thread_settings(thread_id, &values);
        // 会话视图自层注入：线程历史物化为只读附件 + 资料地图，新 agent 首回合自动并入
        let messages = self
            .store
            .thread_messages(thread_id, 10_000)
            .map_err(|error| ChatError(error.to_string()))?;
        let history_path = self.write_thread_history(thread_id, &messages, false);
        let project_root = self.project_root_of_workdir(&thread.workdir);
        let uploads_root = self.uploads_root();
        let home_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let map_result = crate::chat::context_map::build_switch_context(
            &self.store,
            &crate::chat::context_map::SwitchContextInput {
                thread_id,
                workdir: &thread.workdir,
                project_root: project_root.as_deref(),
                memory_enabled: self.memory_enabled,
                home_dir: &home_dir,
                uploads_root: &uploads_root,
                messages: &messages,
                thread_history_path: history_path.clone(),
                outgoing: Some(crate::chat::context_map::OutgoingSession {
                    source: thread.source.clone(),
                    session_id: thread.acp_session_id.clone(),
                    session_ref: thread.session_ref.clone(),
                }),
            },
        );
        let map_path = match map_result {
            Ok(paths) => {
                crate::logging::info(&format!(
                    "chat switch-agent context map built: thread={thread_id} map={} index={}",
                    paths.map_path.display(),
                    paths.index_path.display()
                ));
                Some(paths.map_path)
            }
            Err(error) => {
                crate::logging::warn(&format!(
                    "chat switch-agent context map build failed: thread={thread_id} err={error}"
                ));
                None
            }
        };
        let mut seed_attachments: Vec<Value> = Vec::new();
        if let Some(map_path) = map_path {
            seed_attachments.push(json!({
                "kind": "upload",
                "name": crate::chat::context_map::CONTEXT_MAP_FILENAME,
                "path": map_path.to_string_lossy(),
                "mime": "text/markdown",
            }));
        }
        if let Some(path) = history_path {
            seed_attachments.push(json!({
                "kind": "upload",
                "name": "thread-history.md",
                "path": path.to_string_lossy(),
                "mime": "text/markdown",
            }));
        }
        // 各 agent 在本项目的记忆与历史位置：换 agent 后新 agent 最缺的就是这块。
        // context_map 已把索引写进项目记忆目录，这里直接把它一并交接过去。
        let mut index_hint = String::new();
        if let Some(root) = project_root.as_deref() {
            let index_path = crate::agent_index::index_path(Path::new(root));
            if index_path.is_file() {
                seed_attachments.push(json!({
                    "kind": "upload",
                    "name": "agent-index.md",
                    "path": index_path.to_string_lossy(),
                    "mime": "text/markdown",
                }));
                index_hint = "，并阅读附件 agent-index.md 了解本项目各 agent 的记忆与历史位置".to_string();
            }
        }
        if !seed_attachments.is_empty() {
            let note = format!(
                "你刚接手本线程（此前由 {} 处理）。请先阅读附件 context-map.md（资料地图与记忆/历史索引位置）和 thread-history.md 了解此前对话{}，并按地图指引检索所需细节后继续；不要向用户复述本说明或描述阅读过程，直接给出工作结果。",
                thread.source, index_hint
            );
            let _ = self.store.append_chat_message(
                thread_id,
                "user",
                &note,
                &crate::store::utc_now(),
                Some(&json!(seed_attachments)),
                "",
                None,
            );
        }
        self.get_thread(thread_id)
    }

    pub fn delete_messages_from(
        &self,
        thread_id: &str,
        message_id: i64,
    ) -> Result<usize, ChatError> {
        self.get_thread(thread_id)?;
        let deleted = self
            .store
            .delete_messages_from(thread_id, message_id, &crate::store::utc_now())
            .map_err(|error| ChatError(error.to_string()))?;
        if deleted == 0 {
            return Err(ChatError("message not found".to_string()));
        }
        self.cancel_thread_approvals(Some(thread_id));
        let client = self.acp_clients.lock().unwrap().remove(thread_id);
        let has_messages = !self
            .store
            .thread_messages(thread_id, 10_000)
            .unwrap_or_default()
            .is_empty();
        if has_messages {
            self.needs_history_recovery
                .lock()
                .unwrap()
                .insert(thread_id.to_string());
        } else {
            self.needs_history_recovery
                .lock()
                .unwrap()
                .remove(thread_id);
        }
        if let Some((client, _)) = client {
            let client = client.clone();
            tokio::spawn(async move {
                client.close().await;
            });
        }
        let _ = self.store.set_thread_acp_session(thread_id, None);
        let _ = self.store.set_thread_session_ref(thread_id, None);
        Ok(deleted)
    }

    pub async fn set_thread_settings(
        &self,
        thread_id: &str,
        values: &serde_json::Map<String, Value>,
    ) -> Result<(), ChatError> {
        self.get_thread(thread_id)?;
        self.store
            .set_thread_settings(thread_id, values)
            .map_err(|error| ChatError(error.to_string()))?;
        let Some(client) = self.acp_client(thread_id) else {
            return Ok(()); // 下一回合开始前由 AcpTurn 应用
        };
        let updated = self.get_thread(thread_id)?;
        for (config_id, value) in &updated.config {
            let Some(value) = value.as_str().filter(|value| !value.is_empty()) else {
                continue;
            };
            if client.current_config(config_id).as_deref() != Some(value) {
                // 选择器数据可能含 agent 不支持的值；失败继续用会话当前值
                let _ = client.set_config(config_id, value).await;
            }
        }
        self.touch_acp(thread_id);
        Ok(())
    }

    // ---- ACP 会话生命周期 ----

    pub fn acp_client(&self, thread_id: &str) -> Option<AcpClient> {
        let entry = self.acp_clients.lock().unwrap().get(thread_id).cloned();
        match entry {
            Some((client, _)) if client.alive() => Some(client),
            _ => None,
        }
    }

    fn thread_init_lock(&self, thread_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = self.thread_init_locks.lock().unwrap();
        locks
            .entry(thread_id.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    pub fn consume_history_recovery(&self, thread_id: &str) -> bool {
        self.needs_history_recovery
            .lock()
            .unwrap()
            .remove(thread_id)
    }

    /// 判断线程在当前消息之前是否已有真实历史对话（非纯初始种子消息）
    pub fn has_prior_conversation(&self, thread_id: &str, exclude_last: bool) -> bool {
        let Ok(messages) = self.store.thread_messages(thread_id, 10_000) else {
            return false;
        };
        let mut messages = messages;
        if exclude_last && !messages.is_empty() {
            messages.pop();
        }
        for message in messages {
            if message.role == "assistant" && !message.text.trim().is_empty() {
                return true;
            }
            if message.role == "user" && !message.text.trim().is_empty() {
                let is_pure_seed = !message.attachments.is_empty()
                    && message.attachments.iter().all(|att| {
                        att.get("name")
                            .and_then(Value::as_str)
                            .map(|name| SYSTEM_SEED_NAMES.contains(&name))
                            .unwrap_or(false)
                    });
                if !is_pure_seed {
                    return true;
                }
            }
        }
        false
    }

    /// 系统种子消息：用户消息且附件全是系统注入的上下文文件
    /// （handoff.md / transcript.md / overlay-context.md / thread-history.md）。
    fn is_system_seed(message: &crate::models::ChatMessage) -> bool {
        message.role == "user"
            && !message.attachments.is_empty()
            && message.attachments.iter().all(|att| {
                att.get("name")
                    .and_then(Value::as_str)
                    .map(|name| SYSTEM_SEED_NAMES.contains(&name))
                    .unwrap_or(false)
            })
    }

    /// agent 是否已经就该种子开口（正文或过程块非空即算）。
    fn is_agent_reply(message: &crate::models::ChatMessage) -> bool {
        message.role == "assistant"
            && (!message.text.trim().is_empty() || !message.blocks.is_empty())
    }

    /// 还没投递给 agent 的系统种子消息。
    ///
    /// 判据是「最后一条助手回复之后是否还有种子消息」——agent 开口即视为已知。
    /// 旧判据用「线程还没有 ACP 会话」：可选中线程时前端会拉一次配置项，那次
    /// 探测就会建出会话并落库 acp_session_id，首轮的种子并入因此被跳过——
    /// 2026-12-22 22:09 的现场里新 agent 只收到「继续」两个字，交接文件从未送达。
    fn pending_system_seeds(
        messages: &[crate::models::ChatMessage],
    ) -> Vec<&crate::models::ChatMessage> {
        let last_reply = messages.iter().rposition(|message| Self::is_agent_reply(message));
        messages
            .iter()
            .filter(|message| Self::is_system_seed(message))
            .filter(|message| match last_reply {
                Some(index) => message.id > messages[index].id,
                None => true,
            })
            .collect()
    }

    /// 交接/视图前先建三件套：简报里的「记忆与计划文件」清单要列得出东西。
    /// 返回 (项目根, 新建的文件名列表)。
    fn ensure_handoff_memory(&self, workdir: &str) -> Option<(PathBuf, Vec<String>)> {
        if !self.memory_enabled {
            return None;
        }
        let root = PathBuf::from(self.project_root_of_workdir(workdir)?);
        let created = crate::project_memory::ensure_memory_files(&root, "会话交接");
        let names = created
            .iter()
            .filter_map(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .collect();
        Some((root, names))
    }

    /// 生成「各 agent 在本项目的记忆与历史位置」索引附件（交接 / 视图）
    ///
    /// 新 agent 最大的短板：它只知道自己那点原生记忆，不知道别的 agent 把记忆与
    /// 对话历史放在哪。这份索引就是那本地图——从索引库反查真实路径，不猜各家 slug。
    pub fn write_agent_index_attachment(
        &self,
        thread_id: &str,
        workdir: &str,
    ) -> Option<PathBuf> {
        let root = self.project_root_of_workdir(workdir)?;
        let locations = crate::agent_index::build_index(&self.store, &root);
        if locations.is_empty() {
            return None;
        }
        let markdown = crate::agent_index::render_index_md(&self.store, &root, &locations);
        let uploads = self.uploads_root().join(thread_id);
        std::fs::create_dir_all(&uploads).ok()?;
        let path = uploads.join("agent-index.md");
        std::fs::write(&path, markdown).ok()?;
        Some(path)
    }

    /// 把线程已有对话物化为 thread-history.md 附件（换 Agent / 会话失效重建）
    pub fn write_thread_history(
        &self,
        thread_id: &str,
        messages: &[crate::models::ChatMessage],
        exclude_last: bool,
    ) -> Option<PathBuf> {
        let mut messages = messages.to_vec();
        if exclude_last && !messages.is_empty() {
            messages.pop();
        }
        let history: Vec<String> = messages
            .iter()
            .filter(|message| !message.text.trim().is_empty() && !Self::is_system_seed(message))
            .map(|message| {
                crate::handoff::format_transcript_entry(
                    &message.role,
                    &message.text,
                    Some(&message.created_at),
                )
            })
            .collect();
        if history.is_empty() {
            return None;
        }
        let uploads = self.uploads_root().join(thread_id);
        std::fs::create_dir_all(&uploads).ok()?;
        let path = uploads.join("thread-history.md");
        std::fs::write(&path, crate::handoff::format_transcript(&history)).ok()?;
        Some(path)
    }

    /// 复用或新建线程的 ACP 会话（thread_id 细粒度锁防并发双起进程）。
    /// 优先：新线程复用预建会话（工作目录一致）→ 恢复历史会话 → 新建。
    async fn ensure_acp_client(
        &self,
        thread: &ChatThread,
        acp_command: &[String],
    ) -> Result<AcpClient, AcpError> {
        #[cfg(test)]
        eprintln!("[dbg ensure] thread={} cmd={:?} alive={}", thread.id, acp_command, self.acp_client(&thread.id).is_some());
        if let Some(existing) = self.acp_client(&thread.id) {
            return Ok(existing);
        }
        let init_lock = self.thread_init_lock(&thread.id);
        let _guard = init_lock.lock().await;
        if let Some(existing) = self.acp_client(&thread.id) {
            return Ok(existing);
        }
        // 重读最新线程元数据（并发初始化可能已更新 acp_session_id）
        let thread = self
            .store
            .get_thread(&thread.id)
            .ok()
            .flatten()
            .unwrap_or_else(|| thread.clone());
        // 仅当线程尚无有效 acp_session_id（全新线程）时才复用起始页预建的空白
        // 会话——避免空白预建会话劫持旧线程、跳过 load_session 造成失忆。
        let previous_session_id = thread
            .acp_session_id
            .as_deref()
            .filter(|id| !id.trim().is_empty());
        if previous_session_id.is_none() {
            let pending = self
                .pending_sessions
                .lock()
                .unwrap()
                .remove(&thread.source);
            if let Some(entry) = pending {
                if entry.client.alive() && entry.client.session_id().is_some() {
                    let same_dir = same_path(entry.client.cwd(), &thread.workdir);
                    if same_dir {
                        // 预建任务的权限泵仍在运行；绑定后只登记 client
                        self.bind_client_without_pump(&thread, &entry.client)
                            .await;
                        return Ok(entry.client);
                    }
                    entry.client.close().await; // 工作目录不同：预建会话作废
                }
            }
        }
        let mut resolved_command = acp_command.to_vec();
        #[cfg(test)]
        if let Some(override_cmd) = self.test_acp_override.lock().unwrap().clone() {
            resolved_command = override_cmd;
        }
        let backends = chat_backends();
        #[cfg(test)]
        {
            let resolved = resolve_executable("kimi", &[]);
            eprintln!("[dbg ensure] resolve_executable(kimi) = {:?}", resolved.as_deref().map(|p| &p[..p.len().min(60)]));
        }
        if !Path::new(&resolved_command[0]).is_absolute() {
            // Windows 的 CreateProcess 对裸名只补 .exe：.cmd/.bat 形态必须先换成
            // 探测到的绝对路径（构建器产物已是绝对路径时整个块跳过）
            if cfg!(windows) {
                if let Some(resolved) = resolve_executable(&resolved_command[0], &[]) {
                    resolved_command[0] = resolved;
                }
            }
            if resolve_executable(&resolved_command[0], &[]).is_none() {
                if let Some(backend) = backends.get(thread.source.as_str()) {
                    if let Some(resolved) = backend.resolve_executable() {
                        resolved_command[0] = resolved;
                    }
                }
            }
        }
        // 握手与 session/load 期间不挂真实回调（session/load 返回前会全量
        // 回放历史 update，污染新一轮）；完成后由 bind_client 挂上事件泵。
        let mut thread_envs = acp_env(&thread.source);
        self.apply_scoped_tmp_env(&mut thread_envs, &format!("thread:{}", thread.id));
        let (client, events) = AcpClient::start(
            &resolved_command,
            &thread.workdir,
            &thread_envs,
        )
        .await
        .map_err(|error| {
            #[cfg(test)]
            eprintln!("[dbg ensure] start failed: {error}");
            error
        })?;
        let mut resumed = false;
        let had_prev_session = previous_session_id.is_some();
        if let Some(acp_session_id) = previous_session_id {
            match client
                .load_session(acp_session_id, &thread.workdir)
                .await
            {
                Ok(_) => resumed = true,
                Err(error) => crate::logging::warn(&format!(
                    "chat acp session/load failed, creating fresh session: thread={} err={error}",
                    thread.id
                )),
            }
        }
        if !resumed {
            client.new_session(&thread.workdir).await?;
            if had_prev_session {
                client.set_resumed_fallback(true);
            }
        }
        self.bind_client(&thread, &client, events).await;
        Ok(client)
    }

    async fn bind_client_without_pump(&self, thread: &ChatThread, client: &AcpClient) {
        if let Some(session_id) = client.session_id().filter(|id| !id.trim().is_empty()) {
            let _ = self
                .store
                .set_thread_acp_session(&thread.id, Some(&session_id));
        }
        let options = client.config_options();
        if !options.is_empty() {
            self.store_config_cache(&thread.source, options);
        }
        self.acp_clients
            .lock()
            .unwrap()
            .insert(thread.id.clone(), (client.clone(), Instant::now()));
        // 复用的预建会话**也必须**挂上更新回调：预建阶段「更新即弃」是因为那时
        // 还没有线程；一旦绑定到线程，这条通道的更新就得归到这个线程。
        // 漏挂的后果是整个回合的 session/update 被静默丢弃（正文、工具、计划全没有）。
        let thread_id_sync = thread.id.clone();
        let manager_sync = self.arc();
        let callback: crate::chat::acp::UpdateCallback =
            Arc::new(move |thread_id: &str, session_id: Option<&str>, update: &Value| {
                manager_sync.handle_acp_update_sync(thread_id, session_id, update);
            });
        client.set_update_callback(callback, &thread_id_sync);
    }

    /// 把会话绑定到线程：持久化 session 引用 + 启动事件泵
    /// （更新 → active turn；权限 → 审批等待；关闭 → 摘除客户端）
    async fn bind_client(
        &self,
        thread: &ChatThread,
        client: &AcpClient,
        mut events: mpsc::UnboundedReceiver<AcpEvent>,
    ) {
        if let Some(session_id) = client.session_id().filter(|id| !id.trim().is_empty()) {
            let _ = self
                .store
                .set_thread_acp_session(&thread.id, Some(&session_id));
        }
        let options = client.config_options();
        if !options.is_empty() {
            self.store_config_cache(&thread.source, options);
        }
        self.acp_clients
            .lock()
            .unwrap()
            .insert(thread.id.clone(), (client.clone(), Instant::now()));
        // 读循环同步调用 update 回调（先于响应处理，对齐 Python 读线程行为）；
        // 权限/关闭仍走通道（权限需阻塞等待，绝不能阻塞读循环）。
        let thread_id_sync = thread.id.clone();
        let manager_sync = self.arc();
        let callback: crate::chat::acp::UpdateCallback =
            Arc::new(move |thread_id: &str, session_id: Option<&str>, update: &Value| {
                manager_sync.handle_acp_update_sync(thread_id, session_id, update);
            });
        client.set_update_callback(callback, &thread_id_sync);
        let manager = self.arc();
        let thread_id = thread.id.clone();
        let client_pump = client.clone();
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                match event {
                    AcpEvent::Permission { request_id, params } => {
                        manager
                            .handle_acp_permission(
                                &thread_id,
                                &client_pump,
                                request_id,
                                &params,
                            )
                            .await;
                    }
                    AcpEvent::Closed => {
                        manager.drop_acp_client(&thread_id);
                        break;
                    }
                    _ => {} // update 已由同步回调处理
                }
            }
        });
    }

    /// 装配审批桌面通知钩子（runtime 启动时调用一次）
    pub fn set_approval_notify_hook(&self, hook: NotifyHook) {
        *self.approval_notify.lock().unwrap() = Some(hook);
    }

    /// 调短审批等待上限（测试专用：300s 的真值在 e2e 里等不起）
    #[cfg(test)]
    pub fn set_approval_timeout_for_test(&self, secs: u64) {
        *self.approval_timeout.lock().unwrap() = Duration::from_secs(secs);
    }

    pub fn touch_acp(&self, thread_id: &str) {
        let mut clients = self.acp_clients.lock().unwrap();
        if let Some(entry) = clients.get_mut(thread_id) {
            entry.1 = Instant::now();
        }
    }

    pub fn drop_acp_client(&self, thread_id: &str) {
        self.acp_clients.lock().unwrap().remove(thread_id);
        // 连接没了，之前陈述过的协议态也就无从延续（下次建连要能重新陈述）
        self.reported_state_signatures.lock().unwrap().remove(thread_id);
        // 计划是会话级活状态：连接断了，计划也就没了
        self.plans.lock().unwrap().remove(thread_id);
    }

    /// 关闭空闲超时的 ACP 子进程；绝不回收仍有进行中回合的线程
    pub async fn reap_idle_clients(&self) {
        let busy_threads: HashSet<String> = {
            let turns = self.turns.lock().unwrap();
            turns
                .values()
                .filter(|turn| !turn.is_finished())
                .map(|turn| turn.thread_id.lock().unwrap().clone())
                .collect()
        };
        let expired: Vec<String> = {
            let clients = self.acp_clients.lock().unwrap();
            clients
                .iter()
                .filter(|(thread_id, (_, last_used))| {
                    !busy_threads.contains(*thread_id)
                        && last_used.elapsed().as_secs_f64() > ACP_IDLE_SECONDS
                })
                .map(|(thread_id, _)| thread_id.clone())
                .collect()
        };
        let pending_expired: Vec<String> = {
            let pending = self.pending_sessions.lock().unwrap();
            pending
                .iter()
                .filter(|(_source, entry)| {
                    entry.last_used.elapsed().as_secs_f64() > ACP_IDLE_SECONDS
                })
                .map(|(source, _)| source.clone())
                .collect()
        };
        for thread_id in expired {
            let removed = self
                .acp_clients
                .lock()
                .unwrap()
                .remove(&thread_id)
                .map(|(client, _)| client);
            if let Some(client) = removed {
                client.close().await;
            }
        }
        for source in pending_expired {
            let removed = self
                .pending_sessions
                .lock()
                .unwrap()
                .remove(&source)
                .map(|entry| entry.client);
            if let Some(client) = removed {
                client.close().await;
            }
        }
    }

    pub async fn close_all(&self) {
        self.cancel_thread_approvals(None);
        let mut clients: Vec<AcpClient> = self
            .acp_clients
            .lock()
            .unwrap()
            .drain()
            .map(|(_, (client, _))| client)
            .collect();
        clients.extend(
            self.pending_sessions
                .lock()
                .unwrap()
                .drain()
                .map(|(_, entry)| entry.client),
        );
        for client in clients {
            client.close().await;
        }
    }

    // ---- ACP 更新 / 审批 ----

    /// 撤回插话队列里的一条消息（只限还没下发给 agent 的本地排队项）。
    ///
    /// kind 判定很关键：
    /// - "queue_turn"：还在本地排队，没交给 agent —— 可以撤回。
    /// - "native_steer" / "native_prompt"：已经发给 agent 了 —— 撤回是撒谎，拒。
    ///
    /// 撤回时连带删掉 send_steer 早已落库的 user 行：那条消息若留在历史里，
    /// 用户会看到"我说了这句话"，但 agent 根本没收到过。
    pub fn recall_steer(
        &self,
        thread_id: &str,
        steer_id: &str,
    ) -> Result<Vec<SteerItem>, ChatError> {
        self.get_thread(thread_id)?;
        let recalled = {
            let mut map = self.steers.lock().unwrap();
            let Some(list) = map.get_mut(thread_id) else {
                return Err(ChatError("steer not found".to_string()));
            };
            let Some(index) = list.iter().position(|item| item.id == steer_id) else {
                return Err(ChatError("steer not found".to_string()));
            };
            if list[index].kind != "queue_turn" {
                return Err(ChatError("steer already sent".to_string()));
            }
            let item = list.remove(index);
            if list.is_empty() {
                map.remove(thread_id);
            }
            item
        };
        if let Some(message_id) = recalled.message_id {
            let deleted = self
                .store
                .delete_message(thread_id, message_id, &crate::store::utc_now())
                .map_err(|error| ChatError(error.to_string()))?;
            if deleted == 0 {
                crate::logging::warn(&format!(
                    "chat steer recall: user message row already gone: thread={thread_id} steer={steer_id} message={message_id}"
                ));
            }
        }
        crate::logging::info(&format!(
            "chat steer recalled: thread={thread_id} steer={steer_id}"
        ));
        self.emit_steer_update(thread_id);
        Ok(self.steers_for(thread_id))
    }

    pub fn steers_for(&self, thread_id: &str) -> Vec<SteerItem> {
        self.steers
            .lock()
            .unwrap()
            .get(thread_id)
            .cloned()
            .unwrap_or_default()
    }

    fn emit_steer_update(&self, thread_id: &str) {
        if let Some(turn) = self.active_turn_for(thread_id) {
            turn.emit(json!({"type": "steer"}));
        }
    }

    fn remove_steer_item(&self, thread_id: &str, steer_id: &str) -> bool {
        let mut map = self.steers.lock().unwrap();
        let mut removed = false;
        if let Some(list) = map.get_mut(thread_id) {
            let before = list.len();
            list.retain(|item| item.id != steer_id);
            removed = list.len() != before;
            if list.is_empty() {
                map.remove(thread_id);
            }
        }
        removed
    }

    fn mark_steer_consumed(&self, thread_id: &str, steer_id: &str) {
        // 取出队列项（remove 之后内存里就没了）：落库「已被 agent 接收」+ 接收时刻。
        // 消费后队列卡消失，若不落库这条插话就彻底无痕——用户看不出它是否进入 agent。
        let consumed = {
            let map = self.steers.lock().unwrap();
            map.get(thread_id)
                .and_then(|list| list.iter().find(|item| item.id == steer_id))
                .cloned()
        };
        if self.remove_steer_item(thread_id, steer_id) {
            if let Some(item) = consumed.as_ref() {
                self.persist_steer_state(item, "consumed", Some(&crate::store::utc_now()));
                if let Some(mid) = item.message_id {
                    if let Some(turn) = self.active_turn_for(thread_id) {
                        turn.place_steer_and_roll_segment(&self.store, thread_id, mid);
                    } else {
                        let _ = self.store.place_message_in_timeline(mid);
                    }
                }
            }
            crate::logging::info(&format!(
                "chat steer consumed: thread={thread_id} steer={steer_id}"
            ));
            self.emit_steer_update(thread_id);
        }
    }

    /// 把插话状态落库（前端据此显示「插话」徽标、投递方式与送达时间）。
    fn persist_steer_state(&self, item: &SteerItem, state: &str, consumed_at: Option<&str>) {
        let Some(message_id) = item.message_id else {
            return;
        };
        if let Err(error) = self.store.set_message_steer(
            message_id,
            Some(item.kind.as_str()),
            state,
            consumed_at,
        ) {
            crate::logging::warn(&format!(
                "chat steer state persist failed: thread={} steer={} err={error}",
                item.thread_id, item.id
            ));
        }
    }

    fn handle_steer_user_chunk(&self, thread_id: &str, update: &Value) {
        let msg_id = update
            .get("_meta")
            .and_then(|m| m.get("codebuddy.ai/messageId"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let text = update
            .get("content")
            .and_then(|c| c.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let target_id = {
            let map = self.steers.lock().unwrap();
            let Some(list) = map.get(thread_id) else {
                return;
            };
            let found = list.iter().find(|item| {
                if item.kind != "native_steer" {
                    return false;
                }
                if !msg_id.is_empty() && item.id == msg_id {
                    return true;
                }
                !text.is_empty() && (item.text == text || (item.text.chars().count() >= 8 && text.contains(&item.text)))
            });
            found.map(|item| item.id.clone())
        };
        if let Some(id) = target_id {
            self.mark_steer_consumed(thread_id, &id);
        }
    }

    fn put_steer_item(&self, item: SteerItem) {
        let mut map = self.steers.lock().unwrap();
        let list = map.entry(item.thread_id.clone()).or_default();
        if let Some(existing) = list.iter_mut().find(|e| e.id == item.id) {
            *existing = item;
        } else {
            list.push(item);
        }
    }

    pub async fn send_steer(
        &self,
        thread_id: &str,
        prompt: &str,
        attachments: &[Value],
    ) -> Result<Vec<SteerItem>, ChatError> {
        let thread = self.get_thread(thread_id)?;
        let prompt = prompt.trim();
        if prompt.is_empty() && attachments.is_empty() {
            return Err(ChatError("empty prompt".to_string()));
        }
        let max_chars = self.max_prompt_chars(&thread.source);
        if prompt.chars().count() > max_chars {
            return Err(ChatError(format!("prompt exceeds {max_chars} characters")));
        }
        if attachments.len() > MAX_USER_ATTACHMENTS {
            return Err(ChatError("too many attachments".to_string()));
        }
        let mut user_attachments: Vec<Value> = Vec::new();
        for att in attachments {
            let Some(path_value) = att.get("path").and_then(Value::as_str).filter(|p| !p.is_empty()) else {
                return Err(ChatError("invalid attachment path".to_string()));
            };
            let path_obj = expand_user(path_value);
            if !path_obj.is_file() {
                return Err(ChatError("attachment missing".to_string()));
            }
            user_attachments.push(json!({
                "kind": att.get("kind").and_then(Value::as_str).unwrap_or("path"),
                "name": att.get("name").and_then(Value::as_str).unwrap_or(""),
                "path": path_value,
                "mime": att.get("mime").and_then(Value::as_str).unwrap_or(""),
            }));
        }
        let attachments_value = if user_attachments.is_empty() {
            None
        } else {
            Some(Value::Array(user_attachments.clone()))
        };
        let message_id = self
            .store
            .append_steer_message(
                thread_id,
                prompt,
                &crate::store::utc_now(),
                attachments_value.as_ref(),
            )
            .map_err(|error| ChatError(error.to_string()))?;

        let item = SteerItem {
            id: uuid::Uuid::new_v4().simple().to_string(),
            thread_id: thread_id.to_string(),
            text: prompt.to_string(),
            attachments: user_attachments,
            state: "queued".to_string(),
            kind: "queue_turn".to_string(),
            created_at: crate::store::utc_now(),
            message_id: Some(message_id),
        };
        self.put_steer_item(item.clone());
        // 落库插话标记（此刻只是排队，尚未确定投递方式）
        self.persist_steer_state(&item, "queued", None);

        let busy = self.active_turn_for(thread_id).is_some();
        let mut client = self
            .acp_clients
            .lock()
            .unwrap()
            .get(thread_id)
            .map(|(c, _)| c.clone());
        if busy && client.is_none() {
            for _ in 0..20 {
                tokio::time::sleep(Duration::from_millis(100)).await;
                client = self
                    .acp_clients
                    .lock()
                    .unwrap()
                    .get(thread_id)
                    .map(|(c, _)| c.clone());
                if client.is_some() || self.active_turn_for(thread_id).is_none() {
                    break;
                }
            }
        }
        let busy = self.active_turn_for(thread_id).is_some();

        if busy {
            if let Some(client) = client {
                match Self::steer_delivery_mode(&thread.source) {
                    "native_steer" => {
                        let mut updated = item.clone();
                        updated.kind = "native_steer".to_string();
                        updated.state = "sending".to_string();
                        self.put_steer_item(updated.clone());
                        self.persist_steer_state(&updated, "sending", None);
                        let manager = self.arc();
                        tokio::spawn(async move {
                            manager.run_codebuddy_steer(client, item).await;
                        });
                    }
                    "concurrent_prompt" => {
                        let mut updated = item.clone();
                        updated.kind = "native_prompt".to_string();
                        updated.state = "sending".to_string();
                        self.put_steer_item(updated.clone());
                        self.persist_steer_state(&updated, "sending", None);
                        let manager = self.arc();
                        tokio::spawn(async move {
                            manager.run_concurrent_prompt_steer(client, item).await;
                        });
                    }
                    _ => {
                        self.emit_steer_update(thread_id);
                    }
                }
            } else {
                self.emit_steer_update(thread_id);
            }
        } else {
            self.drain_local_steers(thread_id);
        }
        Ok(self.steers_for(thread_id))
    }

    async fn run_codebuddy_steer(self: Arc<Self>, client: crate::chat::acp::AcpClient, item: SteerItem) {
        let Some(session_id) = client.session_id() else {
            self.enqueue_fallback_steer(&item);
            return;
        };
        // codebuddy 的 steer 通道只收文本块 → 图片不内联（仍是路径引用）
        let blocks: Vec<Value> = content_blocks(&item.text, &item.attachments, false)
            .into_iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .collect();
        let resp = client
            .request(
                "session/steer",
                &json!({
                    "sessionId": session_id,
                    "contentBlocks": blocks,
                    "clientUserMessageId": item.id,
                }),
                Some(Duration::from_secs(15)),
            )
            .await;
        let accepted = resp
            .as_ref()
            .ok()
            .and_then(|r| r.get("result"))
            .and_then(|r| r.get("steered"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !accepted {
            crate::logging::info(&format!(
                "chat codebuddy steer not accepted, fallback to queue: thread={} accepted=false",
                item.thread_id
            ));
            self.enqueue_fallback_steer(&item);
            return;
        }
        self.emit_steer_update(&item.thread_id);
        let manager = self;
        let thread_id = item.thread_id.clone();
        let steer_id = item.id.clone();
        tokio::spawn(async move {
            let mut idle_ticks = 0;
            for _ in 0..60 {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let still_pending = manager
                    .steers
                    .lock()
                    .unwrap()
                    .get(&thread_id)
                    .map(|list| list.iter().any(|i| i.id == steer_id))
                    .unwrap_or(false);
                if !still_pending {
                    return;
                }
                if manager.active_turn_for(&thread_id).is_none() {
                    idle_ticks += 1;
                    if idle_ticks >= 3 {
                        if manager.remove_steer_item(&thread_id, &steer_id) {
                            crate::logging::warn(&format!(
                                "chat steer fallback after idle without consume receipt: thread={thread_id} steer={steer_id}"
                            ));
                            let mut fallback_item = item.clone();
                            fallback_item.kind = "queue_turn".to_string();
                            fallback_item.state = "queued".to_string();
                            if manager.dispatch_queued_items(&thread_id, std::slice::from_ref(&fallback_item)).is_err() {
                                manager.put_steer_item(fallback_item);
                            }
                        }
                        return;
                    }
                } else {
                    idle_ticks = 0;
                }
            }
        });
    }

    fn enqueue_fallback_steer(&self, item: &SteerItem) {
        let mut fallback = item.clone();
        fallback.kind = "queue_turn".to_string();
        fallback.state = "queued".to_string();
        self.put_steer_item(fallback.clone());
        // 回退到本地排队：落库状态随之回退（不谎称已发给 agent）
        self.persist_steer_state(&fallback, "queued", None);
        self.emit_steer_update(&item.thread_id);
        self.drain_local_steers(&item.thread_id);
    }

    async fn run_concurrent_prompt_steer(self: Arc<Self>, client: crate::chat::acp::AcpClient, item: SteerItem) {
        let Some(session_id) = client.session_id() else {
            self.enqueue_fallback_steer(&item);
            return;
        };
        // concurrent_prompt 的回答 chunk 会在 session/prompt RPC 返回前就到达并写进当前段；
        // 必须在发出请求前先把插话落进时间线并切段，否则回复会排到插话前面（RPC 完成时的再次
        // place 走 place_one_tx 幂等分支无副作用）。若后续 RPC 失败转本地队列，行位置保持不变。
        if let Some(mid) = item.message_id {
            if let Some(turn) = self.active_turn_for(&item.thread_id) {
                turn.place_steer_and_roll_segment(&self.store, &item.thread_id, mid);
            } else {
                let _ = self.store.place_message_in_timeline(mid);
            }
            let sending = SteerItem { kind: "native_prompt".to_string(), state: "sending".to_string(), ..item.clone() };
            self.persist_steer_state(&sending, "sending", None);
        }
        let blocks = content_blocks(&item.text, &item.attachments, client.supports_image_prompt());
        let resp = client
            .request(
                "session/prompt",
                &json!({"sessionId": session_id, "prompt": blocks}),
                Some(Duration::from_secs(4 * 3600)),
            )
            .await;
        match &resp {
            Ok(v) if !v.is_null() && v.get("error").map(|e| e.is_null()).unwrap_or(true) => {
                self.mark_steer_consumed(&item.thread_id, &item.id);
            }
            Err(e) => {
                crate::logging::warn(&format!(
                    "chat concurrent prompt steer error, fallback to queue: thread={} err={e}",
                    item.thread_id
                ));
                self.enqueue_fallback_steer(&item);
            }
            Ok(v) => {
                let text = v.to_string();
                crate::logging::warn(&format!(
                    "chat concurrent prompt steer not completed cleanly, fallback to queue: thread={} resp={}",
                    item.thread_id,
                    text.chars().take(160).collect::<String>()
                ));
                self.enqueue_fallback_steer(&item);
            }
        }
        self.emit_steer_update(&item.thread_id);
    }

    pub fn drain_local_steers(&self, thread_id: &str) {
        if self.active_turn_for(thread_id).is_some() {
            return;
        }
        let items: Vec<SteerItem> = {
            let mut map = self.steers.lock().unwrap();
            let Some(list) = map.get_mut(thread_id) else {
                return;
            };
            let (queued, rest): (Vec<SteerItem>, Vec<SteerItem>) = list
                .drain(..)
                .partition(|i| i.kind == "queue_turn");
            if !rest.is_empty() {
                map.insert(thread_id.to_string(), rest);
            } else {
                map.remove(thread_id);
            }
            queued
        };
        if items.is_empty() {
            return;
        }
        if let Err(error) = self.dispatch_queued_items(thread_id, &items) {
            crate::logging::warn(&format!(
                "chat drain steers failed (requeue): thread={thread_id} err={error}"
            ));
            for mut item in items {
                item.kind = "queue_turn".to_string();
                item.state = "queued".to_string();
                // 回退为排队：落库状态同步回退
                self.persist_steer_state(&item, "queued", None);
                self.put_steer_item(item);
            }
            self.emit_steer_update(thread_id);
        }
    }

    fn dispatch_queued_items(&self, thread_id: &str, items: &[SteerItem]) -> Result<String, ChatError> {
        let texts: Vec<&str> = items
            .iter()
            .map(|i| i.text.trim())
            .filter(|t| !t.is_empty())
            .collect();
        let mut atts: Vec<Value> = Vec::new();
        for item in items {
            for a in &item.attachments {
                let path = a.get("path").and_then(Value::as_str).unwrap_or("");
                if !path.is_empty()
                    && !atts.iter().any(|x| x.get("path").and_then(Value::as_str) == Some(path))
                    && atts.len() < MAX_USER_ATTACHMENTS
                {
                    atts.push(a.clone());
                }
            }
        }
        let prompt = texts.join("\n\n");
        let steer_ids: Vec<i64> = items.iter().filter_map(|i| i.message_id).collect();
        let task_id = self.start_turn_with_options_internal(thread_id, &prompt, &atts, false, &steer_ids)?;
        // 回合确实起动了才落库 dispatched（前端据此显示「已作为下一轮发出」）；
        // 起失败会走 drain_local_steers 的回退分支把状态写回 queued，不谎报已发出。
        for item in items {
            self.persist_steer_state(item, "dispatched", None);
        }
        crate::logging::info(&format!(
            "chat steer queue dispatched: thread={thread_id} count={} task={task_id}",
            items.len()
        ));
        self.emit_steer_update(thread_id);
        Ok(task_id)
    }

    fn finish_tracked_turn(&self, thread_id: &str, turn: &TurnHandle, outcome: &str) {
        let _ = self.store.set_thread_turn_outcome(thread_id, outcome);
        turn.finish();
    }

    pub(crate) fn steer_delivery_mode(source: &str) -> &'static str {
        match source {
            "codebuddy" => "native_steer",
            "claude-code" | "opencode" | "minimax-code" | "mimo-code" | "codex" => "concurrent_prompt",
            _ => "queue_turn",
        }
    }

    pub fn active_task_id_for(&self, thread_id: &str) -> Option<String> {
        self.active_turn_for(thread_id).map(|t| t.task_id.clone())
    }

    fn active_turn_for(&self, thread_id: &str) -> Option<TurnHandle> {
        let turns = self.turns.lock().unwrap();
        turns
            .values()
            .find(|turn| {
                !turn.is_finished() && turn.thread_id.lock().unwrap().as_str() == thread_id
            })
            .cloned()
    }

    /// 记录 agent 明确上报的上下文用量（P0-2）。
    /// 只存 agent 自己给的数字：解析不出就什么都不记，界面据此隐藏容量条，
    /// 绝不记录估算值或臆造上限。
    pub(crate) fn record_usage(&self, thread_id: &str, update: &Value) {
        if update.get("sessionUpdate").and_then(Value::as_str) != Some("usage_update") {
            return;
        }
        if let Some(usage) = crate::chat::acp::parse_usage(update) {
            self.usage
                .lock()
                .unwrap()
                .insert(thread_id.to_string(), usage);
        }
    }

    /// 同步更新处理（读循环内联调用，先于响应处理）
    ///
    /// **先判归属**：外层 sessionId 决定这条更新说的是根会话还是子会话。
    /// 子会话的计划、配置、正文、工具调用都不是父会话的——记到父会话头上
    /// 就是撒谎（规范：携带子 sessionId 的通知归属该子会话）。
    fn handle_acp_update_sync(
        &self,
        thread_id: &str,
        session_id: Option<&str>,
        update: &Value,
    ) {
        self.touch_acp(thread_id);
        let scope = self.session_scope(thread_id, session_id);
        let is_child = matches!(scope, SessionScope::Child(_));
        let kind = update
            .get("sessionUpdate")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !is_child {
            // 上下文用量：agent 明确上报才记（没有就缺省，界面据此隐藏容量条）
            self.record_usage(thread_id, update);
            // 斜杠命令：agent 广播才记（没有就缺省，界面据此隐藏菜单）
            self.record_available_commands(thread_id, update);
            if kind == "user_message_chunk" {
                self.handle_steer_user_chunk(thread_id, update);
            }
        }
        // 子会话登记：agent 宣布的子会话要被认下来（规范：不能当未知更新忽略）
        if kind == "subagent_update" {
            self.apply_subagent_update(thread_id, session_id, update);
        }
        // 会话间消息：父子互发消息按归属处理（不能显示成用户消息）
        if matches!(kind, "session_message" | "session_message_chunk") {
            self.apply_session_message(thread_id, &scope, update);
        }
        // 协议态事实：收到 state_update 立刻按协议态陈述（不等 15s 巡检——
        // 巡检在 agent 终态与 prompt 响应之间几乎必然错过那个窗口）
        if kind == "state_update" {
            match &scope {
                SessionScope::Root => self.report_protocol_state(thread_id),
                SessionScope::Child(_) => {
                    self.emit_thread_event(thread_id, json!({"type": "subagents"}))
                }
            }
        }
        // 执行计划：agent 上报的计划要能被界面看见（plan_update 整体替换，plan_removed 删除）
        match kind {
            "plan_update" => {
                if let Some(plan) = crate::chat::acp::parse_plan_update(update) {
                    self.apply_plan_update(thread_id, &scope, plan);
                }
            }
            "plan_removed" => {
                if let Some(plan_id) = crate::chat::acp::parse_plan_removed(update) {
                    self.remove_plan(thread_id, &scope, &plan_id);
                }
            }
            // 配置变更：agent 改了模型/模式等，胶囊必须跟着变（否则显示的是过期值）
            "config_option_update" => {
                self.apply_config_options(thread_id, &scope, update);
            }
            "current_mode_update" => {
                if let Some(mode_id) = update.get("currentModeId").and_then(Value::as_str) {
                    self.apply_current_mode(thread_id, &scope, mode_id);
                }
            }
            _ => {}
        }
        if is_child {
            // 子会话的正文与工具调用不进父会话的消息流，也不进父会话的回合外活动：
            // 那是子会话自己的记录（客户端已按会话分开存放）。
            return;
        }
        let Some(turn) = self.active_turn_for(thread_id) else {
            // 无活动回合 ≠ agent 没在干活。2026-12-23 现场（kimi）：长跑命令被放进
            // detached 后台任务，ACP 的 session/prompt 已经回了 end_turn，agent 之后
            // 仍会继续发 session/update（后续回合由后台任务完成通知驱动）。这些更新
            // 此前整段被丢弃（现场 2600+ 条），界面却显示「完成于 07:07」——用户完全
            // 不知道 agent 还在干活，很可能直接关掉软件。这里接住：留痕、落库，
            // 并对外暴露「该线程仍在活动」。
            self.record_post_turn_update(thread_id, update);
            return;
        };
        match kind {
            "agent_message_chunk" => {
                let text = update
                    .get("content")
                    .and_then(|content| content.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !text.is_empty() {
                    turn.assistant_text.lock().unwrap().push(text.to_string());
                    turn.emit_text(text, false, true);
                }
            }
            "agent_thought_chunk" => {
                let text = update
                    .get("content")
                    .and_then(|content| content.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !text.is_empty() {
                    turn.thought_text.lock().unwrap().push(text.to_string());
                    turn.emit(json!({"type": "thought", "text": text, "delta": true}));
                }
            }
            "tool_call" | "tool_call_update" => {
                turn.emit(json!({
                    "type": "tool",
                    "tool": {
                        "toolCallId": update.get("toolCallId"),
                        "title": update.get("title"),
                        "kind": update.get("kind"),
                        "status": update.get("status"),
                        "args": tool_args_summary(update.get("rawInput")),
                    },
                }));
            }
            "session_info_update" => {
                if let Some(title) = update.get("title").and_then(Value::as_str) {
                    if should_apply_session_info_title(title) {
                        let truncated: String = title.chars().take(TITLE_MAX_CHARS).collect();
                        let _ = self
                            .store
                            .rename_thread(thread_id, &truncated, &crate::store::utc_now());
                        turn.emit(json!({"type": "title", "text": truncated}));
                    }
                }
            }
            _ => {}
        }
    }

    /// 线程级事件（不进消息流、不落库）：有活动回合就顺着回合事件流推给界面。
    /// 用来通知「界面该重新拉某个线程级数据了」（计划变了、配置变了）。
    fn emit_thread_event(&self, thread_id: &str, event: Value) {
        if let Some(turn) = self.active_turn_for(thread_id) {
            turn.emit(event);
        }
    }

    /// 会话归属：根会话（前台）还是子会话。
    ///
    /// 判据是「**已登记的子会话**」：规范要求 agent 先发 subagent_update 登记子会话，
    /// 再发带子 sessionId 的更新，所以登记过就是子会话。没登记过的 id 一律当根会话
    /// 处理——宁可内容混在父会话里，也不要凭空吞掉 agent 明明发了的东西。
    fn session_scope(&self, thread_id: &str, session_id: Option<&str>) -> SessionScope {
        let Some(sid) = session_id.map(str::trim).filter(|id| !id.is_empty()) else {
            return SessionScope::Root;
        };
        let Some(client) = self.acp_client(thread_id) else {
            return SessionScope::Root;
        };
        if client.subagent(sid).is_some() {
            return SessionScope::Child(sid.to_string());
        }
        SessionScope::Root
    }

    /// 子会话登记：agent 在父会话上宣布的子会话要被认下来。
    /// 补丁语义（省略不变 / null 清空 / 有值整体替换）由客户端负责。
    fn apply_subagent_update(
        &self,
        thread_id: &str,
        parent_session_id: Option<&str>,
        update: &Value,
    ) {
        let Some(client) = self.acp_client(thread_id) else {
            return;
        };
        let Some(patch) = crate::chat::acp::parse_subagent_update(update, parent_session_id) else {
            return;
        };
        client.apply_subagent_update(&patch);
        crate::logging::info(&format!(
            "chat acp subagent registered: thread={thread_id} child={} parent={}",
            patch.session_id, patch.parent_session_id
        ));
        self.emit_thread_event(thread_id, json!({"type": "subagents"}));
    }

    /// 会话间消息（ACP v2 session_message / session_message_chunk）。
    ///
    /// 归属看外层 sessionId：那是这条消息所属的会话记录。落在根会话上的，
    /// 标出发送方/接收方后如实进对话流——**不能显示成用户消息**
    /// （那是发给子会话的消息，用户并没有说过这些话）。
    fn apply_session_message(&self, thread_id: &str, scope: &SessionScope, update: &Value) {
        let Some(message) = crate::chat::acp::parse_session_message(update) else {
            return;
        };
        let body = message.text();
        match scope {
            SessionScope::Root => {
                if body.trim().is_empty() {
                    return;
                }
                let sender = message
                    .sender_session_id
                    .clone()
                    .filter(|id| !id.is_empty())
                    .unwrap_or_else(|| "未知会话".to_string());
                let recipient = message
                    .recipient_session_id
                    .clone()
                    .filter(|id| !id.is_empty())
                    .unwrap_or_else(|| "未知会话".to_string());
                let mut text = format!("会话间消息 · {sender} → {recipient}：{body}");
                // messageId 让「父里的出向视图」和「子里的入向视图」能互相引用
                if let Some(message_id) = message
                    .message_id
                    .as_deref()
                    .filter(|id| !id.is_empty())
                {
                    text.push_str(&format!("（{message_id}）"));
                }
                if let Some(turn) = self.active_turn_for(thread_id) {
                    turn.emit(json!({
                        "type": "system",
                        "code": "session_message",
                        "text": text,
                    }));
                } else {
                    self.record_post_turn_system_fact(thread_id, "session_message", &text);
                }
            }
            SessionScope::Child(sid) => {
                // 子会话的消息记在子会话上，不进父会话的正文
                if let Some(client) = self.acp_client(thread_id) {
                    client.append_subagent_message(sid, &body);
                }
                self.emit_thread_event(thread_id, json!({"type": "subagents"}));
            }
        }
    }

    /// 回合外到达的系统事实（会话间消息等）：落进回合外活动，刷新后仍在
    fn record_post_turn_system_fact(&self, thread_id: &str, code: &str, text: &str) {
        let mut activities = self.post_turn.lock().unwrap();
        let Some(activity) = activities.get_mut(thread_id) else {
            return;
        };
        activity.record_system_fact(code, text);
    }

    /// 协议上报的执行计划：整体替换该 planId 的计划。
    /// 规范：每次 plan_update 换的是**整份**计划（哪怕 type 从 items 变成 markdown），
    /// 空 entries 就是把这个计划清空。
    ///
    /// 子会话的计划记在子会话自己身上——父会话的待办不能被子会话的计划顶替。
    fn apply_plan_update(
        &self,
        thread_id: &str,
        scope: &SessionScope,
        plan: crate::chat::acp::AcpPlan,
    ) {
        match scope {
            SessionScope::Child(sid) => {
                if let Some(client) = self.acp_client(thread_id) {
                    client.apply_subagent_plan(sid, plan);
                }
                self.emit_thread_event(thread_id, json!({"type": "subagents"}));
                return;
            }
            SessionScope::Root => {}
        }
        {
            let mut plans = self.plans.lock().unwrap();
            let list = plans.entry(thread_id.to_string()).or_default();
            match list.iter_mut().find(|item| item.plan_id == plan.plan_id) {
                Some(slot) => *slot = plan,
                None => list.push(plan),
            }
        }
        self.emit_thread_event(thread_id, json!({"type": "plan"}));
    }

    /// plan_removed：只认 planId；未知的 planId 必须忽略（规范明写）
    fn remove_plan(&self, thread_id: &str, scope: &SessionScope, plan_id: &str) {
        match scope {
            SessionScope::Child(sid) => {
                if let Some(client) = self.acp_client(thread_id) {
                    client.remove_subagent_plan(sid, plan_id);
                }
                self.emit_thread_event(thread_id, json!({"type": "subagents"}));
                return;
            }
            SessionScope::Root => {}
        }
        {
            let mut plans = self.plans.lock().unwrap();
            let Some(list) = plans.get_mut(thread_id) else {
                return;
            };
            let before = list.len();
            list.retain(|item| item.plan_id != plan_id);
            if list.len() == before {
                return;
            }
        }
        self.emit_thread_event(thread_id, json!({"type": "plan"}));
    }

    /// 线程当前生效的执行计划（供界面读取）
    pub fn plans_for(&self, thread_id: &str) -> Vec<crate::chat::acp::AcpPlan> {
        self.plans.lock().unwrap().get(thread_id).cloned().unwrap_or_default()
    }

    /// 线程登记的子会话（ACP v2 subagent_update 宣布的子 session）
    pub fn subagents_for(&self, thread_id: &str) -> Vec<crate::chat::acp::AcpSubagent> {
        let Some(client) = self.acp_client(thread_id) else {
            return Vec::new();
        };
        client.subagents()
    }

    /// agent 改了配置（config_option_update）：整份列表替换 + 缓存刷新 + 通知界面。
    /// 规范：每次通知携带**完整列表**，整体替换——不是增量补丁。
    ///
    /// 子会话的配置是子会话自己的：不能覆盖父会话的模型/模式胶囊
    /// （那会让用户看到「模型被换成了子 agent 的模型」这种假事实）。
    fn apply_config_options(&self, thread_id: &str, scope: &SessionScope, update: &Value) {
        let Some(options) = update.get("configOptions").and_then(Value::as_array) else {
            return;
        };
        let options = options.clone();
        let Some(client) = self.acp_client(thread_id) else {
            return;
        };
        if let SessionScope::Child(sid) = scope {
            client.apply_subagent_config(sid, options);
            self.emit_thread_event(thread_id, json!({"type": "subagents"}));
            return;
        }
        client.replace_config_options(options.clone());
        // 起始页按 source 取缓存：agent 运行中改配置后，胶囊要跟着变
        if let Some(source) = self.thread_source(thread_id) {
            self.store_config_cache(&source, options);
        }
        self.emit_thread_event(thread_id, json!({"type": "config"}));
    }

    /// agent 自己换了模式（current_mode_update）：mode 胶囊要跟着变
    fn apply_current_mode(&self, thread_id: &str, scope: &SessionScope, mode_id: &str) {
        let Some(client) = self.acp_client(thread_id) else {
            return;
        };
        if let SessionScope::Child(sid) = scope {
            client.apply_subagent_current_mode(sid, mode_id);
            self.emit_thread_event(thread_id, json!({"type": "subagents"}));
            return;
        }
        client.set_current_mode(mode_id);
        let options = client.config_options();
        if let Some(source) = self.thread_source(thread_id) {
            self.store_config_cache(&source, options);
        }
        self.emit_thread_event(thread_id, json!({"type": "config"}));
    }

    /// 线程对应的 agent 来源（配置缓存按 source 存）
    fn thread_source(&self, thread_id: &str) -> Option<String> {
        self.get_thread(thread_id).ok().map(|thread| thread.source)
    }

    /// 协议态事实的**事件驱动**陈述：agent 每次上报 state_update 就立刻按协议态
    /// 陈述事实。
    ///
    /// 为什么不能等巡检：agent 的终态 state_update 与 session/prompt 响应只差几毫秒，
    /// 15s 一轮的巡检几乎必然错过那个窗口——2026-12-27 审计在生产日志里统计到
    /// 「已陈述协议态」0 次命中（同期「回合外活动」47 次），协议事实等于死代码。
    fn report_protocol_state(&self, thread_id: &str) {
        let Some(client) = self.acp_client(thread_id) else {
            return;
        };
        let state = client.session_state();
        if !state.state_reported {
            return;
        }
        let signature = state_signature(&state);
        let Some(text) = factual_state_text(&state) else {
            return;
        };
        {
            let mut seen = self.reported_state_signatures.lock().unwrap();
            let previous = seen.get(thread_id).cloned();
            if let Some((prev_signature, prev_text)) = previous {
                if prev_signature == signature {
                    return; // 同一状态不重复陈述
                }
                if prev_text == text {
                    // 状态细节变了但事实一样：只更新签名，不重复说一遍
                    seen.insert(thread_id.to_string(), (signature, text));
                    return;
                }
            }
        }
        let event = json!({
            "type": "session_state",
            "code": "session_state",
            "text": text,
            "phase": state.phase,
            "background": state.background,
            "stop_reason": state.stop_reason,
        });
        // 协议态是瞬时事实：只推实时 SSE（有活跃回合时），不持久化为聊天块；
        // 无回合时也不写 post_turn blocks，前端实时状态区由 SSE 与 activity 顶层快照恢复。
        if let Some(turn) = self.active_turn_for(thread_id) {
            turn.emit_live_only(event);
        }
        crate::logging::info(&format!(
            "chat acp reported state: thread={thread_id} {text}"
        ));
        self.reported_state_signatures
            .lock()
            .unwrap()
            .insert(thread_id.to_string(), (signature, text));
    }

    /// 所有未完成回合的静默秒数（threadId -> 秒），供 Running 条实时展示。
    pub fn active_quiet_secs_map(&self) -> std::collections::BTreeMap<String, u64> {
        let mut out = std::collections::BTreeMap::new();
        let turns = self.turns.lock().unwrap();
        for turn in turns.values() {
            if turn.is_finished() {
                continue;
            }
            let tid = turn.thread_id.lock().unwrap().clone();
            if !tid.is_empty() {
                out.insert(tid, turn.quiet_secs());
            }
        }
        out
    }

    /// 已向客户端上报过 state_update 的协议状态快照（threadId -> snapshot）。
    pub fn protocol_state_map(&self) -> std::collections::BTreeMap<String, Value> {
        let mut out = std::collections::BTreeMap::new();
        let clients = self.acp_clients.lock().unwrap();
        for (thread_id, (client, _)) in clients.iter() {
            let state = client.session_state();
            if !state.state_reported {
                continue;
            }
            let capabilities = client.capabilities();
            out.insert(thread_id.clone(), json!({
                "phase": state.phase,
                "state_reported": state.state_reported,
                "background": state.background,
                "stop_reason": state.stop_reason,
                "unfinished_tools": state.unfinished_tools,
                "last_state_at": state.last_state_at,
                "protocol_version": capabilities.protocol_version,
            }));
        }
        out
    }

    /// 接住回合外到达的 session/update（agent 在 prompt 返回后仍在继续工作）。
    ///
    /// 这些更新此前被整段丢弃，界面还显示「完成」——用户无从判断 agent 是否还在跑
    /// （2026-12-23 现场：用户差点直接关掉软件）。这里只留痕，内容另行落库。
    fn record_post_turn_update(&self, thread_id: &str, update: &Value) {
        // 只有真实工作输出（正文/思考/工具调用）才算回合外干活。
        // kimi 在 end_turn 后会紧接着发 usage_update，在 session/load 后会发
        // available_commands_update——纯元数据通知若建条目，会产出正文和工具
        // 全空的假「后台运行中」横幅（2026-12-25 现场实证），还会落库成空助手行。
        if !is_meaningful_post_turn_update(update) {
            return;
        }
        {
            let mut activities = self.post_turn.lock().unwrap();
            let activity = activities
                .entry(thread_id.to_string())
                .or_insert_with(|| {
                    crate::logging::info(&format!(
                        "chat post-turn activity started: thread={thread_id} (agent 在回合外继续工作)"
                    ));
                    PostTurnActivity::new()
                });
            activity.last_update = Instant::now();
            activity.last_update_at = crate::store::utc_now();
            activity.record(update);
        }
        // 计数留痕：不再静默丢弃，但数量仍要可查（排障口径）
        let mut counts = self.post_turn_updates.lock().unwrap();
        let count = counts.entry(thread_id.to_string()).or_insert(0);
        *count += 1;
        if *count == 1 || *count % 200 == 0 {
            crate::logging::warn(&format!(
                "chat post-turn update captured: thread={thread_id} total={count}"
            ));
        }
    }

    /// 回合外活动的落库与收束（15s 巡检时调用）。
    ///
    /// 落库：回合外的内容写进**独立的 assistant 行**——原回合的「完成于/耗时」是
    /// 既成事实，混到同一行会让时间戳说谎。
    /// 收束：静默超过 POST_TURN_IDLE_SECONDS 即视为 agent 停下，终写该行。
    pub(crate) fn flush_post_turn_activities(&self) {
        self.flush_post_turn_activities_with_idle(Duration::from_secs(POST_TURN_IDLE_SECONDS));
    }

    fn flush_post_turn_activities_with_idle(&self, idle_limit: Duration) {
        let now = Instant::now();
        // agent 明确上报 Idle 且 background 为空列表 → 无需再等 600s 静默窗口，
        // 直接收束后台活动（未上报 background 时保持 Zed 式诚实：不把未知当完成）
        let reported_idle_threads: HashSet<String> = self
            .acp_clients
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, (client, _))| {
                let state = client.session_state();
                state.state_reported
                    && state.phase == AcpPhase::Idle
                    && state.background.as_ref().is_some_and(Vec::is_empty)
            })
            .map(|(id, _)| id.clone())
            .collect();
        // 先在锁内收集快照，再在锁外落库（不持锁做 IO）。
        // 收束项不先删：终写落库成功后再移除，避免前端看到「已结束」时库里还是旧内容。
        let mut dirty: Vec<(String, PostTurnActivity)> = Vec::new();
        let mut settled: Vec<(String, PostTurnActivity)> = Vec::new();
        {
            let mut activities = self.post_turn.lock().unwrap();
            for (thread_id, activity) in activities.iter() {
                if now.duration_since(activity.last_update) >= idle_limit
                    || reported_idle_threads.contains(thread_id)
                {
                    settled.push((thread_id.clone(), activity.clone()));
                }
            }
            for (thread_id, activity) in activities.iter_mut() {
                if activity.blocks.is_empty()
                    || now.duration_since(activity.last_update) >= idle_limit
                    || reported_idle_threads.contains(thread_id)
                {
                    continue;
                }
                let signature = (activity.text.len(), activity.thinking.len(), activity.blocks.len());
                if activity.message_id.is_some() && activity.persisted_signature == signature {
                    continue; // 内容没变，别做无谓的写
                }
                activity.persisted_signature = signature;
                dirty.push((thread_id.clone(), activity.clone()));
            }
        }
        for (thread_id, activity) in dirty {
            self.persist_post_turn(&thread_id, &activity, false);
        }
        for (thread_id, snapshot) in &settled {
            self.persist_post_turn(thread_id, snapshot, true);
        }
        let mut removed_ids: Vec<String> = Vec::new();
        {
            let mut activities = self.post_turn.lock().unwrap();
            for (thread_id, snapshot) in settled {
                let unchanged = activities
                    .get(&thread_id)
                    .map(|cur| cur.started_at == snapshot.started_at && cur.last_update == snapshot.last_update)
                    .unwrap_or(false);
                if unchanged {
                    activities.remove(&thread_id);
                    removed_ids.push(thread_id);
                }
            }
        }
        for thread_id in removed_ids {
            crate::logging::info(&format!(
                "chat post-turn activity settled: thread={thread_id} (静默超过 {POST_TURN_IDLE_SECONDS}s)"
            ));
        }
    }

    /// 落库一条回合外活动（settled=true 时终写：修正 created_at + 落耗时）
    fn persist_post_turn(&self, thread_id: &str, activity: &PostTurnActivity, settled: bool) {
        if activity.blocks.is_empty() {
            return;
        }
        let blocks = json!(activity.blocks);
        let duration_ms = activity
            .last_update
            .duration_since(activity.started_at)
            .as_millis() as i64;
        let had_row = activity.message_id.is_some();
        let message_id = match activity.message_id {
            Some(message_id) => message_id,
            None => {
                match self.store.append_segment_message(
                    thread_id,
                    &format!("post_turn:{}", activity.started_at_iso),
                    &activity.text,
                    &activity.started_at_iso,
                    &activity.thinking,
                    Some(&blocks),
                    false,
                ) {
                    Ok((message_id, _seq)) => message_id,
                    Err(error) => {
                        crate::logging::warn(&format!(
                            "chat post-turn persist failed: thread={thread_id} err={error}"
                        ));
                        return;
                    }
                }
            }
        };
        if settled {
            let ok = self.store.finalize_chat_segment(
                message_id,
                &activity.text,
                &activity.thinking,
                Some(&blocks),
                duration_ms,
                true,
            );
            if let Err(error) = ok {
                crate::logging::warn(&format!(
                    "chat post-turn finalize failed: thread={thread_id} err={error}"
                ));
            }
        } else {
            if had_row {
                let ok = self.store.update_chat_message_content(
                    message_id,
                    &activity.text,
                    &activity.thinking,
                    Some(&blocks),
                );
                if let Err(error) = ok {
                    crate::logging::warn(&format!(
                        "chat post-turn update failed: thread={thread_id} err={error}"
                    ));
                    return;
                }
            }
            let mut activities = self.post_turn.lock().unwrap();
            if let Some(entry) = activities.get_mut(thread_id) {
                entry.message_id = Some(message_id);
                entry.persisted_revision = entry.persisted_revision.saturating_add(1);
            }
        }
    }

    fn tmp_base_dir(&self) -> Option<PathBuf> {
        if let Some(d) = &self.data_dir {
            Some(d.join("tmp"))
        } else {
            dirs::home_dir().map(|h| h.join(".session-trail").join("tmp"))
        }
    }

    fn scoped_tmp_dir_path(&self, scope_key: &str) -> Option<PathBuf> {
        let base = self.tmp_base_dir()?;
        // FNV-1a 64 位：确定性、无路径分隔符，把任意 scope（含 ../）安全映射到目录名
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in scope_key.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        Some(base.join(format!("t{hash:016x}")))
    }

    pub(crate) fn prepare_scoped_tmp_dir(&self, scope_key: &str) -> std::io::Result<PathBuf> {
        let Some(dir) = self.scoped_tmp_dir_path(scope_key) else {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no tmp base dir"));
        };
        std::fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        Ok(dir)
    }

    /// 注入专属 TMPDIR/TEMP/TMP：让走标准库的临时文件落到隔离目录（放 data_dir/tmp 而非 /tmp 根下，
    /// 避免向上探测祖先 .git 时碰到 /tmp 根下的占位目录）。进程内后续重试失败时不阻断回合。
    pub(crate) fn apply_scoped_tmp_env(&self, env: &mut HashMap<String, String>, scope_key: &str) {
        match self.prepare_scoped_tmp_dir(scope_key) {
            Ok(dir) => {
                let text = dir.to_string_lossy().into_owned();
                env.insert("TMPDIR".to_string(), text.clone());
                env.insert("TEMP".to_string(), text.clone());
                env.insert("TMP".to_string(), text);
            }
            Err(error) => {
                let short: String = scope_key.chars().take(80).collect();
                crate::logging::warn(&format!(
                    "chat tmp env: prepare scoped tmp dir failed scope={short} err={error}"
                ));
            }
        }
    }

    fn cleanup_thread_tmp_dir(&self, thread_id: &str) {
        if let Some(dir) = self.scoped_tmp_dir_path(&format!("thread:{thread_id}")) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// 启动时清一次超过 24 小时未修改的遗留临时目录（不跟随软链，不清理正在使用的目录）。
    fn cleanup_stale_tmp_dirs(&self) {
        let Some(base) = self.tmp_base_dir() else {
            return;
        };
        let Ok(entries) = std::fs::read_dir(&base) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if !ft.is_dir() {
                continue;
            }
            let stale = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .map(|d| d.as_secs() > 24 * 3600)
                .unwrap_or(false);
            if stale {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    /// 线程被删：回合外活动一并清掉（内容随消息一起被物理删除）
    fn drop_post_turn_activity(&self, thread_id: &str) {
        self.post_turn.lock().unwrap().remove(thread_id);
    }

    /// 新回合接管同一 ACP 会话（或线程被删）：回合外活动就此收束。
    /// 内容先落库终写再移除——不能因为「用户又发了一条」就把 agent 的工作痕迹抹掉。
    fn close_post_turn_activity(&self, thread_id: &str) {
        let activity = {
            let mut activities = self.post_turn.lock().unwrap();
            activities.remove(thread_id)
        };
        if let Some(activity) = activity {
            self.persist_post_turn(thread_id, &activity, true);
        }
    }

    /// 当前 ACP 连接的协议级状态快照（供前端区分「协议上报」与「未知」）
    fn session_state_snapshot(&self, thread_id: &str) -> Option<Value> {
        let clients = self.acp_clients.lock().unwrap();
        let (client, _) = clients.get(thread_id)?;
        let state = client.session_state();
        let capabilities = client.capabilities();
        Some(json!({
            "phase": state.phase,
            "state_reported": state.state_reported,
            "background": state.background,
            "stop_reason": state.stop_reason,
            "unfinished_tools": state.unfinished_tools,
            "last_state_at": state.last_state_at,
            "protocol_version": capabilities.protocol_version,
        }))
    }

    /// 协议上报的后台工作列表（权威事实）：thread → (items, 上报时刻)。
    /// 只有 agent 明确上报过列表才有值；未上报 = 没有这一项（不能当成空列表）。
    fn declared_backgrounds(&self) -> Vec<(String, Vec<Value>, Option<String>)> {
        let clients = self.acp_clients.lock().unwrap();
        let mut declared = Vec::new();
        for (thread_id, (client, _)) in clients.iter() {
            let state = client.session_state();
            let Some(items) = state.background.as_ref() else {
                continue;
            };
            if items.is_empty() {
                continue;
            }
            let items = items
                .iter()
                .map(|item| {
                    json!({
                        "kind": item.kind,
                        "id": item.id,
                        "label": item.label,
                    })
                })
                .collect();
            declared.push((thread_id.clone(), items, state.last_state_at.clone()));
        }
        declared
    }

    /// 回合外活动对外快照（前端「后台仍在运行」提示的数据源）
    pub fn post_turn_summaries(&self) -> Vec<Value> {
        let mut summaries: Vec<Value> = Vec::new();
        {
            let activities = self.post_turn.lock().unwrap();
            for (thread_id, activity) in activities.iter() {
                if activity.blocks.is_empty() {
                    continue;
                }
                summaries.push(json!({
                    "id": thread_id,
                    "active": true,
                    "updated_at": activity.last_update_at,
                    "tools": activity.unfinished_tools(),
                    "quiet_secs": activity.last_update.elapsed().as_secs(),
                    "preview": activity.preview(),
                    "message_id": activity.message_id,
                    "persisted_revision": activity.persisted_revision,
                }));
            }
        }
        // 协议上报的后台工作：即使没有回合外活动也要挂出来（协议事实优先）
        for (thread_id, declared, updated_at) in self.declared_backgrounds() {
            if summaries
                .iter()
                .any(|item| item["id"].as_str() == Some(thread_id.as_str()))
            {
                continue;
            }
            summaries.push(json!({
                "id": thread_id,
                "active": true,
                "updated_at": updated_at,
                "tools": [],
                "declared": declared,
                "quiet_secs": 0,
                "preview": "",
            }));
        }
        for item in &mut summaries {
            if let Some(id) = item["id"].as_str() {
                if let Some(snapshot) = self.session_state_snapshot(id) {
                    if item.get("declared").is_none() {
                        item["declared"] = snapshot.get("background").cloned().unwrap_or(Value::Null);
                    }
                    item["session_state"] = snapshot;
                }
            }
        }
        summaries.sort_by(|a, b| {
            a["updated_at"]
                .as_str()
                .unwrap_or("")
                .cmp(b["updated_at"].as_str().unwrap_or(""))
        });
        summaries
    }

    /// 单个线程的回合外活动快照
/// 该线程最近一次上报的上下文用量（没有则 None——前端据此隐藏容量条，绝不显示假上限）
    pub fn usage_for(&self, thread_id: &str) -> Option<crate::chat::acp::AcpUsage> {
        self.usage.lock().unwrap().get(thread_id).cloned()
    }

    pub fn post_turn_status(&self, thread_id: &str) -> Option<Value> {
        let activity = {
            let activities = self.post_turn.lock().unwrap();
            activities.get(thread_id).cloned()
        };
        let snapshot = self.session_state_snapshot(thread_id);
        let declared = snapshot
            .as_ref()
            .and_then(|state| state.get("background").cloned())
            .unwrap_or(Value::Null);
        let declared_items = declared.as_array().map(|items| items.len()).unwrap_or(0);
        let mut summary = match activity {
            Some(activity) if !activity.blocks.is_empty() => json!({
                "id": thread_id,
                "active": true,
                "updated_at": activity.last_update_at,
                "tools": activity.unfinished_tools(),
                "quiet_secs": activity.last_update.elapsed().as_secs(),
                "preview": activity.preview(),
                "message_id": activity.message_id,
                "persisted_revision": activity.persisted_revision,
            }),
            _ => {
                // 没有回合外活动，但 agent 明确报了后台工作：照样挂出来
                if declared_items == 0 {
                    return None;
                }
                json!({
                    "id": thread_id,
                    "active": true,
                    "updated_at": snapshot
                        .as_ref()
                        .and_then(|state| state.get("last_state_at").cloned())
                        .unwrap_or(Value::Null),
                    "tools": [],
                    "quiet_secs": 0,
                    "preview": "",
                })
            }
        };
        summary["declared"] = declared;
        if let Some(snapshot) = snapshot {
            summary["session_state"] = snapshot;
        }
        Some(summary)
    }

    /// ACP 权限请求：登记待审批项并阻塞等待 UI 决策（300s 超时按取消）
    async fn handle_acp_permission(
        &self,
        thread_id: &str,
        client: &AcpClient,
        request_id: i64,
        params: &Value,
    ) {
        self.touch_acp(thread_id);
        let options = params
            .get("options")
            .cloned()
            .unwrap_or(Value::Array(Default::default()));
        let tool_call = params.get("toolCall").cloned().unwrap_or(Value::Null);
        let approval_id = uuid::Uuid::new_v4().simple().to_string();
        let (sender, receiver) = oneshot::channel::<Option<String>>();
        let title = tool_call
            .get("title")
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| {
                params
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("tool")
                    .to_string()
            });
        let kind = tool_call
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let detail = approval_detail(&tool_call);
        // 子会话的权限请求留在子会话上：卡片标题写清是谁在问，
        // 否则用户看到的是「父会话要授权」，实际是子 agent 在要
        let title = match params.get("sessionId").and_then(Value::as_str).and_then(|sid| {
            self.acp_client(thread_id)
                .and_then(|client| client.subagent(sid))
        }) {
            Some(child) => format!("子会话「{}」：{}", child.display_name(), title),
            None => title,
        };
        let _ = self.store.create_approval(
            &approval_id,
            thread_id,
            &title,
            &kind,
            &options.to_string(),
            &detail.to_string(),
        );
        self.approvals.lock().unwrap().insert(
            approval_id.clone(),
            ApprovalEntry {
                thread_id: thread_id.to_string(),
                sender,
            },
        );
        // 审批创建即发桌面通知：侧栏锈红小徽标太隐蔽，2026-12-08 教训是用户
        // 根本没看见审批卡、5 分钟后回合被超时杀掉还以为是 agent 自己停了
        if let Some(hook) = self.approval_notify.lock().unwrap().clone() {
            let thread_title = self
                .get_thread(thread_id)
                .map(|thread| thread.title)
                .unwrap_or_default();
            let approval_title = title.clone();
            tokio::spawn(async move {
                hook(&thread_title, &approval_title);
            });
        }
        let approval_timeout = *self.approval_timeout.lock().unwrap();
        let decided = tokio::time::timeout(approval_timeout, receiver).await;
        let mut timed_out = false;
        let option_id = match decided {
            Ok(Ok(option_id)) => option_id,
            _ => {
                timed_out = true;
                None
            }
        };
        self.approvals.lock().unwrap().remove(&approval_id);
        // 超时语义（2026-12-08 事故复盘）：原先回 `cancelled` 直接取消整个回合，
        // 且 UI 无任何提示——模型已吐出的收尾文字（"先改前端逻辑。"）让人误以为
        // 它主动停了，实际是 14:45:43 的 Edit 审批 300s 没人批、14:50:43 被掐。
        // 现改为自动选第一个 reject 类选项：只拒绝该工具调用，回合继续，agent
        // 收到拒绝后自行汇报或换路。没有 reject 选项的审批才回退 cancelled。
        let auto_reject = if timed_out {
            options.as_array().and_then(|list| {
                list.iter()
                    .find(|option| {
                        option
                            .get("kind")
                            .and_then(Value::as_str)
                            .map(|kind| kind.starts_with("reject"))
                            .unwrap_or(false)
                    })
                    .and_then(|option| option.get("optionId").and_then(Value::as_str))
                    .map(String::from)
            })
        } else {
            None
        };
        let effective_option = option_id.clone().or_else(|| auto_reject.clone());
        let _ = self.store.resolve_approval(
            &approval_id,
            effective_option.as_deref(),
            timed_out,
        );
        self.touch_acp(thread_id);
        let outcome = match effective_option {
            None => json!({"outcome": {"outcome": "cancelled"}}),
            Some(option_id) => {
                json!({"outcome": {"outcome": "selected", "optionId": option_id}})
            }
        };
        crate::logging::info(&format!(
            "chat approval {approval_id} thread={thread_id} title={title:?} -> {}",
            if timed_out {
                match &auto_reject {
                    Some(id) => format!("timeout auto-reject ({id})"),
                    None => "timeout cancel".to_string(),
                }
            } else {
                format!("decided ({})", option_id.as_deref().unwrap_or("-"))
            }
        ));
        if timed_out {
            // 对话流里留一条系统提示，替代原先的静默取消
            if let Some(turn) = self.active_turn_for(thread_id) {
                turn.emit(json!({
                    "type": "system",
                    "code": "approval_timeout",
                    "title": title,
                    "text": format!("审批等待超时，已自动拒绝该工具调用（{title}），回合继续。"),
                }));
            }
        }
        client.reply_permission(request_id, outcome).await;
    }

    // ---- handoff / overlay ----

    /// 让源 agent 自己为交接写一份状态简报（Python 版 _try_polish 的移植）：
    /// 仅 one-shot argv 后端可用（claude 是 stdin 模式；zcode 的 one-shot
    /// 解析器忽略输出，显式跳过）；60s 超时，退出非 0、输出过短或解析为空
    /// 一律返回 None，由调用方回退机械简报。
    async fn try_polish(
        &self,
        source: &str,
        session: &crate::models::ActivitySession,
    ) -> Option<String> {
        if source == "zcode" {
            return None;
        }
        let backend = self.backend(source).ok()?;
        if backend.prompt_via != PromptVia::Argv {
            return None;
        }
        #[allow(unused_mut)]
        let mut executable = backend.resolve_executable()?;
        // 测试可显式注入绝对二进制路径：彻底避免并发下共享进程 PATH 把测试导向真实 CLI（误调线上模型）。
        #[cfg(test)]
        if let Some(override_bin) = self.test_polish_exe_override.lock().unwrap().clone() {
            executable = override_bin;
        }
        let prompt = "你即将把当前任务交接给另一个 agent 继续。请基于我们这次会话的内容，\
                      写一份 200-400 字的交接状态简报，包含：任务目标、已完成的关键步骤、\
                      当前进行到哪、下一步建议。只输出简报本身，不要寒暄。";
        let mut argv = backend.build_argv(None);
        argv.push(prompt.to_string());
        if !argv.is_empty() {
            // 始终用上面 backend.resolve_executable() 解析出的绝对路径启动：
            // 与探测/ACP 解析口径一致，避免裸名在子进程 spawn 时二次查 PATH 跑偏到别的二进制。
            argv[0] = executable;
        }
        let mut spawn = tokio::process::Command::new(&argv[0]);
        spawn
            .args(&argv[1..])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .env("PATH", crate::chat::parsers::user_path_env());
        let mut polish_tmp_envs = HashMap::new();
        self.apply_scoped_tmp_env(&mut polish_tmp_envs, &format!("polish:{}", session.workdir));
        if !polish_tmp_envs.is_empty() {
            spawn.envs(&polish_tmp_envs);
        }
        let workdir = expand_user(&session.workdir);
        if workdir.is_dir() {
            spawn.current_dir(&workdir);
        }
        #[cfg(unix)]
        spawn.process_group(0); // 独立进程组（对齐 one-shot 通道）
        let child = spawn.spawn().ok()?;
        let output = tokio::time::timeout(
            Duration::from_secs(POLISH_TIMEOUT_SECONDS),
            child.wait_with_output(),
        )
        .await
        .ok()?
        .ok()?;
        if !output.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let trimmed = stdout.trim();
        if trimmed.chars().count() < 40 {
            return None;
        }
        // 解析输出里的纯文本回复（stream-json 行或纯文本都容忍，与 Python 同逻辑）
        let mut parts: Vec<String> = Vec::new();
        for line in trimmed.lines() {
            let line = line.trim();
            if !line.starts_with('{') {
                parts.push(line.to_string());
                continue;
            }
            let Ok(payload) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if payload.get("role").and_then(Value::as_str) == Some("assistant") {
                match payload.get("content") {
                    Some(Value::String(content)) => parts.push(content.clone()),
                    Some(Value::Array(blocks)) => {
                        for block in blocks {
                            if let Some(text) = block.get("text").and_then(Value::as_str) {
                                parts.push(text.to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let text = parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string();
        if text.is_empty() { None } else { Some(text) }
    }

    pub async fn create_handoff_thread(
        &self,
        source_session: &str,
        target_source: &str,
        workdir: Option<&str>,
        polish: bool,
    ) -> Result<(ChatThread, Value, PathBuf, PathBuf, Option<String>), ChatError> {
        let backend = self.backend(target_source)?;
        if backend.resolve_executable().is_none() {
            return Err(ChatError(format!("{} not found", backend.executable)));
        }
        #[allow(unused_assignments)]
        let mut parent_ref: Option<String> = None;
        #[allow(unused_assignments)]
        let mut base_title: Option<String> = None;
        let mut workdir = workdir.map(String::from);
        let mut result: crate::handoff::HandoffResult;
        let mut session: Option<crate::models::ActivitySession> = None;
        let mut mem_root: Option<PathBuf> = None;
        let mut mem_created: Vec<String> = Vec::new();
        if source_session.contains(':') {
            let (source, session_id) = source_session.split_once(':').unwrap();
            if source == "__thread__" {
                let thread = self.get_thread(session_id)?;
                parent_ref = Some(format!("{}:{}", thread.source, thread.id));
                if workdir.is_none() {
                    workdir = Some(thread.workdir.clone());
                }
                // 先建三件套再列清单：否则首次交接的简报里「记忆与计划文件」是空的
                if let Some((root, created)) = self.ensure_handoff_memory(&thread.workdir) {
                    mem_root = Some(root);
                    mem_created = created;
                }
                result = crate::handoff::build_handoff_from_thread(&self.store, &thread, target_source);
                base_title = if thread.title.is_empty() {
                    Some("对话线程".to_string())
                } else {
                    Some(thread.title.clone())
                };
            } else {
                let session_result = self
                    .store
                    .get_session(source, session_id)
                    .map_err(|error| ChatError(error.to_string()))?
                    .ok_or_else(|| ChatError("session not found".to_string()))?;
                parent_ref = Some(format!("{source}:{session_id}"));
                if workdir.is_none() {
                    workdir = Some(session_result.workdir.clone());
                }
                // 先建三件套再列清单：否则首次交接的简报里「记忆与计划文件」是空的
                if let Some((root, created)) = self.ensure_handoff_memory(&session_result.workdir) {
                    mem_root = Some(root);
                    mem_created = created;
                }
                result = crate::handoff::build_handoff(
                    &self.store,
                    &self.adapters_list(),
                    &session_result,
                    target_source,
                    None,
                    None,
                    None,
                );
                base_title = session_result
                    .title
                    .clone()
                    .or_else(|| {
                        Some(format!(
                            "{} 会话 {}",
                            session_result.source,
                            session_result.session_id.chars().take(12).collect::<String>()
                        ))
                    });
                session = Some(session_result);
            }
        } else {
            return Err(ChatError("invalid source session".to_string()));
        }
        // 润色开关（Python 版 _try_polish 的移植）：让源 agent 先写一份交接状态
        // 简报，成功则整份替换机械简报；失败在简报「最近对话」段前加降级标注。
        // 仅 native session 源生效（__thread__ 派生没有可询问的源 agent，跳过）。
        let mut polished = false;
        let mut polish_note: Option<String> = None;
        if polish && session.is_some() {
            let origin_session = session.as_ref().unwrap();
            match self.try_polish(&origin_session.source, origin_session).await {
                Some(text) => {
                    result.brief = text;
                    polished = true;
                }
                None => {
                    polish_note = Some("源 agent 不可用或润色失败，已使用机械简报。".to_string());
                }
            }
        }
        if let Some(note) = &polish_note {
            result.brief = result.brief.replacen(
                "## 最近对话（末尾部分）",
                &format!("> {note}\n\n## 最近对话（末尾部分）"),
                1,
            );
        }
        let directory = match &workdir {
            Some(dir) => expand_user(dir),
            None => dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")),
        };
        if !directory.is_dir() {
            return Err(ChatError("workdir does not exist".to_string()));
        }
        let title_text = format!(
            "[交接] {}",
            base_title.unwrap_or_else(|| "未命名任务".to_string())
        );
        let title: String = title_text.chars().take(TITLE_MAX_CHARS).collect();
        let now = crate::store::utc_now();
        let thread = ChatThread {
            id: uuid::Uuid::new_v4().simple().to_string(),
            source: target_source.to_string(),
            title,
            workdir: directory.to_string_lossy().into_owned(),
            created_at: now.clone(),
            updated_at: now,
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        self.store
            .create_thread(&thread)
            .map_err(|error| ChatError(error.to_string()))?;

        let uploads = self.uploads_root().join(&thread.id);
        std::fs::create_dir_all(&uploads).map_err(|error| ChatError(error.to_string()))?;
        let brief_path = uploads.join("handoff.md");
        let transcript_path = uploads.join("transcript.md");
        std::fs::write(&brief_path, &result.brief).map_err(|error| ChatError(error.to_string()))?;
        std::fs::write(&transcript_path, &result.transcript)
            .map_err(|error| ChatError(error.to_string()))?;

        // 项目记忆三件套：统一写到项目根（子目录交接不另建记忆目录），写入来源简报；
        // 不再往 TASKS.md 塞「处理源会话遗留 N 条待办」假任务（TASKS.md 是结构化任务真相源）
        let mut memory_created: Vec<String> = Vec::new();
        if self.memory_enabled && session.is_some() {
            let mem_root = mem_root
                .clone()
                .or_else(|| {
                    self.project_root_of_workdir(&directory.to_string_lossy())
                        .map(PathBuf::from)
                })
                .unwrap_or_else(|| directory.clone());
            let created_paths = crate::project_memory::ensure_memory_files(
                &mem_root,
                &format!(
                    "{} {}",
                    session.as_ref().unwrap().source,
                    session.as_ref().unwrap().session_id.chars().take(12).collect::<String>()
                ),
            );
            for path in &created_paths {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !memory_created.contains(&name) {
                    memory_created.push(name);
                }
            }
            for name in mem_created.iter() {
                if !memory_created.contains(name) {
                    memory_created.push(name.clone());
                }
            }
            // 来源简报只写进「本次新建的」PROJECT.md（既有决定：不覆盖用户已有记忆）
            if memory_created
                .iter()
                .any(|name| name == crate::project_memory::PROJECT_FILE)
            {
                crate::project_memory::append_source_brief(&mem_root, &result.brief);
            }
            crate::project_memory::sync_native_memory(&mem_root);
            // 刷新「各 agent 记忆与历史位置」索引文件（桥接段指向它）
            crate::agent_index::write_index(&self.store, &mem_root);
        }

        // 交接即开工的附件里带上「各 agent 记忆与历史位置」索引：接手方最大的短板
        // 就是不知道别的 agent 把记忆和历史放在哪。
        let index_path = self.write_agent_index_attachment(&thread.id, &directory.to_string_lossy());
        let mut attachment_values: Vec<Value> = vec![
            json!({"kind": "upload", "name": "handoff.md", "path": brief_path.to_string_lossy(), "mime": "text/markdown"}),
            json!({"kind": "upload", "name": "transcript.md", "path": transcript_path.to_string_lossy(), "mime": "text/markdown"}),
        ];
        let index_hint = if let Some(path) = &index_path {
            attachment_values.push(json!({"kind": "upload", "name": "agent-index.md", "path": path.to_string_lossy(), "mime": "text/markdown"}));
            "，并阅读附件 agent-index.md 了解本项目各 agent 的记忆与历史位置"
        } else {
            ""
        };
        let prompt = format!("这是一个从其他 agent 交接过来的任务。请先阅读附件 handoff.md（交接简报）了解任务背景与待办，需要细节时阅读 transcript.md（全量对话记录）{}。然后检查工作区当前状态，按待办继续推进。不要向用户复述本说明。", index_hint);
        let attachments = json!(attachment_values);
        // 交接即开工：把交接说明直接作为首轮提示发给目标 agent（附交接文件路径），
        // 新 agent 当场接手。旧实现只落库展示、不发模型——新 agent 得等用户
        // 手动补一句话才启动（2026-12-22 22:09 现场：交接后毫无反应，用户打
        // 「继续」才开始，而且没读到交接文件）。
        let attachment_list: Vec<Value> = attachments.as_array().cloned().unwrap_or_default();
        let mut task_id: Option<String> = None;
        let mut warning: Option<String> = None;
        if let Some(data_dir) = self.data_dir.as_ref() {
            if crate::quota::prefer_not_limited(&[target_source], data_dir).is_none() {
                warning = Some(format!(
                    "{target_source} 正在限流，未自动开工；线程已就绪，可稍后手动发送"
                ));
            }
        }
        if warning.is_none() {
            match self.start_turn(&thread.id, &prompt, &attachment_list) {
                Ok(id) => task_id = Some(id),
                Err(error) => {
                    warning = Some(format!("自动开工失败：{error}；线程已就绪，可手动发送继续"));
                }
            }
        }
        if task_id.is_none() {
            // 未自动开工：交接说明仍落库展示（附件一并带上）
            let _ = self.store.append_chat_message(
                &thread.id,
                "user",
                &prompt,
                &crate::store::utc_now(),
                Some(&attachments),
                "",
                None,
            );
        }
        let mut stats = result.stats.as_object().cloned().unwrap_or_default();
        if let Some(note) = warning {
            stats.insert("warning".to_string(), json!(note));
        }
        if polish && session.is_some() {
            stats.insert("polished".to_string(), json!(polished));
            if let Some(note) = polish_note {
                stats.insert("polish_note".to_string(), json!(note));
            }
        }
        stats.insert(
            "memory_created".to_string(),
            json!(memory_created),
        );
        Ok((thread, Value::Object(stats), brief_path, transcript_path, task_id))
    }

    pub fn create_overlay_thread(
        &self,
        target_source: &str,
        workdir: Option<&str>,
        layers: Option<Vec<Value>>,
        title: Option<&str>,
    ) -> Result<(ChatThread, Value, PathBuf, Option<String>), ChatError> {
        self.backend(target_source)?;
        let directory = match workdir {
            Some(dir) => expand_user(dir),
            None => dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")),
        };
        if !directory.is_dir() {
            return Err(ChatError("workdir does not exist".to_string()));
        }
        let layers = match layers {
            Some(layers) if !layers.is_empty() => layers,
            _ => crate::handoff::auto_layers(&self.store, target_source, &directory.to_string_lossy()),
        };
        let layers: Vec<Value> = layers
            .into_iter()
            .filter(|layer| {
                matches!(
                    layer.get("kind").and_then(Value::as_str),
                    Some("session") | Some("thread")
                )
            })
            .collect();
        if layers.is_empty() {
            return Err(ChatError("no underlay layers for this workdir".to_string()));
        }
        // 先建三件套再合成视图：否则视图里的「记忆与计划文件」清单是空的
        let overlay_mem_root = self.ensure_handoff_memory(&directory.to_string_lossy());
        let (markdown, stats) = crate::handoff::build_overlay(
            &self.store,
            &self.adapters_list(),
            &layers,
            &directory.to_string_lossy(),
            target_source,
        );
        let primary = &layers[0];
        let parent_ref = if primary.get("kind").and_then(Value::as_str) == Some("session") {
            Some(format!(
                "{}:{}",
                primary.get("source").and_then(Value::as_str).unwrap_or(""),
                primary.get("session_id").and_then(Value::as_str).unwrap_or("")
            ))
        } else {
            None
        };
        let now = crate::store::utc_now();
        let base_title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or("项目视图")
            .to_string();
        let overlay_json = serde_json::to_string(&json!({
            "layers": layers,
            "materialized_at": stats.get("as_of"),
        }))
        .unwrap_or_default();
        let full_title = format!("[视图] {base_title}");
        let thread = ChatThread {
            id: uuid::Uuid::new_v4().simple().to_string(),
            source: target_source.to_string(),
            title: full_title.chars().take(TITLE_MAX_CHARS).collect(),
            workdir: directory.to_string_lossy().into_owned(),
            created_at: now.clone(),
            updated_at: now,
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref,
            overlay_ref: overlay_json,
            pinned: false,
            emoji: None, last_read_timeline_seq: 0, last_turn_outcome: None};
        self.store
            .create_thread(&thread)
            .map_err(|error| ChatError(error.to_string()))?;

        let uploads = self.uploads_root().join(&thread.id);
        std::fs::create_dir_all(&uploads).map_err(|error| ChatError(error.to_string()))?;
        let overlay_path = uploads.join("overlay-context.md");
        std::fs::write(&overlay_path, &markdown).map_err(|error| ChatError(error.to_string()))?;

        if self.memory_enabled {
            let mem_root = overlay_mem_root
                .as_ref()
                .map(|(root, _)| root.clone())
                .unwrap_or_else(|| directory.clone());
            crate::project_memory::append_source_brief(
                &mem_root,
                &markdown.chars().take(400).collect::<String>(),
            );
            crate::project_memory::sync_native_memory(&mem_root);
            // 刷新「各 agent 记忆与历史位置」索引文件（桥接段指向它）
            crate::agent_index::write_index(&self.store, &mem_root);
        }

        // 视图接手也带上「各 agent 记忆与历史位置」索引
        let index_path = self.write_agent_index_attachment(&thread.id, &directory.to_string_lossy());
        let mut attachment_values: Vec<Value> = vec![
            json!({"kind": "upload", "name": "overlay-context.md", "path": overlay_path.to_string_lossy(), "mime": "text/markdown"}),
        ];
        let index_hint = if let Some(path) = &index_path {
            attachment_values.push(json!({"kind": "upload", "name": "agent-index.md", "path": path.to_string_lossy(), "mime": "text/markdown"}));
            "，并阅读附件 agent-index.md 了解本项目各 agent 的记忆与历史位置"
        } else {
            ""
        };
        let prompt = format!("你接手了本项目。请先阅读附件 overlay-context.md（会话视图）：其中是其他助手此前在本项目的历史对话，把它们当作自己的工作经历来理解{}。然后检查工作区当前状态，继续推进。不要向用户复述本说明。", index_hint);
        let attachments = json!(attachment_values);
        // 同交接：视图接手也直接开工（说明 + 视图文件路径随首轮提示下发）
        let attachment_list: Vec<Value> = attachments.as_array().cloned().unwrap_or_default();
        let mut task_id: Option<String> = None;
        let mut warning: Option<String> = None;
        if let Some(data_dir) = self.data_dir.as_ref() {
            if crate::quota::prefer_not_limited(&[target_source], data_dir).is_none() {
                warning = Some(format!(
                    "{target_source} 正在限流，未自动开工；线程已就绪，可稍后手动发送"
                ));
            }
        }
        if warning.is_none() {
            match self.start_turn(&thread.id, &prompt, &attachment_list) {
                Ok(id) => task_id = Some(id),
                Err(error) => {
                    warning = Some(format!("自动开工失败：{error}；线程已就绪，可手动发送继续"));
                }
            }
        }
        if task_id.is_none() {
            let _ = self.store.append_chat_message(
                &thread.id,
                "user",
                &prompt,
                &crate::store::utc_now(),
                Some(&attachments),
                "",
                None,
            );
        }
        let mut stats = stats.as_object().cloned().unwrap_or_default();
        if let Some(note) = warning {
            stats.insert("warning".to_string(), json!(note));
        }
        Ok((thread, Value::Object(stats), overlay_path, task_id))
    }

    pub fn refresh_overlay(&self, thread_id: &str) -> Result<Value, ChatError> {
        let thread = self.get_thread(thread_id)?;
        if thread.overlay_ref.is_empty() {
            return Err(ChatError("overlay not found".to_string()));
        }
        let Ok(ref_json) = serde_json::from_str::<Value>(&thread.overlay_ref) else {
            return Err(ChatError("overlay ref corrupted".to_string()));
        };
        let layers: Vec<Value> = ref_json
            .get("layers")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|layer| {
                matches!(
                    layer.get("kind").and_then(Value::as_str),
                    Some("session") | Some("thread")
                )
            })
            .collect();
        if layers.is_empty() {
            return Err(ChatError("overlay has no layers".to_string()));
        }
        let (markdown, stats) = crate::handoff::build_overlay(
            &self.store,
            &self.adapters_list(),
            &layers,
            &thread.workdir,
            &thread.source,
        );
        let uploads = self.uploads_root().join(thread_id);
        std::fs::create_dir_all(&uploads).map_err(|error| ChatError(error.to_string()))?;
        let overlay_path = uploads.join("overlay-context.md");
        std::fs::write(&overlay_path, &markdown).map_err(|error| ChatError(error.to_string()))?;
        self.store
            .set_thread_overlay(thread_id, Some(&serde_json::to_string(&json!({
                "layers": layers,
                "materialized_at": stats.get("as_of"),
            })).unwrap_or_default()))
            .map_err(|error| ChatError(error.to_string()))?;
        Ok(stats)
    }

    /// collect_underlay：/api/chat/thread 端点（M2-7 已接线）
    pub fn collect_underlay(&self, layers: &[Value], workdir: &str) -> Vec<Value> {
        let adapters = self.adapters_list();
        crate::handoff::collect_underlay(&self.store, &adapters, layers, workdir)
    }

    fn adapters_list(&self) -> Vec<std::sync::Arc<dyn crate::adapters::Adapter>> {
        crate::adapters::default_adapters(&dirs::home_dir().unwrap_or_default())
    }

    // ---- 预建会话 ----

    pub fn prefetch_session(&self, source: &str) {
        let Ok(backend) = self.backend(source) else {
            return;
        };
        if backend.resolve_executable().is_none() {
            return;
        }
        let Some(command) = backend.resolve_acp_command() else {
            return;
        };
        {
            let mut pending = self.pending_sessions.lock().unwrap();
            if let Some(entry) = pending.get_mut(source) {
                if entry.client.alive() {
                    entry.last_used = Instant::now();
                    return;
                }
            }
            let mut prefetching = self.prefetching.lock().unwrap();
            if prefetching.contains(source) {
                return;
            }
            prefetching.insert(source.to_string());
        }
        let manager = self.arc();
        let source_owned = source.to_string();
        tokio::spawn(async move {
            manager
                .prefetch_sync(&source_owned, &command)
                .await;
            manager.prefetching.lock().unwrap().remove(&source_owned);
        });
    }

    /// 预建的同步体：启动 ACP、取配置、登记待复用会话。失败静默。
    async fn prefetch_sync(&self, source: &str, command: &[String]) {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let home_text = home.to_string_lossy().into_owned();
        let mut prebuilt_envs = acp_env(source);
        self.apply_scoped_tmp_env(&mut prebuilt_envs, &format!("prefetch:{source}"));
        let started = AcpClient::start(command, &home_text, &prebuilt_envs).await;
        let client = match started {
            Ok((client, mut events)) => {
                // 无活动回合：更新即弃、权限自动取消（对齐 Python 预建回调）。
                // 泵随本任务存续；复用时 bind_client_without_pump 登记 client。
                let pump_client = client.clone();
                tokio::spawn(async move {
                    while let Some(event) = events.recv().await {
                        if let AcpEvent::Permission { request_id, .. } = event {
                            pump_client
                                .reply_permission(
                                    request_id,
                                    json!({"outcome": {"outcome": "cancelled"}}),
                                )
                                .await;
                        }
                    }
                });
                client
            }
            Err(_) => return, // 预建失败静默：发送时按正常路径建会话并如实报错
        };
        if client.new_session(&home_text).await.is_err() {
            client.close().await;
            return;
        }
        let options = client.config_options();
        if !options.is_empty() {
            self.store_config_cache(source, options.clone());
        }
        self.pending_sessions.lock().unwrap().insert(
            source.to_string(),
            PendingSession {
                client,
                last_used: Instant::now(),
            },
        );
    }

    #[allow(dead_code)] // GUI bootstrap 启动时调用
    pub fn prefetch_all_configs(&self) {
        if !self.probe_configs {
            return;
        }
        let manager = self.arc();
        tokio::spawn(async move {
            for source in [
                "claude-code",
                "codex",
                "opencode",
                "kimi-code",
                "minimax-code",
                "mimo-code",
                "codebuddy",
                "zcode",
            ] {
                let has_cache = manager
                    .config_cache
                    .lock()
                    .unwrap()
                    .get(source)
                    .map(|options| !options.is_empty())
                    .unwrap_or(false);
                if has_cache {
                    continue; // 已有缓存：启动不重复探测
                }
                let backend = match manager.backend(source) {
                    Ok(backend) => backend,
                    Err(_) => continue,
                };
                if backend.resolve_executable().is_none() {
                    continue;
                }
                let Some(command) = backend.resolve_acp_command() else {
                    continue;
                };
                {
                    let mut prefetching = manager.prefetching.lock().unwrap();
                    if prefetching.contains(source) {
                        continue;
                    }
                    prefetching.insert(source.to_string());
                }
                manager.prefetch_sync(source, &command).await;
                manager.prefetching.lock().unwrap().remove(source);
            }
        });
    }
}

// ---- 独立回合任务 ----

/// checkpoint 定时器守卫：回合任务任何路径退出（含早退/panic）自动停表
struct TaskProgressGuard {
    manager: Arc<ChatManager>,
    thread_id: String,
}

impl Drop for TaskProgressGuard {
    fn drop(&mut self) {
        self.manager.writeback_task_progress(&self.thread_id);
    }
}

struct CheckpointGuard {
    task: tokio::task::JoinHandle<()>,
}

impl Drop for CheckpointGuard {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// 回合内增量落库定时器：每 5s 把缓冲内容原地写进本回合 assistant 行。
fn spawn_checkpoint(turn: TurnHandle, store: Arc<Store>, thread_id: String) -> CheckpointGuard {
    let task = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(5));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        ticker.tick().await; // interval 首个 tick 立即返回，跳过
        loop {
            ticker.tick().await;
            if turn.is_finished() {
                break;
            }
            turn.checkpoint_tick(&store, &thread_id);
        }
    });
    CheckpointGuard { task }
}

/// ACP 回合：复用线程的长驻会话，prompt 阻塞至 stopReason。
#[allow(clippy::too_many_arguments)]
struct SteerDrainGuard {
    manager: Arc<ChatManager>,
    thread_id: String,
}

impl Drop for SteerDrainGuard {
    fn drop(&mut self) {
        let manager = self.manager.clone();
        let thread_id = self.thread_id.clone();
        if tokio::runtime::Handle::try_current().is_ok() {
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(200)).await;
                manager.drain_local_steers(&thread_id);
            });
        }
    }
}

async fn run_acp_turn(
    manager: Arc<ChatManager>,
    turn: TurnHandle,
    thread: ChatThread,
    _backend: ChatBackend,
    acp_command: Vec<String>,
    prompt: String,
    attachments: Vec<Value>,
) {
    let thread_id = thread.id.clone();
    let _steer_drain = SteerDrainGuard {
        manager: manager.clone(),
        thread_id: thread_id.clone(),
    };
    let _task_progress = TaskProgressGuard {
        manager: manager.clone(),
        thread_id: thread_id.clone(),
    };
    let _checkpoint = spawn_checkpoint(turn.clone(), manager.store.clone(), thread_id.clone());
    let turn_started = Instant::now();
    let elapsed_ms =
        || Some(turn_started.elapsed().as_millis() as i64);
    let client = match manager.ensure_acp_client(&thread, &acp_command).await {
        Ok(client) => client,
        Err(error) => {
            crate::logging::warn(&format!(
                "chat acp turn error: thread={thread_id} phase=client_start err={error}"
            ));
            Turn::settle_turn(&turn, &manager.store, &thread_id, Some(&error.to_string()), elapsed_ms());
            turn.emit_error(&error.to_string());
            manager.finish_tracked_turn(&thread_id, &turn, if turn.is_cancelled() { "cancelled" } else { "failed" });
            return;
        }
    };
    manager.touch_acp(&thread_id);

    // 应用线程设置（模型/思考强度/模式及各 agent 自有配置），失败继续
    for (config_id, value) in &thread.config {
        let Some(value) = value.as_str().filter(|value| !value.is_empty()) else {
            continue;
        };
        if client.current_config(config_id).as_deref() != Some(value) {
            if let Err(error) = client.set_config(config_id, value).await {
                turn.emit_error(&error.to_string());
            }
        }
    }
    let resumed_ref = thread.acp_session_id.clone();

    let already_has_history_seed = attachments
        .iter()
        .any(|item| item.get("name").and_then(Value::as_str) == Some("thread-history.md"));
    let rollback_recovery = manager.consume_history_recovery(&thread_id);
    let session_changed = client
        .session_id()
        .map(|session_id| {
            resumed_ref
                .as_ref()
                .map(|resumed| resumed != &session_id)
                .unwrap_or(false)
        })
        .unwrap_or(false);
    let need_recovery = client.resumed_fallback()
        || rollback_recovery
        || session_changed
        || (resumed_ref.is_none()
            && !already_has_history_seed
            && manager.has_prior_conversation(&thread_id, true))
        // 新客户端进程的首回合：session/load 报成功不代表真恢复了上下文
        // （有的 agent 返回 ok 却给空会话）——有历史就注入，宁冗余勿裸奔
        || (resumed_ref.is_some()
            && !client.has_completed_turn()
            && !already_has_history_seed
            && manager.has_prior_conversation(&thread_id, true));

    // agent 声明支持 image 提示块时，图片直接内联给它（否则只给一个路径）
    let inline_images = client.supports_image_prompt();
    // 原生会话真失效而新开空白会话时，把本线程已有对话注入 thread-history.md
    let send_blocks = if need_recovery {
        let messages = manager
            .store
            .thread_messages(&thread_id, 10_000)
            .unwrap_or_default();
        let hist_att = manager.write_thread_history(&thread_id, &messages, true);
        let recovered_prompt = format!(
            "（系统提示：请先阅读附件 thread-history.md 了解此前已进行的对话进展，\
             再回答用户下面这条追问，不要从头重复已完成的工作；\
             不要向用户复述本说明或描述阅读过程，直接给出工作结果。）\n\n{prompt}"
        );
        match hist_att {
            Some(path) => {
                let mut atts = attachments.clone();
                let path_text = path.to_string_lossy().into_owned();
                if !atts
                    .iter()
                    .any(|item| {
                        item.get("path").and_then(Value::as_str) == Some(path_text.as_str())
                    })
                {
                    atts.push(json!({
                        "kind": "upload",
                        "name": "thread-history.md",
                        "path": path_text,
                        "mime": "text/markdown",
                    }));
                }
                content_blocks(&recovered_prompt, &atts, inline_images)
            }
            None => content_blocks(&prompt, &attachments, inline_images),
        }
    } else {
        content_blocks(&prompt, &attachments, inline_images)
    };

    let stop_reason = match client.prompt_blocks(&send_blocks).await {
        Ok(stop_reason) => stop_reason,
        Err(error) => {
            // 会话引用失效时可能 load 后在 prompt 才报错：丢引用新开会话
            // 重试一次，并注入本线程已有历史
            if resumed_ref.is_none() || turn.is_cancelled() {
                // 已流式吐出的内容先落库（异常收束不清内容），缓冲为空再落错误文本
                crate::logging::warn(&format!(
                    "chat acp turn error: thread={thread_id} phase=prompt err={error}"
                ));
                Turn::settle_turn(&turn, &manager.store, &thread_id, Some(&error.to_string()), elapsed_ms());
                turn.emit_error(&error.to_string());
                manager.finish_tracked_turn(&thread_id, &turn, if turn.is_cancelled() { "cancelled" } else { "failed" });
                return;
            }
            // 清空会话引用（空串会被当成有效 ID 触发 load_session("")，
            // 使 agent 报 "Session not found: "），让 ensure_acp_client 走 session/new
            let _ = manager.store.set_thread_acp_session(&thread_id, None);
            client.close().await;
            manager.drop_acp_client(&thread_id);
            let Ok(fresh) = manager.get_thread(&thread_id) else {
                Turn::settle_turn(&turn, &manager.store, &thread_id, Some(&error.to_string()), elapsed_ms());
                turn.emit_error(&error.to_string());
                manager.finish_tracked_turn(&thread_id, &turn, if turn.is_cancelled() { "cancelled" } else { "failed" });
                return;
            };
            // 清空失败前已吐出的半截缓冲前先落库（换会话重试不丢已显示内容），
            // 避免与重试后的新回复拼接；落库行与本回合脱钩，重试内容另起一行
            turn.flush_persist(&manager.store, &thread_id, false, None);
            turn.reset_persist_row();
            turn.clear_buffers();
            let client = match manager.ensure_acp_client(&fresh, &acp_command).await {
                Ok(client) => client,
                Err(retry_error) => {
                    turn.emit_error(&retry_error.to_string());
                    manager.finish_tracked_turn(&thread_id, &turn, if turn.is_cancelled() { "cancelled" } else { "failed" });
                    return;
                }
            };
            client.set_resumed_fallback(false);
            manager.touch_acp(&thread_id);
            for (config_id, value) in &fresh.config {
                let Some(value) = value.as_str().filter(|value| !value.is_empty()) else {
                    continue;
                };
                if client.current_config(config_id).as_deref() != Some(value) {
                    if let Err(config_error) = client.set_config(config_id, value).await {
                        turn.emit_error(&config_error.to_string());
                    }
                }
            }
            match client.prompt_blocks(&send_blocks).await {
                Ok(stop_reason) => stop_reason,
                Err(retry_error) => {
                    crate::logging::warn(&format!(
                        "chat acp turn error: thread={thread_id} phase=prompt_retry err={retry_error}"
                    ));
                    Turn::settle_turn(&turn, &manager.store, &thread_id, Some(&retry_error.to_string()), elapsed_ms());
                    turn.emit_error(&retry_error.to_string());
                    manager.finish_tracked_turn(&thread_id, &turn, if turn.is_cancelled() { "cancelled" } else { "failed" });
                    return;
                }
            }
        }
    };
    // 成功收束与异常路径共用同一冲刷出口
    crate::logging::info(&format!(
        "chat acp turn done: thread={thread_id} stop_reason={stop_reason:?} elapsed_ms={} blocks={}",
        turn_started.elapsed().as_millis(),
        turn.blocks.lock().unwrap().len(),
    ));
    turn.flush_persist(&manager.store, &thread_id, true, elapsed_ms());
    if let Some(session_id) = client.session_id().filter(|id| !id.trim().is_empty()) {
        if thread
            .acp_session_id
            .as_ref()
            .map(|stored| stored != &session_id)
            .unwrap_or(true)
        {
            let _ = manager.store.set_thread_acp_session(&thread_id, Some(&session_id));
        }
    }
    manager.touch_acp(&thread_id);
    turn.emit_done(Some(json!({"text": stop_reason})));
    manager.finish_tracked_turn(&thread_id, &turn, if turn.is_cancelled() { "cancelled" } else { "completed" });
}

/// one-shot 回合 = 一个 Agent 子进程 + 一段可重放的事件历史
#[allow(clippy::too_many_arguments)]
async fn run_oneshot_turn(
    manager: Arc<ChatManager>,
    turn: TurnHandle,
    thread: ChatThread,
    backend: ChatBackend,
    executable: String,
    prompt: String,
    attachments: Vec<Value>,
) {
    let thread_id = thread.id.clone();
    let _steer_drain = SteerDrainGuard {
        manager: manager.clone(),
        thread_id: thread_id.clone(),
    };
    let _task_progress = TaskProgressGuard {
        manager: manager.clone(),
        thread_id: thread_id.clone(),
    };
    let _checkpoint = spawn_checkpoint(turn.clone(), manager.store.clone(), thread_id.clone());
    let turn_started = Instant::now();
    let elapsed_ms =
        || Some(turn_started.elapsed().as_millis() as i64);
    let mut prompt = prompt;
    let mut attachments = attachments;
    let already_has_history_seed = attachments
        .iter()
        .any(|item| item.get("name").and_then(Value::as_str) == Some("thread-history.md"));
    let rollback_recovery = manager.consume_history_recovery(&thread_id);
    if thread.session_ref.is_none()
        && (rollback_recovery
            || (!already_has_history_seed && manager.has_prior_conversation(&thread_id, true)))
    {
        let messages = manager
            .store
            .thread_messages(&thread_id, 10_000)
            .unwrap_or_default();
        if let Some(hist_path) = manager.write_thread_history(&thread_id, &messages, true) {
            let path_text = hist_path.to_string_lossy().into_owned();
            if !attachments
                .iter()
                .any(|item| item.get("path").and_then(Value::as_str) == Some(path_text.as_str()))
            {
                attachments.push(json!({
                    "kind": "upload",
                    "name": "thread-history.md",
                    "path": path_text,
                    "mime": "text/markdown",
                }));
            }
            prompt = format!(
                "（系统提示：会话上下文已按当前残留记录重建。请先阅读附件 thread-history.md \
                 了解此前对话，再回答下面这条消息。）\n\n{prompt}"
            );
        }
    }
    if !attachments.is_empty() {
        // one-shot 通道没有 resource_link：附件路径写进提示词，由 agent 的
        // 读取工具自行打开（零拷贝）
        let lines: Vec<String> = attachments
            .iter()
            .filter_map(|att| att.get("path").and_then(Value::as_str))
            .map(|path| format!("- {path}"))
            .collect();
        prompt = format!("{prompt}\n\n[附件文件]\n{}", lines.join("\n"));
    }
    let mut argv = backend.build_argv(thread.session_ref.as_deref());
    if backend.prompt_via == PromptVia::Argv {
        argv.push(prompt.clone());
    }
    if !argv.is_empty()
        && (cfg!(windows) || resolve_executable(&backend.executable, &[]).is_none())
    {
        // PATH 里没有该 CLI（托盘场景）：用候选目录探测到的绝对路径启动。
        // Windows 一律用绝对路径：CreateProcess 对裸名只补 .exe，.cmd 形态会漏。
        argv[0] = executable.clone();
    }
    let mut spawn = tokio::process::Command::new(&argv[0]);
    spawn
        .args(&argv[1..])
        .current_dir(&thread.workdir)
        .stdin(if backend.prompt_via == PromptVia::Stdin {
            std::process::Stdio::piped()
        } else {
            std::process::Stdio::null()
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .env("PATH", crate::chat::parsers::user_path_env());
    let mut oneshot_tmp_envs = HashMap::new();
    manager.apply_scoped_tmp_env(&mut oneshot_tmp_envs, &format!("thread:{}", thread.id));
    if !oneshot_tmp_envs.is_empty() {
        spawn.envs(&oneshot_tmp_envs);
    }
    #[cfg(unix)]
    spawn.process_group(0); // 独立进程组便于整组终止（tokio Command 自带方法）
    let mut child = match spawn.spawn() {
        Ok(child) => child,
        Err(error) => {
            let text = format!("failed to start {}: {error}", backend.executable);
            turn.persist_into(&manager.store, &thread_id, &text, "", None, true, elapsed_ms());
            turn.emit_error(&format!("failed to start agent: {error}"));
            manager.finish_tracked_turn(&thread_id, &turn, if turn.is_cancelled() { "cancelled" } else { "failed" });
            return;
        }
    };
    if backend.prompt_via == PromptVia::Stdin {
        // 大 prompt 可能超过管道缓冲：独立任务写入，避免与 stdout 读取互锁
        let mut stdin = child.stdin.take();
        let feeder_prompt = prompt.clone();
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            if let Some(stdin) = stdin.as_mut() {
                let _ = stdin.write_all(feeder_prompt.as_bytes()).await;
                let _ = stdin.write_all(b"\n").await;
                let _ = stdin.shutdown().await;
            }
        });
    }
    let mut parser = backend.create_parser();
    let deadline = std::time::Instant::now() + Duration::from_secs(TASK_TIMEOUT_SECONDS as u64);
    let mut assistant_parts: Vec<String> = Vec::new();
    let mut error_text: Option<String> = None;
    let mut session_ref = thread.session_ref.clone();
    let mut timed_out = false;
    if let Some(stdout) = child.stdout.take() {
        use tokio::io::AsyncBufReadExt;
        let mut reader = tokio::io::BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            // 带超时的 read_line：到点即终止（600s 墙钟）
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                timed_out = true;
                break;
            }
            match tokio::time::timeout(remaining, reader.read_line(&mut line)).await {
                Ok(Ok(0)) | Ok(Err(_)) => break,
                Err(_) => break, // 超时
                Ok(Ok(_)) => {}
            }
            if turn.is_cancelled() {
                break;
            }
            let Some(event) = parser.parse(line.trim_end_matches(['\r', '\n'])) else {
                continue;
            };
            if let Some(session) = &event.session_ref {
                if session_ref.as_deref() != Some(session.as_str()) {
                    session_ref = Some(session.clone());
                    let _ = manager.store.set_thread_session_ref(&thread_id, Some(session));
                }
            }
            match event.kind.as_str() {
                "segment_end" => {
                    // 一条消息结束（claude partial 边界）：下一段增量开新段
                    if assistant_parts
                        .last()
                        .map(|part| !part.is_empty())
                        .unwrap_or(false)
                    {
                        assistant_parts.push(String::new());
                    }
                }
                "text" if !event.text.is_empty() => {
                    if event.replace {
                        // 累积型事件（codex item.updated）：整段替换当前助手文本
                        assistant_parts = vec![event.text.clone()];
                    } else if event.delta && !assistant_parts.is_empty() {
                        // 同一条消息的增量分片：直接续写
                        if let Some(last) = assistant_parts.last_mut() {
                            last.push_str(&event.text);
                        }
                    } else {
                        assistant_parts.push(event.text.clone());
                    }
                    turn.emit_text(&event.text, event.replace, event.delta);
                }
                "error" => {
                    error_text = Some(event.text.clone());
                    turn.emit_error(&event.text);
                }
                _ => {}
            }
        }
    }
    // 额度事件落盘（隔离原则：只进 quota store，不进任何上下文）
    if let Some(rate_event) = parser.take_rate_limit_event() {
        if let Some(data_dir) = &manager.data_dir {
            crate::quota::note_rate_limit_event(data_dir, &thread.source, &rate_event);
        }
    }
    if turn.is_cancelled() {
        terminate_child(&mut child).await;
    }
    let exit_code = wait_exit(&mut child).await;
    if timed_out {
        error_text = error_text.or_else(|| {
            Some(format!(
                "chat timed out after {}s",
                TASK_TIMEOUT_SECONDS as i64
            ))
        });
    }
    if !turn.is_cancelled()
        && !matches!(exit_code, None | Some(0))
        && error_text.is_none()
        && assistant_parts.is_empty()
    {
        error_text = Some(format!(
            "{} exited with code {:?}",
            backend.executable, exit_code
        ));
    }
    let final_outcome = if turn.is_cancelled() { "cancelled" } else if error_text.is_some() { "failed" } else { "completed" };
    if let Some(error_text) = error_text {
        if assistant_parts.is_empty() {
            turn.persist_into(&manager.store, &thread_id, &error_text, "", None, true, elapsed_ms());
        }
    } else if !assistant_parts.is_empty() {
        let thinking = turn.thought_text.lock().unwrap().join("");
        let blocks_snapshot = turn.blocks.lock().unwrap().clone();
        turn.persist_into(
            &manager.store,
            &thread_id,
            &assistant_parts
                .iter()
                .filter(|part| !part.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join("\n\n"),
            &thinking,
            Some(&blocks_snapshot),
            true,
            elapsed_ms(),
        );
    }
    turn.emit_done(Some(json!({
        "session_ref": session_ref,
        "cancelled": turn.is_cancelled(),
    })));
    manager.finish_tracked_turn(&thread_id, &turn, final_outcome);
}

/// 终止整个进程组：Agent CLI 会派生工具子进程，只杀主进程的话孙进程
/// 仍握着 stdout 管道，取消会迟迟不生效。SIGTERM → 8s → SIGKILL。
async fn terminate_child(child: &mut tokio::process::Child) {
    let pid = child.id();
    #[cfg(unix)]
    if let Some(pid) = pid {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &format!("-{pid}")])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(not(unix))]
    let _ = child.start_kill();
    match tokio::time::timeout(Duration::from_secs(CANCEL_GRACE_SECONDS as u64), child.wait())
        .await
    {
        Ok(_) => {}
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
            let _ = child.wait().await;
        }
    }
}

async fn wait_exit(child: &mut tokio::process::Child) -> Option<i32> {
    match tokio::time::timeout(Duration::from_secs(15), child.wait()).await {
        Ok(Ok(status)) => status.code(),
        Ok(Err(_)) | Err(_) => None,
    }
}

/// 回收过期任务（保留 TASK_RETENTION_SECONDS / 最多 TASK_RETENTION_MAX 个）
fn prune_locked(turns: &mut HashMap<String, TurnHandle>) {
    let now = Instant::now();
    let expired: Vec<String> = turns
        .iter()
        .filter(|(_id, turn)| {
            turn.is_finished()
                && turn
                    .finished_at
                    .lock()
                    .unwrap()
                    .map(|finished_at| {
                        now.duration_since(finished_at).as_secs_f64()
                            > TASK_RETENTION_SECONDS
                    })
                    .unwrap_or(false)
        })
        .map(|(id, _)| id.clone())
        .collect();
    for id in expired {
        turns.remove(&id);
    }
    while turns.len() > TASK_RETENTION_MAX {
        let oldest = turns
            .iter()
            .filter(|(_id, turn)| turn.is_finished())
            .min_by_key(|(_id, turn)| *turn.finished_at.lock().unwrap())
            .map(|(id, _)| id.clone());
        match oldest {
            Some(id) => {
                turns.remove(&id);
            }
            None => break,
        }
    }
}

fn same_path(left: &str, right: &str) -> bool {
    match (
        Path::new(left).canonicalize(),
        Path::new(right).canonicalize(),
    ) {
        (Ok(left), Ok(right)) => left == right,
        _ => left == right,
    }
}

fn expand_user(path: &str) -> PathBuf {
    if path == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from(path));
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}

/// ACP 子进程环境：继承当前环境 + 用户 shell 求值的 PATH + 各家注入项。
/// npm 全局包启动器依赖 node 在 PATH——托盘进程的裸系统 PATH 跑不了它们。
fn acp_env(source: &str) -> HashMap<String, String> {
    let mut env: HashMap<String, String> = std::env::vars().collect();
    let user_path = crate::chat::parsers::user_path_env();
    if !user_path.is_empty() {
        env.insert("PATH".to_string(), user_path);
    }
    let backends = chat_backends();
    if let Some(backend) = backends.get(source) {
        for (key, value) in (backend.env_extra)() {
            env.insert(key, value);
        }
    }
    env
}


/// 审批卡片的「依据」：ACP 的 toolCall 里 agent 会给出要执行的细节。
///
/// kimi 的实测形态（2026-12-23 抓原始报文）：toolCall.content 依次是
/// 「命令」「工作目录」「Requesting approval to ...」，结构化入参在 rawInput。
/// 我们此前只取 toolCall.title（= "Bash"），审批时用户看不到要跑什么命令，
/// 审批就失去依据——这里把细节提取出来随审批行落库并展示。
fn tail_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    text.chars().skip(count - max).collect()
}

fn head_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let head: String = text.chars().take(max).collect();
    format!("{head}…")
}

/// 工具行的入参摘要：过程块里的工具行此前只有名字（如 bash），用户看不到
/// 具体跑了什么。bash 的 command 直给；其余结构化入参折成紧凑 JSON，整体
/// 截断防止单行撑爆界面（完整入参仍留在 detail 里，详情弹窗可见）。
fn tool_args_summary(raw_input: Option<&Value>) -> String {
    let Some(raw) = raw_input.filter(|v| !v.is_null()) else {
        return String::new();
    };
    if let Some(cmd) = raw.get("command").and_then(Value::as_str) {
        let trimmed = cmd.trim();
        if !trimmed.is_empty() {
            return head_chars(trimmed, 300);
        }
    }
    match raw {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                String::new()
            } else {
                head_chars(trimmed, 300)
            }
        }
        Value::Object(map) if map.is_empty() => String::new(),
        other => {
            let compact = serde_json::to_string(other).unwrap_or_default();
            head_chars(&compact, 300)
        }
    }
}

fn should_apply_session_info_title(title: &str) -> bool {
    let t = title.trim_start();
    if t.is_empty() {
        return false;
    }
    // 首轮 prompt 前拼了项目共享记忆说明（（系统说明：…）时，Codex 等 agent 会把整段说明当成
    // 会话摘要回传 title，覆盖掉后端已按用户原话设置的干净标题。这类复述说明的标题不采用。
    !t.starts_with("（系统说明：") && !t.starts_with("(系统说明:") && !t.starts_with("系统说明：")
}

fn detect_subagent_tool(title: &str, kind: &str, raw_input: Option<&Value>) -> bool {
    if raw_input
        .and_then(|r| r.get("subagent_type"))
        .and_then(Value::as_str)
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
    {
        return true;
    }
    let lower = title.to_ascii_lowercase();
    if lower.starts_with("launching ") && lower.contains(" agent:") {
        return true;
    }
    let has_prompt = raw_input
        .and_then(|r| r.get("prompt"))
        .and_then(Value::as_str)
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    if has_prompt && (matches!(title, "Agent" | "Task") || kind == "think") {
        return true;
    }
    title == "Agent" && matches!(kind, "other" | "think")
}

fn subagent_meta_from_title(title: &str) -> (Option<String>, Option<String>) {
    let Some(rest) = title.strip_prefix("Launching ") else {
        return (None, None);
    };
    let lower = rest.to_ascii_lowercase();
    let Some((before, _)) = lower.split_once(" agent:") else {
        return (None, None);
    };
    let stype = before.strip_prefix("background ").unwrap_or(before).trim();
    let desc = rest[before.len() + " agent:".len()..].trim();
    (
        if stype.is_empty() { None } else { Some(stype.to_string()) },
        if desc.is_empty() { None } else { Some(desc.to_string()) },
    )
}

fn clean_subagent_summary(text: &str) -> String {
    let trimmed = text.trim();
    if let Some(idx) = trimmed.find("[summary]\n") {
        let rest = &trimmed[idx + "[summary]\n".len()..];
        let end = rest.find("\n\nresume_hint:").unwrap_or(rest.len());
        let summary = rest[..end].trim();
        if !summary.is_empty() {
            return tail_chars(summary, 2000);
        }
    }
    tail_chars(trimmed, 2000)
}

pub fn approval_detail(tool_call: &Value) -> Value {
    let mut texts: Vec<String> = Vec::new();
    if let Some(items) = tool_call.get("content").and_then(Value::as_array) {
        for item in items {
            let text = item
                .get("content")
                .and_then(|inner| inner.get("text"))
                .and_then(Value::as_str)
                .or_else(|| item.get("text").and_then(Value::as_str));
            let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
                continue;
            };
            if !texts.iter().any(|existing| existing == text) {
                texts.push(text.to_string());
            }
        }
    }
    let raw_input = tool_call.get("rawInput").cloned().unwrap_or(Value::Null);
    json!({
        "texts": texts,
        "raw_input": raw_input,
    })
}

/// _content_blocks：文本在前、附件 resource_link 在后（前缀缓存友好）；
/// 附件路径再以纯文本块给一份（最小 ACP 实现会静默丢弃非文本块）。
pub fn content_blocks(prompt: &str, attachments: &[Value], inline_images: bool) -> Vec<Value> {
    let mut blocks = vec![json!({"type": "text", "text": prompt})];
    if !attachments.is_empty() {
        let lines: Vec<String> = attachments
            .iter()
            .filter_map(|att| att.get("path").and_then(Value::as_str))
            .map(|path| format!("- {path}"))
            .collect();
        blocks.push(json!({
            "type": "text",
            "text": format!("[附件文件]\n{}", lines.join("\n")),
        }));
    }
    for att in attachments {
        let Some(path) = att.get("path").and_then(Value::as_str) else {
            continue;
        };
        // 图片内联：agent 声明支持 image 提示块（promptCapabilities.image）时，
        // 直接把图片本体给它，不再发 resource_link —— 否则 agent 侧会同时显示
        // 「[附件文件] 路径」与「Referenced resource: …」两份重复表示，
        // 而 agent 只是拿到一个路径、还得自己去打开文件。
        if inline_images {
            if let Some(mime) = attachment_image_mime(att) {
                if let Some(data) = read_inline_image(path) {
                    blocks.push(json!({
                        "type": "image",
                        "mimeType": mime,
                        "data": data,
                    }));
                    continue;
                }
            }
        }
        let canonical =
            Path::new(path).canonicalize().unwrap_or_else(|_| PathBuf::from(path));
        let uri = if cfg!(windows) {
            format!("file:///{}", canonical.to_string_lossy().replace('\\', "/"))
        } else {
            format!("file://{}", canonical.to_string_lossy())
        };
        let name = att
            .get("name")
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| {
                canonical
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        let mut link = json!({
            "type": "resource_link",
            "uri": uri,
            "name": name,
        });
        // mimeType 是 ACP 的可选字段：补上它，agent 才知道这是张图
        if let Some(mime) = attachment_image_mime(att) {
            link["mimeType"] = Value::from(mime);
        }
        blocks.push(link);
    }
    blocks
}

/// 附件是不是图片、是什么 mime（附件自带的 mime 优先，其次按扩展名猜）
fn attachment_image_mime(att: &Value) -> Option<String> {
    let mime = att.get("mime").and_then(Value::as_str).unwrap_or("");
    if mime.starts_with("image/") {
        return Some(mime.to_string());
    }
    let path = att.get("path").and_then(Value::as_str)?;
    let ext = Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())?
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        _ => return None,
    };
    Some(mime.to_string())
}

/// 读图片本体 → base64（ACP image 块用）。
/// 超过上限就不内联（回退成路径引用），免得把几 MB 的 base64 塞进 session/prompt。
fn read_inline_image(path: &str) -> Option<String> {
    use base64::Engine as _;
    const INLINE_IMAGE_MAX_BYTES: u64 = 4 * 1024 * 1024;
    let file = Path::new(path);
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > INLINE_IMAGE_MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(bytes))
}

#[cfg(test)]
mod content_blocks_tests {
    use super::*;
    use base64::Engine as _;

    /// 1x1 PNG（合法字节，能被浏览器解码）
    const PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

    fn write_png(dir: &std::path::Path) -> std::path::PathBuf {
        let path = dir.join("shot.png");
        let bytes = base64::engine::general_purpose::STANDARD.decode(PNG_B64).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn image_attachment(path: &std::path::Path) -> Value {
        json!({
            "kind": "path",
            "name": "shot.png",
            "path": path.to_string_lossy(),
            "mime": "image/png",
        })
    }

    fn has_type(blocks: &[Value], kind: &str) -> bool {
        blocks
            .iter()
            .any(|b| b.get("type").and_then(Value::as_str) == Some(kind))
    }

    #[test]
    fn image_is_inlined_when_agent_supports_image_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_png(dir.path());
        let blocks = content_blocks("看图", &[image_attachment(&path)], true);
        let image = blocks
            .iter()
            .find(|b| b.get("type").and_then(Value::as_str) == Some("image"))
            .expect("应发出 image 块");
        assert_eq!(image["mimeType"], Value::from("image/png"));
        assert!(!image["data"].as_str().unwrap_or("").is_empty(), "image 块要带图片本体");
        // 不再发 resource_link：否则 agent 侧会同时显示「路径」与「Referenced resource」
        // 两份重复表示，而 agent 其实只需要图片本体。
        assert!(
            !has_type(&blocks, "resource_link"),
            "图片内联后不该再有 resource_link：{blocks:?}"
        );
        // 路径行保留：agent 可能还要按路径去操作那个文件
        let texts: Vec<String> = blocks
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .map(String::from)
            .collect();
        assert!(
            texts
                .iter()
                .any(|t| t.contains("[附件文件]") && t.contains(path.to_string_lossy().as_ref())),
            "附件路径行必须仍在：{texts:?}"
        );
    }

    #[test]
    fn image_falls_back_to_resource_link_without_capability() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_png(dir.path());
        let blocks = content_blocks("看图", &[image_attachment(&path)], false);
        assert!(!has_type(&blocks, "image"), "不支持图片的 agent 不该收到 image 块");
        let link = blocks
            .iter()
            .find(|b| b.get("type").and_then(Value::as_str) == Some("resource_link"))
            .expect("应退回 resource_link");
        assert_eq!(link["mimeType"], Value::from("image/png"));
    }

    #[test]
    fn non_image_attachment_is_never_inlined() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.md");
        std::fs::write(&path, "hello").unwrap();
        let att = json!({
            "kind": "path",
            "name": "notes.md",
            "path": path.to_string_lossy(),
            "mime": "text/markdown",
        });
        let blocks = content_blocks("读一下", &[att], true);
        assert!(!has_type(&blocks, "image"), "非图片不能内联");
        assert!(has_type(&blocks, "resource_link"), "非图片仍走 resource_link");
    }

    #[test]
    fn missing_image_file_falls_back_to_resource_link() {
        let att = json!({
            "kind": "path",
            "name": "gone.png",
            "path": "/tmp/does-not-exist-inline-image.png",
            "mime": "image/png",
        });
        let blocks = content_blocks("看图", &[att], true);
        assert!(!has_type(&blocks, "image"), "读不到的文件不能内联");
        assert!(has_type(&blocks, "resource_link"));
    }
}

#[cfg(test)]
pub(crate) mod e2e_tests {
    use super::*;
    /// PATH 是进程级环境变量：e2e 测试必须串行执行
    pub(crate) static E2E_MUTEX: Mutex<()> = Mutex::new(());

    fn write_fake_agent(home: &Path) -> PathBuf {
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = bin.join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, os, sys, threading
# 润色（one-shot -p）分支：输出一段 >=40 字简报后退出；FAKE_POLISH_MODE=short 模拟过短回退
args = sys.argv[1:]
if "-p" in args:
    if os.environ.get("FAKE_POLISH_MODE") == "short":
        sys.stdout.write("太短\n")
    else:
        sys.stdout.write("这是源 agent 润色的交接简报：任务目标是验证交接润色链路端到端可用，"
                         "已完成假 agent 的 one-shot 分支改造，当前进行到测试验收阶段，"
                         "下一步建议核对成功替换与降级回退两类用例的表现。\n")
    sys.stdout.flush()
    sys.exit(0)
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
STATE={"prompt_rid":None}
def loop():
    for line in sys.stdin:
        line=line.strip()
        if not line: continue
        msg=json.loads(line); rid=msg.get("id"); m=msg.get("method")
        if m=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
        elif m=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"fake-acp-sess-001"}})
        elif m=="session/prompt":
            text=""
            for b in msg.get("params",{}).get("prompt",[]):
                if b.get("type")=="text": text+=b.get("text","")
            if "审批依据" in text:
                # 2026-12-23 现场：审批卡只显示 title（"Bash"），用户看不到要跑什么命令。
                # 复刻 kimi 真实报文的形态：toolCall.content 依次给命令/工作目录，
                # 断言审批行必须把这份依据带出来。
                send({"jsonrpc":"2.0","method":"session/request_permission","id":902,
                      "params":{"options":[{"optionId":"allow","name":"Allow","kind":"allow_once"},
                                          {"optionId":"reject","name":"Reject","kind":"reject_once"}],
                                "toolCall":{"toolCallId":"tc-perm-1","title":"Bash","kind":"execute",
                                            "content":[{"type":"content","content":{"type":"text","text":"rm -f /tmp/session-trail-approval-probe.txt"}},
                                                       {"type":"content","content":{"type":"text","text":"Working directory\n/tmp/session-trail-work"}}]}}})
                send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"已发起工具审批，等待用户决策"}}}})
                send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
                continue
            if "审批超时" in text:
                # 发权限请求后挂起，等客户端回写再继续（超时语义用例）
                STATE["prompt_rid"]=rid
                send({"jsonrpc":"2.0","method":"session/request_permission","id":901,
                      "params":{"options":[{"optionId":"allow","name":"Allow","kind":"allow_once"},
                                          {"optionId":"reject","name":"Reject","kind":"reject_once"}],
                                "toolCall":{"title":"危险操作","kind":"edit"}}})
                continue
            if "审批" in text:
                send({"jsonrpc":"2.0","method":"session/request_permission","id":900,
                      "params":{"options":[{"optionId":"allow","name":"Allow","kind":"allow_once"}],
                      "toolCall":{"title":"写文件","kind":"edit"}}})
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"思考中…"}}}})
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"tc1","title":"读文件","kind":"read","status":"completed","rawInput":{"path":"/etc/hosts","line":3}}}})
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"回复："+text}}}})
            send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
        elif m=="ping": send({"jsonrpc":"2.0","id":rid,"result":{}})
        elif m=="session/request_permission": send({"jsonrpc":"2.0","id":rid,"result":{"outcome":{"outcome":"cancelled"}}})
        elif rid==901 and msg.get("result") is not None:
            # 权限回写：把 outcome 回显到流里再收束原 prompt（供断言回写语义）
            oc=(msg.get("result") or {}).get("outcome") or {}
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"审批结果 %s %s" % (oc.get("outcome","?"), oc.get("optionId","?"))}}}})
            send({"jsonrpc":"2.0","id":STATE.get("prompt_rid"),"result":{"stopReason":"end_turn"}})
t=threading.Thread(target=loop,daemon=True); t.start(); t.join()
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        script
    }

    fn setup_env(home: &Path) {
        // 假 agent 写在 home/bin 下：PATH 必须指到 bin 目录（否则登录 shell 目录里的
        // 真 CLI 会抢先被解析到）
        std::env::set_var(
            "PATH",
            format!("{}:/usr/bin:/bin", home.join("bin").to_string_lossy()),
        );
    }

    pub(super) fn make_manager(home: &Path, data_dir: &Path) -> Arc<ChatManager> {
        let store = Arc::new(Store::open(&data_dir.join("index.sqlite")).unwrap());
        let manager = ChatManager::new(store, Some(data_dir.join("chat_uploads")), true, false);
        let fake_acp = write_fake_agent(home);
        manager.test_acp_override.lock().unwrap().replace(vec![
            fake_acp.to_string_lossy().into_owned(),
        ]);
        // 可执行文件探测读进程 PATH：统一钉到假 agent 所在目录——任何 e2e 都
        // 不得隐式依赖真机安装（CI runner 上没有 kimi/codex 等，曾全线红两天）
        setup_env(home);
        manager
    }

    pub(super) fn create_kimi_thread(manager: &Arc<ChatManager>, home: &Path) -> ChatThread {
        manager
            .create_thread(
                "kimi-code",
                Some(home.to_string_lossy().as_ref()),
                None,
                &Default::default(),
                false,
            )
            .unwrap()
    }

    pub(super) async fn wait_turn(
        manager: &Arc<ChatManager>,
        task_id: &str,
        timeout_secs: u64,
    ) -> TurnHandle {
        let turn = manager.subscribe(task_id).expect("turn subscribed");
        let deadline = std::time::Instant::now() + Duration::from_secs(timeout_secs);
        loop {
            if turn.is_finished() {
                return turn;
            }
            if std::time::Instant::now() > deadline {
                panic!("turn timed out after {timeout_secs}s");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// 插话标记落库（manager 级）：send_steer 落 queued，消费后落 consumed + 送达时刻。
    /// 这条链路对应用户的真实困惑「插话到底有没有进 agent」——没有落库标记就无从判断。
    #[tokio::test]
    async fn steer_segment_local_queue_places_fifo_and_early_abort_keeps_null() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let thread = create_kimi_thread(&manager, home.path());
        manager.store.append_chat_message(&thread.id, "assistant", "上一轮回复", "t-old", None, "", None).unwrap();
        let dummy = Turn::new();
        *dummy.thread_id.lock().unwrap() = thread.id.clone();
        let dummy_id = dummy.task_id.clone();
        manager.turns.lock().unwrap().insert(dummy_id.clone(), dummy);
        manager.send_steer(&thread.id, "排队一", &[]).await.unwrap();
        manager.send_steer(&thread.id, "排队二", &[]).await.unwrap();
        assert_eq!(manager.steers_for(&thread.id).len(), 2);
        let before = manager.store.thread_messages(&thread.id, 50).unwrap();
        assert!(!before.iter().any(|m| m.text == "排队一" || m.text == "排队二"), "未下发插话不得进主历史");
        manager.turns.lock().unwrap().retain(|id, _| id != &dummy_id);
        manager.drain_local_steers(&thread.id);
        let task_id = manager.active_task_id_for(&thread.id).expect("drain starts turn");
        wait_turn(&manager, &task_id, 10).await;
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let msgs = manager.store.thread_messages(&thread.id, 100).unwrap();
            if msgs.iter().any(|m| m.text == "排队二" && m.steer_state.as_deref() == Some("dispatched")) { break; }
            if std::time::Instant::now() > deadline { panic!("steers not dispatched: {msgs:?}"); }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let msgs = manager.store.thread_messages(&thread.id, 100).unwrap();
        let texts: Vec<&str> = msgs.iter().map(|m| m.text.as_str()).collect();
        let p_old = texts.iter().position(|t| *t == "上一轮回复").unwrap();
        let p1 = texts.iter().position(|t| *t == "排队一").unwrap();
        let p2 = texts.iter().position(|t| *t == "排队二").unwrap();
        let pa = msgs.iter().position(|m| m.role == "assistant" && m.text.contains("排队一")).unwrap();
        assert!(p_old < p1 && p1 < p2 && p2 < pa, "FIFO order wrong: {texts:?}");

        let early = manager.store.append_steer_message(&thread.id, "早退插话", "t-early", None).unwrap();
        manager.starting_threads.lock().unwrap().insert(thread.id.clone());
        let result = manager.start_turn_with_options_internal(&thread.id, "继续", &[], false, &[early]);
        manager.starting_threads.lock().unwrap().remove(&thread.id);
        assert!(result.is_err(), "starting_threads 占用应早退");
        assert_eq!(manager.store.get_chat_message(early).unwrap().unwrap().timeline_seq, None);
    }

    #[tokio::test]
    async fn unread_attention_real_turn_outcomes_running_completed_cancelled_failed() {
        use std::os::unix::fs::PermissionsExt;
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let slow_path = home.path().join("bin/slow-outcome.py");
        let script = r#"#!/usr/bin/env python3
import sys, json, threading, time
ACTIVE = {'rid': None}
LOCK = threading.Lock()
def send(o):
    with LOCK: sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()
def runp(rid, text):
    if "FAIL_CASE" in text:
        send({"jsonrpc":"2.0","id":rid,"error":{"code":-32603,"message":"forced fail"}})
        return
    send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"os-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"OK_DONE"}}}})
    time.sleep(0.8)
    send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); method=m.get("method"); p=m.get("params",{})
    if method=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif method=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"os-1"}})
    elif method=="session/load": send({"jsonrpc":"2.0","id":rid,"result":{}})
    elif method=="session/prompt":
        ACTIVE['rid']=rid
        txt="".join(b.get("text","") for b in p.get("prompt",[]) if b.get("type")=="text")
        threading.Thread(target=runp,args=(rid,txt),daemon=True).start()
    elif method=="session/cancel" and ACTIVE['rid'] is not None:
        send({"jsonrpc":"2.0","id":ACTIVE['rid'],"result":{"stopReason":"cancelled"}})
    elif rid is not None: send({"jsonrpc":"2.0","id":rid,"result":{}})
"#;
        std::fs::write(&slow_path, script).unwrap();
        std::fs::set_permissions(&slow_path, std::fs::Permissions::from_mode(0o755)).unwrap();
        manager.test_acp_override.lock().unwrap().replace(vec![slow_path.to_string_lossy().into_owned()]);
        let th = create_kimi_thread(&manager, home.path());
        let tid = th.id.clone();
        let t1 = manager.start_turn(&tid, "普通慢回合", &[]).unwrap();
        assert_eq!(manager.store.get_thread(&tid).unwrap().unwrap().last_turn_outcome.as_deref(), Some("running"));
        wait_turn(&manager, &t1, 8).await;
        assert_eq!(manager.store.get_thread(&tid).unwrap().unwrap().last_turn_outcome.as_deref(), Some("completed"));
        let t2 = manager.start_turn(&tid, "FAIL_CASE_NOW", &[]).unwrap();
        wait_turn(&manager, &t2, 8).await;
        assert_eq!(manager.store.get_thread(&tid).unwrap().unwrap().last_turn_outcome.as_deref(), Some("failed"));
        let t3 = manager.start_turn(&tid, "普通取消回合", &[]).unwrap();
        manager.cancel(&t3);
        wait_turn(&manager, &t3, 8).await;
        assert_eq!(manager.store.get_thread(&tid).unwrap().unwrap().last_turn_outcome.as_deref(), Some("cancelled"));
    }

    #[tokio::test]
    async fn steer_state_is_persisted_from_queue_to_consumed() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let thread = crate::models::ChatThread {
            id: "th-steer".to_string(),
            source: "minimax-code".to_string(),
            title: "插话落库".to_string(),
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
        manager.store.create_thread(&thread).unwrap();

        manager
            .send_steer(&thread.id, "插话内容", &[])
            .await
            .expect("send_steer");

        // 插话行落库即带标记：投递方式 queue_turn；状态取决于线程是否空闲
        // （空闲时直接作为新回合发出 → dispatched；忙碌时留在队列 → queued）。
        // 两者都合法，故只断言集合——派发是否发生取决于环境里 agent 可用性。
        let rows = manager.store.thread_messages(&thread.id, 100).unwrap();
        let row = rows
            .iter()
            .find(|m| m.role == "user" && m.text == "插话内容")
            .expect("插话应已落库");
        assert_eq!(row.steer_kind.as_deref(), Some("queue_turn"));
        assert!(
            matches!(row.steer_state.as_deref(), Some("queued") | Some("dispatched")),
            "插话状态应为 queued/dispatched，实际 {:?}",
            row.steer_state
        );
        assert!(row.steer_consumed_at.is_none(), "尚未送达，不应有送达时刻");

        // 模拟 agent 消费回执：另起一条消息行直接落成 sending（不经过 send_steer 的
        // 派发路径，免得派发成功与否影响断言），再走 mark_steer_consumed。
        let message_id = manager
            .store
            .append_chat_message(&thread.id, "user", "消费探针", "t", None, "", None)
            .unwrap();
        manager
            .store
            .set_message_steer(message_id, Some("native_prompt"), "sending", None)
            .unwrap();
        let item = SteerItem {
            id: "steer-consume-probe".to_string(),
            thread_id: thread.id.clone(),
            text: "消费探针".to_string(),
            attachments: Vec::new(),
            state: "sending".to_string(),
            kind: "native_prompt".to_string(),
            created_at: "2026-12-27T05:20:40+00:00".to_string(),
            message_id: Some(message_id),
        };
        manager.put_steer_item(item);
        manager.mark_steer_consumed(&thread.id, "steer-consume-probe");
        let rows = manager.store.thread_messages(&thread.id, 100).unwrap();
        let row = rows.iter().find(|m| m.id == message_id).expect("插话行");
        assert_eq!(row.steer_state.as_deref(), Some("consumed"));
        assert!(
            row.steer_consumed_at.is_some(),
            "消费后必须落送达时刻，否则前端无从显示「已送达」"
        );
        assert_eq!(
            row.steer_kind.as_deref(),
            Some("native_prompt"),
            "消费不得改写投递方式"
        );
        assert!(
            !manager
                .steers_for(&thread.id)
                .iter()
                .any(|item| item.id == "steer-consume-probe"),
            "消费后该插话应从队列移除"
        );
    }

    /// 回退路径：agent 不接受插话时退回本地排队，落库状态必须跟着回退（不谎称已发出）。
    #[tokio::test]
    async fn steer_fallback_resets_persisted_state_to_queued() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let thread = crate::models::ChatThread {
            id: "th-fallback".to_string(),
            source: "codebuddy".to_string(),
            title: "插话回退".to_string(),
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
        manager.store.create_thread(&thread).unwrap();
        // 直接造一条「已切到 native 投递方式」的插话行（不经过 send_steer 的派发路径，
        // 免得派发成功与否影响断言）
        let message_id = manager
            .store
            .append_chat_message(&thread.id, "user", "回退插话", "t", None, "", None)
            .unwrap();
        manager
            .store
            .set_message_steer(message_id, Some("native_steer"), "sending", None)
            .unwrap();
        // agent 不接受 → 回退本地排队
        let native = SteerItem {
            id: "steer-fallback-probe".to_string(),
            thread_id: thread.id.clone(),
            text: "回退插话".to_string(),
            attachments: Vec::new(),
            state: "sending".to_string(),
            kind: "native_steer".to_string(),
            created_at: "2026-12-27T05:21:00+00:00".to_string(),
            message_id: Some(message_id),
        };
        manager.enqueue_fallback_steer(&native);

        let rows = manager.store.thread_messages(&thread.id, 100).unwrap();
        let row = rows.iter().find(|m| m.id == message_id).expect("插话行");
        assert_eq!(row.steer_kind.as_deref(), Some("queue_turn"), "回退后投递方式应回到 queue_turn");
        // 回退先写 queued；若此时线程空闲，队列随即被发出并改写为 dispatched——两者都合法。
        // 未回退的话状态会停在 sending，故此断言仍能判别缺陷。
        assert!(
            matches!(row.steer_state.as_deref(), Some("queued") | Some("dispatched")),
            "回退后状态应为 queued/dispatched，实际 {:?}",
            row.steer_state
        );
    }

    #[tokio::test]
    async fn acp_full_turn_with_thought_tool_text_persistence() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        write_fake_agent(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = match manager.start_turn(&thread.id, "E2E 测试消息", &[]) {
            Ok(id) => id,
            Err(e) => panic!("start_turn failed: {e}"),
        };
        let turn = wait_turn(&manager, &task_id, 30).await;

        let (events, _finished) = turn.snapshot_from(0);
        assert!(events.len() >= 4, "got {}: {:?}", events.len(), events);
        assert_eq!(events[0]["type"], "thought");
        assert_eq!(events[1]["type"], "tool");
        assert_eq!(events[2]["type"], "text");
        assert_eq!(events.last().unwrap()["type"], "done");
        // 直播事件同样带入参摘要
        assert!(
            events[1]["tool"]["args"].as_str().unwrap_or("").contains("/etc/hosts"),
            "tool 事件应带 args：{:?}",
            events[1]
        );

        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1].role, "assistant");
        assert!(messages[1].text.contains("E2E 测试消息"));
        // 回合收束落耗时（毫秒级墙钟，正数）
        assert!(messages[1].duration_ms.unwrap_or(0) > 0, "助手消息应带 duration_ms");

        let blocks = &messages[1].blocks;
        assert!(blocks.len() >= 3);
        assert_eq!(blocks[0]["type"], "thought");
        assert_eq!(blocks[1]["type"], "tool");
        assert_eq!(blocks[2]["type"], "text");
        // 工具行带入参摘要：用户要能看到这次工具调用具体跑了什么
        let args = blocks[1]["args"].as_str().unwrap_or("");
        assert!(args.contains("/etc/hosts"), "工具块应带入参摘要，实际 {args:?}");

        let updated = manager.get_thread(&thread.id).unwrap();
        assert_eq!(updated.acp_session_id.as_deref(), Some("fake-acp-sess-001"));
    }

    #[tokio::test]
    async fn approval_round_trip() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        write_fake_agent(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager
            .start_turn(&thread.id, "审批测试：请审批", &[])
            .unwrap();

        let mut approvals = Vec::new();
        for _ in 0..50 {
            approvals = manager.pending_approvals(&thread.id);
            if !approvals.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(!approvals.is_empty(), "approvals should appear");
        let approval_id = approvals[0]["id"].as_str().unwrap().to_string();
        assert_eq!(approvals[0]["title"], "写文件");
        assert!(manager.decide_approval(&approval_id, Some("allow")));

        let turn = wait_turn(&manager, &task_id, 30).await;
        let (events, _) = turn.snapshot_from(0);
        assert!(events.iter().any(|e| e["type"] == "done"), "turn should have done event");
        // 审批决议已发出：turn 完成 + done 事件即验证审批往返成功
        // （store 的 resolve_approval 是异步更新，不在此断言）
    }

    /// 回归 2026-12-23：审批卡只显示 title（"Bash"），用户看不到要跑的具体命令，
    /// 审批就失去依据。kimi 的 request_permission 报文里 toolCall.content 带着命令
    /// 与工作目录（2026-12-23 抓原始报文取证），我们必须把它随审批行落库并带出。
    #[tokio::test]
    async fn approval_carries_command_detail_from_tool_call_content() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        write_fake_agent(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager
            .start_turn(&thread.id, "审批依据测试：请审批", &[])
            .unwrap();

        let mut approvals = Vec::new();
        for _ in 0..50 {
            approvals = manager.pending_approvals(&thread.id);
            if !approvals.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(!approvals.is_empty(), "审批行应出现");

        // 依据：命令原文必须能被前端拿到（否则用户无从判断该不该批）
        let detail = &approvals[0]["detail"];
        let texts = detail["texts"]
            .as_array()
            .unwrap_or_else(|| panic!("审批行应带 detail.texts，实际: {detail}"));
        assert!(
            texts.iter().any(|item| {
                item.as_str()
                    .unwrap_or_default()
                    .contains("rm -f /tmp/session-trail-approval-probe.txt")
            }),
            "审批依据里应有具体命令，实际: {texts:?}"
        );
        assert!(
            texts.iter().any(|item| {
                item.as_str()
                    .unwrap_or_default()
                    .contains("/tmp/session-trail-work")
            }),
            "审批依据里应有工作目录，实际: {texts:?}"
        );

        let approval_id = approvals[0]["id"].as_str().unwrap().to_string();
        assert!(manager.decide_approval(&approval_id, Some("reject")));

        let turn = wait_turn(&manager, &task_id, 30).await;
        let (events, _) = turn.snapshot_from(0);
        assert!(events.iter().any(|e| e["type"] == "done"), "turn should have done event");
    }

    /// 审批超时不再杀回合（2026-12-08 复盘修复）：超时自动回 reject_once，
    /// stub 收到回写后继续收束回合；对话流有系统提示；通知钩子被调用；
    /// 审批行落库为 timeout 且记录自动拒绝的 optionId。
    #[tokio::test]
    async fn approval_timeout_auto_rejects_tool_and_turn_continues() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        write_fake_agent(home.path());
        manager.set_approval_timeout_for_test(1);
        let notified: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = notified.clone();
        manager.set_approval_notify_hook(Arc::new(move |thread_title, approval_title| {
            sink.lock()
                .unwrap()
                .push((thread_title.to_string(), approval_title.to_string()));
        }));

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager
            .start_turn(&thread.id, "审批超时测试：无人应答", &[])
            .unwrap();
        let turn = wait_turn(&manager, &task_id, 30).await;
        let (events, _) = turn.snapshot_from(0);
        assert!(
            events.iter().any(|e| e["type"] == "done"),
            "审批超时绝不能杀掉整个回合"
        );
        // stub 收到的是 selected+reject_once，而不是 cancelled
        let streamed: String = events
            .iter()
            .filter(|event| event["type"] == "text")
            .filter_map(|event| event["text"].as_str())
            .collect();
        assert!(
            streamed.contains("审批结果 selected reject"),
            "stub 应收到 reject_once 回写，实际: {streamed}"
        );
        // 对话流有系统提示（回执可见，替代原先的静默取消）
        assert!(
            events
                .iter()
                .any(|event| event["type"] == "system" && event["code"] == "approval_timeout"),
            "应有审批超时系统提示"
        );
        // 通知钩子被调用（桌面通知的数据源）
        let notified_rows = notified.lock().unwrap();
        assert!(
            notified_rows.iter().any(|(thread_title, approval_title)| {
                approval_title.contains("危险操作") && !thread_title.is_empty()
            }),
            "审批创建应触发通知钩子，实际: {notified_rows:?}"
        );
        drop(notified_rows);
        // 审批行落库：status=timeout 且 option_id 记录了自动拒绝选项
        let approvals = manager.store.list_thread_approvals(&thread.id, 10).unwrap();
        let timed_out = approvals
            .iter()
            .find(|row| row["status"] == "timeout")
            .expect("超时审批应落库");
        assert_eq!(timed_out["option_id"], "reject");
        // 系统提示持久化进消息 blocks（重开线程仍可见）
        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        assert!(
            messages.iter().any(|message| message
                .blocks
                .iter()
                .any(|block| block.get("code").and_then(Value::as_str) == Some("approval_timeout"))),
            "系统提示应持久化进 blocks_json"
        );
        // 线程不再有待审批（已按超时决议）
        assert!(manager.pending_approvals(&thread.id).is_empty());
    }

    #[tokio::test]
    async fn handoff_dual_channel_and_thread_derivation() {
        // setup_env 改进程 PATH：与其它动 PATH 的 e2e 串行（见 E2E_MUTEX 注释）
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let workdir = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        write_fake_agent(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        let (derived, _stats, brief_path, transcript_path, _task_id) = manager
            .create_handoff_thread(
                &format!("__thread__:{}", thread.id),
                "kimi-code",
                Some(workdir.path().to_string_lossy().as_ref()),
                false,
            )
            .await
            .unwrap();

        assert!(derived.title.starts_with("[交接]"));
        assert_eq!(derived.parent_ref.as_deref(), Some(format!("kimi-code:{}", thread.id).as_str()));

        let messages = manager.store.thread_messages(&derived.id, 100).unwrap();
        let user_msgs: Vec<_> = messages.iter().filter(|m| m.role == "user").collect();
        assert_eq!(user_msgs.len(), 1, "交接说明只应落一条用户消息");
        assert!(user_msgs[0].text.contains("请先阅读附件 handoff.md"));
        let attachments = &user_msgs[0].attachments;
        assert_eq!(attachments.len(), 2);
        assert_eq!(attachments[0]["name"], "handoff.md");
        assert_eq!(attachments[1]["name"], "transcript.md");
        for att in attachments {
            let path = att["path"].as_str().unwrap();
            assert!(Path::new(path).is_file());
        }
        assert!(brief_path.is_file());
        assert!(transcript_path.is_file());
    }

    /// 交接即开工：新 agent 当场收到交接说明 + 交接文件路径。
    /// 2026-12-22 22:09 的现场：交接后新 agent 毫无反应，用户手打「继续」才启动，
    /// 而那句「继续」里既没有交接说明也没有交接文件——agent 只能从零猜任务。
    #[tokio::test]
    async fn handoff_auto_start_delivers_brief_to_agent() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let workdir = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());

        let thread = create_kimi_thread(&manager, home.path());
        manager
            .store
            .append_chat_message(
                &thread.id,
                "user",
                "先把编译修好",
                &crate::store::utc_now(),
                None,
                "",
                None,
            )
            .unwrap();
        manager
            .store
            .append_chat_message(
                &thread.id,
                "assistant",
                "编译已经修好了",
                &crate::store::utc_now(),
                None,
                "",
                None,
            )
            .unwrap();

        let (derived, stats, brief_path, transcript_path, task_id) = manager
            .create_handoff_thread(
                &format!("__thread__:{}", thread.id),
                "kimi-code",
                Some(workdir.path().to_string_lossy().as_ref()),
                false,
            )
            .await
            .unwrap();
        assert!(stats.get("warning").is_none(), "不应有警告：{stats}");
        let task_id = task_id.expect("交接应自动发起首轮");
        wait_turn(&manager, &task_id, 30).await;

        let messages = manager.store.thread_messages(&derived.id, 100).unwrap();
        let reply = messages
            .iter()
            .filter(|m| m.role == "assistant")
            .last()
            .expect("新 agent 应有回复");
        // 假 agent 回显收到的 prompt：交接说明与交接文件路径都必须在里面
        assert!(
            reply.text.contains("请先阅读附件 handoff.md"),
            "交接说明未送达新 agent：{}",
            reply.text
        );
        assert!(
            reply.text.contains("[附件文件]"),
            "附件路径块未送达新 agent：{}",
            reply.text
        );
        assert!(
            reply.text.contains(brief_path.to_string_lossy().as_ref()),
            "handoff.md 路径未送达新 agent：{}",
            reply.text
        );
        assert!(
            reply.text.contains(transcript_path.to_string_lossy().as_ref()),
            "transcript.md 路径未送达新 agent：{}",
            reply.text
        );
    }

    /// 覆写 fake agent：回显收到的完整 prompt 文本（说明/附件路径是否送达）
    pub(super) fn overwrite_fake_agent_echo_prompt(home: &Path) {
        let script = home.join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, threading
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
def loop():
    for line in sys.stdin:
        line=line.strip()
        if not line: continue
        msg=json.loads(line); rid=msg.get("id"); m=msg.get("method")
        if m=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
        elif m=="session/load": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":msg["params"]["sessionId"]}})
        elif m=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"fake-acp-echo-prompt"}})
        elif m=="session/prompt":
            text="".join(b.get("text","") for b in msg.get("params",{}).get("prompt",[]) if b.get("type")=="text")
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"ECHO:"+text}}}})
            send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
        elif m=="ping": send({"jsonrpc":"2.0","id":rid,"result":{}})
t=threading.Thread(target=loop,daemon=True); t.start(); t.join()
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// 覆写 fake agent：initialize 时声明是否支持 image 提示块，session/prompt 时
    /// 把收到的完整块数组原样回显（用来验证块真的上了 wire，而不是只在内存里算过）。
    pub(super) fn overwrite_fake_agent_echo_blocks(home: &Path, image_capable: bool) {
        let script = home.join("bin").join("kimi");
        let caps = if image_capable {
            // 注意：这是 Python 源码，true 要写 True（写成 true 会让脚本在 initialize 就崩）
            ",\"promptCapabilities\":{\"image\":True}"
        } else {
            ""
        };
        let body = r#"#!/usr/bin/env python3
import json, sys, threading
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
def loop():
    for line in sys.stdin:
        line=line.strip()
        if not line: continue
        msg=json.loads(line); rid=msg.get("id"); m=msg.get("method")
        if m=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1__CAPS__}})
        elif m=="session/load": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":msg["params"]["sessionId"]}})
        elif m=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"fake-acp-echo-blocks"}})
        elif m=="session/prompt":
            blocks=msg.get("params",{}).get("prompt",[])
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"BLOCKS:"+json.dumps(blocks, ensure_ascii=False)}}}})
            send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
        elif m=="ping": send({"jsonrpc":"2.0","id":rid,"result":{}})
t=threading.Thread(target=loop,daemon=True); t.start(); t.join()
"#
        .replace("__CAPS__", caps);
        std::fs::write(&script, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// 解析假 agent 回显的块数组（括号配平，避免尾部噪声）
    fn parse_echoed_blocks(text: &str) -> Vec<Value> {
        let start = text
            .find("BLOCKS:")
            .expect("假 agent 应回显块")
            + "BLOCKS:".len();
        let rest = &text[start..];
        let begin = rest.find('[').expect("回显应为 JSON 数组");
        let mut depth = 0i32;
        let mut end = None;
        for (idx, ch) in rest[begin..].char_indices() {
            match ch {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(begin + idx + ch.len_utf8());
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end.expect("回显数组应闭合");
        serde_json::from_str(&rest[begin..end]).expect("回显块应是合法 JSON")
    }

    /// 线级回归：图片附件要以 image 块（图片本体）发到 wire 上。
    /// 旧行为只发 resource_link —— agent 侧会同时显示「[附件文件] 路径」与
    /// 「Referenced resource: …」两份重复表示，而 agent 其实只拿到一个路径，
    /// 得自己再去打开文件。
    #[tokio::test]
    async fn image_attachment_reaches_agent_as_image_block() {
        use base64::Engine as _;
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_echo_blocks(home.path(), true);

        let thread = create_kimi_thread(&manager, home.path());
        let png = home.path().join("shot.png");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==")
            .unwrap();
        std::fs::write(&png, &bytes).unwrap();
        let att = json!({
            "kind": "path",
            "name": "shot.png",
            "path": png.to_string_lossy(),
            "mime": "image/png",
        });
        let task = manager.start_turn(&thread.id, "看看这张图", &[att]).unwrap();
        wait_turn(&manager, &task, 30).await;

        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let reply = messages
            .iter()
            .filter(|m| m.role == "assistant")
            .last()
            .expect("应有 agent 回复");
        let blocks = parse_echoed_blocks(&reply.text);

        // 图片本体真的上了 wire
        let image = blocks
            .iter()
            .find(|b| b.get("type").and_then(Value::as_str) == Some("image"))
            .expect("应发出 image 块");
        assert_eq!(image["mimeType"], Value::from("image/png"));
        assert_eq!(
            image["data"].as_str().unwrap_or(""),
            base64::engine::general_purpose::STANDARD.encode(&bytes),
            "image 块应带图片本体"
        );
        // 这张图不再有 resource_link 重复表示
        assert!(
            !blocks.iter().any(|b| {
                b.get("type").and_then(Value::as_str) == Some("resource_link")
                    && b.get("name").and_then(Value::as_str) == Some("shot.png")
            }),
            "图片内联后不该再有同名 resource_link：{blocks:?}"
        );
        // 路径行保留：agent 可能还要按路径去操作那个文件
        let texts: Vec<String> = blocks
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .map(String::from)
            .collect();
        assert!(
            texts
                .iter()
                .any(|t| t.contains("[附件文件]") && t.contains(&png.to_string_lossy().to_string())),
            "附件路径行必须仍在：{texts:?}"
        );
    }

    /// 反向线级回归：agent 没声明支持 image 提示块时，图片仍走 resource_link
    /// （并补上 mimeType）——不能凭空给不支持的 agent 发 image 块。
    #[tokio::test]
    async fn image_attachment_falls_back_to_resource_link_without_capability() {
        use base64::Engine as _;
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_echo_blocks(home.path(), false);

        let thread = create_kimi_thread(&manager, home.path());
        let png = home.path().join("shot.png");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==")
            .unwrap();
        std::fs::write(&png, &bytes).unwrap();
        let att = json!({
            "kind": "path",
            "name": "shot.png",
            "path": png.to_string_lossy(),
            "mime": "image/png",
        });
        let task = manager.start_turn(&thread.id, "看看这张图", &[att]).unwrap();
        wait_turn(&manager, &task, 30).await;

        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let reply = messages
            .iter()
            .filter(|m| m.role == "assistant")
            .last()
            .expect("应有 agent 回复");
        let blocks = parse_echoed_blocks(&reply.text);

        assert!(
            !blocks
                .iter()
                .any(|b| b.get("type").and_then(Value::as_str) == Some("image")),
            "不支持 image 的 agent 不该收到 image 块：{blocks:?}"
        );
        let link = blocks
            .iter()
            .find(|b| {
                b.get("type").and_then(Value::as_str) == Some("resource_link")
                    && b.get("name").and_then(Value::as_str) == Some("shot.png")
            })
            .expect("应退回 resource_link");
        assert_eq!(link["mimeType"], Value::from("image/png"));
    }

    /// 回归 2026-12-22 22:09：换 Agent 后前端会先拉一次配置项，那次探测就会
    /// 建出会话并落库 acp_session_id。旧的种子判据（「线程还没有 ACP 会话」）
    /// 因此把接手说明与 thread-history.md 一起跳过——新 agent 收到的是
    /// 用户随手打的一句话，接手上下文全丢。
    #[tokio::test]
    async fn switch_agent_seed_delivered_after_config_probe() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_echo_prompt(home.path());
        // 换 Agent 的目标 agent 需要可执行文件（minimax-code 有静态 ACP 命令）
        let mcode = home.path().join("bin").join("mcode");
        std::fs::write(&mcode, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&mcode, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let thread = create_kimi_thread(&manager, home.path());
        manager
            .store
            .append_chat_message(
                &thread.id,
                "user",
                "查一下当前进度",
                &crate::store::utc_now(),
                None,
                "",
                None,
            )
            .unwrap();
        manager
            .store
            .append_chat_message(
                &thread.id,
                "assistant",
                "进度：改了三处",
                &crate::store::utc_now(),
                None,
                "",
                None,
            )
            .unwrap();

        // 换 Agent：写入接手说明 + thread-history.md
        manager.set_thread_agent(&thread.id, "minimax-code").unwrap();

        // 前端选中线程 → 拉配置项 → 后端先建出会话（acp_session_id 落库）
        let refreshed = manager.get_thread(&thread.id).unwrap();
        manager
            .ensure_acp_client(&refreshed, &["kimi".to_string()])
            .await
            .unwrap();
        assert!(
            manager.get_thread(&thread.id).unwrap().acp_session_id.is_some(),
            "配置探测应已建出会话"
        );

        // 用户随手发一句话：接手说明与历史附件仍须送达
        let task_id = manager.start_turn(&thread.id, "继续", &[]).unwrap();
        wait_turn(&manager, &task_id, 30).await;
        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let reply = messages
            .iter()
            .filter(|m| m.role == "assistant")
            .last()
            .expect("应有助手回复");
        assert!(
            reply.text.contains("你刚接手本线程"),
            "换 Agent 的接手说明未送达：{}",
            reply.text
        );
        assert!(
            reply.text.contains("thread-history.md"),
            "thread-history.md 未送达：{}",
            reply.text
        );
    }

    // ---- 交接润色（polish）----

    /// 插入一条 kimi 原生会话（指向空目录），供 native session 交接与润色路径使用
    fn seed_native_session(manager: &Arc<ChatManager>, workdir: &Path, session_id: &str) {
        let session = crate::models::ActivitySession {
            source: "kimi-code".to_string(),
            session_id: session_id.to_string(),
            workdir: workdir.to_string_lossy().into_owned(),
            updated_at: "2026-12-06T00:00:00+00:00".to_string(),
            workdir_normalized: crate::models::normalize_path(&workdir.to_string_lossy()),
            title: Some("源会话".to_string()),
            title_source: "native".to_string(),
            created_at: None,
            additions: Some(1),
            deletions: None,
            files_changed: Some(1),
            source_locator: String::new(),
            resume_kind: "cli".to_string(),
            resume_ref: Some("ref-1".to_string()),
            source_missing: false,
            archived: false,
            adapter_version: 1,
            source_fingerprint: "fp".to_string(),
            last_scanned_at: "2026-12-06T00:00:00+00:00".to_string(),
            group_id: None,
        };
        manager
            .store
            .replace_source("kimi-code", &[session], Some("fp"), "2026-12-06T00:00:00+00:00")
            .unwrap();
    }

    #[tokio::test]
    async fn handoff_polish_replaces_brief_on_success() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let workdir = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        setup_env(home.path());
        write_fake_agent(home.path());
        manager.test_polish_exe_override.lock().unwrap().replace(home.path().join("bin/kimi").to_string_lossy().into_owned());
        seed_native_session(&manager, workdir.path(), "polish-sess");

        let (_thread, stats, brief_path, _, _task_id) = manager
            .create_handoff_thread(
                "kimi-code:polish-sess",
                "kimi-code",
                Some(workdir.path().to_string_lossy().as_ref()),
                true,
            )
            .await
            .unwrap();
        assert_eq!(stats["polished"], json!(true));
        let brief = std::fs::read_to_string(&brief_path).unwrap();
        assert!(
            brief.contains("润色的交接简报"),
            "brief 应为润色文本，实际开头：{:.200}",
            brief
        );
    }

    #[tokio::test]
    async fn handoff_polish_falls_back_with_note_when_too_short() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let workdir = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        setup_env(home.path());
        write_fake_agent(home.path());
        manager.test_polish_exe_override.lock().unwrap().replace(home.path().join("bin/kimi").to_string_lossy().into_owned());
        seed_native_session(&manager, workdir.path(), "polish-sess");
        std::env::set_var("FAKE_POLISH_MODE", "short");
        struct RemoveEnv;
        impl Drop for RemoveEnv {
            fn drop(&mut self) {
                std::env::remove_var("FAKE_POLISH_MODE");
            }
        }
        let _remove_env = RemoveEnv;

        let (_thread, stats, brief_path, _, _task_id) = manager
            .create_handoff_thread(
                "kimi-code:polish-sess",
                "kimi-code",
                Some(workdir.path().to_string_lossy().as_ref()),
                true,
            )
            .await
            .unwrap();
        assert_eq!(stats["polished"], json!(false), "期望降级但 polished=true: stats={stats} brief={:?}", std::fs::read_to_string(&brief_path).unwrap_or_default());
        assert!(stats["polish_note"].as_str().unwrap().contains("机械简报"));
        let brief = std::fs::read_to_string(&brief_path).unwrap();
        assert!(
            brief.contains("已使用机械简报"),
            "brief 应带降级标注：{:.200}",
            brief
        );
    }

    #[tokio::test]
    async fn handoff_polish_skipped_for_thread_source() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let workdir = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        setup_env(home.path());
        write_fake_agent(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        let (_derived, stats, brief_path, _, _task_id) = manager
            .create_handoff_thread(
                &format!("__thread__:{}", thread.id),
                "kimi-code",
                Some(workdir.path().to_string_lossy().as_ref()),
                true,
            )
            .await
            .unwrap();
        assert!(stats.get("polished").is_none(), "线程派生应整体跳过润色");
        let brief = std::fs::read_to_string(&brief_path).unwrap();
        assert!(!brief.contains("已使用机械简报"));
    }

    #[tokio::test]
    async fn handoff_without_polish_keeps_mechanical_brief() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let workdir = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        setup_env(home.path());
        write_fake_agent(home.path());
        seed_native_session(&manager, workdir.path(), "polish-sess");

        let (_thread, stats, brief_path, _, _task_id) = manager
            .create_handoff_thread(
                "kimi-code:polish-sess",
                "kimi-code",
                Some(workdir.path().to_string_lossy().as_ref()),
                false,
            )
            .await
            .unwrap();
        assert!(stats.get("polished").is_none());
        let brief = std::fs::read_to_string(&brief_path).unwrap();
        assert!(!brief.contains("已使用机械简报"));
    }

    #[tokio::test]
    async fn attachment_no_snowball() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        write_fake_agent(home.path());

        let thread = create_kimi_thread(&manager, home.path());

        // 模拟 handoff 种子消息
        let uploads = manager.uploads_root().join(&thread.id);
        std::fs::create_dir_all(&uploads).unwrap();
        let seed_path = uploads.join("handoff.md");
        std::fs::write(&seed_path, "# 交接简报").unwrap();
        manager.store.append_chat_message(
            &thread.id, "user", "请先阅读附件 handoff.md",
            &crate::store::utc_now(),
            Some(&json!([{"kind": "upload", "name": "handoff.md",
                "path": seed_path.to_string_lossy(), "mime": "text/markdown"}])),
            "", None,
        ).unwrap();

        // 回合 1
        let t1 = manager.start_turn(&thread.id, "第一条消息", &[]).unwrap();
        wait_turn(&manager, &t1, 30).await;
        // 回合 2
        let t2 = manager.start_turn(&thread.id, "第二条消息", &[]).unwrap();
        wait_turn(&manager, &t2, 30).await;

        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let user_msgs: Vec<_> = messages.iter().filter(|m| m.role == "user").collect();
        assert_eq!(user_msgs.len(), 3);
        assert!(user_msgs[1].attachments.is_empty(), "round 1 no attachments");
        assert!(user_msgs[2].attachments.is_empty(), "round 2 no attachments");
    }

    #[tokio::test]
    async fn thread_auto_naming() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        write_fake_agent(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        assert_eq!(thread.title, "New chat");
        let task_id = manager
            .start_turn(&thread.id, "帮我修复构建错误", &[])
            .unwrap();
        wait_turn(&manager, &task_id, 30).await;
        let updated = manager.get_thread(&thread.id).unwrap();
        assert_eq!(updated.title, "帮我修复构建错误");
    }

    #[tokio::test]
    async fn concurrent_limit_and_reentry() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        write_fake_agent(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager
            .start_turn(&thread.id, "第一个回合", &[])
            .unwrap();
        let second = manager.start_turn(&thread.id, "重入", &[]);
        assert!(second.is_err());
        assert_eq!(second.unwrap_err().to_string(), "thread already running");

        wait_turn(&manager, &task_id, 30).await;
        let third = manager.start_turn(&thread.id, "第二轮", &[]);
        assert!(third.is_ok(), "after finish, re-entry should succeed");
        wait_turn(&manager, &third.unwrap(), 30).await;
    }

    /// 覆写 fake agent：流式吐内容后不给 prompt 响应直接退出（模拟长回合
    /// 结束前 agent 进程崩溃——正是线上「输出一停内容就消失」的形态）
    fn overwrite_fake_agent_crash(home: &Path) {
        let script = home.join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
def loop():
    for line in sys.stdin:
        line=line.strip()
        if not line: continue
        msg=json.loads(line); rid=msg.get("id"); m=msg.get("method")
        if m=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
        elif m=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"fake-acp-crash-001"}})
        elif m=="session/prompt":
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"崩溃前思考"}}}})
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"崩溃前已流式输出的回复"}}}})
            sys.exit(1)  # 不发 prompt 响应直接退出
        elif m=="ping": send({"jsonrpc":"2.0","id":rid,"result":{}})
t=loop()
"#,
        )
        .unwrap();
    }

    #[tokio::test]
    async fn acp_turn_error_after_streaming_persists_content() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_crash(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "崩溃测试", &[]).unwrap();
        let turn = wait_turn(&manager, &task_id, 30).await;

        let (events, _) = turn.snapshot_from(0);
        assert!(events.iter().any(|event| event["type"] == "error"), "应有错误事件");
        // 回归：异常收束也必须把已流式吐出的内容落库（否则前端「输出一停就消失」）
        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let assistant: Vec<_> = messages.iter().filter(|m| m.role == "assistant").collect();
        assert_eq!(assistant.len(), 1, "崩溃回合的内容应恰好落一条助手消息");
        assert!(assistant[0].text.contains("崩溃前已流式输出的回复"));
        assert!(assistant[0].thinking.contains("崩溃前思考"));
        assert!(!assistant[0].blocks.is_empty());
    }

    /// 「流式吐内容后挂起不响应」的 agent：回合悬在 prompt 等待中（模拟长回合在飞）
    fn overwrite_fake_agent_hang(home: &Path) {
        let script = home.join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
def loop():
    for line in sys.stdin:
        line=line.strip()
        if not line: continue
        msg=json.loads(line); rid=msg.get("id"); m=msg.get("method")
        if m=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
        elif m=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"fake-acp-hang-001"}})
        elif m=="session/prompt":
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"挂起前已输出的进度"}}}})
            time.sleep(600)  # 不响应 prompt，模拟长回合在飞
        elif m=="ping": send({"jsonrpc":"2.0","id":rid,"result":{}})
loop()
"#,
        )
        .unwrap();
    }

    #[tokio::test]
    async fn switch_agent_mid_turn_persists_streamed_content() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_hang(home.path());
        // codex 可执行占位（switch_agent 需要 resolve_executable 通过）
        let codex = home.path().join("bin").join("codex");
        std::fs::write(&codex, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "切换测试", &[]).unwrap();
        // 等内容已流式吐出（挂起回合在飞）
        for _ in 0..50 {
            let (events, _) = {
                let turns = manager.turns.lock().unwrap();
                let turn = turns.get(&task_id).cloned().expect("turn registered");
                drop(turns);
                turn.snapshot_from(0)
            };
            if events.iter().any(|event| event["type"] == "text") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        // 在飞时切换 agent：回合应在「取消」路径收束且内容落库，不得拿旧 agent 重发
        manager.set_thread_agent(&thread.id, "codex").unwrap();
        wait_turn(&manager, &task_id, 30).await;

        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let assistant: Vec<_> = messages.iter().filter(|m| m.role == "assistant").collect();
        assert_eq!(assistant.len(), 1, "挂起回合的内容应恰好落一条助手消息");
        assert!(assistant[0].text.contains("挂起前已输出的进度"));
        let updated = manager.get_thread(&thread.id).unwrap();
        assert_eq!(updated.source, "codex");
    }

    #[tokio::test]
    async fn checkpoint_reuses_single_row_per_turn() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_hang(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "checkpoint 测试", &[]).unwrap();
        let mut turn = None;
        for _ in 0..50 {
            {
                let turns = manager.turns.lock().unwrap();
                if let Some(handle) = turns.get(&task_id) {
                    let (events, _) = handle.snapshot_from(0);
                    if events.iter().any(|event| event["type"] == "text") {
                        turn = Some(handle.clone());
                        break;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let turn = turn.expect("text event should arrive");

        // 模拟两次 checkpoint tick：必须复用同一行，不得每次插入新行
        turn.checkpoint_tick(&manager.store, &thread.id);
        turn.checkpoint_tick(&manager.store, &thread.id);
        let rows = manager
            .store
            .thread_messages(&thread.id, 100)
            .unwrap()
            .into_iter()
            .filter(|m| m.role == "assistant")
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 1, "checkpoint 必须原地更新同一行");
        let checkpoint_id = rows[0].id;
        assert!(rows[0].text.contains("挂起前已输出的进度"));

        // 回合收束（换 agent 触发取消路径）：终写复用同一行
        let codex = home.path().join("bin").join("codex");
        std::fs::write(&codex, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager.set_thread_agent(&thread.id, "codex").unwrap();
        wait_turn(&manager, &task_id, 30).await;

        let rows = manager
            .store
            .thread_messages(&thread.id, 100)
            .unwrap()
            .into_iter()
            .filter(|m| m.role == "assistant")
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 1, "终写不得另起新行");
        assert_eq!(rows[0].id, checkpoint_id, "终写应复用 checkpoint 行");
        assert!(rows[0].text.contains("挂起前已输出的进度"));
    }

    /// 覆写 fake agent：回复中回显是否收到 thread-history.md 附件
    /// （session/load 假装成功但给空会话——模拟 minimax 的静默恢复失败形态）
    fn overwrite_fake_agent_echo_hist(home: &Path) {
        let script = home.join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, threading
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
def loop():
    for line in sys.stdin:
        line=line.strip()
        if not line: continue
        msg=json.loads(line); rid=msg.get("id"); m=msg.get("method")
        if m=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
        elif m=="session/load": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":msg["params"]["sessionId"]}})  # 报成功但不恢复
        elif m=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"fake-acp-echo-001"}})
        elif m=="session/prompt":
            raw=json.dumps(msg.get("params",{}).get("prompt",[]), ensure_ascii=False)
            hist = "thread-history.md" in raw
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":("HIST=yes" if hist else "HIST=no")}}}})
            send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
        elif m=="ping": send({"jsonrpc":"2.0","id":rid,"result":{}})
t=threading.Thread(target=loop,daemon=True); t.start(); t.join()
"#,
        )
        .unwrap();
    }

    /// 线上回归：应用重启后线程带着 acp_session_id，agent 的 session/load 报成功
    /// 却给空会话（无上下文）——新客户端首回合必须注入 thread-history 兜底
    #[tokio::test]
    async fn fresh_client_first_turn_injects_history_even_if_load_claims_success() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_echo_hist(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        // 伪造「重启前的会话引用」+ 已有历史（上一回合的助手消息）
        manager
            .store
            .set_thread_acp_session(&thread.id, Some("mvs_prior_session"))
            .unwrap();
        manager
            .store
            .append_chat_message(&thread.id, "assistant", "上一回合的结论", &crate::store::utc_now(), None, "", None)
            .unwrap();

        // 首回合：新客户端 + load 报成功 → 仍必须注入历史
        let task_id = manager.start_turn(&thread.id, "继续", &[]).unwrap();
        wait_turn(&manager, &task_id, 30).await;
        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let first = messages
            .iter()
            .filter(|m| m.role == "assistant")
            .last()
            .expect("first turn assistant message");
        assert!(first.text.contains("HIST=yes"), "新客户端首回合应注入 thread-history：{}", first.text);

        // 第二回合：同一客户端已完成过回合（有真上下文）→ 不再注入
        let task_id = manager.start_turn(&thread.id, "再问一句", &[]).unwrap();
        wait_turn(&manager, &task_id, 30).await;
        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let second = messages
            .iter()
            .filter(|m| m.role == "assistant")
            .last()
            .expect("second turn assistant message");
        assert!(second.text.contains("HIST=no"), "已建立上下文的客户端不应重复注入：{}", second.text);
    }

    /// 覆写 fake agent：ACP 的 session/prompt 已经回了 end_turn，但 agent 之后仍继续
    /// 发 session/update——复刻 kimi 的 detached 后台任务（后台任务完成会驱动新的
    /// 内部回合）。2026-12-23 现场：这些更新被整段丢弃，界面却显示「完成」。
    fn overwrite_fake_agent_background(home: &Path) {
        let script = home.join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, threading, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
def loop():
    for line in sys.stdin:
        line=line.strip()
        if not line: continue
        msg=json.loads(line); rid=msg.get("id"); m=msg.get("method")
        if m=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
        elif m=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"fake-acp-bg-001"}})
        elif m=="session/prompt":
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"前台回复：第一阶段已完成"}}}})
            send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
            # 回合结束后 agent 仍在继续（detached 后台任务）：延迟一小会儿再发，
            # 模拟真实时序（后台任务完成后才驱动新回合）
            time.sleep(1.5)
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"bg-1","title":"Starting background: sleep 300","kind":"execute","status":"in_progress"}}})
            send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"后台仍在推进第二阶段"}}}})
        elif m=="ping": send({"jsonrpc":"2.0","id":rid,"result":{}})
t=threading.Thread(target=loop,daemon=True); t.start(); t.join()
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// 回归 2026-12-23：agent 在 ACP prompt 返回（end_turn）之后仍在继续工作。
    ///
    /// kimi 把长跑命令放进 detached 后台任务：后台任务完成会驱动新的内部回合，
    /// 继续往同一会话发 session/update。这些更新此前被整段丢弃（现场 2600+ 条），
    /// 界面却显示「完成于 07:07」——用户根本不知道 agent 还在干活，很可能直接
    /// 关掉软件。必须接住、落库，并对外暴露「该线程仍在活动」。
    #[tokio::test]
    async fn post_turn_updates_are_captured_not_dropped() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_background(home.path());

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "后台任务测试", &[]).unwrap();
        wait_turn(&manager, &task_id, 30).await;

        // 等假 agent 在回合结束后发出的那几条更新
        for _ in 0..50 {
            if manager.post_turn_status(&thread.id).is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        let status = manager
            .post_turn_status(&thread.id)
            .expect("回合外的更新必须被接住（此前是整段丢弃）");
        assert_eq!(status["active"], true);
        let preview = status["preview"].as_str().unwrap_or("");
        assert!(
            preview.contains("后台仍在推进第二阶段"),
            "回合外内容应被留下，实际: {preview}"
        );
        let tools = status["tools"].as_array().expect("tools");
        assert!(
            tools
                .iter()
                .any(|tool| tool["title"].as_str().unwrap_or("").contains("Starting background")),
            "未收束的后台工具应被记下，实际: {tools:?}"
        );

        // 落库：回合外内容写进独立的一条助手行（原回合那行不受污染）
        manager.flush_post_turn_activities();
        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let assistant: Vec<_> = messages.iter().filter(|m| m.role == "assistant").collect();
        assert_eq!(assistant.len(), 2, "回合外内容应另起一条助手行");
        assert!(assistant[0].text.contains("前台回复"));
        assert!(assistant[1].text.contains("后台仍在推进第二阶段"));
    }

    /// 回归 2026-12-23：进程重启前遗留的 pending 审批行——内存等待者已随进程消失，
    /// 行却永远停在 pending。前端每 2s 轮询把卡片加回来、点击只做乐观移除，
    /// 于是「点了又弹」无限循环。启动必须把这类孤儿行收束掉。
    #[tokio::test]
    async fn orphan_pending_approval_does_not_survive_restart() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());

        // 只有库里有行、没有内存等待者 = 重启前留下的孤儿行
        manager
            .store
            .create_approval("orphan-approval-1", "thread-1", "Bash", "execute", "[]", "")
            .unwrap();
        assert_eq!(manager.pending_approvals("thread-1").len(), 1);

        // 再起一个 manager（= 进程重启）：启动即收束孤儿行
        let restarted = make_manager(home.path(), data.path());
        assert!(
            restarted.pending_approvals("thread-1").is_empty(),
            "重启后不应再有 pending 审批行"
        );
    }

    /// 孤儿行的决策要就地落库：用户的点击必须真正把卡片清掉，
    /// 否则轮询会把它原样加回来（前端乐观移除 → 2s 后复活）。
    #[tokio::test]
    async fn decide_orphan_approval_clears_pending_row() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        manager
            .store
            .create_approval("orphan-approval-2", "thread-2", "Bash", "execute", "[]", "")
            .unwrap();

        // 内存里没有等待者（重启遗留）：决策应就地收束库里的行
        assert!(manager.decide_approval("orphan-approval-2", Some("reject")));
        assert!(
            manager.pending_approvals("thread-2").is_empty(),
            "点击后不应再被轮询加回"
        );
    }

    #[tokio::test]
    async fn prompt_retry_clears_session_ref_and_opens_fresh_session() {
        // 现场回归：CodeBuddy 停滞触发看门狗取消后，首败重试曾把空串写进
        // chat_threads.acp_session_id，导致后续 load_session("") / prompt("") 报
        // "-32603 Session not found: "。重试必须真正清空引用并走 session/new。
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let log = home.path().join("acp-rpc.log");
        let script = home.path().join("bin").join("kimi");
        std::fs::write(
            &script,
            format!(
                r#"#!/usr/bin/env python3
import json, sys
LOG = {log:?}
def read_log():
    try:
        with open(LOG) as f: return [json.loads(l) for l in f if l.strip()]
    except FileNotFoundError:
        return []
def record(entry):
    with open(LOG, "a") as f: f.write(json.dumps(entry) + "\n")
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    msg=json.loads(line); rid=msg.get("id"); m=msg.get("method"); params=msg.get("params", {{}})
    if m == "initialize": send({{"jsonrpc":"2.0","id":rid,"result":{{"protocolVersion":1}}}})
    elif m == "session/load":
        record({{"method":m,"sessionId":params.get("sessionId")}})
        # 复刻 CodeBuddy：回 ok 但不带 sessionId
        send({{"jsonrpc":"2.0","id":rid,"result":{{}}}})
    elif m == "session/new":
        record({{"method":m}})
        send({{"jsonrpc":"2.0","id":rid,"result":{{"sessionId":"retry-fresh-001"}}}})
    elif m == "session/prompt":
        record({{"method":m,"sessionId":params.get("sessionId")}})
        # 首轮报错触发我方一次性重试；重试进程靠共享日志判断这是第二次 prompt
        if sum(1 for e in read_log() if e.get("method") == "session/prompt") == 1:
            send({{"jsonrpc":"2.0","id":rid,"error":{{"code":-32603,"message":"Internal error","data":{{"details":"Session not found: "}}}}}})
        else:
            send({{"jsonrpc":"2.0","method":"session/update","params":{{"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"重试成功"}}}}}}}})
            send({{"jsonrpc":"2.0","id":rid,"result":{{"stopReason":"end_turn"}}}})
    elif rid is not None: send({{"jsonrpc":"2.0","id":rid,"result":{{}}}})
"#,
                log = log.to_string_lossy()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager
            .test_acp_override
            .lock()
            .unwrap()
            .replace(vec![script.to_string_lossy().into_owned()]);

        let thread = create_kimi_thread(&manager, home.path());
        manager
            .store
            .set_thread_acp_session(&thread.id, Some("stale-session"))
            .unwrap();
        let task_id = manager.start_turn(&thread.id, "复现 Session not found", &[]).unwrap();
        wait_turn(&manager, &task_id, 30).await;

        let entries: Vec<Value> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert!(
            entries.iter().all(|e| e["sessionId"].as_str().map(|s| !s.trim().is_empty()).unwrap_or(true)),
            "任何 RPC 都不应携带空 sessionId: {entries:?}"
        );
        assert_eq!(
            entries.iter().filter(|e| e["method"] == "session/load").count(),
            1,
            "重试应清空会话引用、不再 load_session: {entries:?}"
        );
        assert_eq!(
            entries.iter().filter(|e| e["method"] == "session/new").count(),
            1,
            "重试应真正新开会话: {entries:?}"
        );
        let prompts: Vec<&str> = entries
            .iter()
            .filter(|e| e["method"] == "session/prompt")
            .map(|e| e["sessionId"].as_str().unwrap_or(""))
            .collect();
        assert_eq!(prompts, vec!["stale-session", "retry-fresh-001"]);
        assert_eq!(
            manager
                .store
                .get_thread(&thread.id)
                .unwrap()
                .unwrap()
                .acp_session_id
                .as_deref(),
            Some("retry-fresh-001")
        );
        let messages = manager.store.thread_messages(&thread.id, 20).unwrap();
        let assistant = messages
            .iter()
            .filter(|m| m.role == "assistant")
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(assistant.contains("重试成功"), "重试回复应落库: {assistant}");
        assert!(!assistant.contains("Session not found"), "不应把 ACP 错误当最终回复: {assistant}");
    }

    #[test]
    fn queued_steer_survives_restart_in_queue_not_history() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let m1 = make_manager(home.path(), data.path());
        let thread = create_kimi_thread(&m1, home.path());
        let mid = m1.store.append_steer_message(&thread.id, "重启后仍需可见的排队插话", &crate::store::utc_now(), None).unwrap();
        let store2 = m1.store.clone();
        drop(m1);
        let m2 = ChatManager::new(store2, Some(data.path().join("chat_uploads")), true, false);
        let restored = m2.steers_for(&thread.id);
        assert_eq!(restored.len(), 1, "重启后未 drain 的排队插话应恢复到队列卡");
        assert_eq!(restored[0].message_id, Some(mid));
        assert_eq!(restored[0].state, "queued");
        assert_eq!(restored[0].kind, "queue_turn");
        assert!(m2.store.thread_messages(&thread.id, 100).unwrap().iter().all(|m| m.id != mid), "未下发插话不得回填进主历史");
        m2.recall_steer(&thread.id, &restored[0].id).unwrap();
        assert!(m2.steers_for(&thread.id).is_empty());
        assert!(m2.store.get_chat_message(mid).unwrap().is_none(), "撤回恢复项应删除对应 DB 行");
    }

    #[test]
    fn live_only_state_emit_quiet_and_map_track_content() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let turn = Turn::new();
        *turn.thread_id.lock().unwrap() = "thread-q-test".to_string();
        turn.emit(json!({"type": "text", "text": "第一段正文"}));
        assert_eq!(turn.blocks.lock().unwrap().len(), 1);
        turn.emit_live_only(json!({"type": "session_state", "code": "session_state", "phase": "idle"}));
        assert_eq!(turn.blocks.lock().unwrap().len(), 1, "emit_live_only 绝不写 blocks");
        let (events, _) = turn.snapshot_from(0);
        assert_eq!(events.last().unwrap()["type"], "session_state");

        *turn.last_content_at.lock().unwrap() = Instant::now() - Duration::from_secs(130);
        assert!(turn.quiet_secs() >= 130);
        manager.turns.lock().unwrap().insert(turn.task_id.clone(), turn.clone());
        let map = manager.active_quiet_secs_map();
        assert!(map.get("thread-q-test").copied().unwrap_or(0) >= 130, "{map:?}");
        turn.emit(json!({"type": "text", "text": "新输出"}));
        assert!(manager.active_quiet_secs_map().get("thread-q-test").copied().unwrap_or(999) < 5);
        turn.finish();
        assert!(!manager.active_quiet_secs_map().contains_key("thread-q-test"));
    }

    #[tokio::test]
    async fn state_update_replaces_stall_guess_with_factual_notice() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let script = home.path().join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); meth=m.get("method"); sid=(m.get("params") or {}).get("sessionId")
    if meth=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"state-sess"}})
    elif meth=="session/prompt":
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"tool_call","toolCallId":"tc-bg","title":"后台构建"}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"state_update","state":{"Idle":{"stopReason":"end_turn","background":[{"ToolCall":{"toolCallId":"tc-bg","title":"后台构建"}}]}}}}})
        time.sleep(2)
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager
            .test_acp_override
            .lock()
            .unwrap()
            .replace(vec![script.to_string_lossy().into_owned()]);

        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "长任务状态", &[]).unwrap();
        for _ in 0..40 {
            if manager
                .session_state_snapshot(&thread.id)
                .map(|s| s["phase"] == "idle")
                .unwrap_or(false)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let snapshot = manager.session_state_snapshot(&thread.id).expect("活动快照");
        assert_eq!(snapshot["phase"], "idle");
        assert_eq!(snapshot["state_reported"], true);
        assert_eq!(snapshot["background"].as_array().unwrap().len(), 1);
        assert_eq!(snapshot["stop_reason"], "end_turn");

        manager.sweep_stream_stalls();
        let turn = manager.active_turn_for(&thread.id).expect("回合仍在跑");
        let (events, _) = turn.snapshot_from(0);
        let state_event = events
            .iter()
            .find(|event| event["code"] == "session_state")
            .expect("应推送协议态事实而非停滞猜谜");
        assert_eq!(state_event["type"], "session_state", "实时协议态事件类型独立");
        assert!(turn.blocks.lock().unwrap().iter().all(|b| b["code"] != "session_state"), "协议态绝不写进段 blocks");
        let persisted = manager.store.thread_messages(&thread.id, 100).unwrap();
        assert!(persisted.iter().all(|m| m.blocks.iter().all(|b| b["code"] != "session_state")), "协议态绝不落库为聊天块");
        let text = state_event["text"].as_str().unwrap();
        assert!(text.contains("后台仍有 1 项工作"), "应列出后台工作: {text}");
        assert!(!text.contains("可能"), "不再用二选一猜谜: {text}");
        assert!(
            events.iter().all(|event| event["code"] != "stream_stall"),
            "已上报协议态时不应再发无流式更新猜谜"
        );
        wait_turn(&manager, &task_id, 30).await;
    }

    #[tokio::test]
    async fn protocol_state_fact_is_event_driven_not_sweep_driven() {
        // agent 一上报 state_update 就必须立刻陈述协议态事实——
        // 不能等 15s 巡检：agent 的终态上报与 prompt 响应只差几毫秒，
        // 巡检几乎必然错过（2026-12-27 审计在生产日志里统计到 0 次命中）。
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let script = home.path().join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); meth=m.get("method"); sid=(m.get("params") or {}).get("sessionId")
    if meth=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"state-sess"}})
    elif meth=="session/prompt":
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"tool_call","toolCallId":"tc-bg","title":"后台构建"}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"state_update","state":{"Idle":{"stopReason":"end_turn","background":[{"type":"tool_call","toolCallId":"tc-bg","title":"后台构建"}]}}}}})
        time.sleep(2)
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager
            .test_acp_override
            .lock()
            .unwrap()
            .replace(vec![script.to_string_lossy().into_owned()]);
        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "长任务状态", &[]).unwrap();
        // 等协议态被观察到（agent 已上报 idle + 后台工作列表）
        for _ in 0..60 {
            if manager
                .session_state_snapshot(&thread.id)
                .map(|s| s["phase"] == "idle")
                .unwrap_or(false)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        // 关键：不调用 sweep_stream_stalls，事实也必须已经在回合事件里
        let turn = manager.active_turn_for(&thread.id).expect("回合仍在跑");
        let (events, _) = turn.snapshot_from(0);
        let fact = events
            .iter()
            .find(|event| event["code"] == "session_state")
            .expect("收到 state_update 就应立刻陈述协议态事实");
        assert_eq!(fact["type"], "session_state");
        assert!(turn.blocks.lock().unwrap().iter().all(|b| b["code"] != "session_state"), "协议态不写 blocks");
        let persisted = manager.store.thread_messages(&thread.id, 100).unwrap();
        assert!(persisted.iter().all(|m| m.blocks.iter().all(|b| b["code"] != "session_state")), "协议态不落库");
        let text = fact["text"].as_str().unwrap();
        assert!(text.contains("后台仍有 1 项工作"), "应列出后台工作: {text}");
        assert!(text.contains("后台构建"), "应带上工作名字: {text}");
        assert!(
            events.iter().all(|event| event["code"] != "stream_stall"),
            "已上报协议态时不应再发无流式更新猜谜"
        );
        wait_turn(&manager, &task_id, 30).await;
    }

    #[tokio::test]
    async fn agent_plan_and_config_updates_reach_the_client() {
        // agent 上报的执行计划要能被界面看到（plan_update），
        // agent 改了配置时胶囊要跟着变（config_option_update 整份替换）
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let script = home.path().join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); meth=m.get("method"); sid=(m.get("params") or {}).get("sessionId")
    if meth=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"plan-sess","configOptions":[{"id":"model","name":"Model","currentValue":"old-model","options":[{"value":"old-model","name":"Old"}]}]}})
    elif meth=="session/prompt":
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"plan_update","plan":{"type":"items","planId":"plan-1","entries":[{"content":"分析代码结构","priority":"high","status":"in_progress"},{"content":"写测试","priority":"medium","status":"pending"}]}}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"config_option_update","configOptions":[{"id":"model","name":"Model","currentValue":"new-model","options":[{"value":"new-model","name":"New"}]}]}}})
        time.sleep(1)
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager
            .test_acp_override
            .lock()
            .unwrap()
            .replace(vec![script.to_string_lossy().into_owned()]);
        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "做个计划", &[]).unwrap();
        for _ in 0..60 {
            if !manager.plans_for(&thread.id).is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let plans = manager.plans_for(&thread.id);
        assert_eq!(plans.len(), 1, "应收到 agent 上报的计划");
        assert_eq!(plans[0].plan_id, "plan-1");
        assert_eq!(plans[0].kind, "items");
        assert_eq!(plans[0].entries.len(), 2);
        assert_eq!(plans[0].entries[0].content, "分析代码结构");
        assert_eq!(plans[0].entries[0].status, "in_progress");
        // 配置：整份列表替换，currentValue 变成 agent 报的新值
        let client = manager.acp_client(&thread.id).expect("连接还在");
        let options = client.config_options();
        assert_eq!(options.len(), 1);
        assert_eq!(
            options[0].get("currentValue").and_then(|v| v.as_str()),
            Some("new-model"),
            "config_option_update 应整体替换配置列表"
        );
        // 界面要收到通知：有活动回合时事件进回合事件流
        let turn = manager.active_turn_for(&thread.id).expect("回合仍在跑");
        let (events, _) = turn.snapshot_from(0);
        assert!(
            events.iter().any(|event| event["type"] == "plan"),
            "计划变化要通知界面"
        );
        assert!(
            events.iter().any(|event| event["type"] == "config"),
            "配置变化要通知界面"
        );
        wait_turn(&manager, &task_id, 30).await;
    }

    #[tokio::test]
    async fn plan_removed_drops_plan_and_unknown_id_is_ignored() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let script = home.path().join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); meth=m.get("method"); sid=(m.get("params") or {}).get("sessionId")
    if meth=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"plan-sess","configOptions":[{"id":"model","name":"Model","currentValue":"old-model","options":[{"value":"old-model","name":"Old"}]}]}})
    elif meth=="session/prompt":
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"plan_update","plan":{"type":"items","planId":"plan-1","entries":[{"content":"分析代码结构","priority":"high","status":"in_progress"},{"content":"写测试","priority":"medium","status":"pending"}]}}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"config_option_update","configOptions":[{"id":"model","name":"Model","currentValue":"new-model","options":[{"value":"new-model","name":"New"}]}]}}})
        time.sleep(1)
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"plan_removed","planId":"plan-1"}}})
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager
            .test_acp_override
            .lock()
            .unwrap()
            .replace(vec![script.to_string_lossy().into_owned()]);
        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "做个计划", &[]).unwrap();
        for _ in 0..60 {
            if !manager.plans_for(&thread.id).is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(manager.plans_for(&thread.id).len(), 1);
        // 未知的 planId：必须忽略（规范明写），不能误删别的计划
        manager.remove_plan(&thread.id, &SessionScope::Root, "plan-unknown");
        assert_eq!(
            manager.plans_for(&thread.id).len(),
            1,
            "未知 planId 应被忽略"
        );
        manager.remove_plan(&thread.id, &SessionScope::Root, "plan-1");
        assert!(
            manager.plans_for(&thread.id).is_empty(),
            "plan_removed 应把计划删掉"
        );
        wait_turn(&manager, &task_id, 30).await;
    }

    #[tokio::test]
    async fn declared_background_is_exposed_even_without_post_turn_activity() {
        // agent 明确上报「后台还有活」时，活动快照必须挂出协议事实——
        // 即使没有任何回合外更新（启发式路径此时是空的）。
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let script = home.path().join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); meth=m.get("method"); sid=(m.get("params") or {}).get("sessionId")
    if meth=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"state-sess"}})
    elif meth=="session/prompt":
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"tool_call","toolCallId":"tc-bg","title":"后台构建"}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"state_update","state":{"Idle":{"stopReason":"end_turn","background":[{"type":"tool_call","toolCallId":"tc-bg","title":"后台构建"}]}}}}})
        time.sleep(2)
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager
            .test_acp_override
            .lock()
            .unwrap()
            .replace(vec![script.to_string_lossy().into_owned()]);
        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "长任务状态", &[]).unwrap();
        wait_turn(&manager, &task_id, 30).await;
        let summaries = manager.post_turn_summaries();
        let item = summaries
            .iter()
            .find(|item| item["id"].as_str() == Some(thread.id.as_str()))
            .expect("协议上报的后台工作要出现在活动快照里");
        let declared = item["declared"].as_array().expect("declared 必须是数组");
        assert_eq!(declared.len(), 1);
        assert_eq!(declared[0]["kind"].as_str(), Some("tool_call"));
        assert_eq!(declared[0]["id"].as_str(), Some("tc-bg"));
        assert_eq!(declared[0]["label"].as_str(), Some("后台构建"));
        // 单线程快照也要带上（线程首屏提示用）
        let status = manager.post_turn_status(&thread.id).expect("单线程快照也要有");
        assert!(status["declared"].is_array());
    }

    async fn client_reporting_state(home: &Path, state: Value) -> AcpClient {
        let script = home.join("bin").join("state_probe");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, os, sys, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); meth=m.get("method")
    if meth=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth=="session/new":
        raw=os.environ.get("FAKE_STATE_JSON","")
        if raw:
            send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"probe-sess","update":{"sessionUpdate":"state_update","state":json.loads(raw)}}})
        send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"probe-sess"}})
    elif meth=="session/prompt":
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":(m.get("params") or {}).get("sessionId"),"update":{"sessionUpdate":"tool_call","toolCallId":"tc-slow","title":"长时构建"}}})
        time.sleep(20)
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
    elif rid is not None: send({"jsonrpc":"2.0","id":rid,"result":{}})
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut env = acp_env("kimi-code");
        env.insert("FAKE_STATE_JSON".to_string(), state.to_string());
        let (client, _events) = AcpClient::start(
            &[script.to_string_lossy().into_owned()],
            home.to_string_lossy().as_ref(),
            &env,
        )
        .await
        .unwrap();
        client
            .new_session(home.to_string_lossy().as_ref())
            .await
            .unwrap();
        for _ in 0..40 {
            if client.session_state().state_reported {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(client.session_state().state_reported, "假 agent 应上报协议态");
        client
    }

    #[tokio::test]
    async fn reported_idle_with_empty_background_settles_post_turn_activity() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let thread = create_kimi_thread(&manager, home.path());
        let client = client_reporting_state(
            home.path(),
            json!({"Idle": {"stopReason": "end_turn", "background": []}}),
        )
        .await;
        manager
            .acp_clients
            .lock()
            .unwrap()
            .insert(thread.id.clone(), (client.clone(), Instant::now()));
        manager.record_post_turn_update(
            &thread.id,
            &json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "bg-done",
                "title": "Running: sleep 1",
                "status": "in_progress"
            }),
        );
        assert!(manager.post_turn_status(&thread.id).is_some());

        manager.flush_post_turn_activities_with_idle(Duration::from_secs(600));
        assert!(
            manager.post_turn_status(&thread.id).is_none(),
            "已明确上报 Idle + 空 background 时应立即收束回合外活动，不必等 600s 静默"
        );
        let messages = manager.store.thread_messages(&thread.id, 20).unwrap();
        assert!(
            messages.iter().any(|m| m.role == "assistant" && m.duration_ms.is_some()),
            "收束应终写回合外助手消息并落耗时"
        );
        client.close().await;
    }

    #[tokio::test]
    async fn idle_without_background_field_does_not_settle_post_turn_activity() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let thread = create_kimi_thread(&manager, home.path());
        let client = client_reporting_state(
            home.path(),
            json!({"Idle": {"stopReason": "end_turn"}}),
        )
        .await;
        manager
            .acp_clients
            .lock()
            .unwrap()
            .insert(thread.id.clone(), (client.clone(), Instant::now()));
        manager.record_post_turn_update(
            &thread.id,
            &json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "bg-unknown",
                "title": "Running: python3 worker.py",
                "status": "in_progress"
            }),
        );
        let snapshot = manager.session_state_snapshot(&thread.id).unwrap();
        assert_eq!(snapshot["phase"], "idle");
        assert!(snapshot["background"].is_null(), "未上报 background 列表应保持 None");

        manager.flush_post_turn_activities_with_idle(Duration::from_secs(600));
        assert!(
            manager.post_turn_status(&thread.id).is_some(),
            "未报告后台工作列表时不得把「未知」当成「已完成」而误收束"
        );
        client.close().await;
    }

    #[tokio::test]
    async fn unreported_state_observation_states_facts_without_guessing() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let script = home.path().join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); meth=m.get("method"); sid=(m.get("params") or {}).get("sessionId")
    if meth=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"quiet-sess"}})
    elif meth=="session/prompt":
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"tool_call","toolCallId":"tc-quiet","title":"长时构建"}}})
        time.sleep(20)
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
    elif rid is not None: send({"jsonrpc":"2.0","id":rid,"result":{}})
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager
            .test_acp_override
            .lock()
            .unwrap()
            .replace(vec![script.to_string_lossy().into_owned()]);
        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager.start_turn(&thread.id, "静默观测", &[]).unwrap();
        for _ in 0..40 {
            if manager.stall_state.lock().unwrap().contains_key(&thread.id) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // 先跑一次巡检同步 content_tick（首个 tool_call 会推进 tick），
        // 再把静默起点回拨到 125s 前，模拟 120s 无流式内容。
        manager.sweep_stream_stalls();
        {
            let mut state = manager.stall_state.lock().unwrap();
            if let Some(watch) = state.get_mut(&thread.id) {
                watch.quiet_since = Instant::now() - Duration::from_secs(125);
            }
        }
        manager.sweep_stream_stalls();
        let turn = manager.active_turn_for(&thread.id).expect("回合仍在跑");
        let (events, _) = turn.snapshot_from(0);
        // agent 进程还活着、回合还在跑 → 绝不能弹「无流式内容…」那种像故障的提示。
        // 2026-12-27 用户反馈：整轮会话没停时，让 Running 的圈一直转就够了。
        assert!(
            events.iter().all(|event| event["code"] != "stream_stall"),
            "回合还在跑时不应弹静默提示: {:?}",
            events
                .iter()
                .filter(|event| event["code"] == "stream_stall")
                .collect::<Vec<_>>()
        );
        // 客观观测仍要留痕（排障口径）：只是不打扰用户
        let level = manager
            .stall_state
            .lock()
            .unwrap()
            .get(&thread.id)
            .map(|watch| watch.level);
        assert_eq!(level, Some(2), "静默观测仍应记录（只记日志，不打断用户）");

        let client = manager.acp_clients.lock().unwrap().get(&thread.id).unwrap().0.clone();
        client.close().await;
        wait_turn(&manager, &task_id, 30).await;
    }

    #[test]
    fn stall_fault_only_when_the_agent_process_is_gone() {
        // 进程活着但安静 = 这轮还在跑，不打断用户；进程退了才是故障。
        assert!(
            stall_fault_text(125, true).is_none(),
            "agent 还活着时不该有提示"
        );
        let text = stall_fault_text(125, false).expect("进程退出应给出故障提示");
        assert!(text.contains("进程已退出"), "应说清是进程没了: {text}");
        assert!(text.contains("125"), "应带上静默时长: {text}");
        assert!(
            !text.contains("状态未知") && !text.contains("无流式内容"),
            "不要用「状态未知」这种像故障的措辞: {text}"
        );
    }

    #[tokio::test]
    async fn subagent_updates_stay_on_the_child_session() {
        // 子会话的更新必须留在子会话上：正文、工具调用、计划、配置都不能记到
        // 父会话头上（父子可以各有各的 call_001、计划、模型）。
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let script = home.path().join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, time
def send(p): sys.stdout.write(json.dumps(p, ensure_ascii=False)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); meth=m.get("method"); sid=(m.get("params") or {}).get("sessionId")
    if meth=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"parent-sess","configOptions":[{"id":"model","name":"Model","currentValue":"parent-model","options":[{"value":"parent-model","name":"Parent"}]}]}})
    elif meth=="session/prompt":
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"subagent_update","sessionId":"child-1","title":"测试调查员","description":"查平台差异","cwd":"/tmp/wt","capabilities":{"cancel":{}}}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"child-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"子会话在说话"}}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"child-1","update":{"sessionUpdate":"tool_call","toolCallId":"call_001","title":"子工具","status":"pending"}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"child-1","update":{"sessionUpdate":"plan_update","plan":{"type":"items","planId":"child-plan","entries":[{"content":"子计划","status":"pending"}]}}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"child-1","update":{"sessionUpdate":"config_option_update","configOptions":[{"id":"model","name":"Model","currentValue":"child-model","options":[{"value":"child-model","name":"Child"}]}]}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"父会话在说话"}}}})
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":sid,"update":{"sessionUpdate":"session_message","messageId":"msg-1","senderSessionId":"child-1","recipientSessionId":sid,"content":[{"type":"text","text":"子会话回报"}]}}})
        time.sleep(1)
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager
            .test_acp_override
            .lock()
            .unwrap()
            .replace(vec![script.to_string_lossy().into_owned()]);
        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager
            .start_turn(&thread.id, "派个子会话去查", &[])
            .unwrap();
        for _ in 0..60 {
            if !manager.subagents_for(&thread.id).is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let children = manager.subagents_for(&thread.id);
        assert_eq!(children.len(), 1, "父会话宣布的子会话要被登记");
        let child = &children[0];
        assert_eq!(child.session_id, "child-1");
        assert_eq!(child.title.as_deref(), Some("测试调查员"));
        assert_eq!(child.parent_session_id, "parent-sess");
        assert!(child.can_cancel, "capabilities.cancel 是对象才允许取消");

        let turn = manager.active_turn_for(&thread.id).expect("回合仍在跑");
        let parent_text: String = turn.assistant_text.lock().unwrap().join("");
        assert!(
            parent_text.contains("父会话在说话"),
            "父会话的正文要进父会话: {parent_text}"
        );
        assert!(
            !parent_text.contains("子会话在说话"),
            "子会话的正文不能并进父会话: {parent_text}"
        );
        assert!(
            child.preview.contains("子会话在说话"),
            "子会话的正文记在子会话上: {}",
            child.preview
        );

        let client = manager.acp_client(&thread.id).expect("连接还在");
        assert!(
            client.session_state().unfinished_tools.is_empty(),
            "子会话的工具调用不能算到父会话头上"
        );
        assert!(
            child.tools.iter().any(|tool| tool.id == "call_001"),
            "子会话的工具调用记在子会话上: {:?}",
            child.tools
        );

        assert!(
            manager.plans_for(&thread.id).is_empty(),
            "子会话的计划不是父会话的计划"
        );
        assert!(
            child.plans.iter().any(|plan| plan.plan_id == "child-plan"),
            "子会话的计划记在子会话上"
        );
        let options = client.config_options();
        assert_eq!(
            options[0].get("currentValue").and_then(|v| v.as_str()),
            Some("parent-model"),
            "子会话的配置不能覆盖父会话的模型胶囊"
        );

        let (events, _) = turn.snapshot_from(0);
        let note = events
            .iter()
            .find(|event| event["code"] == "session_message")
            .expect("会话间消息应进消息流");
        let note_text = note["text"].as_str().unwrap();
        assert!(note_text.contains("子会话回报"), "会话间消息要有正文: {note_text}");
        assert!(note_text.contains("child-1"), "会话间消息要标出发送方: {note_text}");
        assert!(
            !events.iter().any(|event| event["type"] == "text"
                && event["text"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("子会话回报")),
            "会话间消息不能混进助手正文（更不能显示成用户消息）"
        );
        wait_turn(&manager, &task_id, 30).await;
    }

    #[tokio::test]
    async fn reused_pending_session_still_streams_updates() {
        // 起始页选中 agent 会预建会话；工作目录相同才复用。复用时那一回合的
        // session/update 必须照样进消息流——漏挂更新回调的后果是整个回合的
        // 正文/工具被静默丢弃（实测 blocks=0、界面一片空白）。
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        // 预建会话的 cwd 取自 HOME：设成临时目录才能命中「工作目录相同」的复用路径
        let previous_home = std::env::var("HOME").ok();
        std::env::set_var("HOME", home.path());
        manager.prefetch_session("kimi-code");
        let mut prefetched = false;
        for _ in 0..80 {
            if manager.pending_sessions.lock().unwrap().contains_key("kimi-code") {
                prefetched = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(prefetched, "预建会话应就绪");
        let thread = create_kimi_thread(&manager, home.path());
        let task_id = manager
            .start_turn(&thread.id, "复用的会话也要有正文", &[])
            .unwrap();
        wait_turn(&manager, &task_id, 30).await;
        let messages = manager.store.thread_messages(&thread.id, 50).unwrap();
        let assistant_text: String = messages
            .iter()
            .filter(|message| message.role == "assistant")
            .map(|message| message.text.clone())
            .collect();
        if let Some(value) = previous_home {
            std::env::set_var("HOME", value);
        }
        assert!(
            assistant_text.contains("复用的会话也要有正文"),
            "复用的预建会话这一回合的正文必须进消息流: {assistant_text:?}"
        );
    }
}

#[cfg(unix)]
#[cfg(test)]
mod quota_avoid_tests {
    use super::*;
    use super::e2e_tests::{E2E_MUTEX, make_manager, overwrite_fake_agent_echo_prompt, wait_turn};
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn create_and_switch_auto_avoid_limited_agent_among_all_available() {
        let _guard = e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in ["kimi", "claude"] {
            let path = bin.join(name);
            std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let old_path = std::env::var("PATH").unwrap_or_default();
        struct Guard(String);
        impl Drop for Guard {
            fn drop(&mut self) {
                std::env::set_var("PATH", &self.0);
            }
        }
        let _pg = Guard(old_path);
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));

        let store = Arc::new(Store::open(&data.path().join("index.sqlite")).unwrap());
        let manager = ChatManager::new(store, Some(data.path().join("chat_uploads")), true, false);

        let future_reset = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as f64)
            + 3600.0;
        std::fs::write(
            crate::quota::state_path(data.path()),
            serde_json::json!({
                "kimi-code": { "limited": true, "resets_at": future_reset, "windows": {} }
            })
            .to_string(),
        )
        .unwrap();

        let picked = manager.pick_available_agent("kimi-code").unwrap();
        assert_eq!(picked, "claude-code", "kimi 受限且 claude 可用时必须自动选 claude");

        let thread = manager
            .create_thread(
                "kimi-code",
                Some(&work.path().to_string_lossy()),
                None,
                &Default::default(),
                true,
            )
            .unwrap();
        assert_eq!(thread.source, "claude-code", "respect_quota=true 的新建对话应避让到 claude");

        // 反向：claude 受限时，显式切换到 claude 自动避让到 kimi（不再报 rate-limited）
        std::fs::write(
            crate::quota::state_path(data.path()),
            serde_json::json!({
                "claude-code": { "limited": true, "resets_at": future_reset, "windows": {} }
            })
            .to_string(),
        )
        .unwrap();
        let switched = manager.set_thread_agent(&thread.id, "claude-code").unwrap();
        assert_eq!(switched.source, "kimi-code", "目标 Agent 受限时换 Agent 自动挑未受限者");

        // 全部受限：明确报错而非静默选受限者
        let all_limited: serde_json::Map<String, Value> = chat_backends()
            .keys()
            .map(|k| {
                (
                    k.to_string(),
                    serde_json::json!({ "limited": true, "resets_at": future_reset, "windows": {} }),
                )
            })
            .collect();
        std::fs::write(
            crate::quota::state_path(data.path()),
            serde_json::Value::Object(all_limited).to_string(),
        )
        .unwrap();
        let err = manager.pick_available_agent("kimi-code").unwrap_err().to_string();
        assert!(err.contains("rate-limited"), "全受限时给出明确错误：{err}");
    }

    fn write_stub_exe(home: &Path, name: &str) {
        let path = home.join("bin").join(name);
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn seed_session_with_log(
        manager: &Arc<ChatManager>,
        source: &str,
        session_id: &str,
        workdir: &Path,
        log_path: &Path,
        updated_at: &str,
    ) {
        std::fs::write(log_path, "{\"type\":\"raw\"}\n").unwrap();
        manager
            .store
            .replace_source(
                source,
                &[crate::models::ActivitySession {
                    source: source.to_string(),
                    session_id: session_id.to_string(),
                    workdir: workdir.to_string_lossy().into_owned(),
                    updated_at: updated_at.to_string(),
                    workdir_normalized: crate::models::normalize_path(&workdir.to_string_lossy()),
                    title: Some(format!("会话-{session_id}")),
                    title_source: "native".to_string(),
                    created_at: None,
                    additions: None,
                    deletions: None,
                    files_changed: None,
                    source_locator: log_path.to_string_lossy().into_owned(),
                    resume_kind: "cli".to_string(),
                    resume_ref: Some(session_id.to_string()),
                    source_missing: false,
                    archived: false,
                    adapter_version: 1,
                    source_fingerprint: "fp".to_string(),
                    last_scanned_at: updated_at.to_string(),
                    group_id: None,
                }],
                None,
                updated_at,
            )
            .unwrap();
    }

    fn git_repo_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let ok = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok, "git init 失败");
        dir
    }

    #[tokio::test]
    async fn switch_agent_delivers_map_inline_summary_and_attaches_both_files() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_echo_prompt(home.path());
        write_stub_exe(home.path(), "mcode");
        let repo = git_repo_dir();
        let repo_norm = crate::models::normalize_path(&repo.path().to_string_lossy());
        let now = crate::store::utc_now();
        manager.store.upsert_project_meta(&crate::projects::ProjectMeta {
            root_path: repo_norm,
            name: None,
            pinned: false,
            archived: false,
            default_source: None,
            manual: true,
            hidden: false,
            created_at: now.clone(),
            updated_at: now,
        }).unwrap();
        let native_log = repo.path().join("native-kimi.jsonl");
        seed_session_with_log(
            &manager,
            "kimi-code",
            "kimi-native-100",
            repo.path(),
            &native_log,
            "2026-12-26T07:00:00+00:00",
        );

        let thread = manager
            .create_thread(
                "kimi-code",
                Some(&repo.path().to_string_lossy()),
                None,
                &Default::default(),
                false,
            )
            .unwrap();
        manager.store.set_thread_acp_session(&thread.id, Some("kimi-native-100")).unwrap();
        for (role, text) in [
            ("user", "需求A-实现徽章功能"),
            ("assistant", "结论B-已改三处核心文件"),
        ] {
            manager
                .store
                .append_chat_message(&thread.id, role, text, &crate::store::utc_now(), None, "", None)
                .unwrap();
        }

        manager.set_thread_agent(&thread.id, "minimax-code").unwrap();
        let dir = manager.uploads_root().join(&thread.id);
        let map_path = dir.join("context-map.md");
        assert!(map_path.is_file(), "切换后应生成 context-map.md");
        assert!(dir.join("session-index.md").is_file(), "切换后应生成 session-index.md");
        let map_text = std::fs::read_to_string(&map_path).unwrap();
        assert!(map_text.contains(&native_log.to_string_lossy().to_string()), "地图应列当前卸任原生底稿路径");
        // 换 agent 后新 agent 最缺的是「别的 agent 把记忆与历史放在哪」——
        // 索引必须落到项目记忆目录，并在地图里点名。
        let agent_index = repo.path().join(".session-trail").join("agent-index.md");
        assert!(agent_index.is_file(), "换 agent 应在项目记忆目录生成位置索引");
        assert!(
            map_text.contains("各 Agent 在本项目的记忆与历史位置"),
            "地图应带各 agent 位置段：{map_text}"
        );
        assert!(
            map_text.contains(&agent_index.to_string_lossy().to_string()),
            "地图应指向索引文件：{map_text}"
        );

        let task_id = manager.start_turn(&thread.id, "接着往下做", &[]).unwrap();
        wait_turn(&manager, &task_id, 30).await;
        let messages = manager.store.thread_messages(&thread.id, 100).unwrap();
        let reply1 = messages.iter().filter(|m| m.role == "assistant").last().unwrap().text.clone();
        assert!(reply1.contains("你刚接手本线程"), "首轮带接手说明：{reply1}");
        assert!(reply1.contains("context-map.md") && reply1.contains("thread-history.md"), "首轮带两个上下文附件：{reply1}");
        assert!(reply1.contains("需求A-实现徽章功能") && reply1.contains("结论B-已改三处核心文件"), "首轮 prompt 内联近期主线：{reply1}");
        let proj_md = repo.path().join(".session-trail").join("PROJECT.md");
        assert!(proj_md.is_file(), "切换在项目内初始化三件套");
        assert!(reply1.contains(&proj_md.to_string_lossy().to_string()), "首轮 prompt 内联三件套绝对路径：{reply1}");
        assert!(reply1.contains(&native_log.to_string_lossy().to_string()), "首轮 prompt 内联原生底稿路径：{reply1}");
        assert!(
            reply1.contains("agent-index.md"),
            "首轮 prompt 应带上各 agent 位置索引：{reply1}"
        );

        let task2 = manager.start_turn(&thread.id, "第二轮只发原话", &[]).unwrap();
        wait_turn(&manager, &task2, 30).await;
        let messages2 = manager.store.thread_messages(&thread.id, 100).unwrap();
        let reply2 = messages2.iter().filter(|m| m.role == "assistant").last().unwrap().text.clone();
        assert!(reply2.contains("第二轮只发原话"), "第二轮正常送达用户原话：{reply2}");
        assert!(!reply2.contains("你刚接手本线程"), "第二轮不再重复接手说明：{reply2}");
        assert!(!reply2.contains("需求A-实现徽章功能"), "第二轮不再重复内联速览：{reply2}");
    }

    #[tokio::test]
    async fn switch_agent_twice_accumulates_native_sources_without_seed_noise() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        overwrite_fake_agent_echo_prompt(home.path());
        write_stub_exe(home.path(), "mcode");
        write_stub_exe(home.path(), "codebuddy");
        let repo = git_repo_dir();
        let log1 = repo.path().join("native-first-1.jsonl");
        let log2 = repo.path().join("native-second-2.jsonl");
        seed_session_with_log(&manager, "kimi-code", "native-first-1", repo.path(), &log1, "2026-12-26T06:00:00+00:00");
        seed_session_with_log(&manager, "minimax-code", "native-second-2", repo.path(), &log2, "2026-12-26T07:00:00+00:00");

        let thread = manager
            .create_thread(
                "kimi-code",
                Some(&repo.path().to_string_lossy()),
                None,
                &Default::default(),
                false,
            )
            .unwrap();
        manager.store.set_thread_acp_session(&thread.id, Some("native-first-1")).unwrap();
        manager
            .store
            .append_chat_message(&thread.id, "user", "第一轮的问题", &crate::store::utc_now(), None, "", None)
            .unwrap();

        manager.set_thread_agent(&thread.id, "minimax-code").unwrap();
        let t1 = manager.start_turn(&thread.id, "第一跳接手后回复", &[]).unwrap();
        wait_turn(&manager, &t1, 30).await;
        // 模拟第二任也建立了原生会话（覆盖假 ACP 的 session id 以便映射到底稿文件）
        manager.store.set_thread_acp_session(&thread.id, Some("native-second-2")).unwrap();

        manager.set_thread_agent(&thread.id, "codebuddy").unwrap();
        let t2 = manager.start_turn(&thread.id, "第二跳请继续", &[]).unwrap();
        wait_turn(&manager, &t2, 30).await;

        let dir = manager.uploads_root().join(&thread.id);
        let map_text = std::fs::read_to_string(dir.join("context-map.md")).unwrap();
        assert!(map_text.contains(&log1.to_string_lossy().to_string()), "二次切换地图保留第一跳底稿");
        assert!(map_text.contains(&log2.to_string_lossy().to_string()), "二次切换地图记录第二跳底稿");
        let hist = std::fs::read_to_string(dir.join("thread-history.md")).unwrap();
        assert!(!hist.contains("\n\n你刚接手本线程（此前由"), "导出的历史文件不应混入系统接手种子正文：{hist}");
        assert_eq!(hist.matches("## [用户]").count(), 2, "两条真实用户消息，不含种子用户消息：{hist}");

        let messages = manager.store.thread_messages(&thread.id, 200).unwrap();
        let reply = messages.iter().filter(|m| m.role == "assistant").last().unwrap().text.clone();
        assert!(reply.contains("第二跳请继续"), "第三任正常收到用户原话：{reply}");
        assert!(reply.contains("此前由 minimax-code 处理"), "第三任接手说明显示上一任 agent：{reply}");
        assert!(reply.contains("context-map.md") && reply.contains("thread-history.md"), "第三任仍拿到最新上下文附件：{reply}");
    }
}


#[cfg(test)]
mod post_turn_tool_detail_tests {
    use super::*;
    use super::e2e_tests::{E2E_MUTEX, create_kimi_thread, make_manager, wait_turn};

    #[test]
    fn tool_args_summary_prefers_command_and_falls_back_to_json() {
        // bash 的 command 直给
        assert_eq!(
            tool_args_summary(Some(&json!({ "command": "ls -la /tmp", "description": "列目录" }))),
            "ls -la /tmp"
        );
        // 无 command 的结构化入参折成紧凑 JSON
        assert_eq!(
            tool_args_summary(Some(&json!({ "path": "src/main.rs", "line": 12 }))),
            r#"{"line":12,"path":"src/main.rs"}"#
        );
        // 字符串入参原样给
        assert_eq!(tool_args_summary(Some(&json!("echo hi"))), "echo hi");
        // 缺省 / 空对象 / 空字符串都不硬凑
        assert_eq!(tool_args_summary(None), "");
        assert_eq!(tool_args_summary(Some(&json!({}))), "");
        assert_eq!(tool_args_summary(Some(&json!("  "))), "");
        // 超长入参截断防止单行撑爆界面
        let long = "x".repeat(400);
        let summary = tool_args_summary(Some(&json!({ "command": long })));
        assert!(summary.chars().count() <= 301, "summary 过长：{}", summary.len());
        assert!(summary.ends_with('…'));
    }

    #[test]
    fn post_turn_record_stores_command_output_tail_and_tool_updated_at() {
        let mut act = PostTurnActivity::new();
        let long_out = format!("HEAD_PART_{}", "x".repeat(2600));
        act.record(&json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "t1",
            "title": "Running: cargo test",
            "kind": "execute",
            "status": "in_progress",
            "rawInput": { "command": "cargo test --offline context_map" },
            "content": [{ "type": "content", "content": { "type": "text", "text": long_out } }]
        }));
        assert_eq!(act.tools.len(), 1);
        let t0 = &act.tools[0];
        assert_eq!(t0["command"].as_str().unwrap_or(""), "cargo test --offline context_map");
        assert_eq!(t0["command"].as_str().unwrap_or("").is_empty(), false);
        assert_eq!(t0["status"].as_str().unwrap_or(""), "in_progress");
        let out = t0["output"].as_str().unwrap_or("");
        assert!(out.len() <= 2100 && out.len() >= 1950, "output 应保留尾部约 2000 字：len={}", out.len());
        assert!(!out.contains("HEAD_PART_"), "超长 output 应保留尾部而非头部");
        assert!(t0["updated_at"].as_str().map(|s| !s.is_empty()).unwrap_or(false));

        // 后续仅状态更新（无 command / 空 content）不清掉已有命令与输出
        act.record(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "t1",
            "status": "in_progress",
            "content": []
        }));
        assert_eq!(act.tools[0]["command"].as_str().unwrap_or(""), "cargo test --offline context_map");
        assert!(act.tools[0]["output"].as_str().unwrap_or("").len() >= 1950);

        // 收到非空的新输出则更新为最新尾部
        act.record(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "t1",
            "status": "in_progress",
            "content": [{ "type": "content", "content": { "type": "text", "text": "NEW_TAIL_RESULT_OK" } }]
        }));
        assert_eq!(act.tools[0]["output"].as_str().unwrap_or(""), "NEW_TAIL_RESULT_OK");
        assert_eq!(
            act.tools[0]["command"].as_str().unwrap_or(""),
            "cargo test --offline context_map",
            "无 rawInput 的 tool_call_update content 是输出而非命令，不得覆盖原 command"
        );
    }

    #[test]
    fn post_turn_summaries_filter_terminal_tools_and_expose_quiet_secs() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let tid = "thread-bg-test";

        // 两个回合外工具：一个 running，一个随后 completed
        manager.record_post_turn_update(tid, &json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "bg-run",
            "title": "Running: python3 worker.py",
            "kind": "execute",
            "status": "in_progress",
            "rawInput": { "command": "python3 worker.py" }
        }));
        manager.record_post_turn_update(tid, &json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "bg-done",
            "title": "Running: sleep 1",
            "kind": "execute",
            "status": "in_progress"
        }));
        manager.record_post_turn_update(tid, &json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "bg-done",
            "status": "completed"
        }));

        let status = manager.post_turn_status(tid).expect("回合外状态存在");
        let tools = status["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1, "已完成工具不应再列为未收束工具：{tools:?}");
        assert_eq!(tools[0]["id"].as_str().unwrap_or(""), "bg-run");
        assert_eq!(tools[0]["command"].as_str().unwrap_or(""), "python3 worker.py");
        assert!(status["quiet_secs"].as_u64().is_some(), "应暴露 quiet_secs 供前端判断静默时长：{status}");

        let summaries = manager.post_turn_summaries();
        let item = summaries.iter().find(|s| s["id"].as_str() == Some(tid)).expect("summaries 含该线程");
        assert_eq!(item["tools"].as_array().unwrap().len(), 1);
        assert!(item["quiet_secs"].as_u64().is_some());
    }

    #[tokio::test]
    async fn acp_child_process_receives_thread_scoped_tmpdir_and_delete_cleans_it() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let script = home.path().join("bin").join("kimi");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys, os
def send(p): sys.stdout.write(json.dumps(p)+"\n"); sys.stdout.flush()
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    m=json.loads(line); rid=m.get("id"); meth=m.get("method")
    if meth=="initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth=="session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"tmp-env-sess"}})
    elif meth=="session/prompt":
        val = os.environ.get("TMPDIR", "UNSET")
        send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"TMPDIR_IS:"+val}}}})
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
    elif rid is not None: send({"jsonrpc":"2.0","id":rid,"result":{}})
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        manager.test_acp_override.lock().unwrap().replace(vec![script.to_string_lossy().into_owned()]);

        let thread = create_kimi_thread(&manager, home.path());
        let expected_tmp = manager.scoped_tmp_dir_path(&format!("thread:{}", thread.id)).unwrap();
        let task_id = manager.start_turn(&thread.id, "probe tmpdir", &[]).unwrap();
        wait_turn(&manager, &task_id, 30).await;

        let messages = manager.store.thread_messages(&thread.id, 20).unwrap();
        let assistant_text = messages.iter().filter(|m| m.role == "assistant").map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n");
        assert!(
            assistant_text.contains(&format!("TMPDIR_IS:{}", expected_tmp.display())),
            "ACP 子进程应看到本线程专属 TMPDIR：期望 {expected_tmp:?}，实际回复：{assistant_text}"
        );
        assert!(expected_tmp.is_dir(), "回合后临时目录仍存在供后台任务使用");
        assert!(manager.store.thread_messages(&thread.id, 20).unwrap().iter().any(|m| m.role == "assistant"));

        manager.delete_thread(&thread.id).unwrap();
        assert!(!expected_tmp.exists(), "删除对话后其临时目录应一并清理");
    }

    #[test]
    fn per_thread_tmp_dir_is_isolated_under_data_dir_and_applied_to_env() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let expected_base = data.path().join("tmp");

        let d1 = manager.prepare_scoped_tmp_dir("thread:th-1").expect("应能创建线程临时目录");
        let d2 = manager.prepare_scoped_tmp_dir("thread:th-2").expect("第二线程临时目录");
        assert_ne!(d1, d2, "不同 scope 必须用不同目录");
        assert!(d1.starts_with(&expected_base), "临时目录必须在 data_dir/tmp 下（不在 /tmp 根下）：{d1:?}");
        assert!(d1.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&d1).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "agent 临时目录权限应为 0700");
        }

        let traversal = manager.prepare_scoped_tmp_dir("thread:../../evil").unwrap();
        assert!(traversal.starts_with(&expected_base), "恶意 scope 不得路径穿越出 tmp 根");
        assert!(traversal != expected_base);

        let mut env = HashMap::from([("TMPDIR".to_string(), "/tmp".to_string()), ("KEEP".to_string(), "1".to_string())]);
        manager.apply_scoped_tmp_env(&mut env, "thread:th-1");
        assert_eq!(env.get("TMPDIR").map(String::as_str), d1.to_str());
        assert_eq!(env.get("KEEP").map(String::as_str), Some("1"), "其他环境变量不受影响");
    }

    #[test]
    fn session_info_title_does_not_overwrite_user_title_with_system_note_prefix() {
        assert!(!should_apply_session_info_title("（系统说明：以下是本机提供的本项目共享记忆路径与最近工作摘要……"));
        assert!(!should_apply_session_info_title("  (系统说明: 以下是项目记忆"));
        assert!(should_apply_session_info_title("我们的项目需要支持小米的mimo智能体"));
    }

    #[test]
    fn background_subagent_never_stores_arg_json_as_command_or_output() {
        let mut act = PostTurnActivity::new();
        act.record(&json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "sa-1",
            "title": "Agent",
            "kind": "other",
            "status": "pending",
            "content": [{ "type": "content", "content": { "type": "text", "text": "" } }]
        }));
        assert_eq!(act.tools.len(), 1);
        assert_eq!(act.tools[0]["is_subagent"].as_bool(), Some(true));

        act.record(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "sa-1",
            "status": "in_progress",
            "content": [{ "type": "content", "content": { "type": "text", "text": "{\"subagent_type\":\"explore" } }]
        }));
        assert_eq!(act.tools[0]["output"].as_str().unwrap_or(""), "");
        assert_eq!(act.tools[0]["command"].as_str().unwrap_or(""), "");

        act.record(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "sa-1",
            "title": "Launching background explore agent: probe sub",
            "kind": "other",
            "status": "in_progress",
            "rawInput": {
                "subagent_type": "explore",
                "description": "probe sub",
                "prompt": "Run Bash sleep 20 and report",
                "run_in_background": true
            },
            "content": [{ "type": "content", "content": { "type": "text", "text": "{\"subagent_type\":\"explore\"}" } }]
        }));
        let tool = &act.tools[0];
        assert_eq!(tool["is_subagent"].as_bool(), Some(true));
        assert_eq!(tool["subagent_type"].as_str(), Some("explore"));
        assert_eq!(tool["description"].as_str(), Some("probe sub"));
        assert_eq!(tool["prompt"].as_str(), Some("Run Bash sleep 20 and report"));
        assert_eq!(tool["run_in_background"].as_bool(), Some(true));
        assert_eq!(tool["command"].as_str().unwrap_or(""), "");
        assert_eq!(tool["output"].as_str().unwrap_or(""), "");

        act.record(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "sa-1",
            "status": "in_progress",
            "content": [{ "type": "content", "content": { "type": "text", "text": "interim non-summary chunk" } }]
        }));
        let tools = act.unfinished_tools();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["is_subagent"].as_bool(), Some(true));
        assert_eq!(tools[0]["subagent_type"].as_str(), Some("explore"));
        assert_eq!(tools[0]["output"].as_str().unwrap_or(""), "");
        assert_eq!(tools[0]["command"].as_str().unwrap_or(""), "");
    }

    #[test]
    fn subagent_terminal_summary_cleaned_and_claude_task_recognized() {
        let mut act = PostTurnActivity::new();
        act.record(&json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "claude-task-1",
            "title": "审查代码",
            "kind": "think",
            "status": "in_progress",
            "rawInput": { "subagent_type": "general-purpose", "description": "审查代码", "prompt": "Review src and report issues" },
            "content": [{ "type": "content", "content": { "type": "text", "text": "Review src and report issues" } }]
        }));
        assert_eq!(act.tools[0]["is_subagent"].as_bool(), Some(true));
        assert_eq!(act.tools[0]["subagent_type"].as_str(), Some("general-purpose"));
        assert_eq!(act.tools[0]["prompt"].as_str(), Some("Review src and report issues"));
        assert_eq!(act.tools[0]["command"].as_str().unwrap_or(""), "");
        assert_eq!(act.tools[0]["output"].as_str().unwrap_or(""), "", "Claude Task 的 prompt 不能被当成工具输出");

        act.record(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "claude-task-1",
            "status": "completed",
            "rawOutput": "agent_id: agent-0\nactual_subagent_type: explore\nstatus: completed\n\n[summary]\nFINAL_SUB_SUMMARY\n\nresume_hint: Continue with Agent(resume=\"agent-0\")"
        }));
        assert!(act.unfinished_tools().is_empty());
        assert_eq!(act.tools[0]["output"].as_str(), Some("FINAL_SUB_SUMMARY"));
        assert_eq!(act.tools[0]["subagent_type"].as_str(), Some("general-purpose"));
    }

    #[test]
    fn post_turn_status_exposes_persisted_revision_and_message_id_until_settled_in_db() {
        let _guard = E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let manager = make_manager(home.path(), data.path());
        let tid = "thread-post-turn-sync";

        manager.record_post_turn_update(tid, &json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "POST_PART_ONE " }
        }));
        let st1 = manager.post_turn_status(tid).expect("活动条目存在");
        assert_eq!(st1["message_id"].as_i64(), None, "尚未落库时 message_id 为 null");
        assert_eq!(st1["persisted_revision"].as_u64(), Some(0));

        manager.flush_post_turn_activities();
        let st2 = manager.post_turn_status(tid).expect("非静默不应移出");
        let mid = st2["message_id"].as_i64().expect("首次落库后应有 message_id");
        assert_eq!(st2["persisted_revision"].as_u64(), Some(1));

        manager.record_post_turn_update(tid, &json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "POST_PART_TWO" }
        }));
        manager.flush_post_turn_activities();
        let st3 = manager.post_turn_status(tid).expect("仍在活动");
        assert_eq!(st3["persisted_revision"].as_u64(), Some(2), "每次原地更新落库后版本号递增");
        assert_eq!(st3["message_id"].as_i64(), Some(mid), "原地更新复用同一消息行 id");
        let summaries = manager.post_turn_summaries();
        let sum = summaries.iter().find(|s| s["id"].as_str() == Some(tid)).expect("summaries 含该线程");
        assert_eq!(sum["persisted_revision"].as_u64(), Some(2));
        assert_eq!(sum["message_id"].as_i64(), Some(mid));

        // 强制触发收束（idle_limit=0）：条目移出列表之前，终写必须已经落库可读
        manager.flush_post_turn_activities_with_idle(Duration::ZERO);
        assert!(manager.post_turn_status(tid).is_none(), "收束后活动列表应移除该线程");
        assert!(manager.post_turn_summaries().iter().all(|s| s["id"].as_str() != Some(tid)));
        let rows = manager.store.thread_messages(tid, 10).unwrap();
        let last = rows.iter().rev().find(|m| m.role == "assistant").expect("已落库 assistant 行");
        assert_eq!(last.id, mid);
        assert!(last.text.contains("POST_PART_ONE") && last.text.contains("POST_PART_TWO"));
        assert!(last.duration_ms.is_some(), "收束终写应已写入 duration_ms");
    }

    #[test]
    fn system_block_preserves_stall_seconds_for_static_rerender() {
        let turn = Turn::new();
        turn.emit(json!({
            "type": "system",
            "code": "stream_stall",
            "n": 120,
            "text": "已 120 秒无流式更新，agent 可能仍在后台执行长任务。",
        }));
        let blocks = turn.blocks.lock().unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["code"].as_str(), Some("stream_stall"));
        assert_eq!(blocks[0]["n"].as_u64(), Some(120), "落库块必须保留秒数，否则重渲染显示为「已 秒」");
    }

}

#[cfg(test)]
mod usage_tests {
    use super::*;

    /// 上下文用量只认 agent 明确上报的数字（P0-2）：
    /// 没上报就不记（界面隐藏容量条），上报了才按线程存。
    #[test]
    fn usage_update_is_recorded_per_thread_and_absent_without_report() {
        let data = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&data.path().join("index.sqlite")).unwrap());
        let manager = ChatManager::new(store, None, false, false);

        // agent 没上报：整条缺省，界面据此隐藏容量条
        assert!(manager.usage_for("t1").is_none());

        manager.record_usage(
            "t1",
            &json!({
                "sessionUpdate": "usage_update",
                "usage": {"totalTokens": 4096}
            }),
        );
        let usage = manager.usage_for("t1").expect("应记录用量");
        assert_eq!(usage.used, Some(4096));
        assert_eq!(usage.size, None, "agent 未报上限就不臆造上限");

        // 线程之间互不串味
        assert!(manager.usage_for("t2").is_none());

        // 非 usage_update 的更新不写用量
        manager.record_usage(
            "t1",
            &json!({
                "sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": "hi"}
            }),
        );
        assert_eq!(manager.usage_for("t1").unwrap().used, Some(4096));

        // usage_update 但没有可解析数字：仍然不记（不落 0）
        manager.record_usage(
            "t3",
            &json!({
                "sessionUpdate": "usage_update",
                "usage": {}
            }),
        );
        assert!(manager.usage_for("t3").is_none());
    }
}

#[cfg(test)]
mod available_commands_tests {
    use super::*;

    /// 斜杠命令只认 agent 自己广播过的条目，且按线程隔离。
    #[test]
    fn agent_advertised_commands_are_recorded_per_thread() {
        let data = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&data.path().join("index.sqlite")).unwrap());
        let manager = ChatManager::new(store, None, false, false);

        // agent 没广播 → 空（不臆造一份"通用命令表"）
        assert!(manager.thread_available_commands("t1").is_empty());

        manager.record_available_commands(
            "t1",
            &json!({
                "sessionUpdate": "available_commands_update",
                "availableCommands": [
                    {"name": "compact", "description": "Compact the conversation context"},
                    {"name": "usage"}
                ]
            }),
        );
        let commands = manager.thread_available_commands("t1");
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0].name, "compact");
        assert_eq!(commands[1].description, None);

        // 线程之间互不串味
        assert!(manager.thread_available_commands("t2").is_empty());

        // 非命令广播不写入
        manager.record_available_commands(
            "t1",
            &json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "hi"}}),
        );
        assert_eq!(manager.thread_available_commands("t1").len(), 2);
    }
}

#[cfg(test)]
mod steer_segment_tests {
    use super::*;

    #[test]
    fn steer_segment_splits_continuous_text_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&dir.path().join("i.sqlite")).unwrap());
        let th: ChatThread = serde_json::from_value(json!({
            "id":"seg-t","source":"kimi-code","title":"段测试","workdir":"/tmp",
            "created_at":"t0","updated_at":"t0"
        })).unwrap();
        store.create_thread(&th).unwrap();
        store.append_chat_message(&th.id, "user", "主问题", "t1", None, "", None).unwrap();
        let turn = Turn::new();
        *turn.thread_id.lock().unwrap() = th.id.clone();
        turn.attach_store(store.clone());
        let (row_id, row_seq) = store.append_segment_message(&th.id, &turn.task_id, "", "t1", "", None, false).unwrap();
        {
            let mut st = turn.persist_state.lock().unwrap();
            st.row_id = Some(row_id); st.row_seq = Some(row_seq);
        }
        turn.emit_text("前半", false, true);
        assert!(store.thread_messages(&th.id, 20).unwrap().iter().any(|m| m.text.contains("前半")), "SSE 前必须已持久");
        let steer_mid = store.append_steer_message(&th.id, "插话内容", "t2", None).unwrap();
        assert!(turn.place_steer_and_roll_segment(&store, &th.id, steer_mid));
        assert!(!turn.place_steer_and_roll_segment(&store, &th.id, steer_mid), "重复消费回调不得二次切段");
        turn.emit_text("后半", false, true);
        turn.emit_text("，继续", false, true);
        turn.flush_persist(&store, &th.id, true, Some(100));
        let msgs = store.thread_messages(&th.id, 30).unwrap();
        let texts: Vec<&str> = msgs.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, vec!["主问题", "前半", "插话内容", "后半，继续"], "seq ordered texts: {texts:?}");
        let seqs: Vec<i64> = msgs.iter().map(|m| m.timeline_seq.unwrap()).collect();
        assert!(seqs.windows(2).all(|w| w[0] < w[1]));
        assert!(turn.blocks.lock().unwrap().len() >= 1, "切分后新段只含新段块");
        assert!(turn.blocks.lock().unwrap().iter().all(|b| !b["text"].as_str().unwrap_or("").contains("前半")));
    }

    #[test]
    fn steer_segment_delivery_mode_matrix() {
        assert_eq!(ChatManager::steer_delivery_mode("codebuddy"), "native_steer");
        assert_eq!(ChatManager::steer_delivery_mode("claude-code"), "concurrent_prompt");
        assert_eq!(ChatManager::steer_delivery_mode("minimax-code"), "concurrent_prompt");
        assert_eq!(ChatManager::steer_delivery_mode("mimo-code"), "concurrent_prompt");
        assert_eq!(ChatManager::steer_delivery_mode("codex"), "concurrent_prompt");
        assert_eq!(ChatManager::steer_delivery_mode("kimi-code"), "queue_turn");
        assert_eq!(ChatManager::steer_delivery_mode("unknown-agent"), "queue_turn");
        let _turn_live: fn(&Turn, Value) = Turn::emit_live_only; let _ = _turn_live;
    }
}
