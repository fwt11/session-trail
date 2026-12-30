//! agent_index.rs：项目级「各 Agent 在本项目的记忆与历史位置」索引。
//!
//! 解决的问题（2026-12-30）：新 agent 接手项目时只知道自己那点原生记忆，
//! 不知道别的 agent 在本项目的 memory 与对话历史放在哪。
//!
//! 与 `chat/context_map.rs` 的分工：
//! - context_map 面向**本线程换 agent**：给上一任原生底稿 + 本项目历史会话检索索引；
//! - agent_index 面向**项目级位置表**：各 agent 的原生记忆目录与历史存放目录，
//!   落盘到 `.session-trail/agent-index.md`，项目首轮、交接、视图都引用同一份。
//!
//! 索引主干来自本机索引库 `sessions` 表：每个原生会话都带真实 `source_locator`，
//! 按 source 聚合其父目录即得「该 agent 在本项目的历史存放目录」——不猜各家的
//! 项目 slug 规则（codebuddy 是路径连字符化、kimi 是 wd_<hash>、codex 是日期
//! 分层，三套互不相同，猜必错）。codebuddy/claude 的记忆目录改用
//! `context_map::codebuddy_slug` 精确推导，且**一律存在性探测**后再列。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::models::ActivitySession;

/// 索引文件名（生成物，落在项目记忆目录下，不进三件套可编辑白名单）
pub const INDEX_FILE: &str = "agent-index.md";

/// 各 source 的展示名
pub fn source_label(source: &str) -> &str {
    match source {
        "codebuddy" => "CodeBuddy",
        "claude-code" => "Claude Code",
        "codex" => "Codex",
        "kimi-code" => "Kimi Code",
        "minimax-code" => "MiniMax Code",
        "mimo-code" => "MiMo Code",
        "opencode" => "OpenCode",
        "zcode" => "ZCode",
        "pi" => "Pi",
        "deepseek-harness" => "DeepSeek Harness",
        other => other,
    }
}

/// 单个 agent 在本项目的记忆 / 历史位置
#[derive(Debug, Clone, serde::Serialize)]
pub struct AgentLocation {
    pub source: String,
    pub label: String,
    /// files = 逐会话文件；database = 单库文件（opencode/minimax/zcode 这类）
    pub kind: String,
    pub session_count: usize,
    pub latest_at: String,
    /// 原生会话记录所在目录（去重保序）
    pub session_dirs: Vec<String>,
    /// 单库形态来源的库文件
    pub session_files: Vec<String>,
    /// 可直接 Grep 的文本底稿（各来源最近一条；拿不到就不给）
    pub transcript_paths: Vec<String>,
    /// 原生记忆目录 / 文件（存在才列）
    pub memory_paths: Vec<String>,
}

/// locator → 承载记录的目录：文件取父目录，目录取自身，空则空串
fn session_dir(locator: &str) -> String {
    if locator.is_empty() {
        return String::new();
    }
    let path = Path::new(locator);
    if path.is_dir() {
        return path.to_string_lossy().into_owned();
    }
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

/// locator 是不是「单库文件」形态（.db / .sqlite）
fn is_database_locator(locator: &str) -> bool {
    let lower = locator.to_ascii_lowercase();
    lower.ends_with(".db") || lower.ends_with(".sqlite") || lower.ends_with(".sqlite3")
}

/// per-source 原生记忆候选目录（home 相对）；一律存在性探测，不存在不写。
/// 「与项目会话目录同级的 memory/」由会话目录推导（见 build_index），不在此表。
fn memory_candidates(source: &str, home: &Path) -> Vec<PathBuf> {
    match source {
        "codex" => vec![home.join(".codex/memories"), home.join(".codex/rules")],
        "minimax-code" => vec![home.join(".minimax/agents")],
        "opencode" => vec![home.join(".local/share/opencode/storage")],
        "zcode" => vec![home.join(".zcode/workspace")],
        "pi" => vec![home.join(".pi/agent")],
        "kimi-code" => vec![home.join(".kimi-code/knowledge")],
        _ => Vec::new(),
    }
}

/// codebuddy / claude-code 的项目私有记忆目录（按 slug 推导，存在才给）
fn slug_memory_dirs(source: &str, home: &Path, project_root: Option<&str>, workdir: &str) -> Vec<PathBuf> {
    let base = match source {
        "codebuddy" => home.join(".codebuddy"),
        "claude-code" => home.join(".claude"),
        _ => return Vec::new(),
    };
    let mut slugs: Vec<String> = Vec::new();
    for path in [Some(workdir), project_root] {
        if let Some(path) = path {
            let slug = crate::chat::context_map::codebuddy_slug(path);
            if !slug.is_empty() && !slugs.contains(&slug) {
                slugs.push(slug);
            }
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for slug in slugs {
        for candidate in [
            base.join("projects").join(&slug).join("memory"),
            base.join("memories").join(&slug),
        ] {
            if candidate.is_dir() && !dirs.contains(&candidate) {
                dirs.push(candidate);
            }
        }
    }
    dirs
}

/// 聚合本项目下各 agent 的历史目录与记忆目录
pub fn build_index(store: &crate::store::Store, root: &str) -> Vec<AgentLocation> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    build_index_with_home(store, root, &home, None)
}

/// 同上，但 home 与项目根可注入（测试用：真实家目录里有没有 ~/.codex 之类会影响候选目录）
pub fn build_index_with_home(
    store: &crate::store::Store,
    root: &str,
    home: &Path,
    project_root: Option<&str>,
) -> Vec<AgentLocation> {
    // 查询用规范化根：sessions 里的 workdir_normalized 也是规范化过的
    let root_norm = crate::models::normalize_path(root);
    let sessions: Vec<ActivitySession> = store
        .list_sessions(&crate::models::SessionFilter {
            workdir_tree: Some(root_norm),
            limit: 1000,
            ..Default::default()
        })
        .unwrap_or_default();
    let mut groups: BTreeMap<String, (usize, String, Vec<String>, Vec<String>, bool, Vec<String>)> =
        BTreeMap::new();
    for session in sessions {
        let entry = groups
            .entry(session.source.clone())
            .or_insert((0, String::new(), Vec::new(), Vec::new(), false, Vec::new()));
        entry.0 += 1;
        if session.updated_at > entry.1 {
            entry.1 = session.updated_at.clone();
        }
        // 可直接 Grep 的文本底稿（Kimi 的 state.json 不是文本底稿，交给 context_map 解析）
        if let Some(raw) =
            crate::chat::context_map::raw_text_transcript(&session.source, &session.source_locator)
        {
            if !entry.5.contains(&raw) {
                entry.5.push(raw);
            }
        }
        if is_database_locator(&session.source_locator) {
            entry.4 = true;
            let locator = session.source_locator.clone();
            if !locator.is_empty() && !entry.3.contains(&locator) {
                entry.3.push(locator);
            }
            continue;
        }
        let dir = session_dir(&session.source_locator);
        if !dir.is_empty() && !entry.2.contains(&dir) {
            entry.2.push(dir);
        }
    }

    let mut locations: Vec<AgentLocation> = Vec::new();
    for (source, (count, latest_at, dirs_list, files_list, database, transcripts)) in groups {
        let mut memory_paths: Vec<String> = Vec::new();
        // ① 与会话目录同级的记忆目录（codebuddy/claude-code 的 <slug>/memory/）
        for dir in &dirs_list {
            let dir_path = Path::new(dir);
            for name in ["memory", "memories"] {
                let candidate = dir_path.join(name);
                if candidate.is_dir() {
                    let text = candidate.to_string_lossy().into_owned();
                    if !memory_paths.contains(&text) {
                        memory_paths.push(text);
                    }
                }
            }
        }
        // ② 按 slug 推导的项目私有记忆目录（codebuddy / claude-code）
        for candidate in slug_memory_dirs(&source, home, project_root, root) {
            let text = candidate.to_string_lossy().into_owned();
            if !memory_paths.contains(&text) {
                memory_paths.push(text);
            }
        }
        // ③ per-source 固定候选目录（存在才列）
        for candidate in memory_candidates(&source, home) {
            if candidate.exists() {
                let text = candidate.to_string_lossy().into_owned();
                if !memory_paths.contains(&text) {
                    memory_paths.push(text);
                }
            }
        }
        locations.push(AgentLocation {
            label: source_label(&source).to_string(),
            source,
            kind: if database { "database".to_string() } else { "files".to_string() },
            session_count: count,
            latest_at,
            session_dirs: dirs_list,
            session_files: files_list,
            transcript_paths: transcripts,
            memory_paths,
        });
    }
    locations.sort_by(|a, b| b.session_count.cmp(&a.session_count).then(a.source.cmp(&b.source)));
    locations
}

/// 索引文件路径：<项目根>/.session-trail/agent-index.md
pub fn index_path(root: &Path) -> PathBuf {
    crate::project_memory::resolve_memory_dir(root).join(INDEX_FILE)
}

/// 渲染索引正文（不含一级标题）：落盘与提示注入共用同一份内容，避免两处漂移
pub fn render_index_body(
    store: &crate::store::Store,
    root: &str,
    locations: &[AgentLocation],
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "> 由 session-trail 自动生成（{}）；内容反映本机索引库里的实际记录，重新生成即刷新。\n",
        crate::store::utc_now()
    ));
    out.push_str(&format!("> 项目根：`{root}`\n\n"));
    if locations.is_empty() {
        out.push_str("（索引库里暂无本项目的原生会话记录。）\n");
        return out;
    }
    for item in locations {
        out.push_str(&format!("## {}（`{}`）\n\n", item.label, item.source));
        out.push_str(&format!(
            "- 本项目原生会话：{} 个（最近 {}）\n",
            item.session_count, item.latest_at
        ));
        if item.session_dirs.is_empty() && item.session_files.is_empty() {
            out.push_str("- 对话历史记录：（索引库未记录路径）\n");
        } else {
            if !item.session_dirs.is_empty() {
                out.push_str("- 对话历史记录（目录）：\n");
                for dir in &item.session_dirs {
                    out.push_str(&format!("  - `{dir}`\n"));
                }
            }
            if !item.session_files.is_empty() {
                out.push_str("- 对话历史记录（库文件）：\n");
                for file in &item.session_files {
                    out.push_str(&format!("  - `{file}`\n"));
                }
            }
        }
        if !item.transcript_paths.is_empty() {
            out.push_str("- 可直接 Grep 的文本底稿：\n");
            for path in &item.transcript_paths {
                out.push_str(&format!("  - `{path}`\n"));
            }
        }
        if item.memory_paths.is_empty() {
            out.push_str("- 原生记忆目录：（未发现）\n");
        } else {
            out.push_str("- 原生记忆目录：\n");
            for path in &item.memory_paths {
                out.push_str(&format!("  - `{path}`\n"));
            }
        }
        out.push('\n');
    }
    out.push_str("## 本软件自身的数据\n\n");
    if let Some(path) = store.path() {
        out.push_str(&format!(
            "- 会话索引库（含全部 agent 的会话索引与正文缓存）：`{}`\n",
            path.to_string_lossy()
        ));
    }
    out.push_str("- 线程文字历史导出目录：`~/.session-trail/chat_uploads/<thread_id>/thread-history.md`\n");
    out.push_str("- 项目共享记忆：`.session-trail/PROJECT.md`（状态）、`.session-trail/DECISIONS.md`（决定）、`.session-trail/TASKS.md`（待办）\n");
    out
}

/// 渲染索引 markdown（一级标题版，落盘用）
pub fn render_index_md(
    store: &crate::store::Store,
    root: &str,
    locations: &[AgentLocation],
) -> String {
    format!(
        "# 各 Agent 在本项目的记忆与历史位置\n\n{}",
        render_index_body(store, root, locations)
    )
}

/// 生成并落盘索引；返回文件路径（失败返回 None）
pub fn write_index(store: &crate::store::Store, root: &Path) -> Option<PathBuf> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    write_index_with_home(store, root, &home, None).0
}

/// 生成并落盘索引（home / project_root 可注入，测试用）；
/// 返回 (文件路径, 位置列表)
pub fn write_index_with_home(
    store: &crate::store::Store,
    root: &Path,
    home: &Path,
    project_root: Option<&str>,
) -> (Option<PathBuf>, Vec<AgentLocation>) {
    let root_text = root.to_string_lossy().into_owned();
    let locations = build_index_with_home(store, &root_text, home, project_root);
    let markdown = render_index_md(store, &root_text, &locations);
    let path = index_path(root);
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return (None, locations);
        }
    }
    if std::fs::write(&path, markdown).is_err() {
        return (None, locations);
    }
    (Some(path), locations)
}

/// 供提示注入使用的索引正文（二级标题版；本项目无记录时返回空串）
pub fn index_note(store: &crate::store::Store, root: &str) -> String {
    let locations = build_index(store, root);
    if locations.is_empty() {
        return String::new();
    }
    format!(
        "## 各 Agent 在本项目的记忆与历史位置\n\n\
         （下面是各 agent 在本项目的原生记忆目录与对话历史存放位置；需要更早细节时直接读这些路径。）\n\n{}",
        render_index_body(store, root, &locations)
    )
}

/// JSON 形态（给 API 用）
pub fn index_payload(store: &crate::store::Store, root: &str) -> Value {
    let locations = build_index(store, root);
    let path = index_path(Path::new(root));
    json!({
        "root_path": root,
        "index_path": path.to_string_lossy(),
        "index_exists": path.is_file(),
        "locations": locations,
        "markdown": render_index_md(store, root, &locations),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ActivitySession;

    fn session(source: &str, id: &str, workdir: &str, locator: &str, updated: &str) -> ActivitySession {
        ActivitySession {
            source: source.to_string(),
            session_id: id.to_string(),
            workdir: workdir.to_string(),
            updated_at: updated.to_string(),
            workdir_normalized: crate::models::normalize_path(workdir),
            title: None,
            title_source: "native".to_string(),
            created_at: None,
            additions: None,
            deletions: None,
            files_changed: None,
            source_locator: locator.to_string(),
            resume_kind: "none".to_string(),
            resume_ref: None,
            source_missing: false,
            archived: false,
            adapter_version: 1,
            source_fingerprint: String::new(),
            last_scanned_at: String::new(),
            group_id: None,
        }
    }

    #[test]
    fn aggregates_by_source_and_derives_dirs_and_memory() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(&dir.path().join("i.sqlite")).unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let cb_dir = dir.path().join("cb/project-slug");
        std::fs::create_dir_all(cb_dir.join("memory")).unwrap();
        let codebuddy_sessions = vec![
            session(
                "codebuddy",
                "s1",
                &root,
                &cb_dir.join("a.jsonl").to_string_lossy(),
                "2026-12-30T10:00:00Z",
            ),
            session(
                "codebuddy",
                "s2",
                &root,
                &cb_dir.join("b.jsonl").to_string_lossy(),
                "2026-12-30T11:00:00Z",
            ),
        ];
        store
            .replace_source("codebuddy", &codebuddy_sessions, None, "now")
            .unwrap();
        store
            .replace_source(
                "codex",
                &[session(
                    "codex",
                    "s3",
                    &root,
                    &dir.path().join("codex/rollout.jsonl").to_string_lossy(),
                    "2026-12-29T11:00:00Z",
                )],
                None,
                "now",
            )
            .unwrap();

        let index = build_index_with_home(&store, &root, &dir.path().join("fake-home"), None);
        assert_eq!(index.len(), 2);
        let codebuddy = index.iter().find(|item| item.source == "codebuddy").unwrap();
        assert_eq!(codebuddy.session_count, 2);
        assert_eq!(codebuddy.latest_at, "2026-12-30T11:00:00Z");
        assert_eq!(codebuddy.session_dirs.len(), 1);
        assert!(codebuddy.memory_paths[0].ends_with("memory"));
        let codex = index.iter().find(|item| item.source == "codex").unwrap();
        assert_eq!(codex.session_count, 1);
        assert!(codex.memory_paths.is_empty());
    }

    #[test]
    fn renders_paths_and_db_kind() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(&dir.path().join("i.sqlite")).unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let db = dir.path().join("opencode/opencode.db");
        store
            .replace_source(
                "opencode",
                &[session(
                    "opencode",
                    "s1",
                    &root,
                    &db.to_string_lossy(),
                    "2026-12-30T10:00:00Z",
                )],
                None,
                "now",
            )
            .unwrap();
        let index = build_index_with_home(&store, &root, &dir.path().join("fake-home"), None);
        assert_eq!(index[0].kind, "database");
        let markdown = render_index_md(&store, &root, &index);
        assert!(markdown.contains("OpenCode"));
        assert!(markdown.contains("opencode.db"));
        assert!(markdown.contains("会话索引库"));
    }

    #[test]
    fn empty_project_renders_placeholder() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(&dir.path().join("i.sqlite")).unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let markdown = render_index_md(&store, &root, &build_index(&store, &root));
        assert!(markdown.contains("暂无本项目的原生会话记录"));
    }
}