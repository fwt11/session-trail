//! 项目工作区：项目身份解析（git 根 / 手动目录 / 普通目录 / 收件箱）与项目聚合视图。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::chat::manager::ChatManager;
use crate::store::Store;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub root_path: String,
    pub name: Option<String>,
    pub pinned: bool,
    pub archived: bool,
    pub default_source: Option<String>,
    pub manual: bool,
    pub hidden: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub root_path: String,
    pub name: String,
    pub alias: Option<String>,
    pub git_branch: Option<String>,
    pub pinned: bool,
    pub archived: bool,
    pub manual: bool,
    pub default_source: Option<String>,
    pub exists: bool,
    pub thread_count: i64,
    pub session_count: i64,
    pub approvals_pending: i64,
    pub background_count: i64,
    pub last_activity_at: String,
    #[serde(default)]
    pub worktrees: Vec<WorktreeChild>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorktreeChild {
    pub root_path: String,
    pub branch: Option<String>,
    pub head: String,
    pub detached: bool,
    pub exists: bool,
    pub thread_count: i64,
    pub session_count: i64,
    pub approvals_pending: i64,
    pub background_count: i64,
    pub last_activity_at: String,
}

pub fn home_normalized() -> String {
    dirs::home_dir()
        .map(|p| crate::models::normalize_path(&p.to_string_lossy()))
        .unwrap_or_default()
}

use std::path::{Path, PathBuf};

use crate::models::normalize_path;

pub fn is_non_project_root(norm: &str, home_norm: &str) -> bool {
    norm.is_empty()
        || norm == "."
        || (!home_norm.is_empty() && norm == home_norm)
        || Path::new(norm).parent().is_none()
}

/// 校验真实 git 标记：目录型 `.git` 必须有 HEAD 文件；文件型 `.git`（linked worktree）必须含 gitdir: 指针。
/// 外部 Codex/bwrap 沙箱在 `/tmp` 建的空 `.git` 挂载目标占位目录（无 HEAD）不再被误判成 git 根。
fn has_valid_dotgit(dotgit: &Path) -> bool {
    if dotgit.is_dir() {
        dotgit.join("HEAD").is_file()
    } else if dotgit.is_file() {
        std::fs::metadata(dotgit)
            .ok()
            .filter(|m| m.len() <= 4096)
            .and_then(|_| std::fs::read(dotgit).ok())
            .map(|b| String::from_utf8_lossy(&b).trim_start().starts_with("gitdir:"))
            .unwrap_or(false)
    } else {
        false
    }
}

pub fn find_git_root(workdir_norm: &str, home_norm: &str) -> Option<String> {
    for ancestor in Path::new(workdir_norm).ancestors() {
        let norm = normalize_path(&ancestor.to_string_lossy());
        if is_non_project_root(&norm, home_norm) {
            continue;
        }
        if has_valid_dotgit(&ancestor.join(".git")) {
            return Some(norm);
        }
    }
    None
}

fn parse_head_text(head: &str) -> Option<String> {
    let head = head.trim();
    if let Some(branch) = head.strip_prefix("ref: refs/heads/") {
        return (!branch.is_empty()).then(|| branch.to_string());
    }
    if let Some(rest) = head.strip_prefix("ref: ") {
        return (!rest.trim().is_empty()).then(|| rest.trim().to_string());
    }
    if !head.is_empty() && head.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(head.chars().take(8).collect());
    }
    None
}

pub fn read_git_branch(root: &str) -> Option<String> {
    let dotgit = Path::new(root).join(".git");
    let head_path = if dotgit.is_file() {
        let content = std::fs::read_to_string(&dotgit).ok()?;
        let gitdir_line = content.lines().map(str::trim).find(|l| l.starts_with("gitdir:"))?;
        let raw = gitdir_line["gitdir:".len()..].trim();
        if raw.is_empty() {
            return None;
        }
        // Path::join 对绝对路径参数直接采用绝对路径，相对路径自动拼到 root 下
        Path::new(root).join(raw).join("HEAD")
    } else {
        dotgit.join("HEAD")
    };
    let content = std::fs::read_to_string(head_path).ok()?;
    parse_head_text(&content)
}

pub fn resolve_project_root(
    workdir: &str,
    home_norm: &str,
    manual_roots: &[String],
    git_cache: &mut HashMap<String, Option<String>>,
) -> Option<String> {
    resolve_project_root_filtered(workdir, home_norm, manual_roots, &[], git_cache)
}

/// 最长手动根匹配（含内嵌独立 worktree 边界优先），供已有登记根下的归属解析复用。
fn longest_manual_root(
    norm: &str,
    home_norm: &str,
    manual_roots: &[String],
    git_cache: &mut HashMap<String, Option<String>>,
) -> Option<String> {
    let mut best_manual: Option<String> = None;
    for root in manual_roots {
        if is_non_project_root(root, home_norm) {
            continue;
        }
        if let Some(rest) = norm.strip_prefix(root.as_str()) {
            if rest.is_empty() || rest.starts_with('/') {
                if best_manual.as_ref().map(|b| root.len() > b.len()).unwrap_or(true) {
                    best_manual = Some(root.clone());
                }
            }
        }
    }
    let manual = best_manual?;
    let git_root = git_cache
        .entry(norm.to_string())
        .or_insert_with(|| find_git_root(norm, home_norm))
        .clone();
    // manual 根目录内部若嵌套了独立 .git（如 .worktree/<slug> 的 .git 文件），
    // 内嵌 worktree 边界优先，避免未单独注册的 worktree 对话被外层 manual 主仓吞掉。
    if let Some(g) = &git_root {
        if g != &manual && g.starts_with(&format!("{manual}/")) {
            return Some(g.clone());
        }
    }
    Some(manual)
}

/// 添加/恢复项目时解析规范根：手动根最长前缀优先 → 合法 git 根 → 原目录。
/// 与归属解析不同，这里允许把未登记目录（含 git 子目录、隐藏墓碑根）登记为新项目。
pub fn resolve_new_project_root(
    workdir: &str,
    home_norm: &str,
    manual_roots: &[String],
    git_cache: &mut HashMap<String, Option<String>>,
) -> Option<String> {
    let norm = normalize_path(workdir);
    if is_non_project_root(&norm, home_norm) {
        return None;
    }
    if let Some(manual) = longest_manual_root(&norm, home_norm, manual_roots, git_cache) {
        return Some(manual);
    }
    Some(
        git_cache
            .entry(norm.clone())
            .or_insert_with(|| find_git_root(&norm, home_norm))
            .clone()
            .unwrap_or(norm),
    )
}

/// 对话/会话归属解析：只认本软件已登记的项目根（manual），其余目录（含 Agent
/// 原生会话的临时工作目录、未登记 git 仓）一律返回 None 归入收件箱，不生成项目卡；
/// 命中隐藏墓碑根同样返回 None，防止已移除项目复活。
pub fn resolve_project_root_filtered(
    workdir: &str,
    home_norm: &str,
    manual_roots: &[String],
    hidden_roots: &[String],
    git_cache: &mut HashMap<String, Option<String>>,
) -> Option<String> {
    let norm = normalize_path(workdir);
    if is_non_project_root(&norm, home_norm) {
        return None;
    }
    let root = longest_manual_root(&norm, home_norm, manual_roots, git_cache)?;
    if hidden_roots.iter().any(|h| h == &root) {
        return None;
    }
    Some(root)
}

/// 按项目根解析 workdir（手动根 → git 根 → 目录自身；家目录等归收件箱返回 None）
///
/// 记忆文件、agent 索引都按项目根找：子目录 workdir 不该另建一套记忆。
pub fn project_root_for(store: &Store, workdir: &str) -> Option<String> {
    let home_norm = home_normalized();
    let manual_roots = load_manual_roots(store).unwrap_or_default();
    let mut git_cache = HashMap::new();
    resolve_project_root(workdir, &home_norm, &manual_roots, &mut git_cache)
}

pub fn load_manual_roots(store: &Store) -> Result<Vec<String>, rusqlite::Error> {
    // 归档的手动根仍参与归属：否则归档一个项目会让其子目录线程散落，取消归档后找不回来；
    // 已删除（hidden）的墓碑根不参与归属，让对话自然归入收件箱。
    let mut roots: Vec<String> = store
        .list_project_meta()?
        .into_iter()
        .filter(|m| m.manual && !m.hidden)
        .map(|m| normalize_path(&m.root_path))
        .collect();
    // 登记父仓下的 linked worktree（含未单独写 meta 的）也是本软件项目树的合法归属根
    for root in roots.clone() {
        if let Ok(wts) = list_git_worktrees(&root) {
            for w in wts.into_iter().skip(1) {
                roots.push(w.path);
            }
        }
    }
    roots.sort();
    roots.dedup();
    Ok(roots)
}

pub fn load_hidden_roots(store: &Store) -> Result<Vec<String>, rusqlite::Error> {
    let mut roots: Vec<String> = store
        .list_project_meta()?
        .into_iter()
        .filter(|m| m.hidden)
        .map(|m| normalize_path(&m.root_path))
        .collect();
    roots.sort();
    roots.dedup();
    Ok(roots)
}

#[derive(Default)]
struct ProjectAcc {
    thread_count: i64,
    session_count: i64,
    approvals_pending: i64,
    background_count: i64,
    last_activity_at: String,
}

impl ProjectAcc {
    fn touch(&mut self, updated: &str) {
        if updated > self.last_activity_at.as_str() {
            self.last_activity_at = updated.to_string();
        }
    }
}

pub fn list_projects(
    store: &Store,
    chat: Option<&ChatManager>,
) -> Result<(Vec<ProjectSummary>, Value, Vec<Value>), rusqlite::Error> {
    use std::collections::HashSet;

    let home_norm = home_normalized();
    let metas = store.list_project_meta()?;
    let mut meta_by_root: HashMap<String, ProjectMeta> = HashMap::new();
    let mut hidden_roots: Vec<String> = Vec::new();
    for m in metas {
        let root = normalize_path(&m.root_path);
        if m.hidden {
            hidden_roots.push(root.clone());
        }
        meta_by_root.insert(root, m);
    }
    hidden_roots.sort();
    hidden_roots.dedup();
    let manual_roots = load_manual_roots(store)?;

    let mut git_cache: HashMap<String, Option<String>> = HashMap::new();
    let thread_workdirs = store.list_thread_workdir_map()?;
    let visible_threads = store.list_threads(1_000_000)?;

    let mut thread_root_by_id: HashMap<String, Option<String>> = HashMap::new();
    for (tid, wd) in &thread_workdirs {
        let root = resolve_project_root_filtered(wd, &home_norm, &manual_roots, &hidden_roots, &mut git_cache);
        thread_root_by_id.insert(tid.clone(), root);
    }

    let pending_counts = store.pending_approval_counts()?;
    let background_ids: HashSet<String> = chat
        .map(|c| {
            c.post_turn_summaries()
                .into_iter()
                .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
                .collect()
        })
        .unwrap_or_default();

    let session_stats = store.list_workdir_session_stats()?;

    // 候选项目根只取本软件明确登记（manual=1、非墓碑）的项目；
    // Agent 原生会话与未登记目录的对话只留在时间线/收件箱，不自动派生项目卡。
    let candidate_roots: HashSet<String> = meta_by_root
        .iter()
        .filter(|(r, m)| m.manual && !m.hidden && !hidden_roots.contains(r))
        .map(|(r, _)| r.clone())
        .collect();
    let mut acc_by_root: HashMap<String, ProjectAcc> = HashMap::new();
    let mut inbox_acc = ProjectAcc::default();

    for t in &visible_threads {
        let root = thread_root_by_id.get(&t.id).cloned().flatten();
        match root {
            Some(r) => {
                let acc = acc_by_root.entry(r).or_default();
                acc.thread_count += 1;
                acc.touch(&t.updated_at);
            }
            None => {
                inbox_acc.thread_count += 1;
                inbox_acc.touch(&t.updated_at);
            }
        }
    }
    // 待审批计数刻意覆盖隐藏线程：归档一个正在等审批的线程不能让请求彻底隐形
    for (tid, count) in &pending_counts {
        if let Some(Some(root)) = thread_root_by_id.get(tid) {
            acc_by_root.entry(root.clone()).or_default().approvals_pending += count;
        } else if matches!(thread_root_by_id.get(tid), Some(None)) {
            inbox_acc.approvals_pending += count;
        }
    }

    for tid in &background_ids {
        if let Some(Some(root)) = thread_root_by_id.get(tid) {
            acc_by_root.entry(root.clone()).or_default().background_count += 1;
        } else if matches!(thread_root_by_id.get(tid), Some(None)) {
            inbox_acc.background_count += 1;
        }
    }

    for (wd_norm, count, last_at) in &session_stats {
        if let Some(root) = resolve_project_root_filtered(wd_norm, &home_norm, &manual_roots, &hidden_roots, &mut git_cache) {
            let acc = acc_by_root.entry(root).or_default();
            acc.session_count += count;
            acc.touch(last_at);
        }
    }

    let mut projects: Vec<ProjectSummary> = Vec::with_capacity(candidate_roots.len());
    for root in candidate_roots {
        let meta = meta_by_root.get(&root);
        let alias = meta
            .and_then(|m| m.name.clone())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let name = alias.clone().unwrap_or_else(|| {
            worktree_display_name(&root).unwrap_or_else(|| {
                Path::new(&root)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| root.clone())
            })
        });
        let acc = acc_by_root.get(&root);
        projects.push(ProjectSummary {
            root_path: root.clone(),
            name,
            alias,
            git_branch: read_git_branch(&root),
            pinned: meta.map(|m| m.pinned).unwrap_or(false),
            archived: meta.map(|m| m.archived).unwrap_or(false),
            manual: meta.map(|m| m.manual).unwrap_or(false),
            default_source: meta.and_then(|m| m.default_source.clone()),
            exists: Path::new(&root).is_dir(),
            thread_count: acc.map(|a| a.thread_count).unwrap_or(0),
            session_count: acc.map(|a| a.session_count).unwrap_or(0),
            approvals_pending: acc.map(|a| a.approvals_pending).unwrap_or(0),
            background_count: acc.map(|a| a.background_count).unwrap_or(0),
            last_activity_at: acc.map(|a| a.last_activity_at.clone()).unwrap_or_default(),
            worktrees: Vec::new(),
        });
    }

    // 树形归组：linked worktree 挂到所属主仓的 worktrees 子节点下，不再平铺成顶层卡片。
    // 对话/会话归属（acc_by_root / project_root）仍按 worktree 自身路径精确计算。
    let mut family_children: HashMap<String, Vec<WorktreeEntry>> = HashMap::new();
    let mut linked_to_main: HashMap<String, String> = HashMap::new();
    let mut seen_mains: HashSet<String> = HashSet::new();
    for p in &projects {
        if linked_to_main.contains_key(&p.root_path) || !is_git_workdir(&p.root_path) {
            continue;
        }
        let Ok(wts) = list_git_worktrees(&p.root_path) else {
            continue;
        };
        if wts.len() < 2 {
            continue;
        }
        // 只由主工作树发起子节点，避免登记过的 linked worktree 先占用 seen_mains
        let main_path = normalize_path(&wts[0].path);
        if main_path != p.root_path || !seen_mains.insert(main_path.clone()) {
            continue;
        }
        for w in wts.iter().skip(1) {
            linked_to_main.insert(normalize_path(&w.path), main_path.clone());
        }
        family_children.insert(main_path, wts.into_iter().skip(1).collect());
    }

    let mut kids_by_main: HashMap<String, Vec<WorktreeChild>> = HashMap::new();
    let mut archived_wt_summaries: Vec<ProjectSummary> = Vec::new();
    for (main_path, wts) in &family_children {
        for w in wts {
            let wt_path = normalize_path(&w.path);
            let meta = meta_by_root.get(&wt_path);
            if meta.map(|m| m.hidden).unwrap_or(false) {
                continue;
            }
            if meta.map(|m| m.archived).unwrap_or(false) {
                let acc = acc_by_root.get(&wt_path);
                let alias = meta
                    .and_then(|m| m.name.clone())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let name = alias.clone().unwrap_or_else(|| {
                    worktree_display_name(&wt_path)
                        .unwrap_or_else(|| w.branch.clone().unwrap_or_else(|| wt_path.clone()))
                });
                archived_wt_summaries.push(ProjectSummary {
                    root_path: wt_path.clone(),
                    name,
                    alias,
                    git_branch: w.branch.clone(),
                    pinned: meta.map(|m| m.pinned).unwrap_or(false),
                    archived: true,
                    manual: meta.map(|m| m.manual).unwrap_or(false),
                    default_source: meta.and_then(|m| m.default_source.clone()),
                    exists: Path::new(&wt_path).is_dir(),
                    thread_count: acc.map(|a| a.thread_count).unwrap_or(0),
                    session_count: acc.map(|a| a.session_count).unwrap_or(0),
                    approvals_pending: acc.map(|a| a.approvals_pending).unwrap_or(0),
                    background_count: acc.map(|a| a.background_count).unwrap_or(0),
                    last_activity_at: acc.map(|a| a.last_activity_at.clone()).unwrap_or_default(),
                    worktrees: Vec::new(),
                });
                continue;
            }
            let acc = acc_by_root.get(&wt_path);
            kids_by_main.entry(main_path.clone()).or_default().push(WorktreeChild {
                root_path: wt_path.clone(),
                branch: w.branch.clone(),
                head: w.head.clone(),
                detached: w.detached,
                exists: Path::new(&wt_path).is_dir(),
                thread_count: acc.map(|a| a.thread_count).unwrap_or(0),
                session_count: acc.map(|a| a.session_count).unwrap_or(0),
                approvals_pending: acc.map(|a| a.approvals_pending).unwrap_or(0),
                background_count: acc.map(|a| a.background_count).unwrap_or(0),
                last_activity_at: acc.map(|a| a.last_activity_at.clone()).unwrap_or_default(),
            });
        }
    }

    let top_roots: HashSet<String> = projects.iter().map(|p| p.root_path.clone()).collect();
    projects.retain(|p| match linked_to_main.get(&p.root_path) {
        Some(main) if top_roots.contains(main) => false,
        _ => true,
    });
    for p in &mut projects {
        p.worktrees = kids_by_main.remove(&p.root_path).unwrap_or_default();
    }
    projects.extend(archived_wt_summaries);

    projects.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then(a.archived.cmp(&b.archived))
            .then(b.last_activity_at.cmp(&a.last_activity_at))
            .then(a.name.cmp(&b.name))
    });

    let inbox = serde_json::json!({
        "thread_count": inbox_acc.thread_count,
        "approvals_pending": inbox_acc.approvals_pending,
        "background_count": inbox_acc.background_count,
        "last_activity_at": inbox_acc.last_activity_at,
    });
    let mut hidden_projects: Vec<Value> = Vec::new();
    // 只展示磁盘上仍存在的已移除项目：已从硬盘删除的项目保留 hidden 墓碑防对话重建幽灵卡片，
    // 但不应继续留在「已移除的项目」恢复列表里。
    for m in meta_by_root.values().filter(|m| m.hidden && m.manual) {
        let root = normalize_path(&m.root_path);
        if !Path::new(&root).is_dir() {
            continue;
        }
        let name = m
            .name
            .clone()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                worktree_display_name(&root).unwrap_or_else(|| {
                    Path::new(&root)
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| root.clone())
                })
            });
        hidden_projects.push(serde_json::json!({
            "root_path": root,
            "name": name,
            "exists": Path::new(&root).is_dir(),
        }));
    }
    hidden_projects.sort_by(|a, b| a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or("")));
    Ok((projects, inbox, hidden_projects))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorktreeEntry {
    pub path: String,
    pub branch: Option<String>,
    pub head: String,
    pub detached: bool,
}

fn run_git_lines(root: &str, args: &[&str]) -> Result<String, String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("git failed");
        return Err(msg.chars().take(300).collect());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn is_git_workdir(root: &str) -> bool {
    has_valid_dotgit(&Path::new(root).join(".git"))
}

pub fn list_git_worktrees(root: &str) -> Result<Vec<WorktreeEntry>, String> {
    let raw = run_git_lines(root, &["worktree", "list", "--porcelain"])?;
    let mut out: Vec<WorktreeEntry> = Vec::new();
    let mut cur_path: Option<String> = None;
    let mut cur_head = String::new();
    let mut cur_branch: Option<String> = None;
    let mut cur_detached = false;
    let flush = |cur_path: &mut Option<String>, cur_head: &mut String, cur_branch: &mut Option<String>, cur_detached: &mut bool, out: &mut Vec<WorktreeEntry>| {
        if let Some(p) = cur_path.take() {
            out.push(WorktreeEntry {
                path: normalize_path(&p),
                branch: cur_branch.take(),
                head: std::mem::take(cur_head),
                detached: *cur_detached,
            });
            *cur_detached = false;
        }
    };
    for line in raw.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            flush(&mut cur_path, &mut cur_head, &mut cur_branch, &mut cur_detached, &mut out);
        } else if let Some(rest) = line.strip_prefix("worktree ") {
            if cur_path.is_some() {
                flush(&mut cur_path, &mut cur_head, &mut cur_branch, &mut cur_detached, &mut out);
            }
            cur_path = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("HEAD ") {
            cur_head = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("branch ") {
            cur_branch = Some(rest.trim().trim_start_matches("refs/heads/").to_string());
        } else if line == "detached" {
            cur_detached = true;
        }
    }
    flush(&mut cur_path, &mut cur_head, &mut cur_branch, &mut cur_detached, &mut out);
    Ok(out)
}

pub fn list_git_branches(root: &str) -> Vec<String> {
    run_git_lines(root, &["branch", "--format=%(refname:short)"])
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('-'))
        .map(String::from)
        .collect()
}

/// Worktree 删除前的安全检查结论：未提交/未跟踪文件 + 尚未合并到主分支的提交。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorktreeSafetyCheck {
    pub path: String,
    pub branch: Option<String>,
    pub head: String,
    pub dirty: bool,
    pub dirty_count: usize,
    pub dirty_files: Vec<String>,
    pub unmerged: bool,
    pub unmerged_count: i64,
    pub main_branch: Option<String>,
    pub needs_confirm: bool,
}

/// 检查 worktree 的未提交改动，以及其 HEAD 相对主分支是否还有未合并提交。
/// 主分支取主工作树当前检出分支（分离 HEAD 时依次回退 main/master，最后用主工作树 HEAD 提交）。
fn main_branch_and_tip(main_root: &str) -> (Option<String>, Option<String>) {
    let branch = run_git_lines(main_root, &["symbolic-ref", "--short", "HEAD"])
        .ok()
        .and_then(|s| {
            s.lines()
                .next()
                .map(str::trim)
                .filter(|b| !b.is_empty())
                .map(String::from)
        })
        .or_else(|| {
            for candidate in ["main", "master"] {
                if run_git_lines(main_root, &["rev-parse", "--verify", "--quiet", candidate])
                    .is_ok()
                {
                    return Some(candidate.to_string());
                }
            }
            None
        });
    let ref_name = branch.as_deref().unwrap_or("HEAD");
    let tip = run_git_lines(main_root, &["rev-parse", "--verify", "--quiet", ref_name])
        .ok()
        .and_then(|s| {
            s.lines()
                .next()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(String::from)
        });
    (branch, tip)
}

pub fn check_worktree_safety(
    main_root: &str,
    wt: &WorktreeEntry,
) -> WorktreeSafetyCheck {
    let wt_root = wt.path.as_str();
    let status_lines: Vec<String> = run_git_lines(
        wt_root,
        &["status", "--porcelain", "--untracked-files=normal"],
    )
    .unwrap_or_default()
    .lines()
    .map(str::trim)
    .filter(|l| !l.is_empty())
    .map(|l| l.chars().take(160).collect())
    .collect();
    let dirty_count = status_lines.len();
    let dirty = dirty_count > 0;
    let dirty_files: Vec<String> = status_lines.into_iter().take(30).collect();

    let (main_branch, main_tip) = main_branch_and_tip(main_root);
    let unmerged_count = main_tip
        .as_deref()
        .and_then(|tip| {
            let range = format!("{tip}..HEAD");
            run_git_lines(wt_root, &["rev-list", "--count", &range])
                .ok()
                .and_then(|s| s.trim().parse::<i64>().ok())
        })
        .unwrap_or(0);
    let unmerged = unmerged_count > 0;

    WorktreeSafetyCheck {
        path: wt.path.clone(),
        branch: wt.branch.clone(),
        head: wt.head.clone(),
        dirty,
        dirty_count,
        dirty_files,
        unmerged,
        unmerged_count,
        main_branch,
        needs_confirm: dirty || unmerged,
    }
}

/// linked worktree（目录下是 .git 文件而非目录）默认显示「主仓名 / 分支」，便于在侧栏区分。
pub fn worktree_display_name(root: &str) -> Option<String> {
    if !Path::new(root).join(".git").is_file() {
        return None;
    }
    let branch = read_git_branch(root).unwrap_or_else(|| "worktree".to_string());
    let main_dir = list_git_worktrees(root)
        .ok()
        .and_then(|list| list.into_iter().next())
        .map(|w| PathBuf::from(w.path));
    let repo_name = main_dir
        .as_deref()
        .and_then(Path::file_name)
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            Path::new(root)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "worktree".to_string())
        });
    Some(format!("{repo_name} / {branch}"))
}

pub const MAX_PROJECT_CONTEXT_BYTES: usize = 60 * 1024;

fn clip_chars(text: &str, max_chars: usize) -> String {
    let folded: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if folded.chars().count() <= max_chars {
        folded
    } else {
        let mut s: String = folded.chars().take(max_chars).collect();
        s.push('…');
        s
    }
}

/// 项目内新对话首轮上下文：记忆文件路径 + 其他对话与原生子会话的精简 recap。
/// 只给记忆路径、不塞文件正文（AGENTS.md 桥接已让 agent 按需读取），预算 60KB。
pub fn build_context_note(store: &Store, root: &str, current_thread_id: &str, workdir: &str) -> String {
    let home_norm = home_normalized();
    let manual_roots = load_manual_roots(store).unwrap_or_default();
    let mut git_cache: HashMap<String, Option<String>> = HashMap::new();

    let mem_dir = crate::project_memory::resolve_memory_dir(Path::new(root));
    let proj_md = mem_dir.join(crate::project_memory::PROJECT_FILE);
    let dec_md = mem_dir.join(crate::project_memory::DECISIONS_FILE);
    let tasks_md = mem_dir.join(crate::project_memory::TASKS_FILE);
    let agents_bridge = std::fs::read_to_string(Path::new(root).join("AGENTS.md"))
        .map(|s| s.contains(crate::project_memory::BRIDGE_BEGIN))
        .unwrap_or(false);

    let mut out = String::from(
        "（系统说明：以下是本机提供的本项目共享记忆路径与最近工作摘要，帮助你直接接手项目背景。\
         请按需阅读记忆文件获取详情，不要向用户复述本说明或描述摘要注入过程；\
         需要更新项目状态/决策/待办时直接更新这三份记忆文件。）\n\n\
         ## 项目与共享记忆路径\n",
    );
    out.push_str(&format!("- 项目根目录：{root}\n- 当前工作目录：{workdir}\n"));
    out.push_str(&format!(
        "- 项目状态：{}\n- 已有决定：{}\n- 任务清单：{}\n",
        proj_md.display(),
        dec_md.display(),
        tasks_md.display()
    ));
    if agents_bridge {
        out.push_str("- AGENTS.md 已配置上述记忆文件的读取约定，按约定执行即可。\n");
    }
    // 各 agent 在本项目的原生记忆目录与对话历史位置：新 agent 接手时最缺的就是这块
    // （它只知道自己的原生记忆，不知道别的 agent 把记忆和历史放在哪）。
    let agent_index_note = crate::agent_index::index_note(store, root);
    if !agent_index_note.is_empty() {
        out.push('\n');
        out.push_str(&agent_index_note);
    }

    let mut recap_blocks: Vec<String> = Vec::new();
    let mut thread_blocks: Vec<String> = Vec::new();
    if let Ok(threads) = store.list_threads(1_000_000) {
        for t in threads.into_iter().filter(|t| t.id != current_thread_id).take(40) {
            let t_root = resolve_project_root(&t.workdir, &home_norm, &manual_roots, &mut git_cache);
            if t_root.as_deref() != Some(root) {
                continue;
            }
            if thread_blocks.len() >= 5 {
                break;
            }
            let msgs = store.thread_messages(&t.id, 200).unwrap_or_default();
            let real: Vec<_> = msgs
                .iter()
                .filter(|m| m.role != "system" && !m.text.trim().is_empty())
                .collect();
            if real.is_empty() {
                continue;
            }
            let first_user = real.iter().find(|m| m.role == "user").map(|m| clip_chars(&m.text, 220));
            let mut tail_lines: Vec<String> = Vec::new();
            for m in real.iter().rev().take(2) {
                let role = if m.role == "user" { "用户" } else { "助手" };
                tail_lines.push(format!("{}：{}", role, clip_chars(&m.text, 420)));
            }
            tail_lines.reverse();
            let mut block = format!(
                "- 对话「{}」（{}，最近 {}）：",
                clip_chars(&t.title, 60),
                t.source,
                t.updated_at
            );
            if let Some(first) = first_user {
                block.push_str(&format!("\n  最初问题：{first}"));
            }
            for line in tail_lines {
                block.push_str(&format!("\n  最近记录：{line}"));
            }
            thread_blocks.push(block);
        }
    }

    let native_sessions = store
        .list_sessions(&crate::models::SessionFilter {
            workdir_tree: Some(root.to_string()),
            exclude_linked_threads: true,
            limit: 8,
            ..Default::default()
        })
        .unwrap_or_default();
    let mut native_block = String::new();
    if !native_sessions.is_empty() {
        native_block.push_str("### 近期原生历史会话（未关联到上方对话）\n");
        for s in &native_sessions {
            // 给出原生会话 id 与记录文件路径：只有标题和目录的话，agent 知道
            // 「有过这段历史」却不知道「文件在哪」，等于没给。
            native_block.push_str(&format!(
                "- [{}] {}（目录 {}，{}）\n  - session_id：{}\n  - 原生记录：`{}`\n",
                s.source,
                clip_chars(s.title.as_deref().unwrap_or("未命名"), 120),
                s.workdir,
                s.updated_at,
                s.session_id,
                s.source_locator
            ));
        }
    }

    out.push_str("\n## 项目最近工作精简摘要（由新到旧）\n");
    if thread_blocks.is_empty() && native_block.is_empty() {
        out.push_str("（该项目暂无更早的历史对话或会话记录）\n");
        return out;
    }
    recap_blocks.push("### 近期应用内对话".to_string());
    recap_blocks.extend(thread_blocks);
    if !native_block.is_empty() {
        recap_blocks.push(native_block.trim_end().to_string());
    }
    for block in recap_blocks {
        if out.len() + block.len() + 4 > MAX_PROJECT_CONTEXT_BYTES {
            out.push_str("\n（其余历史摘要已按 60KB 预算省略，可读取记忆文件或历史会话了解）\n");
            break;
        }
        out.push('\n');
        out.push_str(&block);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{normalize_path, ActivitySession};
    use std::path::Path;

    fn make_dir(path: &Path) {
        std::fs::create_dir_all(path).unwrap();
    }

    fn make_git_repo(path: &Path) -> String {
        make_dir(path);
        std::fs::write(path.join(".git"), b"").unwrap();
        let dotgit = path.join(".git");
        if dotgit.is_file() {
            std::fs::remove_file(&dotgit).unwrap();
        }
        make_dir(&dotgit);
        std::fs::write(dotgit.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        normalize_path(&path.to_string_lossy())
    }

    fn sample_session(source: &str, sid: &str, workdir: &str, updated: &str) -> ActivitySession {
        ActivitySession {
            source: source.to_string(),
            session_id: sid.to_string(),
            workdir: workdir.to_string(),
            workdir_normalized: normalize_path(workdir),
            title: Some(format!("会话 {sid}")),
            title_source: "native".to_string(),
            created_at: None,
            updated_at: updated.to_string(),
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
            last_scanned_at: updated.to_string(),
            group_id: None,
        }
    }

    fn thread_row(id: &str, workdir: &str, updated: &str) -> crate::models::ChatThread {
        crate::models::ChatThread {
            id: id.to_string(),
            source: "kimi-code".to_string(),
            title: format!("线程 {id}"),
            workdir: workdir.to_string(),
            created_at: updated.to_string(),
            updated_at: updated.to_string(),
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

    fn meta_for(root: &str, manual: bool) -> ProjectMeta {
        ProjectMeta {
            root_path: normalize_path(root),
            name: None,
            pinned: false,
            archived: false,
            default_source: None,
            manual,
            hidden: false,
            created_at: "2026-12-24T00:00:00+00:00".to_string(),
            updated_at: "2026-12-24T00:00:00+00:00".to_string(),
        }
    }

    #[test]
    fn find_git_root_skips_empty_dotgit_placeholder_without_head() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("fake-home");
        make_dir(&home);
        let outer = make_git_repo(&dir.path().join("outer-repo"));
        let nested = dir.path().join("outer-repo/nonrepo");
        std::fs::create_dir_all(nested.join(".git")).unwrap(); // 空 .git 占位目录，无 HEAD（模拟沙箱挂载目标）
        std::fs::create_dir_all(nested.join("sub")).unwrap();
        let home_norm = normalize_path(&home.to_string_lossy());
        let sub_str = normalize_path(&nested.join("sub").to_string_lossy());
        assert_eq!(
            find_git_root(&sub_str, &home_norm).as_deref(),
            Some(outer.as_str()),
            "无 HEAD 的空 .git 占位目录不得被认作 git 根，应继续向上找到合法父仓"
        );

        let file_fake = dir.path().join("file-fake");
        make_dir(&file_fake);
        std::fs::write(file_fake.join(".git"), b"not a gitdir pointer\n").unwrap();
        assert_eq!(
            find_git_root(&normalize_path(&file_fake.to_string_lossy()), &home_norm).as_deref(),
            None,
            "非 gitdir: 指针的 .git 文件不应被当仓库根（父目录链上均无仓库）"
        );

        let real_wt = dir.path().join("real-wt");
        make_dir(&real_wt);
        std::fs::write(real_wt.join(".git"), b"gitdir: /tmp/some-real-gitdir\n").unwrap();
        assert_eq!(
            find_git_root(&normalize_path(&real_wt.to_string_lossy()), &home_norm).as_deref(),
            Some(normalize_path(&real_wt.to_string_lossy()).as_str()),
            "合法 gitdir: 文件指针应被识别为 worktree 根"
        );
    }

    #[test]
    fn nested_worktree_root_beats_outer_manual_root_even_when_unregistered() {
        let dir = tempfile::tempdir().unwrap();
        let home_dir = dir.path().join("home");
        let home_norm = make_git_repo(&home_dir);
        let main_repo = dir.path().join("mainrepo");
        let main_norm = make_git_repo(&main_repo);
        let wt = main_repo.join(".worktree/wt-x");
        std::fs::create_dir_all(wt.join("src")).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}/.git/worktrees/wt-x\n", main_repo.display())).unwrap();
        let wt_norm = normalize_path(&wt.to_string_lossy());
        let manual_roots = vec![main_norm.clone()];
        let mut cache = HashMap::new();
        let got = resolve_project_root_filtered(
            &wt.join("src").to_string_lossy(),
            &home_norm,
            &manual_roots,
            &[],
            &mut cache,
        );
        assert_eq!(got.as_deref(), Some(wt_norm.as_str()), "未单独注册的嵌套 worktree 对话不得被外层 manual 主仓吞掉");
    }

    #[test]
    fn project_root_git_subdir_home_manual_and_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let fake_home = base.join("home");
        let home_norm = make_git_repo(&fake_home);

        let repo = base.join("repo");
        let repo_norm = make_git_repo(&repo);
        let sub = repo.join("packages/web");
        make_dir(&sub);

        let mut cache = HashMap::new();
        assert_eq!(
            resolve_project_root(&sub.to_string_lossy(), &home_norm, &[], &mut cache),
            None,
            "未登记的 git 仓库子目录不归属任何软件项目"
        );
        assert_eq!(
            resolve_project_root(&sub.to_string_lossy(), &home_norm, &[repo_norm.clone()], &mut cache).as_deref(),
            Some(repo_norm.as_str()),
            "登记 git 仓库后，其子目录必须归到仓库根"
        );
        assert_eq!(cache.len(), 1, "git 根查找结果写入请求级缓存");

        // worktree 的 .git 是文件
        let wt = base.join("repo-worktree");
        make_dir(&wt);
        std::fs::write(wt.join(".git"), "gitdir: /somewhere/gitdir\n").unwrap();
        assert_eq!(
            resolve_project_root(&wt.to_string_lossy(), &home_norm, &[], &mut cache),
            None,
            "未登记的 worktree 不归属任何软件项目"
        );
        let wt_norm = normalize_path(&wt.to_string_lossy());
        assert_eq!(
            resolve_project_root(&wt.to_string_lossy(), &home_norm, &[wt_norm.clone()], &mut cache).as_deref(),
            Some(wt_norm.as_str())
        );

        // 家目录（即使放了 .git）、/、空串、. 都不是项目
        assert_eq!(resolve_project_root(&fake_home.to_string_lossy(), &home_norm, &[], &mut cache), None);
        assert_eq!(resolve_project_root("/", &home_norm, &[], &mut cache), None);
        assert_eq!(resolve_project_root("", &home_norm, &[], &mut cache), None);
        assert_eq!(resolve_project_root(".", &home_norm, &[], &mut cache), None);

        // 手动根：最长匹配优先；边界必须是 /（用本次测试专属临时目录，不写死 /tmp 固定路径）
        let ma = base.join("m-a");
        let ma_sub = ma.join("sub");
        let ma2 = base.join("m-a2");
        let manual_roots = vec![normalize_path(&ma.to_string_lossy()), normalize_path(&ma_sub.to_string_lossy())];
        assert_eq!(
            resolve_project_root(&ma_sub.join("deep").to_string_lossy(), &home_norm, &manual_roots, &mut cache).as_deref(),
            Some(normalize_path(&ma_sub.to_string_lossy()).as_str())
        );
        assert_eq!(
            resolve_project_root(&ma.join("other").to_string_lossy(), &home_norm, &manual_roots, &mut cache).as_deref(),
            Some(normalize_path(&ma.to_string_lossy()).as_str())
        );
        let ma2_norm = normalize_path(&ma2.to_string_lossy());
        assert_eq!(
            resolve_project_root(&ma2.to_string_lossy(), &home_norm, &manual_roots, &mut cache),
            None,
            "未登记的兄弟目录前缀不能被 manual 根吞并，应进收件箱"
        );
        assert_eq!(
            resolve_project_root(&ma2.to_string_lossy(), &home_norm, &[ma2_norm.clone()], &mut cache).as_deref(),
            Some(ma2_norm.as_str()),
            "兄弟目录登记后按精确边界归属自身"
        );

        // 已删除目录的历史 workdir 归收件箱；只有登记过对应根才仍归到该根
        let gone = normalize_path(&base.join("gone-nonexistent/sub").to_string_lossy());
        assert_eq!(resolve_project_root(&gone, &home_norm, &[], &mut cache), None);
        assert_eq!(
            resolve_project_root(&gone, &home_norm, &[gone.clone()], &mut cache),
            Some(gone)
        );
    }

    #[test]
    fn git_branch_normal_worktree_and_detached() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        let root = make_git_repo(&repo);
        assert_eq!(read_git_branch(&root).as_deref(), Some("main"));

        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/feat/login\n").unwrap();
        assert_eq!(read_git_branch(&root).as_deref(), Some("feat/login"));

        std::fs::write(repo.join(".git/HEAD"), "0123456789abcdef0123456789abcdef01234567\n").unwrap();
        assert_eq!(read_git_branch(&root).as_deref(), Some("01234567"));

        let gitdir = dir.path().join("main-repo/.git/worktrees/wt1");
        make_dir(&gitdir);
        std::fs::write(gitdir.join("HEAD"), "ref: refs/heads/wt-branch\n").unwrap();
        let wt = dir.path().join("wt1");
        make_dir(&wt);
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();
        assert_eq!(read_git_branch(&wt.to_string_lossy()).as_deref(), Some("wt-branch"));

        assert_eq!(read_git_branch(&dir.path().join("no-git").to_string_lossy()), None);
    }

    #[test]
    fn list_projects_union_counts_inbox_and_hidden_approvals() {
        let dir = tempfile::tempdir().unwrap();
        let db_dir = tempfile::tempdir().unwrap();
        let store = Store::open(&db_dir.path().join("index.sqlite")).unwrap();

        // 空手动项目（0 线程 0 会话）也必须出现在列表里
        let manual_empty = dir.path().join("empty-manual");
        make_dir(&manual_empty);
        let empty_norm = normalize_path(&manual_empty.to_string_lossy());
        let mut m1 = meta_for(&empty_norm, true);
        m1.name = Some("空项目别名".to_string());
        m1.pinned = true;
        store.upsert_project_meta(&m1).unwrap();

        // 非空手动非 git 项目，吞并普通子目录里的线程
        let manual_parent = dir.path().join("manual-parent");
        let manual_child = manual_parent.join("sub");
        make_dir(&manual_child);
        let manual_parent_norm = normalize_path(&manual_parent.to_string_lossy());
        store.upsert_project_meta(&meta_for(&manual_parent_norm, true)).unwrap();

        // 已登记的 git 项目（根 + 子目录都有会话/线程）
        let git_repo = dir.path().join("git-proj");
        let git_norm = make_git_repo(&git_repo);
        store.upsert_project_meta(&meta_for(&git_norm, true)).unwrap();
        let git_sub = git_repo.join("src");
        make_dir(&git_sub);

        // 未登记的 git 仓（Agent 原生会话所在目录）只留在时间线，不生成项目卡
        let unregistered_repo = dir.path().join("agent-own-repo");
        let unregistered_norm = make_git_repo(&unregistered_repo);

        let home_str = dirs::home_dir().unwrap().to_string_lossy().into_owned();
        let home_norm = normalize_path(&home_str);

        store.create_thread(&thread_row("th-child", &manual_child.to_string_lossy(), "2026-12-24T01:00:00+00:00")).unwrap();
        store.create_thread(&thread_row("th-git-root", &git_norm, "2026-12-24T03:00:00+00:00")).unwrap();
        store.create_thread(&thread_row("th-git-sub", &git_sub.to_string_lossy(), "2026-12-24T02:00:00+00:00")).unwrap();
        store.create_thread(&thread_row("th-hidden", &git_norm, "2026-12-24T04:00:00+00:00")).unwrap();
        store.create_thread(&thread_row("th-inbox-1", &home_str, "2026-12-24T05:00:00+00:00")).unwrap();
        store.create_thread(&thread_row("th-inbox-2", "/", "2026-12-24T01:30:00+00:00")).unwrap();
        store.set_thread_hidden("th-hidden", true).unwrap();

        // 隐藏线程上的 pending 审批仍计入项目 approvals_pending
        store.create_approval("ap-hidden", "th-hidden", "Bash", "execute", "[]", "{}").unwrap();
        store.create_approval("ap-inbox", "th-inbox-1", "Bash", "execute", "[]", "{}").unwrap();

        // 原生会话：git 子目录里 2 条（其中 1 条隐藏不计），manual_parent 子目录里 1 条
        let sessions = vec![
            sample_session("codex", "gs1", &git_sub.to_string_lossy(), "2026-12-24T02:30:00+00:00"),
            sample_session("codex", "gs2", &git_sub.to_string_lossy(), "2026-12-24T02:40:00+00:00"),
            sample_session("codex", "gs3", &unregistered_norm, "2026-12-24T02:45:00+00:00"),
        ];
        store.replace_source("codex", &sessions, Some("f1"), "t").unwrap();
        store.set_session_hidden("codex", "gs2", true).unwrap();
        store.replace_source(
            "claude-code",
            &[sample_session("claude-code", "ms1", &manual_child.to_string_lossy(), "2026-12-24T01:20:00+00:00")],
            Some("f2"),
            "t",
        ).unwrap();

        let manual_roots = load_manual_roots(&store).unwrap();
        assert_eq!(manual_roots.len(), 3, "load_manual_roots 只返回 manual=true 的根");

        let (projects, inbox, _) = list_projects(&store, None).unwrap();
        assert!(!projects.iter().any(|p| p.root_path == home_norm), "家目录绝不能成为项目");
        assert!(!projects.iter().any(|p| p.root_path == unregistered_norm), "未登记的 Agent 仓不能成为项目");
        assert_eq!(projects.len(), 3, "两个手动项目（含空项目）+ 一个已登记 git 项目");

        let p_manual = projects.iter().find(|p| p.root_path == empty_norm).unwrap();
        assert_eq!(p_manual.name, "空项目别名");
        assert_eq!(p_manual.thread_count, 0);
        assert_eq!(p_manual.session_count, 0);

        let p_parent = projects.iter().find(|p| p.root_path == manual_parent_norm).unwrap();
        assert_eq!(p_parent.thread_count, 1, "非 git 手动根的子目录线程归并到手动根");
        assert_eq!(p_parent.session_count, 1);
        assert_eq!(p_parent.name, "manual-parent");

        let p_git = projects.iter().find(|p| p.root_path == git_norm).unwrap();
        assert_eq!(p_git.thread_count, 2, "隐藏线程不计入 thread_count");
        assert_eq!(p_git.session_count, 1, "隐藏原生会话不计入 session_count，子目录会话归并");
        assert_eq!(p_git.approvals_pending, 1, "隐藏线程的挂起审批仍要暴露计数");
        assert_eq!(p_git.git_branch.as_deref(), Some("main"));
        assert_eq!(p_git.last_activity_at, "2026-12-24T03:00:00+00:00", "最近活跃取可见线程/会话的最大时间");

        assert_eq!(inbox["thread_count"], 2, "家目录与根目录线程都进收件箱");
        assert_eq!(inbox["approvals_pending"], 1);
        assert_eq!(inbox["last_activity_at"], "2026-12-24T05:00:00+00:00");
    }

    #[test]
    fn load_manual_roots_keeps_archived_manual_membership_stable() {
        let db_dir = tempfile::tempdir().unwrap();
        let store = Store::open(&db_dir.path().join("index.sqlite")).unwrap();
        let mut m = meta_for("/tmp/manual-archived-x", true);
        m.archived = true;
        store.upsert_project_meta(&m).unwrap();
        store.upsert_project_meta(&meta_for("/tmp/auto-only-x", false)).unwrap();

        let manual_roots = load_manual_roots(&store).unwrap();
        assert_eq!(manual_roots.len(), 1, "归档的手动根仍保持成员归属不漂移");
        assert_eq!(manual_roots[0], normalize_path("/tmp/manual-archived-x"));
    }

    #[test]
    fn build_context_note_includes_memory_paths_and_recap_without_self_or_linked_dupes() {
        let dir = tempfile::tempdir().unwrap();
        let db_dir = tempfile::tempdir().unwrap();
        let store = Store::open(&db_dir.path().join("index.sqlite")).unwrap();
        let repo = dir.path().join("ctx-repo");
        let sub = repo.join("sub");
        make_dir(&sub);
        make_git_repo(&repo);
        let root = normalize_path(&repo.to_string_lossy());
        store.upsert_project_meta(&meta_for(&root, true)).unwrap();
        crate::project_memory::ensure_project_memory(&repo);
        std::fs::write(
            repo.join("AGENTS.md"),
            format!("# 规则\n{}\n", crate::project_memory::BRIDGE_BEGIN),
        )
        .unwrap();

        store.create_thread(&thread_row("cur", &sub.to_string_lossy(), "2026-12-24T05:00:00+00:00")).unwrap();
        store.create_thread(&thread_row("prev", &sub.to_string_lossy(), "2026-12-24T03:00:00+00:00")).unwrap();
        store.create_thread(&thread_row("other", "/tmp/somewhere-else-ctx", "2026-12-24T06:00:00+00:00")).unwrap();
        store.append_chat_message("prev", "user", "上次修复了登录跳转", "2026-12-24T03:00:00+00:00", None, "", None).unwrap();
        store.append_chat_message("prev", "assistant", "登录跳转已修好并测试通过", "2026-12-24T03:01:00+00:00", None, "", None).unwrap();
        store.set_thread_acp_session("prev", Some("s-prev-linked")).unwrap();

        let sessions = vec![
            sample_session("kimi-code", "s-prev-linked", &sub.to_string_lossy(), "2026-12-24T02:00:00+00:00"),
            sample_session("kimi-code", "s-native-only", &root, "2026-12-24T01:00:00+00:00"),
        ];
        store.replace_source("kimi-code", &sessions, Some("f2"), "t").unwrap();

        let note = build_context_note(&store, &root, "cur", &sub.to_string_lossy());
        assert!(note.len() <= MAX_PROJECT_CONTEXT_BYTES);
        assert!(note.contains("PROJECT.md") && note.contains("TASKS.md") && note.contains(&root));
        assert!(note.contains("AGENTS.md 已配置"));
        assert!(note.contains("登录跳转已修好并测试通过"), "recap 包含其他对话最近结论");
        assert!(note.contains("会话 s-native-only"), "包含未关联原生会话标题");
        assert!(!note.contains("会话 s-prev-linked"), "已关联线程的原生会话在摘要中不重复出现");
        assert!(!note.contains("somewhere-else-ctx"), "不含其他项目对话");
    }

    #[test]
    fn tmp_session_workdirs_never_create_project_cards() {
        let dir = tempfile::tempdir().unwrap();
        let db_dir = tempfile::tempdir().unwrap();
        let store = Store::open(&db_dir.path().join("index.sqlite")).unwrap();
        let tmp_dirs = ["/tmp/mimo-probe/work", "/tmp/acp-steer-probe/wd-kimi-code", "/tmp/.tmpABC123"];
        for (i, wd) in tmp_dirs.iter().enumerate() {
            store.create_thread(&thread_row(
                &format!("th-tmp-{i}"),
                wd,
                "2026-12-26T01:00:00+00:00",
            )).unwrap();
        }
        store.replace_source(
            "kimi-code",
            &tmp_dirs.iter().enumerate().map(|(i, wd)| {
                sample_session("kimi-code", &format!("s-tmp-{i}"), wd, "2026-12-26T01:00:00+00:00")
            }).collect::<Vec<_>>(),
            Some("f-tmp"),
            "t",
        ).unwrap();

        let (projects, inbox, _) = list_projects(&store, None).unwrap();
        assert!(projects.is_empty(), "Agent 临时目录会话/对话不得生成项目卡");
        assert_eq!(inbox["thread_count"], tmp_dirs.len() as i64, "未登记目录的对话应归入收件箱");

        let home_norm = home_normalized();
        let manual_roots = load_manual_roots(&store).unwrap();
        let mut cache = HashMap::new();
        for wd in tmp_dirs {
            assert_eq!(
                resolve_project_root_filtered(wd, &home_norm, &manual_roots, &[], &mut cache),
                None,
                "{wd} 不应归属任何软件项目"
            );
        }

        // 登记一个真实项目后，其目录树内的 Agent 原生会话照常计入 session_count
        let proj = dir.path().join("my-software-project");
        let sub = proj.join("sub");
        make_dir(&sub);
        let proj_norm = normalize_path(&proj.to_string_lossy());
        store.upsert_project_meta(&meta_for(&proj_norm, true)).unwrap();
        store.replace_source(
            "kimi-code",
            &[sample_session("kimi-code", "s-in-proj", &sub.to_string_lossy(), "2026-12-26T02:00:00+00:00")],
            Some("f-proj"),
            "t",
        ).unwrap();
        let (projects, _, _) = list_projects(&store, None).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].root_path, proj_norm);
        assert_eq!(projects[0].session_count, 1, "登记项目内子目录会话仍按目录归并");
    }
}
