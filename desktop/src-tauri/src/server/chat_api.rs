//! server._chat_* 的 Rust 对应物：应用内聊天全套端点 + SSE 流。

use std::collections::HashMap;

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::sse::Event as SseEvent;
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_core::Stream;
use serde_json::Value;
use std::convert::Infallible;

use super::SharedState;

fn chat_unavailable() -> Response {
    let mut response = (
        StatusCode::CONFLICT,
        Json(serde_json::json!({"status": "unavailable", "message": "chat disabled"})),
    )
        .into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

pub(super) fn chat_error(message: &str) -> Response {
    let mut payload = serde_json::json!({"status": "unavailable", "message": message});
    // 错误码化（阶段 1，渐进）：已知错误串补稳定 code，前端按 errcode.* 显示本地化文案。
    // 键必须与 manager.rs 里的错误字面量保持一致。
    if let Some(code) = error_code_for(message) {
        payload["code"] = Value::from(code);
    }
    let mut response = (StatusCode::CONFLICT, Json(payload)).into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

/// manager 错误串 → 稳定错误码
fn error_code_for(message: &str) -> Option<&'static str> {
    match message {
        "thread not found" => Some("thread_not_found"),
        "steer not found" => Some("steer_not_found"),
        "steer already sent" => Some("steer_already_sent"),
        "attachment not found" => Some("attachment_not_found"),
        "workdir does not exist" => Some("workdir_missing"),
        "session not found" => Some("session_not_found"),
        "overlay not found" => Some("overlay_not_found"),
        "overlay ref corrupted" => Some("overlay_corrupted"),
        "no underlay layers for this workdir" | "overlay has no layers" => {
            Some("overlay_no_layers")
        }
        "chat unsupported for source" => Some("source_unsupported"),
        "all available agents are currently rate-limited" => Some("all_agents_rate_limited"),
        _ => None,
    }
}

fn invalid_request() -> Response {
    let mut response = (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({"error": "invalid request"})),
    )
        .into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

fn one(query: &HashMap<String, Vec<String>>, key: &str) -> Result<Option<String>, Response> {
    match query.get(key) {
        None => Ok(None),
        Some(values) if values.len() == 1 => {
            if values[0].len() > 1000 {
                Err(invalid_request())
            } else {
                Ok(Some(values[0].clone()))
            }
        }
        Some(_) => Err(invalid_request()),
    }
}

fn payload_object(body: &axum::extract::Json<Value>) -> Result<&serde_json::Map<String, Value>, Response> {
    body.0.as_object().ok_or_else(invalid_request)
}

fn str_field<'a>(
    payload: &'a serde_json::Map<String, Value>,
    key: &str,
    max_len: usize,
) -> Result<&'a str, Response> {
    match payload.get(key).and_then(Value::as_str) {
        Some(value) if !value.is_empty() && value.len() <= max_len => Ok(value),
        _ => Err(invalid_request()),
    }
}

fn optional_str_field<'a>(
    payload: &'a serde_json::Map<String, Value>,
    key: &str,
    max_len: usize,
) -> Result<Option<&'a str>, Response> {
    match payload.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if value.len() <= max_len => Ok(Some(value.as_str())),
        _ => Err(invalid_request()),
    }
}

#[allow(dead_code)] // 无 runtime 时兜底
pub async fn chat_capabilities() -> Response {
    json_response(serde_json::json!({ "agents": [] }))
}

pub async fn chat_capabilities_real(State(state): State<SharedState>) -> Response {
    let mut agents = state
        .runtime
        .chat
        .as_ref()
        .map(|chat| Value::Array(chat.capabilities()))
        .unwrap_or_else(|| Value::Array(Vec::new()));
    // 额度油表（阶段 1 接线）：本机 quota 快照按 source 挂到对应 agent。
    // 无快照的 agent 保持无 quota 字段（诚实缺省：无信息 ≠ 正常）。
    if let (Some(data_dir), Some(agent_list)) =
        (state.runtime.data_dir.as_ref(), agents.as_array_mut())
    {
        let snapshot = crate::quota::snapshot(data_dir, None);
        for agent in agent_list.iter_mut() {
            let source = agent
                .get("source")
                .and_then(Value::as_str)
                .map(String::from);
            if let (Some(source), Some(object)) = (source, agent.as_object_mut()) {
                object.insert("steer_mode".to_string(), Value::from(crate::chat::manager::ChatManager::steer_delivery_mode(&source)));
                if let Some(entry) = snapshot.get(&source) {
                    object.insert("quota".to_string(), entry.clone());
                }
            }
        }
    }
    json_response(serde_json::json!({ "agents": agents }))
}

pub async fn chat_threads_read(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(thread_id) = body.get("thread_id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
        return json_response(serde_json::json!({ "error": "invalid thread_id", "code": "invalid_request" }));
    };
    let Some(chat) = state.runtime.chat.as_ref() else { return chat_unavailable(); };
    if chat.get_thread(thread_id).is_err() {
        return chat_error("thread not found");
    }
    let up_to = body.get("up_to_seq").and_then(Value::as_i64);
    if up_to.map(|n| n < 0).unwrap_or(false) {
        return json_response(serde_json::json!({ "error": "invalid up_to_seq", "code": "invalid_request" }));
    }
    match state.runtime.store.mark_thread_read(thread_id, up_to) {
        Ok((seq, unread)) => json_response(serde_json::json!({ "last_read_timeline_seq": seq, "unread": unread })),
        Err(_) => json_response(serde_json::json!({ "error": "store error" })),
    }
}

pub async fn chat_threads(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    // ?hidden=true 只看隐藏线程（侧栏「已隐藏对话」恢复面板）
    let hidden_only = query
        .get("hidden")
        .and_then(|values| values.last())
        .map(|value| value == "true" || value == "1")
        .unwrap_or(false);
    // P1-3 分页参数：?project=<root|none>&limit=&offset=
    // 不带 project / limit ⇒ 与改前完全一致（全量 + 现有富化），左栏与搜索路径零回归。
    let project_filter = query
        .get("project")
        .and_then(|values| values.last())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let limit = query
        .get("limit")
        .and_then(|values| values.last())
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|value| *value > 0)
        .map(|value| value.min(500));
    let offset = query
        .get("offset")
        .and_then(|values| values.last())
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0)
        .max(0);
    // 取可见线程：无 project 过滤时走 manager 分页（DB 层 LIMIT/OFFSET）；
    // 带 project 过滤时必须先取全量——project_root 是派生值，SQL 侧不可过滤。
    let (threads, visible_total) = {
        let Some(chat) = state.runtime.chat.as_ref() else {
            return json_response(serde_json::json!({ "threads": [], "total": 0, "has_more": false }));
        };
        if hidden_only {
            // 隐藏线程（侧栏恢复面板）保持全量语义，不参与分页
            let all = chat.list_threads(Some(true)).unwrap_or_default();
            let total = all.len() as i64;
            (all, total)
        } else if project_filter.is_some() {
            let (all, total) = chat.list_threads_page(None, 0).unwrap_or_default();
            (all, total)
        } else {
            let (page, total) = chat.list_threads_page(limit, offset).unwrap_or_default();
            (page, total)
        }
    };
    let manual_roots = crate::projects::load_manual_roots(&state.runtime.store).unwrap_or_default();
    let hidden_roots = crate::projects::load_hidden_roots(&state.runtime.store).unwrap_or_default();
    let home_norm = crate::projects::home_normalized();
    let mut git_cache = HashMap::new();
    // 审批可见性（阶段 1）：每线程挂起审批数，侧栏红点据此渲染
    let approval_counts = state
        .runtime
        .store
        .pending_approval_counts()
        .unwrap_or_default();
    // project_root 是派生值（按 workdir 反查项目），SQL 侧不可直接过滤 ⇒ 先算后筛。
    let rows: Vec<(crate::models::ChatThread, Option<String>)> = threads
        .into_iter()
        .map(|t| {
            let project_root = crate::projects::resolve_project_root_filtered(
                &t.workdir,
                &home_norm,
                &manual_roots,
                &hidden_roots,
                &mut git_cache,
            );
            (t, project_root)
        })
        .collect();
    let mut total = visible_total;
    let mut slice = rows;
    if let Some(filter) = project_filter.as_deref() {
        slice.retain(|(_, root)| {
            if filter == "none" {
                root.is_none()
            } else {
                root.as_deref() == Some(filter)
            }
        });
        total = slice.len() as i64;
        // 项目过滤路径：过滤后本地切片（只有带了 limit 才分页，缺省全量，与改前一致）
        slice = match limit {
            Some(limit) => slice
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect(),
            None => slice.into_iter().skip(offset as usize).collect(),
        };
    }
    let has_more = offset + (slice.len() as i64) < total;
    // 富化只对本页做（usage/background/approvals 是逐线程开销）
    let threads: Vec<Value> = slice
        .into_iter()
        .map(|(t, project_root)| {
            let id = t.id.clone();
            let mut thread = serde_json::to_value(t).unwrap_or(Value::Null);
            if let Some(object) = thread.as_object_mut() {
                object.insert("project_root".to_string(), Value::from(project_root));
                if let Some(count) = approval_counts.get(&id) {
                    object.insert("approvals_pending".to_string(), Value::from(*count));
                }
                // 回合外活动（agent 在回合结束后仍在继续）：首屏就要挂出提示，
                // 不能等前端下一次轮询才看见
                if let Some(chat) = state.runtime.chat.as_ref() {
                    if let Some(activity) = chat.post_turn_status(&id) {
                        object.insert("background".to_string(), activity);
                    }
                    // 上下文用量：agent 上报才有值，没有就整个字段缺省
                    if let Some(usage) = chat.usage_for(&id) {
                        object.insert("usage".to_string(), serde_json::to_value(usage).unwrap_or(Value::Null));
                    }
                }
            }
            thread
        })
        .collect();
    json_response(serde_json::json!({ "threads": threads, "total": total, "has_more": has_more }))
}

/// POST /api/chat/threads/hide {thread_id, hidden?=true}（软隐藏，可恢复）
pub async fn chat_threads_hide(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let hidden = payload.get("hidden").and_then(Value::as_bool).unwrap_or(true);
    match chat.store.set_thread_hidden(thread_id, hidden) {
        Ok(0) => chat_error("thread not found"),
        Ok(_) => {
            let mut response = Json(serde_json::json!({ "status": "ok" })).into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

/// POST /api/chat/threads/pin {thread_id, pinned}（P1-3，Rust 版专属；status.thread_meta 开关）
/// 置顶是"标记"不是搬家：线程仍留在原项目位置，左栏另设「置顶对话」分区做跨项目汇总。
pub async fn chat_thread_pin(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let Some(pinned) = payload.get("pinned").and_then(Value::as_bool) else {
        return invalid_request();
    };
    match chat.set_thread_pinned(thread_id, pinned) {
        Ok(()) => json_response(serde_json::json!({ "status": "ok", "pinned": pinned })),
        Err(error) => chat_error(&error.0),
    }
}

/// POST /api/chat/threads/emoji {thread_id, emoji}（P1-3，Rust 版专属）
/// emoji 是纯装饰：≤4 个字符、不含控制字符；空串 = 清除。前端一律 textContent 渲染。
pub async fn chat_thread_emoji(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let raw = payload.get("emoji").and_then(Value::as_str).unwrap_or("");
    let trimmed = raw.trim();
    // 限长 + 拒控制字符/换行：装饰标记不该承载任意文本
    if trimmed.chars().count() > 4 || trimmed.chars().any(|ch| ch.is_control()) {
        return invalid_request();
    }
    let emoji = if trimmed.is_empty() { None } else { Some(trimmed) };
    match chat.set_thread_emoji(thread_id, emoji) {
        Ok(()) => json_response(serde_json::json!({ "status": "ok", "emoji": trimmed })),
        Err(error) => chat_error(&error.0),
    }
}

/// GET /api/chat/thread?id=：线程 + 消息（附件补 rel）+ underlay
pub async fn chat_thread(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(thread_id) = one(&query, "id").ok().flatten() else {
        return invalid_request();
    };
    if thread_id.len() > 128 {
        return invalid_request();
    }
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(thread) = chat.get_thread(&thread_id) else {
        return invalid_request();
    };
    let Ok(messages) = state.runtime.store.thread_messages(&thread_id, 1000) else {
        return invalid_request();
    };
    // 附件补 rel（相对 uploads 根的引用）：前端据此经 /api/chat/file 回读
    let root = chat.uploads_root();
    let root_str = root.to_string_lossy().into_owned();
    let mut messages_value: Vec<Value> = Vec::new();
    for message in &messages {
        let mut message_value = serde_json::to_value(message).unwrap_or(Value::Null);
        if let Some(object) = message_value.as_object_mut() {
            if let Some(attachments) = object.get_mut("attachments").and_then(Value::as_array_mut) {
                for att in attachments.iter_mut() {
                    let Some(path_value) = att.get("path").and_then(Value::as_str) else {
                        continue;
                    };
                    if let Ok(resolved) = std::fs::canonicalize(path_value) {
                        let resolved_text = resolved.to_string_lossy().into_owned();
                        if let Some(relative) =
                            resolved_text.strip_prefix(&format!("{root_str}/"))
                        {
                            att["rel"] = Value::from(relative);
                        }
                    }
                }
            }
        }
        messages_value.push(message_value);
    }
    // underlay 接线（M2-7）：会话视图线程把 overlay_ref 里的 layers 物化为底层历史，
    // 前端按时间戳与本线程消息归并展示
    let underlay: Vec<Value> = if thread.overlay_ref.is_empty() {
        Vec::new()
    } else {
        serde_json::from_str::<Value>(&thread.overlay_ref)
            .ok()
            .and_then(|overlay| overlay.get("layers").cloned())
            .and_then(|layers| serde_json::from_value::<Vec<Value>>(layers).ok())
            .map(|layers| chat.collect_underlay(&layers, &thread.workdir))
            .unwrap_or_default()
    };
    let manual_roots = crate::projects::load_manual_roots(&state.runtime.store).unwrap_or_default();
    let hidden_roots = crate::projects::load_hidden_roots(&state.runtime.store).unwrap_or_default();
    let mut git_cache = HashMap::new();
    let project_root = crate::projects::resolve_project_root_filtered(
        &thread.workdir,
        &crate::projects::home_normalized(),
        &manual_roots,
        &hidden_roots,
        &mut git_cache,
    );
    let steer_mode = crate::chat::manager::ChatManager::steer_delivery_mode(&thread.source);
    let mut thread_value = serde_json::to_value(thread).unwrap_or(Value::Null);
    if let Some(object) = thread_value.as_object_mut() {
        object.insert("project_root".to_string(), Value::from(project_root));
        if let Some(usage) = chat.usage_for(&thread_id) {
            object.insert("usage".to_string(), serde_json::to_value(usage).unwrap_or(Value::Null));
        }
        // agent 上报的执行计划（ACP v2 plan_update）：右侧「计划」页的数据源
        let plans = chat.plans_for(&thread_id);
        if !plans.is_empty() {
            object.insert("plan".to_string(), serde_json::to_value(plans).unwrap_or(Value::Null));
        }
        // agent 登记的子会话（ACP v2 subagent_update）：右侧「子会话」页的数据源
        let subagents = chat.subagents_for(&thread_id);
        if !subagents.is_empty() {
            object.insert(
                "subagents".to_string(),
                serde_json::to_value(subagents).unwrap_or(Value::Null),
            );
        }
    }
    let active_quiet_secs = chat.active_quiet_secs_map().get(&thread_id).copied();
    json_response(serde_json::json!({
        "thread": thread_value,
        "steer_mode": steer_mode,
        "active_quiet_secs": active_quiet_secs,
        "messages": messages_value,
        "underlay": underlay,
        "steers": serde_json::to_value(chat.steers_for(&thread_id)).unwrap_or(Value::Array(Vec::new())),
    }))
}

fn trust_parent_of(workdir: &str) -> String {
    std::path::Path::new(workdir)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn trust_required_response(workdir: &str) -> Response {
    let mut response = (
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "error": "directory_untrusted",
            "code": "directory_untrusted",
            "message": "directory not trusted",
            "workdir": workdir,
            "parent": trust_parent_of(workdir),
        })),
    )
        .into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

/// 目录信任门禁：必须放在建线程、写 .session-trail、保存附件、start_turn 等任何副作用之前。
fn ensure_trusted_or_409(state: &SharedState, workdir: &str, payload: &serde_json::Map<String, Value>) -> Result<(), Response> {
    ensure_workdirs_trusted_or_409(state, &[workdir.to_string()], payload)
}

/// 同一批副作用前需要触达的所有目录根（如 handoff 目标目录与源项目记忆根）一起过门禁。
fn ensure_workdirs_trusted_or_409(state: &SharedState, workdirs: &[String], payload: &serde_json::Map<String, Value>) -> Result<(), Response> {
    let data_dir = state.runtime.data_dir.as_deref();
    let mut pending: Vec<String> = Vec::new();
    for wd in workdirs {
        if wd.is_empty() || pending.contains(wd) || crate::settings::is_workdir_trusted(data_dir, wd) {
            continue;
        }
        pending.push(wd.clone());
    }
    if pending.is_empty() {
        return Ok(());
    }
    let trust_dir = payload.get("trust_dir").and_then(Value::as_bool).unwrap_or(false);
    if !trust_dir {
        return Err(trust_required_response(&pending[0]));
    }
    let trust_parent = payload.get("trust_parent").and_then(Value::as_bool).unwrap_or(false);
    let chosen: Vec<String> = pending.iter().map(|wd| {
        let parent = trust_parent_of(wd);
        if trust_parent && !parent.is_empty() { parent } else { wd.clone() }
    }).collect();
    match crate::settings::add_trusted_dirs(data_dir, &chosen) {
        Ok(_) if pending.iter().all(|wd| crate::settings::is_workdir_trusted(data_dir, wd)) => Ok(()),
        Ok(_) => {
            let first = pending.iter().find(|wd| !crate::settings::is_workdir_trusted(data_dir, wd)).cloned().unwrap_or(pending[0].clone());
            Err(trust_required_response(&first))
        }
        Err(error) => {
            let mut response = (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": error, "message": error })),
            )
                .into_response();
            super::embed::apply_security_headers(response.headers_mut());
            Err(response)
        }
    }
}

fn effective_new_workdir(workdir: Option<&str>) -> String {
    let raw = workdir.unwrap_or("").trim();
    if raw.is_empty() {
        return dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from(".")).to_string_lossy().into_owned();
    }
    let expanded = if raw == "~" {
        dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from(raw))
    } else if let Some(rest) = raw.strip_prefix("~/") {
        dirs::home_dir().map(|h| h.join(rest)).unwrap_or_else(|| std::path::PathBuf::from(raw))
    } else {
        std::path::PathBuf::from(raw)
    };
    let abs = if expanded.is_absolute() {
        expanded
    } else {
        std::env::current_dir().unwrap_or_default().join(expanded)
    };
    abs.to_string_lossy().into_owned()
}

/// POST /api/chat/new
pub async fn chat_new(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(source) = str_field(payload, "source", 100) else {
        return invalid_request();
    };
    let workdir = match optional_str_field(payload, "workdir", 1000) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let title = match optional_str_field(payload, "title", 200) {
        Ok(value) => value,
        Err(response) => return response,
    };
    // settings 或顶层 mode/model/thinking
    let mut settings = serde_json::Map::new();
    match payload.get("settings") {
        None | Some(Value::Null) => {
            for key in ["mode", "model", "thinking"] {
                if let Some(value) = payload.get(key).and_then(Value::as_str) {
                    if !value.is_empty() {
                        settings.insert(key.to_string(), Value::from(value));
                    }
                }
            }
        }
        Some(Value::Object(object)) => {
            for (key, value) in object {
                let value_ok = key.len() <= 100
                    && !key.is_empty()
                    && value.as_str().map(|text| text.len() <= 200).unwrap_or(false);
                if !value_ok {
                    return invalid_request();
                }
                settings.insert(key.clone(), value.clone());
            }
        }
        Some(_) => return invalid_request(),
    }
    let target_workdir = effective_new_workdir(workdir);
    if let Err(resp) = ensure_trusted_or_409(&state, &target_workdir, payload) {
        return resp;
    }
    let respect_quota = payload.get("respect_quota").and_then(Value::as_bool).unwrap_or(false);
    match chat.create_thread(source, workdir, title, &settings, respect_quota) {
        Ok(thread) => {
            super::projects_api::auto_init_memory_for_workdir(&state, &thread.workdir);
            let mut response = Json(
                serde_json::json!({ "thread": serde_json::to_value(thread).unwrap_or(Value::Null) }),
            )
                .into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

/// POST /api/chat/send：prompt + 附件双通道（path 零拷贝 / upload 落盘）
pub async fn chat_send(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let thread = match chat.get_thread(thread_id) {
        Ok(thread) => thread,
        Err(error) => return chat_error(&error.to_string()),
    };
    if let Err(resp) = ensure_trusted_or_409(&state, &thread.workdir, payload) {
        return resp;
    }
    let prompt = match payload.get("prompt").and_then(Value::as_str) {
        Some(prompt) if prompt.len() <= super::CHAT_BODY_MAX => prompt,
        _ => return invalid_request(),
    };
    let attachments = match parse_chat_attachments(chat, thread_id, payload) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match chat.start_turn(thread_id, prompt, &attachments) {
        Ok(task_id) => {
            let mut response = Json(serde_json::json!({ "task_id": task_id })).into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

const MAX_LOCAL_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

pub(crate) fn raster_image_mime(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "avif" => Some("image/avif"),
        _ => None,
    }
}

fn resolve_path_attachment_mime(mime: Option<&str>, path: &std::path::Path) -> String {
    if let Some(m) = mime.filter(|m| !m.is_empty()) {
        return m.to_string();
    }
    raster_image_mime(path).unwrap_or("").to_string()
}

fn expand_tilde_path(value: &str) -> std::path::PathBuf {
    match value.strip_prefix("~/") {
        Some(rest) => match dirs::home_dir() {
            Some(home) => home.join(rest),
            None => std::path::PathBuf::from(value),
        },
        None => std::path::PathBuf::from(value),
    }
}

fn parse_chat_attachments(
    chat: &crate::chat::manager::ChatManager,
    thread_id: &str,
    payload: &serde_json::Map<String, Value>,
) -> Result<Vec<Value>, Response> {
    let raw_attachments = payload
        .get("attachments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if raw_attachments.len() > 8 {
        return Err(invalid_request());
    }
    use base64::Engine as _;
    let mut attachments: Vec<Value> = Vec::new();
    let mut total_bytes = 0usize;
    for att in &raw_attachments {
        let Some(att) = att.as_object() else {
            return Err(invalid_request());
        };
        let kind = att.get("kind").and_then(Value::as_str);
        let Ok(name) = str_field(att, "name", 200) else {
            return Err(invalid_request());
        };
        let mime = match att.get("mime") {
            None | Some(Value::Null) => None,
            Some(Value::String(value)) if value.len() <= 100 => Some(value.as_str()),
            _ => return Err(invalid_request()),
        };
        match kind {
            Some("path") => {
                // 同机零拷贝：文件浏览器/拖拽给出真实路径，agent 直读原文件
                let Ok(path_value) = str_field(att, "path", 1024) else {
                    return Err(invalid_request());
                };
                let expanded = match path_value.strip_prefix("~/") {
                    Some(rest) => match dirs::home_dir() {
                        Some(home) => home.join(rest),
                        None => std::path::PathBuf::from(path_value),
                    },
                    None => std::path::PathBuf::from(path_value),
                };
                if !expanded.is_file() {
                    // 文件夹 / 已被移动删除的文件：在这挡下
                    return Err(chat_error("attachment not found"));
                }
                attachments.push(serde_json::json!({
                    "kind": "path",
                    "name": name,
                    "path": path_value,
                    "mime": resolve_path_attachment_mime(mime, &expanded),
                }));
            }
            Some("upload") => {
                // 拖拽/粘贴/跨机：浏览器只有内容，落盘到 chat_uploads/<线程>/
                let Some(data) = att.get("data").and_then(Value::as_str) else {
                    return Err(invalid_request());
                };
                let decoded = match base64::engine::general_purpose::STANDARD.decode(data) {
                    Ok(decoded) => decoded,
                    Err(_) => return Err(invalid_request()),
                };
                total_bytes += decoded.len();
                if total_bytes > 20 * 1024 * 1024 {
                    return Err(invalid_request());
                }
                match chat.save_upload(thread_id, name, &decoded) {
                    Ok(saved) => {
                        attachments.push(serde_json::json!({
                            "kind": "upload",
                            "name": name,
                            "path": saved.to_string_lossy(),
                            "mime": mime.unwrap_or(""),
                        }));
                    }
                    Err(error) => return Err(chat_error(&error.to_string())),
                }
            }
            _ => return Err(invalid_request()),
        }
    }
    Ok(attachments)
}

/// POST /api/chat/steer：运行中插话（原生 steer / 并发 prompt / 本地排队回退）
pub async fn chat_steer(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let prompt = match payload.get("prompt").and_then(Value::as_str) {
        Some(prompt) if prompt.len() <= super::CHAT_BODY_MAX => prompt,
        _ => return invalid_request(),
    };
    let attachments = match parse_chat_attachments(chat, thread_id, payload) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match chat.send_steer(thread_id, prompt, &attachments).await {
        Ok(steers) => {
            let value = serde_json::to_value(steers).unwrap_or(Value::Array(Vec::new()));
            let mut response = Json(serde_json::json!({ "steers": value })).into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

/// GET /api/chat/steers?thread_id=：查询某线程尚未被模型消费的插话队列
pub async fn chat_steers(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(thread_id) = one(&query, "thread_id").ok().flatten() else {
        return invalid_request();
    };
    if thread_id.len() > 128 {
        return invalid_request();
    }
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let value = serde_json::to_value(chat.steers_for(&thread_id)).unwrap_or(Value::Array(Vec::new()));
    let active_task_id = chat.active_task_id_for(&thread_id);
    let mut response = Json(serde_json::json!({ "steers": value, "active_task_id": active_task_id })).into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

/// POST /api/chat/steer/recall {thread_id, steer_id}：撤回插话队列里的一条消息。
/// 只允许撤回还没下发给 agent 的本地排队项；已发出的返回 409（steer already sent）。
pub async fn chat_steer_recall(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let Ok(steer_id) = str_field(payload, "steer_id", 128) else {
        return invalid_request();
    };
    match chat.recall_steer(&thread_id, &steer_id) {
        Ok(steers) => {
            let value = serde_json::to_value(steers).unwrap_or(Value::Array(Vec::new()));
            json_response(serde_json::json!({ "steers": value }))
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

/// POST /api/chat/cancel
pub async fn chat_cancel(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(task_id) = str_field(payload, "task_id", 128) else {
        return invalid_request();
    };
    let cancelled = chat.cancel(task_id);
    json_response(serde_json::json!({
        "status": if cancelled { "cancelled" } else { "unknown_task" },
    }))
}

/// GET /api/chat/config?thread_id=
pub async fn chat_config(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(thread_id) = one(&query, "thread_id").ok().flatten() else {
        return invalid_request();
    };
    let options = asyncmove(state, &thread_id).await;
    json_response(serde_json::json!({ "configOptions": options }))
}

/// GET /api/chat/commands?thread_id=：该线程可用的斜杠命令。
///
/// 只返回 agent **自己**通过 ACP available_commands_update 广播过的命令；
/// 没广播过就是空数组（前端据此隐藏菜单，诚实降级——不猜、不补通用命令表）。
pub async fn chat_commands(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(thread_id) = one(&query, "thread_id").ok().flatten() else {
        return invalid_request();
    };
    let commands = state
        .runtime
        .chat
        .as_ref()
        .map(|chat| chat.thread_available_commands(&thread_id))
        .unwrap_or_default();
    json_response(serde_json::json!({ "commands": commands }))
}

async fn asyncmove(state: SharedState, thread_id: &str) -> Vec<Value> {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return Vec::new();
    };
    let thread = match chat.get_thread(thread_id) {
        Ok(thread) => thread,
        Err(_) => return Vec::new(),
    };
    if let Some(client) = chat.acp_client(&thread.id) {
        return client.config_options();
    }
    let backends = crate::chat::parsers::chat_backends();
    let Some(backend) = backends.get(thread.source.as_str()) else {
        return Vec::new();
    };
    let Some(command) = backend.resolve_acp_command() else {
        return Vec::new();
    };
    chat.thread_config_options(&thread, &command).await
}

/// GET /api/chat/config-defaults?source=（起始页；无缓存时后台预建）
pub async fn chat_config_defaults(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(source) = one(&query, "source").ok().flatten() else {
        return invalid_request();
    };
    if let Some(chat) = state.runtime.chat.as_ref() {
        let options = chat.source_config(&source);
        if options.is_empty() {
            chat.prefetch_session(&source);
            return json_response(serde_json::json!({ "configOptions": options }));
        }
        return json_response(serde_json::json!({ "configOptions": options }));
    }
    json_response(serde_json::json!({ "configOptions": [] }))
}

/// GET /api/chat/config-refresh?source=
pub async fn chat_config_refresh(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(source) = one(&query, "source").ok().flatten() else {
        return invalid_request();
    };
    if let Some(chat) = state.runtime.chat.as_ref() {
        chat.prefetch_session(&source);
        return json_response(
            serde_json::json!({ "configOptions": chat.source_config(&source) }),
        );
    }
    json_response(serde_json::json!({ "configOptions": [] }))
}

/// GET /api/chat/activity
/// 回合外活动快照：agent 在 ACP prompt 返回之后仍在继续工作的那些线程。
///
/// 2026-12-23 现场：kimi 把长跑命令放进 detached 后台任务，ACP 的 session/prompt
/// 已经回了 end_turn，agent 之后仍继续发 session/update。我们此前把这些更新整段
/// 丢弃，界面却显示「完成于 07:07」——用户完全不知道 agent 还在干活，很可能直接
/// 关掉软件。这个端点就是给界面挂「后台仍在运行」提示用的。
pub async fn chat_activity(State(state): State<SharedState>) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return json_response(serde_json::json!({
            "threads": [],
            "active_quiet_secs": {},
            "protocol_states": {},
        }));
    };
    json_response(serde_json::json!({
        "threads": chat.post_turn_summaries(),
        "active_quiet_secs": chat.active_quiet_secs_map(),
        "protocol_states": chat.protocol_state_map(),
    }))
}

/// GET /api/chat/approvals?thread_id= 或 ?project=<root|none>（项目审批收件箱）
pub async fn chat_approvals(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    if let Ok(Some(thread_id)) = one(&query, "thread_id") {
        let approvals = state
            .runtime
            .chat
            .as_ref()
            .map(|chat| chat.pending_approvals(&thread_id))
            .unwrap_or_default();
        return json_response(serde_json::json!({ "approvals": approvals }));
    }
    let Ok(Some(scope)) = one(&query, "project") else {
        return invalid_request();
    };
    let Some(ids) = super::projects_api::thread_ids_in_project_scope(&state, &scope) else {
        return invalid_request();
    };
    let mut approvals = state
        .runtime
        .store
        .list_pending_approvals_for_threads(&ids)
        .unwrap_or_default();
    let mut titles = HashMap::new();
    for item in approvals.iter_mut() {
        if let Some(tid) = item.get("thread_id").and_then(Value::as_str) {
            let title = titles
                .entry(tid.to_string())
                .or_insert_with(|| {
                    state
                        .runtime
                        .store
                        .get_thread(tid)
                        .ok()
                        .flatten()
                        .map(|t| t.title)
                        .unwrap_or_default()
                })
                .clone();
            if let Some(obj) = item.as_object_mut() {
                obj.insert("thread_title".to_string(), Value::from(title));
            }
        }
    }
    json_response(serde_json::json!({ "approvals": approvals }))
}

/// GET /api/chat/plan?thread_id= —— agent 上报的执行计划（ACP v2 plan_update）
/// 计划是活状态：agent 每次上报都整体替换该 planId 的计划，所以界面按需重拉。
pub async fn chat_plan(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let query = super::api::parse_query(raw.as_deref());
    let Some(thread_id) = one(&query, "thread_id").ok().flatten() else {
        return invalid_request();
    };
    let plans = chat.plans_for(&thread_id);
    json_response(serde_json::json!({ "plans": plans }))
}

/// GET /api/chat/subagents?thread_id= —— agent 登记的子会话（ACP v2 subagent_update）
pub async fn chat_subagents(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let query = super::api::parse_query(raw.as_deref());
    let Some(thread_id) = one(&query, "thread_id").ok().flatten() else {
        return invalid_request();
    };
    let subagents = chat.subagents_for(&thread_id);
    json_response(serde_json::json!({ "subagents": subagents }))
}

/// POST /api/chat/approvals/decision
pub async fn chat_approval_decision(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(approval_id) = str_field(payload, "id", 128) else {
        return invalid_request();
    };
    let option_id = match payload.get("option_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) if value.len() <= 200 => Some(value.as_str()),
        _ => return invalid_request(),
    };
    let decided = chat.decide_approval(approval_id, option_id);
    json_response(
        serde_json::json!({ "status": if decided { "decided" } else { "unknown_approval" } }),
    )
}

/// POST /api/chat/agent：换 Agent 继续
pub async fn chat_agent(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let Ok(new_source) = str_field(payload, "agent", 100) else {
        return invalid_request();
    };
    match chat.set_thread_agent(thread_id, new_source) {
        Ok(thread) => {
            let mut response = Json(
                serde_json::json!({ "thread": serde_json::to_value(thread).unwrap_or(Value::Null) }),
            )
                .into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

/// POST /api/chat/settings
pub async fn chat_settings(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let mut values = serde_json::Map::new();
    match payload.get("settings") {
        Some(Value::Object(object)) => values.extend(object.clone()),
        _ => {
            // 兼容旧字段：mode/model/thinking 顶层键
            for key in ["mode", "model", "thinking"] {
                if let Some(value) = payload.get(key) {
                    values.insert(key.to_string(), value.clone());
                }
            }
        }
    }
    match chat.set_thread_settings(thread_id, &values).await {
        Ok(()) => json_response(serde_json::json!({ "status": "ok" })),
        Err(error) => chat_error(&error.to_string()),
    }
}

/// POST /api/chat/messages/delete：回滚重问
/// POST /api/chat/threads/rename {thread_id, title}（Rust 版专属，status.thread_actions 开关）
pub async fn chat_threads_rename(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let Some(raw) = payload.get("title").and_then(Value::as_str) else {
        return invalid_request();
    };
    let title = raw.trim();
    if title.is_empty() || title.chars().count() > 60 {
        return invalid_request();
    }
    match chat.rename_thread(thread_id, title) {
        Ok(thread) => {
            let mut response = Json(serde_json::json!({ "status": "ok", "thread": thread })).into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

/// POST /api/chat/threads/delete {thread_id}（物理删除线程及其消息/审批/上传目录）
pub async fn chat_threads_delete(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let hide_native = payload.get("hide_native").and_then(Value::as_bool).unwrap_or(false);
    let thread_info = chat.get_thread(&thread_id).ok();
    if let Some(task_id) = chat.active_task_id_for(&thread_id) {
        chat.cancel(&task_id);
        for _ in 0..40 {
            if chat.active_task_id_for(&thread_id).is_none() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }
    match chat.delete_thread(thread_id) {
        Ok(()) => {
            if hide_native {
                if let Some(t) = thread_info {
                    let mut ids: Vec<String> = Vec::new();
                    for sid in [t.acp_session_id, t.session_ref].into_iter().flatten() {
                        if !sid.is_empty() && !ids.contains(&sid) {
                            ids.push(sid);
                        }
                    }
                    for sid in ids {
                        let _ = state.runtime.store.set_session_hidden(&t.source, &sid, true);
                    }
                }
            }
            let mut response = Json(serde_json::json!({ "status": "ok" })).into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

pub async fn chat_messages_delete(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    let Some(message_id) = payload.get("message_id").and_then(Value::as_i64).filter(|id| *id >= 1)
    else {
        return invalid_request();
    };
    match chat.delete_messages_from(thread_id, message_id) {
        Ok(deleted) => {
            let mut response = Json(serde_json::json!({ "deleted": deleted })).into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

/// GET /api/quota
pub async fn quota(State(state): State<SharedState>) -> Response {
    let quota = state
        .runtime
        .data_dir
        .as_ref()
        .map(|data_dir| crate::quota::snapshot(data_dir, None))
        .unwrap_or(Value::Null);
    json_response(serde_json::json!({ "quota": quota }))
}

/// GET /api/chat/file?name=（相对 uploads 根的引用；防任意读取）
pub async fn chat_file(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    use axum::http::header;
    let query = super::api::parse_query(raw.as_deref());
    let Ok(Some(relative)) = one(&query, "name") else {
        return invalid_request();
    };
    if relative.is_empty() || relative.len() > 300 || relative.contains("..") {
        return invalid_request();
    }
    let Some(chat) = state.runtime.chat.as_ref() else {
        return invalid_request();
    };
    let root = chat.uploads_root();
    let Ok(resolved_root) = root.canonicalize() else {
        return invalid_request();
    };
    let target = resolved_root.join(relative);
    let Ok(target) = target.canonicalize() else {
        return invalid_request();
    };
    if !target.starts_with(&resolved_root) {
        return invalid_request();
    }
    if !target.is_file() {
        return invalid_request();
    }
    let Ok(content) = std::fs::read(&target) else {
        return invalid_request();
    };
    let mime = match target.extension().and_then(|ext| ext.to_str()) {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        Some("md") | Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    let mut response = (
        StatusCode::OK,
        [(header::CONTENT_TYPE, mime)],
        content,
    )
        .into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

/// GET /api/chat/image?path=：本地光栅图片预览（供 path 类型附件缩略图与历史预览；仅限常见图片扩展名，拒绝任意文件读取）
pub async fn chat_local_image(RawQuery(raw): RawQuery) -> Response {
    use axum::http::header;
    let query = super::api::parse_query(raw.as_deref());
    let Ok(Some(path_value)) = one(&query, "path") else {
        return invalid_request();
    };
    if path_value.is_empty() || path_value.len() > 2048 {
        return invalid_request();
    }
    let expanded = expand_tilde_path(&path_value);
    let Ok(target) = expanded.canonicalize() else {
        return invalid_request();
    };
    if !target.is_file() {
        return invalid_request();
    }
    let Some(mime) = raster_image_mime(&target) else {
        return invalid_request();
    };
    let Ok(meta) = target.metadata() else {
        return invalid_request();
    };
    if meta.len() > MAX_LOCAL_IMAGE_BYTES {
        return invalid_request();
    }
    let Ok(content) = std::fs::read(&target) else {
        return invalid_request();
    };
    let mut response = (StatusCode::OK, [(header::CONTENT_TYPE, mime)], content).into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

/// GET /api/chat/stream?task=：SSE 按游标重放，不消费元素
/// （多客户端/断线重连安全；空闲 15s 发 ping；任务结束且游标到尾即关闭）
pub async fn chat_stream(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    use axum::response::Sse;
    let query = super::api::parse_query(raw.as_deref());
    let Some(task_id) = one(&query, "task").ok().flatten() else {
        return invalid_request();
    };
    let Some(turn) = state
        .runtime
        .chat
        .as_ref()
        .and_then(|chat| chat.subscribe(&task_id))
    else {
        return invalid_request();
    };
    let stream: std::pin::Pin<Box<dyn Stream<Item = Result<SseEvent, Infallible>> + Send>> =
        Box::pin(async_stream::stream! {
            let mut cursor: usize = 0;
            loop {
                let (events, finished) = turn.snapshot_from(cursor);
                let pending = !events.is_empty();
                for event in events {
                    cursor += 1;
                    let data = serde_json::to_string(&event).unwrap_or_default();
                    yield Ok(SseEvent::default().data(data));
                }
                if finished && cursor >= turn.snapshot_from(0).0.len() {
                    break;
                }
                if !pending && !turn.is_finished() {
                    yield Ok(SseEvent::default().comment("ping"));
                }
                turn.wait().await;
            }
        });
    let mut response = Sse::new(stream).into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

fn json_response(body: Value) -> Response {
    let mut response = Json(body).into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}


/// POST /api/chat/handoff：从源会话/线程生成交接文档并派生新线程
pub async fn chat_handoff(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(source_session) = str_field(payload, "source_session", 1100) else {
        return invalid_request();
    };
    let Ok(target_source) = str_field(payload, "target_source", 100) else {
        return invalid_request();
    };
    let workdir = match optional_str_field(payload, "workdir", 1000) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let source_workdir: Option<String> = if let Some(tid) = source_session.strip_prefix("__thread__:") {
        chat.get_thread(tid).ok().map(|t| t.workdir)
    } else if let Some((src, sid)) = source_session.split_once(':') {
        state.runtime.store.get_session(src, sid).ok().flatten().map(|s| s.workdir)
    } else {
        None
    };
    let target_workdir = workdir
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| source_workdir.clone());
    let Some(target_workdir) = target_workdir else {
        return chat_error("session not found");
    };
    // create_handoff_thread 会先向「源项目根」ensure_handoff_memory 写三件套，再建目标线程；
    // 因此源记忆落盘根本身也必须已信任（防显式可信目标目录绕过未信任源根写盘）。
    let mut gate_dirs = vec![target_workdir.clone()];
    if chat.memory_enabled {
        if let Some(src_wd) = source_workdir.as_deref() {
            if let Some(mem_root) = chat.project_root_for_workdir(src_wd) {
                gate_dirs.push(mem_root);
            }
        }
    }
    if let Err(resp) = ensure_workdirs_trusted_or_409(&state, &gate_dirs, payload) {
        return resp;
    }
    let polish = payload.get("polish").and_then(Value::as_bool).unwrap_or(false);
    match chat
        .create_handoff_thread(source_session, target_source, workdir, polish)
        .await
    {
        Ok((thread, stats, brief_path, transcript_path, task_id)) => {
            let (project_root, project_created) = super::projects_api::ensure_handoff_project(
                &state,
                workdir.as_deref().or(Some(&thread.workdir)),
            )
            .map(|(root, created)| (Some(root), created))
            .unwrap_or((None, false));
            if project_root.is_some() {
                super::projects_api::auto_init_memory_for_workdir(&state, &thread.workdir);
            }
            let mut response = Json(serde_json::json!({
                "thread": serde_json::to_value(thread).unwrap_or(Value::Null),
                "stats": stats,
                "brief_path": brief_path.to_string_lossy(),
                "transcript_path": transcript_path.to_string_lossy(),
                "task_id": task_id,
                "project_root": project_root,
                "project_created": project_created,
            }))
                .into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

/// POST /api/chat/overlay：会话视图
pub async fn chat_overlay(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(target_source) = str_field(payload, "target_source", 100) else {
        return invalid_request();
    };
    let Ok(workdir) = str_field(payload, "workdir", 1000) else {
        return invalid_request();
    };
    let layers = payload.get("layers").and_then(Value::as_array).cloned();
    let title = match optional_str_field(payload, "title", 100) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(resp) = ensure_trusted_or_409(&state, workdir, payload) {
        return resp;
    }
    match chat.create_overlay_thread(target_source, Some(workdir), layers, title) {
        Ok((thread, stats, overlay_path, task_id)) => {
            let (project_root, project_created) =
                super::projects_api::ensure_handoff_project(&state, Some(&workdir))
                    .map(|(root, created)| (Some(root), created))
                    .unwrap_or((None, false));
            if project_root.is_some() {
                super::projects_api::auto_init_memory_for_workdir(&state, &thread.workdir);
            }
            let mut response = Json(serde_json::json!({
                "thread": serde_json::to_value(thread).unwrap_or(Value::Null),
                "stats": stats,
                "overlay_path": overlay_path.to_string_lossy(),
                "task_id": task_id,
                "project_root": project_root,
                "project_created": project_created,
            }))
                .into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

/// POST /api/chat/overlay/refresh：重新物化视图底层
pub async fn chat_overlay_refresh(
    State(state): State<SharedState>,
    body: axum::extract::Json<Value>,
) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return chat_unavailable();
    };
    let Ok(payload) = payload_object(&body) else {
        return invalid_request();
    };
    let Ok(thread_id) = str_field(payload, "thread_id", 128) else {
        return invalid_request();
    };
    match chat.refresh_overlay(thread_id) {
        Ok(stats) => {
            let mut response = Json(serde_json::json!({ "stats": stats })).into_response();
            super::embed::apply_security_headers(response.headers_mut());
            response
        }
        Err(error) => chat_error(&error.to_string()),
    }
}

#[cfg(test)]
mod image_preview_tests {
    use super::{raster_image_mime, resolve_path_attachment_mime};
    use std::path::Path;

    #[test]
    fn raster_image_mime_allows_common_formats_and_rejects_non_images() {
        assert_eq!(raster_image_mime(Path::new("/tmp/a.png")), Some("image/png"));
        assert_eq!(raster_image_mime(Path::new("/tmp/a.JPG")), Some("image/jpeg"));
        assert_eq!(raster_image_mime(Path::new("/tmp/a.jpeg")), Some("image/jpeg"));
        assert_eq!(raster_image_mime(Path::new("/tmp/a.webp")), Some("image/webp"));
        assert_eq!(raster_image_mime(Path::new("/tmp/a.bmp")), Some("image/bmp"));
        assert_eq!(raster_image_mime(Path::new("/tmp/a.avif")), Some("image/avif"));
        assert_eq!(raster_image_mime(Path::new("/tmp/a.svg")), None);
        assert_eq!(raster_image_mime(Path::new("/tmp/secret.txt")), None);
        assert_eq!(raster_image_mime(Path::new("/tmp/noext")), None);
    }

    #[test]
    fn path_attachment_mime_fills_raster_fallback_and_keeps_explicit() {
        assert_eq!(resolve_path_attachment_mime(None, Path::new("/tmp/a.png")), "image/png");
        assert_eq!(resolve_path_attachment_mime(Some(""), Path::new("/tmp/a.png")), "image/png");
        assert_eq!(resolve_path_attachment_mime(Some("image/custom"), Path::new("/tmp/a.png")), "image/custom");
        assert_eq!(resolve_path_attachment_mime(None, Path::new("/tmp/a.txt")), "");
    }
}
