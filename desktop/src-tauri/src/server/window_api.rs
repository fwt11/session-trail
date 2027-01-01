//! 无边框原生窗口控制：供自绘顶栏按钮与拖拽区调用（与现有 key 鉴权中间件共用）。
//! 关窗沿用托盘常驻语义（hide），最小化/最大化切换由后端直接操作 WebviewWindow，
//! 不依赖远程回环页能否拿到 Tauri 全局 JS API 或 ACL 授权。

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use tauri::Manager;

static APP_HANDLE: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

pub fn set_app_handle(handle: tauri::AppHandle) {
    let _ = APP_HANDLE.set(handle);
}

fn main_window() -> Option<tauri::WebviewWindow> {
    APP_HANDLE.get().and_then(|h| h.get_webview_window("main"))
}

fn win_response(status: StatusCode, value: Value) -> Response {
    let mut response = (status, Json(value)).into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

pub async fn window_state() -> Response {
    match main_window() {
        Some(win) => win_response(StatusCode::OK, json!({
            "available": true,
            "maximized": win.is_maximized().unwrap_or(false),
        })),
        None => win_response(StatusCode::OK, json!({
            "available": false,
            "maximized": false,
        })),
    }
}

pub async fn window_control(body: axum::extract::Json<Value>) -> Response {
    let action = body.get("action").and_then(Value::as_str).unwrap_or("");
    if !matches!(action, "minimize" | "toggle_maximize" | "close" | "drag") {
        return win_response(StatusCode::BAD_REQUEST, json!({
            "ok": false,
            "error": "invalid window action",
            "code": "invalid_request",
        }));
    }
    let Some(win) = main_window() else {
        return win_response(StatusCode::CONFLICT, json!({
            "ok": false,
            "error": "window unavailable",
            "code": "window_unavailable",
        }));
    };
    let result = match action {
        "minimize" => win.minimize(),
        "toggle_maximize" => {
            if win.is_maximized().unwrap_or(false) {
                win.unmaximize()
            } else {
                win.maximize()
            }
        }
        "close" => win.hide(),
        "drag" => win.start_dragging(),
        _ => unreachable!(),
    };
    match result {
        Ok(()) => win_response(StatusCode::OK, json!({
            "ok": true,
            "maximized": win.is_maximized().unwrap_or(false),
        })),
        Err(error) => win_response(StatusCode::INTERNAL_SERVER_ERROR, json!({
            "ok": false,
            "message": error.to_string(),
        })),
    }
}
