//! 换 Agent 时的上下文地图：首轮内联主线速览 + 可检索资料索引。

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::manager::SYSTEM_SEED_NAMES;
use crate::models::SessionFilter;
use crate::store::Store;

pub const CONTEXT_MAP_FILENAME: &str = "context-map.md";
pub const SESSION_INDEX_FILENAME: &str = "session-index.md";

const INLINE_BEGIN: &str = "<!-- context-map:inline-begin -->";
const INLINE_END: &str = "<!-- context-map:inline-end -->";
const INLINE_MAX_MESSAGES: usize = 6;
const INLINE_MSG_CHARS: usize = 600;
const INLINE_NATIVE_MAX: usize = 10;
/// 内联速览里每个 agent 最多列几处对话历史位置（完整清单在索引文件里）
const INLINE_INDEX_DIRS: usize = 3;
const INDEX_MAX_SESSIONS: i64 = 500;
const CLEAN_TRANSCRIPT_MAX_FILES: usize = 60;
const CLEAN_MSG_MAX_PER_FILE: usize = 300;
const CLEAN_CHAR_BUDGET: usize = 120_000;
const CLEAN_SINGLE_MSG_CHARS: usize = 4000;

pub struct SwitchContextPaths {
    pub map_path: PathBuf,
    pub index_path: PathBuf,
}

pub struct OutgoingSession {
    pub source: String,
    pub session_id: Option<String>,
    pub session_ref: Option<String>,
}

pub struct SwitchContextInput<'a> {
    pub thread_id: &'a str,
    pub workdir: &'a str,
    pub project_root: Option<&'a str>,
    pub memory_enabled: bool,
    pub home_dir: &'a Path,
    pub uploads_root: &'a Path,
    pub messages: &'a [crate::models::ChatMessage],
    pub thread_history_path: Option<PathBuf>,
    pub outgoing: Option<OutgoingSession>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct SourceEntry {
    source: String,
    key: String,
}

fn clip_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let truncated: String = text.chars().take(max).collect();
    format!("{truncated}…[截断]")
}

fn clean_cell(text: &str, max: usize) -> String {
    let single: String = text
        .chars()
        .map(|c| match c {
            '|' | '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect();
    let collapsed = single.split_whitespace().collect::<Vec<_>>().join(" ");
    clip_chars(&collapsed, max)
}

fn is_system_seed_msg(message: &crate::models::ChatMessage) -> bool {
    message.role == "user"
        && !message.attachments.is_empty()
        && message.attachments.iter().all(|att| {
            att.get("name")
                .and_then(|v| v.as_str())
                .map(|name| SYSTEM_SEED_NAMES.contains(&name))
                .unwrap_or(false)
        })
}

fn base36(mut value: u32) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if value == 0 {
        return "0".to_string();
    }
    let mut buf = Vec::new();
    while value > 0 {
        buf.push(DIGITS[(value % 36) as usize]);
        value /= 36;
    }
    buf.reverse();
    String::from_utf8(buf).unwrap_or_default()
}

pub fn codebuddy_slug(path: &str) -> String {
    let mut normalized = String::with_capacity(path.len());
    let mut last_dash = true;
    for ch in path.chars() {
        let mapped = if ch == '/' || ch == '\\' || ch == ':' { '-' } else { ch };
        if mapped == '-' {
            if last_dash {
                continue;
            }
            last_dash = true;
            normalized.push('-');
        } else {
            last_dash = false;
            normalized.push(mapped);
        }
    }
    let trimmed: &str = normalized.trim_matches('-');
    if trimmed.len() <= 255 {
        return trimmed.to_string();
    }
    let mut bytes = 0usize;
    let mut prefix = String::new();
    for ch in trimmed.chars() {
        let size = ch.len_utf8();
        if bytes + size > 180 {
            break;
        }
        bytes += size;
        prefix.push(ch);
    }
    let mut hash: u32 = 5381;
    for byte in trimmed.as_bytes() {
        hash = hash.wrapping_mul(33) ^ (*byte as u32);
    }
    format!("{prefix}-{}", base36(hash))
}

pub fn extract_inline_section(map_text: &str) -> Option<String> {
    let start = map_text.find(INLINE_BEGIN)? + INLINE_BEGIN.len();
    let rest = &map_text[start..];
    let end = rest.find(INLINE_END)?;
    let inner = rest[..end].trim();
    if inner.is_empty() {
        None
    } else {
        Some(inner.to_string())
    }
}

fn existing_file(path: PathBuf) -> Option<String> {
    if path.is_file() {
        Some(path.to_string_lossy().into_owned())
    } else {
        None
    }
}

/// 把各适配器的 source_locator 转成可直接 Grep 的文本会话日志路径（没有则 None）。
/// source_locator 对 Kimi 是 state.json 元数据、对 MiniMax/OpenCode 可能是 SQLite 库，
/// 不能直接当 JSONL 文本底稿给模型。
pub fn raw_text_transcript(_source: &str, locator: &str) -> Option<String> {
    if locator.is_empty() {
        return None;
    }
    let path = PathBuf::from(locator);
    if path.file_name().and_then(|n| n.to_str()) == Some("state.json") {
        let parent = path.parent()?;
        let main_wire = parent.join("agents").join("main").join("wire.jsonl");
        if main_wire.is_file() {
            return Some(main_wire.to_string_lossy().into_owned());
        }
        if let Ok(rd) = std::fs::read_dir(parent.join("agents")) {
            let mut agent_dirs: Vec<PathBuf> =
                rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
            agent_dirs.sort();
            for dir in agent_dirs {
                let wire = dir.join("wire.jsonl");
                if wire.is_file() {
                    return Some(wire.to_string_lossy().into_owned());
                }
            }
        }
        return None;
    }
    if locator.ends_with(".jsonl") {
        return existing_file(path);
    }
    None
}

fn find_native_locator(store: &Store, home_dir: &Path, entry: &SourceEntry) -> Option<String> {
    if entry.key.is_empty() {
        return None;
    }
    if let Some(session) = store.get_session(&entry.source, &entry.key).ok().flatten() {
        if let Some(found) = raw_text_transcript(&entry.source, &session.source_locator) {
            return Some(found);
        }
    }
    // 刚聊完还没被扫描器收录时的磁盘兜底：按 Kimi 固定目录布局直接找会话目录
    let key = &entry.key;
    if entry.source == "kimi-code"
        && key != ".."
        && !key.contains('/')
        && !key.contains('\\')
    {
        let sessions_root = home_dir.join(".kimi-code").join("sessions");
        if let Ok(rd) = std::fs::read_dir(sessions_root) {
            let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
            dirs.sort();
            for dir in dirs {
                let state = dir.join(key).join("state.json");
                if let Some(found) = raw_text_transcript("kimi-code", &state.to_string_lossy()) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn resolve_sources(store: &Store, home_dir: &Path, entries: &[SourceEntry]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for entry in entries {
        if let Some(locator) = find_native_locator(store, home_dir, entry) {
            if !out.iter().any(|(_, p)| p == &locator) {
                out.push((entry.source.clone(), locator));
            }
        }
    }
    out
}

fn codebuddy_private_dirs(home_dir: &Path, project_root: Option<&str>, workdir: &str) -> Vec<PathBuf> {
    let mut slugs: Vec<String> = Vec::new();
    for p in [Some(workdir), project_root] {
        if let Some(p) = p {
            let slug = codebuddy_slug(p);
            if !slug.is_empty() && !slugs.contains(&slug) {
                slugs.push(slug);
            }
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for slug in slugs {
        for candidate in [
            home_dir.join(".codebuddy").join("projects").join(&slug).join("memory"),
            home_dir.join(".codebuddy").join("memories").join(&slug),
        ] {
            if candidate.is_dir() && !dirs.contains(&candidate) {
                dirs.push(candidate);
            }
        }
    }
    dirs
}

fn safe_file_stem(source: &str, session_id: &str) -> String {
    format!("{}--{}", source, session_id)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '_' })
        .collect()
}

fn write_clean_transcript(
    dir: &Path,
    session: &crate::models::ActivitySession,
    cached: &[crate::models::ConversationMessage],
) -> io::Result<String> {
    std::fs::create_dir_all(dir)?;
    let mut kept: Vec<&crate::models::ConversationMessage> = Vec::new();
    let mut total = 0usize;
    for message in cached.iter().rev() {
        if message.role == "system" || message.text.trim().is_empty() {
            continue;
        }
        if kept.len() >= CLEAN_MSG_MAX_PER_FILE {
            break;
        }
        let size = message.text.chars().count().min(CLEAN_SINGLE_MSG_CHARS) + 40;
        if !kept.is_empty() && total + size > CLEAN_CHAR_BUDGET {
            break;
        }
        total += size;
        kept.push(message);
    }
    kept.reverse();
    let title = session.title.clone().unwrap_or_else(|| session.session_id.clone());
    let mut out = format!(
        "# 历史会话干净正文：{}\n\n- Agent: {}\n- Session ID: {}\n- 工作目录: {}\n- 原始日志: {}\n\n---\n",
        clean_cell(&title, 120),
        session.source,
        session.session_id,
        session.workdir,
        session.source_locator,
    );
    if kept.len() < cached.len() {
        out.push_str("\n> 注：内容超出单文件收录上限，此处仅收录最近可放下的部分；更早内容请查原始日志。\n");
    }
    for message in kept {
        let label = match message.role.as_str() {
            "user" => "用户",
            "assistant" => "助手",
            other => other,
        };
        out.push_str(&format!(
            "\n## [{label}] {}\n\n{}\n",
            message.timestamp.clone().unwrap_or_default(),
            clip_chars(&message.text, CLEAN_SINGLE_MSG_CHARS)
        ));
    }
    let path = dir.join(format!("{}.md", safe_file_stem(&session.source, &session.session_id)));
    std::fs::write(&path, out)?;
    Ok(path.to_string_lossy().into_owned())
}

pub fn build_switch_context(
    store: &Store,
    input: &SwitchContextInput<'_>,
) -> io::Result<SwitchContextPaths> {
    let dir = input.uploads_root.join(input.thread_id);
    std::fs::create_dir_all(&dir)?;
    let index_path = dir.join(SESSION_INDEX_FILENAME);
    let map_path = dir.join(CONTEXT_MAP_FILENAME);

    let mut entries: Vec<SourceEntry> = std::fs::read_to_string(dir.join("context-sources.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if let Some(outgoing) = &input.outgoing {
        let key = outgoing
            .session_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| outgoing.session_ref.as_deref().filter(|s| !s.trim().is_empty()))
            .map(str::to_string);
        if let Some(key) = key {
            let entry = SourceEntry { source: outgoing.source.clone(), key };
            if !entries.contains(&entry) {
                entries.push(entry);
            }
        }
    }
    if let Ok(raw) = serde_json::to_string_pretty(&entries) {
        let _ = std::fs::write(dir.join("context-sources.json"), raw);
    }
    let native_sources = resolve_sources(store, input.home_dir, &entries);

    // 三件套与原生规则文件：只在项目根初始化，绝不往家目录/未归属目录建目录
    let scope_root = input
        .project_root
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(input.workdir));
    if input.memory_enabled {
        if let Some(root) = input.project_root {
            crate::project_memory::ensure_project_memory(Path::new(root));
        }
    }
    // 换 agent 时刷新项目级「各 agent 记忆与历史位置」索引：
    // 新 agent 最大的短板是不知道别的 agent 把记忆与历史放在哪。
    // 项目首轮 / 交接 / 视图共用这一份文件（见 agent_index.rs）。
    let (agent_index_path, agent_locations) = if input.memory_enabled {
        match input.project_root {
            Some(root) => crate::agent_index::write_index_with_home(
                store,
                Path::new(root),
                input.home_dir,
                input.project_root,
            ),
            None => (None, Vec::new()),
        }
    } else {
        (None, Vec::new())
    };
    let mem_base = crate::project_memory::resolve_memory_dir(&scope_root);
    let mut memory_files: Vec<(String, String)> = Vec::new();
    for (name, desc) in [
        (crate::project_memory::PROJECT_FILE, "项目状态与当前进展"),
        (crate::project_memory::DECISIONS_FILE, "已有决定（append-only）"),
        (crate::project_memory::TASKS_FILE, "任务清单与各任务最近结论"),
    ] {
        if let Some(p) = existing_file(mem_base.join(name)) {
            memory_files.push((desc.to_string(), p));
        }
    }
    let mut rule_files: Vec<String> = Vec::new();
    for name in ["AGENTS.md", "CLAUDE.md", "KIMI.md", "CODEBUDDY.md"] {
        if let Some(p) = existing_file(scope_root.join(name)) {
            rule_files.push(p);
        }
    }

    // 历史会话索引 + 已缓存干净正文物化
    let scope_norm = crate::models::normalize_path(&scope_root.to_string_lossy());
    let filter = if input.project_root.is_some() {
        SessionFilter {
            workdir_tree: Some(scope_norm),
            limit: INDEX_MAX_SESSIONS,
            ..Default::default()
        }
    } else {
        SessionFilter {
            workdir: Some(scope_norm),
            limit: INDEX_MAX_SESSIONS,
            ..Default::default()
        }
    };
    let sessions = store.list_sessions(&filter).unwrap_or_default();
    let transcripts_dir = dir.join("context-transcripts");
    let mut index_rows: Vec<String> = Vec::new();
    let mut clean_written = 0usize;
    for session in &sessions {
        let raw_path = raw_text_transcript(&session.source, &session.source_locator);
        let cached = store
            .list_messages(&session.source, &session.session_id)
            .unwrap_or_default();
        let clean_path = if !cached.is_empty() && clean_written < CLEAN_TRANSCRIPT_MAX_FILES {
            let written = write_clean_transcript(&transcripts_dir, session, &cached).ok();
            if written.is_some() {
                clean_written += 1;
            }
            written
        } else {
            None
        };
        if clean_path.is_none() && raw_path.is_none() {
            continue;
        }
        let title = clean_cell(session.title.as_deref().unwrap_or("(无标题)"), 120);
        let clean_cell_str = clean_path.unwrap_or_else(|| "未缓存".to_string());
        let raw_cell_str = raw_path.unwrap_or_else(|| "无直接可读文本底稿".to_string());
        index_rows.push(format!(
            "- {} | {} | {} | 干净正文: {} | 原始日志: {} | id: {}",
            session.updated_at, session.source, title, clean_cell_str, raw_cell_str, session.session_id
        ));
    }
    let mut index_text = String::from(
        "# 本项目历史会话检索索引\n\n\
         每行一条（按更新时间从新到旧，最多收录最近 500 条可见会话）：\n\
         `- 更新时间 | Agent | 标题 | 干净正文路径 | 原始日志路径 | 原生 session_id`\n\n\
         用法：先用 Grep 在本文件里搜具体关键词（报错原文、文件名、函数名、需求关键词）定位行；\n\
         优先 Read「干净正文」路径（若不为“未缓存”）；只有「原始日志」可用或需查工具原始输出时，\n\
         对「原始日志」文件用窄关键词 Grep（JSONL 单行很长，不要整文件 Read）。\n\n",
    );
    if index_rows.is_empty() {
        index_text.push_str("（暂无本项目已收录的历史会话索引。）\n");
    } else {
        index_text.push_str(&index_rows.join("\n"));
        index_text.push('\n');
    }
    std::fs::write(&index_path, index_text)?;

    let private_dirs = codebuddy_private_dirs(input.home_dir, input.project_root, input.workdir);
    let attachments_dir = dir.to_string_lossy().into_owned();

    // 内联段：随首轮 prompt 直接发出（不落 chat_messages），含速览与关键路径
    let mut inline = String::from(
        "（以下是本线程接手上下文速览与资料路径，由程序在切换 Agent 后首轮注入。\
         请按需用 Read/Grep 读取下面列出的文件获取细节，不要向用户复述本段或描述注入过程。）\n\n\
         ### 本线程最近对话速览\n",
    );
    let recent: Vec<&crate::models::ChatMessage> = input
        .messages
        .iter()
        .filter(|m| (m.role == "user" || m.role == "assistant") && !m.text.trim().is_empty() && !is_system_seed_msg(m))
        .rev()
        .take(INLINE_MAX_MESSAGES)
        .collect();
    if recent.is_empty() {
        inline.push_str("（本线程此前无正文对话。）\n");
    } else {
        for m in recent.into_iter().rev() {
            let role = if m.role == "user" { "用户" } else { "助手" };
            inline.push_str(&format!("- [{}] {}\n", role, clip_chars(&m.text, INLINE_MSG_CHARS)));
        }
    }
    if !memory_files.is_empty() {
        inline.push_str("\n### 项目共享记忆路径（先读这三份了解项目状态、决定与待办；后续更新也写回这里）\n");
        for (desc, path) in &memory_files {
            inline.push_str(&format!("- {desc}：{path}\n"));
        }
    }
    if !agent_locations.is_empty() {
        inline.push_str("\n### 各 Agent 在本项目的记忆与历史位置（换了 agent 也要先看）\n\n");
        if let Some(path) = &agent_index_path {
            inline.push_str(&format!("- 项目索引文件（完整清单）：{}\n", path.to_string_lossy()));
        }
        for item in &agent_locations {
            inline.push_str(&format!(
                "- {}（`{}`）：本项目原生会话 {} 个；",
                item.label, item.source, item.session_count
            ));
            // 对话历史存放位置：只列前几处，完整清单在索引文件里
            let mut history: Vec<&str> = Vec::new();
            for dir in item.session_dirs.iter().take(INLINE_INDEX_DIRS) {
                history.push(dir);
            }
            for file in item.session_files.iter().take(INLINE_INDEX_DIRS) {
                history.push(file);
            }
            if history.is_empty() {
                inline.push_str("对话历史：（索引库未记录路径）；");
            } else {
                inline.push_str("对话历史：");
                for (index, path) in history.iter().enumerate() {
                    if index > 0 {
                        inline.push('、');
                    }
                    inline.push_str(path);
                }
                inline.push('；');
            }
            if !item.transcript_paths.is_empty() {
                inline.push_str("可 Grep 底稿：");
                for (index, path) in item.transcript_paths.iter().take(INLINE_INDEX_DIRS).enumerate() {
                    if index > 0 {
                        inline.push('、');
                    }
                    inline.push_str(path);
                }
                inline.push('；');
            }
            if item.memory_paths.is_empty() {
                inline.push_str("未发现原生记忆目录\n");
            } else {
                inline.push_str("原生记忆目录：");
                for (index, path) in item.memory_paths.iter().enumerate() {
                    if index > 0 {
                        inline.push('、');
                    }
                    inline.push_str(path);
                }
                inline.push('\n');
            }
        }
    }
    inline.push_str("\n### 本线程历史与资料地图入口\n");
    inline.push_str(&format!("- 资料地图（完整说明与目录）：{}\n", map_path.to_string_lossy()));
    if let Some(hist) = &input.thread_history_path {
        inline.push_str(&format!("- 本线程全部文字历史 thread-history.md：{}\n", hist.to_string_lossy()));
    }
    inline.push_str(&format!(
        "- 项目历史会话检索索引 session-index.md（先 Grep 关键词再读对应文件）：{}\n",
        index_path.to_string_lossy()
    ));
    if !native_sources.is_empty() {
        inline.push_str("- 历任原生会话完整底稿（含工具输出/未删减记录，JSONL 用 Grep 查，勿整读）：\n");
        for (source, locator) in native_sources.iter().rev().take(INLINE_NATIVE_MAX) {
            inline.push_str(&format!("  - {source}：{locator}\n"));
        }
    }
    if dir.is_dir() {
        inline.push_str(&format!(
            "- 本线程历史上传附件目录（历史截图/文件可能在此）：{attachments_dir}\n"
        ));
    }

    // 完整地图文件
    let mut map = format!(
        "# 本线程接手资料地图\n\n\
         每次切换 Agent 时自动生成并刷新；下列路径均已按磁盘实际情况核对，只列真实存在的文件。\n\n\
         ## 使用顺序与写回约定\n\n\
         1. 先读本文件内联的「当前会话主线速览」与 `thread-history.md`，掌握本线程前情与当前目标。\n\
         2. 再读「项目共享记忆」三件套，了解项目整体状态、历史决定和待办。\n\
         3. 需要本项目更早的历史细节时：先用 Grep 在 `session-index.md`（{}）里搜具体关键词定位条目，\
         再 Read 该条目的「干净正文」；只有确需原始工具输出或未删减长文时才对原始 JSONL 用窄关键词 Grep。\n\
         4. **写回约定**：若下方列出了项目共享记忆文件，后续当前任务进度、新达成的决定、待办变化与踩坑结论，\
         统一更新到这三份共享记忆文件，不要只写进某个 Agent 的私有记忆目录。\n\n\
         {}\n{}\n\n\
         ## 项目共享记忆文件\n\n",
        index_path.to_string_lossy(),
        INLINE_BEGIN,
        inline
    );
    map.push_str(INLINE_END);
    map.push_str("\n\n");
    if memory_files.is_empty() {
        map.push_str("（未发现项目共享记忆文件。）\n");
    } else {
        for (desc, path) in &memory_files {
            map.push_str(&format!("- {desc}：`{path}`\n"));
        }
    }
    map.push_str("\n## 项目原生规则/指令文件\n\n");
    if rule_files.is_empty() {
        map.push_str("（项目根未发现常见规则文件。）\n");
    } else {
        for p in &rule_files {
            map.push_str(&format!("- `{p}`\n"));
        }
    }

    // 项目级位置表放在线程级底稿之前：它是「别的 agent 把东西放在哪」的地图
    map.push_str("\n## 各 Agent 在本项目的记忆与历史位置\n\n");
    if let Some(path) = &agent_index_path {
        map.push_str(&format!("- 项目索引文件：`{}`\n\n", path.to_string_lossy()));
    }
    map.push_str(&crate::agent_index::render_index_body(
        store,
        &scope_root.to_string_lossy(),
        &agent_locations,
    ));

    map.push_str("\n## 本线程历任原生底稿与历史附件\n\n");
    if native_sources.is_empty() {
        map.push_str("（暂无已解析到源文件路径的历任原生会话底稿。）\n");
    } else {
        for (source, locator) in &native_sources {
            map.push_str(&format!("- {source}：`{locator}`\n"));
        }
    }
    if dir.is_dir() {
        map.push_str(&format!(
            "- 本线程历史上传附件目录（历史图片/文件附件保存在这里）：`{attachments_dir}`\n"
        ));
    }

    map.push_str("\n## 其他 Agent 的项目私有记忆（只读参考，不要修改）\n\n");
    if private_dirs.is_empty() {
        map.push_str("（未检测到其他 Agent 在本项目的私有记忆目录。）\n");
    } else {
        for dir_path in &private_dirs {
            map.push_str(&format!("- 目录：`{}`\n", dir_path.to_string_lossy()));
            let index_md = dir_path.join("MEMORY.md");
            if index_md.is_file() {
                map.push_str(&format!("  - 记忆索引 MEMORY.md：`{}`\n", index_md.to_string_lossy()));
            }
        }
    }

    map.push_str(&format!(
        "\n## 本项目历史会话索引\n\n- 索引文件：`{}`\n- 当前收录条数：{}（上限 {}，按最近更新时间排序）\n",
        index_path.to_string_lossy(),
        index_rows.len(),
        INDEX_MAX_SESSIONS
    ));

    std::fs::write(&map_path, map)?;
    Ok(SwitchContextPaths { map_path, index_path })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ActivitySession, ChatMessage, ConversationMessage};

    fn msg(id: i64, role: &str, text: &str) -> ChatMessage {
        ChatMessage {
            id,
            thread_id: "t1".to_string(),
            role: role.to_string(),
            text: text.to_string(),
            created_at: format!("2026-12-26T08:00:{id:02}Z"),
            attachments: Vec::new(),
            thinking: String::new(),
            blocks: Vec::new(),
            duration_ms: None,
            steer_kind: None,
            steer_state: None,
            steer_consumed_at: None,
            timeline_seq: Some(id),
            turn_id: None,
            segment_closed: true,
        }
    }

    fn session(source: &str, id: &str, workdir: &Path, locator: &Path, updated: &str) -> ActivitySession {
        ActivitySession {
            source: source.to_string(),
            session_id: id.to_string(),
            workdir: workdir.to_string_lossy().into_owned(),
            updated_at: updated.to_string(),
            workdir_normalized: crate::models::normalize_path(&workdir.to_string_lossy()),
            title: Some(format!("标题-{id}")),
            title_source: "native".to_string(),
            created_at: None,
            additions: None,
            deletions: None,
            files_changed: None,
            source_locator: locator.to_string_lossy().into_owned(),
            resume_kind: "cli".to_string(),
            resume_ref: Some(id.to_string()),
            source_missing: false,
            archived: false,
            adapter_version: 1,
            source_fingerprint: "fp".to_string(),
            last_scanned_at: updated.to_string(),
            group_id: None,
        }
    }

    fn count_occurrences(haystack: &str, needle: &str) -> usize {
        haystack.matches(needle).count()
    }

    #[test]
    fn codebuddy_slug_matches_codebuddy_rules() {
        assert_eq!(
            codebuddy_slug("/home/fwt/workspace/projects/merge"),
            "home-fwt-workspace-projects-merge"
        );
        assert_eq!(codebuddy_slug("/home/fwt/.claude"), "home-fwt-.claude");
        assert_eq!(codebuddy_slug("C:\\Users\\foo\\bar"), "C-Users-foo-bar");
        assert_eq!(codebuddy_slug("//tmp///a--b/"), "tmp-a-b");
        let long = format!("/home/{}", "项目abc".repeat(80));
        let slug = codebuddy_slug(&long);
        assert!(slug.len() < long.len() && slug.starts_with("home-"), "超长路径应截断加哈希：{slug}");
        assert_eq!(slug, codebuddy_slug(&long), "超长路径哈希稳定");
    }

    #[test]
    fn map_contains_verified_memory_paths_index_and_private_memory() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        let sub = repo.join("sub");
        let other = tmp.path().join("other");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(repo.join("AGENTS.md"), "# rules").unwrap();
        std::fs::write(repo.join("CODEBUDDY.md"), "# cb").unwrap();

        let store = Store::open(&tmp.path().join("index.sqlite")).unwrap();
        let native_a = tmp.path().join("native-a.jsonl");
        std::fs::write(&native_a, "{}\n").unwrap();
        let native_b = tmp.path().join("native-b.jsonl");
        std::fs::write(&native_b, "{}\n").unwrap();
        let native_other = tmp.path().join("native-other.jsonl");
        std::fs::write(&native_other, "{}\n").unwrap();

        let sa = session("codebuddy", "sess-a", &repo, &native_a, "2026-12-26T07:00:00+00:00");
        let mut sb = session("codebuddy", "sess-b", &sub, &native_b, "2026-12-25T07:00:00+00:00");
        sb.title = Some("子目录会话|含竖线".to_string());
        let s_hidden = session("codebuddy", "sess-hidden", &repo, &native_b, "2026-12-24T07:00:00+00:00");
        let s_gone = ActivitySession {
            source_missing: true,
            source_locator: tmp.path().join("missing.jsonl").to_string_lossy().into_owned(),
            ..session("codebuddy", "sess-gone", &repo, &native_b, "2026-12-23T07:00:00+00:00")
        };
        let s_other = session("codebuddy", "sess-other", &other, &native_other, "2026-12-26T06:00:00+00:00");
        store
            .replace_source("codebuddy", &[sa, sb, s_hidden, s_gone, s_other], None, "2026-12-26T07:30:00Z")
            .unwrap();

        {
            let conn_path = tmp.path().join("index.sqlite");
            let connection = rusqlite::Connection::open(&conn_path).unwrap();
            connection
                .execute(
                    "INSERT INTO session_overlays (source, session_id, hidden, updated_at) VALUES ('codebuddy', 'sess-hidden', 1, '2026-12-26T07:10:00Z')",
                    [],
                )
                .unwrap();
        }
        store
            .index_content(
                "codebuddy",
                "sess-a",
                &native_a.to_string_lossy(),
                1,
                1,
                1,
                &[ConversationMessage {
                    role: "assistant".to_string(),
                    text: "干净正文暗号_ALPHA".to_string(),
                    timestamp: None,
                    kind: "text".to_string(),
                }],
                false,
                "2026-12-26T07:05:00Z",
            )
            .unwrap();

        store
            .create_thread(&crate::models::ChatThread {
                id: "thread-linked".to_string(),
                source: "codebuddy".to_string(),
                title: "关联对话".to_string(),
                workdir: repo.to_string_lossy().into_owned(),
                created_at: "2026-12-26T07:00:00+00:00".to_string(),
                updated_at: "2026-12-26T07:00:00+00:00".to_string(),
                session_ref: None,
                mode: None,
                model: None,
                thinking: None,
                config: serde_json::Map::new(),
                parent_ref: None,
                overlay_ref: String::new(),
                pinned: false,
                emoji: None,
                last_read_timeline_seq: 0,
                last_turn_outcome: None,
                acp_session_id: Some("sess-b".to_string())})
            .unwrap();

        let slug = codebuddy_slug(repo.to_str().unwrap());
        let cb_mem = home.join(".codebuddy").join("projects").join(&slug).join("memory");
        std::fs::create_dir_all(&cb_mem).unwrap();
        std::fs::write(cb_mem.join("MEMORY.md"), "- 约定：用 pnpm").unwrap();

        let messages = vec![
            msg(1, "user", "最初需求：实现功能XYZ"),
            msg(2, "assistant", "初步结论：先看 abc.rs"),
            ChatMessage {
                attachments: vec![serde_json::json!({
                    "kind": "upload", "name": "thread-history.md", "path": "/tmp/x/thread-history.md", "mime": "text/markdown"
                })],
                text: "你刚接手本线程（此前由 a 处理）".to_string(),
                ..msg(3, "user", "你刚接手本线程（此前由 a 处理）")
            },
            msg(4, "system", "[compaction-point] 历史已达 200 条"),
            msg(5, "user", "最新补充要求QWE"),
        ];
        let hist = tmp.path().join("thread-history.md");
        std::fs::write(&hist, "# 会话全量记录").unwrap();

        let paths = build_switch_context(
            &store,
            &SwitchContextInput {
                thread_id: "t1",
                workdir: sub.to_string_lossy().as_ref(),
                project_root: Some(repo.to_string_lossy().as_ref()),
                memory_enabled: true,
                home_dir: &home,
                uploads_root: tmp.path(),
                messages: &messages,
                thread_history_path: Some(hist.clone()),
                outgoing: None,
            },
        )
        .unwrap();

        let map = std::fs::read_to_string(&paths.map_path).expect("地图文件应已写出");
        let index = std::fs::read_to_string(&paths.index_path).expect("索引文件应已写出");

        let proj_md = repo.join(".session-trail").join("PROJECT.md");
        let dec_md = repo.join(".session-trail").join("DECISIONS.md");
        let tasks_md = repo.join(".session-trail").join("TASKS.md");
        for p in [&proj_md, &dec_md, &tasks_md] {
            let s = p.to_string_lossy().to_string();
            assert!(map.contains(&s), "地图缺三件套路径 {s}");
        }
        assert!(map.contains(&repo.join("AGENTS.md").to_string_lossy().to_string()));
        assert!(map.contains(&repo.join("CODEBUDDY.md").to_string_lossy().to_string()));
        assert!(!map.contains(&repo.join("CLAUDE.md").to_string_lossy().to_string()), "不存在的规则文件不列");
        assert!(map.contains(&cb_mem.join("MEMORY.md").to_string_lossy().to_string()), "存在的 CodeBuddy 私有记忆列出");

        assert!(index.contains("sess-a") && index.contains("sess-b"));
        assert!(!index.contains("sess-hidden"), "隐藏会话不进索引：{index}");
        assert!(!index.contains("sess-gone"), "源文件丢失且无缓存会话不进索引：{index}");
        assert!(!index.contains("sess-other"), "其他项目会话不进索引：{index}");
        assert!(index.contains(&native_b.to_string_lossy().to_string()), "无缓存时给真实原始日志路径");
        let clean_line = index.lines().find(|l| l.contains("sess-a")).expect("有 sess-a 行");
        let clean_path = clean_line
            .split("干净正文: ")
            .nth(1)
            .and_then(|rest| rest.split(" | ").next())
            .expect("索引行有干净正文列");
        assert_ne!(clean_path, "未缓存");
        let clean_text = std::fs::read_to_string(clean_path.trim()).expect("干净正文文件可读");
        assert!(clean_text.contains("干净正文暗号_ALPHA"));

        let inline = extract_inline_section(&map).expect("内联段存在");
        assert!(inline.contains("最初需求：实现功能XYZ"));
        assert!(inline.contains("初步结论：先看 abc.rs"));
        assert!(inline.contains("最新补充要求QWE"));
        assert!(!inline.contains("你刚接手本线程"), "内联速览不得包含旧接手种子：{inline}");
        assert!(!inline.contains("compaction-point"));
        assert!(inline.contains(&proj_md.to_string_lossy().to_string()), "内联段直接带三件套路径");
        assert!(inline.contains(&paths.index_path.to_string_lossy().to_string()), "内联段带索引路径");
    }

    #[test]
    fn outgoing_native_sources_accumulate_across_switches_without_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let log1 = tmp.path().join("sess-1.jsonl");
        let log2 = tmp.path().join("sess-2.jsonl");
        std::fs::write(&log1, "{}\n").unwrap();
        std::fs::write(&log2, "{}\n").unwrap();
        let store = Store::open(&tmp.path().join("index.sqlite")).unwrap();
        store
            .replace_source(
                "kimi-code",
                &[session("kimi-code", "sid-1", &repo, &log1, "2026-12-26T06:00:00+00:00")],
                None,
                "2026-12-26T06:30:00Z",
            )
            .unwrap();
        store
            .replace_source(
                "claude-code",
                &[session("claude-code", "sid-2", &repo, &log2, "2026-12-26T07:00:00+00:00")],
                None,
                "2026-12-26T07:30:00Z",
            )
            .unwrap();

        let workdir_str = repo.to_string_lossy().into_owned();
        let first = SwitchContextInput {
            thread_id: "t1",
            workdir: workdir_str.as_str(),
            project_root: Some(workdir_str.as_str()),
            memory_enabled: true,
            home_dir: tmp.path(),
            uploads_root: tmp.path(),
            messages: &[],
            thread_history_path: None,
            outgoing: Some(OutgoingSession {
                source: "kimi-code".to_string(),
                session_id: Some("sid-1".to_string()),
                session_ref: Some("sid-1".to_string()),
            }),
        };
        build_switch_context(&store, &first).unwrap();
        let p_dup = build_switch_context(&store, &first).unwrap();
        let map1 = std::fs::read_to_string(&p_dup.map_path).unwrap();
        let sidecar: Vec<serde_json::Value> = serde_json::from_str(
            &std::fs::read_to_string(tmp.path().join("t1").join("context-sources.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(sidecar.len(), 1, "同一卸任原生会话重复传入只记一条 sidecar：{map1}");
        let list_section = map1.split("## 本线程历任原生底稿与历史附件").nth(1).unwrap_or("");
        assert_eq!(count_occurrences(list_section, &log1.to_string_lossy()), 1);

        let second = SwitchContextInput {
            thread_id: "t1",
            workdir: workdir_str.as_str(),
            project_root: Some(workdir_str.as_str()),
            memory_enabled: true,
            home_dir: tmp.path(),
            uploads_root: tmp.path(),
            messages: &[],
            thread_history_path: None,
            outgoing: Some(OutgoingSession {
                source: "claude-code".to_string(),
                session_id: Some("sid-2".to_string()),
                session_ref: Some("sid-2".to_string()),
            }),
        };
        let p2 = build_switch_context(&store, &second).unwrap();
        let map2 = std::fs::read_to_string(&p2.map_path).unwrap();
        assert!(map2.contains(&log1.to_string_lossy().to_string()), "第二次切换后仍保留第一次原生底稿路径");
        assert!(map2.contains(&log2.to_string_lossy().to_string()), "第二次切换记录第二次原生底稿路径");
        let inline2 = extract_inline_section(&map2).unwrap();
        assert!(inline2.contains(&log1.to_string_lossy().to_string()) && inline2.contains(&log2.to_string_lossy().to_string()));
    }

    /// 换 agent 时必须把「各 agent 在本项目的记忆与历史位置」落盘并写进地图：
    /// 新 agent 最大的短板就是不知道别的 agent 把记忆与历史放在哪。
    #[test]
    fn switch_context_writes_project_agent_index_and_points_to_it() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let store = Store::open(&tmp.path().join("index.sqlite")).unwrap();
        let log = repo.join("native-a.jsonl");
        std::fs::write(&log, "{}\n").unwrap();
        store
            .replace_source(
                "codebuddy",
                &[session(
                    "codebuddy",
                    "sess-a",
                    &repo,
                    &log,
                    "2026-12-30T10:00:00Z",
                )],
                None,
                "now",
            )
            .unwrap();

        let repo_str = repo.to_string_lossy().into_owned();
        let paths = build_switch_context(
            &store,
            &SwitchContextInput {
                thread_id: "t-idx",
                workdir: &repo_str,
                project_root: Some(&repo_str),
                memory_enabled: true,
                home_dir: &home,
                uploads_root: tmp.path(),
                messages: &[],
                thread_history_path: None,
                outgoing: None,
            },
        )
        .unwrap();

        let index_path = repo.join(".session-trail").join("agent-index.md");
        assert!(index_path.is_file(), "换 agent 应在项目记忆目录生成位置索引");
        let map = std::fs::read_to_string(&paths.map_path).unwrap();
        assert!(
            map.contains("各 Agent 在本项目的记忆与历史位置"),
            "地图应带各 agent 位置段：{map}"
        );
        assert!(
            map.contains(&index_path.to_string_lossy().to_string()),
            "地图应指向索引文件：{map}"
        );
        let inline = extract_inline_section(&map).unwrap();
        assert!(
            inline.contains("各 Agent 在本项目的记忆与历史位置"),
            "内联速览应带各 agent 位置段：{inline}"
        );
        assert!(
            inline.contains(&log.to_string_lossy().to_string()),
            "内联速览应给出真实底稿路径：{inline}"
        );
    }

    #[test]
    fn non_project_workdir_does_not_scan_subtree_or_create_memory_files() {
        let tmp = tempfile::tempdir().unwrap();
        let cwd = tmp.path().join("plain-dir");
        let sub = cwd.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let log_root = tmp.path().join("cwd.jsonl");
        let log_sub = tmp.path().join("sub.jsonl");
        std::fs::write(&log_root, "{}\n").unwrap();
        std::fs::write(&log_sub, "{}\n").unwrap();
        let store = Store::open(&tmp.path().join("index.sqlite")).unwrap();
        store
            .replace_source(
                "kimi-code",
                &[
                    session("kimi-code", "cwd-sess", &cwd, &log_root, "2026-12-26T07:00:00+00:00"),
                    session("kimi-code", "sub-sess", &sub, &log_sub, "2026-12-26T07:10:00+00:00"),
                ],
                None,
                "2026-12-26T07:30:00Z",
            )
            .unwrap();

        let paths = build_switch_context(
            &store,
            &SwitchContextInput {
                thread_id: "t-nonproj",
                workdir: cwd.to_string_lossy().as_ref(),
                project_root: None,
                memory_enabled: true,
                home_dir: tmp.path(),
                uploads_root: tmp.path(),
                messages: &[],
                thread_history_path: None,
                outgoing: None,
            },
        )
        .unwrap();
        let index = std::fs::read_to_string(&paths.index_path).unwrap();
        assert!(index.contains("cwd-sess"));
        assert!(!index.contains("sub-sess"), "未归属普通目录不扫子目录会话：{index}");
        assert!(!cwd.join(".session-trail").exists(), "project_root=None 时不自动建记忆目录");
    }
}

#[cfg(test)]
mod raw_locator_tests {
    use super::*;

    #[test]
    fn kimi_state_json_resolves_wire_log_and_db_locator_not_grep_target() {
        let tmp = tempfile::tempdir().unwrap();
        let sess_dir = tmp.path().join("wd_1").join("sid-1");
        let agents = sess_dir.join("agents").join("main");
        std::fs::create_dir_all(&agents).unwrap();
        let state = sess_dir.join("state.json");
        let wire = agents.join("wire.jsonl");
        std::fs::write(&state, "{}").unwrap();
        std::fs::write(&wire, "{\"type\":\"x\"}\n").unwrap();
        let state_s = state.to_string_lossy().into_owned();

        assert_eq!(
            raw_text_transcript("kimi-code", &state_s),
            Some(wire.to_string_lossy().into_owned()),
            "Kimi 的 state.json 应解析到同级 agents/main/wire.jsonl"
        );

        let db = tmp.path().join("codebuddy-or-minimax.db");
        std::fs::write(&db, b"SQLite format 3\0binary").unwrap();
        assert_eq!(
            raw_text_transcript("minimax-code", &db.to_string_lossy()),
            None,
            "SQLite 数据库不能当作可直接 Grep 的文本底稿"
        );
    }
}


#[cfg(test)]
mod unscanned_outgoing_tests {
    use super::*;

    #[test]
    fn kimi_outgoing_located_on_disk_before_scanner_indexes_it() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let sid = "session-unscanned-99";
        let agents_main = home.join(".kimi-code").join("sessions").join("wd_abc").join(sid).join("agents").join("main");
        std::fs::create_dir_all(&agents_main).unwrap();
        let wire = agents_main.join("wire.jsonl");
        std::fs::write(&wire, "{\"type\":\"x\"}\n").unwrap();
        std::fs::write(agents_main.parent().unwrap().parent().unwrap().join("state.json"), "{}").unwrap();

        // store 里完全没有任何 sessions 行（模拟刚聊完还没被扫描）
        let store = Store::open(&tmp.path().join("index.sqlite")).unwrap();
        let cwd = tmp.path().to_string_lossy().into_owned();
        let paths = build_switch_context(
            &store,
            &SwitchContextInput {
                thread_id: "t-1",
                workdir: &cwd,
                project_root: None,
                memory_enabled: false,
                home_dir: &home,
                uploads_root: tmp.path(),
                messages: &[],
                thread_history_path: None,
                outgoing: Some(OutgoingSession {
                    source: "kimi-code".to_string(),
                    session_id: Some(sid.to_string()),
                    session_ref: None,
                }),
            },
        )
        .unwrap();
        let map = std::fs::read_to_string(&paths.map_path).unwrap();
        let inline = extract_inline_section(&map).unwrap();
        assert!(inline.contains(&wire.to_string_lossy().to_string()), "未扫描入库时也应定位到磁盘 wire.jsonl：{inline}");
    }
}
