# 批次 3：监督队列、一级 IA 与目录信任 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 为并行多 Agent 建立统一的「待处理」监督出口（持久化未读、待审批、未读失败）与同 Agent Fork，把一级可见导航改为「工作台 / 足迹 / 待处理」并把低频技能页移入设置；把目录信任从前端 localStorage 升级为后端权威持久化信任根与可撤销设置。

**Architecture:** 在 `chat_threads` 增加已读游标与回合结局，复用批次 1 `/api/conversations` 返回 `unread / attention_reasons` 并支持 `attention=true`；前端新增第 4 个 `<main id="view-attention">` 但保持 `data-view` 既有值兼容；目录信任存 `settings.json`，在 `chat_new` / `chat_handoff` / `chat_overlay` / `chat_send` 产生副作用前检查。

**Tech Stack:** Rust rusqlite / axum / serde_json 原子写设置、原生 JS/CSS、Playwright Chromium。

**Spec:** `docs/superpowers/specs/2027-01-01-ui-ux-improvement-design.md`

## Global Constraints

- 遵守总路线图全部 Global Constraints（特别：注意力诚实、目录信任副作用、IA `data-view` 兼容、临时目录与进程纪律）；前置批次 0、1、2 已完成。
- `chat_messages.timeline_seq` 已存在；未读**只比较 `last_read_timeline_seq` 与 assistant 非空正文 `timeline_seq`**，不比墙上时钟。
- 未读 MVP 只覆盖 `thread_id` 非空的应用内对话；native-only 足迹不制造未读点；正常 `is_running` 不进入「需要处理」主列表（放次级折叠区）。
- 目录信任撤销后，后端在 `chat_send` / `chat_new` / handoff / overlay 必须拦截未信任路径；`chat_steer` 属于已在运行回合内插话不打断。
- 设置写盘原子性：现有 `settings::save` 直接写目标文件，本次顺带改为写 `<file>.tmp` 后 `rename` 替换（同目录 rename 原子），避免崩溃写半截 JSON。

## Review Focus

- 预建空 assistant 段或纯思考段不能让未读亮红点；必须只认非空 assistant 正文（→ Task 3.1 Store 测试）。
- 窗口在后台、用户正在看别的线程时收到 SSE 正文不得自动标已读（→ Task 3.1 浏览器 visibility/线程测试）。
- 从「待处理」打开一条未读失败后，该项应立即退出主队列，但对话内失败徽标不丢（→ Task 3.1/3.2 测试）。
- handoff 未显式传 `workdir` 时若直接拿 `None` 过信任检查会漏防；必须先从源 thread/session 解析真实 workdir（→ Task 3.4 安全测试）。
- 字符串前缀信任 `/trusted/root2` 误命中 `/trusted/root`、设置 PUT 清空 `trusted_dirs` 后后端缓存未刷新导致撤销无效；本计划不缓存 trusted_dirs（每次请求读 settings 或短生命周期直接读文件，配置很小）并用 Path 组件匹配（→ Task 3.4 撤销立即生效测试）。

---

### Task 3.1: 持久化已读游标与回合结局、read 接口与 attention 实算

**Files:**
- Modify: `desktop/src-tauri/src/store.rs`（迁移区加两列、`THREAD_COLUMNS`（约 1075）与 `thread_from_row`（约 1095）、`create_thread` INSERT 列表、新增 read/outcome/unread 方法）
- Modify: `desktop/src-tauri/src/models.rs:132`（`ChatThread` 加两字段，`#[serde(default)]`）
- Modify: `desktop/src-tauri/src/chat/manager.rs`（`begin_turn` 写 running、`finish_tracked_turn` 包装替换各 `turn.finish()` 点）
- Modify: `desktop/src-tauri/src/server/chat_api.rs`（新 `POST /api/chat/threads/read` handler）与 `server/mod.rs`（路由）
- Modify: `desktop/src-tauri/src/conversations.rs`（`collect_conversation_summaries` 填 `unread/last_turn_outcome/attention_reasons`，`filter_conversations` 实现 `attention_only`）

**Interfaces:**
- `ChatThread` 增 `pub last_read_timeline_seq: i64`（`#[serde(default)]`）、`pub last_turn_outcome: Option<String>`（`#[serde(default)]`）。`THREAD_COLUMNS` 在末尾按顺序加 `last_read_timeline_seq, last_turn_outcome`，`thread_from_row` 对应索引 `row.get::<_, i64>(last_idx)?`（当前末尾索引 15，加后 16、17——实现时以数组 `.len()-2` 常量或显式列索引注释核对，所有 `SELECT {THREAD_COLUMNS}` 都自动同步）。
- Store 新方法：
  - `mark_thread_read(&self, thread_id: &str, up_to_seq: Option<i64>) -> Result<(i64, bool), rusqlite::Error>`：transaction 内取目标 seq（参数 None 则 `max_timeline_seq(thread_id)`；若仍 0 且游标已更大则保留更大游标），写 `last_read_timeline_seq = MAX(COALESCE(last_read_timeline_seq,0), target)`，commit 后返回 `(stored_seq, has_unread_assistant_text(thread_id, stored_seq)?)`。
  - `set_thread_turn_outcome(&self, thread_id: &str, outcome: &str) -> Result<(), rusqlite::Error>`。
  - `has_unread_assistant_text` / `max_timeline_seq` 已在批次 2 建好（若批次 2 未建 max 则在此补，签名沿用规格）。
- `ChatManager::finish_tracked_turn(&self, thread_id: &str, turn: &TurnHandle, outcome: &str)`（`fn` 私有）：先 `store.set_thread_turn_outcome` 再 `turn.finish()`。
- HTTP `POST /api/chat/threads/read` body `{ "thread_id": "...", "up_to_seq": 123? }` → `{ "last_read_timeline_seq": n, "unread": bool }`。

- [ ] **Step 1: 写失败的 Store、manager 结局与 API 测试**
1. Store（用 `temp_store`）：
   - 线程刚建 `last_read_timeline_seq=0`、`unread=false`（无消息）。写一条普通 assistant 非空正文（`append_chat_message`）→ `has_unread_assistant_text(tid,0)` true。用预建空段行（`append_segment_message` 空 content）→ 未读仍为 true/false 不增加？断言对只有空段无正文的线程 `unread=false`（不亮假红点）。
   - 调 `mark_thread_read(tid, None)` 后 `unread=false`、返回游标等于当前 max seq；再 `mark_thread_read(tid, Some(旧更小seq))` 游标**不倒退**；再追加一条新 assistant 文本后 `unread=true`，追加 user 自己消息本身不制造新的 assistant 未读（在已读新回复后再插 user 行断言 unread 仍 false）。
2. manager 结局（沿用 `test_acp_override` 假 agent + `E2E_MUTEX`）：
   - 假 agent 正常完成一轮后 `chat_threads.last_turn_outcome == Some("completed")`；取消一轮后 `Some("cancelled")`；假 agent 发 error/失败退后 `Some("failed")`；新回合刚开始运行中时为 `Some("running")`。
   - 直接 grep 证明 `manager.rs` 中不再残留未经包装的裸 `turn.finish();`（除 `finish_tracked_turn` 内部那一处；测试或注释里的除外）。
3. HTTP（放 `server/mod.rs` tests 复用 `Runtime::start`/`start_server`）：
   - 插入含 assistant 文本的 thread，`GET /api/conversations` 该项 `unread:true`、`attention_reasons` 含 `"unread"`；`POST /api/chat/threads/read {"thread_id":tid}` 后 `unread:false`。
   - 设置 outcome `"failed"` 且再写一条未读 assistant 文本 → `attention_reasons` 同时含 `"unread"` 和 `"failed"`；再写 `chat_approvals` pending（或通过现有建审批测试 SQL 插入 pending 行）→ 含 `"approval"` 且 `attention=true` 过滤排序中该带审批项排在只有 unread 的项前面；另一项只有 `is_running=true` 无 approval/unread → **不出现在 `attention=true` 返回的 items**。
   - native-only 会话即使很新 `unread` 也为 false。

- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo test unread_attention`
Expected: 编译失败/字段不存在。
- [ ] **Step 3: 实现后端**
- 迁移 `ALTER TABLE chat_threads ADD COLUMN last_read_timeline_seq INTEGER NOT NULL DEFAULT 0` 与 `ADD COLUMN last_turn_outcome TEXT`（容错重复 ALTER）。`THREAD_COLUMNS` 与 `create_thread` 同步：`create_thread` 的 INSERT 列清单增加两列或依赖 DEFAULT（依赖 DEFAULT 最稳：`create_thread` 不改 INSERT 列列表，`thread_from_row` 新字段从 SELECT 末位读，旧库迁移 DEFAULT 0 自动生效；`ChatThread` 新建字面量初值给 `0`/`None`）。核对 `THREAD_COLUMNS` 是否含 `hidden`（前面看 `thread_from_row` 没 hidden，SELECT 15 列正好 0..15，追加第 16/17 列读 `row.get(16)?` 和 `row.get(17)?`，实现时用命名常量或列清单 slice 位置核对编译测试）。
- `collect_conversation_summaries` 在 merge 后遍历 summary，若 `thread_id` Some：从对应 thread（map by id）取 `last_read_timeline_seq` 与 `last_turn_outcome`，调 `store.has_unread_assistant_text(tid, last_read)` 设 `summary.unread`；`summary.last_turn_outcome = th.last_turn_outcome.clone()`；`attention_reasons` 顺序：若 approvals_pending>0 push `"approval"`；若 unread push `"unread"`（若 outcome=="failed" 同时 push `"failed"`，把 `"failed"` 排在 `"unread"` 前使顺序为 `["approval"?,"failed"?,"unread"?]`，明确代码顺序 approval → failed → unread，只加一次 unread）。若 `is_running` 为 true push `"running"`（仅作次级区与信息标记）。
- 排序主待处理：在 `filter_conversations` 当 `q.attention_only` 时，先过滤 `reasons` 包含 `"approval" | "failed" | "unread"` 任一项的 summary（**纯 running 被排除**），并给排序权重 `approval=0, failed=1, unread=2`（取项拥有的最小 rank，即同时有审批+未读按 approval 0），同 rank 按 `updated_at DESC, key ASC`；`attention_only` 为 false 时保持原统一列表排序（不要因 unread 改变项目常规列表顺序）。
- `chat_threads/read` handler 校验 thread 存在（`chat.get_thread` Err 走现有 `chat_error`）与 `up_to_seq` 非负整数，调 `mark_thread_read` 返回 JSON 并带安全头；路由加在 `/api/chat/threads` 系列同认证块。
- manager 结局：
  - 在 `begin_turn` 确认启动、放入 `turns` 前（或 `start_turn_internal` 成功路径）`let _ = self.store.set_thread_turn_outcome(&thread_id, "running");`。
  - 新增私有 `finish_tracked_turn(&self, thread_id: &str, turn: &TurnHandle, outcome: &str)`；盘点 `grep -n "turn.finish()" src/chat/manager.rs` 列出的全部位置（约 5029、5125、5136、5148、5172、5197、5303、5442，行号随改动漂移以 grep 为准）：错误 `settle_turn(..., Some(...))` 后传 `"failed"`（若同时 `turn.is_cancelled()` 则优先 `"cancelled"`，规则统一为 `if turn.is_cancelled() {"cancelled"} else {"failed"}`），正常完成路径传 `"completed"`，明确 cancel 路径传 `"cancelled"`；全部改为 `manager.finish_tracked_turn(&thread_id, &turn, outcome)`（`self` 可用处 `self.finish_tracked_turn`），`finish_tracked_turn` 内最后一行仍是 `turn.finish()`（grep 只剩包装函数内 1 处）。若正常完成代码在循环外通过条件分支 finish，先确保每处 outcome 分类准确再替换，别一刀切全传 completed。

- [ ] **Step 4: 跑测试与重启持久验证**
Run: 私有 `/tmp` 命名空间 `cargo test unread_attention` 和 `cargo test chat::manager::e2e_tests`（或全量 cargo test）。
验证未读持久性：写未读正文后关掉一个临时 Store 句柄重开同一 SQLite 文件（或 HTTP 重启隔离 serve 实例同 `--data-dir`），游标和 unread 仍为已读状态，证明不落内存/localStorage。
Expected: 全绿。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/src/store.rs desktop/src-tauri/src/models.rs desktop/src-tauri/src/chat/manager.rs desktop/src-tauri/src/server/chat_api.rs desktop/src-tauri/src/server/mod.rs desktop/src-tauri/src/conversations.rs
git commit -m "feat(attention): 持久化已读游标与回合结局并计算注意力原因"
```

### Task 3.2: 顶栏「工作台 / 足迹 / 待处理」与待处理一级视图

**Files:**
- Modify: `desktop/src-tauri/ui/index.html:35-39`（tabs）、新增 `<main id="view-attention">`（放在 `view-chat` 后或 `view-skills` 后均可，CSS 与外层卡片骨架协调）、`#view-skills` 头部加返回按钮、settings dialog 加「技能管理」入口按钮
- Modify: `desktop/src-tauri/ui/app.js:2339`（`switchView`）、`syncSkipLink`（批次 0 定义）、`selectThread`（标已读）、SSE 文本处理处（可见时标已读）、`handleChatEvent`/轮询（更新 badge）、新增注意力渲染与技能返回逻辑
- Modify: `desktop/src-tauri/ui/styles.css`（`.attention-area` 布局、`.attention-row`、未读点、topbar 角标、skill 返回行）
- Modify: `desktop/src-tauri/ui/i18n.js`（新视图标签/筛选/原因/toast 键，zh/en 对齐）

**Interfaces:**
- 顶栏 `#view-tabs` 子项精确为 3 个：`data-view="chat"`（标签 `view.chat` 值改「工作台 / Workspace」）、`data-view="timeline"`（标签 `view.timeline` 值改「足迹 / History」）、`data-view="attention"`（新按钮 `id="attention-view-tab"`、`role="tab"`、`aria-selected="false"`，标签 `view.attention`「待处理 / Inbox」+ `<span id="attention-tab-badge" class="attention-tab-badge" hidden></span>`）。
- `switchView(view)` 支持白名单 `["chat","timeline","skills","attention"]`；`syncSkipLink` 白名单同步扩到 4 个（href `#view-<view>`，因 `<main id="view-attention">` 命名与既有三个完全一致）；维护 `chatState.lastMainView`（进入 skills 前记住当前主视图，默认 `"chat"`）。
- 新增 `refreshAttentionSummary()`：拉 `/api/conversations?attention=true&limit=100`，缓存 `chatState.attentionItems` 与 `chatState.attentionTotal`，更新 `#attention-tab-badge`（数量 >0 显示数字，>99 显示 `99+`；0 隐藏），若当前 `view==='attention'` 同时重绘视图。轮询挂到现有轻量状态刷新周期（例如现有 4s activity 轮询 tick 每 2 个 tick 或 8s 调一次，页面 `document.hidden` 时降频/暂停，不另起 1s 定时器）。
- 新增 `markThreadRead(threadId, upToSeq)`：POST read 接口，更新本地缓存 thread/会话项的 unread（本地乐观立即去掉未读点，失败回滚不阻塞 UI）；UI 调用点在 `selectThread` 成功渲染后（取当前持久消息 max `timeline_seq` 传 `up_to_seq`）以及 SSE 新 assistant 正文到达且该 thread 正被打开且 `document.visibilityState === "visible"` 时。

- [ ] **Step 1: 写失败的 IA 与注意力浏览器测试（route mock）**
1. `#view-tabs` 内可见 tab 的 data-view 顺序严格为 `["chat","timeline","attention"]`，文案中文为「工作台 / 足迹 / 待处理」；tablist 内**不存在** `[data-view="skills"]`，但 `#view-skills` 仍在 DOM；settings dialog 内存在「技能管理」入口按钮。点该入口（先打开 settings dialog）后 dialog 关闭、body `data-view==="skills"`、`#view-skills` 显示、`#view-attention` 隐藏；点技能页「返回工作台/返回」按钮回到进入 skills 前的视图（若从足迹进入则回 `#view-timeline`）。
2. 打开 attention tab 后 body `data-view==="attention"`、3 个 tab 中 attention `aria-selected="true"`、skip-link `href` 为 `#view-attention`；attention 主列表请求 URL 含 `attention=true`。
3. mock `attention=true` 返回 3 条：`approval`（含 approvals_pending 1）、`failed+unread`、纯 `unread`；主列表按此顺序显示（纯 running 不在主列表）；角标显示 `3`。点第 3 条 unread 行（thread_id 对应）后：先切回 chat 视图并请求/打开该 thread（mock `/api/chat/thread`），随后调用 `POST /api/chat/threads/read`，且 mock 第二次拉 attention 返回只剩 2 条时角标变 `2`（或本地乐观从 `attentionItems` 移除该 thread 的 unread/failed reason，若无其它 reason 则移出列表）。
4. **后台不清未读**：打开线程 A 后模拟 `document.visibilityState` 为 `"hidden"`（用 `Object.defineProperty(document,'visibilityState',{configurable:true,value:'hidden'})`）并触发一条带新 `segment_message_id`/`timeline_seq` 的 text SSE，断言没有发出对应新 seq 的 read POST；切回 `visible` 但**停留在别的线程 B** 也不发；切回线程 A 打开后才发 read。纯空段/无正文 text 不触发额外标记。
5. 移动端/900px 下三个一级 tab + 顶栏搜索/按钮不溢出视口（`topbar.scrollWidth <= topbar.clientWidth` 或 flex-wrap 正常换行不互相遮挡）。

- [ ] **Step 2: 确认红**
Run: 临时脚本
Expected: FAIL（tabs 仍是项目/时间线/技能，无 attention main）。

- [ ] **Step 3: 实现 IA、视图与注意力渲染**
- HTML：把原 skills 按钮从 `#view-tabs` 移到 `#settings-dialog` 顶部新区块 `<section class="settings-section settings-entry-section"><h3 class="section-title" data-i18n="settings.manage_skills">技能管理</h3><button id="open-skills-from-settings" class="button button-dark" type="button" data-i18n="settings.open_skills">打开技能管理</button></section>`（文案 i18n 属性首帧静态后用 i18nApplyStatic 处理）。`#view-tabs` 在 timeline 按钮后插入 attention 按钮。新增 `<main id="view-attention" class="shell attention-shell" hidden aria-labelledby="attention-heading" tabindex="-1"><section class="attention-area">...`（结构简洁：header 含 eyebrow「INBOX」、`h2#attention-heading` 文案 `view.attention`、右侧 `#attention-count-meta`；工具行放筛选胶囊 `全部 / 待审批 / 未读`（`data-att-filter="all|approval|unread"`，客户端过滤已取回 items）；`<div id="attention-main-list">` 与 `<details id="attention-running-panel" class="attention-running-panel"><summary>...</summary><div id="attention-running-list"></div></details>`）。
- 技能页 `<header class="skills-header">` 左侧标题组前或上方加 `<button id="skills-back-button" class="text-button" type="button">← 返回</button>`（SVG arrow-left 或文字返回，不用字符图标混排，用 iconNode("arrow-left") + span 文案）。
- `switchView` 先读原实现（2339 起约 25 行），按现有循环 `.view-tab` 显隐 main 的方式扩展：显式 main 映射表 `{ chat:"view-chat", timeline:"view-timeline", skills:"view-skills", attention:"view-attention" }`，非法值回落 `"chat"`；若目标 `"skills"` 且当前 body dataset.view 非 skills 记 `chatState.lastMainView = 当前view`（仅当前在 chat/timeline/attention 时记）。循环三 main 外加 view-attention 的 `hidden` 严格按映射；`.view-tab` `is-active/aria-selected` 按 `dataset.view===view`（skills 时三 tab 均 false）；body.dataset.view=`view`；调 `syncSkipLink(view)`。保留 `switchView` 原有的各视图数据加载触发逻辑，并加 `if (view==="attention") renderAttentionView()`。若原代码用固定三元式切三个 main，改为映射表以免遗漏。
- settings 打开 skills 按钮：`#settings-dialog.close()` 后 `switchView("skills")`；`#skills-back-button` click `switchView(chatState.lastMainView || "chat")`。
- 顶栏空间：技能移出后仍只有 3 个 tab，其中「工作台」3 字、「足迹」2 字、「待处理」3 字比原「项目/时间线/技能」宽度接近；给 `.attention-tab-badge` 胶囊样式绝对或 inline-flex 间距 4px，`white-space:nowrap`；窄屏 ≤1000 隐藏 `.local-label` 已有，给 tab padding 略收紧 `8px 10px` 并测试 900px 无溢出。
- `renderAttentionView()`：
  - 调用 `api("/api/conversations?attention=true&limit=200")` 后 `ingestConversations(items)`，但主列表保存返回顺序的 keys（服务端已按 approval/failed/unread 排好）；另外再拉 `GET /api/conversations?attention=false&limit=200` 只为取 `is_running`？避免额外全量拉取：**后端 `/api/conversations?attention=true` 只返回 actionable 项**，运行中次级区数据复用现有后台活动摘要或拉 `/api/conversations?origin=all&limit=200` 过滤 `item.is_running`（限 200 已足够次级参考，或更好后端支持 query `running=true` 仅按 `is_running` 过滤——选择加清晰后端参数 `running=true`：在 Task 1.2 handler 增加识别 `running=true` 参数（仅 3 行过滤）并在 `ConversationQuery` 加 `running_only: bool`（serde/解析默认 false），子计划在此明确该接口扩展，测试覆盖纯 running 可通过 `running=true` 查到）。这样视图只发两个明确小请求：`attention=true` 与 `running=true`（可并行 Promise.all）。
  - 主列表每行复用 `.project-thread-row` 视觉：标题 + 原因 chips（`approval` 锈红「待审批 N」、`failed` 红「失败未读」、`unread` 蓝绿/品牌点「新回复未读」）+ 来源徽标/项目名/更新时间；`unread` 项标题加 `.is-unread` 字重与左侧小圆点。点击调 `openConversationItem(item)`（其内部 `selectThread` 会触发已读逻辑）；点完后立即本地把该项的 unread/failed 原因从 `chatState.attentionItems` 剔除（若还有 approval 原因则保留但去 unread），即时重绘主列表与角标（下一次轮询以服务端为准）。
  - 筛选胶囊 `approval` 只留含 approval 项，`unread` 只留含 unread/failed 项；计数与空态文案明确（「没有需要处理的事项」+ 次级折叠「仍在后台运行（N）」）。运行区行点击同样打开对话但不把 running 当 actionable 删除。
- 已读调用实现细节：
  - `markThreadRead` 做防重：若本地缓存 `last_read_sent_seq >= upToSeq` 直接 resolve；否则立即记 `last_read_sent_seq`（内存 map），POST 失败时回退该缓存值允许下次重试。body `up_to_seq` 取参数给定值。
  - `selectThread` 在 `renderThreadMessageList` 后计算已加载 `result.messages` 中最大 `timeline_seq`（无则 undefined → body 不带 up_to_seq 让后端取 max）调 `markThreadRead(threadId, maxSeq)`（异步 `.catch(()=>{})` 不阻塞打开）。这保证点开「待处理」条目立即清未读。
  - SSE `text` 分支：仅当 `threadId === chatState.activeThreadId && document.visibilityState === "visible" && event.text`（非空正文，thought/tool 不触发）时用 `Number(event.timeline_seq)`（有效正数才传）调 `markThreadRead(threadId, seq)`；如果 SSE 被拆成同一消息多个 text chunk 各自同 seq，去重缓存挡掉重复请求。

- [ ] **Step 4: 验证 IA、a11y、中英文与视图往返**
Run: `node --check`、i18n 对齐命令、`cd desktop/src-tauri && cargo test && cargo build`、临时 E2E。
补测：英文界面三个 tab 为 `Workspace / History / Inbox` 且无裸键；`?view=timeline` 或既有初始视图恢复逻辑若存在（搜 localStorage last view）对 `"skills"` 或旧值不会白屏；Task 0.2 的 ArrowRight tab 键盘测试在 3 个新 tab 上仍通过（ArrowRight 在 工作台→足迹→待处理 间循环）。
Expected: 全绿、无 pageerror/CSP 错误。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/src/conversations.rs desktop/src-tauri/src/server/conversations_api.rs desktop/src-tauri/ui/index.html desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/i18n.js
git commit -m "feat(nav): 一级导航改为工作台足迹与待处理监督队列"
```
（若 `running=true` 参数直接写在批次 1 既有 `ConversationQuery` 字段，就暂存对应 `conversations.rs` 文件并在 diff 中确认只含本任务改动。）

### Task 3.3: 同 Agent「在此处分叉」复用 handoff 接流链路

**Files:**
- Modify: `desktop/src-tauri/ui/app.js:1440-1480`（`createHandoff` 成功段抽公共函数）、`conversationMenuEntries`（批次 1 定义，加菜单项）、线程内菜单/头部动作可选项
- Modify: `desktop/src-tauri/ui/i18n.js`（`fork.action`、`fork.toast`）
- 后端**零改动**（复用 `POST /api/chat/handoff` 现有 `__thread__` 分支，manager.rs:4365 已核实）

**Interfaces:**
- Produces:
  - `forkConversationThread(threadId, targetSource, workdir) -> Promise<object>`：POST `/api/chat/handoff`，body 精确 `{ source_session: "__thread__:" + threadId, target_source: targetSource, workdir: workdir || null, polish: false }`，返回接口 JSON（失败抛原 api error）。
  - `adoptStartedThreadResult(result, toastKey)`：从原 `createHandoff` 的 `if (result.project_created)...` 到 `consumeTaskStream` 段原样抽出（toast 用传入 key 替代写死 `handoff.created`；其余逻辑逐行保持一致）；`createHandoff` 与 fork 成功后都调它。

- [ ] **Step 1: 写失败的分叉请求与接流测试（Playwright route mock）**
1. 对统一列表 app 项或线程菜单点击「用当前 Agent 分叉」：断言发出的 POST 恰好是 `/api/chat/handoff`，body `source_session === "__thread__:<id>"`、`target_source` 等于该项 `source`（而非默认全局选中的另一个 Agent）、`polish === false`；**不请求** `/api/chat/new` 或自己拼 prompt。
2. mock 返回与真实 handoff 相同结构 `{ thread:{id:"fork-1", source:...}, task_id:"task-fork-1", project_root:..., project_created:false, stats:{} }` 后断言：视图切到 `chat`、调用加载 threads/projects、`chatState.streams["fork-1"].taskId === "task-fork-1"`、`selectThread` 拉到了 fork-1 的消息、并建立指向 `/api/chat/stream?...task_id=task-fork-1` 的流连接（拦截 SSE route 返回一段假 `text` + `done` 或 abort 流，断言接流函数被触发且输入区切到运行状态）。`createHandoff` 原有普通交接路径重跑同一断言无回归（证明抽函数没破坏原链路）。
3. 后端错误（如目标 executable 不存在返回 400/409）时 toast 报错、原对话仍在、不留下 `chatState.streams` 假运行项。

- [ ] **Step 2: 确认红**
Run: 临时脚本
Expected: FAIL（菜单无分叉项、`forkConversationThread` 不存在）。
- [ ] **Step 3: 抽公共函数并加菜单入口**
- 把 `createHandoff` `try` 块里 POST 成功之后的处理段原样移入 `async function adoptStartedThreadResult(result, toastKey)`（`showToast(t(toastKey))` 替代固定 `t("handoff.created")`；`result.project_created`、`stats.warning`、switchView、load、stream 初始化、selectThread、consumeTaskStream 原顺序不动）。`createHandoff` 改为 `await adoptStartedThreadResult(result, isView ? "overlay.created" : "handoff.created")`。
- `forkConversationThread` 按精确 body POST 并返回 response；菜单项文案用 `t("fork.action", { agent: sourceLabel(item.source) })`（zh「用当前 Agent 分叉」/ en「Fork with current agent」或参数化 `用 {agent} 分叉`——推荐参数化，选项直观）。在 `conversationMenuEntries` 中仅当 `item.thread_id` 存在时插入到「重命名」之后；若直接在线程内 `⋯` 菜单（`threadSidebarMenuEntries` 目前左栏只显示项目树较少见，线程头部/工作台行菜单共用 `conversationMenuEntries` 即可覆盖主要入口）。
- 菜单 click handler 执行异步 fork：按钮临时 disable 防双击，`forkConversationThread(...).then(r => adoptStartedThreadResult(r, "fork.toast")).catch(err => showToast(...))`，`finally` 恢复按钮。若 `openThreadMenu` 的 entry.run 不支持 await 也没问题（异步自处理 catch，不返回未处理 rejection——所有 promise 链末尾必须有 `.catch`）。

- [ ] **Step 4: 跑测试**
Run: `node --check`、i18n 对齐命令、浏览器脚本；后端复用现有 `create_handoff_thread` 测试确认 `__thread__` 行为零改动。
Expected: 全绿。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/app.js desktop/src-tauri/ui/i18n.js
git commit -m "feat(fork): 支持同 Agent 一键分叉并复用交接直播链路"
```

### Task 3.4: 后端权威目录信任（持久化、409 前置门禁与撤销）

**Files:**
- Modify: `desktop/src-tauri/src/settings.rs`（白名单 `trusted_dirs`、原子写、路径规范化与信任匹配纯函数）
- Modify: `desktop/src-tauri/src/server/chat_api.rs:441`（`chat_new`、`chat_send`、`chat_steer` 不动或按规格只查前两者 + handoff/overlay 在 chat_api）与 `desktop/src-tauri/src/server/chat_api.rs` 的 `chat_handoff`（1222）/ `chat_overlay`（文件下方）
- 若 `chat_handoff`/`chat_overlay` 目标 workdir 解析需后端 helper，加在 `chat/manager.rs` 或 `chat_api.rs`（只读查 thread/session，不开会话）
- Modify: `desktop/src-tauri/ui/app.js:5981-6025`（删除 localStorage 信任权威；`createThread` 处理 409 确认重试；`sendPrompt` 处理 `chat_send` 409 信任重试）、设置弹窗渲染绑定段（约 `settings` 初始化/save 处）
- Modify: `desktop/src-tauri/ui/index.html:404-447`（`#settings-dialog` 加「已信任目录」section 与列表/空态容器）与 `styles.css`、`i18n.js`
- Test: `desktop/src-tauri/src/settings.rs` tests（若无测试模块则新建）与 `server/mod.rs` HTTP e2e

**Interfaces:**
- `settings.rs`：
  - `pub const MAX_TRUSTED_DIRS: usize = 200;`
  - `load(data_dir)` 默认 JSON 增加 `"trusted_dirs": []`，读入若非数组或非字符串项归一化为有效字符串数组（规范化函数：绝对路径、去尾 `/` 或 `\`（根 `/` 本身保留但单独判风险）、trim 非空且 ≤1000 字符、去重、截断前 200；非绝对路径丢弃）。
  - `save` 白名单处理 `payload["trusted_dirs"]`（数组才接受并同样规范化；非数组忽略保持现值），写文件改 `.json.tmp-<pid>` 写入后 `std::fs::rename` 原子替换；整个 `save` 的 load→merge→写临时文件→rename 过程持有 settings.rs 模块级 `static SETTINGS_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());`（抗毒化 `unwrap_or_else(|e| e.into_inner())`），防两个并发 PUT 相互覆盖。
  - `pub fn add_trusted_dirs(data_dir: Option<&Path>, roots: &[String]) -> Result<Value, String>`：同一 `SETTINGS_WRITE_LOCK` 下（内部抽不带锁的 `save_locked` 避免二次加锁死锁）读取最新 `load` 的 `trusted_dirs`、并入 `roots` 规范化去重后调 `save_locked` 落盘。所有后端信任确认路径必须调它传增量根，绝不先在外部 load 拼好整表再 save（那样并发仍可能丢更新）。
  - `pub fn is_workdir_trusted(data_dir: Option<&Path>, workdir: &str) -> bool`：读 `load(data_dir)["trusted_dirs"]`，对每个信任根用 `Path::new(workdir).starts_with(Path::new(root))`（Rust Path 组件比较，`/foo/bar2` 不以 `/foo/bar` 组件为前缀；先把两边词法规范化去 `.` 组件或统一绝对路径后比较，不解析软链也行但两侧口径一致，推荐 canonicalize 存在路径或 lexical normalize）。测试 `/tmp/x/root2` 不命中 `/tmp/x/root`。
- 后端 handler 门禁 helper（放 `chat_api.rs` 内 `fn ensure_trusted_or_409(state:&SharedState, workdir:&str, payload:&Value) -> Result<(), Response>`）：
  - 若 `settings::is_workdir_trusted(state.runtime.data_dir.as_deref(), workdir)` → `Ok(())`。
  - 否则读 `trust_dir = payload.get("trust_dir").and_then(Value::as_bool).unwrap_or(false)`、`trust_parent = ...unwrap_or(false)`：若 `trust_dir` 不为 true → 返回 `Err(trust_required_response(workdir))`（HTTP 409，body JSON 含 `error:"directory_untrusted", code:"directory_untrusted", message:"directory not trusted", workdir, parent`（parent 由 `Path::parent` 给出或空串））。
  - 若 `trust_dir` 为 true → 计算要持久化的根 `chosen = if trust_parent { parent } else { workdir }`，直接调 `settings::add_trusted_dirs(state.runtime.data_dir.as_deref(), &[chosen])` 原子并集保存（原子写入成功后才返回 `Ok(())`；保存失败返回 500，绝不无持久化裸放行；严禁外部先 load 再传整表覆盖）。
- 前端 `createThread` / `sendPrompt` 重试契约：捕获 `error.payload?.code === "directory_untrusted"`（同时兼容 `error.payload?.error`），调 `confirmDirectoryTrust(workdir, parent)`（复用 `confirmDialog` 扩展或新建带 checkbox 的小 `<dialog>`——`confirmDialog` 现不支持 checkbox，所以新建一个小 Promise dialog helper `promptTrustDirectory(workdir, parent)` 返回 `{ ok:boolean, trustParent:boolean }`，Esc/取消返回 `{ok:false,trustParent:false}`），确认后重发原请求并附 `{ trust_dir: true, trust_parent }`；取消返回原失败路径不循环弹窗。

- [ ] **Step 1: 写失败的安全与信任单测/HTTP 测试**
settings 单测：
- `save` 写非绝对路径、`""`、重复项、超长项 → `load` 只含规范化去重后的绝对路径；`/tmp/trust-a` 信任后 `/tmp/trust-a/sub` 为 true、`/tmp/trust-a2` 为 **false**；PUT 传 `trusted_dirs: []` 后立刻 `is_workdir_trusted` false（无缓存残留）；写文件是有效 JSON 且无 `.tmp` 残留。
HTTP 集成测试（`server/mod.rs` tests 用隔离临时 HOME 与 data_dir，`Runtime::start`）：
1. **未信任副作用为零**：选一个绝对存在的目录 `<home>/repo-a`（不在默认信任里）。直接 `POST /api/chat/new {source:"kimi-code", workdir}`（隔离环境无需真 CLI：信任门禁在 `chat.create_thread` 之前，所以即使 source 可解析与否，未信任必须先返回 409）→ 断言 status **409**、`code=="directory_untrusted"`，查库 `chat_threads` 行数**未增加**，且 `<repo-a>/.session-trail` **不存在**、也没有新 ACP 进程被启动。同样用显式 `workdir` 测 `POST /api/chat/handoff {source_session:"kimi-code:s1", target_source:..., workdir}` 在未信任时也在 `create_handoff_thread` 之前 409。
2. **handoff 缺省 workdir 不绕过**：先在受控 DB 造 native session（`source="fake-untrusted", workdir=<未信任目录>`）或 app thread（target_source 选本机存在的 `/bin/true`？`create_handoff_thread` 对 target executable 检查在门禁后，所以目标 executable 解析不到也没关系——门禁必须先触发！为了精确断言门禁顺序，断言返回码是 409 `directory_untrusted` 而不是 executable not found 的 400/404）。调 `POST /api/chat/handoff` 只传 `source_session:"__thread__:<tid>"`、`target_source` 任意可解析名（或故意无效名——正确实现先解析源 workdir 再过门禁，若源解析成功则未信任先 409；把目标设为无效名来验证“未信任检查早于任何启动/目标探测”），不传 `workdir` → 断言仍 409 `directory_untrusted` 且零新 thread。
3. **确认信任后原子落盘放行**：对同一未信任目录 POST `/api/chat/new` 带 `trust_dir:true, trust_parent:false`（source 用一个测试可解析 backend 或只验证门禁之后的错误码变化：为确定成功，给测试环境 PATH 放假 CLI stub 或用现有 e2e 可创建 thread 的 source）→ 断言 `/api/settings` 返回的 `trusted_dirs` 含规范化 `<repo-a>`，`settings.json` 文件落盘；随后再调同目录不带 `trust_dir` 不再 409。若 `trust_parent:true`（对 `<home>/parent/repo-b` 请求）→ 持久化的是父目录 `<home>/parent`，该父目录下另一新目录 `<home>/parent/repo-c` 也信任。
4. **`chat_send` 撤销后重新拦截**：对已有可信线程先发一条消息或插入 thread，然后 PUT `trusted_dirs:[]` 撤销，POST `/api/chat/send {thread_id, prompt:"hi"}`（门禁在 `start_turn` 前，未信任应 409 `directory_untrusted` 且不写新用户消息行、不启动回合）；带 `trust_dir:true` 重试后通过门禁。
5. **前端确认重试测试（Playwright route mock）**：
   - mock 第一次 `/api/chat/new` 返回 409 `{code:"directory_untrusted",workdir:"/repo",parent:"/"}`、第二次带 `trust_dir` 成功返回 `{thread}`：触发 `createThread`（确保输入/路径前置检查不再走旧 localStorage 直接跳过或阻塞），出现含 checkbox 的信任弹窗且 checkbox 默认不勾；点确认后第二次请求 body `trust_dir:true, trust_parent:false`。点取消则只发一次请求、不建 thread、不残留弹窗。
   - 设置弹窗打开后「已信任目录」列表显示 PUT 返回的目录，点某行「撤销」发出 PUT body 中 `trusted_dirs` 已去掉该项，重开列表不再出现。

- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo test trusted_dirs` 与浏览器临时脚本。
Expected: 编译失败/未信任请求没有被 409 拦截（旧实现直接建线程或报 executable 错误）。
- [ ] **Step 3: 实现设置存储、后端门禁与前端信任 UI**
- `settings.rs` 按接口实现规范化与原子写；`Path` 比较前先词法规范化（用 `components()` 过滤 CurDir，处理 ParentDir 保守跳过非绝对/含 `..` 不信任而不是错误拼接；传入 workdir 若不是绝对路径直接返回 false）。
- 后端接线顺序（**门禁必须在任何副作用前**）：
  - `chat_new`：解析 source/workdir 后，先算 `effective_workdir`（若 workdir None/空字符串时现有 `create_thread` 用什么默认目录取什么——读 `ChatManager::create_thread` 开头确认默认 workdir 逻辑：若空则默认 home？把同一默认规则提出来先算出字符串 `target_workdir`，过 `ensure_trusted_or_409`，通过后再调 `chat.create_thread(..., Some(target_workdir)...)` 或原 workdir 参数保持同值）。若 `trust_dir:true` 时先把信任写盘成功再 `create_thread`。
  - `chat_handoff`：在调 `chat.create_handoff_thread` 之前，解析 `target_workdir`：若 payload `workdir` 非空用它；否则根据 `source_session` 前缀解析：`strip_prefix("__thread__:")` 查 `chat.get_thread(id).workdir`；否则 `split_once(':')` 得 `(src,sid)` 调 `store.get_session(src,sid)` 拿 `.workdir`（解析不到源记录时允许先返回原 404/参数错，但绝不在不知道 workdir 情况下继续执行）；过门禁后再原样调 `create_handoff_thread` 与后续 `auto_init_memory_for_workdir`。`trust_dir/trust_parent` 不必传给 `create_handoff_thread`（它只收 4 参数），门禁持久化完直接放行即可。
  - `chat_overlay`：同样先解析代表源 workdir（layers 第一项的 source/session_id 查 `store.get_session`，或显式 `workdir`）过门禁后再执行 `chat_overlay` 内原逻辑与记忆初始化；仔细阅读 `chat_overlay` handler 取 layers 的真实字段名后实现，测一个 overlay 未信任用例。
  - `chat_send`：解析 `thread_id` 后先 `chat.get_thread(thread_id)` 取其 `workdir` 过门禁（在调 `start_turn` / 写消息前），通过后再走原 `chat_send`；若 payload 带 `trust_dir` 门禁写盘后放行。
- 前端删除 `trustedDirs()` / `isTrustedDir` 的 localStorage 判断和 `ensureDirTrusted` 中读写 localStorage 逻辑；`createThread` 中删掉原 `if (!(await ensureDirTrusted(workdir))) return null` 调用，改为直接发 `/api/chat/new`（body 支持传入额外 `trustFields` 参数或内部 retry helper `postWithTrustRetry(url, baseBody)`）：
  - 写通用小 helper `apiWithTrustRetry(path, body)`：先 `api(path,{method:"POST",body:JSON.stringify(body)})`；捕获 `code === "directory_untrusted"` 时 `await promptTrustDirectory(err.payload.workdir || body.workdir, err.payload.parent)`，ok 则把 `{ trust_dir:true, trust_parent }` 合进 body 重试一次，取消抛一个带标记 `cancelledTrust=true` 的 Error 或直接返回特殊 sentinel（调用方据此静默返回 null，不弹通用「发送失败」toast 二次惊吓）。`createThread` 与 `sendPrompt` 都复用此 helper；`chat_send` 重试成功逻辑要接住返回的 `task_id` 并继续建 `chatState.streams`（把 `chat_send` 那段 api 调用包成闭包传给 retry helper，让成功响应值回到正常主流程，不在 helper 里破坏 stream 状态机）。
  - `promptTrustDirectory` 用动态 `<dialog>`（与批次 1 动态重命名 dialog 同法，销毁于 close 后）：正文明确显示完整 `workdir`，`<input type="checkbox">` label「同时信任父目录 `<parent>`（该目录下其他新项目不再询问）」默认 unchecked；按钮「信任并继续」（accent）与「取消」。Esc 关闭 resolve `{ok:false}`（用 `dialog.addEventListener('cancel'/'close', once)` 保证 Promise 必 settle 一次，防悬挂）。
  - 设置弹窗 HTML 在「路径」section 前插 `<section class="settings-section"><h3 class="section-title" data-i18n="settings.trusted_dirs">已信任目录</h3><p class="project-section-hint" data-i18n="settings.trusted_hint">信任后，这些目录及其子目录内新建对话不再询问。</p><div id="trusted-dirs-list" class="trusted-dirs-list"></div></section>`。每次打开 settings dialog 时（搜 `settings-button` click 打开 handler）`load` 最新 `/api/settings` 渲染列表：每行 `<code>` 路径 + 「撤销」按钮，点击 `PUT /api/settings { trusted_dirs: currentMinusOne }` 后重新渲染（PUT 返回最新完整 settings，顺手更新扫描间隔 input 值防覆盖用户未保存的其他字段——PUT 只传 `trusted_dirs` 单键即可，后端白名单 merge 保留其他键）。设置保存按钮原有 scan_interval PUT 只传 scan_interval，后端 merge 不会丢 `trusted_dirs`（核对 settings::save 从 `load` 起 merge 即满足）。

- [ ] **Step 4: 跑全部安全负面对照与既有路径测试**
Run: `cd desktop/src-tauri && cargo test trusted` 和全量 `cargo test`（注意既有测试大量用临时目录调 `chat_new` / handoff / send，后端新门禁会让这些旧测试批量 409！处理策略必须明确：在**测试专用构造/测试环境**通过 `settings::save` 预信任测试临时根或在测试 helper `make_manager`/`Runtime::start` 的测试 fixture setup 中默认把测试临时根写入该实例的 `settings.json` `trusted_dirs`——禁止在生产代码加 `cfg(test)` 绕过门禁，也禁止给任意路径默认放行；对直接调 `Runtime::start` 的集成测试用统一测试初始化函数给该临时 data_dir 写 `trusted_dirs:["/"]`? 写 `/` 会把 `/tmp` 全信任但仅限该临时 settings 文件且隔离测试进程，更精确是写测试临时 home/workdir 根（各测试 workdir 都在 `tempdir` 下，把该测试的 temp root 加入 `trusted_dirs`）。在计划里明确：更新既有测试 fixture 在起 server 后 PUT `/api/settings` `trusted_dirs` 包含该 fixture 的临时根，然后新安全测试单独用未包含的目录做负面对照；并跑全量测试确保无大面积遗漏）。
Run: 私有 `/tmp` 命名空间全量 `cargo test`、`node --check`、i18n 对齐、浏览器 E2E。
Expected: 新增安全负面对照全过、既有测试 fixture 预信任后全绿（除已知 quota 基线）。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/src/settings.rs desktop/src-tauri/src/server/chat_api.rs desktop/src-tauri/src/server/mod.rs desktop/src-tauri/ui/index.html desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/i18n.js
git commit -m "feat(security): 目录信任改后端持久化授权与副作用前门禁"
```
提交前用 `git status --short` 与 `git diff --cached --name-only` 核对；若既有测试 fixture 辅助函数定义在 `store.rs` 或其他测试文件并被本次预信任改动触及，把那些实际修改过的文件一并补进 `git add`，绝不加入无关未改文件或用户原有的 `AGENTS.md` 改动。

## 批次 3 出口验收

- [ ] 私有 `/tmp` 全量 `cargo test` 绿（仅既有 quota 基线可说明），`node --check` 与 i18n 对齐过。
- [ ] 浏览器完整场景：3 个应用内对话并发造「1 待审批 + 1 完成未读 + 1 后台运行」→ 一级「待处理」角标为 2（不含纯后台运行）→ 点开未读对话即清未读且角标变 1 → 隐藏窗口再收回复不清未读 → 菜单「用当前 Agent 分叉」复用直播跑通 → 目录信任确认/设置撤销/撤销后重拦截闭环。中英与明暗截图各留证。
- [ ] 向用户展示新 IA 与监督工作流，确认后进入批次 4。
