//! 项目工作区 HTTP 端点（Rust 桌面版专属，前端以 status.project_actions 探测）。

use std::collections::HashMap;
use std::path::Path;

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::Value;

use super::SharedState;
use crate::models::normalize_path;
use crate::projects::{self, ProjectMeta, ProjectSummary};

fn json_response(body: Value) -> Response {
    let mut response = Json(body).into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    let mut response = (
        status,
        Json(serde_json::json!({
            "status": "error",
            "code": code,
            "message": message,
        })),
    )
        .into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

fn invalid() -> Response {
    error_response(StatusCode::BAD_REQUEST, "invalid_request", "invalid request")
}

fn not_found() -> Response {
    error_response(StatusCode::NOT_FOUND, "project_not_found", "project not found")
}

fn memory_disabled() -> Response {
    error_response(
        StatusCode::CONFLICT,
        "memory_disabled",
        "project memory is disabled",
    )
}

fn now_iso() -> String {
    crate::store::utc_now()
}

fn manual_roots(state: &SharedState) -> Vec<String> {
    projects::load_manual_roots(&state.runtime.store).unwrap_or_default()
}

fn known_project_root(state: &SharedState, raw_root: &str) -> Option<String> {
    let norm = normalize_path(raw_root);
    if norm.is_empty() || projects::is_non_project_root(&norm, &projects::home_normalized()) {
        return None;
    }
    if state
        .runtime
        .store
        .get_project_meta(&norm)
        .ok()
        .flatten()
        .is_some()
    {
        return Some(norm);
    }
    let (list, _) = projects::list_projects(&state.runtime.store, state.runtime.chat.as_deref()).ok()?;
    list.into_iter().find(|p| p.root_path == norm).map(|_| norm)
}

fn summary_for(state: &SharedState, root: &str) -> Option<ProjectSummary> {
    let (list, _) =
        projects::list_projects(&state.runtime.store, state.runtime.chat.as_deref()).ok()?;
    list.into_iter().find(|p| p.root_path == root)
}

fn valid_default_source(value: &str) -> bool {
    value.len() <= 100 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub async fn list_projects(State(state): State<SharedState>) -> Response {
    match projects::list_projects(&state.runtime.store, state.runtime.chat.as_deref()) {
        Ok((list, inbox)) => json_response(serde_json::json!({
            "projects": list,
            "inbox": inbox,
            "memory_enabled": state.runtime.memory_enabled,
        })),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "store_error",
            &error.to_string(),
        ),
    }
}

pub async fn add_project(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(payload) = body.as_object() else {
        return invalid();
    };
    let Some(raw_path) = payload.get("path").and_then(Value::as_str).map(str::trim) else {
        return invalid();
    };
    if raw_path.is_empty() || raw_path.len() > 1000 {
        return invalid();
    }
    let path = Path::new(raw_path);
    if !path.is_dir() {
        return error_response(
            StatusCode::BAD_REQUEST,
            "workdir_missing",
            "directory does not exist",
        );
    }
    let norm = normalize_path(raw_path);
    if projects::is_non_project_root(&norm, &projects::home_normalized()) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_project_root",
            "home or filesystem root cannot be a project",
        );
    }
    let name = match payload.get("name") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.chars().count() <= 120 => {
            let trimmed = s.trim();
            if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
        }
        Some(_) => return invalid(),
    };
    let default_source = match payload.get("default_source") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if valid_default_source(s) => Some(s.clone()),
        Some(_) => return invalid(),
    };

    let manual = manual_roots(&state);
    let mut git_cache = HashMap::new();
    let Some(root) = projects::resolve_project_root(&norm, &projects::home_normalized(), &manual, &mut git_cache)
    else {
        return invalid();
    };

    let existing = state.runtime.store.get_project_meta(&root).ok().flatten();
    let now = now_iso();
    let meta = ProjectMeta {
        root_path: root.clone(),
        name: name.or_else(|| existing.as_ref().and_then(|m| m.name.clone())),
        pinned: existing.as_ref().map(|m| m.pinned).unwrap_or(false),
        archived: existing.as_ref().map(|m| m.archived).unwrap_or(false),
        default_source: default_source.or_else(|| existing.as_ref().and_then(|m| m.default_source.clone())),
        manual: true,
        created_at: existing
            .as_ref()
            .map(|m| m.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
    };
    if state.runtime.store.upsert_project_meta(&meta).is_err() {
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error", "save failed");
    }
    match summary_for(&state, &root) {
        Some(project) => json_response(serde_json::json!({
            "project": project,
            "memory_enabled": state.runtime.memory_enabled,
        })),
        None => error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error", "project missing after add"),
    }
}

pub async fn update_project(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(payload) = body.as_object() else {
        return invalid();
    };
    let Some(raw_root) = payload.get("root_path").and_then(Value::as_str).map(str::trim) else {
        return invalid();
    };
    if raw_root.is_empty() || raw_root.len() > 1000 {
        return invalid();
    }
    let root = normalize_path(raw_root);
    if projects::is_non_project_root(&root, &projects::home_normalized()) {
        return not_found();
    }
    let existing = match state.runtime.store.get_project_meta(&root) {
        Ok(meta) => meta,
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error", "read failed"),
    };
    if existing.is_none() && summary_for(&state, &root).is_none() {
        return not_found();
    }

    let now = now_iso();
    let name = if !payload.contains_key("name") {
        existing.as_ref().and_then(|m| m.name.clone())
    } else {
        match payload.get("name") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.chars().count() <= 120 => {
                let trimmed = s.trim();
                if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
            }
            Some(_) => return invalid(),
        }
    };
    let pinned = match payload.get("pinned") {
        None | Some(Value::Null) => existing.as_ref().map(|m| m.pinned).unwrap_or(false),
        Some(Value::Bool(v)) => *v,
        Some(_) => return invalid(),
    };
    let archived = match payload.get("archived") {
        None | Some(Value::Null) => existing.as_ref().map(|m| m.archived).unwrap_or(false),
        Some(Value::Bool(v)) => *v,
        Some(_) => return invalid(),
    };
    let default_source = if !payload.contains_key("default_source") {
        existing.as_ref().and_then(|m| m.default_source.clone())
    } else {
        match payload.get("default_source") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if valid_default_source(s) => Some(s.clone()),
            Some(_) => return invalid(),
        }
    };
    let manual = existing.as_ref().map(|m| m.manual).unwrap_or(false);
    let meta = ProjectMeta {
        root_path: root.clone(),
        name,
        pinned,
        archived,
        default_source,
        manual,
        created_at: existing
            .as_ref()
            .map(|m| m.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
    };
    if state.runtime.store.upsert_project_meta(&meta).is_err() {
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error", "save failed");
    }
    match summary_for(&state, &root) {
        Some(project) => json_response(serde_json::json!({ "project": project })),
        None => not_found(),
    }
}

pub async fn get_memory(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(root_path) = query.get("root_path").and_then(|v| v.first()).map(String::as_str) else {
        return invalid();
    };
    if root_path.len() > 1000 {
        return invalid();
    }
    let Some(root) = known_project_root(&state, root_path) else {
        return not_found();
    };
    if !state.runtime.memory_enabled {
        return json_response(serde_json::json!({
            "enabled": false,
            "root_path": root,
            "files": [],
        }));
    }
    let files = crate::project_memory::read_memory_files(Path::new(&root));
    json_response(serde_json::json!({
        "enabled": true,
        "root_path": root,
        "files": files,
    }))
}

pub async fn init_memory(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    if !state.runtime.memory_enabled {
        return memory_disabled();
    }
    let Some(root_path) = body.get("root_path").and_then(Value::as_str) else {
        return invalid();
    };
    if root_path.is_empty() || root_path.len() > 1000 {
        return invalid();
    }
    let Some(root) = known_project_root(&state, root_path) else {
        return not_found();
    };
    let (created, bridge) = crate::project_memory::ensure_project_memory(Path::new(&root));
    let files = crate::project_memory::read_memory_files(Path::new(&root));
    json_response(serde_json::json!({
        "enabled": true,
        "root_path": root,
        "created": created,
        "bridge": bridge,
        "files": files,
    }))
}

pub async fn save_memory(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    if !state.runtime.memory_enabled {
        return memory_disabled();
    }
    let (Some(root_path), Some(file), Some(content)) = (
        body.get("root_path").and_then(Value::as_str),
        body.get("file").and_then(Value::as_str),
        body.get("content").and_then(Value::as_str),
    ) else {
        return invalid();
    };
    if root_path.is_empty() || root_path.len() > 1000 {
        return invalid();
    }
    let Some(root) = known_project_root(&state, root_path) else {
        return not_found();
    };
    match crate::project_memory::write_memory_file(Path::new(&root), file, content) {
        Ok(entry) => json_response(serde_json::json!({
            "enabled": true,
            "file": entry,
        })),
        Err("invalid file name") => error_response(
            StatusCode::BAD_REQUEST,
            "invalid_memory_file",
            "file must be PROJECT.md, DECISIONS.md or TASKS.md",
        ),
        Err("content too large") => error_response(
            StatusCode::BAD_REQUEST,
            "memory_too_large",
            "content exceeds 512KB",
        ),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "write_failed",
            "failed to write memory file",
        ),
    }
}

/// 供 chat_api 在新建对话时按项目根初始化记忆（幂等，且绝不覆盖已有内容）。
pub fn auto_init_memory_for_workdir(state: &SharedState, workdir: &str) {
    if !state.runtime.memory_enabled {
        return;
    }
    let manual = manual_roots(state);
    let mut cache = HashMap::new();
    if let Some(root) = projects::resolve_project_root(
        workdir,
        &projects::home_normalized(),
        &manual,
        &mut cache,
    ) {
        crate::project_memory::ensure_project_memory(Path::new(&root));
    }
}

/// 供 chat_api 查询项目范围的线程 id 集合（含隐藏线程，避免审批静默丢失）。
pub fn thread_ids_in_project_scope(state: &SharedState, scope: &str) -> Option<Vec<String>> {
    let target = if scope == "none" {
        None
    } else {
        let norm = normalize_path(scope);
        if norm.is_empty() || projects::is_non_project_root(&norm, &projects::home_normalized()) {
            return None;
        }
        Some(norm)
    };
    let workdirs = state.runtime.store.list_thread_workdir_map().ok()?;
    let manual = manual_roots(state);
    let home_norm = projects::home_normalized();
    let mut cache = HashMap::new();
    let mut ids = Vec::new();
    for (tid, wd) in workdirs {
        let root = projects::resolve_project_root(&wd, &home_norm, &manual, &mut cache);
        if root == target {
            ids.push(tid);
        }
    }
    Some(ids)
}
