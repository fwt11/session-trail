use crate::chat::manager::ChatManager;
use crate::models::{ActivitySession, ChatThread, ConversationSummary, SessionFilter};
use crate::store::Store;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationKey {
    Thread(String),
    Native(String, String),
}

pub fn parse_conversation_key(key: &str) -> Option<ConversationKey> {
    if let Some(id) = key.strip_prefix("thread:") {
        return if id.is_empty() { None } else { Some(ConversationKey::Thread(id.to_string())) };
    }
    if let Some(rest) = key.strip_prefix("native:") {
        if let Some((source, session_id)) = rest.split_once(':') {
            if !source.is_empty() && !session_id.is_empty() {
                return Some(ConversationKey::Native(source.to_string(), session_id.to_string()));
            }
        }
    }
    None
}

pub(crate) fn is_injected_context_title(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("（系统说明") || t.starts_with("(系统说明")
}

pub fn clean_conversation_title(raw: Option<&str>) -> Option<String> {
    let text = raw?.trim();
    if text.is_empty() || is_injected_context_title(text) { None } else { Some(text.to_string()) }
}

pub fn workdir_basename(workdir: &str) -> String {
    let trimmed = workdir.trim_end_matches(['/', '\\']);
    trimmed.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or("").to_string()
}

pub struct ThreadCandidate {
    pub thread: ChatThread,
    pub project_root: Option<String>,
    pub hidden: bool,
}

pub struct NativeCandidate {
    pub session: ActivitySession,
    pub project_root: Option<String>,
    pub hidden: bool,
}

fn non_empty_opt(value: &Option<String>) -> bool {
    value.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)
}

fn links(thread: &ChatThread, session: &ActivitySession) -> bool {
    thread.source == session.source
        && ((non_empty_opt(&thread.acp_session_id) && thread.acp_session_id.as_deref() == Some(session.session_id.as_str()))
            || (non_empty_opt(&thread.session_ref) && thread.session_ref.as_deref() == Some(session.session_id.as_str())))
}

fn best_title(thread_title: Option<&str>, native_title: Option<&str>, workdir: &str) -> String {
    clean_conversation_title(thread_title)
        .or_else(|| clean_conversation_title(native_title))
        .unwrap_or_else(|| workdir_basename(workdir))
}

pub fn merge_conversations(threads: Vec<ThreadCandidate>, natives: Vec<NativeCandidate>) -> Vec<ConversationSummary> {
    let mut ordered_threads = threads;
    ordered_threads.sort_by(|a, b| b.thread.updated_at.cmp(&a.thread.updated_at).then_with(|| a.thread.id.cmp(&b.thread.id)));
    let mut used = vec![false; natives.len()];
    let mut out = Vec::new();
    for tc in ordered_threads {
        let found = natives.iter().enumerate().position(|(i, nc)| !used[i] && links(&tc.thread, &nc.session));
        if let Some(j) = found {
            used[j] = true;
            let nc = &natives[j];
            let updated_at = if nc.session.updated_at > tc.thread.updated_at { nc.session.updated_at.clone() } else { tc.thread.updated_at.clone() };
            let wd = if tc.thread.workdir.trim().is_empty() { nc.session.workdir.as_str() } else { tc.thread.workdir.as_str() };
            out.push(ConversationSummary {
                key: format!("thread:{}", tc.thread.id),
                thread_id: Some(tc.thread.id.clone()),
                native_session_id: Some(nc.session.session_id.clone()),
                native: Some(nc.session.clone()),
                source: tc.thread.source.clone(),
                origin: "app".into(),
                title: best_title(Some(&tc.thread.title), nc.session.title.as_deref(), wd),
                workdir: wd.to_string(),
                project_root: tc.project_root.or_else(|| nc.project_root.clone()),
                created_at: tc.thread.created_at.clone(),
                updated_at,
                hidden: tc.hidden || nc.hidden,
                pinned: tc.thread.pinned,
                emoji: tc.thread.emoji.clone(),
                group_id: nc.session.group_id.clone(),
                additions: nc.session.additions,
                deletions: nc.session.deletions,
                files_changed: nc.session.files_changed,
                approvals_pending: 0,
                is_running: false,
                unread: false,
                last_turn_outcome: None,
                attention_reasons: Vec::new(),
            });
        } else {
            out.push(ConversationSummary {
                key: format!("thread:{}", tc.thread.id),
                thread_id: Some(tc.thread.id.clone()),
                native_session_id: None,
                native: None,
                source: tc.thread.source.clone(),
                origin: "app".into(),
                title: best_title(Some(&tc.thread.title), None, &tc.thread.workdir),
                workdir: tc.thread.workdir.clone(),
                project_root: tc.project_root,
                created_at: tc.thread.created_at.clone(),
                updated_at: tc.thread.updated_at.clone(),
                hidden: tc.hidden,
                pinned: tc.thread.pinned,
                emoji: tc.thread.emoji.clone(),
                group_id: None,
                additions: None,
                deletions: None,
                files_changed: None,
                approvals_pending: 0,
                is_running: false,
                unread: false,
                last_turn_outcome: None,
                attention_reasons: Vec::new(),
            });
        }
    }
    for (i, nc) in natives.into_iter().enumerate() {
        if used[i] { continue; }
        out.push(ConversationSummary {
            key: format!("native:{}:{}", nc.session.source, nc.session.session_id),
            thread_id: None,
            native_session_id: Some(nc.session.session_id.clone()),
            native: Some(nc.session.clone()),
            source: nc.session.source.clone(),
            origin: "native".into(),
            title: best_title(None, nc.session.title.as_deref(), &nc.session.workdir),
            workdir: nc.session.workdir.clone(),
            project_root: nc.project_root,
            created_at: nc.session.created_at.clone().unwrap_or_else(|| nc.session.updated_at.clone()),
            updated_at: nc.session.updated_at.clone(),
            hidden: nc.hidden,
            pinned: false,
            emoji: None,
            group_id: nc.session.group_id.clone(),
            additions: nc.session.additions,
            deletions: nc.session.deletions,
            files_changed: nc.session.files_changed,
            approvals_pending: 0,
            is_running: false,
            unread: false,
            last_turn_outcome: None,
            attention_reasons: Vec::new(),
        });
    }
    out.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.updated_at.cmp(&a.updated_at)).then_with(|| a.key.cmp(&b.key)));
    out
}

#[derive(Debug, Clone)]
pub struct ConversationQuery {
    pub project: Option<String>,
    pub origin: String,
    pub hidden: bool,
    pub source: Option<String>,
    pub sources: Vec<String>,
    pub workdir: Option<String>,
    pub group: Option<String>,
    pub query: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub attention_only: bool,
    pub running_only: bool,
    pub limit: usize,
    pub offset: usize,
}

pub(crate) fn path_within(child: &str, root: &str) -> bool {
    if child.trim().is_empty() || root.trim().is_empty() { return false; }
    let child_c: Vec<_> = Path::new(child).components().collect();
    let root_c: Vec<_> = Path::new(root).components().collect();
    child_c.starts_with(&root_c)
}

pub fn collect_conversation_summaries(store: &Store, chat: &ChatManager) -> Vec<ConversationSummary> {
    let visible_threads = chat.list_threads(None).unwrap_or_default();
    let hidden_threads = chat.list_threads(Some(true)).unwrap_or_default();
    let mut seen_threads = HashSet::new();
    let mut all_threads = Vec::new();
    for t in visible_threads { if seen_threads.insert(t.id.clone()) { all_threads.push((t, false)); } }
    for t in hidden_threads { if seen_threads.insert(t.id.clone()) { all_threads.push((t, true)); } }

    let filter_for = |hidden: bool| SessionFilter {
        hidden: Some(hidden), limit: 1_000_000, offset: 0, exclude_linked_threads: false, ..Default::default()
    };
    let visible_native = store.list_sessions(&filter_for(false)).unwrap_or_default();
    let hidden_native = store.list_sessions(&filter_for(true)).unwrap_or_default();

    let manual_roots = crate::projects::load_manual_roots(store).unwrap_or_default();
    let hidden_roots = crate::projects::load_hidden_roots(store).unwrap_or_default();
    let home_norm = crate::projects::home_normalized();
    let mut git_cache: HashMap<String, Option<String>> = HashMap::new();
    let root_of = |wd: &str, cache: &mut HashMap<String, Option<String>>| {
        crate::projects::resolve_project_root_filtered(wd, &home_norm, &manual_roots, &hidden_roots, cache)
    };

    let mut thread_lookup = HashMap::new();
    let thread_candidates = all_threads.into_iter().map(|(t, hidden)| {
        let root = root_of(&t.workdir, &mut git_cache);
        thread_lookup.insert(t.id.clone(), t.clone());
        ThreadCandidate { thread: t, project_root: root, hidden }
    }).collect();
    let mut native_candidates = Vec::new();
    for s in visible_native { let root = root_of(&s.workdir, &mut git_cache); native_candidates.push(NativeCandidate { session: s, project_root: root, hidden: false }); }
    for s in hidden_native { let root = root_of(&s.workdir, &mut git_cache); native_candidates.push(NativeCandidate { session: s, project_root: root, hidden: true }); }

    let approvals = store.pending_approval_counts().unwrap_or_default();
    let mut summaries = merge_conversations(thread_candidates, native_candidates);
    for item in &mut summaries {
        if let Some(tid) = item.thread_id.as_deref() {
            item.approvals_pending = approvals.get(tid).copied().unwrap_or(0);
            item.is_running = chat.active_task_id_for(tid).is_some();
            if let Some(th) = thread_lookup.get(tid) {
                item.last_turn_outcome = th.last_turn_outcome.clone();
                item.unread = store.has_unread_assistant_text(tid, th.last_read_timeline_seq).unwrap_or(false);
            }
            if item.approvals_pending > 0 { item.attention_reasons.push("approval".into()); }
            if item.unread && item.last_turn_outcome.as_deref() == Some("failed") { item.attention_reasons.push("failed".into()); }
            if item.unread { item.attention_reasons.push("unread".into()); }
            if item.is_running { item.attention_reasons.push("running".into()); }
        }
    }
    summaries
}

pub fn filter_conversations(all: Vec<ConversationSummary>, q: &ConversationQuery) -> (Vec<ConversationSummary>, usize) {
    let query_lower = q.query.as_deref().map(|s| s.to_lowercase()).filter(|s| !s.is_empty());
    let filtered: Vec<ConversationSummary> = all.into_iter().filter(|item| {
        if item.hidden != q.hidden { return false; }
        if let Some(p) = q.project.as_deref() {
            if p == "none" { if item.project_root.is_some() { return false; } }
            else if item.project_root.as_deref() != Some(p) { return false; }
        }
        if q.origin != "all" && item.origin != q.origin { return false; }
        if let Some(src) = q.source.as_deref() { if item.source != src { return false; } }
        if !q.sources.is_empty() && !q.sources.iter().any(|s| s == &item.source) { return false; }
        if let Some(wd) = q.workdir.as_deref() { if !path_within(&item.workdir, wd) { return false; } }
        if let Some(group) = q.group.as_deref() {
            if group == "none" { if item.group_id.is_some() { return false; } }
            else if item.group_id.as_deref() != Some(group) { return false; }
        }
        if let Some(ql) = &query_lower {
            if !item.title.to_lowercase().contains(ql) && !item.workdir.to_lowercase().contains(ql) { return false; }
        }
        if let Some(since) = q.since.as_deref() { if item.updated_at.as_str() < since { return false; } }
        if let Some(until) = q.until.as_deref() { if item.updated_at.as_str() >= until { return false; } }
        if q.running_only && !item.is_running { return false; }
        if q.attention_only {
            let actionable = item.attention_reasons.iter().any(|r| matches!(r.as_str(), "approval" | "failed" | "unread"));
            if !actionable { return false; }
        }
        true
    }).collect();
    let mut filtered = filtered;
    if q.attention_only {
        let rank = |it: &ConversationSummary| {
            if it.attention_reasons.iter().any(|r| r == "approval") { 0 }
            else if it.attention_reasons.iter().any(|r| r == "failed") { 1 }
            else { 2 }
        };
        filtered.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| b.updated_at.cmp(&a.updated_at)).then_with(|| a.key.cmp(&b.key)));
    }
    let total = filtered.len();
    // project_root 是派生值：内存过滤后切片只减少传输与 DOM，不宣称 SQL 分页。
    let start = q.offset.min(total);
    let end = start.saturating_add(q.limit).min(total);
    (filtered[start..end].to_vec(), total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn thread(id: &str, source: &str, acp: Option<&str>, session_ref: Option<&str>, updated: &str) -> crate::models::ChatThread {
        serde_json::from_value(json!({
            "id": id, "source": source, "title": format!("标题-{id}"), "workdir": "/repo",
            "created_at": "2026-01-01T00:00:00+00:00", "updated_at": updated,
            "acp_session_id": acp, "session_ref": session_ref
        })).unwrap()}

    fn session(source: &str, id: &str, title: &str) -> crate::models::ActivitySession {
        serde_json::from_value(json!({
            "source": source, "session_id": id, "workdir": "/repo", "updated_at": "2026-01-02T00:00:00+00:00",
            "title": title, "group_id": "g1"
        })).unwrap()
    }

    #[test]
    fn conversation_key_roundtrips_colon_ids() {
        assert_eq!(parse_conversation_key("native:kimi-code:sess:a:b"), Some(ConversationKey::Native("kimi-code".into(), "sess:a:b".into())));
        assert_eq!(parse_conversation_key("thread:t1"), Some(ConversationKey::Thread("t1".into())));
        assert_eq!(parse_conversation_key("native:onlysource"), None);
        assert_eq!(parse_conversation_key("thread:"), None);
        assert_eq!(parse_conversation_key("bogus"), None);
    }

    #[test]
    fn links_by_acp_or_ref_once_and_separates_sources() {
        let t1 = ThreadCandidate { thread: thread("t1", "kimi-code", Some("native-1"), None, "2026-01-01T01:00:00+00:00"), project_root: Some("/repo".into()), hidden: false };
        let n1 = NativeCandidate { session: session("kimi-code", "native-1", "原生标题"), project_root: Some("/repo".into()), hidden: false };
        let n_other = NativeCandidate { session: session("codex", "native-1", "别家同名"), project_root: Some("/repo".into()), hidden: false };
        let out = merge_conversations(vec![t1], vec![n1, n_other]);
        assert_eq!(out.len(), 2);
        assert_eq!(out.iter().filter(|x| x.thread_id.is_some()).count(), 1);
        let linked = out.iter().find(|x| x.thread_id.as_deref() == Some("t1")).unwrap();
        assert_eq!(linked.origin, "app");
        assert_eq!(linked.native_session_id.as_deref(), Some("native-1"));
        assert!(linked.native.is_some());

        let t2 = ThreadCandidate { thread: thread("t2", "kimi-code", None, Some("ref-9"), "2026-01-03T01:00:00+00:00"), project_root: Some("/repo".into()), hidden: false };
        let n2 = NativeCandidate { session: session("kimi-code", "ref-9", "ref 标题"), project_root: Some("/repo".into()), hidden: false };
        let out2 = merge_conversations(vec![t2], vec![n2]);
        assert_eq!(out2.len(), 1);
        assert_eq!(out2[0].thread_id.as_deref(), Some("t2"));
    }

    #[test]
    fn hidden_is_union_and_project_roots_preserved() {
        let out = merge_conversations(
            vec![ThreadCandidate { thread: thread("t-only", "kimi-code", Some("s1"), None, "2026-01-02T01:00:00+00:00"), project_root: Some("/repo".into()), hidden: true }],
            vec![NativeCandidate { session: session("kimi-code", "s1", "N1"), project_root: Some("/repo".into()), hidden: false }],
        );
        assert_eq!(out.len(), 1);
        assert!(out[0].hidden);
        let out_rev = merge_conversations(
            vec![ThreadCandidate { thread: thread("t-rev", "kimi-code", Some("s2"), None, "2026-01-02T01:00:00+00:00"), project_root: Some("/repo/.worktree/w".into()), hidden: false }],
            vec![NativeCandidate { session: session("kimi-code", "s2", "N2"), project_root: Some("/repo/.worktree/w".into()), hidden: true }],
        );
        assert_eq!(out_rev.len(), 1);
        assert!(out_rev[0].hidden);
        assert_eq!(out_rev[0].project_root.as_deref(), Some("/repo/.worktree/w"));
    }

    #[test]
    fn title_priority_and_workdir_fallback() {
        assert!(is_injected_context_title("  （系统说明：以下是本机…"));
        assert!(is_injected_context_title("(系统说明: injected"));
        assert!(!is_injected_context_title("修复 worktree"));
        assert_eq!(workdir_basename("/a/b/repo/"), "repo");
        assert_eq!(workdir_basename("C:\\work\\repo\\"), "repo");
        let mut t = thread("t", "kimi-code", Some("s"), None, "2026-01-02T00:00:00+00:00");
        t.title = "（系统说明：以下是本机…".into();
        let out = merge_conversations(
            vec![ThreadCandidate { thread: t, project_root: None, hidden: false }],
            vec![NativeCandidate { session: session("kimi-code", "s", "正常原生标题"), project_root: None, hidden: false }],
        );
        assert_eq!(out[0].title, "正常原生标题");
        assert_eq!(out[0].group_id.as_deref(), Some("g1"));
        assert_eq!(clean_conversation_title(Some("x")), Some("x".into()));
    }

    #[test]
    fn unread_attention_filter_prioritizes_and_excludes_pure_running() {
        let mk = |key: &str, reasons: Vec<&str>, running: bool| {
            serde_json::from_value::<crate::models::ConversationSummary>(serde_json::json!({
                "key":key, "thread_id":key, "native_session_id":null, "native":null, "source":"kimi-code", "origin":"app",
                "title":key, "workdir":"/r", "project_root":null, "created_at":"t", "updated_at":"2026-01-01",
                "hidden":false, "pinned":false, "emoji":null, "group_id":null, "additions":null, "deletions":null, "files_changed":null,
                "approvals_pending":0, "is_running":running, "attention_reasons":reasons
            })).unwrap()
        };
        let q = ConversationQuery { project:None, origin:"all".into(), hidden:false, source:None, sources:vec![], workdir:None, group:None, query:None, since:None, until:None, attention_only:true, running_only:false, limit:20, offset:0 };
        let all = vec![mk("unread", vec!["unread"], false), mk("running", vec!["running"], true), mk("failed", vec!["failed","unread"], false), mk("appr", vec!["approval","unread"], false)];
        let (items, total) = filter_conversations(all, &q);
        assert_eq!(total, 3);
        assert_eq!(items.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(), vec!["appr", "failed", "unread"]);
    }
}
