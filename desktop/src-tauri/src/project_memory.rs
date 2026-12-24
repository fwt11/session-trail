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
    let base = resolve_memory_dir(workdir);
    let _ = std::fs::create_dir_all(&base);
    let mut created: Vec<PathBuf> = Vec::new();
    let _ = brief; // 源简报占位：第二版 record turn 时填充

    let project_path = base.join(PROJECT_FILE);
    if !project_path.exists() {
        let content = format!(
            "# 项目状态\n\n\
             - 初始化：{}（由 {} 的交接创建）\n\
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
        let content = format!(
            "# 待办\n\n\
             <!-- 语法：- [ ] 待办 / - [x] 已完成 / - [!] 受阻: 原因 -->\n\n\
             - [ ] 阅读交接简报与全量记录，确认任务现状\n"
        );
        if std::fs::write(&tasks_path, content).is_ok() {
            created.push(tasks_path);
        }
    }
    created
}

fn bridge_block(dir_name: &str) -> String {
    format!(
        "{}\n\
         ## 项目记忆（session-trail 维护）\n\n\
         以下文件是本项目的权威记忆，任务开始时请先阅读，状态变化时同步更新：\n\n\
         - 项目状态：`{}/PROJECT.md`\n\
         - 已有决定：`{}/DECISIONS.md`\n\
         - 任务清单：`{}/TASKS.md`\n\
         {}\n",
        BRIDGE_BEGIN,
        dir_name,
        dir_name,
        dir_name,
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

/// append_task_notes：交接收束时把待办增量追加进 TASKS.md（存在才写）
pub fn append_task_notes(workdir: &Path, notes: &[String], source_label: &str) -> bool {
    if notes.is_empty() {
        return false;
    }
    let tasks_path = resolve_memory_dir(workdir).join(TASKS_FILE);
    if !tasks_path.is_file() {
        return false;
    }
    let lines: Vec<String> = notes
        .iter()
        .map(|note| format!("- [ ] {}（来自 {} 交接）", note, source_label))
        .collect();
    let Ok(existing) = std::fs::read_to_string(&tasks_path) else {
        return false;
    };
    let content = format!("{}\n{}\n", existing.trim_end_matches('\n'), lines.join("\n"));
    std::fs::write(&tasks_path, content).is_ok()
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
