//! 右栏 Git 提交历史：只读调用 git log，返回拓扑序提交与分支/tag 装饰，供前端 gitk 式泳道图渲染。

use axum::extract::RawQuery;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

fn respond(status: StatusCode, value: Value) -> Response {
    let mut response = (status, Json(value)).into_response();
    super::embed::apply_security_headers(response.headers_mut());
    response
}

fn first_param<'a>(map: &'a std::collections::HashMap<String, Vec<String>>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(|v| v.last()).map(String::as_str)
}

fn parse_refs(raw: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for item in raw.split(", ") {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        if item == "HEAD" {
            out.push(json!({ "label": "HEAD", "kind": "head" }));
        } else if let Some(rest) = item.strip_prefix("HEAD -> ") {
            out.push(json!({ "label": "HEAD", "kind": "head" }));
            let branch = rest.trim().strip_prefix("remotes/").unwrap_or(rest.trim());
            if !branch.is_empty() {
                out.push(json!({ "label": branch, "kind": "branch" }));
            }
        } else if let Some(tag) = item.strip_prefix("tag: ") {
            out.push(json!({ "label": tag.trim(), "kind": "tag" }));
        } else {
            let name = item.strip_prefix("remotes/").unwrap_or(item);
            out.push(json!({ "label": name, "kind": "branch" }));
        }
    }
    out
}

/// 字段顺序 hash \x1f parents \x1f author \x1f timestamp \x1f refs \x1f subject；
/// subject 放最后并用 splitn(6)，即使主题含控制分隔符也不会被截断错位。
fn parse_log_output(stdout: &str) -> Vec<Value> {
    let mut commits = Vec::new();
    for line in stdout.split('\n') {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.splitn(6, '\x1f').collect();
        if parts.len() < 6 || parts[0].trim().len() < 7 {
            continue;
        }
        let parents: Vec<&str> = parts[1].split_whitespace().filter(|s| !s.is_empty()).collect();
        commits.push(json!({
            "hash": parts[0].trim(),
            "parents": parents,
            "author": parts[2],
            "timestamp": parts[3].trim().parse::<i64>().unwrap_or(0),
            "refs": parse_refs(parts[4]),
            "subject": parts[5].trim_end_matches('\r'),
        }));
    }
    commits
}

async fn run_git(path: &str, args: Vec<String>) -> Result<std::process::Output, String> {
    let mut cmd = tokio::process::Command::new("git");
    cmd.args(&args)
        .current_dir(path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_PAGER", "cat")
        .kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(8), cmd.output())
        .await
        .map_err(|_| "git command timed out".to_string())?
        .map_err(|e| format!("failed to run git: {e}"))?;
    Ok(out)
}

/// GET /api/git/log?path=<workdir>&limit=80&offset=0&all=0
pub async fn git_log(RawQuery(raw): RawQuery) -> Response {
    let query = super::api::parse_query(raw.as_deref());
    let Some(path) = first_param(&query, "path").map(str::trim).filter(|s| !s.is_empty() && s.len() <= 1024 && !s.contains('\0')) else {
        return respond(StatusCode::BAD_REQUEST, json!({ "error": "invalid path", "code": "invalid_request" }));
    };
    if !Path::new(path).is_dir() {
        return respond(StatusCode::BAD_REQUEST, json!({ "error": "path is not a directory", "code": "invalid_request" }));
    }
    let limit: usize = first_param(&query, "limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(80)
        .clamp(1, 200);
    let offset: usize = first_param(&query, "offset")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0)
        .min(5000);
    let all = matches!(first_param(&query, "all"), Some("1" | "true"));

    let head_probe = run_git(path, vec![
        "-c".into(), "core.quotepath=false".into(),
        "rev-parse".into(), "--is-inside-work-tree".into(), "--abbrev-ref".into(), "HEAD".into(),
    ]).await;
    let branch = match head_probe {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut lines = text.lines().map(str::trim);
            if lines.next() != Some("true") {
                return respond(StatusCode::OK, json!({ "commits": [], "has_more": false, "not_repo": true, "branch": "", "path": path }));
            }
            lines.next().unwrap_or("HEAD").to_string()
        }
        Ok(_) => return respond(StatusCode::OK, json!({ "commits": [], "has_more": false, "not_repo": true, "branch": "", "path": path })),
        Err(error) => return respond(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": error, "message": error, "code": "git_failed" })),
    };

    let mut args = vec![
        "-c".to_string(), "core.quotepath=false".to_string(),
        "-c".to_string(), "color.ui=false".to_string(),
        "log".to_string(),
        "--no-color".to_string(),
        "--no-show-signature".to_string(),
        "--no-notes".to_string(),
        "--topo-order".to_string(),
        "--format=%H%x1f%P%x1f%an%x1f%at%x1f%D%x1f%s".to_string(),
        format!("--max-count={}", limit + 1),
        format!("--skip={}", offset),
    ];
    if all {
        args.push("--all".to_string());
    } else {
        args.push("HEAD".to_string());
    }

    match run_git(path, args).await {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut commits = parse_log_output(&text);
            let has_more = commits.len() > limit;
            if has_more {
                commits.truncate(limit);
            }
            respond(StatusCode::OK, json!({
                "commits": commits,
                "has_more": has_more,
                "not_repo": false,
                "branch": branch,
                "all": all,
                "path": path,
            }))
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let msg = stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("git log failed");
            let msg: String = msg.chars().take(300).collect();
            respond(StatusCode::CONFLICT, json!({ "error": msg, "message": msg, "code": "git_failed" }))
        }
        Err(error) => respond(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": error, "message": error, "code": "git_failed" })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_log_parse_handles_refs_parents_and_subject() {
        let raw = format!(
            "abcdef1234567890\x1f1112223333444455 dead000000000000\x1f张三\x1f1700000000\x1fHEAD -> main, tag: v1.2, origin/main\x1ffeat: 提交{}：主题\x1f带分隔符\n\
             bbbbbb1234567890\x1f\x1f作者二\x1f1700000001\x1f\x1f初始提交\n",
            '\u{1f}'
        );
        let list = parse_log_output(&raw);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["hash"], "abcdef1234567890");
        assert_eq!(list[0]["parents"].as_array().unwrap().len(), 2);
        assert_eq!(list[0]["author"], "张三");
        assert_eq!(list[0]["timestamp"], 1700000000);
        assert_eq!(list[0]["subject"], format!("feat: 提交{}：主题\x1f带分隔符", '\u{1f}'));
        let refs = list[0]["refs"].as_array().unwrap();
        assert_eq!(refs[0]["kind"], "head");
        assert_eq!(refs[1]["label"], "main");
        assert_eq!(refs[2]["kind"], "tag");
        assert_eq!(refs[2]["label"], "v1.2");
        assert_eq!(list[1]["parents"].as_array().unwrap().len(), 0);
        assert_eq!(list[1]["refs"].as_array().unwrap().len(), 0);
    }
}
