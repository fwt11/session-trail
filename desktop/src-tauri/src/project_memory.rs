//! project_memory.py 的 Rust 对应物：项目记忆三件套 + AGENTS.md 桥接段。
//!
//! 写入纪律：只在交接时初始化（源素材填充）与追加 TASKS 增量；
//! 不做回合结束的 record turn（第二版再上）。
//! 目录约定：新建统一使用 `.session-trail/`；若已有 `session-trail/` 则沿用。

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub const MEMORY_DIR: &str = ".session-trail";
pub const LEGACY_MEMORY_DIR: &str = "session-trail";
pub const PROJECT_FILE: &str = "PROJECT.md";
pub const DECISIONS_FILE: &str = "DECISIONS.md";
pub const TASKS_FILE: &str = "TASKS.md";

pub const BRIDGE_BEGIN: &str = "<!-- session-trail:project-memory begin -->";
pub const BRIDGE_END: &str = "<!-- session-trail:project-memory end -->";
pub const NATIVE_MEMORY_FILES: &[&str] = &["AGENTS.md", "CLAUDE.md", "KIMI.md"];

/// resolve_memory_dir：优先 `.session-trail/`，不存在时兼容旧 `session-trail/`
pub fn resolve_memory_dir(workdir: &Path) -> PathBuf {
    let primary = workdir.join(MEMORY_DIR);
    if primary.is_dir() {
        return primary;
    }
    let legacy = workdir.join(LEGACY_MEMORY_DIR);
    if legacy.is_dir() {
        return legacy;
    }
    primary
}

fn fmt_now() -> String {
    chrono::Utc::now().format("%Y-%m-%d %H:%M UTC").to_string()
}

/// 交接驱动的三件套初始化：不存在才创建（绝不覆盖用户已有记忆）。
/// 返回新建文件路径列表。
pub fn initialize_memory(workdir: &Path, source_label: &str, brief: &str) -> Vec<PathBuf> {
    let created = ensure_memory_files(workdir, source_label);
    let base = resolve_memory_dir(workdir);
    let project_path = base.join(PROJECT_FILE);
    // 首次创建时把来源简报写进 PROJECT.md（已存在则不覆盖用户内容）
    if created.iter().any(|path| path == &project_path) {
        append_source_brief(workdir, brief);
    }
    created
}

/// 只建三件套文件，不写来源简报。
///
/// 交接/视图要先有文件，简报里的「记忆与计划文件」清单才列得出东西——
/// 顺序反了的话，首次交接的简报里那份清单是空的。
pub fn ensure_memory_files(workdir: &Path, source_label: &str) -> Vec<PathBuf> {
    let base = resolve_memory_dir(workdir);
    let _ = std::fs::create_dir_all(&base);
    let mut created: Vec<PathBuf> = Vec::new();

    let project_path = base.join(PROJECT_FILE);
    if !project_path.exists() {
        let content = format!(
            "# 项目状态\n\n\
             - 初始化：{}（由 {} 创建）\n\
             - 来源会话简报见交接线程附件\n\n\
             ## 当前状态\n\n（由接管 agent 在了解现状后更新）\n\n\
             ## 下一步\n\n（待补充）\n",
            fmt_now(),
            source_label
        );
        if std::fs::write(&project_path, content).is_ok() {
            created.push(project_path);
        }
    }

    let decisions_path = base.join("DECISIONS.md");
    if !decisions_path.exists() {
        let content = format!(
            "# 项目决定\n\n\
             <!-- append-only：新决定追加在末尾，旧决定不删除 -->\n\n\
             - {} 项目记忆初始化（来源：{} 交接）\n",
            fmt_now(),
            source_label
        );
        if std::fs::write(&decisions_path, content).is_ok() {
            created.push(decisions_path);
        }
    }

    let tasks_path = base.join(TASKS_FILE);
    if !tasks_path.exists() {
        let content = "# 待办\n\n<!-- 语法：- [ ] 待办 / - [x] 已完成 / - [!] 受阻: 原因 -->\n\n";
        if std::fs::write(&tasks_path, content).is_ok() {
            created.push(tasks_path);
        }
    }
    created
}

/// 把来源简报追加进 PROJECT.md 的「## 来源简报」小节（已有则不重复写、不覆盖）
pub fn append_source_brief(workdir: &Path, brief: &str) -> bool {
    let excerpt: String = brief.trim().chars().take(12000).collect();
    if excerpt.is_empty() {
        return false;
    }
    let project_path = resolve_memory_dir(workdir).join(PROJECT_FILE);
    let Ok(mut content) = std::fs::read_to_string(&project_path) else {
        return false;
    };
    if content.contains("## 来源简报") {
        return false;
    }
    content = format!("{}\n## 来源简报\n\n{excerpt}\n", content.trim_end_matches('\n'));
    std::fs::write(&project_path, content).is_ok()
}

fn bridge_block(dir_name: &str) -> String {
    format!(
        "{}\n\
         ## 项目记忆（session-trail 维护）\n\n\
         以下文件是本项目的权威记忆，任务开始时请先阅读，状态变化时同步更新：\n\n\
         - 项目状态：`{}/PROJECT.md`\n\
         - 已有决定：`{}/DECISIONS.md`\n\
         - 任务清单：`{}/TASKS.md`\n\
         - 各 Agent 在本项目的记忆与历史位置索引：`{}/{}`（换了 agent 也要先看：它只知道自己那点原生记忆）\n\
         {}\n",
        BRIDGE_BEGIN,
        dir_name,
        dir_name,
        dir_name,
        dir_name,
        crate::agent_index::INDEX_FILE,
        BRIDGE_END
    )
}

fn bridge_action(path: &Path, name: &str, block: &str, create_missing: bool) -> String {
    if !path.exists() {
        if !create_missing {
            return "skipped".to_string();
        }
        let content = format!("# {}\n\n{}\n", name, block);
        return match std::fs::write(path, content) {
            Ok(()) => "created".to_string(),
            Err(error) => format!("error: {error}"),
        };
    }
    match std::fs::read_to_string(path) {
        Ok(mut content) => {
            let begin = content.find(BRIDGE_BEGIN);
            let end = content.find(BRIDGE_END);
            let action = if let (Some(begin), Some(end)) = (begin, end) {
                content = format!("{}{}{}", &content[..begin], block, &content[end + BRIDGE_END.len()..]);
                "updated"
            } else {
                content = format!("{}\n\n{}\n", content.trim_end_matches('\n'), block);
                "appended"
            };
            if std::fs::write(path, content).is_err() {
                "error: write failed".to_string()
            } else {
                action.to_string()
            }
        }
        Err(error) => format!("error: {error}"),
    }
}

fn sync_native_memory_inner(workdir: &Path, create_missing: bool) -> Map<String, Value> {
    let mut actions = Map::new();
    if !workdir.is_dir() {
        return actions;
    }
    let memory_dir = resolve_memory_dir(workdir);
    let dir_name = memory_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| MEMORY_DIR.to_string());
    let block = bridge_block(&dir_name);
    for name in NATIVE_MEMORY_FILES {
        let path = workdir.join(name);
        let action = bridge_action(&path, name, &block, create_missing);
        actions.insert(name.to_string(), Value::from(action));
    }
    actions
}

/// sync_native_memory：把三件套引用段注入/更新各 agent 原生记忆文件（缺失则创建）。
/// 返回 {file: action}。
pub fn sync_native_memory(workdir: &Path) -> Map<String, Value> {
    sync_native_memory_inner(workdir, true)
}

pub const FILE_NAMES: [&str; 3] = [PROJECT_FILE, DECISIONS_FILE, TASKS_FILE];
pub const MAX_MEMORY_FILE_BYTES: usize = 512 * 1024;

fn memory_file_entry(path: &Path, name: &str) -> Value {
    let exists = path.is_file();
    let content = if exists {
        std::fs::read(path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default()
    } else {
        String::new()
    };
    let mtime_ms: Option<i64> = path
        .metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64);
    serde_json::json!({
        "name": name,
        "path": path.to_string_lossy(),
        "content": content,
        "exists": exists,
        "mtime_ms": mtime_ms,
    })
}

pub fn read_memory_files(workdir: &Path) -> Vec<Value> {
    let base = resolve_memory_dir(workdir);
    FILE_NAMES
        .iter()
        .map(|name| memory_file_entry(&base.join(name), name))
        .collect()
}

pub fn write_memory_file(
    workdir: &Path,
    file_name: &str,
    content: &str,
) -> Result<Value, &'static str> {
    if !FILE_NAMES.contains(&file_name) {
        return Err("invalid file name");
    }
    if !workdir.is_dir() {
        return Err("workdir does not exist");
    }
    if content.len() > MAX_MEMORY_FILE_BYTES {
        return Err("content too large");
    }
    let base = resolve_memory_dir(workdir);
    if std::fs::create_dir_all(&base).is_err() {
        return Err("write failed");
    }
    let target = base.join(file_name);
    let tmp = base.join(format!(".tmp-{}-{}", uuid::Uuid::new_v4().simple(), file_name));
    if std::fs::write(&tmp, content.as_bytes()).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err("write failed");
    }
    if std::fs::rename(&tmp, &target).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err("write failed");
    }
    Ok(memory_file_entry(&target, file_name))
}

pub fn sync_native_memory_existing(workdir: &Path) -> Map<String, Value> {
    sync_native_memory_inner(workdir, false)
}

pub fn ensure_project_memory(workdir: &Path) -> (Vec<String>, Map<String, Value>) {
    let created: Vec<String> = initialize_memory(workdir, "项目对话", "")
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let bridge = sync_native_memory_existing(workdir);
    (created, bridge)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_read_write_whitelist_size_and_atomicity() {
        let dir = tempfile::tempdir().unwrap();
        let wd = dir.path();

        let initial = read_memory_files(wd);
        assert_eq!(initial.len(), 3);
        assert!(initial.iter().all(|f| f["exists"] == false && f["content"] == "" && f["mtime_ms"].is_null()));
        assert_eq!(initial[0]["name"], "PROJECT.md");

        let entry = write_memory_file(wd, "PROJECT.md", "你好\n\n## 当前状态\n测试通过").unwrap();
        assert_eq!(entry["exists"], true);
        assert_eq!(entry["content"], "你好\n\n## 当前状态\n测试通过");
        assert!(entry["mtime_ms"].is_i64());
        let read_back = read_memory_files(wd);
        assert_eq!(read_back[0]["content"], entry["content"]);

        assert!(write_memory_file(wd, "../AGENTS.md", "bad").is_err());
        assert!(write_memory_file(wd, "HANDOFF.md", "bad").is_err());
        assert!(write_memory_file(wd, "sub/PROJECT.md", "bad").is_err());
        assert!(!wd.join("AGENTS.md").exists(), "路径穿越文件名绝不能落盘");

        let too_big = "x".repeat(MAX_MEMORY_FILE_BYTES + 1);
        assert_eq!(
            write_memory_file(wd, "PROJECT.md", &too_big),
            Err("content too large"),
            "超 512KB 必须拒绝"
        );
        assert_eq!(
            read_memory_files(wd)[0]["content"],
            "你好\n\n## 当前状态\n测试通过",
            "写失败时旧文件内容不得被清空或半截覆盖"
        );

        let missing = wd.join("does-not-exist");
        assert_eq!(
            write_memory_file(&missing, "PROJECT.md", "x"),
            Err("workdir does not exist")
        );
    }

    #[test]
    fn ensure_memory_idempotent_and_never_creates_unrequested_native_files() {
        let dir = tempfile::tempdir().unwrap();
        let wd = dir.path();
        std::fs::write(wd.join("AGENTS.md"), "# 自定义规则\n\n保留我\n").unwrap();

        let (created, bridge) = ensure_project_memory(wd);
        assert_eq!(created.len(), 3, "首次初始化应新建三件套");
        for name in FILE_NAMES {
            assert!(wd.join(MEMORY_DIR).join(name).is_file(), "{name} 应存在");
        }
        let agents = std::fs::read_to_string(wd.join("AGENTS.md")).unwrap();
        assert!(agents.contains("保留我"), "用户原生 AGENTS.md 内容必须保留");
        assert!(agents.contains(BRIDGE_BEGIN) && agents.contains(".session-trail/PROJECT.md"));
        assert_eq!(bridge.get("CLAUDE.md").and_then(Value::as_str), Some("skipped"));
        assert!(!wd.join("CLAUDE.md").exists(), "自动初始化绝不主动新建 CLAUDE.md");
        assert!(!wd.join("KIMI.md").exists(), "自动初始化绝不主动新建 KIMI.md");

        write_memory_file(wd, "PROJECT.md", "用户改过的状态").unwrap();
        let (created_second, _) = ensure_project_memory(wd);
        assert!(created_second.is_empty(), "第二次初始化不应重复新建");
        assert_eq!(read_memory_files(wd)[0]["content"], "用户改过的状态", "已有文件绝不覆盖");

        let agents_second = std::fs::read_to_string(wd.join("AGENTS.md")).unwrap();
        assert_eq!(
            agents_second.matches(BRIDGE_BEGIN).count(),
            1,
            "重复桥接只原位更新标记段，不重复追加"
        );

        sync_native_memory(wd);
        assert!(wd.join("CLAUDE.md").is_file() && wd.join("KIMI.md").is_file(), "显式完整桥接才创建缺失文件");
    }
}

// ---- 结构化任务（TASKS.md 为唯一真相源）----

use serde::Serialize;

pub const TASK_LINK_PREFIX: &str = "<!-- thread:";
const TASK_NOTE_PREFIX: &str = "- 最近结论(";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskItem {
    /// 文件中的 1-based 行号（写回时的定位依据）
    pub line_no: usize,
    pub status: String,
    pub text: String,
    pub thread_id: Option<String>,
    /// 关联任务下方回写的最近结论（不含行号）
    pub last_conclusion: Option<String>,
}

pub fn parse_task_line(line_no: usize, line: &str) -> Option<TaskItem> {
    let trimmed = line.trim_start();
    let mut chars = trimmed.chars();
    let bullet = chars.next()?;
    if bullet != '-' && bullet != '*' {
        return None;
    }
    if chars.next()? != ' ' {
        return None;
    }
    if chars.next()? != '[' {
        return None;
    }
    let mark = chars.next()?;
    if chars.next()? != ']' {
        return None;
    }
    let status = match mark {
        ' ' => "todo",
        'x' | 'X' => "done",
        '!' => "blocked",
        _ => return None,
    };
    if chars.next()? != ' ' {
        return None;
    }
    let rest: String = chars.collect();
    let rest_trimmed = rest.trim_end();
    let mut text = rest_trimmed.to_string();
    let mut thread_id = None;
    if let Some(start) = rest_trimmed.rfind(TASK_LINK_PREFIX) {
        if let Some(rel_end) = rest_trimmed[start..].find("-->") {
            let end = start + rel_end + 3;
            if end == rest_trimmed.len() {
                let id_start = start + TASK_LINK_PREFIX.len();
                let raw_id = rest_trimmed[id_start..start + rel_end].trim();
                if !raw_id.is_empty()
                    && raw_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    thread_id = Some(raw_id.to_string());
                    text = rest_trimmed[..start].trim_end().to_string();
                }
            }
        }
    }
    if text.is_empty() {
        return None;
    }
    Some(TaskItem {
        line_no,
        status: status.to_string(),
        text,
        thread_id,
        last_conclusion: None,
    })
}

fn strip_thread_marker(line: &str) -> String {
    if let Some(start) = line.rfind(TASK_LINK_PREFIX) {
        if line[start..].contains("-->") {
            let end = start + line[start..].find("-->").unwrap() + 3;
            if line[end..].trim().is_empty() {
                return line[..start].trim_end().to_string();
            }
        }
    }
    line.to_string()
}

fn read_task_lines(workdir: &Path) -> Vec<String> {
    std::fs::read_to_string(resolve_memory_dir(workdir).join(TASKS_FILE))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn write_task_lines(workdir: &Path, lines: &[String]) -> Result<(), &'static str> {
    let mut content = lines.join("\n");
    content.push('\n');
    write_memory_file(workdir, TASKS_FILE, &content).map(|_| ())
}

pub fn read_tasks(workdir: &Path) -> Vec<TaskItem> {
    let lines = read_task_lines(workdir);
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(mut task) = parse_task_line(i + 1, line) {
            let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
            let child_indent = format!("{indent} ");
            for sub in lines.iter().skip(i + 1) {
                if !sub.starts_with(&child_indent) && !sub.starts_with('\t') {
                    break;
                }
                let trimmed_sub = sub.trim_start();
                if trimmed_sub.starts_with("- 最近结论") {
                    let Some(pos) = trimmed_sub.find("最近结论") else {
                        continue;
                    };
                    let rest = &trimmed_sub[pos + "最近结论".len()..];
                    let rest = rest.trim_start().trim_start_matches(['(', '（']);
                    let after_paren = rest
                        .find('）')
                        .map(|p| &rest[p + '）'.len_utf8()..])
                        .or_else(|| rest.find(')').map(|p| &rest[p + 1..]));
                    let summary = match after_paren {
                        Some(s) => s,
                        None => rest,
                    };
                    let summary = summary
                        .trim_start()
                        .trim_start_matches(['：', ':'])
                        .trim();
                    if !summary.is_empty() {
                        task.last_conclusion = Some(summary.to_string());
                    }
                }
            }
            out.push(task);
        }
    }
    out
}

pub fn tasks_payload(workdir: &Path) -> Value {
    let path = resolve_memory_dir(workdir).join(TASKS_FILE);
    let exists = path.is_file();
    let mtime_ms: Option<i64> = path
        .metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64);
    let tasks = read_tasks(workdir);
    let todo = tasks.iter().filter(|t| t.status == "todo").count();
    let done = tasks.iter().filter(|t| t.status == "done").count();
    let blocked = tasks.iter().filter(|t| t.status == "blocked").count();
    serde_json::json!({
        "exists": exists,
        "path": path.to_string_lossy(),
        "mtime_ms": mtime_ms,
        "tasks": tasks,
        "counts": { "todo": todo, "done": done, "blocked": blocked },
    })
}

fn clean_task_text(text: &str) -> Result<String, &'static str> {
    let cleaned: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned: String = cleaned.chars().take(500).collect();
    if cleaned.is_empty() {
        return Err("task text required");
    }
    if cleaned.contains("<!--") || cleaned.contains("-->") {
        return Err("invalid task text");
    }
    Ok(cleaned)
}

pub fn add_task(workdir: &Path, text: &str) -> Result<TaskItem, &'static str> {
    let clean = clean_task_text(text)?;
    if !workdir.is_dir() {
        return Err("workdir does not exist");
    }
    if !resolve_memory_dir(workdir).join(TASKS_FILE).is_file() {
        ensure_project_memory(workdir);
    }
    let mut lines = read_task_lines(workdir);
    let indent = "- [ ] ";
    lines.push(format!("{indent}{clean}"));
    write_task_lines(workdir, &lines)?;
    Ok(parse_task_line(lines.len(), lines.last().unwrap()).unwrap())
}

fn locate_task_line(lines: &[String], line_no: usize) -> Result<usize, &'static str> {
    if line_no == 0 || line_no > lines.len() {
        return Err("task_not_found");
    }
    let idx = line_no - 1;
    if parse_task_line(line_no, &lines[idx]).is_none() {
        return Err("task_not_found");
    }
    Ok(idx)
}

fn status_symbol(status: &str) -> Result<char, &'static str> {
    match status {
        "todo" => Ok(' '),
        "done" => Ok('x'),
        "blocked" => Ok('!'),
        _ => Err("invalid status"),
    }
}

fn set_line_status_symbol(line: &str, symbol: char) -> String {
    let byte_offset = line.len() - line.trim_start().len();
    let rel = &line[byte_offset..];
    let bracket = rel.find('[').unwrap_or(2);
    let pos = byte_offset + bracket + 1;
    if pos < line.len() {
        let mut out = String::with_capacity(line.len());
        out.push_str(&line[..pos]);
        out.push(symbol);
        out.push_str(&line[pos + 1..]);
        out
    } else {
        line.to_string()
    }
}

pub fn set_task_status(
    workdir: &Path,
    line_no: usize,
    expected_text: Option<&str>,
    status: &str,
) -> Result<TaskItem, &'static str> {
    let symbol = status_symbol(status)?;
    let mut lines = read_task_lines(workdir);
    let idx = locate_task_line(&lines, line_no)?;
    let current = parse_task_line(line_no, &lines[idx]).unwrap();
    if let Some(expected) = expected_text {
        if current.text != expected {
            return Err("tasks_changed");
        }
    }
    lines[idx] = set_line_status_symbol(&lines[idx], symbol);
    write_task_lines(workdir, &lines)?;
    Ok(parse_task_line(line_no, &lines[idx]).unwrap())
}

pub fn edit_task(
    workdir: &Path,
    line_no: usize,
    expected_text: Option<&str>,
    new_text: &str,
) -> Result<TaskItem, &'static str> {
    let clean = clean_task_text(new_text)?;
    let mut lines = read_task_lines(workdir);
    let idx = locate_task_line(&lines, line_no)?;
    let current = parse_task_line(line_no, &lines[idx]).unwrap();
    if let Some(expected) = expected_text {
        if current.text != expected {
            return Err("tasks_changed");
        }
    }
    let line = &lines[idx];
    let close_bracket = line.find(']').ok_or("task_not_found")?;
    let head = &line[..close_bracket + 1];
    let suffix = if let Some(start) = line.rfind(TASK_LINK_PREFIX) {
        format!(" {}", &line[start..])
    } else {
        String::new()
    };
    lines[idx] = format!("{head} {clean}{suffix}");
    write_task_lines(workdir, &lines)?;
    Ok(parse_task_line(line_no, &lines[idx]).unwrap())
}

pub fn remove_task(
    workdir: &Path,
    line_no: usize,
    expected_text: Option<&str>,
) -> Result<(), &'static str> {
    let mut lines = read_task_lines(workdir);
    let idx = locate_task_line(&lines, line_no)?;
    let current = parse_task_line(line_no, &lines[idx]).unwrap();
    if let Some(expected) = expected_text {
        if current.text != expected {
            return Err("tasks_changed");
        }
    }
    lines.remove(idx);
    write_task_lines(workdir, &lines)?;
    Ok(())
}

pub fn link_task_to_thread(
    workdir: &Path,
    line_no: usize,
    thread_id: &str,
) -> Result<TaskItem, &'static str> {
    if thread_id.is_empty()
        || !thread_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("invalid thread id");
    }
    let mut lines = read_task_lines(workdir);
    let idx = locate_task_line(&lines, line_no)?;
    let base = strip_thread_marker(&lines[idx]);
    lines[idx] = format!("{base} {TASK_LINK_PREFIX}{thread_id} -->");
    write_task_lines(workdir, &lines)?;
    Ok(parse_task_line(line_no, &lines[idx]).unwrap())
}

/// 回合收束回写：把该线程最近结论写进关联任务的子条目（原地替换上一次结论，不无限追加）。
/// 不改勾选状态——一次回合结束不等于任务已被验证完成，勾选由用户确认。
pub fn writeback_task_conclusion(workdir: &Path, thread_id: &str, summary: &str) -> bool {
    let clean: String = summary
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(240)
        .collect();
    if clean.is_empty() {
        return false;
    }
    let mut lines = read_task_lines(workdir);
    let Some(idx) = (0..lines.len()).find(|i| {
        parse_task_line(i + 1, &lines[*i])
            .and_then(|t| t.thread_id)
            .as_deref()
            == Some(thread_id)
    }) else {
        return false;
    };
    let parent_indent: String = lines[idx]
        .chars()
        .take_while(|c| c.is_whitespace())
        .collect();
    let child_prefix = format!("{parent_indent}  {TASK_NOTE_PREFIX}");
    let mut remove_idx: Vec<usize> = Vec::new();
    let mut j = idx + 1;
    while j < lines.len() {
        if lines[j].starts_with(&child_prefix) {
            remove_idx.push(j);
            j += 1;
        } else if lines[j].starts_with(&format!("{parent_indent}  ")) && !lines[j].trim_start().starts_with("- [") {
            // 跳过任务下方其它非勾选缩进子行（保持相对位置，结论放最前）
            j += 1;
        } else {
            break;
        }
    }
    for i in remove_idx.into_iter().rev() {
        lines.remove(i);
    }
    let stamp = chrono::Local::now().format("%m-%d %H:%M").to_string();
    let note_line = format!("{child_prefix}{stamp}）：{clean}");
    lines.insert(idx + 1, note_line);
    write_task_lines(workdir, &lines).is_ok()
}

#[cfg(test)]
mod task_tests {
    use super::*;

    #[test]
    fn tasks_parse_mutate_guard_link_and_writeback() {
        let dir = tempfile::tempdir().unwrap();
        let wd = dir.path();
        ensure_project_memory(wd);
        let initial = read_tasks(wd);
        assert_eq!(initial.len(), 0, "新模板不预置占位待办，HTML 注释里的语法示例也不被解析成任务");

        let t1 = add_task(wd, "实现登录\n修复 token 刷新").unwrap();
        assert_eq!(t1.text, "实现登录 修复 token 刷新", "任务文本内换行折叠为空格");
        let t2 = add_task(wd, "补端到端测试").unwrap();
        assert!(t2.line_no > t1.line_no);

        assert_eq!(
            set_task_status(wd, t1.line_no, Some("过期文本"), "done"),
            Err("tasks_changed"),
            "expected_text 不一致时拒绝盲写"
        );
        let done = set_task_status(wd, t1.line_no, Some(&t1.text), "done").unwrap();
        assert_eq!(done.status, "done");
        let blocked = set_task_status(wd, t2.line_no, Some(&t2.text), "blocked").unwrap();
        assert_eq!(blocked.status, "blocked");
        assert_eq!(
            set_task_status(wd, t1.line_no, None, "bad-status"),
            Err("invalid status"),
            "非法状态枚举被拒绝"
        );

        let linked = link_task_to_thread(wd, t2.line_no, "abc123def456").unwrap();
        assert_eq!(linked.thread_id.as_deref(), Some("abc123def456"));
        let linked2 = link_task_to_thread(wd, t2.line_no, "zzz999888777").unwrap();
        assert_eq!(linked2.thread_id.as_deref(), Some("zzz999888777"), "重复派单替换旧 thread 标记而不叠加");

        let edited = edit_task(wd, t2.line_no, None, "补端到端测试（含浏览器截图）").unwrap();
        assert_eq!(edited.thread_id.as_deref(), Some("zzz999888777"), "编辑文本保留 thread 关联标记");
        assert_eq!(edited.text, "补端到端测试（含浏览器截图）");

        assert!(writeback_task_conclusion(wd, "zzz999888777", "第一版 已完成\n验证通过"));
        assert!(writeback_task_conclusion(wd, "zzz999888777", "第二版 已修复边界问题"));
        let raw = std::fs::read_to_string(resolve_memory_dir(wd).join(TASKS_FILE)).unwrap();
        assert_eq!(raw.matches(TASK_NOTE_PREFIX).count(), 1, "同一任务结论原地更新不刷屏");
        assert!(raw.contains("第二版 已修复边界问题") && !raw.contains("第一版"));
        assert!(!writeback_task_conclusion(wd, "unlinked-thread", "无关线程"), "未关联任务不回写");

        let after = tasks_payload(wd);
        assert_eq!(after["counts"]["todo"], 0);
        let tasks_vec = read_tasks(wd);
        let t2_loaded = tasks_vec.iter().find(|t| t.line_no == t2.line_no).unwrap();
        assert_eq!(t2_loaded.last_conclusion.as_deref(), Some("第二版 已修复边界问题"), "结构化任务携带最近结论");
        assert_eq!(after["counts"]["done"], 1);
        assert_eq!(after["counts"]["blocked"], 1);

        remove_task(wd, t2.line_no, Some("补端到端测试（含浏览器截图）")).unwrap();
        assert_eq!(read_tasks(wd).len(), 1, "只剩已完成的 t1");
        assert_eq!(
            remove_task(wd, 999, None),
            Err("task_not_found"),
            "越界行号安全返回错误"
        );
    }
    #[test]
    fn initialize_memory_writes_brief_once_without_overwriting_existing() {
        let dir = tempfile::tempdir().unwrap();
        let wd = dir.path();
        let brief = "源会话正在做项目中心改造，已完成身份层，下一步补任务面板。";
        let created = initialize_memory(wd, "kimi-code s1", brief);
        assert_eq!(created.len(), 3);
        let p1 = std::fs::read_to_string(resolve_memory_dir(wd).join(PROJECT_FILE)).unwrap();
        assert!(p1.contains("## 来源简报") && p1.contains(brief), "初始化时把简报写入 PROJECT.md 而非丢弃");
        std::fs::write(resolve_memory_dir(wd).join(PROJECT_FILE), "用户改过的 PROJECT").unwrap();
        let again = initialize_memory(wd, "kimi-code s1", brief);
        assert!(again.is_empty());
        assert_eq!(std::fs::read_to_string(resolve_memory_dir(wd).join(PROJECT_FILE)).unwrap(), "用户改过的 PROJECT");
    }

    #[test]
    fn read_tasks_accepts_halfwidth_and_fullwidth_conclusion_parens() {
        let dir = tempfile::tempdir().unwrap();
        let wd = dir.path();
        ensure_project_memory(wd);
        std::fs::write(
            resolve_memory_dir(wd).join(TASKS_FILE),
            "# 待办\n\n- [ ] 任务A\n  - 最近结论(12-24 10:00）：全角收尾\n- [ ] 任务B\n  - 最近结论(12-24 10:01): 半角冒号\n- [ ] 任务C\n  - 最近结论：无时间戳\n",
        )
        .unwrap();
        let tasks = read_tasks(wd);
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[0].last_conclusion.as_deref(), Some("全角收尾"));
        assert_eq!(tasks[1].last_conclusion.as_deref(), Some("半角冒号"));
        assert_eq!(tasks[2].last_conclusion.as_deref(), Some("无时间戳"));
    }
}
