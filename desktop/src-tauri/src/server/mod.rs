//! 内嵌 HTTP 后端：同形复刻 Python 版 server.py 的 API 面（M1 子集）。
//!
//! 鉴权语义逐条对齐 server.py:879-887：
//! - Host 头必须精确等于 `127.0.0.1:{port}`（防 DNS rebinding）
//! - `/api/*` GET 需 `X-Session-Trail-Key` 头（恒时比较）
//! - `/api/*` POST 额外要求 `Origin == base_url`
//!
//! key 每次启动随机生成，入口 URL 形如 `http://127.0.0.1:{port}/?key=...`，
//! 与 Python 版契约一致（前端从 URL 读 key 后写 sessionStorage 并抹掉）。

pub mod api;
pub mod auth;
pub mod chat_api;
pub mod conversations_api;
pub mod embed;
pub mod projects_api;
pub mod git_api;
pub mod window_api;

/// chat send 的 prompt 上限（Python CHAT_BODY_MAX）
pub const CHAT_BODY_MAX: usize = 64 * 1024;

use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use rand::Rng;

use crate::runtime::Runtime;

#[derive(Clone)]
pub struct AppState {
    pub key: String,
    pub base_url: String,
    /// Host 头的精确期望值（`127.0.0.1:{port}`）
    pub host_header: String,
    pub runtime: Arc<Runtime>,
}

pub type SharedState = Arc<AppState>;

/// 启动内嵌后端，返回带 key 的入口 URL。`port=0` 绑定随机端口。
pub async fn start_server(port: u16, runtime: Arc<Runtime>) -> Result<String, String> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|error| format!("bind 127.0.0.1:{port}: {error}"))?;
    let bound = listener.local_addr().map_err(|error| error.to_string())?;
    let port = bound.port();
    let key = generate_key();
    let base_url = format!("http://127.0.0.1:{port}");
    let state: SharedState = Arc::new(AppState {
        key: key.clone(),
        host_header: format!("127.0.0.1:{port}"),
        base_url: base_url.clone(),
        runtime: runtime.clone(),
    });
    // 聊天后台任务（空闲回收 + 配置预取）在 tokio 上下文内启动
    if let Some(chat) = runtime.chat.as_ref() {
        chat.start_background();
    }
    let router = router(state);
    crate::logging::info(&format!(
        "server listening on 127.0.0.1:{port} (access key generated, never logged)"
    ));
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router).await {
            eprintln!("[server] {error}");
            crate::logging::error(&format!("serve loop exited: {error}"));
        }
    });
    Ok(format!("{base_url}/?key={key}"))
}

/// 无头模式入口（`serve` 子命令）：不建窗口，stdout 打印入口 URL（与
/// Python `serve` 的 stdout 契约一致），Ctrl-C 退出。
pub fn serve_headless(
    port: u16,
    home: Option<String>,
    data_dir: Option<String>,
    no_watch: bool,
    no_content_index: bool,
    no_memory: bool,
    verbose: bool,
) -> i32 {
    // 文件日志尽早初始化（后续 build_runtime 失败也能留痕）
    let resolved_data_dir = data_dir.clone().map(std::path::PathBuf::from).or_else(|| {
        dirs::home_dir().map(|home_dir| home_dir.join(".session-trail"))
    });
    crate::logging::init(resolved_data_dir.as_deref(), verbose);
    let runtime = match build_runtime(home, data_dir, !no_watch, !no_content_index, !no_memory) {
        Ok(runtime) => Arc::new(runtime),
        Err(error) => {
            eprintln!("[runtime] {error}");
            crate::logging::error(&format!("runtime build failed: {error}"));
            return 1;
        }
    };
    // serve 启动时后台强制刷新一次更新检查（绕过一天缓存），失败静默
    if let Some(data_dir) = runtime.data_dir.clone() {
        crate::update::refresh_update_cache_background(data_dir);
    }
    let runtime_for_server = runtime.clone();
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let code = runtime.block_on(async move {
        match start_server(port, runtime_for_server).await {
            Ok(url) => {
                println!("{url}");
                // 保持进程运行直到 Ctrl-C（扫描循环是独立线程）
                let _ = tokio::signal::ctrl_c().await;
                0
            }
            Err(error) => {
                eprintln!("[server] {error}");
                crate::logging::error(&format!("server failed: {error}"));
                1
            }
        }
    });
    code
}

/// 组装后端运行时（GUI 与 serve 共用）。
pub fn build_runtime(
    home: Option<String>,
    data_dir: Option<String>,
    watch: bool,
    content: bool,
    memory: bool,
) -> Result<Runtime, String> {
    // 桌面启动 PATH 补全（serve 子进程与探测共享，对齐 cli.main）
    crate::pathenv::augment_process_path(&[]);
    let home = match home {
        Some(path) => std::path::PathBuf::from(path),
        None => dirs::home_dir().ok_or("cannot resolve home directory")?,
    };
    let data_dir = match data_dir {
        Some(path) => std::path::PathBuf::from(path),
        None => home.join(".session-trail"),
    };
    Runtime::start(&home, &data_dir, watch, content, memory)
}

fn router(state: SharedState) -> Router {
    Router::new()
        .route("/api/chat/capabilities", get(chat_api::chat_capabilities_real))
        .route("/api/chat/threads", get(chat_api::chat_threads))
        .route("/api/conversations", get(conversations_api::list_conversations))
        .route("/api/window/state", get(window_api::window_state))
        .route("/api/git/log", get(git_api::git_log))
        .route("/api/window/control", post(window_api::window_control))
        .route("/api/conversations/hide", post(conversations_api::hide_conversation))
        .route("/api/conversations/rename", post(conversations_api::rename_conversation))
        .route("/api/chat/threads/read", post(chat_api::chat_threads_read))
        .route("/api/chat/thread", get(chat_api::chat_thread))
        .route("/api/chat/new", post(chat_api::chat_new))
        .route("/api/chat/send", post(chat_api::chat_send).layer(axum::extract::DefaultBodyLimit::max(15 * 1024 * 1024)))
        .route("/api/chat/cancel", post(chat_api::chat_cancel))
        .route("/api/chat/stream", get(chat_api::chat_stream))
        .route("/api/chat/config", get(chat_api::chat_config))
        .route("/api/chat/commands", get(chat_api::chat_commands))
        .route("/api/chat/config-defaults", get(chat_api::chat_config_defaults))
        .route("/api/chat/config-refresh", get(chat_api::chat_config_refresh))
        .route("/api/chat/approvals", get(chat_api::chat_approvals))
        .route("/api/chat/activity", get(chat_api::chat_activity))
        .route("/api/chat/plan", get(chat_api::chat_plan))
        .route("/api/chat/subagents", get(chat_api::chat_subagents))
        .route("/api/chat/threads/pin", post(chat_api::chat_thread_pin))
        .route("/api/chat/threads/emoji", post(chat_api::chat_thread_emoji))
        .route("/api/chat/approvals/decision", post(chat_api::chat_approval_decision))
        .route("/api/chat/agent", post(chat_api::chat_agent))
        .route("/api/chat/settings", post(chat_api::chat_settings))
        .route("/api/chat/messages/delete", post(chat_api::chat_messages_delete))
        .route("/api/chat/threads/rename", post(chat_api::chat_threads_rename))
        .route("/api/chat/threads/delete", post(chat_api::chat_threads_delete))
        .route("/api/chat/threads/hide", post(chat_api::chat_threads_hide))
        .route("/api/chat/file", get(chat_api::chat_file))
        .route("/api/chat/image", get(chat_api::chat_local_image))
        .route("/api/chat/handoff", post(chat_api::chat_handoff))
        .route("/api/chat/overlay", post(chat_api::chat_overlay))
        .route("/api/chat/overlay/refresh", post(chat_api::chat_overlay_refresh))
        .route("/api/quota", get(chat_api::quota))
        .route("/api/status", get(api::status))
        .route("/api/sessions", get(api::sessions))
        .route("/api/sessions/rename", post(api::sessions_rename))
        .route("/api/sessions/hide", post(api::sessions_hide))
        .route("/api/sessions/assign-group", post(api::sessions_assign_group))
        .route("/api/sessions/groups", get(api::sessions_groups))
        .route("/api/sessions/groups/create", post(api::sessions_groups_create))
        .route("/api/sessions/groups/rename", post(api::sessions_groups_rename))
        .route("/api/sessions/groups/delete", post(api::sessions_groups_delete))
        .route("/api/session/messages", get(api::session_messages))
        .route("/api/search", get(api::search))
        .route("/api/workdir/sessions", get(api::workdir_sessions))
        .route("/api/skills", get(api::skills_scan))
        .route("/api/skills/detail", get(api::skills_detail))
        .route("/api/fs/list", get(api::fs_list))
        .route("/api/refresh", post(api::refresh))
        .route("/api/resume", post(api::resume))
        .route("/api/skills/install", post(api::skills_install))
        .route("/api/skills/remove", post(api::skills_remove))
        .route("/api/update/check", post(api::update_check))
        .route("/api/update/status", get(api::update_status))
        .route("/api/settings", get(api::settings_get).put(api::settings_put))
        .route("/api/maintenance", get(api::maintenance_stats))
        .route("/api/maintenance/vacuum", post(api::maintenance_vacuum))
        .route("/api/maintenance/backup", post(api::maintenance_backup))
        .route("/api/open-path", post(api::open_path))
        .route("/api/fs/open", post(api::open_file))
        .route("/api/projects", get(projects_api::list_projects))
        .route("/api/projects/add", post(projects_api::add_project))
        .route("/api/projects/update", post(projects_api::update_project))
        .route("/api/projects/delete", post(projects_api::delete_project))
        .route("/api/projects/delete-disk", post(projects_api::delete_project_from_disk))
        .route("/api/projects/memory", get(projects_api::get_memory))
        .route("/api/projects/agent-index", get(projects_api::get_agent_index))
        .route("/api/projects/memory/init", post(projects_api::init_memory))
        .route(
            "/api/projects/memory/save",
            post(projects_api::save_memory).layer(axum::extract::DefaultBodyLimit::max(1024 * 1024)),
        )
        .route("/api/projects/tasks", get(projects_api::get_tasks))
        .route("/api/projects/tasks/update", post(projects_api::update_project_task))
        .route("/api/projects/tasks/dispatch", post(projects_api::dispatch_project_task))
        .route("/api/projects/memory/organize", post(projects_api::organize_memory))
        .route("/api/projects/worktree/list", get(projects_api::list_worktrees))
        .route("/api/projects/worktree/check", get(projects_api::check_worktree))
        .route("/api/projects/worktree/add", post(projects_api::add_worktree))
        .route("/api/projects/worktree/remove", post(projects_api::remove_worktree))
        .route("/api/chat/steer", post(chat_api::chat_steer))
        .route("/api/chat/steers", get(chat_api::chat_steers))
        .route("/api/chat/steer/recall", post(chat_api::chat_steer_recall))
        .route("/", get(embed::index))
        .route("/styles.css", get(embed::styles_css))
        .route("/app.js", get(embed::app_js))
        .route("/i18n.js", get(embed::i18n_js))
        .route("/favicon.png", get(embed::favicon_png))
        .route("/logos/{source}", get(embed::logo))
        // Python 版对 send 以外的 POST 统一 64KB 上限
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            auth::guard,
        ))
        .with_state(state)
}

/// `secrets.token_urlsafe(32)` 等价：32 随机字节 → base64url（无填充）。
fn generate_key() -> String {
    use base64::Engine as _;
    let mut bytes = [0u8; 32];
    rand::rng().fill(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn send_raw(port: u16, request: &str) -> String {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connect");
        stream.write_all(request.as_bytes()).await.expect("write");
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.expect("read");
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[tokio::test]
    async fn local_image_endpoint_serves_raster_only_and_requires_auth() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let runtime = Arc::new(
            Runtime::start(home.path(), data.path(), false, true, true).expect("start runtime"),
        );
        let url = start_server(0, runtime).await.expect("start server");
        let (base, key) = url.split_once("/?key=").expect("url has key");
        let port: u16 = base.rsplit_once(':').unwrap().1.parse().unwrap();
        let host = format!("127.0.0.1:{port}");

        let png = work.path().join("pic one.png");
        std::fs::write(&png, b"fake-png-payload").unwrap();
        let txt = work.path().join("secret.txt");
        std::fs::write(&txt, b"top-secret-content").unwrap();
        let svg = work.path().join("vector.svg");
        std::fs::write(&svg, b"<svg onload=alert(1)>").unwrap();

        let req_for = |p: &std::path::Path, with_auth: bool| {
            let q = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("path", &p.to_string_lossy())
                .finish();
            let k = if with_auth { format!("X-Session-Trail-Key: {key}\r\n") } else { String::new() };
            format!("GET /api/chat/image?{q} HTTP/1.1\r\nHost: {host}\r\n{k}Connection: close\r\n\r\n")
        };

        let resp = send_raw(port, &req_for(&png, false)).await;
        assert!(resp.starts_with("HTTP/1.1 403"), "no key must 403: {resp}");

        let resp = send_raw(port, &req_for(&png, true)).await;
        assert!(resp.starts_with("HTTP/1.1 200"), "png must 200: {resp}");
        assert!(resp.to_lowercase().contains("content-type: image/png"), "{resp}");
        assert!(resp.contains("fake-png-payload"), "{resp}");

        let resp = send_raw(port, &req_for(&txt, true)).await;
        assert!(resp.starts_with("HTTP/1.1 400"), "txt must 400: {resp}");
        assert!(!resp.contains("top-secret-content"), "secret leaked: {resp}");

        let resp = send_raw(port, &req_for(&svg, true)).await;
        assert!(resp.starts_with("HTTP/1.1 400"), "svg must 400: {resp}");

        let missing = work.path().join("gone.png");
        let resp = send_raw(port, &req_for(&missing, true)).await;
        assert!(resp.starts_with("HTTP/1.1 400"), "missing must 400: {resp}");
    }

    #[tokio::test]
    async fn auth_403_matrix_and_static_headers() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let runtime = Arc::new(
            Runtime::start(home.path(), data.path(), false, true, true).expect("start runtime"),
        );
        let url = start_server(0, runtime).await.expect("start server");
        let (base, key) = url.split_once("/?key=").expect("url has key");
        let port: u16 = base
            .rsplit_once(':')
            .expect("port")
            .1
            .parse()
            .expect("u16");
        let host = format!("127.0.0.1:{port}");

        // 1) 无 key → 403
        let resp = send_raw(
            port,
            &format!("GET /api/status HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");

        // 2) 错 key → 403
        let resp = send_raw(
            port,
            &format!(
                "GET /api/status HTTP/1.1\r\nHost: {host}\r\nX-Session-Trail-Key: wrong\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");

        // 3) 坏 Host（DNS rebinding）→ 403
        let resp = send_raw(
            port,
            &format!(
                "GET /api/status HTTP/1.1\r\nHost: evil.example:{port}\r\nX-Session-Trail-Key: {key}\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");

        // 4) 合法 GET → 200 + chat_enabled=false
        let resp = send_raw(
            port,
            &format!(
                "GET /api/status HTTP/1.1\r\nHost: {host}\r\nX-Session-Trail-Key: {key}\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        assert!(resp.contains("\"chat_enabled\":true"), "{resp}");

        // 5) POST 缺 Origin → 403
        let resp = send_raw(
            port,
            &format!(
                "POST /api/refresh HTTP/1.1\r\nHost: {host}\r\nX-Session-Trail-Key: {key}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");

        // 6) POST 合法 Origin + key → 200
        let resp = send_raw(
            port,
            &format!(
                "POST /api/refresh HTTP/1.1\r\nHost: {host}\r\nOrigin: {base}\r\nX-Session-Trail-Key: {key}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");

        // 7) 静态页带安全响应头，logo 非白名单路径 404
        let resp = send_raw(
            port,
            &format!("GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        assert!(resp.to_lowercase().contains("content-security-policy:"), "{resp}");

        let resp = send_raw(
            port,
            &format!(
                "GET /logos/..%2Findex.html HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 404"), "{resp}");
    }

    /// 会话覆盖层端点全链路：建组 → 改名 → 标题检索 → 分配/过滤 → 隐藏 → 删组解绑
    #[tokio::test]
    async fn session_overlay_endpoints_roundtrip() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let runtime = Arc::new(
            Runtime::start(home.path(), data.path(), false, true, true).expect("start runtime"),
        );
        // 造一条会话
        let session = crate::models::ActivitySession {
            source: "kimi-code".to_string(),
            session_id: "s1".to_string(),
            workdir: "/home/u/proj".to_string(),
            updated_at: "2026-01-01T08:00:00+00:00".to_string(),
            workdir_normalized: crate::models::normalize_path("/home/u/proj"),
            title: Some("原始标题".to_string()),
            title_source: "native".to_string(),
            created_at: None,
            additions: None,
            deletions: None,
            files_changed: None,
            source_locator: "/tmp/s1.jsonl".to_string(),
            resume_kind: "cli".to_string(),
            resume_ref: Some("r1".to_string()),
            source_missing: false,
            archived: false,
            adapter_version: 1,
            source_fingerprint: "fp".to_string(),
            last_scanned_at: "2026-01-01T08:00:00+00:00".to_string(),
            group_id: None,
        };
        runtime
            .store
            .replace_source("kimi-code", &[session], Some("f"), "t")
            .expect("seed session");

        let url = start_server(0, runtime).await.expect("start server");
        let (base, key) = url.split_once("/?key=").expect("url has key");
        let port: u16 = base.rsplit_once(':').expect("port").1.parse().expect("u16");
        let get = |path: String| {
            let port = port;
            let key = key.to_string();
            async move {
                send_raw(
                    port,
                    &format!(
                        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Session-Trail-Key: {key}\r\nConnection: close\r\n\r\n"
                    ),
                )
                .await
            }
        };
        let post = |path: String, body: String| {
            let port = port;
            let key = key.to_string();
            let origin = base.to_string();
            async move {
                send_raw(
                    port,
                    &format!(
                        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Session-Trail-Key: {key}\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    ),
                )
                .await
            }
        };
        let body_of = |resp: &str| -> String {
            resp.split("\r\n\r\n").nth(1).unwrap_or("").to_string()
        };

        // 1) status 带能力开关
        let resp = get("/api/status".into()).await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        assert!(body_of(&resp).contains("\"session_actions\":true"), "{resp}");

        // 2) 改名：新标题生效 + 非法输入 400 + 会话不存在 404
        let resp = post(
            "/api/sessions/rename".into(),
            r#"{"source":"kimi-code","session_id":"s1","title":"  改过的名字  "}"#.into(),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        assert!(body_of(&resp).contains("改过的名字"), "{resp}");
        let resp = post("/api/sessions/rename".into(), r#"{"source":"kimi-code","session_id":"s1","title":"   "#.into()).await;
        assert!(resp.starts_with("HTTP/1.1 400"), "{resp}");
        let resp = post(
            "/api/sessions/rename".into(),
            r#"{"source":"kimi-code","session_id":"nope","title":"x"}"#.into(),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 404"), "{resp}");

        // 3) 标题检索命中改名后的标题，原标题不再命中
        let resp = get("/api/sessions?query=%E6%94%B9%E8%BF%87%E7%9A%84".into()).await;
        assert!(body_of(&resp).contains("s1"), "{resp}");
        let resp = get("/api/sessions?query=%E5%8E%9F%E5%A7%8B%E6%A0%87%E9%A2%98".into()).await;
        assert!(!body_of(&resp).contains("\"session_id\":\"s1\""), "{resp}");

        // 4) 建组（重名 409）→ 分配 → 组过滤 / 未分组过滤
        let resp = post("/api/sessions/groups/create".into(), r#"{"name":"工作"}"#.into()).await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        let group_id: String = serde_json::from_str::<serde_json::Value>(&body_of(&resp))
            .expect("json")
            .pointer("/group/id")
            .and_then(serde_json::Value::as_str)
            .expect("group id")
            .to_string();
        let resp = post("/api/sessions/groups/create".into(), r#"{"name":"工作"}"#.into()).await;
        assert!(resp.starts_with("HTTP/1.1 409"), "{resp}");
        let resp = get("/api/sessions/groups".into()).await;
        assert!(body_of(&resp).contains("\"count\":0"), "{resp}");

        let resp = post(
            "/api/sessions/assign-group".into(),
            format!(r#"{{"source":"kimi-code","session_id":"s1","group_id":"{group_id}"}}"#),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        let resp = get(format!("/api/sessions?group={group_id}")).await;
        assert!(body_of(&resp).contains("\"session_id\":\"s1\""), "{resp}");
        let resp = get("/api/sessions?group=none".into()).await;
        assert!(!body_of(&resp).contains("\"session_id\":\"s1\""), "{resp}");
        let resp = get("/api/sessions/groups".into()).await;
        assert!(body_of(&resp).contains("\"count\":1"), "{resp}");
        let resp = post(
            "/api/sessions/assign-group".into(),
            r#"{"source":"kimi-code","session_id":"s1","group_id":"mvs_missing"}"#.into(),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 404"), "{resp}");

        // 5) 组改名 / 隐藏 / 列表排除 / 组计数 / 删组解绑
        let resp = post(
            "/api/sessions/groups/rename".into(),
            format!(r#"{{"group_id":"{group_id}","name":"重要工作"}}"#),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        let resp = post(
            "/api/sessions/hide".into(),
            r#"{"source":"kimi-code","session_id":"s1","hidden":true}"#.into(),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        let resp = get("/api/sessions".into()).await;
        assert!(!body_of(&resp).contains("\"session_id\":\"s1\""), "隐藏后不应出现在列表：{resp}");
        let resp = get("/api/sessions/groups".into()).await;
        assert!(body_of(&resp).contains("\"count\":0"), "隐藏成员不计入组计数：{resp}");
        let resp = post(
            "/api/sessions/groups/delete".into(),
            format!(r#"{{"group_id":"{group_id}"}}"#),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        let resp = post(
            "/api/sessions/groups/delete".into(),
            format!(r#"{{"group_id":"{group_id}"}}"#),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 404"), "{resp}");
        // 隐藏恢复后可见且未分组
        let resp = post(
            "/api/sessions/hide".into(),
            r#"{"source":"kimi-code","session_id":"s1","hidden":false}"#.into(),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        let resp = get("/api/sessions?group=none".into()).await;
        assert!(body_of(&resp).contains("\"session_id\":\"s1\""), "{resp}");
    }

    struct HttpClient {
        port: u16,
        host: String,
        base: String,
        key: String,
    }

    impl HttpClient {
        async fn new(runtime: Arc<Runtime>) -> Self {
            let url = start_server(0, runtime).await.expect("start server");
            let (base, key) = url.split_once("/?key=").expect("url has key");
            let port: u16 = base.rsplit_once(':').unwrap().1.parse().unwrap();
            Self {
                port,
                host: format!("127.0.0.1:{port}"),
                base: base.to_string(),
                key: key.to_string(),
            }
        }

        async fn raw(
            &self,
            method: &str,
            path: &str,
            body: Option<&str>,
            with_key: bool,
            with_origin: bool,
        ) -> String {
            let mut req = format!(
                "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
                self.host
            );
            if with_key {
                req.push_str(&format!("X-Session-Trail-Key: {}\r\n", self.key));
            }
            if with_origin {
                req.push_str(&format!(
                    "Origin: {}\r\nContent-Type: application/json\r\n",
                    self.base
                ));
            }
            match body {
                Some(b) => {
                    req.push_str(&format!("Content-Length: {}\r\n\r\n", b.len()));
                    req.push_str(b);
                }
                None => req.push_str("\r\n"),
            }
            send_raw(self.port, &req).await
        }

        fn parse(resp: &str) -> (u16, Value) {
            let status: u16 = resp
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let body_str = resp.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("").trim();
            let value = serde_json::from_str(body_str).unwrap_or(Value::Null);
            (status, value)
        }

        async fn get(&self, path: &str) -> (u16, Value) {
            Self::parse(&self.raw("GET", path, None, true, false).await)
        }

        async fn post(&self, path: &str, body: Value) -> (u16, Value) {
            let text = body.to_string();
            Self::parse(&self.raw("POST", path, Some(&text), true, true).await)
        }

        async fn put(&self, path: &str, body: Value) -> (u16, Value) {
            let text = body.to_string();
            Self::parse(&self.raw("PUT", path, Some(&text), true, true).await)
        }

        async fn trust_dirs(&self, roots: &[&std::path::Path]) {
            let (_, cur) = self.get("/api/settings").await;
            let mut list: Vec<String> = cur["trusted_dirs"].as_array().cloned().unwrap_or_default()
                .into_iter().filter_map(|v| v.as_str().map(String::from)).collect();
            for r in roots {
                let s = r.to_string_lossy().into_owned();
                if !list.contains(&s) { list.push(s); }
            }
            let (st, _) = self.put("/api/settings", serde_json::json!({ "trusted_dirs": list })).await;
            assert_eq!(st, 200);
        }
    }

    fn enc(value: &str) -> String {
        form_urlencoded::byte_serialize(value.as_bytes()).collect()
    }

    fn proj_test_session(sid: &str, workdir: &str) -> crate::models::ActivitySession {
        crate::models::ActivitySession {
            source: "kimi-code".to_string(),
            session_id: sid.to_string(),
            workdir: workdir.to_string(),
            workdir_normalized: crate::models::normalize_path(workdir),
            title: Some(format!("会话 {sid}")),
            title_source: "native".to_string(),
            created_at: None,
            updated_at: "2026-12-24T00:00:00+00:00".to_string(),
            additions: None,
            deletions: None,
            files_changed: None,
            source_locator: format!("/tmp/{sid}.jsonl"),
            resume_kind: "cli".to_string(),
            resume_ref: Some(sid.to_string()),
            source_missing: false,
            archived: false,
            adapter_version: 1,
            source_fingerprint: "fp".to_string(),
            last_scanned_at: "2026-12-24T00:00:00+00:00".to_string(),
            group_id: None,
        }
    }

    /// 指定 updated_at 的线程（分页/排序断言需要可区分的活动时间）
    fn proj_test_thread_at(id: &str, workdir: &str, updated: &str) -> crate::models::ChatThread {
        let mut thread = proj_test_thread(id, workdir);
        thread.created_at = updated.to_string();
        thread.updated_at = updated.to_string();
        thread}

    fn proj_test_thread(id: &str, workdir: &str) -> crate::models::ChatThread {
        crate::models::ChatThread {
            id: id.to_string(),
            source: "kimi-code".to_string(),
            title: format!("线程 {id}"),
            workdir: workdir.to_string(),
            created_at: "2026-12-24T00:00:00+00:00".to_string(),
            updated_at: "2026-12-24T00:00:00+00:00".to_string(),
            session_ref: None,
            mode: None,
            model: None,
            thinking: None,
            acp_session_id: None,
            config: Default::default(),
            parent_ref: None,
            overlay_ref: String::new(),
            pinned: false,
            emoji: None,
            last_read_timeline_seq: 0,
            last_turn_outcome: None,
        }
    }

    #[tokio::test]
    async fn project_endpoints_crud_threads_project_root_and_tree_filter() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base_dir = tempfile::tempdir().unwrap();
        let repo = base_dir.path().join("repo");
        let repo_sub = repo.join("sub");
        std::fs::create_dir_all(&repo_sub).unwrap();
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/dev\n").unwrap();
        let repo2 = base_dir.path().join("repo2");
        std::fs::create_dir_all(&repo2).unwrap();
        let empty_manual = base_dir.path().join("empty-manual");
        std::fs::create_dir_all(&empty_manual).unwrap();
        let auto_proj = base_dir.path().join("auto-proj");
        std::fs::create_dir_all(&auto_proj).unwrap();

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let repo_norm = crate::models::normalize_path(&repo.to_string_lossy());
        let repo_sub_str = repo_sub.to_string_lossy().into_owned();
        let repo2_str = repo2.to_string_lossy().into_owned();
        let home_str = dirs::home_dir().unwrap().to_string_lossy().into_owned();
        let home_norm = crate::models::normalize_path(&home_str);

        runtime.store.replace_source(
            "kimi-code",
            &[
                proj_test_session("ks1", &repo_norm),
                proj_test_session("ks2", &repo_sub_str),
                proj_test_session("ks3", &repo2_str),
            ],
            Some("f"),
            "t",
        ).unwrap();

        runtime.store.create_thread(&proj_test_thread("th-sub", &repo_sub_str)).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-home", &home_str)).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-auto", &auto_proj.to_string_lossy())).unwrap();
        for i in 0..120 {
            runtime.store.create_thread(&proj_test_thread(&format!("bulk-{i}"), &repo_norm)).unwrap();
        }

        let client = HttpClient::new(runtime).await;

        let (status, body) = client.get("/api/status").await;
        assert_eq!(status, 200);
        assert_eq!(body["project_actions"], true);
        assert_eq!(body["memory_enabled"], true);

        let (status, body) = client.get("/api/chat/threads").await;
        assert_eq!(status, 200);
        let threads = body["threads"].as_array().unwrap();
        assert_eq!(threads.len(), 123, "线程列表不得被旧 100 条硬上限截断");
        let sub_entry = threads.iter().find(|t| t["id"] == "th-sub").unwrap();
        assert!(sub_entry["project_root"].is_null(), "未登记 git 仓的对话应归收件箱");
        let home_entry = threads.iter().find(|t| t["id"] == "th-home").unwrap();
        assert!(home_entry["project_root"].is_null(), "家目录线程的 project_root 必须为 null");

        let (status, body) = client.get(&format!("/api/sessions?workdir_tree={}&limit=100", enc(&repo_norm))).await;
        assert_eq!(status, 200);
        let sids: Vec<&str> = body["sessions"].as_array().unwrap().iter().map(|s| s["session_id"].as_str().unwrap()).collect();
        assert_eq!(sids.len(), 2, "workdir_tree 应包含根与子目录会话，不含 /repo2");

        let (status, body) = client.post("/api/projects/add", serde_json::json!({ "path": repo_sub_str })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["project"]["root_path"], repo_norm, "添加 git 子目录应归到 git 仓库根");
        assert_eq!(body["project"]["manual"], true);
        assert_eq!(body["project"]["git_branch"], "dev");
        let (_, body) = client.get("/api/chat/threads").await;
        let sub_entry = body["threads"].as_array().unwrap().iter().find(|t| t["id"] == "th-sub").unwrap();
        assert_eq!(sub_entry["project_root"], repo_norm, "登记项目后，其子目录对话归属到项目根");

        let empty_norm = crate::models::normalize_path(&empty_manual.to_string_lossy());
        let (status, body) = client.post("/api/projects/add", serde_json::json!({ "path": empty_manual.to_string_lossy(), "name": "空项目" })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["project"]["thread_count"], 0);
        assert_eq!(body["project"]["name"], "空项目");

        let (status, _) = client.post("/api/projects/add", serde_json::json!({ "path": home_str })).await;
        assert!(status >= 400, "家目录不能被添加为项目");
        let (status, _) = client.post("/api/projects/add", serde_json::json!({ "path": "/tmp/no-such-dir-xyz-987654" })).await;
        assert!(status >= 400, "不存在目录不能被添加为项目");

        let (status, body) = client.get("/api/projects").await;
        assert_eq!(status, 200);
        let projects = body["projects"].as_array().unwrap();
        assert!(projects.iter().any(|p| p["root_path"] == empty_norm), "刚添加的空项目必须立即可见");
        assert!(!projects.iter().any(|p| p["root_path"] == home_norm), "家目录不能出现在项目列表");
        let auto_norm = crate::models::normalize_path(&auto_proj.to_string_lossy());
        assert!(!projects.iter().any(|p| p["root_path"] == auto_norm), "仅由会话/线程自动发现的目录不得成为项目卡");

        let (status, body) = client.post("/api/projects/update", serde_json::json!({
            "root_path": auto_norm, "pinned": true, "name": "自动项目改名"
        })).await;
        assert_eq!(status, 404, "{body}");
        assert_eq!(body["code"], "project_not_found");

        let (status, body) = client.post("/api/projects/update", serde_json::json!({
            "root_path": empty_norm, "pinned": true, "name": "空项目改名"
        })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["project"]["pinned"], true);
        assert_eq!(body["project"]["name"], "空项目改名");

        let (status, body) = client.post("/api/projects/update", serde_json::json!({
            "root_path": empty_norm, "name": null
        })).await;
        assert_eq!(status, 200);
        assert!(body["project"]["alias"].is_null(), "name 传 null 必须清除别名覆盖");
        assert_eq!(body["project"]["name"], "empty-manual");

        let (status, _) = client.post("/api/projects/update", serde_json::json!({
            "root_path": empty_norm, "archived": true
        })).await;
        assert_eq!(status, 200);
        let (_, body) = client.get("/api/projects").await;
        let arch = body["projects"].as_array().unwrap().iter().find(|p| p["root_path"] == empty_norm).unwrap();
        assert_eq!(arch["archived"], true);

        let (status, body) = client.post("/api/projects/update", serde_json::json!({
            "root_path": "/tmp/not-registered-proj-12345", "pinned": true
        })).await;
        assert_eq!(status, 404);
        assert_eq!(body["code"], "project_not_found");

        let raw_no_key = client.raw("GET", "/api/projects", None, false, false).await;
        assert!(raw_no_key.starts_with("HTTP/1.1 403"), "无 key 访问项目接口必须 403");
        let body_str = serde_json::json!({ "root_path": repo_norm, "pinned": true }).to_string();
        let raw_no_origin = client.raw("POST", "/api/projects/update", Some(&body_str), true, false).await;
        assert!(raw_no_origin.starts_with("HTTP/1.1 403"), "POST 无 Origin 必须 403");
    }

    #[tokio::test]
    async fn project_worktrees_nested_as_children_not_top_level_cards() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("tree-repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git_run = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C").arg(&repo).args(args).env("GIT_TERMINAL_PROMPT", "0")
                .output().expect("run git");
            assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
        };
        git_run(&["init", "-b", "main"]);
        git_run(&["config", "user.email", "t@example.com"]);
        git_run(&["config", "user.name", "Tester"]);
        std::fs::write(repo.join("README.md"), "hi\n").unwrap();
        git_run(&["add", "."]);
        git_run(&["commit", "-m", "init"]);

        let repo_norm = crate::models::normalize_path(&repo.to_string_lossy());
        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        runtime.store.create_thread(&proj_test_thread("th-main", &repo_norm)).unwrap();
        let client = HttpClient::new(runtime.clone()).await;
        client.post("/api/projects/add", serde_json::json!({ "path": repo_norm })).await;

        // 经 API 建 .worktree/mimo（会写 manual meta 并默认建 project summary）
        let wt1 = repo.join(".worktree/mimo");
        let (status, body) = client.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "branch": "mimo", "mode": "new", "path": wt1.to_string_lossy()
        })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["path"], crate::models::normalize_path(&wt1.to_string_lossy()));
        assert!(body["project"].is_object() && !body["project"].is_null());

        // 未经 /projects/add 的外部 worktree 也应作为子节点出现在树里
        let wt2 = base.path().join("external-ui");
        git_run(&["worktree", "add", "-b", "ui", &wt2.to_string_lossy()]);
        let wt1_norm = crate::models::normalize_path(&wt1.to_string_lossy());
        let wt2_norm = crate::models::normalize_path(&wt2.to_string_lossy());

        runtime.store.create_thread(&proj_test_thread("th-wt1", &wt1_norm)).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-wt1-sub", &wt1.join("src").to_string_lossy())).unwrap();

        let (status, body) = client.get("/api/projects").await;
        assert_eq!(status, 200);
        let tops = body["projects"].as_array().unwrap();
        assert!(tops.iter().any(|p| p["root_path"] == repo_norm), "主仓必须是顶层项目");
        assert!(tops.iter().all(|p| p["root_path"] != wt1_norm && p["root_path"] != wt2_norm), "worktree 不得再平铺成顶层卡片：{tops:?}");

        let parent = tops.iter().find(|p| p["root_path"] == repo_norm).unwrap();
        let kids = parent["worktrees"].as_array().expect("主项目应带 worktrees 子节点数组");
        let c1 = kids.iter().find(|w| w["root_path"] == wt1_norm).expect("mimo 子节点存在");
        let c2 = kids.iter().find(|w| w["root_path"] == wt2_norm).expect("未注册的外部 ui worktree 也应列为子节点");
        assert_eq!(c1["branch"], "mimo");
        assert_eq!(c2["branch"], "ui");
        assert_eq!(c1["thread_count"], 2, "worktree 子节点只统计自己的对话（含其子目录）");
        assert_eq!(parent["thread_count"], 1, "主仓对话计数不得混入 worktree 内对话");

        let (_, tlist) = client.get("/api/chat/threads").await;
        for (tid, expected_root) in [("th-wt1", &wt1_norm), ("th-wt1-sub", &wt1_norm), ("th-main", &repo_norm)] {
            let t = tlist["threads"].as_array().unwrap().iter().find(|t| t["id"] == tid).unwrap();
            assert_eq!(t["project_root"].as_str().unwrap(), expected_root.as_str());
        }

        // 未注册 worktree 子节点也应能过 known_project_root 白名单（记忆/打开目录等）
        let (status, _) = client.get(&format!("/api/projects/memory?root_path={}", urlencoding_lite(&wt2_norm))).await;
        assert_eq!(status, 200, "树内 worktree 子节点应通过项目根白名单");
    }

    #[tokio::test]
    async fn project_delete_tombstone_moves_threads_to_inbox_and_restores() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base_dir = tempfile::tempdir().unwrap();
        let repo = base_dir.path().join("del-repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let repo_norm = crate::models::normalize_path(&repo.to_string_lossy());
        let sub_str = repo.join("sub").to_string_lossy().into_owned();

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        runtime.store.create_thread(&proj_test_thread("th-del-root", &repo_norm)).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-del-sub", &sub_str)).unwrap();
        let client = HttpClient::new(runtime.clone()).await;
        let (status, body) = client.post("/api/projects/add", serde_json::json!({ "path": repo_norm })).await;
        assert_eq!(status, 200, "{body}");

        let (status, body) = client.get("/api/projects").await;
        assert_eq!(status, 200);
        assert!(body["projects"].as_array().unwrap().iter().any(|p| p["root_path"] == repo_norm));

        // 删除项目卡片（非物理删项目）：应从 projects 消失、进入 hidden_projects，且重算列表不复活
        let (status, body) = client.post("/api/projects/delete", serde_json::json!({ "root_path": repo_norm })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["ok"], true);
        assert_eq!(body["hidden"], true);

        for _ in 0..2 {
            let (status, body) = client.get("/api/projects").await;
            assert_eq!(status, 200);
            assert!(body["projects"].as_array().unwrap().iter().all(|p| p["root_path"] != repo_norm), "删除后不得因 git 自动归集复活");
            assert!(body["hidden_projects"].as_array().unwrap().iter().any(|p| p["root_path"] == repo_norm));
        }
        assert!(repo.join(".git").is_dir(), "项目磁盘目录与文件绝不能被删除");

        // 其下根目录与子目录线程都归入收件箱（project_root=null）但对话记录本身保留
        let (status, body) = client.get("/api/chat/threads").await;
        assert_eq!(status, 200);
        for id in ["th-del-root", "th-del-sub"] {
            let t = body["threads"].as_array().unwrap().iter().find(|t| t["id"] == id).expect("线程对话必须保留");
            assert!(t["project_root"].is_null(), "删除项目后对话应移到收件箱：{t}");
        }
        assert!(runtime.store.get_thread("th-del-root").unwrap().is_some());

        // 恢复项目：回到主列表、对话归属还原
        let (status, body) = client.post("/api/projects/delete", serde_json::json!({ "root_path": repo_norm, "hidden": false })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["hidden"], false);
        let (_, body) = client.get("/api/projects").await;
        assert!(body["projects"].as_array().unwrap().iter().any(|p| p["root_path"] == repo_norm));
        assert!(body["hidden_projects"].as_array().unwrap().is_empty());
        let (_, body) = client.get("/api/chat/threads").await;
        let t = body["threads"].as_array().unwrap().iter().find(|t| t["id"] == "th-del-sub").unwrap();
        assert_eq!(t["project_root"], repo_norm);

        // 再次删除后手动「添加项目」同路径也应自动解除墓碑恢复
        let (status, _) = client.post("/api/projects/delete", serde_json::json!({ "root_path": repo_norm })).await;
        assert_eq!(status, 200);
        let (status, body) = client.post("/api/projects/add", serde_json::json!({ "path": repo_norm })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["project"]["root_path"], repo_norm);
        let (_, body) = client.get("/api/projects").await;
        assert!(body["hidden_projects"].as_array().unwrap().is_empty());

        // 未知路径拒绝建墓碑
        let missing = base_dir.path().join("never-existed").to_string_lossy().into_owned();
        let (status, _) = client.post("/api/projects/delete", serde_json::json!({ "root_path": missing })).await;
        assert_eq!(status, 404);
        assert!(runtime.store.get_project_meta(&crate::models::normalize_path(&missing)).unwrap().is_none());
    }

    #[tokio::test]
    async fn project_memory_endpoints_lifecycle_limits_and_disabled_flag() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base_dir = tempfile::tempdir().unwrap();
        let proj = base_dir.path().join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::write(proj.join("AGENTS.md"), "# 规则\n保留段\n").unwrap();
        let proj_str = proj.to_string_lossy().into_owned();

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let client = HttpClient::new(runtime).await;
        let (status, _) = client.post("/api/projects/add", serde_json::json!({ "path": proj_str })).await;
        assert_eq!(status, 200);

        let (status, body) = client.get(&format!("/api/projects/memory?root_path={}", enc(&proj_str))).await;
        assert_eq!(status, 200);
        assert_eq!(body["enabled"], true);
        assert_eq!(body["files"].as_array().unwrap().len(), 3);
        assert!(body["files"].as_array().unwrap().iter().all(|f| f["exists"] == false));

        let (status, body) = client.post("/api/projects/memory/init", serde_json::json!({ "root_path": proj_str })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["enabled"], true);
        assert!(proj.join(".session-trail/PROJECT.md").is_file());
        assert!(proj.join(".session-trail/DECISIONS.md").is_file());
        assert!(proj.join(".session-trail/TASKS.md").is_file());
        let agents_after = std::fs::read_to_string(proj.join("AGENTS.md")).unwrap();
        assert!(agents_after.contains("保留段") && agents_after.contains("session-trail:project-memory begin"));
        assert!(!proj.join("CLAUDE.md").exists(), "默认 init 不得新建 CLAUDE.md");

        let big_text = "甲".repeat(40_000); // 120KB UTF-8，验证超过外层 64KB 限制仍能写入
        let (status, body) = client.post("/api/projects/memory/save", serde_json::json!({
            "root_path": proj_str, "file": "PROJECT.md", "content": big_text
        })).await;
        assert_eq!(status, 200, "大于 64KB 的记忆保存不能被外层 body limit 拦截: {status}");
        assert_eq!(body["file"]["content"].as_str().unwrap(), big_text.as_str());
        assert_eq!(std::fs::read_to_string(proj.join(".session-trail/PROJECT.md")).unwrap(), big_text);

        let (status, _) = client.post("/api/projects/memory/save", serde_json::json!({
            "root_path": proj_str, "file": "../AGENTS.md", "content": "evil"
        })).await;
        assert_eq!(status, 400);
        assert_eq!(std::fs::read_to_string(proj.join("AGENTS.md")).unwrap(), agents_after);

        let too_big = "x".repeat(513 * 1024);
        let (status, _) = client.post("/api/projects/memory/save", serde_json::json!({
            "root_path": proj_str, "file": "PROJECT.md", "content": too_big
        })).await;
        assert_eq!(status, 400, "513KB 在 1MB 路由限内但超业务 512KB 上限，应返回干净 400 而非 413");
        assert_eq!(std::fs::read_to_string(proj.join(".session-trail/PROJECT.md")).unwrap(), big_text);

        let unregistered = base_dir.path().join("unregistered");
        std::fs::create_dir_all(&unregistered).unwrap();
        let unreg_str = unregistered.to_string_lossy().into_owned();
        let (status, body) = client.get(&format!("/api/projects/memory?root_path={}", enc(&unreg_str))).await;
        assert_eq!(status, 404);
        assert_eq!(body["code"], "project_not_found");

        // --no-memory 运行实例
        let home2 = tempfile::tempdir().unwrap();
        let data2 = tempfile::tempdir().unwrap();
        let runtime2 = Arc::new(Runtime::start(home2.path(), data2.path(), false, true, false).unwrap());
        let client2 = HttpClient::new(runtime2).await;
        let (_, st_body) = client2.get("/api/status").await;
        assert_eq!(st_body["memory_enabled"], false);
        let proj2 = base_dir.path().join("proj2");
        std::fs::create_dir_all(&proj2).unwrap();
        let proj2_str = proj2.to_string_lossy().into_owned();
        let (status, _) = client2.post("/api/projects/add", serde_json::json!({ "path": proj2_str })).await;
        assert_eq!(status, 200);
        let (_, list_body) = client2.get("/api/projects").await;
        assert_eq!(list_body["memory_enabled"], false);

        let (status, body) = client2.get(&format!("/api/projects/memory?root_path={}", enc(&proj2_str))).await;
        assert_eq!(status, 200);
        assert_eq!(body["enabled"], false);
        let (status, body) = client2.post("/api/projects/memory/init", serde_json::json!({ "root_path": proj2_str })).await;
        assert_eq!(status, 409);
        assert_eq!(body["code"], "memory_disabled");
        let (status, body) = client2.post("/api/projects/memory/save", serde_json::json!({
            "root_path": proj2_str, "file": "PROJECT.md", "content": "x"
        })).await;
        assert_eq!(status, 409);
        assert_eq!(body["code"], "memory_disabled");
        assert!(!proj2.join(".session-trail").exists());
    }

    /// agent 位置索引接口：只读返回各 agent 在本项目的记忆与历史位置
    #[tokio::test]
    async fn project_agent_index_endpoint_returns_locations_and_writes_index_file() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base_dir = tempfile::tempdir().unwrap();
        let proj = base_dir.path().join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        let proj_str = proj.to_string_lossy().into_owned();

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let client = HttpClient::new(runtime).await;
        let (status, _) = client.post("/api/projects/add", serde_json::json!({ "path": proj_str })).await;
        assert_eq!(status, 200);

        let (status, body) = client
            .get(&format!("/api/projects/agent-index?root_path={}", enc(&proj_str)))
            .await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["enabled"], true);
        assert!(body["locations"].as_array().is_some());
        let index_path = body["index_path"].as_str().unwrap().to_string();
        assert!(index_path.ends_with(".session-trail/agent-index.md"), "{index_path}");
        assert!(body["index_exists"] == true, "接口应顺手把索引文件落盘");
        assert!(std::path::Path::new(&index_path).is_file());

        // 未登记目录 → 404
        let unregistered = base_dir.path().join("unregistered");
        std::fs::create_dir_all(&unregistered).unwrap();
        let unreg_str = unregistered.to_string_lossy().into_owned();
        let (status, body) = client
            .get(&format!("/api/projects/agent-index?root_path={}", enc(&unreg_str)))
            .await;
        assert_eq!(status, 404);
        assert_eq!(body["code"], "project_not_found");
    }

    #[tokio::test]
    async fn chat_approvals_project_scope_and_decision() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base_dir = tempfile::tempdir().unwrap();
        let proj_a = base_dir.path().join("proj-a");
        let proj_b = base_dir.path().join("proj-b");
        std::fs::create_dir_all(&proj_a).unwrap();
        std::fs::create_dir_all(&proj_b).unwrap();

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let home_str = dirs::home_dir().unwrap().to_string_lossy().into_owned();
        runtime.store.create_thread(&proj_test_thread("tA", &proj_a.to_string_lossy())).unwrap();
        runtime.store.create_thread(&proj_test_thread("tB", &proj_b.to_string_lossy())).unwrap();
        runtime.store.create_thread(&proj_test_thread("tHome", &home_str)).unwrap();
        runtime.store.create_thread(&proj_test_thread("tHiddenA", &proj_a.to_string_lossy())).unwrap();
        runtime.store.set_thread_hidden("tHiddenA", true).unwrap();

        runtime.store.create_approval("apA", "tA", "Bash", "execute", "[]", "{}").unwrap();
        runtime.store.create_approval("apHA", "tHiddenA", "Bash", "execute", "[]", "{}").unwrap();
        runtime.store.create_approval("apB", "tB", "Bash", "execute", "[]", "{}").unwrap();
        runtime.store.create_approval("apH", "tHome", "Bash", "execute", "[]", "{}").unwrap();

        let client = HttpClient::new(runtime).await;
        let pa = crate::models::normalize_path(&proj_a.to_string_lossy());
        let pb = crate::models::normalize_path(&proj_b.to_string_lossy());
        for p in [&pa, &pb] {
            let (status, body) = client.post("/api/projects/add", serde_json::json!({ "path": p })).await;
            assert_eq!(status, 200, "{body}");
        }

        let (status, body) = client.get(&format!("/api/chat/approvals?project={}", enc(&pa))).await;
        assert_eq!(status, 200, "{body}");
        let mut ids: Vec<&str> = body["approvals"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
        ids.sort();
        assert_eq!(ids, vec!["apA", "apHA"], "项目审批收件箱覆盖该项目含隐藏线程的待审批");

        let (status, body) = client.get("/api/chat/approvals?project=none").await;
        assert_eq!(status, 200);
        let ids: Vec<&str> = body["approvals"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
        assert_eq!(ids, vec!["apH"], "project=none 只返回收件箱线程的审批");

        let (status, _) = client.get("/api/chat/approvals").await;
        assert_eq!(status, 400);

        let (status, body) = client.post("/api/chat/approvals/decision", serde_json::json!({ "id": "apA", "option_id": "allow" })).await;
        assert_eq!(status, 200, "{body}");
        let (_, body) = client.get(&format!("/api/chat/approvals?project={}", enc(&pa))).await;
        let ids: Vec<&str> = body["approvals"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
        assert_eq!(ids, vec!["apHA"], "决议后的审批不再出现在项目收件箱");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn chat_new_initializes_memory_only_for_project_workdirs() {
        use std::os::unix::fs::PermissionsExt;

        struct PathGuard(String);
        impl Drop for PathGuard {
            fn drop(&mut self) {
                std::env::set_var("PATH", &self.0);
            }
        }

        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let kimi = bin.join("kimi");
        std::fs::write(&kimi, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&kimi, std::fs::Permissions::from_mode(0o755)).unwrap();

        let old_path = std::env::var("PATH").unwrap_or_default();
        let _path_guard = PathGuard(old_path.clone());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.to_string_lossy()));

        let data = tempfile::tempdir().unwrap();
        let work_root = tempfile::tempdir().unwrap();
        let proj = work_root.path().join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::write(proj.join("AGENTS.md"), "# 原生\n保留我\n").unwrap();
        let proj_str = proj.to_string_lossy().into_owned();

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, false, true).unwrap());
        let client = HttpClient::new(runtime).await;
        client.trust_dirs(&[work_root.path()]).await;
        let (status, body) = client.post("/api/projects/add", serde_json::json!({ "path": proj_str })).await;
        assert_eq!(status, 200, "{body}");

        let (status, body) = client.post("/api/chat/new", serde_json::json!({ "source": "kimi-code", "workdir": proj_str })).await;
        assert_eq!(status, 200, "{body}");
        assert!(proj.join(".session-trail/PROJECT.md").is_file(), "项目内新建对话应在 agent 首轮前自动建三件套");
        assert!(proj.join(".session-trail/DECISIONS.md").is_file());
        assert!(proj.join(".session-trail/TASKS.md").is_file());
        let agents = std::fs::read_to_string(proj.join("AGENTS.md")).unwrap();
        assert!(agents.contains("保留我") && agents.contains("session-trail:project-memory begin"));
        assert!(!proj.join("CLAUDE.md").exists(), "自动初始化绝不新建 CLAUDE.md");

        let unregistered = work_root.path().join("unregistered");
        std::fs::create_dir_all(&unregistered).unwrap();
        let (status, _) = client.post("/api/chat/new", serde_json::json!({
            "source": "kimi-code", "workdir": unregistered.to_string_lossy()
        })).await;
        assert_eq!(status, 200);
        assert!(!unregistered.join(".session-trail").exists(), "未登记目录不得写入项目记忆");

        let (status, _) = client.post("/api/chat/new", serde_json::json!({ "source": "kimi-code", "workdir": "/", "trust_dir": true })).await;
        assert_eq!(status, 200);
        assert!(!std::path::Path::new("/.session-trail").exists(), "文件系统根绝不被写入记忆目录");

        // memory=false 实例：不自动建记忆文件
        let data2 = tempfile::tempdir().unwrap();
        let proj2 = work_root.path().join("proj2");
        std::fs::create_dir_all(&proj2).unwrap();
        let proj2_str = proj2.to_string_lossy().into_owned();
        let runtime2 = Arc::new(Runtime::start(home.path(), data2.path(), false, false, false).unwrap());
        let client2 = HttpClient::new(runtime2).await;
        client2.trust_dirs(&[work_root.path()]).await;
        let (status, body) = client2.post("/api/projects/add", serde_json::json!({ "path": proj2_str })).await;
        assert_eq!(status, 200, "{body}");
        let (status, _) = client2.post("/api/chat/new", serde_json::json!({ "source": "kimi-code", "workdir": proj2_str })).await;
        assert_eq!(status, 200);
        assert!(!proj2.join(".session-trail").exists(), "--no-memory 时新建对话也不得创建记忆文件");

        std::env::set_var("PATH", &old_path);
    }

    /// P0-2：上下文用量只在 agent 明确上报时透出。
    /// 没上报的线程不得出现 usage 字段（前端据此隐藏容量条，绝不显示假上限）。
    #[tokio::test]
    async fn chat_threads_expose_agent_reported_usage_only() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let runtime = Arc::new(
            Runtime::start(home.path(), data.path(), false, false, true).expect("start runtime"),
        );
        let workdir = work.path().to_string_lossy().to_string();
        runtime.store.create_thread(&proj_test_thread("th-usage", &workdir)).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-plain", &workdir)).unwrap();

        // agent 明确上报：used + 上限
        let chat = runtime.chat.as_ref().expect("chat manager");
        chat.record_usage(
            "th-usage",
            &serde_json::json!({
                "sessionUpdate": "usage_update",
                "usage": {"totalTokens": 4096, "contextSize": 100000}
            }),
        );
        // agent 只报已用、没报上限
        chat.record_usage(
            "th-used-only",
            &serde_json::json!({
                "sessionUpdate": "usage_update",
                "usage": {"totalTokens": 512}
            }),
        );

        let client = HttpClient::new(runtime).await;
        let (status, body) = client.get("/api/chat/threads").await;
        assert_eq!(status, 200, "{body}");
        let threads = body["threads"].as_array().unwrap();

        let reported = threads.iter().find(|t| t["id"] == "th-usage").unwrap();
        assert_eq!(reported["usage"]["used"], 4096, "已用 token 必须透出");
        assert_eq!(reported["usage"]["size"], 100000, "上下文上限必须透出");

        // agent 没上报的线程：整个 usage 字段缺省，不能塞 null/0
        let plain = threads.iter().find(|t| t["id"] == "th-plain").unwrap();
        assert!(
            plain.get("usage").is_none(),
            "agent 未上报时不得出现 usage 字段：{plain}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn project_task_crud_dispatch_writeback_context_and_session_dedup() {
        use std::os::unix::fs::PermissionsExt;

        struct PathGuard(String);
        impl Drop for PathGuard {
            fn drop(&mut self) {
                std::env::set_var("PATH", &self.0);
            }
        }

        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let prompt_log = home.path().join("prompts.log");
        let py_script = r#"#!/usr/bin/env python3
import json, sys, uuid
LOG = r"__PROMPT_LOG__"
def send(p):
    sys.stdout.write(json.dumps(p, ensure_ascii=False) + "\n")
    sys.stdout.flush()
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    rid = msg.get("id")
    m = msg.get("method")
    if m == "initialize":
        send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif m == "session/new":
        send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":uuid.uuid4().hex}})
    elif m == "session/load":
        send({"jsonrpc":"2.0","id":rid,"result":{}})
    elif m == "session/prompt":
        text = "".join(b.get("text","") for b in msg.get("params",{}).get("prompt",[]) if b.get("type")=="text")
        with open(LOG, "a", encoding="utf-8") as f:
            f.write(text + "\n===NEXT===\n")
        send({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"结论：登录跳转已修复并通过测试"}}}})
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
    elif rid is not None and m:
        send({"jsonrpc":"2.0","id":rid,"result":{}})
"#;
        let script = py_script.replace("__PROMPT_LOG__", &prompt_log.to_string_lossy());
        let kimi = bin.join("kimi");
        std::fs::write(&kimi, script).unwrap();
        std::fs::set_permissions(&kimi, std::fs::Permissions::from_mode(0o755)).unwrap();
        let old_path = std::env::var("PATH").unwrap_or_default();
        let _path_guard = PathGuard(old_path);
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.to_string_lossy()));

        let data = tempfile::tempdir().unwrap();
        let base_dir = tempfile::tempdir().unwrap();
        let proj = base_dir.path().join("proj");
        let proj_sub = proj.join("sub");
        std::fs::create_dir_all(&proj_sub).unwrap();
        let proj_str = proj.to_string_lossy().into_owned();
        let proj_norm = crate::models::normalize_path(&proj_str);

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, false, true).unwrap());
        let client = HttpClient::new(runtime.clone()).await;
        client.trust_dirs(&[base_dir.path()]).await;

        let (status, _) = client.get("/api/projects/tasks?root_path=/unregistered-xyz").await;
        assert_eq!(status, 404);

        let (status, _) = client.post("/api/projects/add", serde_json::json!({ "path": proj_str })).await;
        assert_eq!(status, 200);
        let (status, _) = client.post("/api/projects/memory/init", serde_json::json!({ "root_path": proj_norm })).await;
        assert_eq!(status, 200);
        let (status, body) = client.get(&format!("/api/projects/tasks?root_path={}", enc(&proj_norm))).await;
        assert_eq!(status, 200);
        assert_eq!(body["enabled"], true);
        assert_eq!(body["counts"]["todo"], 0, "新模板不预置默认任务");

        let (status, body) = client.post("/api/projects/tasks/update", serde_json::json!({
            "root_path": proj_norm, "action": "add", "text": "修复登录跳转并回归测试"
        })).await;
        assert_eq!(status, 200, "{body}");
        let line_no = body["task"]["line_no"].as_u64().unwrap() as usize;

        let (status, body) = client.post("/api/projects/tasks/update", serde_json::json!({
            "root_path": proj_norm, "action": "status", "line_no": line_no,
            "status": "done", "expected_text": "过期内容"
        })).await;
        assert_eq!(status, 409);
        assert_eq!(body["code"], "tasks_changed");

        let (status, body) = client.post("/api/projects/tasks/dispatch", serde_json::json!({
            "root_path": proj_norm, "line_no": line_no, "source": "kimi-code"
        })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["started"], true, "{body}");
        assert_eq!(body["thread"]["workdir"], proj_norm.as_str(), "派单线程工作目录为项目根");
        let thread_id = body["thread"]["id"].as_str().unwrap().to_string();
        let task_id = body["task_id"].as_str().unwrap().to_string();

        // 等回合与收束回写完成
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            let tasks_md = std::fs::read_to_string(proj.join(".session-trail/TASKS.md")).unwrap_or_default();
            let plog = std::fs::read_to_string(&prompt_log).unwrap_or_default();
            if tasks_md.contains("最近结论") && tasks_md.contains("登录跳转已修复并通过测试") && plog.contains("===NEXT===") {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "超时未等到任务回写: tasks_md={tasks_md} plog_len={}", plog.len());
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }

        let tasks_md = std::fs::read_to_string(proj.join(".session-trail/TASKS.md")).unwrap();
        assert!(tasks_md.contains(&format!("<!-- thread:{thread_id} -->")), "任务行带 thread 关联标记");
        assert!(tasks_md.contains("- [ ] 修复登录跳转并回归测试"), "回写结论不擅自勾选完成");

        let plog = std::fs::read_to_string(&prompt_log).unwrap();
        let first_prompt = plog.split("===NEXT===" ).next().unwrap();
        assert!(first_prompt.contains("项目与共享记忆路径"), "首轮 prompt 注入记忆路径说明：{first_prompt}");
        assert!(first_prompt.contains("修复登录跳转并回归测试"), "派单首轮含任务描述");
        assert!(!first_prompt.contains("最近结论"), "首轮前任务清单不应含最近结论");

        // 库里消息行只有 user + assistant（无内部 system 行污染）
        let msgs = runtime.store.thread_messages(&thread_id, 100).unwrap();
        assert!(msgs.iter().all(|m| m.role == "user" || m.role == "assistant"));

        // 第二轮不再重复注入项目上下文块
        let (status, body) = client.post("/api/chat/send", serde_json::json!({
            "thread_id": thread_id, "prompt": "再检查一遍", "attachments": []
        })).await;
        assert_eq!(status, 200, "{body}");
        let _ = task_id;
        let deadline2 = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            let plog2 = std::fs::read_to_string(&prompt_log).unwrap_or_default();
            if plog2.matches("===NEXT===").count() >= 2 {
                let parts: Vec<&str> = plog2.split("===NEXT===").collect();
                if parts.len() >= 3 && parts[1].contains("再检查一遍") {
                    assert!(!parts[1].contains("项目与共享记忆路径"), "第二轮不重复注入项目上下文");
                    break;
                }
            }
            assert!(std::time::Instant::now() < deadline2, "超时未等到第二轮 prompt");
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }

        // 去重：acp_session_id 对上原生 session_id 时不重复出现在历史列表；线程隐藏后原生会话重新出现
        let thread_now = runtime.store.get_thread(&thread_id).unwrap().unwrap();
        let acp_sid = thread_now.acp_session_id.clone().unwrap();
        let mk_s = |sid: &str| proj_test_session(sid, &proj_sub.to_string_lossy());
        let mut s1 = mk_s(&acp_sid);
        s1.source = "kimi-code".to_string();
        let mut s2 = mk_s("unlinked-nat-1");
        s2.source = "kimi-code".to_string();
        runtime.store.replace_source("kimi-code", &[s1, s2], Some("fx"), "t").unwrap();

        let (_, body1) = client.get(&format!("/api/sessions?workdir_tree={}&exclude_linked_threads=true&limit=50", enc(&proj_norm))).await;
        let ids1: Vec<&str> = body1["sessions"].as_array().unwrap().iter().map(|s| s["session_id"].as_str().unwrap()).collect();
        assert_eq!(ids1, vec!["unlinked-nat-1"], "已关联可见线程的原生会话被去重");

        let (status, _) = client.post("/api/chat/threads/hide", serde_json::json!({ "thread_id": thread_id, "hidden": true })).await;
        assert_eq!(status, 200);
        let (_, body2) = client.get(&format!("/api/sessions?workdir_tree={}&exclude_linked_threads=true&limit=50", enc(&proj_norm))).await;
        let mut ids2: Vec<&str> = body2["sessions"].as_array().unwrap().iter().map(|s| s["session_id"].as_str().unwrap()).collect();
        ids2.sort();
        assert_eq!(ids2.len(), 2, "线程隐藏后其原生会话仍在历史足迹可查: {ids2:?}");

        // --no-memory 实例任务接口 409 memory_disabled
        let home2 = tempfile::tempdir().unwrap();
        let data2 = tempfile::tempdir().unwrap();
        let rt2 = Arc::new(Runtime::start(home2.path(), data2.path(), false, true, false).unwrap());
        let c2 = HttpClient::new(rt2).await;
        let (status, _) = c2.post("/api/projects/add", serde_json::json!({ "path": proj_str })).await;
        assert_eq!(status, 200);
        let (status, body) = c2.post("/api/projects/tasks/update", serde_json::json!({
            "root_path": proj_norm, "action": "add", "text": "x"
        })).await;
        assert_eq!(status, 409);
        assert_eq!(body["code"], "memory_disabled");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn project_memory_organize_starts_agent_turn_and_respects_disabled() {
        use std::os::unix::fs::PermissionsExt;
        struct PathGuard(String);
        impl Drop for PathGuard {
            fn drop(&mut self) { std::env::set_var("PATH", &self.0); }
        }
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let kimi = bin.join("kimi");
        let py = r#"#!/usr/bin/env python3
import sys, json, os

def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

for l in sys.stdin:
    m = json.loads(l)
    r = m.get("id")
    t = m.get("method")
    if t == "initialize":
        out = {"jsonrpc":"2.0","id":r,"result":{"protocolVersion":1}}
    elif t == "session/new":
        out = {"jsonrpc":"2.0","id":r,"result":{"sessionId":"org-s1"}}
    elif t == "session/prompt":
        prompt_text = "".join(b.get("text", "") for b in m.get("params", {}).get("prompt", []) if b.get("type") == "text")
        with open(os.path.join(os.getcwd(), "organize_prompt_received.txt"), "w", encoding="utf-8") as f:
            f.write(prompt_text)
        p = os.path.join(os.getcwd(), ".session-trail", "PROJECT.md")
        with open(p, "a", encoding="utf-8") as f:
            f.write("\nE2E_ORGANIZED\n")
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":m.get("params",{}).get("sessionId"),"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"记忆已整理完毕"}}}})
        out = {"jsonrpc":"2.0","id":r,"result":{"stopReason":"end_turn"}}
    elif r is not None and t:
        out = {"jsonrpc":"2.0","id":r,"result":{}}
    else:
        continue
    send(out)
"#;
        std::fs::write(&kimi, py).unwrap();
        std::fs::set_permissions(&kimi, std::fs::Permissions::from_mode(0o755)).unwrap();
        let old_path = std::env::var("PATH").unwrap_or_default();
        let _pg = PathGuard(old_path);
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));

        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let proj = base.path().join("p");
        std::fs::create_dir_all(&proj).unwrap();
        let proj_norm = crate::models::normalize_path(&proj.to_string_lossy());

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        if let Some(chat) = rt.chat.as_ref() {
            chat.test_acp_override
                .lock()
                .unwrap()
                .replace(vec![kimi.to_string_lossy().into_owned()]);
        }
        let c = HttpClient::new(rt.clone()).await;
        let (status, _) = c.post("/api/projects/add", serde_json::json!({ "path": proj.to_string_lossy() })).await;
        assert_eq!(status, 200);
        let (status, body) = c.post("/api/projects/memory/organize", serde_json::json!({ "root_path": proj_norm })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["started"], true, "{body}");
        assert_eq!(body["thread"]["workdir"], proj_norm.as_str());
        assert_eq!(body["thread"]["title"], "整理项目记忆");
        assert!(proj.join(".session-trail/TASKS.md").is_file());

        let tid = body["thread"]["id"].as_str().unwrap().to_string();
        let mut finished = false;
        for _ in 0..60 {
            let (_, detail) = c.get(&format!("/api/chat/thread?id={tid}")).await;
            let has_reply = detail["messages"]
                .as_array()
                .map(|msgs| {
                    msgs.iter().any(|msg| {
                        msg["role"] == "assistant"
                            && msg["text"].as_str().unwrap_or("").contains("记忆已整理完毕")
                    })
                })
                .unwrap_or(false);
            if has_reply {
                finished = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert!(finished, "整理回合应由假 ACP agent 完成并落库回复");
        let proj_md = std::fs::read_to_string(proj.join(".session-trail/PROJECT.md")).unwrap();
        assert!(proj_md.contains("E2E_ORGANIZED"));
        let got_prompt = std::fs::read_to_string(proj.join("organize_prompt_received.txt")).unwrap();
        assert!(got_prompt.contains("DECISIONS.md") && got_prompt.contains("TASKS.md") && got_prompt.contains("thread:"));

        let rt2 = Arc::new(Runtime::start(home.path(), data.path(), false, true, false).unwrap());
        if let Some(chat) = rt2.chat.as_ref() {
            chat.test_acp_override
                .lock()
                .unwrap()
                .replace(vec![kimi.to_string_lossy().into_owned()]);
        }
        let c2 = HttpClient::new(rt2).await;
        let (status, body) = c2.post("/api/projects/memory/organize", serde_json::json!({ "root_path": proj_norm })).await;
        assert_eq!(status, 409);
        assert_eq!(body["code"], "memory_disabled");
    }


    #[cfg(unix)]
    #[tokio::test]
    async fn open_path_project_dir_requires_known_existing_project() {
        use std::os::unix::fs::PermissionsExt;
        struct PathGuard(String);
        impl Drop for PathGuard {
            fn drop(&mut self) { std::env::set_var("PATH", &self.0); }
        }
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let proj = base.path().join("proj-open");
        let other = base.path().join("other-dir");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&other).unwrap();

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt).await;

        let stub_bin = base.path().join("stub-bin");
        std::fs::create_dir_all(&stub_bin).unwrap();
        let marker = base.path().join("xdg-open-arg.txt");
        let xdg = stub_bin.join("xdg-open");
        std::fs::write(&xdg, format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", marker.display())).unwrap();
        std::fs::set_permissions(&xdg, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", stub_bin.display()));

        let (status, _) = c.post("/api/open-path", serde_json::json!({ "target": "project_dir", "path": other.to_string_lossy() })).await;
        assert_eq!(status, 403, "未登记/非项目列表目录不能通过 project_dir 打开");
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!marker.exists(), "被拒绝的 open-path 不得调用 xdg-open");

        let (status, _) = c.post("/api/projects/add", serde_json::json!({ "path": proj.to_string_lossy() })).await;
        assert_eq!(status, 200);
        let (status, body) = c.post("/api/open-path", serde_json::json!({ "target": "project_dir", "path": proj.to_string_lossy() })).await;
        assert_eq!(status, 200, "{body}");
        let mut got = String::new();
        for _ in 0..20 {
            if let Ok(s) = std::fs::read_to_string(&marker) {
                got = s;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(got, crate::models::normalize_path(&proj.to_string_lossy()));

        let missing = base.path().join("missing-proj");
        std::fs::create_dir_all(&missing).unwrap();
        c.post("/api/projects/add", serde_json::json!({ "path": missing.to_string_lossy() })).await;
        std::fs::remove_dir_all(&missing).unwrap();
        std::fs::remove_file(&marker).unwrap();
        let (status, _) = c.post("/api/open-path", serde_json::json!({ "target": "project_dir", "path": missing.to_string_lossy() })).await;
        assert_eq!(status, 400);
        assert!(!missing.exists(), "project_dir 打开不存在的目录不得重建目录");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn worktree_endpoints_list_add_and_security_guards() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git_run = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .expect("run git");
            assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
        };
        git_run(&["init", "-b", "main"]);
        git_run(&["config", "user.email", "t@example.com"]);
        git_run(&["config", "user.name", "Tester"]);
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        git_run(&["add", "."]);
        git_run(&["commit", "-m", "init"]);
        git_run(&["branch", "feat-existing"]);
        let used_wt = base.path().join("wt-used");
        let used_str = used_wt.to_string_lossy().into_owned();
        git_run(&["worktree", "add", "-b", "feat-used", &used_str]);

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt).await;
        let repo_str = repo.to_string_lossy().into_owned();
        let repo_norm = crate::models::normalize_path(&repo_str);
        let (status, _) = c.post("/api/projects/add", serde_json::json!({ "path": repo_str })).await;
        assert_eq!(status, 200);

        let enc_root = urlencoding_lite(&repo_norm);
        let (status, body) = c.get(&format!("/api/projects/worktree/list?root_path={enc_root}")).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["is_git"], true);
        assert_eq!(body["worktrees"].as_array().unwrap().len(), 2);
        let branches: Vec<&str> = body["branches"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
        assert!(branches.contains(&"feat-existing") && branches.contains(&"feat-used"));
        let avail: Vec<&str> = body["available_branches"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
        assert!(avail.contains(&"feat-existing") && !avail.contains(&"feat-used"), "已检出的分支不可再检出到新 worktree");

        for bad_branch in ["-b", "--force", "bad branch", "bad..branch"] {
            let (status, _) = c.post("/api/projects/worktree/add", serde_json::json!({
                "root_path": repo_norm, "mode": "new", "branch": bad_branch, "path": base.path().join("wt-bad").to_string_lossy()
            })).await;
            assert_eq!(status, 400, "非法分支名必须拒绝: {bad_branch}");
        }
        let inside = repo.join("nested-wt");
        let (status, body) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode": "new", "branch": "feat/nested", "path": inside.to_string_lossy()
        })).await;
        assert_eq!(status, 400, "禁止建在仓库内部目录: {body}");
        let existing_dir = base.path().join("existing-target");
        std::fs::create_dir_all(&existing_dir).unwrap();
        let (status, _) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode": "new", "branch": "feat/existing", "path": existing_dir.to_string_lossy()
        })).await;
        assert_eq!(status, 409);

        let wt1 = base.path().join("wt-alpha");
        let (status, body) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode": "new", "branch": "feat/wt-alpha", "path": wt1.to_string_lossy(), "base_ref": "main"
        })).await;
        assert_eq!(status, 200, "{body}");
        let wt1_norm = crate::models::normalize_path(&wt1.to_string_lossy());
        assert_eq!(body["project"]["root_path"], wt1_norm.as_str());
        assert_eq!(body["project"]["git_branch"], "feat/wt-alpha");
        assert_eq!(body["project"]["name"], "repo / feat/wt-alpha");
        assert!(wt1.join(".git").is_file(), "linked worktree 应有 .git 文件");
        assert!(wt1.join(".session-trail/TASKS.md").is_file(), "worktree 项目应初始化记忆目录");

        let wt2 = base.path().join("wt-existing");
        let (status, body) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode": "existing", "branch": "feat-existing", "path": wt2.to_string_lossy()
        })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["project"]["git_branch"], "feat-existing");

        let wt_busy = base.path().join("wt-busy-branch");
        let (status, _) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode": "existing", "branch": "feat-used", "path": wt_busy.to_string_lossy()
        })).await;
        assert_eq!(status, 409, "已检出分支 git 会拒绝并返回错误");

        let (status, plist) = c.get("/api/projects").await;
        assert_eq!(status, 200);
        let tops = plist["projects"].as_array().unwrap();
        assert!(tops.iter().all(|p| p["root_path"] != wt1_norm.as_str()), "worktree 不再平铺为顶层项目");
        let parent = tops.iter().find(|p| p["root_path"] == repo_norm.as_str()).expect("父仓在顶层");
        assert!(parent["worktrees"].as_array().unwrap().iter().any(|w| w["root_path"] == wt1_norm.as_str()), "worktree 作为父仓子节点展示");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn worktree_inside_dot_worktree_auto_excludes_and_keeps_repo_clean() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git_out = |cwd: &std::path::Path, args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(cwd)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .expect("run git");
            assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
            String::from_utf8(out.stdout).unwrap()
        };
        git_out(&repo, &["init", "-b", "main"]);
        git_out(&repo, &["config", "user.email", "t@example.com"]);
        git_out(&repo, &["config", "user.name", "Tester"]);
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        git_out(&repo, &["add", "."]);
        git_out(&repo, &["commit", "-m", "init"]);

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt).await;
        let repo_norm = crate::models::normalize_path(&repo.to_string_lossy());
        let (status, _) = c.post("/api/projects/add", serde_json::json!({ "path": repo.to_string_lossy() })).await;
        assert_eq!(status, 200);

        let (status, _) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode": "new", "branch": "feat/bad-nested",
            "path": repo.join("nested-wt").to_string_lossy()
        })).await;
        assert_eq!(status, 400, "非 .worktree 的仓库内目录仍应拒绝");

        let (status, _) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode": "new", "branch": "feat/bad-container",
            "path": repo.join(".worktree").to_string_lossy()
        })).await;
        assert_eq!(status, 400, ".worktree 容器目录本身不能直接作为 worktree 目标");

        assert!(!repo.join(".worktree").exists(), "目标 .worktree 父目录事先不存在，应由后端自动创建");
        let target_a = repo.join(".worktree/feat-alpha");
        let (status, body) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode": "new", "branch": "feat/dot-alpha",
            "path": target_a.to_string_lossy()
        })).await;
        assert_eq!(status, 200, "默认 .worktree/<slug> 路径应允许创建: {body}");
        let target_a_norm = crate::models::normalize_path(&target_a.to_string_lossy());
        assert_eq!(body["project"]["root_path"], target_a_norm.as_str());
        assert_eq!(body["project"]["name"], "repo / feat/dot-alpha");
        assert!(target_a.join(".git").is_file());
        assert!(git_out(&repo, &["status", "--porcelain"]).trim().is_empty(), "主仓 git status 必须干净");

        let target_b = repo.join(".worktree/feat-beta");
        let (status, _) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode": "new", "branch": "feat/dot-beta",
            "path": target_b.to_string_lossy()
        })).await;
        assert_eq!(status, 200);

        let exclude_text = std::fs::read_to_string(repo.join(".git/info/exclude")).unwrap();
        assert_eq!(
            exclude_text.lines().filter(|l| l.trim() == "/.worktree/").count(),
            1,
            "info/exclude 中 /.worktree/ 规则应幂等只写一次: {exclude_text}"
        );
        assert!(git_out(&repo, &["status", "--porcelain"]).trim().is_empty());

        let target_c = target_a.join(".worktree/feat-gamma");
        let (status, _) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": target_a_norm, "mode": "new", "branch": "feat/dot-gamma",
            "path": target_c.to_string_lossy()
        })).await;
        assert_eq!(status, 200, "从 linked worktree 再建 .worktree 也应成功（.git 是文件的情况）: {body}");
        let ta_status = git_out(&target_a, &["status", "--porcelain"]);
        assert!(!ta_status.contains(".worktree"), "linked worktree 的 git status 不得出现嵌套 .worktree 目录: {ta_status:?}");
        assert!(git_out(&repo, &["status", "--porcelain"]).trim().is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn worktree_remove_endpoint_guards_and_cleanup() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git_out = |cwd: &std::path::Path, args: &[&str]| -> std::io::Result<std::process::Output> {
            std::process::Command::new("git")
                .arg("-C")
                .arg(cwd)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
        };
        let must_git = |cwd: &std::path::Path, args: &[&str]| {
            let out = git_out(cwd, args).unwrap();
            assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
        };
        must_git(&repo, &["init", "-b", "main"]);
        must_git(&repo, &["config", "user.email", "t@example.com"]);
        must_git(&repo, &["config", "user.name", "Tester"]);
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        must_git(&repo, &["add", "."]);
        must_git(&repo, &["commit", "-m", "init"]);

        let wt_clean = base.path().join("wt-clean");
        let wt_dirty = base.path().join("wt-dirty");
        must_git(&repo, &["worktree", "add", "-b", "feat-clean", wt_clean.to_str().unwrap()]);
        must_git(&repo, &["worktree", "add", "-b", "feat-dirty", wt_dirty.to_str().unwrap()]);
        std::fs::write(wt_dirty.join("README.md"), "uncommitted edit\n").unwrap();

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;
        let repo_norm = crate::models::normalize_path(&repo.to_string_lossy());
        let wt_clean_norm = crate::models::normalize_path(&wt_clean.to_string_lossy());
        let wt_dirty_norm = crate::models::normalize_path(&wt_dirty.to_string_lossy());
        for p in [&repo, &wt_clean, &wt_dirty] {
            let (status, _) = c.post("/api/projects/add", serde_json::json!({ "path": p.to_string_lossy() })).await;
            assert_eq!(status, 200);
        }

        // 1. 主工作树禁止移除
        let (status, _) = c.post("/api/projects/worktree/remove", serde_json::json!({
            "root_path": repo_norm, "path": repo_norm
        })).await;
        assert_eq!(status, 400, "主工作树不得移除");
        assert!(repo.exists());

        // 2. 非本仓库注册的 worktree 路径（任意目录白名单拦截）不得移除
        let stray = base.path().join("stray-dir");
        std::fs::create_dir_all(&stray).unwrap();
        std::fs::write(stray.join("keep.txt"), "important").unwrap();
        let (status, _) = c.post("/api/projects/worktree/remove", serde_json::json!({
            "root_path": repo_norm, "path": stray.to_string_lossy()
        })).await;
        assert_eq!(status, 400, "未注册的目录不得通过 worktree remove 删除");
        assert!(stray.join("keep.txt").exists());

        // 3. 有未提交修改的 worktree：拒绝并要求用户确认（409 + check），目录与项目登记保留
        let (status, body) = c.post("/api/projects/worktree/remove", serde_json::json!({
            "root_path": repo_norm, "path": wt_dirty_norm
        })).await;
        assert_eq!(status, 409, "含未提交改动的 worktree 应拒绝且不强删: {body}");
        assert_eq!(body["code"], "worktree_needs_confirmation");
        assert_eq!(body["check"]["dirty"], true);
        assert!(!body["message"].as_str().unwrap_or("").is_empty());
        assert!(wt_dirty.exists());
        assert!(rt.store.get_project_meta(&wt_dirty_norm).unwrap().is_some());

        // 4. 干净 worktree：移除目录、保留分支、保留 hidden 墓碑防幽灵卡片
        let (status, body) = c.post("/api/projects/worktree/remove", serde_json::json!({
            "root_path": repo_norm, "path": wt_clean_norm
        })).await;
        assert_eq!(status, 200, "干净 worktree 应可安全移除: {body}");
        assert_eq!(body["removed"], true);
        assert!(!wt_clean.exists(), "worktree 磁盘目录应已被 git 移除");
        assert!(
            git_out(&repo, &["rev-parse", "--verify", "--quiet", "refs/heads/feat-clean"])
                .unwrap()
                .status
                .success(),
            "移除 worktree 不应删除分支"
        );
        assert_eq!(rt.store.get_project_meta(&wt_clean_norm).unwrap().unwrap().hidden, true);
        let (_, plist) = c.get("/api/projects").await;
        let roots: Vec<&str> = plist["projects"].as_array().unwrap().iter().filter_map(|p| p["root_path"].as_str()).collect();
        assert!(!roots.contains(&wt_clean_norm.as_str()), "侧栏项目列表不应残留已移除 worktree 卡片");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn worktree_check_and_confirmation_gate_for_uncommitted_and_unmerged() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git_out = |cwd: &std::path::Path, args: &[&str]| -> std::io::Result<std::process::Output> {
            std::process::Command::new("git")
                .arg("-C")
                .arg(cwd)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
        };
        let must_git = |cwd: &std::path::Path, args: &[&str]| {
            let out = git_out(cwd, args).unwrap();
            assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
        };
        must_git(&repo, &["init", "-b", "main"]);
        must_git(&repo, &["config", "user.email", "t@example.com"]);
        must_git(&repo, &["config", "user.name", "Tester"]);
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        must_git(&repo, &["add", "."]);
        must_git(&repo, &["commit", "-m", "init"]);

        let wt_clean = base.path().join("wt-clean");
        let wt_dirty = base.path().join("wt-dirty");
        let wt_unmerged = base.path().join("wt-unmerged");
        must_git(&repo, &["worktree", "add", "-b", "feat-clean", wt_clean.to_str().unwrap()]);
        must_git(&repo, &["worktree", "add", "-b", "feat-dirty", wt_dirty.to_str().unwrap()]);
        must_git(&repo, &["worktree", "add", "-b", "feat-unmerged", wt_unmerged.to_str().unwrap()]);
        std::fs::write(wt_dirty.join("README.md"), "uncommitted\n").unwrap();
        std::fs::write(wt_dirty.join("new.txt"), "untracked\n").unwrap();
        std::fs::write(wt_unmerged.join("feature.txt"), "committed\n").unwrap();
        must_git(&wt_unmerged, &["add", "."]);
        must_git(&wt_unmerged, &["commit", "-m", "feature not merged"]);

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;
        let repo_norm = crate::models::normalize_path(&repo.to_string_lossy());
        let wt_clean_norm = crate::models::normalize_path(&wt_clean.to_string_lossy());
        let wt_dirty_norm = crate::models::normalize_path(&wt_dirty.to_string_lossy());
        let wt_unmerged_norm = crate::models::normalize_path(&wt_unmerged.to_string_lossy());
        let (status, _) = c.post("/api/projects/add", serde_json::json!({ "path": repo_norm })).await;
        assert_eq!(status, 200);

        let check = |target: String| {
            let c = &c;
            let repo_norm = &repo_norm;
            async move {
                let (status, body) = c.get(&format!(
                    "/api/projects/worktree/check?root_path={}&path={}",
                    urlencoding_lite(repo_norm),
                    urlencoding_lite(&target)
                )).await;
                assert_eq!(status, 200, "{body}");
                assert_eq!(body["path"], target);
                body
            }
        };

        let clean = check(wt_clean_norm.clone()).await;
        assert_eq!(clean["check"]["dirty"], false);
        assert_eq!(clean["check"]["unmerged"], false);
        assert_eq!(clean["check"]["needs_confirm"], false);
        assert_eq!(clean["check"]["main_branch"], "main");

        let dirty = check(wt_dirty_norm.clone()).await;
        assert_eq!(dirty["check"]["dirty"], true);
        assert!(dirty["check"]["dirty_count"].as_u64().unwrap() >= 2);
        assert!(dirty["check"]["dirty_files"].as_array().unwrap().iter().any(|f| f.as_str().unwrap_or("").contains("README.md")));
        assert_eq!(dirty["check"]["unmerged"], false);
        assert_eq!(dirty["check"]["needs_confirm"], true);

        let unmerged = check(wt_unmerged_norm.clone()).await;
        assert_eq!(unmerged["check"]["dirty"], false);
        assert_eq!(unmerged["check"]["unmerged"], true);
        assert_eq!(unmerged["check"]["unmerged_count"], 1);
        assert_eq!(unmerged["check"]["needs_confirm"], true);

        // 未确认：脏 worktree 与未合并 worktree 都拒绝强删（409 + 检查结论）
        for target in [&wt_dirty_norm, &wt_unmerged_norm] {
            let (status, body) = c.post("/api/projects/worktree/remove", serde_json::json!({
                "root_path": repo_norm, "path": target
            })).await;
            assert_eq!(status, 409, "需用户确认的 worktree 不得直接删除: {body}");
            assert_eq!(body["code"], "worktree_needs_confirmation");
            assert_eq!(body["check"]["needs_confirm"], true);
        }
        assert!(wt_dirty.exists() && wt_unmerged.exists());

        // 用户确认后允许强删（未提交改动与未合并提交丢失，分支保留）
        for (target, branch) in [(&wt_dirty_norm, "feat-dirty"), (&wt_unmerged_norm, "feat-unmerged")] {
            let (status, body) = c.post("/api/projects/worktree/remove", serde_json::json!({
                "root_path": repo_norm, "path": target, "force": true
            })).await;
            assert_eq!(status, 200, "用户确认后应允许删除: {body}");
            assert_eq!(body["removed"], true);
            assert!(!std::path::Path::new(target).exists());
            assert!(git_out(&repo, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).unwrap().status.success());
        }
        // 干净且已合并的 worktree 无需 force
        let (status, _) = c.post("/api/projects/worktree/remove", serde_json::json!({
            "root_path": repo_norm, "path": wt_clean_norm
        })).await;
        assert_eq!(status, 200);
        assert!(!wt_clean.exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn project_delete_from_disk_archived_removed_and_worktree_guards() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let git_out = |cwd: &std::path::Path, args: &[&str]| -> std::io::Result<std::process::Output> {
            std::process::Command::new("git")
                .arg("-C")
                .arg(cwd)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
        };
        let must_git = |cwd: &std::path::Path, args: &[&str]| {
            let out = git_out(cwd, args).unwrap();
            assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
        };

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;

        // 1. 普通项目：必须先归档或移除才能从硬盘删除
        let plain = base.path().join("plain-project");
        std::fs::create_dir_all(plain.join(".session-trail")).unwrap();
        std::fs::write(plain.join(".session-trail/PROJECT.md"), "# 项目\n").unwrap();
        std::fs::write(plain.join("keep.txt"), "data\n").unwrap();
        let plain_norm = crate::models::normalize_path(&plain.to_string_lossy());
        let (status, _) = c.post("/api/projects/add", serde_json::json!({ "path": plain_norm })).await;
        assert_eq!(status, 200);
        rt.store.create_thread(&proj_test_thread("th-plain", &plain_norm)).unwrap();

        let (status, body) = c.post("/api/projects/delete-disk", serde_json::json!({ "root_path": plain_norm })).await;
        assert_eq!(status, 409, "活动项目不得直接从硬盘删除: {body}");
        assert_eq!(body["code"], "project_not_archived_or_removed");
        assert!(plain.join("keep.txt").exists());

        // 归档后物理删除：目录消失，无幽灵项目卡片，对话移到收件箱
        let (status, _) = c.post("/api/projects/update", serde_json::json!({ "root_path": plain_norm, "archived": true })).await;
        assert_eq!(status, 200);
        let (status, body) = c.post("/api/projects/delete-disk", serde_json::json!({ "root_path": plain_norm })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["deleted"], true);
        assert_eq!(body["worktree"], false);
        assert!(!plain.exists(), "归档项目应从硬盘删除");
        let (_, plist) = c.get("/api/projects").await;
        assert!(!plist["projects"].as_array().unwrap().iter().any(|p| p["root_path"] == plain_norm));
        assert!(!plist["hidden_projects"].as_array().unwrap().iter().any(|p| p["root_path"] == plain_norm));
        let (_, tlist) = c.get("/api/chat/threads").await;
        let t = tlist["threads"].as_array().unwrap().iter().find(|t| t["id"] == "th-plain").unwrap();
        assert!(t["project_root"].is_null(), "删盘后对话应归收件箱且保留");

        // 2. 已移除（hidden）项目同样可从硬盘删除
        let removed = base.path().join("removed-project");
        std::fs::create_dir_all(&removed).unwrap();
        std::fs::write(removed.join("file.txt"), "x\n").unwrap();
        let removed_norm = crate::models::normalize_path(&removed.to_string_lossy());
        let (status, _) = c.post("/api/projects/add", serde_json::json!({ "path": removed_norm })).await;
        assert_eq!(status, 200);
        let (status, _) = c.post("/api/projects/delete", serde_json::json!({ "root_path": removed_norm })).await;
        assert_eq!(status, 200);
        let (status, body) = c.post("/api/projects/delete-disk", serde_json::json!({ "root_path": removed_norm })).await;
        assert_eq!(status, 200, "{body}");
        assert!(!removed.exists());

        // 3. 主工作树含 linked worktree 时禁止整仓删盘；linked worktree 需过风险确认门禁
        let repo = base.path().join("main-repo");
        std::fs::create_dir_all(&repo).unwrap();
        must_git(&repo, &["init", "-b", "main"]);
        must_git(&repo, &["config", "user.email", "t@example.com"]);
        must_git(&repo, &["config", "user.name", "Tester"]);
        std::fs::write(repo.join("README.md"), "hi\n").unwrap();
        must_git(&repo, &["add", "."]);
        must_git(&repo, &["commit", "-m", "init"]);
        let wt = repo.join(".worktree/feat-x");
        let wt_norm = crate::models::normalize_path(&wt.to_string_lossy());
        must_git(&repo, &["worktree", "add", "-b", "feat-x", wt.to_str().unwrap()]);
        std::fs::write(wt.join("dirty.txt"), "uncommitted\n").unwrap();
        let repo_norm = crate::models::normalize_path(&repo.to_string_lossy());
        for p in [&repo_norm, &wt_norm] {
            let (status, _) = c.post("/api/projects/add", serde_json::json!({ "path": p })).await;
            assert_eq!(status, 200);
        }
        let (status, _) = c.post("/api/projects/update", serde_json::json!({ "root_path": repo_norm, "archived": true })).await;
        assert_eq!(status, 200);
        let (status, body) = c.post("/api/projects/delete-disk", serde_json::json!({ "root_path": repo_norm })).await;
        assert_eq!(status, 409, "存在 linked worktree 的主工作树不得直接删盘: {body}");
        assert_eq!(body["code"], "main_worktree_with_linked");
        assert!(repo.exists() && wt.exists());

        let (status, _) = c.post("/api/projects/update", serde_json::json!({ "root_path": wt_norm, "archived": true })).await;
        assert_eq!(status, 200);
        let (status, body) = c.post("/api/projects/delete-disk", serde_json::json!({ "root_path": wt_norm })).await;
        assert_eq!(status, 409, "有未提交文件的归档 worktree 仍需二次确认: {body}");
        assert_eq!(body["code"], "worktree_needs_confirmation");
        assert_eq!(body["check"]["dirty"], true);
        assert!(wt.exists());
        let (status, body) = c.post("/api/projects/delete-disk", serde_json::json!({ "root_path": wt_norm, "force": true })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["worktree"], true);
        assert!(!wt.exists(), "归档 worktree 确认后应从硬盘删除");
        assert!(repo.exists(), "主工作树不得被连带删除");
        assert!(git_out(&repo, &["rev-parse", "--verify", "--quiet", "refs/heads/feat-x"]).unwrap().status.success());
    }

    #[cfg(unix)]
    fn urlencoding_lite(s: &str) -> String {
        let mut out = String::new();
        for b in s.as_bytes() {
            if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~' | b'/') {
                out.push(*b as char);
            } else {
                out.push_str(&format!("%{:02X}", b));
            }
        }
        out
    }

    fn write_steer_fake_agent(base: &std::path::Path) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let script = base.join("steer_fake_agent.py");
        let py = r#"#!/usr/bin/env python3
import sys, json, threading, time

lock = threading.Lock()
def send(obj):
    with lock:
        sys.stdout.write(json.dumps(obj) + "\n")
        sys.stdout.flush()

def delayed(sec, fn):
    def run():
        time.sleep(sec)
        fn()
    threading.Thread(target=run, daemon=True).start()

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        m = json.loads(line)
    except Exception:
        continue
    mid = m.get("id")
    method = m.get("method")
    params = m.get("params", {}) or {}
    sid = params.get("sessionId") or "steer-sess-1"
    if method == "initialize":
        send({"jsonrpc":"2.0","id":mid,"result":{"protocolVersion":1}})
    elif method == "session/new":
        send({"jsonrpc":"2.0","id":mid,"result":{"sessionId":sid if params.get("sessionId") else "sess-" + str(mid)}})
    elif method == "session/load":
        send({"jsonrpc":"2.0","id":mid,"result":{}})
    elif method == "session/set_config_option" or method == "session/set_mode":
        send({"jsonrpc":"2.0","id":mid,"result":{}})
    elif method == "session/steer":
        cid = params.get("clientUserMessageId", "")
        blocks = params.get("contentBlocks", [])
        stext = "".join(b.get("text", "") for b in blocks if b.get("type") == "text")
        send({"jsonrpc":"2.0","id":mid,"result":{"steered": True}})
        def echo_steer(stext=stext, cid=cid):
            send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess-x","update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":stext},"_meta":{"codebuddy.ai/messageId":cid}}}})
        delayed(0.3, echo_steer)
    elif method == "session/prompt":
        txt = "".join(b.get("text", "") for b in params.get("prompt", []) if b.get("type") == "text")
        if "CASE_CB_SLOW" in txt:
            def cb_main(mid=mid):
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess-x","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"CB_MAIN_DONE"}}}})
                send({"jsonrpc":"2.0","id":mid,"result":{"stopReason":"end_turn"}})
            delayed(1.8, cb_main)
        elif "CASE_KIMI_SLOW" in txt:
            def kimi_main(mid=mid):
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess-x","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"KIMI_MAIN_DONE"}}}})
                send({"jsonrpc":"2.0","id":mid,"result":{"stopReason":"end_turn"}})
            delayed(0.7, kimi_main)
        elif "CASE_CLAUDE_SLOW" in txt:
            def claude_main(mid=mid):
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess-x","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"CLAUDE_MAIN_DONE"}}}})
                send({"jsonrpc":"2.0","id":mid,"result":{"stopReason":"end_turn"}})
            delayed(2.5, claude_main)
        else:
            def reply(mid=mid, txt=txt):
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess-x","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"FOLLOWUP:" + txt}}}})
                send({"jsonrpc":"2.0","id":mid,"result":{"stopReason":"end_turn"}})
            delayed(0.15, reply)
    elif mid is not None and method:
        send({"jsonrpc":"2.0","id":mid,"result":{}})
"#;
        std::fs::write(&script, py).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    async fn start_steer_thread(c: &HttpClient, source: &str, workdir: &std::path::Path, marker_prompt: &str) -> String {
        c.trust_dirs(&[workdir]).await;
        let (status, body) = c.post("/api/chat/new", serde_json::json!({
            "source": source, "workdir": workdir.to_string_lossy(), "respect_quota": false
        })).await;
        assert_eq!(status, 200, "{body}");
        let tid = body["thread"]["id"].as_str().unwrap().to_string();
        let (status, body) = c.post("/api/chat/send", serde_json::json!({ "thread_id": tid, "prompt": marker_prompt })).await;
        assert_eq!(status, 200, "{body}");
        assert!(body["task_id"].as_str().is_some());
        tid
    }

    async fn thread_has_assistant_text(c: &HttpClient, tid: &str, needle: &str) -> Option<Value> {
        for _ in 0..50 {
            let (_, body) = c.get(&format!("/api/chat/thread?id={tid}")).await;
            if let Some(msgs) = body["messages"].as_array() {
                if msgs.iter().any(|m| m["role"] == "assistant" && m["text"].as_str().unwrap_or("").contains(needle)) {
                    return Some(body);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        None
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn steer_codebuddy_consumes_on_user_chunk_before_main_turn_finishes() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let proj = base.path().join("proj-cb");
        std::fs::create_dir_all(&proj).unwrap();
        let script = write_steer_fake_agent(base.path());
        // create_thread 探测可执行文件用 kimi 名 stub
        let bin = base.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in ["codebuddy", "kimi", "claude", "claude-agent-acp"] {
            std::fs::copy(&script, bin.join(name)).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;
        c.trust_dirs(&[base.path()]).await;
        struct PathGuard(String);
        impl Drop for PathGuard { fn drop(&mut self) { std::env::set_var("PATH", &self.0); } }
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        rt.chat.as_ref().unwrap().test_acp_override.lock().unwrap().replace(vec![script.to_string_lossy().into_owned()]);

        let tid = start_steer_thread(&c, "codebuddy", &proj, "CASE_CB_SLOW").await;
        let (status, body) = c.post("/api/chat/steer", serde_json::json!({ "thread_id": tid, "prompt": "CB_STEER_BODY_9911" })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["steers"][0]["kind"], "native_steer", "{body}");

        // 等 1.0s：codebuddy 的 user_message_chunk 在 ~0.3s 到达，而主回合 1.8s 才结束
        tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
        let (_, steers) = c.get(&format!("/api/chat/steers?thread_id={tid}")).await;
        assert_eq!(steers["steers"].as_array().unwrap().len(), 0, "模型接收（user_message_chunk）后插话卡应立即撤下");

        let full = thread_has_assistant_text(&c, &tid, "CB_MAIN_DONE").await.expect("主回合完成");
        let (_, s_after) = c.get(&format!("/api/chat/steers?thread_id={tid}")).await;
        for _ in 0..30 {
            if s_after["active_task_id"].is_null() { break; }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let r = c.get(&format!("/api/chat/steers?thread_id={tid}")).await;
            if r.1["active_task_id"].is_null() { break; }
        }
        let (_, s_final) = c.get(&format!("/api/chat/steers?thread_id={tid}")).await;
        assert!(s_final["active_task_id"].is_null(), "主回合 prompt RPC 必须真正完成收束而非卡在等待");
        let user_count = full["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "user" && m["text"] == "CB_STEER_BODY_9911").count();
        assert_eq!(user_count, 1, "插话用户消息只落库一次");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn steer_claude_concurrent_prompt_and_kimi_queue_turn_fallback() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let script = write_steer_fake_agent(base.path());
        let bin = base.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in ["kimi", "claude", "codebuddy", "claude-agent-acp"] {
            std::fs::copy(&script, bin.join(name)).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;
        struct PathGuard(String);
        impl Drop for PathGuard { fn drop(&mut self) { std::env::set_var("PATH", &self.0); } }
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        rt.chat.as_ref().unwrap().test_acp_override.lock().unwrap().replace(vec![script.to_string_lossy().into_owned()]);

        // 1) claude-code：并发 session/prompt 立即 resolve → 卡片随 RPC 完成撤下
        let proj_claude = base.path().join("proj-claude");
        std::fs::create_dir_all(&proj_claude).unwrap();
        let tid_c = start_steer_thread(&c, "claude-code", &proj_claude, "CASE_CLAUDE_SLOW").await;
        let (status, body) = c.post("/api/chat/steer", serde_json::json!({ "thread_id": tid_c, "prompt": "CLAUDE_STEER_BODY" })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["steers"][0]["kind"], "native_prompt", "{body}");
        let full_c = thread_has_assistant_text(&c, &tid_c, "FOLLOWUP:CLAUDE_STEER_BODY").await.expect("claude 并发 prompt 回复落库");
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let (_, s_c) = c.get(&format!("/api/chat/steers?thread_id={tid_c}")).await;
        assert_eq!(s_c["steers"].as_array().unwrap().len(), 0, "并发 prompt 回应后卡片撤下");
        assert!(full_c["messages"].as_array().unwrap().iter().any(|m| m["role"] == "assistant" && m["text"].as_str().unwrap_or("").contains("FOLLOWUP:CLAUDE_STEER_BODY")));
        let full_main = thread_has_assistant_text(&c, &tid_c, "CLAUDE_MAIN_DONE").await.expect("claude 主回合回复随后落库");
        assert!(full_main["messages"].as_array().unwrap().iter().any(|m| m["role"] == "assistant" && m["text"].as_str().unwrap_or("").contains("CLAUDE_MAIN_DONE")));

        // 2) kimi-code：不支持并发 → 本地多条排队，主回合结束后合并为新回合且用户消息不重复落库
        let proj_kimi = base.path().join("proj-kimi");
        std::fs::create_dir_all(&proj_kimi).unwrap();
        let tid_k = start_steer_thread(&c, "kimi-code", &proj_kimi, "CASE_KIMI_SLOW").await;
        c.post("/api/chat/steer", serde_json::json!({ "thread_id": tid_k, "prompt": "KIMI_QUEUE_A" })).await;
        let (status, body) = c.post("/api/chat/steer", serde_json::json!({ "thread_id": tid_k, "prompt": "KIMI_QUEUE_B" })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["steers"].as_array().unwrap().len(), 2, "当前回合未结束时两条都保持排队");
        let queued_ids: Vec<i64> = body["steers"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|s| s["message_id"].as_i64())
            .collect();
        assert_eq!(queued_ids.len(), 2, "排队项应带落库 message_id 供用户消息去重: {body}");
        let q0 = rt.store.get_chat_message(queued_ids[0]).unwrap().unwrap();
        let q1 = rt.store.get_chat_message(queued_ids[1]).unwrap().unwrap();
        assert_eq!(q0.text, "KIMI_QUEUE_A");
        assert_eq!(q1.text, "KIMI_QUEUE_B");
        assert_eq!(q0.timeline_seq, None);
        assert_eq!(q1.timeline_seq, None);
        let (_, detail_k0) = c.get(&format!("/api/chat/thread?id={tid_k}")).await;
        assert!(!detail_k0["messages"].as_array().unwrap().iter().any(|m| m["id"].as_i64() == Some(queued_ids[0])), "未下发插话只应在投递队列，不进主历史");

        let full_k = thread_has_assistant_text(&c, &tid_k, "FOLLOWUP:KIMI_QUEUE_A").await.expect("本地排队自动发出并回复");
        // 等二轮收束落盘完
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let (_, detail_k) = c.get(&format!("/api/chat/thread?id={tid_k}")).await;
        let msgs = detail_k["messages"].as_array().unwrap();
        let user_a = msgs.iter().filter(|m| m["role"] == "user" && m["text"] == "KIMI_QUEUE_A").count();
        let user_b = msgs.iter().filter(|m| m["role"] == "user" && m["text"] == "KIMI_QUEUE_B").count();
        assert_eq!(user_a, 1, "排队插话 A 的用户行不得重复落库: {full_k}");
        assert_eq!(user_b, 1, "排队插话 B 的用户行不得重复落库");
        let combined_sent = msgs.iter().any(|m| m["role"] == "assistant" && m["text"].as_str().unwrap_or("").contains("KIMI_QUEUE_A") && m["text"].as_str().unwrap_or("").contains("KIMI_QUEUE_B"));
        assert!(combined_sent, "多条排队消息应在同一续回合合并下发: {msgs:?}");
        let (_, s_k2) = c.get(&format!("/api/chat/steers?thread_id={tid_k}")).await;
        assert!(s_k2["active_task_id"].is_null(), "kimi 排队续回合应真正完成收束");
        let (_, s_k) = c.get(&format!("/api/chat/steers?thread_id={tid_k}")).await;
        assert_eq!(s_k["steers"].as_array().unwrap().len(), 0);
    }

    /// 撤回插话队列里的一条消息：队列少一条、已落库的用户行也跟着删掉，
    /// 且已发给 agent 的（kind=native_steer）不允许撤回。
    #[cfg(unix)]
    #[tokio::test]
    async fn steer_recall_removes_queued_item_and_its_persisted_user_row() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let script = write_steer_fake_agent(base.path());
        let bin = base.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in ["kimi", "claude", "codebuddy", "claude-agent-acp"] {
            std::fs::copy(&script, bin.join(name)).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;
        struct PathGuard(String);
        impl Drop for PathGuard { fn drop(&mut self) { std::env::set_var("PATH", &self.0); } }
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        rt.chat.as_ref().unwrap().test_acp_override.lock().unwrap().replace(vec![script.to_string_lossy().into_owned()]);

        // kimi-code 不支持并发 prompt → 插话走本地排队（kind=queue_turn），可撤回
        let proj = base.path().join("proj-recall");
        std::fs::create_dir_all(&proj).unwrap();
        let tid = start_steer_thread(&c, "kimi-code", &proj, "CASE_KIMI_SLOW").await;

        // 排两条，主回合未结束 → 都留在本地队列
        c.post("/api/chat/steer", serde_json::json!({ "thread_id": tid, "prompt": "RECALL_ME_A" })).await;
        let (status, body) = c.post("/api/chat/steer", serde_json::json!({ "thread_id": tid, "prompt": "KEEP_ME_B" })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["steers"].as_array().unwrap().len(), 2, "两条都应排队中");
        let items = body["steers"].as_array().unwrap();
        assert_eq!(items[0]["kind"], "queue_turn", "kimi 走本地排队: {body}");
        let target_id = items[0]["id"].as_str().unwrap().to_string();
        let target_message_id = items[0]["message_id"].as_i64().unwrap();

        // 撤回第一条
        let (status, recalled) = c
            .post(
                "/api/chat/steer/recall",
                serde_json::json!({ "thread_id": tid, "steer_id": target_id }),
            )
            .await;
        assert_eq!(status, 200, "{recalled}");
        let left = recalled["steers"].as_array().unwrap();
        assert_eq!(left.len(), 1, "撤回后队列应只剩一条: {recalled}");
        assert_eq!(left[0]["text"], "KEEP_ME_B", "撤回的应是指定那条: {recalled}");

        // 已落库的用户行必须跟着删：否则历史里留着"说过但没发"的话
        let (_, detail) = c.get(&format!("/api/chat/thread?id={tid}")).await;
        let msgs = detail["messages"].as_array().unwrap();
        assert!(
            !msgs.iter().any(|m| m["id"].as_i64() == Some(target_message_id)),
            "撤回后已落库的用户行必须删除: {msgs:?}"
        );
        assert!(
            !msgs.iter().any(|m| m["text"] == "RECALL_ME_A"),
            "撤回的消息不应残留在历史里: {msgs:?}"
        );
        let keep_message_id = left[0]["message_id"].as_i64().unwrap();
        assert!(rt.store.get_chat_message(target_message_id).unwrap().is_none(), "撤回目标行在库中也要删掉");
        let kept_row = rt.store.get_chat_message(keep_message_id).unwrap().expect("未撤回的那条用户行在库中保留");
        assert_eq!(kept_row.text, "KEEP_ME_B");
        assert_eq!(kept_row.timeline_seq, None, "未撤回项仍在本地排队时保持未下发（不进主历史）");

        // 撤回不存在的 steer → 409 + 稳定错误码
        let (status, missing) = c
            .post(
                "/api/chat/steer/recall",
                serde_json::json!({ "thread_id": tid, "steer_id": "no-such-steer" }),
            )
            .await;
        assert_eq!(status, 409, "{missing}");
        assert_eq!(missing["code"], "steer_not_found", "{missing}");
    }

    /// 已发给 agent 的插话（kind=native_steer）不允许撤回——撤回是撒谎。
    #[cfg(unix)]
    #[tokio::test]
    async fn steer_recall_rejects_already_sent_steer() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let script = write_steer_fake_agent(base.path());
        let bin = base.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in ["kimi", "claude", "codebuddy", "claude-agent-acp"] {
            std::fs::copy(&script, bin.join(name)).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;
        struct PathGuard(String);
        impl Drop for PathGuard { fn drop(&mut self) { std::env::set_var("PATH", &self.0); } }
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        rt.chat.as_ref().unwrap().test_acp_override.lock().unwrap().replace(vec![script.to_string_lossy().into_owned()]);

        // codebuddy 走原生 steer：插话已发给 agent
        let proj = base.path().join("proj-recall-sent");
        std::fs::create_dir_all(&proj).unwrap();
        let tid = start_steer_thread(&c, "codebuddy", &proj, "CASE_CB_SLOW").await;

        let (status, body) = c
            .post("/api/chat/steer", serde_json::json!({ "thread_id": tid, "prompt": "ALREADY_SENT" }))
            .await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["steers"][0]["kind"], "native_steer", "codebuddy 走原生 steer: {body}");
        let sent_id = body["steers"][0]["id"].as_str().unwrap().to_string();

        let (status, refused) = c
            .post(
                "/api/chat/steer/recall",
                serde_json::json!({ "thread_id": tid, "steer_id": sent_id }),
            )
            .await;
        assert_eq!(status, 409, "已发给 agent 的插话不得撤回: {refused}");
        assert_eq!(refused["code"], "steer_already_sent", "{refused}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn post_turn_metadata_tail_does_not_raise_banner_or_write_empty_rows() {
        use std::os::unix::fs::PermissionsExt;
        struct PathGuard(String);
        impl Drop for PathGuard {
            fn drop(&mut self) { std::env::set_var("PATH", &self.0); }
        }
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let proj = base.path().join("proj-meta");
        std::fs::create_dir_all(&proj).unwrap();
        let bin = base.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let py = r#"#!/usr/bin/env python3
import sys, json, threading, time

lock = threading.Lock()
def send(obj):
    with lock:
        sys.stdout.write(json.dumps(obj) + "\n")
        sys.stdout.flush()

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    m = json.loads(line)
    mid = m.get("id")
    t = m.get("method")
    p = m.get("params", {}) or {}
    if t == "initialize":
        send({"jsonrpc":"2.0","id":mid,"result":{"protocolVersion":1}})
    elif t == "session/new":
        send({"jsonrpc":"2.0","id":mid,"result":{"sessionId":"meta-sess-1"}})
    elif t == "session/load":
        send({"jsonrpc":"2.0","id":mid,"result":{}})
    elif t == "session/prompt":
        txt = "".join(b.get("text","") for b in p.get("prompt",[]) if b.get("type")=="text")
        if "REAL_POST" in txt:
            def run_real(mid=mid):
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"meta-sess-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"REAL_MAIN_REPLY"}}}})
                send({"jsonrpc":"2.0","id":mid,"result":{"stopReason":"end_turn"}})
                time.sleep(1.0)
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"meta-sess-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"REAL_POST_WORK"}}}})
            threading.Thread(target=run_real).start()
        elif "META_TAIL" in txt:
            def run_main(mid=mid):
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"meta-sess-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"META_MAIN_REPLY"}}}})
                send({"jsonrpc":"2.0","id":mid,"result":{"stopReason":"end_turn"}})
                time.sleep(0.25)
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"meta-sess-1","update":{"sessionUpdate":"usage_update","used":12345,"size":1048576}}})
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"meta-sess-1","update":{"sessionUpdate":"available_commands_update","availableCommands":[{"name":"compact"}]}}})
                send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"meta-sess-1","update":{"sessionUpdate":"session_info_update"}}})
            threading.Thread(target=run_main).start()
        else:
            send({"jsonrpc":"2.0","id":mid,"result":{"stopReason":"end_turn"}})
    elif mid is not None and t:
        send({"jsonrpc":"2.0","id":mid,"result":{}})
"#;
        let kimi = bin.join("kimi");
        std::fs::write(&kimi, py).unwrap();
        std::fs::set_permissions(&kimi, std::fs::Permissions::from_mode(0o755)).unwrap();

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;
        c.trust_dirs(&[base.path()]).await;
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        let chat = rt.chat.as_ref().unwrap().clone();
        chat.test_acp_override.lock().unwrap().replace(vec![kimi.to_string_lossy().into_owned()]);

        // 1) 负面对照：回合结束后尾随 usage_update / available_commands_update / session_info_update
        //    不得产生「后台运行中」活动，也不得落库空助手行（旧实现下此处转红）
        let (status, body) = c.post("/api/chat/new", serde_json::json!({ "source": "kimi-code", "workdir": proj.to_string_lossy(), "respect_quota": false })).await;
        assert_eq!(status, 200, "{body}");
        let tid_meta = body["thread"]["id"].as_str().unwrap().to_string();
        c.post("/api/chat/send", serde_json::json!({ "thread_id": tid_meta, "prompt": "CASE_META_TAIL" })).await;
        let mut ended = false;
        for _ in 0..60 {
            if chat.active_task_id_for(&tid_meta).is_none() {
                ended = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert!(ended, "主回合应结束");
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        chat.flush_post_turn_activities();

        let (_, act) = c.get("/api/chat/activity").await;
        let arr = act["threads"].as_array().cloned().unwrap_or_default();
        assert!(!arr.iter().any(|t| t["id"] == tid_meta), "纯元数据尾随通知不得触发后台活动横幅: {act}");
        let (_, detail) = c.get(&format!("/api/chat/thread?id={tid_meta}")).await;
        let msgs = detail["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2, "只有一条用户消息和一条主回合助手回复，不得多出空行: {msgs:?}");
        assert!(msgs.iter().all(|m| !m["text"].as_str().unwrap_or("").is_empty()));

        // 2) 正面对照：真实回合外正文输出仍然被接住并展示在横幅预览里、落库为独立行
        let (status, body) = c.post("/api/chat/new", serde_json::json!({ "source": "kimi-code", "workdir": proj.to_string_lossy(), "respect_quota": false })).await;
        assert_eq!(status, 200, "{body}");
        let tid_real = body["thread"]["id"].as_str().unwrap().to_string();
        c.post("/api/chat/send", serde_json::json!({ "thread_id": tid_real, "prompt": "CASE_REAL_POST" })).await;
        let mut found_preview = false;
        for _ in 0..50 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let (_, act) = c.get("/api/chat/activity").await;
            if let Some(list) = act["threads"].as_array() {
                if list.iter().any(|t| t["id"] == tid_real && t["preview"].as_str().unwrap_or("").contains("REAL_POST_WORK")) {
                    found_preview = true;
                    break;
                }
            }
        }
        if !found_preview {
            let (_, d0) = c.get(&format!("/api/chat/thread?id={tid_real}")).await;
            panic!("真实回合外正文仍必须被捕获并出现在 activity 预览里, messages={d0}");
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        chat.flush_post_turn_activities();
        let (_, detail_real) = c.get(&format!("/api/chat/thread?id={tid_real}")).await;
        assert!(detail_real["messages"].as_array().unwrap().iter().any(|m| m["role"] == "assistant" && m["text"].as_str().unwrap_or("").contains("REAL_POST_WORK")));
    }

    #[tokio::test]
    async fn delete_thread_hide_native_and_session_count_alignment() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let proj = base.path().join("proj-del");
        std::fs::create_dir_all(&proj).unwrap();
        let bin = base.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let k = bin.join("kimi");
            std::fs::write(&k, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&k, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;
        c.trust_dirs(&[base.path()]).await;
        struct PathGuard(String);
        impl Drop for PathGuard { fn drop(&mut self) { std::env::set_var("PATH", &self.0); } }
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));

        let mk_s = |sid: &str| crate::models::ActivitySession {
            source: "kimi-code".to_string(),
            session_id: sid.to_string(),
            workdir: proj.to_string_lossy().into_owned(),
            workdir_normalized: crate::models::normalize_path(&proj.to_string_lossy()),
            title: Some(sid.to_string()),
            title_source: "native".to_string(),
            created_at: None,
            updated_at: "2026-12-25T00:00:00+00:00".to_string(),
            additions: None,
            deletions: None,
            files_changed: None,
            source_locator: format!("/tmp/{sid}.jsonl"),
            resume_kind: "cli".to_string(),
            resume_ref: Some(sid.to_string()),
            source_missing: false,
            archived: false,
            adapter_version: 1,
            source_fingerprint: "fp".to_string(),
            last_scanned_at: "2026-12-25T00:00:00+00:00".to_string(),
            group_id: None,
        };
        rt.store.replace_source("kimi-code", &[mk_s("native-del-1"), mk_s("native-keep"), mk_s("native-keep-2")], Some("fp"), "2026-12-25T00:00:00+00:00").unwrap();

        c.post("/api/projects/add", serde_json::json!({ "path": proj.to_string_lossy() })).await;
        let proj_norm = crate::models::normalize_path(&proj.to_string_lossy());

        let mk_thread_linked = async |native_sid: &str| {
            let (status, body) = c.post("/api/chat/new", serde_json::json!({ "source": "kimi-code", "workdir": proj.to_string_lossy(), "respect_quota": false })).await;
            assert_eq!(status, 200, "{body}");
            let tid = body["thread"]["id"].as_str().unwrap().to_string();
            rt.store.set_thread_acp_session(&tid, Some(native_sid)).unwrap();
            tid
        };

        let tid1 = mk_thread_linked("native-del-1").await;
        let tid2 = mk_thread_linked("native-keep-2").await;

        // 头部 session_count 与去重列表一致：两条可见线程各占一条关联原生会话，剩 1 条未关联
        let (status, plist) = c.get("/api/projects").await;
        assert_eq!(status, 200);
        let p = plist["projects"].as_array().unwrap().iter().find(|p| p["root_path"] == proj_norm).unwrap().clone();
        assert_eq!(p["session_count"], 1, "头部原生会话数应与 exclude_linked_threads 口径对齐: {p}");

        // hide_native=true：线程删除且对应原生会话被隐藏（可在 hidden 列表找回）
        let (status, _) = c.post("/api/chat/threads/delete", serde_json::json!({ "thread_id": tid1, "hide_native": true })).await;
        assert_eq!(status, 200);
        assert!(rt.store.get_thread(&tid1).unwrap().is_none());
        let (_, vis) = c.get(&format!("/api/sessions?workdir_tree={}", proj_norm)).await;
        let vis_ids: Vec<&str> = vis["sessions"].as_array().unwrap().iter().filter_map(|s| s["session_id"].as_str()).collect();
        assert!(!vis_ids.contains(&"native-del-1"), "删除对话并 hide_native 后，原生会话不得在历史足迹中复活: {vis_ids:?}");

        let (_, hid) = c.get(&format!("/api/sessions?hidden=true&workdir_tree={}", proj_norm)).await;
        assert!(hid["sessions"].as_array().unwrap().iter().any(|s| s["session_id"] == "native-del-1"), "被同步隐藏的原生会话应可在已隐藏列表中找回");

        // 默认不传 hide_native：保持原接口行为，不隐藏原生会话
        let (status, _) = c.post("/api/chat/threads/delete", serde_json::json!({ "thread_id": tid2 })).await;
        assert_eq!(status, 200);
        let (_, hid2) = c.get(&format!("/api/sessions?hidden=true&workdir_tree={}", proj_norm)).await;
        assert!(!hid2["sessions"].as_array().unwrap().iter().any(|s| s["session_id"] == "native-keep-2"), "默认 hide_native=false 不应隐藏原生会话");
    }

    #[tokio::test]
    async fn unregistered_git_repo_and_temporary_handoff_fall_into_inbox() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let unreg_repo = base.path().join("unregistered-git");
        std::fs::create_dir_all(&unreg_repo).unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&unreg_repo)
            .status()
            .map(|s| s.success())
            .unwrap_or(false), "git init 失败");
        let handoff = tempfile::tempdir().unwrap();
        let repo_norm = crate::models::normalize_path(&unreg_repo.to_string_lossy());
        let handoff_norm = crate::models::normalize_path(&handoff.path().to_string_lossy());

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        runtime.store.replace_source(
            "kimi-code",
            &[
                proj_test_session("native-unreg-git", &repo_norm),
                proj_test_session("native-tmp-handoff", &handoff_norm),
            ],
            Some("fp-separate"),
            "2026-12-26T00:00:00+00:00",
        ).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-unreg-git", &repo_norm)).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-tmp-handoff", &handoff_norm)).unwrap();

        let client = HttpClient::new(runtime).await;

        let (status, body) = client.get("/api/projects").await;
        assert_eq!(status, 200, "{body}");
        assert!(body["projects"].as_array().unwrap().is_empty(), "未登记 git 仓与 /tmp 临时目录都不得生成项目卡: {body}");
        assert_eq!(body["inbox"]["thread_count"], 2, "两条未登记线程都应进入收件箱: {body}");
        assert!(body["hidden_projects"].as_array().unwrap().is_empty(), "未登记目录不应出现在已移除项目恢复面板");

        let (_, body) = client.get("/api/chat/threads").await;
        let by_id = |list: &[serde_json::Value], id: &str| -> serde_json::Value {
            list.iter().find(|t| t["id"] == id).unwrap().clone()
        };
        let threads = body["threads"].as_array().unwrap();
        assert!(by_id(threads, "th-unreg-git")["project_root"].is_null(), "未登记 git 仓线程归收件箱");
        assert!(by_id(threads, "th-tmp-handoff")["project_root"].is_null(), "临时 handoff 线程归收件箱");

        let (_, body) = client.get("/api/sessions").await;
        let sids: Vec<&str> = body["sessions"].as_array().unwrap().iter().filter_map(|s| s["session_id"].as_str()).collect();
        assert!(sids.contains(&"native-unreg-git") && sids.contains(&"native-tmp-handoff"), "Agent 原生会话仍完整保留在时间线: {sids:?}");
        assert!(!unreg_repo.join(".session-trail").exists(), "未登记目录不得自动写入项目记忆");
        assert!(!handoff.path().join(".session-trail").exists(), "临时目录不得自动写入项目记忆");

        // 显式登记 git 仓后，其所属线程才归属项目；/tmp handoff 仍留收件箱
        let (status, body) = client.post("/api/projects/add", serde_json::json!({ "path": repo_norm })).await;
        assert_eq!(status, 200, "{body}");
        let (_, body) = client.get("/api/projects").await;
        assert_eq!(body["projects"].as_array().unwrap().len(), 1);
        assert_eq!(body["inbox"]["thread_count"], 1, "仅剩 /tmp handoff 线程在收件箱: {body}");
        let (_, body) = client.get("/api/chat/threads").await;
        let threads = body["threads"].as_array().unwrap();
        assert_eq!(by_id(threads, "th-unreg-git")["project_root"], repo_norm);
        assert!(by_id(threads, "th-tmp-handoff")["project_root"].is_null());
    }

    #[tokio::test]
    async fn legacy_manual_zero_meta_is_hidden_from_projects_and_recovery() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let legacy_arch = base.path().join("legacy-archived");
        let legacy_hidden = base.path().join("legacy-hidden");
        let registered = base.path().join("registered");
        for dir in [&legacy_arch, &legacy_hidden, &registered] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let legacy_arch_norm = crate::models::normalize_path(&legacy_arch.to_string_lossy());
        let legacy_hidden_norm = crate::models::normalize_path(&legacy_hidden.to_string_lossy());
        let registered_norm = crate::models::normalize_path(&registered.to_string_lossy());

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        for (root, archived, hidden, manual) in [
            (&legacy_arch_norm, true, false, false),
            (&legacy_hidden_norm, false, true, false),
            (&registered_norm, false, false, true),
        ] {
            let now = crate::store::utc_now();
            runtime.store.upsert_project_meta(&crate::projects::ProjectMeta {
                root_path: root.clone(),
                name: None,
                pinned: false,
                archived,
                default_source: None,
                manual,
                hidden,
                created_at: now.clone(),
                updated_at: now,
            }).unwrap();
        }
        runtime.store.create_thread(&proj_test_thread("th-legacy-arch", &legacy_arch_norm)).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-legacy-hidden", &legacy_hidden_norm)).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-registered", &registered_norm)).unwrap();

        let client = HttpClient::new(runtime.clone()).await;

        let (status, body) = client.get("/api/projects").await;
        assert_eq!(status, 200, "{body}");
        let roots: Vec<&str> = body["projects"].as_array().unwrap().iter().filter_map(|p| p["root_path"].as_str()).collect();
        assert_eq!(roots, vec![registered_norm.as_str()], "manual=0 历史归档/隐藏行不得出现在项目列表: {roots:?}");
        assert_eq!(body["inbox"]["thread_count"], 2, "历史 manual=0 行的线程回到收件箱: {body}");
        assert!(body["hidden_projects"].as_array().unwrap().is_empty(), "manual=0 的隐藏历史行不得出现在恢复面板: {body}");

        let (_, body) = client.get("/api/chat/threads").await;
        let threads = body["threads"].as_array().unwrap();
        assert!(threads.iter().find(|t| t["id"] == "th-legacy-arch").unwrap()["project_root"].is_null());
        assert!(threads.iter().find(|t| t["id"] == "th-legacy-hidden").unwrap()["project_root"].is_null());
        assert_eq!(threads.iter().find(|t| t["id"] == "th-registered").unwrap()["project_root"], registered_norm);

        for path in [&legacy_arch_norm, &legacy_hidden_norm] {
            let (status, body) = client.post("/api/projects/update", serde_json::json!({ "root_path": path, "pinned": true })).await;
            assert_eq!(status, 404, "{body}");
            assert_eq!(body["code"], "project_not_found");
            let (status, body) = client.post("/api/projects/delete", serde_json::json!({ "root_path": path })).await;
            assert_eq!(status, 404, "{body}");
        }

        // 重新通过 /api/projects/add 登记历史行即可正常恢复
        let (status, body) = client.post("/api/projects/add", serde_json::json!({ "path": legacy_hidden_norm })).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["project"]["manual"], true);
        assert_eq!(runtime.store.get_project_meta(&legacy_hidden_norm).unwrap().unwrap().hidden, false);
        let (_, body) = client.get("/api/projects").await;
        assert!(body["projects"].as_array().unwrap().iter().any(|p| p["root_path"] == legacy_hidden_norm), "恢复后项目卡应可见");
        let (_, body) = client.get("/api/chat/threads").await;
        assert_eq!(body["threads"].as_array().unwrap().iter().find(|t| t["id"] == "th-legacy-hidden").unwrap()["project_root"], legacy_hidden_norm);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn handoff_from_timeline_registers_session_workdir_as_project() {
        use std::os::unix::fs::PermissionsExt;

        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let kimi = bin.join("kimi");
        std::fs::write(&kimi, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&kimi, std::fs::Permissions::from_mode(0o755)).unwrap();
        struct PathGuard(String);
        impl Drop for PathGuard { fn drop(&mut self) { std::env::set_var("PATH", &self.0); } }
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));

        let data = tempfile::tempdir().unwrap();
        let handoff_dir = tempfile::tempdir().unwrap();
        let handoff_norm = crate::models::normalize_path(&handoff_dir.path().to_string_lossy());
        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        runtime.store.replace_source(
            "kimi-code",
            &[proj_test_session("handoff-src", &handoff_norm)],
            Some("fpH"),
            "2026-12-26T00:00:00+00:00",
        ).unwrap();
        let client = HttpClient::new(runtime).await;
        client.trust_dirs(&[handoff_dir.path()]).await;

        let payload = serde_json::json!({
            "source_session": "kimi-code:handoff-src",
            "target_source": "kimi-code",
            "workdir": handoff_norm,
            "polish": false,
        });
        let (status, body) = client.post("/api/chat/handoff", payload.clone()).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["project_created"], true, "首次交接应自动登记项目: {body}");
        assert_eq!(body["project_root"], handoff_norm, "{body}");
        let tid = body["thread"]["id"].as_str().unwrap();

        let (_, body) = client.get("/api/projects").await;
        let roots: Vec<&str> = body["projects"].as_array().unwrap().iter().filter_map(|p| p["root_path"].as_str()).collect();
        assert_eq!(roots, vec![handoff_norm.as_str()], "交接后项目列表应出现源会话工作目录项目: {roots:?}");
        let (_, body) = client.get("/api/chat/threads").await;
        assert_eq!(body["threads"].as_array().unwrap().iter().find(|t| t["id"] == tid).unwrap()["project_root"], handoff_norm);
        assert!(handoff_dir.path().join(".session-trail/PROJECT.md").is_file(), "交接后项目记忆三件套应落在项目根");

        let (status, body) = client.post("/api/chat/handoff", payload).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["project_created"], false, "重复交接同一目录应幂等复用项目");
        let (_, body) = client.get("/api/projects").await;
        assert_eq!(body["projects"].as_array().unwrap().len(), 1, "不得重复生成项目卡");
    }

    /// CSP 守卫：index.html 里唯一那段内联脚本（首帧前解析主题/语言）必须被
    /// CSP 的 sha256 白名单放行——否则暗色用户首帧闪白、html lang 首解析不正确
    /// （该脚本自 0.2.9 起就被 'script-src self' 拦死，2026-12-27 才修）。
    ///
    /// 漂移即红：改动那段内联脚本后必须同步更新
    /// desktop/src-tauri/src/server/embed.rs 里的哈希。
    #[test]
    fn csp_whitelists_exactly_the_boot_inline_script() {
        use base64::Engine as _;
        use sha2::{Digest, Sha256};

        fn inline_scripts(html: &str) -> Vec<&str> {
            let mut out = Vec::new();
            let mut rest = html;
            while let Some(start) = rest.find("<script>") {
                let after = &rest[start + "<script>".len()..];
                let end = after.find("</script>").expect("内联 <script> 未闭合");
                out.push(&after[..end]);
                rest = &after[end + "</script>".len()..];
            }
            out
        }

        let html_path = concat!(env!("CARGO_MANIFEST_DIR"), "/ui/index.html");
        let html = std::fs::read_to_string(html_path).expect("读取 index.html");
        let scripts = inline_scripts(&html);
        assert_eq!(
            scripts.len(),
            1,
            "index.html 应恰好有 1 段内联脚本（多了会让 CSP 哈希表失效）：{scripts:?}"
        );
        let digest = Sha256::digest(scripts[0].as_bytes());
        let hash = format!(
            "sha256-{}",
            base64::engine::general_purpose::STANDARD.encode(digest)
        );

        // CSP 必须放行该哈希
        assert!(
            embed::CONTENT_SECURITY_POLICY.contains(&format!("'{hash}'")),
            "CSP 未放行首帧内联脚本 {hash}：{}",
            embed::CONTENT_SECURITY_POLICY
        );
    }

    /// favicon：桌面应用图标（深绿徽标）走独立路由，浏览器不再自动请求 /favicon.ico。
    #[tokio::test]
    async fn favicon_route_serves_the_app_icon_png() {
        let response = embed::favicon_png().await;
        assert_eq!(response.status(), 200);
        assert_eq!(
            response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok()),
            Some("image/png")
        );
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("读取 favicon 响应体");
        let expected =
            std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/favicon.png"))
                .expect("读取 ui/favicon.png");
        assert_eq!(bytes.as_ref(), expected.as_slice(), "favicon 内容须与静态资产一致");
        assert!(expected.starts_with(b"\x89PNG"), "favicon 必须是合法 PNG");
    }

    /// P1-2：斜杠命令端点只返回 agent 自己广播过的条目；没广播过就是空数组。
    #[tokio::test]
    async fn chat_commands_endpoint_returns_only_agent_advertised_commands() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let runtime = Arc::new(
            Runtime::start(home.path(), data.path(), false, false, true).expect("start runtime"),
        );
        let workdir = work.path().to_string_lossy().to_string();
        runtime.store.create_thread(&proj_test_thread("th-cmd", &workdir)).unwrap();
        runtime.store.create_thread(&proj_test_thread("th-quiet", &workdir)).unwrap();
        {
            let chat = runtime.chat.as_ref().expect("chat manager");
            chat.record_available_commands(
                "th-cmd",
                &serde_json::json!({
                    "sessionUpdate": "available_commands_update",
                    "availableCommands": [
                        {"name": "compact", "description": "Compact the conversation context"},
                        {"name": "usage"}
                    ]
                }),
            );
        }

        let client = HttpClient::new(runtime).await;
        let (status, body) = client.get("/api/chat/commands?thread_id=th-cmd").await;
        assert_eq!(status, 200, "{body}");
        let commands = body["commands"].as_array().unwrap();
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0]["name"], "compact");
        assert_eq!(commands[0]["description"], "Compact the conversation context");
        assert_eq!(commands[1]["name"], "usage");
        assert!(
            commands[1]["description"].is_null(),
            "没描述就缺省字段，不编内容：{commands:?}"
        );

        // agent 没广播过的线程：空数组（不是 null，也不臆造命令）
        let (status, body) = client.get("/api/chat/commands?thread_id=th-quiet").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            body["commands"].as_array().unwrap().len(),
            0,
            "agent 未广播命令时必须是空数组：{body}"
        );

        // 缺 thread_id → 400
        let (status, _) = client.get("/api/chat/commands").await;
        assert_eq!(status, 400);
    }

    /// P1-3 置顶端点：置顶/取消置顶可回读；不存在的线程报 thread_not_found。
    #[tokio::test]
    async fn thread_pin_endpoint_toggles_pinned_flag() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        runtime
            .store
            .create_thread(&proj_test_thread("th-pin", "/tmp/proj-pin"))
            .unwrap();
        let client = HttpClient::new(runtime).await;

        let (status, body) = client.get("/api/chat/threads").await;
        assert_eq!(status, 200);
        assert_eq!(body["threads"][0]["pinned"], false, "新线程默认不置顶");
        assert!(body["threads"][0]["emoji"].is_null(), "新线程默认无 emoji");

        let (status, body) = client
            .post(
                "/api/chat/threads/pin",
                serde_json::json!({ "thread_id": "th-pin", "pinned": true }),
            )
            .await;
        assert_eq!(status, 200, "{body}");
        let (_, body) = client.get("/api/chat/threads").await;
        assert_eq!(body["threads"][0]["pinned"], true, "置顶后应回读为 true");

        let (status, body) = client
            .post(
                "/api/chat/threads/pin",
                serde_json::json!({ "thread_id": "th-pin", "pinned": false }),
            )
            .await;
        assert_eq!(status, 200, "{body}");
        let (_, body) = client.get("/api/chat/threads").await;
        assert_eq!(body["threads"][0]["pinned"], false, "取消置顶后应回读为 false");

        // 不存在的线程 → thread_not_found
        let (status, body) = client
            .post(
                "/api/chat/threads/pin",
                serde_json::json!({ "thread_id": "nope", "pinned": true }),
            )
            .await;
        assert_eq!(status, 409, "{body}");
        assert_eq!(body["code"], "thread_not_found");
    }

    /// P1-3 emoji 端点：合法值落库回读；超长/控制字符被拒；空串清除。
    #[tokio::test]
    async fn thread_emoji_endpoint_validates_length_and_stores() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        runtime
            .store
            .create_thread(&proj_test_thread("th-emoji", "/tmp/proj-emoji"))
            .unwrap();
        let client = HttpClient::new(runtime).await;

        let (status, body) = client
            .post(
                "/api/chat/threads/emoji",
                serde_json::json!({ "thread_id": "th-emoji", "emoji": "🔥" }),
            )
            .await;
        assert_eq!(status, 200, "{body}");
        let (_, body) = client.get("/api/chat/threads").await;
        assert_eq!(body["threads"][0]["emoji"], "🔥", "emoji 应落库并回读");

        // 超长（>4 字符）→ 400
        let (status, body) = client
            .post(
                "/api/chat/threads/emoji",
                serde_json::json!({ "thread_id": "th-emoji", "emoji": "🔥🔥🔥🔥🔥" }),
            )
            .await;
        assert_eq!(status, 400, "{body}");

        // 含控制字符 → 400
        let (status, body) = client
            .post(
                "/api/chat/threads/emoji",
                serde_json::json!({ "thread_id": "th-emoji", "emoji": "a\u{0007}b" }),
            )
            .await;
        assert_eq!(status, 400, "{body}");

        // 被拒的值不得落库
        let (_, body) = client.get("/api/chat/threads").await;
        assert_eq!(body["threads"][0]["emoji"], "🔥", "被拒的 emoji 不得写库");

        // 空串 = 清除
        let (status, body) = client
            .post(
                "/api/chat/threads/emoji",
                serde_json::json!({ "thread_id": "th-emoji", "emoji": "" }),
            )
            .await;
        assert_eq!(status, 200, "{body}");
        let (_, body) = client.get("/api/chat/threads").await;
        assert!(body["threads"][0]["emoji"].is_null(), "空串应清除 emoji");
    }

    /// P1-3 分页：total / has_more / 切片与排序；project 过滤生效。
    #[tokio::test]
    async fn chat_threads_page_returns_total_and_has_more() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        for i in 0..7 {
            runtime
                .store
                .create_thread(&proj_test_thread_at(
                    &format!("th-p{i}"),
                    "/tmp/proj-page",
                    &format!("2026-12-24T00:00:0{i}+00:00"),
                ))
                .unwrap();
        }
        let client = HttpClient::new(runtime).await;

        let (status, body) = client.get("/api/chat/threads?limit=3").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["total"], 7);
        assert_eq!(body["has_more"], true);
        let page = body["threads"].as_array().unwrap();
        assert_eq!(page.len(), 3);
        assert_eq!(page[0]["id"], "th-p6", "分页内仍按最近活动排序");
        assert_eq!(page[2]["id"], "th-p4");

        let (status, body) = client.get("/api/chat/threads?limit=3&offset=3").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["total"], 7);
        assert_eq!(body["has_more"], true);
        assert_eq!(body["threads"][0]["id"], "th-p3");

        let (status, body) = client.get("/api/chat/threads?limit=3&offset=6").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["has_more"], false, "末页后没有更多");
        assert_eq!(body["threads"].as_array().unwrap().len(), 1);
        assert_eq!(body["threads"][0]["id"], "th-p0");

        // offset 越界 → 空页但 total 仍为真实总数
        let (status, body) = client.get("/api/chat/threads?limit=3&offset=99").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["threads"].as_array().unwrap().len(), 0);
        assert_eq!(body["total"], 7);

        // project 过滤：未登记项目的对话归收件箱（project=none）
        let (status, body) = client.get("/api/chat/threads?project=none&limit=3").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["total"], 7, "未登记项目的线程全在收件箱");
        // 不存在的项目 → 空
        let (status, body) = client.get("/api/chat/threads?project=/tmp/not-a-project").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["total"], 0);
        assert_eq!(body["threads"].as_array().unwrap().len(), 0);
    }

    /// P1-3 回归：不带参数时线程列表仍是全量（老契约不破），且每条仍带 project_root。
    #[tokio::test]
    async fn chat_threads_without_params_keeps_legacy_full_list() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        for i in 0..7 {
            runtime
                .store
                .create_thread(&proj_test_thread_at(
                    &format!("th-l{i}"),
                    "/tmp/proj-legacy",
                    &format!("2026-12-24T00:00:0{i}+00:00"),
                ))
                .unwrap();
        }
        let client = HttpClient::new(runtime).await;

        let (status, body) = client.get("/api/chat/threads").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            body["threads"].as_array().unwrap().len(),
            7,
            "不带参数必须是全量列表（左栏与搜索依赖）"
        );
        assert_eq!(body["total"], 7);
        assert_eq!(body["has_more"], false);
        assert!(
            body["threads"][0]["project_root"].is_null(),
            "project_root 字段仍须存在：{body}"
        );
    }

    #[tokio::test]
    async fn conversations_api_dedupes_and_hides_renames_atomically() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let repo = home.path().join("repo");
        let repo2 = home.path().join("repo2");
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        std::fs::create_dir_all(&repo2).unwrap();
        let repo_s = repo.to_string_lossy().to_string();
        let th: crate::models::ChatThread = serde_json::from_value(serde_json::json!({
            "id":"t-linked","source":"kimi-code","title":"（系统说明：以下是本机…","workdir":format!("{}/sub", repo_s),
            "created_at":"2026-01-01T00:00:00+00:00","updated_at":"2026-01-01T00:00:00+00:00","acp_session_id":"n1"
        })).unwrap();
        rt.store.create_thread(&th).unwrap();
        let mut s1 = proj_test_session("n1", &format!("{}/sub", repo_s));
        s1.title = Some("正常原生标题".into());
        let s2 = proj_test_session("n2", &format!("{}/only-native", repo_s));
        let s3 = proj_test_session("n3", &repo2.to_string_lossy());
        rt.store.replace_source("kimi-code", &[s1, s2, s3], Some("fp"), "2026-01-03T00:00:00+00:00").unwrap();
        let c = HttpClient::new(rt.clone()).await;
        let (st, _) = c.post("/api/projects/add", serde_json::json!({"path": repo_s})).await;
        assert_eq!(st, 200);

        let (st, body) = c.get(&format!("/api/conversations?project={}", enc(&repo_s))).await;
        assert_eq!(st, 200, "{body}");
        let items = body["items"].as_array().unwrap();
        assert_eq!(items.iter().filter(|i| i["thread_id"].as_str() == Some("t-linked")).count(), 1, "{body}");
        let linked = items.iter().find(|i| i["thread_id"].as_str() == Some("t-linked")).unwrap();
        assert_eq!(linked["native_session_id"].as_str(), Some("n1"));
        assert_eq!(linked["origin"].as_str(), Some("app"));
        assert_eq!(linked["title"].as_str(), Some("正常原生标题"));
        assert!(!items.iter().any(|i| i["native_session_id"].as_str() == Some("n1") && i["thread_id"].is_null()));
        let (_, native_only) = c.get(&format!("/api/conversations?project={}&origin=native", enc(&repo_s))).await;
        assert!(native_only["items"].as_array().unwrap().iter().all(|i| i["thread_id"].is_null()));

        let (st, _) = c.post("/api/conversations/hide", serde_json::json!({"key":"thread:t-linked","hidden":true})).await;
        assert_eq!(st, 200);
        let (_, visible) = c.get(&format!("/api/conversations?project={}", enc(&repo_s))).await;
        assert!(!visible["items"].as_array().unwrap().iter().any(|i| i["key"] == "thread:t-linked"));
        let (_, hid) = c.get("/api/conversations?hidden=true").await;
        let hid_items = hid["items"].as_array().unwrap();
        let found = hid_items.iter().find(|i| i["key"] == "thread:t-linked").unwrap();
        assert_eq!(found["native_session_id"].as_str(), Some("n1"));

        // 恢复后模拟旧库单边隐藏（只隐藏 thread，native 仍可见）：统一列表也不能“复活”
        c.post("/api/conversations/hide", serde_json::json!({"key":"thread:t-linked","hidden":false})).await;
        let (st, _) = c.post("/api/chat/threads/hide", serde_json::json!({"thread_id":"t-linked","hidden":true})).await;
        assert_eq!(st, 200);
        let (_, vis2) = c.get(&format!("/api/conversations?project={}", enc(&repo_s))).await;
        assert!(!vis2["items"].as_array().unwrap().iter().any(|i| i["key"] == "thread:t-linked"), "单边隐藏不得复活: {vis2}");
        let (_, hid2) = c.get("/api/conversations?hidden=true").await;
        assert!(hid2["items"].as_array().unwrap().iter().any(|i| i["key"] == "thread:t-linked"));
        c.post("/api/conversations/hide", serde_json::json!({"key":"thread:t-linked","hidden":false})).await;
        assert!(rt.store.list_sessions(&crate::models::SessionFilter { hidden: Some(false), limit: 100, ..Default::default() }).unwrap().iter().any(|s| s.session_id == "n1"));

        let (st, _) = c.post("/api/conversations/rename", serde_json::json!({"key":"thread:t-linked","title":"统一新名"})).await;
        assert_eq!(st, 200);
        assert_eq!(rt.store.get_thread("t-linked").unwrap().unwrap().title, "统一新名");
        assert_eq!(rt.store.get_session("kimi-code", "n1").unwrap().unwrap().title.as_deref(), Some("统一新名"));
        let (st, _) = c.post("/api/conversations/rename", serde_json::json!({"key":"thread:t-linked","title":""})).await;
        assert_eq!(st, 400);
        let (st, _) = c.post("/api/conversations/rename", serde_json::json!({"key":"thread:missing","title":"x"})).await;
        assert_eq!(st, 409);
        assert_eq!(body_of_code(&c, "POST", "/api/conversations/rename", serde_json::json!({"key":"thread:missing","title":"x"})).await, "conversation_not_found");

        // native-only 键与 workdir 边界、分页 total
        c.post("/api/conversations/rename", serde_json::json!({"key":"native:kimi-code:n2","title":"原生改名"})).await;
        assert_eq!(rt.store.get_session("kimi-code", "n2").unwrap().unwrap().title.as_deref(), Some("原生改名"));
        let (_, bound) = c.get(&format!("/api/conversations?workdir={}", enc(&repo_s))).await;
        assert!(bound["items"].as_array().unwrap().iter().all(|i| i["workdir"].as_str().unwrap() != repo2.to_string_lossy()));
        let (_, page1) = c.get("/api/conversations?limit=1").await;
        assert_eq!(page1["items"].as_array().unwrap().len(), 1);
        assert!(page1["total"].as_i64().unwrap() > 1 && page1["has_more"].as_bool().unwrap());
    }

    async fn body_of_code(c: &HttpClient, method: &str, path: &str, body: serde_json::Value) -> String {
        let raw = c.raw(method, path, Some(&body.to_string()), true, true).await;
        let (_, value) = HttpClient::parse(&raw);
        value["code"].as_str().unwrap_or("").to_string()
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn worktree_external_parent_is_created_safely() {
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let run_git = |args: &[&str]| {
            let out = std::process::Command::new("git").arg("-C").arg(&repo).args(args).env("GIT_TERMINAL_PROMPT","0").output().unwrap();
            assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
        };
        run_git(&["init", "-b", "main"]);
        run_git(&["config", "user.email", "test@example.com"]);
        run_git(&["config", "user.name", "Test"]);
        std::fs::write(repo.join("README.md"), "x").unwrap();
        run_git(&["add", "README.md"]);
        run_git(&["commit", "-m", "init"]);
        run_git(&["branch", "feat-dup"]);
        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt).await;
        let repo_norm = crate::models::normalize_path(&repo.to_string_lossy());
        let (st, _) = c.post("/api/projects/add", serde_json::json!({"path": repo_norm})).await;
        assert_eq!(st, 200);

        let target = base.path().join(".worktrees/repo/feat-ext");
        let parent = target.parent().unwrap().to_path_buf();
        assert!(!parent.exists());
        let (st, body) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode":"new", "branch":"feat/ext", "path":target.to_string_lossy(), "base_ref":"main"
        })).await;
        assert_eq!(st, 200, "{body}");
        assert!(parent.is_dir() && target.join(".git").is_file());
        let exclude = std::fs::read_to_string(repo.join(".git/info/exclude")).unwrap();
        assert!(!exclude.lines().any(|l| l.trim() == "/.worktree/"), "外部 worktree 不应写入主仓 exclude");
        let list = std::process::Command::new("git").args(["-C", &repo_norm, "worktree", "list", "--porcelain"]).output().unwrap();
        assert!(String::from_utf8_lossy(&list.stdout).contains(&crate::models::normalize_path(&target.to_string_lossy())));

        let fail_target = base.path().join(".worktrees/rollback-parent/child");
        let fail_parent = fail_target.parent().unwrap().to_path_buf();
        let (st, _) = c.post("/api/projects/worktree/add", serde_json::json!({
            "root_path": repo_norm, "mode":"new", "branch":"feat-dup", "path":fail_target.to_string_lossy(), "base_ref":"main"
        })).await;
        assert_eq!(st, 409, "已存在分支应 git 失败");
        assert!(!fail_parent.exists(), "本次新建的空父目录应在失败后回滚");
        assert!(parent.is_dir(), "之前成功存在的父目录不能被误删");
    }

    #[tokio::test]
    async fn steer_segment_http_thread_exposes_mode() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let th: crate::models::ChatThread = serde_json::from_value(serde_json::json!({
            "id":"steer-http-t","source":"codebuddy","title":"CB","workdir":"/tmp",
            "created_at":"t","updated_at":"t"
        })).unwrap();
        rt.store.create_thread(&th).unwrap();
        let c = HttpClient::new(rt).await;
        let (st, body) = c.get("/api/chat/thread?id=steer-http-t").await;
        assert_eq!(st, 200, "{body}");
        assert_eq!(body["steer_mode"].as_str(), Some("native_steer"), "{body}");
        let (_, caps) = c.get("/api/chat/capabilities").await;
        let found = caps["agents"].as_array().unwrap().iter().any(|a| a["source"] == "codebuddy" && a["steer_mode"] == "native_steer");
        assert!(found || caps["agents"].as_array().unwrap().is_empty(), "capabilities steer_mode: {caps}");
    }

    #[tokio::test]
    async fn unread_attention_http_read_and_reasons() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let th: crate::models::ChatThread = serde_json::from_value(serde_json::json!({
            "id":"ua-http-1","source":"kimi-code","title":"未读一","workdir":"/ua","created_at":"t","updated_at":"t"
        })).unwrap();
        rt.store.create_thread(&th).unwrap();
        rt.store.append_chat_message("ua-http-1", "assistant", "新结论", "t1", None, "", None).unwrap();
        let nat = proj_test_session("native-unread-free", "/ua");
        rt.store.replace_source("kimi-code", &[nat], Some("fp"), "t").unwrap();
        let c = HttpClient::new(rt.clone()).await;
        let (_, before) = c.get("/api/conversations?limit=50").await;
        let item = before["items"].as_array().unwrap().iter().find(|i| i["key"] == "thread:ua-http-1").unwrap();
        assert_eq!(item["unread"].as_bool(), Some(true));
        let reasons = item["attention_reasons"].as_array().unwrap();
        assert!(reasons.iter().any(|r| r == "unread"));
        assert_eq!(before["items"].as_array().unwrap().iter().find(|i| i["key"] == "native:kimi-code:native-unread-free").unwrap()["unread"].as_bool(), Some(false));

        let (st, read_body) = c.post("/api/chat/threads/read", serde_json::json!({"thread_id":"ua-http-1"})).await;
        assert_eq!(st, 200, "{read_body}");
        assert_eq!(read_body["unread"].as_bool(), Some(false));
        let (_, after) = c.get("/api/conversations?limit=50").await;
        assert_eq!(after["items"].as_array().unwrap().iter().find(|i| i["key"] == "thread:ua-http-1").unwrap()["unread"].as_bool(), Some(false));

        rt.store.set_thread_turn_outcome("ua-http-1", "failed").unwrap();
        rt.store.append_chat_message("ua-http-1", "assistant", "失败说明", "t2", None, "", None).unwrap();
        rt.store.create_approval("ap-unread-1", "ua-http-1", "bash", "execute", "[]", "{}").unwrap();
        let (_, with_attn) = c.get("/api/conversations?attention=true").await;
        let got = with_attn["items"].as_array().unwrap().iter().find(|i| i["key"] == "thread:ua-http-1").unwrap();
        let rs: Vec<&str> = got["attention_reasons"].as_array().unwrap().iter().filter_map(|r| r.as_str()).collect();
        assert!(rs.contains(&"approval") && rs.contains(&"failed") && rs.contains(&"unread"), "{rs:?}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn handoff_trust_gates_source_memory_root() {
        use std::os::unix::fs::PermissionsExt;
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let kimi = bin.join("kimi");
        std::fs::write(&kimi, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&kimi, std::fs::Permissions::from_mode(0o755)).unwrap();
        struct PathGuard(String);
        impl Drop for PathGuard { fn drop(&mut self) { std::env::set_var("PATH", &self.0); } }
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));

        let data = tempfile::tempdir().unwrap();
        let src_root = tempfile::tempdir().unwrap();
        let src_sub = src_root.path().join("sub");
        std::fs::create_dir_all(&src_sub).unwrap();
        let target = tempfile::tempdir().unwrap();
        let target_str = target.path().to_string_lossy().into_owned();
        let src_sub_str = src_sub.to_string_lossy().into_owned();
        let src_root_str = src_root.path().to_string_lossy().into_owned();

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        rt.chat.as_ref().unwrap().test_acp_override.lock().unwrap().replace(vec![kimi.to_string_lossy().into_owned()]);
        rt.store.create_thread(&proj_test_thread("tid-src-mem", &src_sub_str)).unwrap();
        let c = HttpClient::new(rt.clone()).await;
        let (st, b) = c.post("/api/projects/add", serde_json::json!({ "path": src_root_str })).await;
        assert_eq!(st, 200, "{b}");
        c.trust_dirs(&[target.path()]).await;

        let (st, body) = c.post("/api/chat/handoff", serde_json::json!({
            "source_session": "__thread__:tid-src-mem", "target_source": "kimi-code", "workdir": target_str, "polish": false
        })).await;
        assert_eq!((st, body["code"].as_str().unwrap_or("")), (409, "directory_untrusted"), "未信任源项目根必须 409 拒绝: {st} {body}");
        assert!(!src_root.path().join(".session-trail").exists(), "未信任源项目根绝不写 .session-trail");

        let (st, body) = c.post("/api/chat/handoff", serde_json::json!({
            "source_session": "__thread__:tid-src-mem", "target_source": "kimi-code", "workdir": target_str, "polish": false, "trust_dir": true
        })).await;
        assert_ne!(body["code"].as_str().unwrap_or(""), "directory_untrusted", "确认信任重试后应过门禁: {st} {body}");
        assert!(src_root.path().join(".session-trail").exists(), "授权后源记忆根可建三件套");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn concurrent_prompt_steer_placed_before_its_answer() {
        use std::os::unix::fs::PermissionsExt;
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let bin = base.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = base.path().join("fake_claude");
        let py = r#"#!/usr/bin/env python3
import json, sys, threading, time
lock = threading.Lock()
def send(o):
    with lock:
        sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()
def chunk(txt):
    send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":txt}}}})
def work(rid, p):
    txt = "".join(b.get("text","") for b in p.get("prompt",[]) if b.get("type")=="text")
    if "SLOW_MAIN" in txt:
        chunk("MAIN_FIRST")
        time.sleep(1.3)
        chunk("MAIN_TAIL")
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
    elif "CONC_STEER" in txt:
        time.sleep(0.15)
        chunk("CONC_REPLY")
        time.sleep(0.9)
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
    else:
        send({"jsonrpc":"2.0","id":rid,"result":{"stopReason":"end_turn"}})
for line in sys.stdin:
    line = line.strip()
    if not line: continue
    m = json.loads(line); meth = m.get("method"); rid = m.get("id")
    if meth == "initialize": send({"jsonrpc":"2.0","id":rid,"result":{"protocolVersion":1}})
    elif meth == "session/new": send({"jsonrpc":"2.0","id":rid,"result":{"sessionId":"s1"}})
    elif meth == "session/load": send({"jsonrpc":"2.0","id":rid,"result":{}})
    elif meth == "session/prompt": threading.Thread(target=work, args=(rid, m.get("params",{})), daemon=True).start()
    elif rid is not None: send({"jsonrpc":"2.0","id":rid,"result":{}})
"#;
        std::fs::write(&script, py).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let claude = bin.join("claude");
        std::fs::copy(&script, &claude).unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, true, true).unwrap());
        let c = HttpClient::new(rt.clone()).await;
        struct PathGuard(String);
        impl Drop for PathGuard { fn drop(&mut self) { std::env::set_var("PATH", &self.0); } }
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        rt.chat.as_ref().unwrap().test_acp_override.lock().unwrap().replace(vec![claude.to_string_lossy().into_owned()]);

        let proj = base.path().join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        let tid = start_steer_thread(&c, "claude-code", &proj, "SLOW_MAIN").await;
        assert!(thread_has_assistant_text(&c, &tid, "MAIN_FIRST").await.is_some(), "主回合先吐 A1");
        let (st, _) = c.post("/api/chat/steer", serde_json::json!({"thread_id": tid, "prompt": "CONC_STEER"})).await;
        assert_eq!(st, 200);
        assert!(thread_has_assistant_text(&c, &tid, "CONC_REPLY").await.is_some(), "并发插话回答先落库");
        tokio::time::sleep(std::time::Duration::from_millis(1600)).await;
        let (_, detail) = c.get(&format!("/api/chat/thread?id={tid}")).await;
        let msgs = detail["messages"].as_array().cloned().unwrap_or_default();
        let user_pos = msgs.iter().position(|m| m["role"] == "user" && m["text"].as_str() == Some("CONC_STEER")).expect("插话用户行在主历史");
        let reply_pos = msgs.iter().position(|m| m["role"] == "assistant" && (m["text"].as_str().unwrap_or("").contains("CONC_REPLY") || m["blocks"].to_string().contains("CONC_REPLY"))).expect("CONC_REPLY 助手段");
        assert_eq!(msgs.iter().filter(|m| m["role"] == "user" && m["text"].as_str() == Some("CONC_STEER")).count(), 1, "插话用户行唯一");
        assert!(user_pos < reply_pos, "因果顺序必须 插话(seq {:?}) 在回复(seq {:?}) 之前: {msgs:?}", msgs[user_pos]["timeline_seq"], msgs[reply_pos]["timeline_seq"]);
    }

    #[tokio::test]
    async fn git_log_endpoint_topology_refs_all_and_paging() {
        fn run_git(dir: &std::path::Path, extra: &[&str]) {
            let out = std::process::Command::new("git")
                .current_dir(dir)
                .env("GIT_TERMINAL_PROMPT", "0")
                .args(["-c", "commit.gpgsign=false", "-c", "user.name=T", "-c", "user.email=t@t"])
                .args(extra)
                .output()
                .expect("run git");
            assert!(out.status.success(), "git {:?} failed: {}", extra, String::from_utf8_lossy(&out.stderr));
        }
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let rp = repo.path();
        run_git(rp, &["init"]);
        run_git(rp, &["checkout", "-B", "main"]);
        std::fs::write(rp.join("f.txt"), "one\n").unwrap();
        run_git(rp, &["add", "f.txt"]);
        run_git(rp, &["commit", "-m", "init commit"]);
        run_git(rp, &["tag", "v-test"]);

        run_git(rp, &["checkout", "-b", "side"]);
        std::fs::write(rp.join("side.txt"), "side\n").unwrap();
        run_git(rp, &["add", "side.txt"]);
        run_git(rp, &["commit", "-m", "side-only-change"]);
        run_git(rp, &["checkout", "main"]);

        run_git(rp, &["checkout", "-b", "m-topic"]);
        std::fs::write(rp.join("topic.txt"), "topic\n").unwrap();
        run_git(rp, &["add", "topic.txt"]);
        run_git(rp, &["commit", "-m", "topic-commit"]);
        run_git(rp, &["checkout", "main"]);
        run_git(rp, &["merge", "--no-ff", "m-topic", "-m", "merge topic"]);

        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, false, false).unwrap());
        let c = HttpClient::new(rt).await;
        let pstr = rp.to_string_lossy().into_owned();

        let (st, body) = c.get(&format!("/api/git/log?path={}&limit=50", enc(&pstr))).await;
        assert_eq!(st, 200, "{body}");
        assert_eq!(body["not_repo"], false, "{body}");
        assert_eq!(body["branch"], "main");
        let commits = body["commits"].as_array().cloned().unwrap_or_default();
        assert!(commits.len() >= 3, "{commits:?}");
        let subjects: Vec<&str> = commits.iter().filter_map(|m| m["subject"].as_str()).collect();
        assert!(subjects.contains(&"merge topic"), "{subjects:?}");
        assert!(subjects.contains(&"topic-commit"));
        assert!(!subjects.contains(&"side-only-change"), "默认不含未合并 side 分支提交: {subjects:?}");
        assert!(commits.iter().any(|m| m["subject"] == "merge topic" && m["parents"].as_array().unwrap().len() == 2), "merge 应有 2 个父提交: {commits:?}");
        assert!(commits.iter().any(|m| m["subject"] == "init commit" && m["refs"].as_array().unwrap().iter().any(|r| r["kind"] == "tag" && r["label"] == "v-test")), "tag 装饰应在 init 上: {commits:?}");
        // 拓扑序：返回窗口内的父提交下标一定大于子提交下标
        let idx_of: std::collections::HashMap<&str, usize> = commits.iter().enumerate().filter_map(|(i, m)| m["hash"].as_str().map(|h| (h, i))).collect();
        for (i, m) in commits.iter().enumerate() {
            for p in m["parents"].as_array().unwrap() {
                if let Some(pi) = p.as_str().and_then(|ps| idx_of.get(ps)) {
                    assert!(*pi > i, "parent must appear after child in topo order");
                }
            }
        }

        let (_, all_body) = c.get(&format!("/api/git/log?path={}&all=1&limit=50", enc(&pstr))).await;
        let all_subs: Vec<&str> = all_body["commits"].as_array().unwrap().iter().filter_map(|m| m["subject"].as_str()).collect();
        assert!(all_subs.contains(&"side-only-change"), "all=1 应包含全部分支: {all_subs:?}");

        let (_, p1) = c.get(&format!("/api/git/log?path={}&limit=2&offset=0", enc(&pstr))).await;
        assert_eq!(p1["commits"].as_array().unwrap().len(), 2);
        assert_eq!(p1["has_more"], true);
        let (_, p2) = c.get(&format!("/api/git/log?path={}&limit=2&offset=2", enc(&pstr))).await;
        let ids1: Vec<&str> = p1["commits"].as_array().unwrap().iter().filter_map(|m| m["hash"].as_str()).collect();
        for m in p2["commits"].as_array().unwrap() {
            assert!(!ids1.contains(&m["hash"].as_str().unwrap()), "分页不应重复");
        }

        let non_repo = tempfile::tempdir().unwrap();
        let (st_nr, b_nr) = c.get(&format!("/api/git/log?path={}", enc(&non_repo.path().to_string_lossy()))).await;
        assert_eq!(st_nr, 200, "{b_nr}");
        assert_eq!(b_nr["not_repo"], true);
        let (st_bad, _) = c.get("/api/git/log?path=/nonexistent-dir-xyz-98765").await;
        assert_eq!(st_bad, 400);
    }

    #[tokio::test]
    async fn window_control_headless_safe_and_validates_action() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let rt = Arc::new(Runtime::start(home.path(), data.path(), false, false, false).unwrap());
        let c = HttpClient::new(rt).await;
        let (st, body) = c.get("/api/window/state").await;
        assert_eq!(st, 200, "{body}");
        assert_eq!(body["available"], false);
        assert_eq!(body["maximized"], false);
        let (st, _) = c.post("/api/window/control", serde_json::json!({"action":"bogus"})).await;
        assert_eq!(st, 400, "非法窗口动作返回 400");
        let (st, body) = c.post("/api/window/control", serde_json::json!({"action":"minimize"})).await;
        assert_eq!(st, 409, "无原生窗口（headless）返回 409 而不 panic: {body}");
        assert_eq!(body["code"], "window_unavailable");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn directory_trust_gate_blocks_side_effects_and_revokes() {
        use std::os::unix::fs::PermissionsExt;
        let _guard = crate::chat::manager::e2e_tests::E2E_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let kimi = bin.join("kimi");
        std::fs::write(&kimi, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&kimi, std::fs::Permissions::from_mode(0o755)).unwrap();
        struct PathGuard(String);
        impl Drop for PathGuard { fn drop(&mut self) { std::env::set_var("PATH", &self.0); } }
        let _pg = PathGuard(std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));

        let data = tempfile::tempdir().unwrap();
        let work_root = tempfile::tempdir().unwrap();
        let repo_a = work_root.path().join("repo-a");
        let repo_b = work_root.path().join("parent/repo-b");
        let repo_c = work_root.path().join("parent/repo-c");
        std::fs::create_dir_all(&repo_a).unwrap();
        std::fs::create_dir_all(&repo_b).unwrap();
        std::fs::create_dir_all(&repo_c).unwrap();

        let runtime = Arc::new(Runtime::start(home.path(), data.path(), false, false, true).unwrap());
        let store = runtime.store.clone();
        let client = HttpClient::new(runtime).await;
        let a_str = repo_a.to_string_lossy().into_owned();

        // 1. chat/new 未信任 409 且零副作用（不建 thread、不写 .session-trail）
        let before = store.list_threads(100).unwrap().len();
        let (st, body) = client.post("/api/chat/new", serde_json::json!({"source":"kimi-code","workdir":a_str})).await;
        assert_eq!(st, 409, "{body}");
        assert_eq!(body["code"], "directory_untrusted", "{body}");
        assert_eq!(body["error"], "directory_untrusted", "{body}");
        assert!(body["parent"].as_str().unwrap_or("").ends_with(work_root.path().file_name().unwrap().to_str().unwrap()));
        assert_eq!(store.list_threads(100).unwrap().len(), before);
        assert!(!repo_a.join(".session-trail").exists());

        // 2. handoff 显式与缺省 workdir、overlay 均未信任先 409（早于目标 executable 检查）
        store.create_thread(&proj_test_thread("tid-untrusted", &a_str)).unwrap();
        let (st, b1) = client.post("/api/chat/handoff", serde_json::json!({
            "source_session": "kimi-code:s1", "target_source": "kimi-code", "workdir": a_str
        })).await;
        assert_eq!((st, b1["code"].as_str().unwrap_or("")), (409, "directory_untrusted"), "{b1}");
        let (st, b2) = client.post("/api/chat/handoff", serde_json::json!({
            "source_session": "__thread__:tid-untrusted", "target_source": "nonexistent-target-xyz"
        })).await;
        assert_eq!((st, b2["code"].as_str().unwrap_or("")), (409, "directory_untrusted"), "{b2}");
        let (st, b3) = client.post("/api/chat/overlay", serde_json::json!({
            "target_source": "kimi-code", "workdir": a_str, "layers": []
        })).await;
        assert_eq!((st, b3["code"].as_str().unwrap_or("")), (409, "directory_untrusted"), "{b3}");
        assert_eq!(store.list_threads(100).unwrap().len(), before + 1);
        assert!(!repo_a.join(".session-trail").exists());

        // 3. trust_dir + trust_parent 持久化父目录，兄弟目录随之放行
        let b_str = repo_b.to_string_lossy().into_owned();
        let parent_str = repo_b.parent().unwrap().to_string_lossy().into_owned();
        let (st, body) = client.post("/api/chat/new", serde_json::json!({
            "source": "kimi-code", "workdir": b_str, "trust_dir": true, "trust_parent": true
        })).await;
        assert_eq!(st, 200, "{body}");
        let (_, settings) = client.get("/api/settings").await;
        assert_eq!(settings["trusted_dirs"], serde_json::json!([parent_str]));
        assert!(data.path().join("settings.json").is_file());
        let c_str = repo_c.to_string_lossy().into_owned();
        let (st, _) = client.post("/api/chat/new", serde_json::json!({"source":"kimi-code","workdir":c_str})).await;
        assert_eq!(st, 200);

        // trust_parent=false 只信任本目录，且后续同目录无需再带 trust_dir
        let (st, _) = client.post("/api/chat/new", serde_json::json!({
            "source": "kimi-code", "workdir": a_str, "trust_dir": true
        })).await;
        assert_eq!(st, 200);
        let (_, settings) = client.get("/api/settings").await;
        let td: Vec<&str> = settings["trusted_dirs"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
        assert!(td.contains(&a_str.as_str()) && td.contains(&parent_str.as_str()));
        let (st, _) = client.post("/api/chat/new", serde_json::json!({"source":"kimi-code","workdir":a_str})).await;
        assert_eq!(st, 200);

        // 4. 撤销后 chat_send 重拦截且零新消息；带 trust_dir 重试过门禁
        let (st, _) = client.put("/api/settings", serde_json::json!({"trusted_dirs": []})).await;
        assert_eq!(st, 200);
        let msg_before = store.thread_messages("tid-untrusted", 100).unwrap().len();
        let (st, body) = client.post("/api/chat/send", serde_json::json!({"thread_id":"tid-untrusted","prompt":"hi"})).await;
        assert_eq!((st, body["code"].as_str().unwrap_or("")), (409, "directory_untrusted"), "{body}");
        assert_eq!(store.thread_messages("tid-untrusted", 100).unwrap().len(), msg_before);
        let (st, body) = client.post("/api/chat/send", serde_json::json!({
            "thread_id": "tid-untrusted", "prompt": "hi", "trust_dir": true
        })).await;
        assert_ne!(body["code"].as_str().unwrap_or(""), "directory_untrusted", "带 trust_dir 重试必须通过门禁: {st} {body}");
        assert_ne!(st, 409, "带 trust_dir 重试不应再 409: {body}");
    }
}


