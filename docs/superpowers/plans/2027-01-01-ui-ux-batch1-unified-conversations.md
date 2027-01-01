# 批次 1：统一会话读模型 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 底层仍分存 `chat_threads` 与 `sessions`，但用户看到和操作的统一是「会话」：项目内一个会话列表（可按全部/应用内/原生筛选）、全局足迹消费同一接口，隐藏与改名原子同步两侧，不再靠 `exclude_linked_threads` + `hide_native` 防复活；新建 Worktree 默认移到仓外集中目录。

**Architecture:** 新建纯 Rust 聚合模块 `conversations.rs`（候选输入 → 配对合并 → 过滤分页纯函数）与 `server/conversations_api.rs`；Store 提供跨两表的单事务 hidden/rename；前端用规范化 Map（`key → ConversationSummary`）作为唯一会话对象缓存，列表只存 key，所有会话行共享一个 `conversationMenuEntries` 菜单构建器。

**Tech Stack:** Rust rusqlite/serde/axum、原生 JS/CSS、本机 Playwright Chromium。

**Spec:** `docs/superpowers/specs/2027-01-01-ui-ux-improvement-design.md`

## Global Constraints

- 遵守总路线图 `docs/superpowers/plans/2027-01-01-ui-ux-improvement.md` 的全部 Global Constraints、i18n 命令与测试骨架；前置批次 0 已合入当前分支。
- 不改数据库表结构、不物理并表；旧 `/api/sessions`、`/api/chat/threads` 端点保留兼容，但批次完成后前端项目会话页与时间线**不再请求** `/api/sessions`（全局搜索 API 除外）。
- `manual=true` 只继续约束左栏项目卡收录；收件箱（`project="none"`）可列出未归属会话，不自动建项目卡或写记忆。
- 分页在 Rust 内存做（`project_root` 派生所致），注释只写“减少传输与 DOM”，禁止宣称 SQL 分页。
- 隐藏是可恢复操作：统一列表里的日常「隐藏」**不弹阻断确认框**，直接调用并 toast 提示可在底部/已隐藏面板恢复；物理删除应用内记录才走确认框且明确后果。
- 测试浏览器前先 `cargo build`，临时测试进程只按自 spawn PID 停止。

## Review Focus

- 旧库单边隐藏（thread hidden=1 而 native hidden=0，或反过来）合并时若先过滤再配对会“复活”另一半；必须先合并再按 OR 判 hidden（→ Task 1.1 单测）。
- native session_id 含多个 `:` 时 canonical key 解析不能截断（→ Task 1.1 `parse_conversation_key` 测试）。
- 规范化缓存若列表存对象副本，重命名/隐藏后另一列表仍是旧引用；列表只存 key、统一从 Map 读（→ Task 1.3 跨项目/足迹同步测试）。
- `project` 过滤匹配派生 `project_root` 时，`/repo` 与 `/repo2` 或主仓与 linked worktree 边界不能混淆（→ Task 1.1 / 1.2 边界测试）。
- Worktree 默认移到仓外后，父目录尚不存在且旧后端报 `worktree_parent_missing`；后端补安全建父目录时只清理本次新建的空目录（→ Task 1.4 HTTP 测试）。

---

### Task 1.1: `conversations` 纯合并器、标题清洗与 Store 原子写

**Files:**
- Create: `desktop/src-tauri/src/conversations.rs`
- Modify: `desktop/src-tauri/src/main.rs:8-26`（加 `mod conversations;`）
- Modify: `desktop/src-tauri/src/models.rs`（新增 `ConversationSummary`）
- Modify: `desktop/src-tauri/src/store.rs`（新增两个原子方法 + 同文件 tests 单测）

**Interfaces:**
- Produces（后续所有任务精确引用）：
  - `models::ConversationSummary` 字段：`key: String`、`thread_id: Option<String>`、`native_session_id: Option<String>`、`native: Option<ActivitySession>`、`source: String`、`origin: String`、`title: String`、`workdir: String`、`project_root: Option<String>`、`created_at: String`、`updated_at: String`、`hidden: bool`、`pinned: bool`、`emoji: Option<String>`、`group_id: Option<String>`、`additions/deletions/files_changed: Option<i64>`、`approvals_pending: i64`、`is_running: bool`、`unread: bool`（serde default false）、`last_turn_outcome: Option<String>`（serde default None）、`attention_reasons: Vec<String>`（serde default 空 vec）。除标 `serde(default)` 的三个批次 3 字段（`unread`、`last_turn_outcome`、`attention_reasons`）外，其余照常 derive Serialize/Deserialize；文件内所有构造点（含本模块测试）一次写全字段，避免后续编译破洞。
  - `conversations::is_injected_context_title(text: &str) -> bool`（trim_start 后以 `（系统说明` 或 `(系统说明` 开头）。
  - `conversations::clean_conversation_title(raw: Option<&str>) -> Option<String>`（非注入前缀且 trim 非空才返 `Some(trimmed)`）。
  - `conversations::workdir_basename(workdir: &str) -> String`（去尾 `/` 和 `\`，同时按两者切分取末段；空返 `""`）。
  - `conversations::ConversationKey`：`#[derive(Debug, Clone, PartialEq, Eq)] pub enum ConversationKey { Thread(String), Native(String, String) }`。
  - `conversations::parse_conversation_key(key: &str) -> Option<ConversationKey>`：`strip_prefix("thread:")` 非空 → Thread；`strip_prefix("native:")` 后 `split_once(':')` 两段均非空 → Native(source, rest_session_id)（rest 含冒号原样保留）。
  - `ThreadCandidate { pub thread: ChatThread, pub project_root: Option<String>, pub hidden: bool }`、`NativeCandidate { pub session: ActivitySession, pub project_root: Option<String>, pub hidden: bool }`。
  - `pub fn merge_conversations(threads: Vec<ThreadCandidate>, natives: Vec<NativeCandidate>) -> Vec<ConversationSummary>`。
  - `Store::set_conversation_hidden(&self, thread_id: Option<&str>, native_key: Option<(&str, &str)>, hidden: bool) -> Result<(), rusqlite::Error>`。
  - `Store::rename_conversation(&self, thread_id: Option<&str>, native_key: Option<(&str, &str)>, title: &str, now: &str) -> Result<(), rusqlite::Error>`。

- [ ] **Step 1: 写失败的纯合并与 Store 原子单测**
在 `conversations.rs` 测试模块用 `serde_json::from_value::<ChatThread>(json!({...})).unwrap()` / `ActivitySession` 同样构造（字段有默认，避免手写 20 个字段）；在 `store.rs` tests 用现成 `temp_store("index.sqlite")`、`sample_session(...)` 与 `store.create_thread(&thread)`（`ChatThread` 也可用 serde_json 构造后传给 `create_thread`）：
1. `parse_conversation_key("native:kimi-code:sess:a:b") == Some(Native("kimi-code","sess:a:b"))`，`"thread:t1"` 正常，空串/裸串 None。
2. thread `acp_session_id="native-1"` 与同 source/session native 配对成 **1 条**（`origin="app"`、`thread_id=Some`、`native_session_id=Some`、`native.is_some()`），不再多出一条 native 卡；`session_ref` 链接路径同样测一次；不同 source 同 session_id 不配对。
3. **单边隐藏**：thread `hidden=true`、NativeCandidate `hidden=false` → 结果唯一且 `summary.hidden==true`；反向 thread visible、native hidden → 也 `hidden==true`。只有都不隐藏才 `hidden=false`。
4. `project` 边界不在 merge 内用 `starts_with`：merge 只原样保存候选传入的 `project_root`；另测主仓候选 root=`/repo`、worktree 候选 root=`/repo/.worktree/x` 各自保持传入 root。
5. 标题：thread 标题为 `（系统说明：以下…`、native 有正常标题 → 取 native；两者都无有效标题 → `workdir_basename("/a/b/repo/") == "repo"`；`workdir_basename("C:\\work\\repo\\") == "repo"`；普通 thread 标题优先于 native。
6. Store 原子写：插入 thread + `replace_source` 插入 native，`set_conversation_hidden(Some(tid), Some((src,sid)), true)` 后 `list_threads` 不含该 thread 且 `SessionFilter{hidden:Some(true),..}` 能查到 native，`false` 后两边都恢复可见；`rename_conversation` 后 `get_thread(tid).title` 与 `get_session(src,sid).title`（含 overlay 映射）都等于新标题，确认 `session_overlays.group_id` 未被 upsert 清空。

- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo test conversations`
Expected: 编译失败（模块/类型/方法不存在）。
- [ ] **Step 3: 最小实现合并器、模型与 Store 事务**
- `merge_conversations` 算法：用 native 索引建 `Vec<NativeCandidate>` 与 consumed bool 数组；遍历 thread，找未 consumed 且满足 `(same source && thread.acp_session_id 非空==native.session_id) || (session_ref 非空==session_id)` 的 native 候选（若多条 thread 命中同一 native，先收集配对再按 thread.updated_at 最新、id 字典序决出保留者——实现时简单做法：先按 thread `updated_at DESC, id ASC` 排候选 threads，依次先到先得 native，保证确定性）。配对输出 app summary（`thread_id` Some、`native` 克隆 Some、合并 stats 取 native、`group_id` 取 native、hidden 取两者 OR、pinned/emoji 取 thread、created_at 取 thread、updated_at 取两者较新字符串比较、title 按优先级）。未配对 thread 输出纯 app（`native=None`、`origin="app"`）；未 consumed native 输出纯 native（`origin="native"`、`thread_id=None`、`pinned=false`、`approvals_pending=0` 等默认）。最后按 `pinned DESC, updated_at DESC, key ASC` 排序。`title` 统一 `clean_conversation_title(thread).or_else(clean native).unwrap_or_else(workdir_basename)`（全空允许空串由前端翻译兜底）。
- `Store` 两个方法各自 `self.connection.lock()` 开 `transaction()`：`set_conversation_hidden` 更新 `chat_threads SET hidden=? WHERE id=?` 并用 `INSERT INTO session_overlays (source,session_id,title_override,hidden,group_id,updated_at) VALUES (?, ?, NULL, ?, NULL, ?) ON CONFLICT(source,session_id) DO UPDATE SET hidden=excluded.hidden, updated_at=excluded.updated_at`（保留已有 title_override/group_id）；`rename_conversation` 同步 `UPDATE chat_threads SET title=?, updated_at=?` 和 `title_override` upsert（同样保留 group_id/hidden）；commit。两参数都为 None 是调用方 bug，返回空更新不 panic。

- [ ] **Step 4: 跑测试确认绿**
Run: `cd desktop/src-tauri && cargo test conversations && cargo test store::tests`
Expected: 新增全绿，Store 既有测试不回归（模型只加独立 struct 未改旧结构）。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/src/conversations.rs desktop/src-tauri/src/main.rs desktop/src-tauri/src/models.rs desktop/src-tauri/src/store.rs
git commit -m "feat(conversations): 新增统一会话合并模型与原子隐藏改名"
```

### Task 1.2: `/api/conversations` 接口与 Kimi native title 清洗

**Files:**
- Create: `desktop/src-tauri/src/server/conversations_api.rs`
- Modify: `desktop/src-tauri/src/server/mod.rs`（`pub mod conversations_api;`、在认证 API 路由块内加 3 条 route）
- Modify: `desktop/src-tauri/src/conversations.rs`（新增候选收集/过滤分页 service 函数，供 handler 与 find-by-key 复用）
- Modify: `desktop/src-tauri/src/adapters/kimi_code.rs:203-209` 及其 tests 模块

**Interfaces:**
- Consumes: Task 1.1 的 `merge_conversations` / Store 方法；`chat.list_threads(None)` 返回可见线程、`chat.list_threads(Some(true))` 返回隐藏线程（manager.rs:1464 已证实）；`store.list_sessions(&SessionFilter)`；`resolve_project_root_filtered(&workdir, &home_norm, &manual_roots, &hidden_roots, &mut git_cache) -> Option<String>`；`load_manual_roots` / `load_hidden_roots` / `home_normalized`（参考 `chat_api.rs:186-205` 现成调用）。
- Produces:
  - `conversations::ConversationQuery { pub project: Option<String>, pub origin: String, pub hidden: bool, pub source: Option<String>, pub sources: Vec<String>, pub workdir: Option<String>, pub group: Option<String>, pub query: Option<String>, pub since: Option<String>, pub until: Option<String>, pub attention_only: bool, pub limit: usize, pub offset: usize }`（`attention_only` 本批次解析保存字段，service 暂不因此过滤，避免未实现逻辑假筛选，Batch 3 接管）。
  - `conversations::collect_conversation_summaries(store: &Store, chat: &ChatManager) -> Vec<ConversationSummary>`：固定合并**可见与隐藏全部候选**（无开关参数，统一供 hidden=true/false 过滤和按 key 查找；`project_root` 由 service 用统一 resolver 为每个 workdir 算好填入候选），并把实时 `approvals_pending` 和 `is_running` 填好（approvals 用 `store.pending_approval_counts()`；is_running 用 `chat.active_task_id_for(&thread.id).is_some()`——本批次先填 active turn，后台 activity 扩展不强求）。
  - `conversations::filter_conversations(all: Vec<ConversationSummary>, q: &ConversationQuery) -> (Vec<ConversationSummary>, usize)`：返回切片与过滤后 total；`project` Some `"none"` 匹配 `project_root.is_none()`、Some root 精确等于 `summary.project_root`；`origin` 过滤；`hidden` 先过滤；`source` 与 `sources` 过滤；`workdir` 按规范化路径相等或 `workdir` 落在目标子目录边界内（写纯函数 `path_within(child, root)` 用 Path 组件比较并做单测，`/repo` 不匹配 `/repo2`）；`group` Some `"none"` 匹配 `group_id.is_none()`、其他精确；`query` 对 title/workdir 忽略大小写包含；`since/until` 对 ISO 字符串闭区间/右开区间（`since <= updated_at < until`，文档统一口径）；最后内存分页并计算 has_more（handler 用 `offset + items.len() < total`）。

- [ ] **Step 1: 写失败的 HTTP 集成测试与 Kimi 单测**
HTTP 测试放 `desktop/src-tauri/src/server/mod.rs` 现有 `mod tests` 内，复用 `Runtime::start(home.path(), data.path(), false, true, true)` 和 `start_server(0, runtime)`（参考 `server/mod.rs:263` 的现成测试骨架与 reqwest Client）：
1. 直接往 `runtime.store` 写：一个 app thread（`acp_session_id=Some("n1")`、`source="kimi-code"`、`workdir="/repo/sub"`）+ 通过 `replace_source` 写 native `session_id="n1"`（同目录）和另一个无关联 native `n2`、以及未归属 `/other` native `n3`。`GET /api/conversations?project=/repo` 返回 items 长度 **1**（n1 配对不双现）、`origin="app"`、`thread_id` 非空、`native` 非空；`origin=native` 过滤不含 n1（因为 n1 统一身份是 app 项目项，符合 origin 按主操作身份分类；在规格/前端筛选文案注明「原生」指仅原生足迹的项）。
2. `GET /api/conversations` 默认无重复；`hidden=true` 初始为空。`POST /api/conversations/hide {"key":"thread:<tid>","hidden":true}` 后普通列表无该项、hidden=true 恰有该项且 `thread_id` 与 `native_session_id` 都保留；再发 `hidden:false` 两边都恢复（直接查 store 断言两个 hidden flag 都为 0）。模拟旧单边隐藏（直接 SQL 把 thread hidden=1、native overlay hidden=0）：普通列表也不出现、hidden=true 出现且恢复后两边都 0。
3. `POST /api/conversations/rename {"key":"thread:<tid>","title":"统一新名"}` 后 `/api/conversations` 的标题、原生 `get_session` title 都为「统一新名」；空 title/201 字返回 400，未知 key 返回 **409** 且 JSON `code=="conversation_not_found"`；`parse` 键 `native:kimi-code:n1` 对 native-only 项 rename/hide 也正常。
4. `path` 边界参数 `workdir=/repo` 不包含 workdir=`/repo2` 的项；`limit=1` 时 `has_more=true` 且 total 是全量过滤后数量。
Kimi adapter 单测（`kimi_code.rs`）：把 `is_injected_context_title` 改为 `pub(crate) use` 或直接调 `crate::conversations::is_injected_context_title`，在 title 解析分支加 `!crate::conversations::is_injected_context_title(&text)`；fixture `title="（系统说明：以下是…"` 断言 `session.title == None` 且 `title_source == "fallback"`，普通 `"修复构建"` 仍 `Some` + `"native"`。

- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo test conversations_api`（及 kimi title 测试名）
Expected: 编译失败/路由 404。

- [ ] **Step 3: 实现 service、路由和 adapter 清洗**
- `collect_conversation_summaries`：拉 `chat.list_threads(None)` 与 `Some(true)`（分别标 `hidden=false/true`，按 thread id 去重防意外重叠）→ `store.list_sessions` 分别以 `hidden:Some(false)` 与 `hidden:Some(true)`、`limit:1_000_000`、`offset:0` 拉全部 native（`exclude_linked_threads` 保持 **false**，因为配对由 merge 负责）→ 用 `resolve_project_root_filtered`（共享一个 `git_cache` 和 manual/hidden roots，避免每条重读 git）给各 workdir 填 project_root → 调 `merge_conversations` → 用 `pending_approval_counts` 和 `chat.active_task_id_for` 填 `approvals_pending/is_running`。
- 注意：传进 `merge_conversations` 的 hidden native 候选也必须在 `natives` 向量里，否则配对不到隐藏 native；merge 对配对项 OR hidden，对未配对 native 用候选 `hidden`。确认 `merge_conversations` 对未配对 native 输出 summary.hidden 取 `NativeCandidate.hidden`（若 Task 1.1 漏了此字段用法在此补齐并回跑 1.1 测试）。
- handler 参数解析复用 `super::api::parse_query`（`chat_threads` 就是这么解析的，非 serde extractor），数字 limit 默认 50、上限 1000、必须 >0，offset 默认 0 ≥0。按 key 找 summary 时对 `collect_conversation_summaries`（含隐藏）找 `key` 完全相等项，提取 `thread_id` 与 `native.as_ref().map(|n| (n.source.as_str(), n.session_id.as_str()))` 传给原子 Store 方法（若候选 native 是 None 但 merged native_session_id 有值，优先用 summary.native 字段，保证 native_key 精确存在）。所有响应加 `apply_security_headers`（可复用 `json_response` 已带安全头则沿用，核对现有 helper 行为）。
- `server/mod.rs` 在 `/api/chat/threads` 同一认证路由块内加 `.route("/api/conversations", get(...))`、`.route("/api/conversations/hide", post(...))`、`.route("/api/conversations/rename", post(...))`。
- `kimi_code.rs` 修改字符串 guard，fixture 测试写入后重扫不再入库污染标题（老库脏标题已由统一 `clean_conversation_title` 在展示层清洗）。

- [ ] **Step 4: 跑测试与隔离冒烟**
Run: `cd desktop/src-tauri && cargo test conversations && cargo test kimi_code && cargo build`。
再用临时数据目录 `serve` 启动隔离实例 + curl 带 key 验证 `GET /api/conversations` 200 且响应含 `"items"`。
Expected: 全绿，HTTP 测试对旧 `/api/sessions` 行为无改动断言继续过。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/src/server/conversations_api.rs desktop/src-tauri/src/server/mod.rs desktop/src-tauri/src/conversations.rs desktop/src-tauri/src/adapters/kimi_code.rs
git commit -m "feat(api): 提供统一会话查询与原子隐藏改名端点"
```

### Task 1.3: 前端统一会话缓存、项目单「会话」Tab、统一足迹与同源菜单

**Files:**
- Modify: `desktop/src-tauri/ui/index.html`（在 `.chat-thread-search` 与 `.chat-threads-section` 之间加 `<section id="context-thread-section" class="thread-context-section" hidden><h2 id="context-thread-heading" class="section-title" data-i18n="context.project_threads">当前项目对话</h2><div id="context-thread-list" class="thread-list context-thread-list"></div></section>`）
- Modify: `desktop/src-tauri/ui/app.js`（`chatState` 定义处加缓存字段、`makeSessionButton`/`attachSessionActions`（约 800–866）、`loadTimeline`（约 425）、`loadHiddenSessions`（约 695）、`selectThread` 末尾加载上下文对话、`renderThreadList` 联动隐藏/显隐上下文区、`renderProjectWorkspace` tabs（4064）、`renderProjectTabBody`（4092）、新增统一会话模块函数；`closeThreadMenu` 更新按钮 aria）
- Modify: `desktop/src-tauri/ui/styles.css`（origin 筛选胶囊、`.row-menu-btn`、`.project-row-side`、统一行徽标、项目行菜单按钮间距）
- Modify: `desktop/src-tauri/ui/i18n.js`（中英统一会话/筛选/来源/提示键）

**Interfaces:**
- Consumes: `/api/conversations`、`/api/conversations/hide`、`/api/conversations/rename`；`selectThread`、`switchView`、`showDetails(item.native)`、`openThreadMenu`/`closeThreadMenu`、`chatState.threads` 全量 thread 对象。
- Produces（批次 4 继续复用，不改名）：
  - `ingestConversations(items) -> string[]`：以 `chatState.conversationByKey`（`Map<key, item>`）存对象，返回 key 数组；同一 key 新数据**替换 Map value 为新对象**，所有列表只读 key 再 `getConversation(key)`，不保存散落的可变 item 副本。
  - `getConversation(key) -> item | undefined`。
  - `patchConversationMetaByThread(threadId, patch)`：唯一跨缓存 patch 入口——遍历 `conversationByKey` 中 `thread_id === threadId` 的项更新字段，同时 patch `chatState.threads` 中对应 thread 对象并触发可见统一列表重绘；批次 4 之前项目重命名/置顶/归档后都调它或重新拉取 ingest，禁止手改某个局部数组。
  - `makeRowMenuButton(entriesFn, label)` → 32×32 `⋯` 按钮（`aria-haspopup="menu"`、`aria-expanded` 随全局菜单开关同步，`closeThreadMenu` 统一复位）。
  - `conversationMenuEntries(item, opts = {}) -> Array<{label, run}>`：按项能力组装同源菜单。
  - `openConversationItem(itemOrKey) -> Promise<void>`：`thread_id` 有 → 必要时 `switchView('chat')` 后 `selectThread(thread_id)`；否则有 `native` → `showDetails(item.native)`。
  - `renderContextConversations() -> void` 与 `loadContextConversations(rootPath) -> Promise<void>`：只在 `projectState.enabled && chatState.mode === "thread" && chatState.activeThreadId` 时显示左栏 `#context-thread-section`（标题「当前项目对话」，固定最多 6 条来自 `/api/conversations?project=<encoded-root-or-none>&origin=app&limit=6` 的未隐藏项 keys 存 `chatState.contextConversationKeys`）；数据经 `ingestConversations` 入规范化 Map，行复用紧凑 `.thread-item`（带 `data-thread-id` 与 `is-active` 状态，点击走 `selectThread`）。非 thread 模式隐藏并清空 keys；`loadContextConversations` 用递增请求序号防过期响应覆盖新线程的上下文列表。
  - `setConversationHiddenByKey(key, hidden) -> Promise<boolean>`：调 `/api/conversations/hide`，成功后同步缓存中该 key `hidden` 并刷新当前可见列表与恢复面板。
  - `openUnifiedRenameDialog(item) -> Promise<boolean>`：动态创建独立 `<dialog>`（不复用 `session-rename-dialog` 以免旧全局 save listener 串台），确认调 `/api/conversations/rename`，成功后 ingest 返回的最新摘要（或本地更新 title + `patchConversationMetaByThread`）并关闭销毁 dialog。

- [ ] **Step 1: 写失败的统一列表与缓存测试（Playwright route mock）**
mock `/api/conversations`（捕获所有请求 query）：
1. 项目工作台不再出现「历史足迹」tab：tab 列表为「会话」与「记忆与任务」（收件箱仍单 tab）；`projectState.tab` 若预置 localStorage/内存为 `"history"` 自动归一为 `"threads"`。右侧只有**一个**统一会话列表，没有第二张历史列表、没有 `exclude_linked_threads` 请求参数。顶部 origin 筛选胶囊「全部 / 应用内 / 原生」切换时请求 query 带正确 `origin`。
2. 缓存单源：项目列表已加载 key K，切到「足迹」又拉取到同 key K 且 title 更新；随后回项目页，项目列表渲染的标题也是新值（因为项目行每次渲染从 `getConversation(key)` 读，而非缓存旧对象引用）。
3. 菜单同源与无裸露删除：统一列表每行恰有一个可见 `.row-menu-btn`、没有常驻 `.row-delete-btn`；点击 `⋯` 出现的菜单项 label 与右键行得到的菜单 label 完全一致。app 项菜单含「重命名 / 隐藏（可恢复）」且末项为明确「删除应用内记录…」；native-only 项含「查看原生详情 / 重命名 / 隐藏（可恢复）」，不含需要 thread_id 的分叉/导出对话项。
4. 隐藏与恢复不双写旧端点：点击菜单「隐藏」**不弹 confirm dialog**，发出一次 POST `/api/conversations/hide`（body `{key, hidden:true}`），不发 `/api/sessions/hide`、不发 `/api/chat/threads/hide`；隐藏后行消失，底部「已隐藏记录」/恢复面板点恢复发 `hidden:false` 后行回来。
5. 打开行为分流：`thread_id` 非空项点击行调用打开 thread（mock `/api/chat/thread` 断言请求）；native-only 项点击打开 `#session-dialog` 且详情标题是该 native 标题。点统一「重命名」在动态 dialog 输入提交，只发一次 `/api/conversations/rename`，两页缓存标题同步更新且项目缓存与左栏同源不串台。
6. 时间线加载请求路径变为 `/api/conversations`（不再是 `/api/sessions`），筛选条件 `source`、`workdir`、`since/until`、`group` 透传正确；点一张 linked 时间线卡走 `selectThread` 而非详情弹窗；工作段折叠开关与展开状态仍能工作（`groupWorkSegments` 输入是映射后的 viewSession）。
7. **线程内直接换对话**：进入 thread 模式后左栏 `#context-thread-section` 可见，请求 `/api/conversations` 带当前 thread 的 `project`（`project_root || "none"`）与 `limit=6`，最多渲染 6 个 `.context-thread-list .thread-item`；点击其中另一条 `thread_id` 的行，不离开 thread 界面、不需要先点返回项目，就能直接切到该 thread 并更新 active 高亮。切回 project/start 模式或搜索左栏时上下文区按规则隐藏/让位（项目模式隐藏 section），且过期慢响应不会把上一个项目的上下文列表盖回来。

- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo build` 后运行临时 E2E。
Expected: FAIL（仍请求 `/api/sessions`，仍有历史 Tab 与裸露删除按钮）。

- [ ] **Step 3: 实现规范化缓存与两个消费视图**
- 在 `chatState` 加 `conversationByKey: new Map()`（对象字面量初始化处）；`ingestConversations` 对每项 `map.set(item.key, item)` 返回 `items.map(i=>i.key)`；`getConversation(key)` 纯查 Map。`patchConversationMetaByThread` 对 Map 内匹配项 `map.set(key, {...old,...patch})`，并对 `chatState.threads` 对应元素 `Object.assign(th, patch)`（供 pin/emoji 旧操作兼容），然后调 `refreshConversationViews()`（只重绘当前可见项目列表/时间线，不重拉线程消息）。
- `conversationMenuEntries(item, opts={})`：
  - app 部分（`item.thread_id`）：打开对话 → `openConversationItem(item)`；重命名 → `openUnifiedRenameDialog(item)`；若 `state.workbench.thread_meta` 且 `chatState.threads.find(t=>t.id===item.thread_id)` 找到完整 thread，保留 `threadMetaMenuEntries(thread)`（置顶/emoji 兼容旧 API，动作后调 `loadChatThreads()` 与项目列表重拉 ingest，确保缓存同步）；导出对话（找到 thread 时调 `exportThread`）；交接给其他 Agent（找到 thread 时用 thread 转接/现有 handoff 对话框——若旧对话框只接 native session，统一菜单这一项用「在此项目打开后交接」或直接复用 `fork/handoff` 后端：为避免错把 thread.id 当 native session_id，本任务**不在菜单直接放跨 Agent 交接**，跨 Agent 交接仍在 thread 内现有入口或 native 详情内；菜单只放已验证能工作的项：打开、重命名、隐藏、末项删除应用内记录）。
  - native-only 部分：查看原生详情（`showDetails(item.native)`）、重命名、隐藏（可恢复）。若 `item.native` 且想交接，原生详情弹窗已有「交接给其他 Agent」按钮，菜单不重复。
  - 末项「删除应用内记录…」仅 app 项显示：确认框沿用 `project.thread_delete_confirm`，调 `/api/chat/threads/delete { thread_id, hide_native: true }`（这是唯一保留 `hide_native` 的显式物理删除路径），成功后从 Map 删 key、清 `chatState.threads` 对应项并刷新列表。常规隐藏只用统一 hide，绝不调旧 delete。
- `makeRowMenuButton` 与 `closeThreadMenu`：菜单打开前先把所有 `.row-menu-btn` `aria-expanded=false`，打开当前钮设 true；`closeThreadMenu` 全置 false；点击 document 空白与 Esc 原有关闭路径都走 `closeThreadMenu`。
- 左栏当前项目上下文区：`loadContextConversations(rootPath)` 请求 `/api/conversations?project=${encodeURIComponent(rootPath || "none")}&limit=6`（不带 hidden，接口默认只回未隐藏），只取 items 的 `thread_id` 非空项（当前项目统一列表里 native-only 也可显示吗？切换对话主对象优先只列可切 thread 的应用内项——请求再加 `origin=app` 参数保证全是可直接切换的线程项），keys 存 `chatState.contextConversationKeys` 后调 `renderContextConversations()`。`renderContextConversations` 在非 thread 模式/无 activeThreadId 时设 section.hidden=true 并清空 DOM；否则 section.hidden=false，对 key 从 `getConversation(key)` 取 item 用 `makeThreadSidebarItem`（若 item.thread_id 对应完整 thread 在 `chatState.threads` 找到就传该对象，给根节点额外加 `is-compact` class 与 CSS `.is-compact .thread-path{display:none}`）渲染并高亮 activeThreadId。在 `selectThread` 完成拿到 `thread` 并设置 `selectedRoot` 后调 `loadContextConversations(thread.project_root || "none").catch(()=>{})`，在 `setChatMode` 非 thread 分支调 `renderContextConversations()` 隐藏；左栏搜索框输入非空时上下文区隐藏、清空搜索词且 thread 模式时恢复（在 thread-search input 现有 handler 里调 `renderContextConversations`，让 `renderContextConversations` 判据包含 `!chatState.threadQuery.trim()`）。CSS 加 `.thread-context-section{margin-top:12px;padding-bottom:8px;border-bottom:1px solid var(--line)}`、`.context-thread-list .is-compact .thread-path{display:none}`。
- 项目工作台：
  - 非 inbox tabDefs 改为 `[["threads", `${t("project.tab_conversations")} (${totalOrCount})`], ["memory", t("project.tab_memory")]]`；`openProject` 进入时若 `projectState.tab === "history"` 改为 `"threads"`；删除 tabDefs 中的 `history` 分支与 `renderProjectTabBody` 的 `if (projectState.tab === "history")` 调用（清理不再被引用的 `loadProjectHistoryInto` / `deleteProjectHistorySession` 前先 `grep -n` 确认没有其他调用方；若恢复面板仍引用则一并改统一 API）。
  - `projectState` 加 `originFilter: "all"`；`renderProjectTabBody` threads 分支保留 approvals 区（`loadProjectApprovalsInto`），其下渲染 origin 胶囊 + `<div class="project-thread-list">` + 「加载更多」footer。写 `loadProjectConversationsInto(wrap, root, append=false)` 请求 `/api/conversations?project=<enc>&origin=<origin>&limit=50&offset=<append?current:0>`，ingest 后把 key 列表存于模块/状态 `projectState.conversationKeys`（存 key 不存对象副本），渲染从 `getConversation` 取。行结构与既有 `.project-thread-row` 兼容：左标题（`item.title || t("session.unnamed")`）+ 副行（来源 badge、origin 小标签「应用内」/「原生」、相对路径或时间、待审批 badge）、右侧 `makeRowMenuButton`。行 click（非 button）调 `openConversationItem(item)`。
- 时间线：
  - `loadTimeline` 把 URL 从 `/api/sessions?` 改 `/api/conversations?`，参数沿用 `params`（`limit=1000`、since/until、`source`、`workdir`、`query`、`group`，接口已全部支持）。将返回 `result.items` ingest 成 keys，再把 `state.sessions` 设为 keys 对应的 **viewSession 映射**（仅为兼容 `groupWorkSegments` 的临时视图对象，不放进会话缓存当真相源）：
    `{ source:item.source, session_id:item.native_session_id || item.thread_id, workdir:item.workdir, updated_at:item.updated_at, created_at:item.created_at, title:item.title, additions:item.additions, deletions:item.deletions, files_changed:item.files_changed, group_id:item.group_id || null, source_missing:false, conversation_key:item.key }`。
  - `timelineFingerprint` 纳入 `s.conversation_key`，`renderTimeline` 的 result-count 用服务端 total（把 `state.timelineTotal` 存下来，缺省 `state.sessions.length`），避免 limit 截断时计数假（不显示假精确：显示 `state.timelineTotal ?? state.sessions.length`）。
  - `makeSessionButton` click 改：若 `session.conversation_key` 则调 `openConversationItem(session.conversation_key)`，否则原 `showDetails(session)`；标题 `sessionTitle` 已有 title 或调 `cleanDisplayTitle`——由于后端已清洗并回退目录名，`session.title` 非空优先即可（补 JS 兜底空 title 用 workdir basename）。`attachSessionActions` 开头若 `session.conversation_key`：取 item 用 `makeRowMenuButton`（或保留 `.session-more` class 同样打开 `openThreadMenu(... conversationMenuEntries ...)` 以复用时间线 CSS）并 return，不再走旧 `/api/sessions/rename|hide`。
  - `loadHiddenSessions` 改请求 `/api/conversations?hidden=true&limit=1000`，渲染 item（标题+来源+路径+恢复按钮），恢复按钮调 `setConversationHiddenByKey(item.key, false)` 并刷新时间线；原生单项恢复逻辑收敛为这一个统一入口（前端旧 `/api/sessions/hide` 调用仅留在未迁移的 group 管理里或 grep 确认零残留）。
  - i18n 新增双语键：`project.tab_conversations`（「会话 / Conversations」）、`project.origin_all/app/native`（「全部 / 应用内 / 原生足迹」）、`conversation.hidden_short` 或直接复用现有 toast/确认键、`conversation.hidden_toast`（「已隐藏，可在已隐藏记录中恢复」）、`conversation.restored_toast`（「已恢复显示」）、`session.unnamed` 复用现有。删除不再引用的旧 Tab 键前确认 i18n 对齐仍相等（未引用键可保留，不强删以免其他地方引用）。

- [ ] **Step 4: 跑 E2E、旧菜单/分页/草稿回归与全量 JS 检查**
Run: `node --check desktop/src-tauri/ui/app.js`、i18n 对齐命令、`cd desktop/src-tauri && cargo test`（私有 tmpfs 优先）、临时浏览器 E2E。
补充真实副本冒烟：用真实 `index.sqlite` 复制到临时目录（`--no-watch`）打开项目页与时间线，断言时间线首屏没有两条标题/来源/目录完全相同的 linked 记录，点 merge 第一条会话能打开 thread，且原生无关联项详情弹窗正常。记录「项目对话行不再出现分页 state 双份不同步」验证：在 `⋯` 里置顶后项目列表与左栏置顶区同时更新。
Expected: 全绿，零 pageerror/consoleError。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/i18n.js
git commit -m "feat(ui): 项目与时间线接入统一会话读模型和同源菜单"
```

### Task 1.4: 新建 Worktree 默认改仓外集中目录

**Files:**
- Modify: `desktop/src-tauri/ui/app.js:3769-3778`（`suggestPath` 抽为纯函数）
- Modify: `desktop/src-tauri/src/server/projects_api.rs:1234-1272`（仓外目标父目录创建逻辑）
- Modify: `desktop/src-tauri/ui/i18n.js`（`project.wt_target_hint` 文案更新，键名不变）
- Test: `desktop/src-tauri/src/server/mod.rs`（现有 worktree HTTP 测试同模块新增 1–2 个 e2e）

**Interfaces:**
- Produces: `suggestWorktreeTarget(root, branch)` → 字符串绝对路径（前端纯函数，供 `suggestPath` 调用，批次间命名精确）。
- 后端保留显式仓外路径与旧 `.worktree/` 兼容，但默认不再生成 `<root>/.worktree/...`。

- [ ] **Step 1: 写失败测试**
1. `page.evaluate` 调 `suggestWorktreeTarget("/home/u/merge", "feat/login-2")` → `"/home/u/.worktrees/merge/feat-login-2"`（slug 规则与现逻辑一致：`[^A-Za-z0-9._-]+`→`-`、去首尾 `-.`、空回落 `"branch"`）；Windows 风格 `"C:\\work\\merge"` 与 branch `"a/b"` → `"C:\\work\\.worktrees\\merge\\a-b"`（父目录名用 `.worktrees` 正斜杠或 sep？统一用路径分隔符 sep，测试精确按 `sep` 拼接预期）。根为 `/` 的异常输入回落旧兼容建议或空（防生成 `/.worktrees` 根级目录：若根 parent 是文件系统根 `/`，默认仍放 `/` 下的容器无权限且不合理——对 `workdir_basename` 为根或无父目录时回落 `${root}/.worktree/${slug}` 旧规则兜底；测试普通 `/home/u/merge` 无歧义）。
2. 后端 HTTP e2e：在 tempdir 用 `git init` 建主仓（带一次 commit，参考 `server/mod.rs` 现有 worktree 测试初始化 git 的方法）并 `POST /api/projects/add` 登记为项目。`POST /api/projects/worktree/add` body `path` 指向 `<tmp>/.worktrees/<repo>/<branch>` 且**其父目录 `<tmp>/.worktrees/<repo>` 事先不存在**：断言 HTTP 200（改前 400 `worktree_parent_missing`）、目录真实存在、`git worktree list` 包含它、且 `.git/info/exclude` **没有**因为外部路径多写一行 `/.worktree/`。
3. 若 `git worktree add` 因预置同名分支已占用等原因失败且后端刚新建了空父目录，断言回滚后本次新建的空父目录不残留（而原本已存在的父目录不动）。

- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo test worktree_external_parent`（新测试名 `worktree_external_parent_is_created_safely`）与浏览器纯函数断言。
Expected: 后端 400 `worktree_parent_missing` 红。
- [ ] **Step 3: 实现前后端**
- `app.js` 抽 `suggestWorktreeTarget(root, branch)`：取 sep、trimmedRoot；计算 parentDir（去最后一段后的前缀；若 trimmedRoot 含 sep 且 parent 非空）：slug 规则原样；若 parentDir 非空且非根 → `${parentDir}${sep}.worktrees${sep}${repoName}${sep}${slug}`，否则回落 `${trimmedRoot}${sep}.worktree${sep}${slug}`。`suggestPath` 改 `pathInput.value = suggestWorktreeTarget(root, currentBranch())`。
- `projects_api.rs` `add_worktree`：保留原仓内拒绝规则（除 legacy `in_dot_worktree` 外仍在仓内一律 400）与白名单路径校验。记录 `let mut created_external_parent: Option<PathBuf> = None;`：
  - legacy `in_dot_worktree` 分支照旧 `create_dir_all(parent)`。
  - 外部路径分支若 `parent` 存在但不是目录或不存在：若父目录不存在，调 `std::fs::create_dir_all(parent)`（成功后记录该 `parent` 为本次创建；若多级缺失只记录最深 parent 即可，回滚 `remove_dir` 仅删空目录不会误删非空目录），失败返回 500 `worktree_parent_create_failed`。
  - 后续执行 `git worktree add` 失败分支中，若 `created_external_parent` 有值调 `let _ = std::fs::remove_dir(p)`（`remove_dir` 只删空目录，绝不递归删除！绝不使用 `remove_dir_all`），再返回原错误。外部路径不调用 `ensure_dot_worktree_excluded`（只有 `in_dot_worktree` 调）。
- `i18n.js` 更新 `project.wt_target_hint`：说明默认放在主仓外集中 `.worktrees/<项目名>/<分支>`、不污染仓库目录；既有 `.worktree/` 不受影响。中英同步。

- [ ] **Step 4: 验证**
Run: `cd desktop/src-tauri && cargo test worktree` 与浏览器 worktree 弹窗 E2E（输入 branch 自动填新外部路径；用户手动改过 path 后切 branch 不被覆盖——`pathEdited` 原逻辑保留）。运行测试前后确认测试在隔离临时 git 仓内创建，不在本仓库建 worktree。
Expected: 全绿。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/src/server/projects_api.rs desktop/src-tauri/src/server/mod.rs desktop/src-tauri/ui/app.js desktop/src-tauri/ui/i18n.js
git commit -m "feat(worktree): 新建默认放仓外集中目录并安全创建父目录"
```

## 批次 1 出口验收

- [ ] 跑全量 `cargo test`（私有 `/tmp` 命名空间优先）、`node --check`、i18n 对齐。
- [ ] 用真实 DB 只读副本在隔离实例实测：项目内只有单会话列表、无 linked 双份；模拟/预置一条单边隐藏记录不出现复活且能从 hidden=true 恢复；时间线点 app 项进 thread、点 native-only 开详情；左栏项目卡仍只显示 manual 项目，未因合并多出 `/tmp` 项目卡。
- [ ] 明暗截图交用户确认后再进入批次 2。
