//! 静态资源：rust-embed 内嵌 ui/（前端源目录已入版本库，build.rs 只做存在性校验
//! 与内容哈希注入），白名单路由 + 安全响应头逐条对齐历史实现的行为。

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

// 必须真实经 env!() 引用 build.rs 注入的 ui 内容哈希，rustc 才会把哈希变化计入重编条件；
// 仅声明 rustc-env 而不在代码中读取不会触发重编（曾致 cargo build 后仍服务旧 app.js）。
#[allow(dead_code)]
const UI_CONTENT_HASH: &str = env!("SESSION_TRAIL_UI_HASH");

#[derive(RustEmbed)]
#[folder = "ui/"]
struct Ui;

/// 各 agent 官方图标白名单（防穿越；对齐 server.LOGO_FILES）
const LOGO_FILES: &[(&str, &str)] = &[
    ("codebuddy", "codebuddy.png"),
    ("zcode", "zcode.png"),
    ("minimax-code", "minimax-code.png"),
    ("kimi-code", "kimi-code.ico"),
    ("opencode", "opencode.ico"),
];

pub async fn index() -> Response {
    serve_file("index.html", "text/html; charset=utf-8", false)
}

pub async fn styles_css() -> Response {
    serve_file("styles.css", "text/css; charset=utf-8", false)
}

pub async fn app_js() -> Response {
    serve_file("app.js", "application/javascript; charset=utf-8", false)
}

pub async fn i18n_js() -> Response {
    serve_file("i18n.js", "application/javascript; charset=utf-8", false)
}

/// 内容安全策略。
///
/// `script-src 'self' 'sha256-…'` 里的哈希对应 index.html 中**唯一**那段内联脚本
/// （首帧前解析主题与语言，避免暗色用户闪白）。该脚本自 0.2.9 起就被
/// `script-src 'self'` 拦死（2026-12-27 修复）；哈希按字节计算，改动那段脚本
/// 必须同步更新本常量与 `src/session_trail/server.py` 的同名字面量——
/// `server/mod.rs` 的守卫单测会在漂移时变红。
///
/// `img-src` 含 `blob:`：附件缩略图（object URL）与消息里的图片（带 key 头取回后
/// 转 blob）都要用它——不放行的话图片会被 CSP 拦掉、只留一个碎图标。
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; connect-src 'self'; img-src 'self' data: blob:; style-src 'self'; script-src 'self' 'sha256-Jcywm8jb8fj097iNiiuPXDTj/5GbjGqImBngS0fdkAE='; base-uri 'none'; frame-ancestors 'none'";

pub async fn favicon_png() -> Response {
    serve_file("favicon.png", "image/png", false)
}

pub async fn logo(axum::extract::Path(source): axum::extract::Path<String>) -> Response {
    let file = LOGO_FILES
        .iter()
        .find(|(name, _)| *name == source)
        .map(|(_, file)| *file);
    match file {
        Some(file) => {
            let content_type = if file.ends_with(".png") {
                "image/png"
            } else {
                "image/x-icon"
            };
            let mut response = serve_file(&format!("logos/{file}"), content_type, false);
            // Python 版 logo 走独立缓存策略（_logo，无安全头，缓存一周）
            let headers = response.headers_mut();
            headers.remove(header::CACHE_CONTROL);
            headers.insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=604800"),
            );
            response
        }
        None => error_404(),
    }
}

fn serve_file(path: &str, content_type: &str, cacheable: bool) -> Response {
    match Ui::get(path) {
        Some(file) => {
            let mut response = (
                StatusCode::OK,
                [(header::CONTENT_TYPE, content_type)],
                file.data,
            )
                .into_response();
            let headers = response.headers_mut();
            if cacheable {
                headers.insert(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, max-age=604800"),
                );
            } else {
                apply_security_headers(headers);
            }
            response
        }
        None => error_404(),
    }
}

/// 对齐 server.py `_respond` 的响应头集合（API 与静态资源同用）。
pub fn apply_security_headers(headers: &mut axum::http::HeaderMap) {
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
}

fn error_404() -> Response {
    let body = serde_json::json!({ "error": "invalid request" });
    let mut response = (StatusCode::NOT_FOUND, axum::Json(body)).into_response();
    apply_security_headers(response.headers_mut());
    response
}
