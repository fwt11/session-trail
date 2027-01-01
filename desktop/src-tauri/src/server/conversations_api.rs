use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::conversations::{collect_conversation_summaries, filter_conversations, ConversationQuery};
use super::SharedState;

fn respond(status: StatusCode, value: Value) -> Response {
    let mut response = (status, Json(value)).into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

fn ok(value: Value) -> Response {
    respond(StatusCode::OK, value)
}

fn last<'a>(map: &'a HashMap<String, Vec<String>>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(|values| values.last()).map(String::as_str)
}

fn bool_param(map: &HashMap<String, Vec<String>>, key: &str) -> bool {
    matches!(last(map, key), Some("true" | "1"))
}

fn query_from_raw(raw: Option<&str>) -> ConversationQuery {
    let map = super::api::parse_query(raw);
    let sources = last(&map, "sources")
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let limit = last(&map, "limit")
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(50)
        .min(1000);
    let offset = last(&map, "offset").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
    ConversationQuery {
        project: last(&map, "project").map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        origin: last(&map, "origin").unwrap_or("all").to_string(),
        hidden: bool_param(&map, "hidden"),
        source: last(&map, "source").filter(|s| !s.is_empty()).map(str::to_string),
        sources,
        workdir: last(&map, "workdir").filter(|s| !s.is_empty()).map(str::to_string),
        group: last(&map, "group").filter(|s| !s.is_empty()).map(str::to_string),
        query: last(&map, "query").filter(|s| !s.is_empty()).map(str::to_string),
        since: last(&map, "since").filter(|s| !s.is_empty()).map(str::to_string),
        until: last(&map, "until").filter(|s| !s.is_empty()).map(str::to_string),
        attention_only: bool_param(&map, "attention"),
        running_only: bool_param(&map, "running"),
        limit,
        offset,
    }
}

pub async fn list_conversations(State(state): State<SharedState>, RawQuery(raw): RawQuery) -> Response {
    let Some(chat) = state.runtime.chat.as_ref() else {
        return ok(json!({ "items": [], "total": 0, "has_more": false }));
    };
    let all = collect_conversation_summaries(&state.runtime.store, chat.as_ref());
    let q = query_from_raw(raw.as_deref());
    let (items, total) = filter_conversations(all, &q);
    let has_more = q.offset.saturating_add(items.len()) < total;
    ok(json!({ "items": items, "total": total, "has_more": has_more }))
}

fn find_summary(state: &SharedState, key: &str) -> Option<crate::models::ConversationSummary> {
    let chat = state.runtime.chat.as_ref()?;
    collect_conversation_summaries(&state.runtime.store, chat.as_ref())
        .into_iter()
        .find(|item| item.key == key)
}

fn not_found_response() -> Response {
    respond(
        StatusCode::CONFLICT,
        json!({ "error": "conversation not found", "code": "conversation_not_found", "message": "conversation not found" }),
    )
}

pub async fn hide_conversation(State(state): State<SharedState>, Json(body): Json<Value>) -> Response {
    let Some(key) = body.get("key").and_then(Value::as_str) else {
        return respond(StatusCode::BAD_REQUEST, json!({ "error": "invalid request" }));
    };
    let Some(hidden) = body.get("hidden").and_then(Value::as_bool) else {
        return respond(StatusCode::BAD_REQUEST, json!({ "error": "invalid request" }));
    };
    let Some(item) = find_summary(&state, key) else {
        return not_found_response();
    };
    let native_key = item
        .native
        .as_ref()
        .map(|n| (n.source.as_str(), n.session_id.as_str()))
        .or_else(|| item.native_session_id.as_deref().map(|sid| (item.source.as_str(), sid)));
    if state.runtime.store.set_conversation_hidden(item.thread_id.as_deref(), native_key, hidden).is_err() {
        return respond(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": "store error" }));
    }
    ok(json!({ "ok": true, "hidden": hidden }))
}

pub async fn rename_conversation(State(state): State<SharedState>, Json(body): Json<Value>) -> Response {
    let Some(key) = body.get("key").and_then(Value::as_str) else {
        return respond(StatusCode::BAD_REQUEST, json!({ "error": "invalid request" }));
    };
    let Some(title) = body.get("title").and_then(Value::as_str).map(str::trim) else {
        return respond(StatusCode::BAD_REQUEST, json!({ "error": "invalid request" }));
    };
    if title.is_empty() || title.chars().count() > 200 {
        return respond(StatusCode::BAD_REQUEST, json!({ "error": "invalid title" }));
    }
    let Some(item) = find_summary(&state, key) else {
        return not_found_response();
    };
    let native_key = item
        .native
        .as_ref()
        .map(|n| (n.source.as_str(), n.session_id.as_str()))
        .or_else(|| item.native_session_id.as_deref().map(|sid| (item.source.as_str(), sid)));
    let now = crate::store::utc_now();
    if state.runtime.store.rename_conversation(item.thread_id.as_deref(), native_key, title, &now).is_err() {
        return respond(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": "store error" }));
    }
    ok(json!({ "ok": true, "title": title }))
}
