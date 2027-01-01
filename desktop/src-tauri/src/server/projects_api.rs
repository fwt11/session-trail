//! 项目工作区 HTTP 端点（Rust 桌面版专属，前端以 status.project_actions 探测）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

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

pub(crate) fn known_project_root(state: &SharedState, raw_root: &str) -> Option<String> {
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
        .is_some_and(|m| m.manual)
    {
        return Some(norm);
    }
    let (list, _, _) = projects::list_projects(&state.runtime.store, state.runtime.chat.as_deref()).ok()?;
    for p in list {
        if p.root_path == norm || p.worktrees.iter().any(|w| w.root_path == norm) {
            return Some(norm);
        }
    }
    None
}

fn worktree_child_exists(state: &SharedState, root: &str) -> bool {
    let Ok((list, _, _)) =
        projects::list_projects(&state.runtime.store, state.runtime.chat.as_deref())
    else {
        return false;
    };
    list.iter().any(|p| p.worktrees.iter().any(|w| w.root_path == root))
}

/// 解析并白名单校验目标路径必须是该仓库已注册的非主 worktree。
fn resolve_registered_worktree(
    root: &str,
    raw_target: &str,
) -> Result<(String, usize, Vec<projects::WorktreeEntry>), Response> {
    if raw_target.len() > 1000 || !Path::new(raw_target).is_absolute() {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "invalid_worktree_path",
            "worktree path must be absolute",
        ));
    }
    let target_norm = normalize_path(raw_target);
    let list = projects::list_git_worktrees(root)
        .map_err(|e| error_response(StatusCode::BAD_REQUEST, "worktree_list_failed", &e))?;
    let Some(pos) = list.iter().position(|w| w.path == target_norm) else {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "not_registered_worktree",
            "path is not a registered worktree of this repository",
        ));
    };
    if pos == 0 {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "cannot_remove_main_worktree",
            "refusing to remove the main working tree",
        ));
    }
    Ok((target_norm, pos, list))
}

fn confirmation_required(check: &projects::WorktreeSafetyCheck) -> Response {
    let mut response = (
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "status": "error",
            "code": "worktree_needs_confirmation",
            "message": "worktree has uncommitted changes or commits not merged into the main branch; confirm before deleting from disk",
            "check": check,
        })),
    )
        .into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

async fn run_worktree_remove(
    main_root: &str,
    target_norm: &str,
    force: bool,
    dirty: bool,
) -> Result<(), Response> {
    let mut args: Vec<&str> = vec!["-C", main_root, "worktree", "remove"];
    if force && dirty {
        args.push("--force");
    }
    args.push(target_norm);
    let run = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::process::Command::new("git")
            .args(&args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output(),
    )
    .await;
    let output = match run {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            return Err(error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "worktree_remove_failed",
                &e.to_string(),
            ))
        }
        Err(_) => {
            return Err(error_response(
                StatusCode::GATEWAY_TIMEOUT,
                "worktree_remove_timeout",
                "git worktree remove timed out",
            ))
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("git worktree remove failed");
        let msg: String = msg.chars().take(300).collect();
        return Err(error_response(StatusCode::CONFLICT, "worktree_remove_failed", &msg));
    }
    Ok(())
}

/// 物理删除项目后保留 hidden 墓碑（只墓碑、不删元数据行）：其下历史对话仍归收件箱，
/// 不会因可见线程残留的 workdir 重新归集出幽灵项目卡片。
fn tombstone_project(state: &SharedState, root: &str) {
    let now = now_iso();
    let prefix = format!("{root}/");
    let metas = state.runtime.store.list_project_meta().unwrap_or_default();
    for m in metas {
        let norm = normalize_path(&m.root_path);
        if norm != root && !norm.starts_with(&prefix) {
            continue;
        }
        let tomb = ProjectMeta {
            root_path: norm,
            name: m.name,
            pinned: false,
            archived: false,
            default_source: m.default_source,
            manual: m.manual,
            hidden: true,
            created_at: m.created_at,
            updated_at: now.clone(),
        };
        if let Err(e) = state.runtime.store.upsert_project_meta(&tomb) {
            crate::logging::warn(&format!("project disk delete: tombstone failed error={e}"));
        }
    }
}

fn summary_for(state: &SharedState, root: &str) -> Option<ProjectSummary> {
    let (list, _, _) =
        projects::list_projects(&state.runtime.store, state.runtime.chat.as_deref()).ok()?;
    for p in list {
        if p.root_path == root {
            return Some(p);
        }
        for c in &p.worktrees {
            if c.root_path == root {
                let meta = state.runtime.store.get_project_meta(root).ok().flatten();
                let name = worktree_display_name_safe(&c.root_path, &c.branch);
                return Some(ProjectSummary {
                    root_path: c.root_path.clone(),
                    name,
                    alias: meta.as_ref().and_then(|m| m.name.clone()),
                    git_branch: c.branch.clone(),
                    pinned: meta.as_ref().map(|m| m.pinned).unwrap_or(false),
                    archived: meta.as_ref().map(|m| m.archived).unwrap_or(false),
                    manual: meta.as_ref().map(|m| m.manual).unwrap_or(false),
                    default_source: meta.as_ref().and_then(|m| m.default_source.clone()),
                    exists: c.exists,
                    thread_count: c.thread_count,
                    session_count: c.session_count,
                    approvals_pending: c.approvals_pending,
                    background_count: c.background_count,
                    last_activity_at: c.last_activity_at.clone(),
                    worktrees: Vec::new(),
                });
            }
        }
    }
    None
}

fn worktree_display_name_safe(wt_root: &str, branch: &Option<String>) -> String {
    projects::worktree_display_name(wt_root).unwrap_or_else(|| {
        branch.clone().unwrap_or_else(|| wt_root.to_string())
    })
}

fn valid_default_source(value: &str) -> bool {
    value.len() <= 100 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub async fn list_projects(State(state): State<SharedState>) -> Response {
    match projects::list_projects(&state.runtime.store, state.runtime.chat.as_deref()) {
        Ok((list, inbox, hidden_projects)) => json_response(serde_json::json!({
            "projects": list,
            "inbox": inbox,
            "hidden_projects": hidden_projects,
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
    let Some(root) = projects::resolve_new_project_root(&norm, &projects::home_normalized(), &manual, &mut git_cache)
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
        hidden: false,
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
    if existing.as_ref().is_some_and(|m| !m.manual) {
        return not_found();
    }
    if existing.is_none() && summary_for(&state, &root).is_none() && !worktree_child_exists(&state, &root) {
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
        hidden: existing.as_ref().map(|m| m.hidden).unwrap_or(false),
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
        None if worktree_child_exists(&state, &root) => {
            json_response(serde_json::json!({ "ok": true, "root_path": root }))
        }
        None => not_found(),
    }
}

/// POST /api/projects/delete { root_path, hidden?=true }
/// 只把项目从项目列表移除（墓碑 hidden=true），其下对话与原生会话自然归入收件箱；
/// 绝不删除磁盘目录、代码或任何对话/会话文件。hidden=false 或手动「添加项目」可恢复。
pub async fn delete_project(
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
    let norm = normalize_path(raw_root);
    if projects::is_non_project_root(&norm, &projects::home_normalized()) {
        return not_found();
    }
    let existing = match state.runtime.store.get_project_meta(&norm) {
        Ok(meta) => meta,
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error", "read failed"),
    };
    if existing.as_ref().is_some_and(|m| !m.manual) {
        return not_found();
    }
    if existing.is_none() && known_project_root(&state, &norm).is_none() {
        return not_found();
    }
    let hidden = match payload.get("hidden") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(v)) => *v,
        Some(_) => return invalid(),
    };
    let now = now_iso();
    let meta = ProjectMeta {
        root_path: norm.clone(),
        name: existing.as_ref().and_then(|m| m.name.clone()),
        pinned: if hidden { false } else { existing.as_ref().map(|m| m.pinned).unwrap_or(false) },
        archived: if hidden { false } else { existing.as_ref().map(|m| m.archived).unwrap_or(false) },
        default_source: existing.as_ref().and_then(|m| m.default_source.clone()),
        manual: existing.as_ref().map(|m| m.manual).unwrap_or(false),
        hidden,
        created_at: existing
            .as_ref()
            .map(|m| m.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
    };
    if state.runtime.store.upsert_project_meta(&meta).is_err() {
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error", "save failed");
    }
    if hidden {
        return json_response(serde_json::json!({ "ok": true, "root_path": norm, "hidden": true }));
    }
    match summary_for(&state, &norm) {
        Some(project) => json_response(serde_json::json!({ "ok": true, "project": project, "hidden": false })),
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

/// GET /api/projects/agent-index?root_path=<项目根>
/// 只读：各 Agent 在本项目的原生记忆目录与对话历史存放位置（项目级位置表）。
/// 未登记目录 404（project_not_found）；--no-memory 实例返回 enabled=false。
pub async fn get_agent_index(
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
            "index_path": "",
            "index_exists": false,
            "locations": [],
            "markdown": "",
        }));
    }
    // 顺手刷新索引文件（生成物）：接口返回的 index_exists 才与磁盘一致
    crate::agent_index::write_index(&state.runtime.store, Path::new(&root));
    let mut payload = crate::agent_index::index_payload(&state.runtime.store, &root);
    if let Some(object) = payload.as_object_mut() {
        object.insert("enabled".to_string(), Value::from(true));
    }
    json_response(payload)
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
    let hidden = projects::load_hidden_roots(&state.runtime.store).unwrap_or_default();
    let mut cache = HashMap::new();
    if let Some(root) = projects::resolve_project_root_filtered(
        workdir,
        &projects::home_normalized(),
        &manual,
        &hidden,
        &mut cache,
    ) {
        crate::project_memory::ensure_project_memory(Path::new(&root));
    }
}

/// 从时间线交接会话时，把源会话工作目录显式登记为本软件项目（manual=true），
/// 使交接线程归属该项目而非收件箱；已登记根幂等复用，返回 (项目根, 是否新登记)。
pub(crate) fn ensure_handoff_project(
    state: &SharedState,
    workdir: Option<&str>,
) -> Option<(String, bool)> {
    let raw = workdir.map(str::trim).filter(|v| !v.is_empty())?;
    let norm = normalize_path(raw);
    let home_norm = projects::home_normalized();
    if projects::is_non_project_root(&norm, &home_norm) || !Path::new(&norm).is_dir() {
        return None;
    }
    let manual = manual_roots(state);
    let mut cache = HashMap::new();
    let root = projects::resolve_new_project_root(&norm, &home_norm, &manual, &mut cache)?;
    let existing = state.runtime.store.get_project_meta(&root).ok().flatten();
    if existing.as_ref().is_some_and(|m| m.manual && !m.hidden) {
        return Some((root, false));
    }
    let now = now_iso();
    let meta = ProjectMeta {
        root_path: root.clone(),
        name: existing.as_ref().and_then(|m| m.name.clone()),
        pinned: existing.as_ref().map(|m| m.pinned).unwrap_or(false),
        archived: false,
        default_source: existing.as_ref().and_then(|m| m.default_source.clone()),
        manual: true,
        hidden: false,
        created_at: existing
            .as_ref()
            .map(|m| m.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
    };
    if state.runtime.store.upsert_project_meta(&meta).is_err() {
        return None;
    }
    Some((root, true))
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
    let hidden = projects::load_hidden_roots(&state.runtime.store).unwrap_or_default();
    let home_norm = projects::home_normalized();
    let mut cache = HashMap::new();
    let mut ids = Vec::new();
    for (tid, wd) in workdirs {
        let root = projects::resolve_project_root_filtered(&wd, &home_norm, &manual, &hidden, &mut cache);
        if root == target {
            ids.push(tid);
        }
    }
    Some(ids)
}

// ---- 项目任务（TASKS.md 真相源）与派单开工 ----

fn tasks_json(state: &SharedState, root: &str) -> Value {
    let workdir = Path::new(root);
    let mut payload = crate::project_memory::tasks_payload(workdir);
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("enabled".to_string(), Value::Bool(true));
        if let Some(tasks) = obj.get_mut("tasks").and_then(Value::as_array_mut) {
            for task in tasks.iter_mut() {
                let Some(tid) = task.get("thread_id").and_then(Value::as_str).map(String::from) else {
                    continue;
                };
                let found = state.runtime.store.get_thread(&tid).ok().flatten();
                if let Some(map) = task.as_object_mut() {
                    match found {
                        Some(t) => {
                            map.insert("thread_exists".to_string(), Value::Bool(true));
                            map.insert("thread_title".to_string(), Value::from(t.title));
                            map.insert("thread_source".to_string(), Value::from(t.source));
                        }
                        None => {
                            map.insert("thread_exists".to_string(), Value::Bool(false));
                        }
                    }
                }
            }
        }
    }
    payload
}

fn task_op_error(error: &str) -> Response {
    match error {
        "task_not_found" => error_response(StatusCode::NOT_FOUND, "task_not_found", "task not found"),
        "tasks_changed" => error_response(
            StatusCode::CONFLICT,
            "tasks_changed",
            "TASKS.md was modified elsewhere; reload tasks",
        ),
        "memory_disabled" => memory_disabled(),
        "workdir does not exist" => error_response(StatusCode::BAD_REQUEST, "workdir_missing", error),
        "write failed" => error_response(StatusCode::INTERNAL_SERVER_ERROR, "write_failed", error),
        _ => error_response(StatusCode::BAD_REQUEST, "invalid_task", error),
    }
}

fn task_root_and_enabled(
    state: &SharedState,
    root_path: Option<&str>,
) -> Result<(String, bool), Response> {
    let Some(raw) = root_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(invalid());
    };
    if raw.len() > 1000 {
        return Err(invalid());
    }
    let Some(root) = known_project_root(state, raw) else {
        return Err(not_found());
    };
    Ok((root, state.runtime.memory_enabled))
}

pub async fn get_tasks(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let root_param = query.get("root_path").and_then(|v| v.first()).map(String::as_str);
    let (root, enabled) = match task_root_and_enabled(&state, root_param) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !enabled {
        return json_response(serde_json::json!({ "enabled": false, "tasks": [] }));
    }
    json_response(tasks_json(&state, &root))
}

pub async fn update_project_task(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    if !state.runtime.memory_enabled {
        return memory_disabled();
    }
    let root_param = body.get("root_path").and_then(Value::as_str);
    let (root, _) = match task_root_and_enabled(&state, root_param) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let workdir = Path::new(&root);
    let Some(action) = body.get("action").and_then(Value::as_str) else {
        return invalid();
    };
    if action == "add" {
        let Some(text) = body.get("text").and_then(Value::as_str) else {
            return invalid();
        };
        return match crate::project_memory::add_task(workdir, text) {
            Ok(task) => {
                let mut out = tasks_json(&state, &root);
                out["task"] = serde_json::to_value(task).unwrap_or(Value::Null);
                json_response(out)
            }
            Err(e) => task_op_error(e),
        };
    }
    let Some(line_no) = body
        .get("line_no")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0 && *n <= 1_000_000)
        .map(|n| n as usize)
    else {
        return invalid();
    };
    let expected_text = body.get("expected_text").and_then(Value::as_str);
    match action {
        "status" => {
            let Some(status) = body.get("status").and_then(Value::as_str) else {
                return invalid();
            };
            match crate::project_memory::set_task_status(workdir, line_no, expected_text, status) {
                Ok(task) => {
                    let mut out = tasks_json(&state, &root);
                    out["task"] = serde_json::to_value(task).unwrap_or(Value::Null);
                    json_response(out)
                }
                Err(e) => task_op_error(e),
            }
        }
        "edit" => {
            let Some(text) = body.get("text").and_then(Value::as_str) else {
                return invalid();
            };
            match crate::project_memory::edit_task(workdir, line_no, expected_text, text) {
                Ok(task) => {
                    let mut out = tasks_json(&state, &root);
                    out["task"] = serde_json::to_value(task).unwrap_or(Value::Null);
                    json_response(out)
                }
                Err(e) => task_op_error(e),
            }
        }
        "remove" => match crate::project_memory::remove_task(workdir, line_no, expected_text) {
            Ok(()) => json_response(tasks_json(&state, &root)),
            Err(e) => task_op_error(e),
        },
        _ => invalid(),
    }
}

pub async fn dispatch_project_task(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    if !state.runtime.memory_enabled {
        return memory_disabled();
    }
    let (root, _) = match task_root_and_enabled(
        &state,
        body.get("root_path").and_then(Value::as_str),
    ) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let Some(line_no) = body
        .get("line_no")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0 && *n <= 1_000_000)
        .map(|n| n as usize)
    else {
        return invalid();
    };
    let Some(chat) = state.runtime.chat.as_ref() else {
        return error_response(StatusCode::CONFLICT, "chat_unavailable", "chat is disabled");
    };
    let workdir = Path::new(&root);
    let tasks = crate::project_memory::read_tasks(workdir);
    let Some(task) = tasks.iter().find(|t| t.line_no == line_no).cloned() else {
        return error_response(StatusCode::NOT_FOUND, "task_not_found", "task not found");
    };
    let preferred = body
        .get("source")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 100)
        .map(String::from)
        .or_else(|| {
            state
                .runtime
                .store
                .get_project_meta(&root)
                .ok()
                .flatten()
                .and_then(|m| m.default_source)
        })
        .unwrap_or_else(|| "kimi-code".to_string());
    let actual_source = match chat.pick_available_agent(&preferred) {
        Ok(s) => s,
        Err(e) => return super::chat_api::chat_error(&e.to_string()),
    };
    crate::project_memory::ensure_project_memory(workdir);
    let short_title = {
        let s: String = task.text.chars().take(52).collect();
        format!("任务：{s}")
    };
    let thread = match chat.create_thread(
        &actual_source,
        Some(&root),
        Some(&short_title),
        &serde_json::Map::new(),
        false,
    ) {
        Ok(t) => t,
        Err(e) => return super::chat_api::chat_error(&e.to_string()),
    };
    let linked_task = match crate::project_memory::link_task_to_thread(workdir, line_no, &thread.id) {
        Ok(t) => t,
        Err(e) => return task_op_error(e),
    };

    let mem_dir = crate::project_memory::resolve_memory_dir(workdir);
    let prompt = format!(
        "请直接开始完成以下项目任务，动手执行并给出验证结果（不要只给计划）：\n\n\
         任务：{task_text}\n\n\
         项目根目录：{root}\n\
         共享项目记忆文件（开始时可按需阅读；完成过程中有状态/决策变化请同步更新对应文件，不要虚构完成项）：\n\
         - {proj_md}\n\
         - {dec_md}\n\
         - {tasks_md}\n\n\
         完成后请简要汇报改了什么、如何验证的。",
        task_text = task.text,
        root = root,
        proj_md = mem_dir.join(crate::project_memory::PROJECT_FILE).display(),
        dec_md = mem_dir.join(crate::project_memory::DECISIONS_FILE).display(),
        tasks_md = mem_dir.join(crate::project_memory::TASKS_FILE).display(),
    );

    let mut out = serde_json::json!({
        "thread": serde_json::to_value(&thread).unwrap_or(Value::Null),
        "task": serde_json::to_value(&linked_task).unwrap_or(Value::Null),
        "started": false,
        "task_id": Value::Null,
        "warning": Value::Null,
    });
    match chat.start_turn(&thread.id, &prompt, &[]) {
        Ok(task_id) => {
            out["started"] = Value::Bool(true);
            out["task_id"] = Value::from(task_id);
        }
        Err(error) => {
            let msg = error.to_string();
            crate::logging::warn(&format!(
                "task dispatch thread created but start failed: thread={} err={msg}",
                thread.id
            ));
            out["warning"] = Value::from(msg);
        }
    }
    json_response(out)
}

/// 手动「一键整理记忆」：起一个项目内 Agent 对话去读并更新三件套（默认不开每轮自动 record turn）。
pub async fn organize_memory(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    if !state.runtime.memory_enabled {
        return memory_disabled();
    }
    let (root, _) = match task_root_and_enabled(
        &state,
        body.get("root_path").and_then(Value::as_str),
    ) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let Some(chat) = state.runtime.chat.as_ref() else {
        return error_response(StatusCode::CONFLICT, "chat_unavailable", "chat is disabled");
    };
    let workdir = Path::new(&root);
    crate::project_memory::ensure_project_memory(workdir);
    let preferred = body
        .get("source")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 100)
        .map(String::from)
        .or_else(|| {
            state
                .runtime
                .store
                .get_project_meta(&root)
                .ok()
                .flatten()
                .and_then(|m| m.default_source)
        })
        .unwrap_or_else(|| "kimi-code".to_string());
    let actual_source = match chat.pick_available_agent(&preferred) {
        Ok(s) => s,
        Err(e) => return super::chat_api::chat_error(&e.to_string()),
    };
    let thread = match chat.create_thread(
        &actual_source,
        Some(&root),
        Some("整理项目记忆"),
        &serde_json::Map::new(),
        false,
    ) {
        Ok(t) => t,
        Err(e) => return super::chat_api::chat_error(&e.to_string()),
    };

    let mem_dir = crate::project_memory::resolve_memory_dir(workdir);
    let prompt = format!(
        "请整理本项目的共享记忆文件（先读取现有内容再修改，保留有效信息，不要推倒重写）：\n\
         1. {proj_md}：结合项目最近工作摘要（稍后随本说明一并附上）和必要的仓库现状检查（如 git log -n 5），\
         更新「当前状态」与「下一步」小节，去掉过时占位文字，保留仍有用的背景。\n\
         2. {dec_md}：这是 append-only 决策记录，只在确有新决策时追加条目，绝不删改已有条目。\n\
         3. {tasks_md}：保持 `- [ ]` / `- [x]` / `- [!]` 语法；保留所有未完成任务的原文与行末 `<!-- thread:... -->` 标记（一个标记都不能丢、不能改），\
         保留任务下的「最近结论」子行；已完成的条目可集中移到文件底部「## 已完成」小节。\n\
         完成后用不超过 5 行简要汇报改了哪几个文件、主要变化。",
        proj_md = mem_dir.join(crate::project_memory::PROJECT_FILE).display(),
        dec_md = mem_dir.join(crate::project_memory::DECISIONS_FILE).display(),
        tasks_md = mem_dir.join(crate::project_memory::TASKS_FILE).display(),
    );
    let mut out = serde_json::json!({
        "thread": serde_json::to_value(&thread).unwrap_or(Value::Null),
        "started": false,
        "task_id": Value::Null,
        "warning": Value::Null,
    });
    match chat.start_turn(&thread.id, &prompt, &[]) {
        Ok(task_id) => {
            out["started"] = Value::Bool(true);
            out["task_id"] = Value::from(task_id);
        }
        Err(error) => {
            out["warning"] = Value::from(error.to_string());
        }
    }
    json_response(out)
}

pub async fn list_worktrees(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(root_raw) = query.get("root_path").and_then(|v| v.first()).map(String::as_str) else {
        return invalid();
    };
    let Some(root) = known_project_root(&state, root_raw) else {
        return not_found();
    };
    if !projects::is_git_workdir(&root) {
        return json_response(serde_json::json!({
            "is_git": false,
            "worktrees": [],
            "branches": [],
            "available_branches": [],
        }));
    }
    match projects::list_git_worktrees(&root) {
        Ok(list) => {
            let branches = projects::list_git_branches(&root);
            let used: std::collections::HashSet<&str> = list
                .iter()
                .filter_map(|w| w.branch.as_deref())
                .collect();
            let available_branches: Vec<String> = branches
                .iter()
                .filter(|b| !used.contains(b.as_str()))
                .cloned()
                .collect();
            let items: Vec<Value> = list
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    serde_json::json!({
                        "path": w.path,
                        "branch": w.branch,
                        "head": w.head,
                        "detached": w.detached,
                        "is_main": i == 0,
                        "is_current": w.path == root,
                    })
                })
                .collect();
            json_response(serde_json::json!({
                "is_git": true,
                "worktrees": items,
                "branches": branches,
                "available_branches": available_branches,
            }))
        }
        Err(error) => error_response(StatusCode::BAD_REQUEST, "worktree_list_failed", &error),
    }
}

fn valid_worktree_branch_arg(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= 120
        && !value.starts_with('-')
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn ensure_worktree_dir_excluded(root: &str) {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--git-path", "info/exclude"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .output();
    let Ok(out) = out else {
        crate::logging::warn(&format!("worktree exclude: rev-parse failed root={root}"));
        return;
    };
    if !out.status.success() {
        crate::logging::warn(&format!("worktree exclude: rev-parse non-zero root={root}"));
        return;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let raw_path = PathBuf::from(raw.trim());
    let exclude_path = if raw_path.is_absolute() {
        raw_path
    } else {
        Path::new(root).join(raw_path)
    };
    let mut content = std::fs::read_to_string(&exclude_path).unwrap_or_default();
    if content.lines().any(|line| line.trim() == "/.worktree/") {
        return;
    }
    if let Some(parent) = exclude_path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            crate::logging::warn(&format!("worktree exclude: create parent failed root={root} error={e}"));
            return;
        }
    }
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str("/.worktree/\n");
    if let Err(e) = std::fs::write(&exclude_path, content) {
        crate::logging::warn(&format!("worktree exclude: write failed root={root} error={e}"));
    }
}

pub async fn add_worktree(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(payload) = body.as_object() else {
        return invalid();
    };
    let Some(raw_root) = payload.get("root_path").and_then(Value::as_str) else {
        return invalid();
    };
    let Some(root) = known_project_root(&state, raw_root) else {
        return not_found();
    };
    if !projects::is_git_workdir(&root) {
        return error_response(StatusCode::BAD_REQUEST, "not_git_repo", "not a git repository");
    }
    let branch = payload
        .get("branch")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if !valid_worktree_branch_arg(branch) {
        return error_response(StatusCode::BAD_REQUEST, "invalid_branch", "invalid branch name");
    }
    let mode = payload
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("new");
    if mode != "new" && mode != "existing" {
        return error_response(StatusCode::BAD_REQUEST, "invalid_mode", "mode must be new or existing");
    }
    let check_ref = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["check-ref-format", "--branch", branch])
        .env("GIT_TERMINAL_PROMPT", "0")
        .output();
    match check_ref {
        Ok(out) if out.status.success() => {}
        _ => return error_response(StatusCode::BAD_REQUEST, "invalid_branch", "invalid branch name"),
    }

    let base_ref = payload
        .get("base_ref")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("HEAD");
    if !valid_worktree_branch_arg(base_ref) || base_ref.len() > 200 {
        return error_response(StatusCode::BAD_REQUEST, "invalid_base_ref", "invalid base ref");
    }

    let Some(raw_target) = payload.get("path").and_then(Value::as_str).map(str::trim) else {
        return invalid();
    };
    if raw_target.len() > 1000 || !Path::new(raw_target).is_absolute() {
        return error_response(StatusCode::BAD_REQUEST, "invalid_worktree_path", "worktree path must be absolute");
    }
    let target_norm = normalize_path(raw_target);
    if projects::is_non_project_root(&target_norm, &projects::home_normalized()) {
        return error_response(StatusCode::BAD_REQUEST, "invalid_worktree_path", "invalid worktree path");
    }
    let dot_wt_prefix = format!("{root}/.worktree/");
    let in_dot_worktree = target_norm.starts_with(&dot_wt_prefix)
        && target_norm.len() > dot_wt_prefix.len()
        && !target_norm[dot_wt_prefix.len()..].ends_with('/');
    if (target_norm == root || target_norm.starts_with(&format!("{root}/"))) && !in_dot_worktree {
        return error_response(
            StatusCode::BAD_REQUEST,
            "worktree_inside_repo",
            "worktree must be outside the repository or directly under .worktree/",
        );
    }
    let target_path = PathBuf::from(&target_norm);
    if target_path.exists() {
        return error_response(
            StatusCode::CONFLICT,
            "worktree_path_exists",
            "target directory already exists",
        );
    }
    let mut created_external_parent: Option<PathBuf> = None;


    let verify_base = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["rev-parse", "--verify", "--quiet", base_ref])
        .env("GIT_TERMINAL_PROMPT", "0")
        .output();
    if !matches!(verify_base, Ok(ref out) if out.status.success()) {
        return error_response(StatusCode::BAD_REQUEST, "invalid_base_ref", "base ref not found");
    }

    let cleanup_created_parent = |slot: &Option<PathBuf>| {
        if let Some(path) = slot {
            let _ = std::fs::remove_dir(path);
        }
    };
    if let Some(parent) = target_path.parent() {
        if !parent.is_dir() {
            let existed = parent.exists();
            if std::fs::create_dir_all(parent).is_err() {
                return error_response(StatusCode::INTERNAL_SERVER_ERROR, "worktree_parent_create_failed", "failed to create worktree parent directory");
            }
            if !existed { created_external_parent = Some(parent.to_path_buf()); }
        }
    } else {
        return invalid();
    }

    let mut args: Vec<String> = vec![
        "-C".to_string(),
        root.clone(),
        "worktree".to_string(),
        "add".to_string(),
    ];
    if mode == "new" {
        args.push("-b".to_string());
        args.push(branch.to_string());
        args.push(target_norm.clone());
        args.push(base_ref.to_string());
    } else {
        args.push(target_norm.clone());
        args.push(branch.to_string());
    }
    let args_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let run = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::process::Command::new("git")
            .args(&args_refs)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output(),
    )
    .await;
    let output = match run {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            cleanup_created_parent(&created_external_parent);
            return error_response(StatusCode::INTERNAL_SERVER_ERROR, "worktree_add_failed", &e.to_string());
        }
        Err(_) => {
            cleanup_created_parent(&created_external_parent);
            return error_response(StatusCode::GATEWAY_TIMEOUT, "worktree_add_timeout", "git worktree add timed out");
        }
    };
    if !output.status.success() {
        cleanup_created_parent(&created_external_parent);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("git worktree add failed");
        let msg: String = msg.chars().take(300).collect();
        return error_response(StatusCode::CONFLICT, "worktree_add_failed", &msg);
    }

    if in_dot_worktree {
        ensure_worktree_dir_excluded(&root);
    }

    let existing_target_meta = state.runtime.store.get_project_meta(&target_norm).ok().flatten();
    let parent_meta = state.runtime.store.get_project_meta(&root).ok().flatten();
    let now = now_iso();
    let meta = ProjectMeta {
        root_path: target_norm.clone(),
        name: existing_target_meta.as_ref().and_then(|m| m.name.clone()),
        pinned: false,
        archived: false,
        hidden: false,
        default_source: existing_target_meta
            .as_ref()
            .and_then(|m| m.default_source.clone())
            .or_else(|| parent_meta.as_ref().and_then(|m| m.default_source.clone())),
        manual: true,
        created_at: existing_target_meta
            .as_ref()
            .map(|m| m.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
    };
    if let Err(e) = state.runtime.store.upsert_project_meta(&meta) {
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error", &e.to_string());
    }
    auto_init_memory_for_workdir(&state, &target_norm);
    match summary_for(&state, &target_norm) {
        Some(project) => json_response(serde_json::json!({
            "project": project,
            "path": target_norm,
            "root_path": target_norm,
            "branch": branch,
        })),
        None => json_response(serde_json::json!({
            "project": { "root_path": target_norm, "name": branch, "git_branch": branch },
            "path": target_norm,
            "root_path": target_norm,
            "branch": branch,
        })),
    }
}

/// GET /api/projects/worktree/check?root_path=<repo>&path=<worktree>
/// 删除前检查：未提交/未跟踪文件 + 尚未合并到主分支的提交，供前端决定是否二次确认。
pub async fn check_worktree(
    State(state): State<SharedState>,
    RawQuery(raw): RawQuery,
) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(root_raw) = query.get("root_path").and_then(|v| v.first()).map(String::as_str) else {
        return invalid();
    };
    let Some(root) = known_project_root(&state, root_raw) else {
        return not_found();
    };
    if !projects::is_git_workdir(&root) {
        return error_response(StatusCode::BAD_REQUEST, "not_git_repo", "not a git repository");
    }
    let Some(raw_target) = query.get("path").and_then(|v| v.first()).map(String::as_str) else {
        return invalid();
    };
    let (target_norm, pos, list) = match resolve_registered_worktree(&root, raw_target) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let main_root = normalize_path(&list[0].path);
    let check = projects::check_worktree_safety(&main_root, &list[pos]);
    json_response(serde_json::json!({ "path": target_norm, "check": check }))
}

/// POST /api/projects/worktree/remove { root_path, path, force?=false }
/// 有未提交改动或未合并提交时必须 force=true（用户已确认）才能从硬盘删除。
pub async fn remove_worktree(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(payload) = body.as_object() else {
        return invalid();
    };
    let Some(raw_root) = payload.get("root_path").and_then(Value::as_str) else {
        return invalid();
    };
    let Some(root) = known_project_root(&state, raw_root) else {
        return not_found();
    };
    if !projects::is_git_workdir(&root) {
        return error_response(StatusCode::BAD_REQUEST, "not_git_repo", "not a git repository");
    }
    let force = match payload.get("force") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(v)) => *v,
        Some(_) => return invalid(),
    };
    let Some(raw_target) = payload.get("path").and_then(Value::as_str).map(str::trim) else {
        return invalid();
    };
    let (target_norm, pos, list) = match resolve_registered_worktree(&root, raw_target) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let main_root = normalize_path(&list[0].path);
    let check = projects::check_worktree_safety(&main_root, &list[pos]);
    if check.needs_confirm && !force {
        return confirmation_required(&check);
    }
    if let Err(resp) = run_worktree_remove(&main_root, &target_norm, force, check.dirty).await {
        return resp;
    }

    tombstone_project(&state, &target_norm);
    json_response(serde_json::json!({
        "removed": true,
        "path": target_norm,
        "check": check,
    }))
}

/// POST /api/projects/delete-disk { root_path, force?=false }
/// 仅允许把「已归档」或「已移除」的项目从硬盘永久删除；活动项目需先归档/移除。
/// linked worktree 走 git worktree remove 并复用安全确认门禁，其余目录直接 remove_dir_all。
pub async fn delete_project_from_disk(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(payload) = body.as_object() else {
        return invalid();
    };
    let Some(raw_root) = payload.get("root_path").and_then(Value::as_str).map(str::trim) else {
        return invalid();
    };
    if raw_root.is_empty() || raw_root.len() > 1000 || !Path::new(raw_root).is_absolute() {
        return invalid();
    }
    let root = normalize_path(raw_root);
    if projects::is_non_project_root(&root, &projects::home_normalized()) {
        return not_found();
    }
    let meta = match state.runtime.store.get_project_meta(&root) {
        Ok(meta) => meta,
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error", "read failed"),
    };
    let Some(meta) = meta else {
        return not_found();
    };
    if !meta.manual {
        return not_found();
    }
    if !meta.hidden && !meta.archived {
        return error_response(
            StatusCode::CONFLICT,
            "project_not_archived_or_removed",
            "archive or remove the project before deleting it from disk",
        );
    }
    let force = match payload.get("force") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(v)) => *v,
        Some(_) => return invalid(),
    };

    let existed = Path::new(&root).is_dir();
    if projects::is_git_workdir(&root) {
        if let Ok(list) = projects::list_git_worktrees(&root) {
            let main_root = normalize_path(&list[0].path);
            match list.iter().position(|w| w.path == root) {
                Some(0) if list.len() > 1 => {
                    return error_response(
                        StatusCode::CONFLICT,
                        "main_worktree_with_linked",
                        "remove linked worktrees before deleting the main working tree",
                    );
                }
                Some(pos) if pos > 0 => {
                    let check = projects::check_worktree_safety(&main_root, &list[pos]);
                    if check.needs_confirm && !force {
                        return confirmation_required(&check);
                    }
                    if let Err(resp) = run_worktree_remove(&main_root, &root, force, check.dirty).await {
                        return resp;
                    }
                    tombstone_project(&state, &root);
                    return json_response(serde_json::json!({
                        "deleted": true,
                        "path": root,
                        "existed": existed,
                        "worktree": true,
                        "check": check,
                    }));
                }
                _ => {}
            }
        }
    }
    if existed {
        if let Err(e) = tokio::fs::remove_dir_all(Path::new(&root)).await {
            return error_response(
                StatusCode::CONFLICT,
                "disk_delete_failed",
                &format!("failed to delete directory: {e}"),
            );
        }
    }
    tombstone_project(&state, &root);
    json_response(serde_json::json!({
        "deleted": true,
        "path": root,
        "existed": existed,
        "worktree": false,
    }))
}
