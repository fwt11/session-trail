# 批次 4：状态叙事分家、渐进披露与总验收 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 让协议瞬时状态只驱动实时状态区而不再落聊天正文，给 Running 状态条克制的安静事实与品牌色默认动效；恢复标准树形 chevron 并收敛项目 Hero/根菜单；把 Dock 聚合为「当前工作」、字体收敛两路、技能矩阵修好，最后做跨批次全量验收与记忆收口。

**Architecture:** 后端 `report_protocol_state` 改调只推 SSE 的 `emit_live_only`、实时快照由现有 client `session_state` 经 activity 提供；`Turn` 记录本段/本回合最近非空内容时间并通过 `/api/chat/activity` 顶层 map 暴露。前端只做既有渲染器重组与 CSS 网格/变量调整；纯展示偏好存 localStorage，安全/状态数据仍在后端。

**Tech Stack:** Rust、Vanilla CSS/JS、Playwright Chromium 视觉与全量回归。

**Spec:** `docs/superpowers/specs/2027-01-01-ui-ux-improvement-design.md`

## Global Constraints

- 遵守总路线图全部 Global Constraints（CSP 内联脚本不动、零新依赖、落定 DOM 不重建、reduced-motion 保留、临时进程与目录纪律）；前置批次 0、1、2、3 均已完成。
- 不删除数据库中历史遗留的 `session_state` system 块（用户历史原样保留），只停止**新增**这类消息；压缩点与“agent 进程已退出但回合未收束”关键告警仍可留叙事。
- 文件夹图标改回非交互展示图标；展开/收起只由 chevron 按钮负责，行其他区域点击进项目；子项图标必须落在父图标右侧。
- 项目任务在 Dock 里保持**只读**（写操作仍在项目「记忆与任务」），Agent plan 与项目 TASKS.md 数据源分开但同页分节展示。
- 测试前 `cargo build` 确保内嵌前端最新；不用 `grep` 二进制验前端；最终验收的临时 DB 只能是生产库的复制件。

## Review Focus

- `Turn::emit` 会调 `record_block`；若状态事件误用 `emit` 就又会写进 `blocks_json`（→ Task 4.1 断言 `emit_live_only` 后 blocks 长度不变且 SSE 能收到）。
- 协议状态没进消息后，切走再切回或重启查看时实时状态区不能变空白：必须消费 activity 接口里的实时 `session_state` 快照（→ Task 4.1 切线程/轮询测试）。
- 把 rainbow 默认改掉时，把原动画直接删掉会违背“活力可选”；vivid 选择器特异性必须压过 calm 基础规则（→ Task 4.1 computed `::before` gradient 测试）。
- 恢复 chevron 后旧 CSS `.project-children` 的 margin/padding 叠加可能让子图标再次偏左（→ Task 4.2 1440/900 几何断言与截图目检）。
- 旧 localStorage Dock `tab:"todos"`/`"plan"` 升级后若白屏或渲染空列表会伤害老用户；必须有迁移白名单测试（→ Task 4.3 存储迁移测试）。

---

### Task 4.1: `emit_live_only`、协议状态退出聊天正文、Running 安静事实与动效开关

**Files:**
- Modify: `desktop/src-tauri/src/chat/manager.rs:245`（`emit_live_only` 确保存在）、`939`（`record_state_fact` 退役）、`3595-3665`（`report_protocol_state` / 删除 `record_post_turn_state_fact`）、`Turn::new` / `Turn` 字段（加 `last_content_at` 与 quiet 方法）、`ChatManager` 加 `active_quiet_map`
- Modify: `desktop/src-tauri/src/server/chat_api.rs:820`（`chat_activity` 响应加 `active_quiet_secs` map）、`chat_thread` 初始载荷可加 `active_quiet_secs`（有活跃回合时）
- Modify: `desktop/src-tauri/ui/app.js`（`handleChatEvent` 状态分支、`loadChatActivity` 轮询处理、`renderProtocolStateLine` 新 helper、`showTypingIndicator` / `updateRunStatusElapsed`、设置弹窗动效按钮绑定、初始化应用 `motion-style`）
- Modify: `desktop/src-tauri/ui/index.html`（settings dialog 加运行效果两档控件）与 `styles.css`（`[data-running="1"]` 默认品牌色渐变 + vivid 覆写、`.chat-typing-quiet`）
- Modify: `desktop/src-tauri/ui/i18n.js`（协议短状态、安静时长、动效选项双语键）
- Test: `desktop/src-tauri/src/chat/manager.rs` tests 与临时浏览器 E2E

**Interfaces:**
- `Turn` 增字段 `last_content_at: Mutex<std::time::Instant>`（`Turn::new` 初始化为 `Instant::now()`），`pub fn quiet_secs(&self) -> u64 { self.last_content_at.lock().unwrap().elapsed().as_secs() }`；在 `Turn::emit` 收到非空 `text`/`thought`/`tool` 块事件时更新 `*last_content_at = Instant::now()`（`segment_boundary`/`session_state`/`usage` 不更新）。`ChatManager` 增 `pub fn active_quiet_secs_map(&self) -> std::collections::BTreeMap<String, u64>`：遍历 `self.turns` 中 `!is_finished()` 的 turn，按 `turn.thread_id` 分组写入其 `quiet_secs()`。
- `chat_activity` 返回 JSON 变为 `{ "threads": <原 post_turn_summaries 数组完全不变>, "active_quiet_secs": { "<threadId>": <秒数> } }`（旧前端只读 `.threads` 完全兼容）。`chat_thread` 响应顶层若当前有 active turn 加 `"active_quiet_secs": <秒数>`，没有则省略或 null。
- `Turn::emit_live_only(&self, event: Value)`（若批次 2 已实现，核对行为与此一致）：只 `self.events.lock().unwrap().push(event)` + `self.notify.notify_waiters()`，不拿 `segment_gate` 写块、不碰 `last_content_at`。
- 前端纯函数 `formatQuietNote(seconds)` → 当 `seconds >= 120` 返回 `{ m: Math.floor(seconds/60) }` 供 `t("chat.quiet_minutes", {m})`（文案「已 {m} 分钟无新输出」/「No new output for {m} min」），小于 120 返回空串（不显示）。
- `applyProtocolStateSnapshot(threadId, state)`：把后端 activity/事件快照存进 `chatState.protocolStateByThread[threadId]`（Map），只更新实时状态区文本（不碰 `#chat-messages` 内消息）。`renderProtocolStateLine()` 把简洁事实文本写进 Running 条里新增的 `<span class="chat-protocol-note">`（有 active turn 时）或 `#chat-background` 既有状态条 meta（无 active turn 但有后台声明时复用原 `declared` 后台条逻辑，不重复加第二条横幅）：
  - `phase === "requires_action"` → 简短「等待权限处理」（复用已有审批状态 i18n 键若有则直接用）
  - `phase === "unknown"` → 「状态暂不可观测」/「State temporarily unobservable」
  - `phase === "idle"` 且 background 非空数组且长度 >0 → 「后台工作运行中（{n}）」
  - 其他（running / idle 无后台 / unreported）→ 清空 `.chat-protocol-note`（不画蛇添足，Running 转动本身已表达在跑）。

- [ ] **Step 1: 写失败的后端与前端测试**
后端（manager tests）：
1. `let turn = Turn::new()`：`turn.blocks` 放 1 个正常块（或记录 `turn.blocks.lock().len()`），调 `turn.emit_live_only(json!({"type":"session_state","phase":"idle"}))`：断言 `blocks.len()` **完全未增**、`persisted` 无新行（未 attach store 直接不落任何 chat_message），但订阅 `events` 能看到刚 push 的 `session_state` 事件（用 `turn.events` 私有锁读取最后一条断言 type）。
2. 触发协议状态路径（直接调用私有 `report_protocol_state` 需构造带 session_state 的 client 较难，改用现有 manager 测试里的 fake ACP 状态上报测试——搜 `state_update` / `reported state` 既有测试，扩展或改写原「协议事实进消息流」断言）：
   - agent 发一个 `state_update` 后，SSE 订阅者收到状态事件（证明没丢可见事实），`turn` 持久化 blocks / `thread_messages` 的 blocks_json 中**没有** `code=="session_state"` 或 `type=="system"` 的状态陈述块；`desktop.log`/info 逻辑不碍测试；再发同一签名状态被去重不重复推。无活跃回合收到 `state_update` 后也不向 `post_turn` 活动 blocks 塞 system 块。
3. `quiet_secs`：手动把 `turn.last_content_at` 设为 `Instant::now() - Duration::from_secs(130)`（测试子模块可访问私有字段）且 turn 未完成并放进 manager turns 对应 thread，`active_quiet_secs_map()` 返回该 thread 值 ≥130；`turn.emit` 发一个 text 后值回落到 <5。

浏览器（mock API + 手工调用 `handleChatEvent` 或直接 dispatch 模拟 SSE handler）：
4. 收到 `{type:"session_state", phase:"idle", background:[...2项]}` 事件后：`.chat-system-note` 数量**增加 0**，`#chat-background` 或 `.chat-protocol-note` 状态区含「2」语义；随后 `/api/chat/activity` 轮询返回协议 `session_state` 快照（核对现有 activity 响应字段名，若 activity 只给 post_turn `threads` 列表，保留 SSE 内存 Map 在同次会话刷新后仍显示，切回线程用内存缓存或 client 快照——确保切走再切回不空白，测试模拟切走再切回后状态文本仍在）。
5. mock `/api/chat/activity` 返回 `{threads:[], active_quiet_secs:{ "t1": 119 }}` → `.chat-typing-quiet` 隐藏或空文本；改成 `185` → 显示包含「3 分钟」的安静文案，且消息流里**没有**新增 system 消息条；`.chat-typing-elapsed` 秒数计时格式仍是 `m:ss` 不被长文覆盖。
6. 动效：默认 localStorage 无键时 `<html>` `data-motion-style` 为 `"calm"`（或 CSS 基础即 calm），运行中 `.chat-process[data-running="1"]` 的 `::before` 计算 `backgroundImage` 包含品牌色 RGB（`#294c40` = `41, 76, 64` 或 dark 对应变量解析后的 rgb），不含旧紫色 `139, 92, 246`；设置里切「活力」后 `data-motion-style="vivid"` 且 `localStorage.getItem("session-trail.motion-style")==="vivid"`，同一伪元素 `backgroundImage` 含彩色紫/蓝值；刷新后仍是 vivid。`page.emulateMedia({reducedMotion:"reduce"})` 后计算动画时长 ≤ `0.01s`（原 reduced-motion 规则仍生效）。

- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo test live_only_state`（新增测试名统一含 `live_only_state`）与临时浏览器脚本。
Expected: 旧代码状态写入 `blocks`（单测断言失败），前端按钮未实现。
- [ ] **Step 3: 实现后端状态分流与前端状态/动效**
- `Turn::emit_live_only` 确认公开可用；`Turn::quiet_secs` / `active_quiet_secs_map` 实现；`chat_activity` 顶层加 `active_quiet_secs` map，`chat_thread` 补当前 quiet。
- `report_protocol_state`：保留 `state_signature`、文案生成和 `logging::info!`；event 改构造 `{ "type": "session_state", "code": "session_state", "text": text, "phase": state.phase, "background": state.background, "stop_reason": state.stop_reason }`。有 active turn 时调 `turn.emit_live_only(event)`；无 active turn 时只记签名与日志（实时状态由 `session_state_snapshot` 在 activity 快照透出，见下）。**删掉** `record_post_turn_state_fact` 分支与调用（如果 `post_turn_status` 的 JSON 快照已经通过 `self.session_state_snapshot(thread_id)` 带上了实时状态——读 `post_turn_status` 代码 4057 可见它有 `let snapshot = self.session_state_snapshot(thread_id)`，确认它把 `snapshot` 放进输出 JSON！grep 函数尾 4100 附近看返回字段名：若返回 summary JSON 漏带 snapshot，给 summary 补 `"session_state": snapshot`，让无回合外活动但有 `declared` 或无 blocks 时也能被前端轮询拿到；注意 `post_turn_status` 在纯 `Idle+background:[]` 且无 activity 时当前会 return None，所以 `session_state` 实时快照还要在 `/api/chat/activity` 顶层或 chat_activity handler 附带一个 `protocol_states` map——与 active_quiet 同一设计：`ChatManager::protocol_state_map(&self) -> BTreeMap<String, Value>` 遍历有 client 的 thread 调 `client.session_state()` 序列化成 snapshot JSON（只含已 `state_reported` 的项），放进 `/api/chat/activity` 顶层 `"protocol_states"`，彻底不依赖 post_turn 是否存在）。采用这个顶层 map 方案，简单、不造第二份状态缓存、刷新/重启后也能从活着的 ACP client 读回最新事实。
- 前端：
  - 初始化函数（`init` 或主题初始化附近）读 `localStorage.getItem("session-trail.motion-style") === "vivid" ? "vivid" : "calm"` 写 `document.documentElement.dataset.motionStyle`（默认 calm）。
  - CSS：把现有 `[data-running="1"]::before` 与彩虹环规则中的多色 linear/conic-gradient **改为品牌色渐变**（如 `linear-gradient(90deg, var(--forest), var(--rust), var(--forest))` 与 `conic-gradient(from 0deg, var(--forest), var(--rust), var(--forest))`）；在样式表这些规则**之后**追加 `html[data-motion-style="vivid"]` 开头的同选择器覆写回原彩虹色值（由于选择器特异性更高，确保压过基础规则；工具行扫光也同步给 vivid 覆写）。
  - 设置 dialog 在字体字号 section 后加 `运行效果` 两个 radio 按钮（`#settings-motion-style [data-motion]`）：点击写 localStorage、设 `documentElement.dataset.motionStyle` 并重绘 `.is-active/aria-checked`；在打开 settings / `renderFontSettings` 同一时机同步按钮状态。
  - `showTypingIndicator` 创建 `.chat-typing` 时再 append 一个 `<span class="chat-protocol-note">` 与 `<span class="chat-typing-quiet">`（初始空文本），`updateRunStatusElapsed` 只改 `.chat-typing-elapsed`；另写 `renderRunningMetaExtras()` 同时更新 `.chat-typing-quiet`（读 `runStatus.quietSecs.get(threadId)` 用 `formatQuietNote`）与 `.chat-protocol-note`（读 `chatState.protocolStateByThread` 经统一函数生成文案）。在 `loadChatActivity` 成功处理 `result.threads` 后，若 `result.active_quiet_secs` 存在：清旧并写入 `runStatus.quietSecs` Map 再调 `renderRunningMetaExtras()`；若 `result.protocol_states` 存在：把各 thread 快照写 `chatState.protocolStateByThread` 并调 `renderProtocolStateLine()`（内部也调 `renderRunningMetaExtras`）。`chat_thread` 返回 `active_quiet_secs` 时在 `selectThread` 写入初值再 showTypingIndicator。
  - `handleChatEvent` 在 system 分支**之前**加分支：`if (event.type === "session_state" || (event.type === "system" && event.code === "session_state")) { if (chatState.activeThreadId === threadId) { chatState.protocolStateByThread[threadId] = event; renderProtocolStateLine(); } return; }`（兼容键名 snake/camel 按后端实际 JSON 字段，后端 JSON 与 JS 对象直接透传 `phase/background/stop_reason` 一致）。若其他既有 `systemNoteText` 分支遇到历史落库的旧 `session_state` 块仍会渲染——历史块保留可以，但新实时事件已被上面拦截不再产生 DOM 消息。
- 清理 Rust 死代码：`record_state_fact` 与 `record_post_turn_state_fact` 若已无调用，连同只被它们用的测试一并删除/改写（删前 `grep -n` 确认，不留 `#[allow(dead_code)]` 遮羞）。

- [ ] **Step 4: 跑后端状态测试与浏览器动效/安静/无气泡测试**
Run: 私有 `/tmp` 命名空间 `cargo test live_only_state` 及 `cargo test state_update`（既有协议测试按新「不持久化为聊天块但实时 SSE/快照可见」语义更新断言，并验证改前旧持久化断言会先红）、`node --check`、i18n 对齐、`cargo build` 后跑临时 E2E。
Expected: 全绿，新旧断言有反向鉴别力。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/src/chat/manager.rs desktop/src-tauri/src/server/chat_api.rs desktop/src-tauri/ui/index.html desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/i18n.js
git commit -m "feat(status): 协议瞬时状态走实时区不入聊天正文并收敛默认动效"
```

### Task 4.2: 恢复树形 chevron、项目根菜单/Hero 与「移除项目」术语

**Files:**
- Modify: `desktop/src-tauri/ui/app.js:3378-3500`（`makeProjectSidebarItem`、`makeWorktreeChildItem`）、`attachProjectContextMenu`（约 3630）、`renderProjectWorkspace` Hero（3998–4061）、`closeThreadMenu` 兼容确认
- Modify: `desktop/src-tauri/ui/styles.css`（项目行网格 `.chat-sidebar .project-item`、`.project-children`、`.project-chevron`、`.row-menu-btn` 复用、`.project-meta-config`）
- Modify: `desktop/src-tauri/ui/i18n.js`（`project.delete_project`、`project.more_actions` 等）
- 批次 1 已有 `makeRowMenuButton`、`openThreadMenu` 全局菜单；直接复用

**Interfaces:**
- Produces `projectMenuEntries(project, { includeOpenActions = true } = {}) -> Array<{label,run}>`（右键与行 `⋯` 共用完整菜单；Hero「更多操作」用 `includeOpenActions:false` 只拿管理项）与 `worktreeMenuEntries(parent, wt) -> Array<{label,run}>`。
- `makeProjectSidebarItem` 的 folder 图标节点类型固定为 `<span class="project-mark">`（**不再是 button**），展开按钮为 `.project-chevron`（独立 `<button type="button">`）。

- [ ] **Step 1: 写失败的树形几何、菜单与 Hero 测试**
1. 项目行有 chevron 按钮（`aria-expanded` 随展开状态 true/false、内部 SVG 是 `chevron-down`/`chevron-right`），folder 图标节点 tagName 是 `SPAN`；行内 DOM 顺序 chevron → folder → 标题文本。点 folder/标题行主体触发 `openProject`（mock 或读 `chatState.mode` 变化）而**不切换**折叠；点 chevron **只切换**折叠且不触发打开项目（`chatState.selectedRoot` 不变）。
2. 几何在 1440 与 900（打开侧栏抽屉）均断言：每个可展开父项目的 `.project-folder-mark`（给 span 加这个类便于测试，或者 `.project-item > .project-mark`）`rect.left >= chevronRect.right`；子项 `.project-child-item` 的 git 图标 rect.left **≥ 父 folder 图标 rect.right + 4**；子项标题没有因为窄宽溢出整个侧栏。
3. 全页面 `.project-row-del` 数量为 0、Worktree 子行常驻 `rmBtn`（可见文字「删除」）为 0；每行有一个 `.row-menu-btn`，点击弹出的菜单 label 数组与该行 contextmenu 的 label 数组完全相等；worktree `⋯` 菜单里的「删除 Worktree」仍触发原安全检查流（mock `worktree/check` → 确认流程）。项目 `⋯` 菜单归档项文案随 `project.archived` 正确在「归档项目/取消归档」间切换。
4. Hero `.project-hero-primary` 直接可见按钮只有：「在此项目新建对话」、「新建 Worktree」（适用时）和「更多操作」；不含置顶/重命名/归档/移除项目，`默认 Agent` select 不在 `.project-hero-primary` 内而在 `.project-meta-config` 内；点「更多操作」菜单只有置顶、重命名、归档/取消归档、移除项目（不重复复制路径/新建 Worktree）。路径行「复制路径」「打开目录」仍直接可点；切换默认 Agent 发 PATCH/POST 后下拉不丢焦点（沿用原 `rerender:false`）。
5. `i18n` 值 `project.delete_project` zh 为「移除项目」、en 为「Remove from list」；菜单与 Hero 的确认框文案仍包含「不会删除磁盘目录」语义，确认后调用 `/api/projects/delete`（不是 delete-disk）；恢复面板里对已移除项目的「从硬盘删除」文字与入口保持不变。

- [ ] **Step 2: 确认红**
Run: 临时脚本（先 `cargo build`）
Expected: FAIL（folder 仍是 button 开关、无 chevron、Hero 平铺、文案仍删除项目）。
- [ ] **Step 3: 实现固定四列网格、同源项目菜单与 Hero**
- 抽 `projectMenuEntries(project, { includeOpenActions = true } = {})`：基础管理数组 `[置顶/取消置顶, 重命名, 归档/取消归档, 移除项目(调 deleteProjectByRoot)]`；`includeOpenActions` true 时在开头/合理位置加「用文件管理器打开」与「新建 Worktree」（若 project 有 git_branch 且非 worktree child，右键 menu 原来总是给新建 Worktree，保守保留原条件不额外隐藏导致右键测试不一致——只按原函数有的项归类）。`attachProjectContextMenu` 改调完整 `projectMenuEntries(project)`。
- 抽 `worktreeMenuEntries(parent, wt)`：把 `makeWorktreeChildItem` 现有 contextmenu 的 3 个 entries（新建对话、文件管理器打开、移除 Worktree 调 `removeWorktreeFlow(parent.root_path, wt.root_path)`）原样返回，contextmenu 改调它。
- `makeProjectSidebarItem`：
  - 构造顺序用 DOM append 顺序明确为 `[chevronOrSpacer, folderSpan, body, sideMenu]`；根容器 class 保留 `thread-item project-item`，CSS 用 `.chat-sidebar .project-item { display:grid; grid-template-columns:20px 20px minmax(0,1fr) auto; column-gap:6px; align-items:start; }`（高特异性压过前面 `.thread-item{display:flex}`）。
  - `chevronOrSpacer`：若 `opts.expandable` 为 `<button type="button" class="project-chevron">` 内放 `iconNode(opts.collapsed ? "chevron-right" : "chevron-down")`，`aria-expanded=String(!optscollapsed)`、aria-label/title 用现有 `project.expand_worktrees/collapse_worktrees`，click `stopPropagation` 后翻转 `projectState.treeCollapsed[opts.root]` 并 `renderThreadList()`；不可展开时 `<span class="project-chevron-spacer" aria-hidden="true"></span>`（占满 20px 宽）。
  - `folderSpan`：创建 `span` class `project-mark project-folder-mark`（非 button），内含 `folder` / `folder-open` 图标（保留 folder 开合视觉暗示但不可单独点）；删掉原 `button.project-mark` 创建与监听分支（CSS 中 `button.project-mark` 旧规则留着无害或清理）。
  - 第 4 列 side 容器：若 `opts.project` 存在，内放 `makeRowMenuButton(() => projectMenuEntries(opts.project), t("session.actions"))` 并保留 `attachProjectContextMenu(item, opts.project)` 给右键；若 `opts.project` 为空（收件箱），append 一个空的 `<span aria-hidden="true"></span>` 使 grid 第 4 列对齐。删掉原 `project-row-del`。
  - `makeWorktreeChildItem` 也套同样的 grid：第 1 列放 `.project-chevron-spacer`、第 2 列放原 git-branch mark（`span` 加 `project-wt-icon`）、第 3 列 body、第 4 列 `makeRowMenuButton(() => worktreeMenuEntries(parent, wt), ...)`；删掉常驻 `rmBtn`。
  - CSS `.project-children` 在文件末尾（或项目区段高优先级）明确 `.chat-sidebar .project-children { margin-left:26px; padding-left:0; }`（覆盖旧的 margin 24 + padding 10 组合），检查 `.project-children::before` 虚线竖线的 left（原定位若按旧 padding 算会压到新图标上，把它重设到父 chevron 下方列中心 `left:10px` 或如果视觉杂乱直接隐藏旧伪元素——截图目检二选一，以干净为准）；给子项空 spacer 规则 `.project-chevron-spacer{display:inline-block;width:20px;height:20px}`。按 Step 1 几何公式核算：行内容左缘为 children margin-left(26) + 子行左 padding（`.thread-item` 原 padding 8-10px，而父行也有相同 padding 10px，两者相消！子 grid 第 1 列 20+gap6 后 folder/git 图标起点 = `childrenMargin(26)+父共同padding(10)+26 = 62`；父 folder 起点 = `padding(10)+26 = 36`、宽 20 → right 56；子图标起点 62 ≥ 56+4=60 ✓ 通过，差值恰 6px）。把这条核算写进代码注释，若实测 padding 差异导致小于阈值微调 margin-left 到 30px 再测。
- Hero：
  - 新建主按钮 `newBtn` 和条件 `wtBtn` 放入 `<div class="project-hero-actions project-hero-primary">`；随后 append 一个可见文字按钮 `moreBtn`（class `chip-toggle project-hero-more`、textContent `t("project.more_actions")`、icon `ellipsis` 可选）用统一菜单打开逻辑（复用或包装 `makeRowMenuButton` 可传自定义 class/text 不必硬凑，直接写 button click 打开 `openThreadMenu` 并管理 `aria-expanded`；更省事用 `makeRowMenuButton(() => projectMenuEntries(project,{includeOpenActions:false}), t("project.more_actions"))` 会得到图标按钮——为了满足「更多操作」可见文字测试，给 `makeRowMenuButton` 加可选第 3 参 `textLabel` 或 Hero 单独按钮走同一个 `openThreadMenu` 同源 entries 数组即可，**菜单数据同源比按钮工厂同源更重要**）。
  - 删除平铺的 `pinBtn/renameBtn/archiveBtn/delBtn` 按钮块；`default_agent` label+select 移入次级 `.project-stat-strip` 里的 `<span class="project-meta-config">`（select 事件闭包逻辑原样保留，不重写请求函数）。
  - Worktree 子节点的 Hero `rmWt` 也放进该 Hero 的「更多操作」菜单（`worktreeMenuEntries` 过滤出移除项或直接项 `[{label:t("project.remove_worktree"), run:...}]`），主按钮区只留新建对话（适用时）+ 更多操作。
- `i18n.js`：`project.delete_project` 改「移除项目 / Remove from list」，新增 `project.more_actions`（「更多操作 / More actions」）。检查 `deleteProjectByRoot` 里若弹窗标题复用此键会自动变「移除项目」更准确；`project.remove_worktree` 与 `project.delete_from_disk` 保持原名。

- [ ] **Step 4: 验证**
Run: `node --check`、i18n 对齐、`cargo build` 与临时 E2E；批次 0/1 的统一会话行菜单测试重跑确认没被项目菜单改动波及；明暗与 900px 抽屉截图目检树线/图标对齐。
Expected: 全绿。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/i18n.js
git commit -m "refactor(ui): 恢复对齐的展开箭头并收敛项目操作与软移除文案"
```

### Task 4.3: Dock「当前工作」聚合与字体两路设置

**Files:**
- Modify: `desktop/src-tauri/ui/app.js:2872-2890`（`dockState` 与 `loadDockState` 白名单迁移）、`renderDock`（tabs 列表改为 4 个）、`renderPlanCard`/`renderDockPlan`（约 2961–3016）、`renderDockTodos`（3100 附近）
- Modify: `desktop/src-tauri/ui/index.html:410-427`（字体设置区四个 select 改两个 + 保留五档；Task 4.1 动效 section 保持在相邻位置）
- Modify: `desktop/src-tauri/ui/app.js:8445-8560`（`loadFonts` / `applyFonts` / `renderFontSettings` / `bindFontSettings`）
- Modify: `desktop/src-tauri/ui/styles.css`（`.chat-dock-section`、`.chat-dock-section-title`、`.dock-done-tasks`）
- Modify: `desktop/src-tauri/ui/i18n.js`（`dock.tab_work`、`dock.work_plan_section`、`dock.todos_source`、`dock.all_tasks_done`、`dock.done_tasks`、`settings.font_ui_combined`、`settings.font_code_combined` 等）

**Interfaces:**
- Dock tab key 集合固定为 `["work", "subagents", "usage", "activity"]`；`dockState` 默认 `{ open:false, tab:"work" }`；`loadDockState` 读 localStorage 后先把 `todos` 或 `plan` 映射为 `"work"`，再检查值是否在四键白名单内（不在回 `"work"`）。
- `partitionDockTasks(tasks)` → `{ active, done }`（`task?.status === "done"` 入 done，其余入 active，纯函数不改入参）。
- 提取内部渲染函数（不污染 window 也可顶层函数便于测试）：
  - `renderDockPlanSection(container, thread) -> Promise<void>`：逻辑取自原 `renderDockPlan`（loading、请求 `/api/chat/plan`、回退 `thread.plan`、渲染 `renderPlanCard`、空态），把 `body` 参数改为传入的 `container`，每次异步完成后检查 `container.isConnected`。
  - `renderDockTasksSection(container, thread) -> Promise<void>`：逻辑取自 `renderDockTodos`（无 root/禁用/空/错误原诚实分支保留），tasks 非空时用 `partitionDockTasks`：active 直接渲染 `.chat-dock-row`，active 空但 done 非空显示 `dock.all_tasks_done`（不误用“该项目没有待办”）；done 非空时 append `<details class="dock-done-tasks"><summary>...`（默认关闭；若 container 内旧 details 此前是 open 且 thread id 未变则保持 open，切换 thread 不继承——用 `data-thread-id` 记录判断）。保留原只读语义。
- 字体存储 `FONT_KEY = "session-trail.fonts"` 的 JSON 兼容升级为 `{ ui, code, scale }`（只三个主键），`loadFonts()` 返回值规范为 `{ ui, code, scale }`；若读到的旧 JSON 含四个键 `ui/body/code/mono`：取 `ui = parsed.ui || parsed.body || fallback.ui`、`code = parsed.code || parsed.mono || fallback.code` 迁移为两路。`applyFonts(fonts)` 写 CSS 变量时：把 `fonts.ui` 同时赋给 `--font-ui` 与 `--font-body`，把 `fonts.code` 同时赋给 `--font-code` 与 `--font-mono`，`--font-scale` 照旧。这样外部调用若仍传四键对象，先做同规则归一不会 undefined。

- [ ] **Step 1: 写失败的 Dock 与字体迁移测试**
1. 预置 `localStorage` 里 Dock 状态 `{"open":true,"tab":"todos"}` 后打开页面/读 loadDockState：tab 被迁移为 `"work"` 且 Dock 打开、渲染「当前工作」面板；依次预置 `"plan"`、`"bogus-key"` 也都映射到 `"work"`。断言 `.chat-dock-tabs` 内 4 个 tab key 顺序 `work, subagents, usage, activity`（`data-tab` 属性给每个 tab 加上便于断言，或按 index），窄屏/桌面均无 tab 文字溢出。
2. `partitionDockTasks` 分桶正确不改原数组。`renderDock` 在 `tab==="work"` 时正文有**两个带小标题的 section**：上半标题含「计划」与 Agent 来源说明（mock `/api/chat/plan` 返回 1 项条目能显示），下半标题/来源含 `项目任务` 与 `TASKS.md`。
   - mock `/api/projects/tasks` 返回 2 todo + 1 blocked + 117 done（counts 对应）：下半 section 直接可见行数 3（todo+blocked），不直接铺 117 done；`.dock-done-tasks` `open===false`、summary 含 `117`；展开 details 后 DOM 有 117 个 `.is-done`。
   - mock 0 未完成 + 5 done：显示「没有未完成任务」文案而非「该项目没有待办」；`<details>` 仍含 5 条。
   - 项目任务面板内没有任何「添加任务」「完成」「编辑」「删除」可写按钮（只读断言：`.chat-dock-section` 内按钮数只可能来自计划/链接，项目任务行内 `button` 数量为 0）。
   - 切换 thread 后旧慢请求返回不得写进新 thread 面板（`container.isConnected` + thread id 守卫）。
3. 字体迁移与双路同步：
   - 预写旧格式 `{"ui":"serif_key_in_FONT_STACKS","body":"sans","code":"mono_key","mono":"sans","scale":1.1}`（测试先从 `Object.keys(FONT_STACKS)` 取真实存在的不同 key）：`loadFonts()` 返回只有 `ui` 取 ui、`code` 取 code、`scale=1.1`（具体规则按实现定死：`ui = parsed.ui` 若有效否则 `parsed.body`，`code = parsed.code` 若有效否则 `parsed.mono`）。
   - 设置 dialog 内字体下拉只有 **2 个**可见 `.font-select`（不再有 4 个），label 分别为「界面字体」和「代码字体/等宽字体」；改选其中一个后计算样式 `getComputedStyle(document.documentElement).getPropertyValue('--font-ui')` 与 `--font-body` **相等**，另一个选择让 `--font-code` 与 `--font-mono` **相等**；localStorage 里刷新重读生效。五档字号按钮仍 5 个且点 120%/110% 档正常更新 `--font-scale`。

- [ ] **Step 2: 确认红**
Run: 临时脚本（先 `cargo build`）
Expected: FAIL（5 个旧 tab、117 done 平铺、4 个字体下拉）。
- [ ] **Step 3: 实现复用小节与设置收敛**
- 改 `dockState` 与 `loadDockState`（读 localStorage `DOCK_KEY` 的函数）白名单迁移。`renderDock` 的 tab 数组改 `[["work",t("dock.tab_work")],["subagents",t("dock.tab_subagents")],["usage",t("dock.tab_usage")],["activity",t("dock.tab_activity")]]`（保留 `t("dock.tab_todos")` 不再用或留着不引用无害，i18n 对齐只比 zh/en 不比引用）；switch 分支：`work → renderDockWork`、`subagents`、usage、其余 activity。
- 把原 `renderDockPlan` 函数体抽成 `renderDockPlanSection(container, thread)`（顶部不再直接 `body.append` 到外层 dock body，而是 caller 传 section 的 holder div；`holder.isConnected` 全部替换原 `body.isConnected` 判断）；原 `renderDockTodos` 同样抽为 `renderDockTasksSection(container, thread)` 并按接口加分桶与折叠（来源 `<p class="chat-dock-source">t("dock.todos_source")</p>` 放在任务列表上方）。
- `renderDockWork(body, thread)`：`body` 清 loading 占位后 append 两个 `<section class="chat-dock-section">`：第一节 `<h3 class="chat-dock-section-title">t("dock.work_plan_section")</h3>`（文案「Agent 执行计划」）+ `<div class="dock-work-plan-body">`；第二节 `<h3>` `t("dock.work_tasks_section")`（「项目待办」或下段直接含来源）+ `<div class="dock-work-tasks-body">`（`todos_source` 也在小节内清楚标 `项目任务 · TASKS.md`）。调 `renderDockPlanSection(planHolder, thread)` 与 `renderDockTasksSection(tasksHolder, thread)`（都不 await 阻塞对方，catch 内部自处理已有提示），并给每个 tab 按钮保留 title。
- 字体 HTML：`index.html` 的 `#settings-fonts-section` 删掉 `#settings-font-body` 与 `#settings-font-mono` 两个 `<label class="field">` 的 DOM（把保留的 ui label 文案键改 `settings.font_ui_combined`「界面字体 / UI font」、code label 改 `settings.font_code_combined`「代码与等宽字体 / Code & monospace font」），保留 `#settings-font-scale`。旧 key `settings.font_ui/font_code` 若只此处用可改值或换键，确保中英键数对齐且没有孤儿裸键。
- `loadFonts` 返回规范化 `{ui, code, scale}`；`applyFonts` 兼容传入旧四键参数先归一，再写两路 CSS 变量各两个属性。`renderFontSettings` 与 `bindFontSettings` 的 routes 数组精简为 `[["settings-font-ui","ui"], ["settings-font-code","code"]]`；change handler 把 `next`（从 loadFonts 得三键对象）的 `next[route]` 更新后 apply+save；字号按钮里 `const next = loadFonts(); next.scale=...` 已天然兼容三键对象不用改逻辑。检查启动初始化处对 `loadFonts()` 返回值字段的使用（grep `loadFonts()` 全部调用点）确认没有单独读 `.body`/`.mono` 的地方漏改（`applyFonts` 已统一处理）。

- [ ] **Step 4: 跑测试**
Run: `node --check`、i18n 对齐、`cargo build` 与 Task 4.3 临时 E2E；重跑 Task 0.2 的 ArrowRight tab 键盘断言（4 个 tab 含 5? 不含，4 个循环正常）。
Expected: 全绿。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/index.html desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/i18n.js
git commit -m "refactor(dock): 聚合当前工作视图并简化字体为两路设置"
```

### Task 4.4: 技能矩阵列宽、状态与选中态收口

**Files:**
- Modify: `desktop/src-tauri/ui/app.js:480-622`（`--skill-agent-cols` 两处、`activeSkillId`、`buildSkillRow`、`openSkillPanel`）
- Modify: `desktop/src-tauri/ui/styles.css:1626-1661`（技能矩阵规则）与 `1929-1963`（`.skills-content` 及单列媒体断点）
- Modify: `desktop/src-tauri/ui/i18n.js`（新增 `skills.remove_links`，其余复用现有键）

**Interfaces:**
- 技能矩阵沿用既有 `/api/skills`、`/api/skills/install`、`/api/skills/remove` 接口与请求体。
- `activeSkillId`：模块级 `let activeSkillId = null;`（执行前先 `grep -n "activeSkillId\|selectedSkillId" desktop/src-tauri/ui/app.js` 确认未占用；若确有同名变量则全文统一换成未占用的同一名字）。

- [ ] **Step 1–4 按以下测试先行顺序执行。**

- [ ] **Step 1: 先写失败的技能矩阵几何/交互测试**
用 route mock `/api/skills` 返回 8 个 agent（含长 label `Claude Code` / `MiniMax Code` / `CodeBuddy CN`）、至少 6 行技能（含超长英文名与 `in_hub:true`）以及混合 symlink/entity/缺失：
1. 1440×960 打开技能页：`.skills-table` `scrollWidth <= clientWidth + 1`，最右 `.skill-actions` 表头 cell 的 `rect.right <= table.rect.right + 1`；所有 `.skills-head .skill-agent` 文本等于完整 `sourceLabel`/`agent.label`（不被省略号截断——CSS 允许换两行后 `scrollHeight <= clientHeight+2` 且文本完整，title 放完整名）。
2. 长技能行 `.skill-hub-tag`（现有 class 是 `.skill-hub-tag`）`scrollWidth <= clientWidth + 1` 且宽度 ≥ 24px，不被挤压截字；技能名文本 span 自己 ellipsis。
3. 已安装 `.skill-presence` 内只有一个 `.skill-state-pill`（link/check 图标 + `sr-only` 类型文案），不再有裸 `•` 与「— 安装」并列；未安装只有一个紧凑 `button.skill-install-btn` 且**前面没有 `—` 文本节点**，按钮 aria-label 含技能名和 agent label。点击安装（mock POST `/api/skills/install` 返回 updated 全量）后局部刷新为已安装态；mock 中需要 `/api/skills` 重拉的地方与现有 `refresh` 回调对齐。
4. 选中持久：点第 3 行 `.skill-name` 后该按钮 `.is-active` 且 `aria-pressed="true"`，右侧详情标题为该技能名；触发一次行内安装局部刷新后第 3 行仍选中且右侧详情不闪回空态。移除按钮文案改为「移除链接」，点击发出的 `/api/skills/remove` body 与改前完全一致（`skill_name` + `agents` 为 linked 源数组），不把移除范围偷偷改成单格。
5. `1280×900` 与 `1200×900`：在 1200（≤1240 断点）`.skills-content` 计算 `gridTemplateColumns` 只有 **1 列**（单列布局），`document.documentElement.scrollWidth <= innerWidth`（无 body 级横向溢出）。

- [ ] **Step 2: 确认 4.4 测试先红**
Run: `cd desktop/src-tauri && cargo build`，然后运行临时技能测试脚本。
Expected: FAIL（当前表头截断、操作列在横滚末端、无选中态）。
- [ ] **Step 3: 最小实现技能矩阵改造**
- 声明模块级 `let activeSkillId = null;`（与 Interfaces 中定死的名字一致；若 grep 发现仓库已有同名冲突则统一使用一个未占用名字，本 Task 所有读写处保持一致）。
- 两处 `--skill-agent-cols` 改 `` `repeat(${Math.max(n,1)}, minmax(72px, 1fr))` ``；表头每个 `.skill-agent` 加 `title = agent.label`；末尾 `.skill-actions` 表头 cell 文本保持空（不硬凑列名）。
- `buildSkillRow`：nameCell 的纯文本 span 加 class `skill-name-text`；nameCell `dataset.skillId = skill.id`、`aria-pressed = String(activeSkillId===skill.id)`、active 时加 `.is-active`；click 先 `activeSkillId = skill.id`，同步更新当前表内所有 `[data-skill-id]` 按钮的 class/aria-pressed（O(N) 轻量无网络），再调 `openSkillPanel(skill)`；`openSkillPanel` 开头也设 `activeSkillId = skill.id`（防别处直接调），若它由异步函数末尾才被调用注意点击前已同步高亮。刷新行通过 `buildSkillRow` 读取同一 `activeSkillId` 自然保留选中。
- presence cell：清空原有 `textContent="—"` 分支。有 presence 时 `cell.replaceChildren(pill)`，`pill` 为 `span.skill-state-pill` 内 append `iconNode(presence.kind === "symlink" ? "link" : "check")`（核对 `ICONS` 有 `"check"` 和 `"link"`，若只有其它名用 grep 确认现有键）+ `<span class="sr-only">类型文案</span>`，`title` 照旧；缺失时只 append 紧凑 `<button class="chip-toggle skill-install-btn">安装</button>`（`aria-label` 含 `skill.name` 与 `agent.label`），点击沿用原 install 逻辑（disabled/try/catch/refresh/toast 原代码逻辑保留，绝不把事件冒泡触发行打开——`event.stopPropagation()` 原已有）。
- `skill-remove` 文案改 `t("skills.remove_links")`（zh「移除链接」、en「Remove links」），`title` 补充说明移除已链接位置，POST body 原样不改。
- CSS 精确值：
  - `.skills-content { grid-template-columns: minmax(0,1fr) minmax(320px,380px); gap:24px; align-items:start; }`
  - 新断点 `@media (max-width: 1240px)`：`.skills-content { grid-template-columns:1fr; } .skill-detail { position:static; max-height:none; }`（原 1100px 媒体查询里这两条移过来，1100 块若还有别的规则保留，没有就删空媒体块）。
  - `.skills-table { width:100%; max-width:100%; border:1px solid var(--line); border-radius:6px; background:var(--card); overflow-x:auto; }`（去掉 `fit-content`）。
  - `.skills-row { grid-template-columns: minmax(180px, 1.4fr) var(--skill-agent-cols) 84px; }`（操作列 84px 足够放四字 12px + padding；审查计算 8 agent：8*72+180+84=840px，而 ≤1240 已切单列，>1240 时容器宽至少 `1241*0.96 - 380 - 24 ≈ 787`？注意临界 1241 宽度下左矩阵容器只有约 787 < 840！所以要么单列断点设在 **1320px**，要么 agent 列最小 68px。精确核算：`.shell-skills` width = `96vw`，1241 时 = 1191，减右栏 320+gap24 = 847 可用！把右栏 `minmax(320px,380px)` 用 min 320 计算：1191 - 320 - 24 = 847 > 840 ✓ 刚好过；若 name min 180 也符合。为留余量把右栏 grid 写 `minmax(300px, 360px)`（详情面板 min 300 仍够读路径），1241 时可用 = 1191-300-24 = 867 > 840，稳妥通过。计划定死 `.skills-content { grid-template-columns:minmax(0,1fr) minmax(300px,340px); }`：可用 = 1191-300-24 = 867，最小单列总宽 840，余量 27px ✓；CSS gap 写 `24px` 与计算一致）。
  - `.skills-cell.skill-name.skill-expand { display:flex; align-items:center; gap:6px; text-align:left; }`（覆盖按钮默认对齐）、`.skill-name-text { flex:1 1 auto; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }`、`.skill-hub-tag { flex:0 0 auto; white-space:nowrap; }`。
  - `.skills-head .skills-cell { white-space:normal; overflow-wrap:anywhere; line-height:1.3; }`、`.skills-cell.skill-agent` 表头覆盖常规 `.skills-cell` 的 nowrap（特异性更高）。
  - `.skills-cell.skill-presence { display:flex; align-items:center; justify-content:center; }`、`.skill-state-pill` 26×26 盒 + `var(--paper-deep)` 背景 + `var(--forest)` 图标色、`.skill-install-btn { min-height:30px; padding:2px 8px; font-size:calc(11.5px * var(--font-scale)); }`、`.skill-name.is-active { background:var(--paper-deep); box-shadow:inset 3px 0 0 var(--forest); }`。
  - 确认末尾按钮 padding 后「移除链接」4 字在 84px 列宽内 `scrollWidth <= clientWidth`（测试顺带断言 `.skill-remove` 文本不溢出：存在时检查其自身 rect 不超 cell）。

- [ ] **Step 4: 跑技能测试与后端 skills 测试**
Run: `node --check desktop/src-tauri/ui/app.js`、i18n 对齐命令、`cd desktop/src-tauri && cargo test skills` 与临时浏览器技能 E2E（API 全部 route mock 成受控结果，绝不调用会改动 `~/.agents/skills` 的真实安装端点）。
Expected: 全绿；局部刷新保留安装后行状态且 `.skill-remove` 文本在 84px 操作列内不溢出。

- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/i18n.js
git commit -m "fix(ui): 收敛技能矩阵列宽、安装状态与详情选中态"
```

### Task 4.5: 全量跨批次验收与项目记忆回写

**Files:**
- Modify（仅全部验收绿灯后）: `.session-trail/PROJECT.md`、`.session-trail/DECISIONS.md`、`.session-trail/TASKS.md`
- 若在 Step 3 综合旅程中暴露阻断性 bug，修复文件另做独立 bugfix 提交（每个修复先补能复现的失败测试），不混进记忆提交。

**Interfaces:**
- Consumes: 批次 0–4 已实现的全部接口、`#context-thread-section` 上下文切换（批次 1 已落地）、统一会话/Dock/信任/注意力功能。
- Produces: 一份可复核的最终验收结论与三份记忆文件的追加/更新提交；对外 push/tag/装机仍需用户另行授权。

- [ ] **Step 1: 静态、i18n、CSP、构建嵌入一致性检查**
Run（逐条看退出码）：
1. `node --check desktop/src-tauri/ui/app.js && node --check desktop/src-tauri/ui/i18n.js`
2. 总路线图 i18n 对齐命令（zh/en 键集合与数量完全一致）。
3. `cd desktop/src-tauri && cargo test ui_css csp_whitelists_exactly_the_boot_inline_script`（注意 cargo test 多 filter 参数不支持两个位置参数，分两次运行：`cargo test ui_css` 和 `cargo test csp_whitelists_exactly_the_boot_inline_script`）。
4. `cd desktop/src-tauri && cargo build`，起隔离 `serve` 用 Playwright 打开带 key 页面后执行 `served = await page.evaluate(() => fetch('/app.js').then(r=>r.text()))`，断言与磁盘 `desktop/src-tauri/ui/app.js` **逐字符相等**；同样比对 `/styles.css` 与 `/i18n.js`。

- [ ] **Step 2: 全量 Rust 测试（私有 `/tmp` 命名空间）**
Run: `unshare -rm sh -c 'mount -t tmpfs tmpfs /tmp && cd /home/fwt/workspace/projects/merge/desktop/src-tauri && cargo test'`（不支持 unshare 则普通 cargo test 并记录）。
Expected: 除经干净 HEAD stash/对照证实同样失败的 `quota_avoid_tests::create_and_switch_auto_avoid_limited_agent_among_all_available` 外全绿；任何其它失败先修再重跑，不带红测试进入截图签收。

- [ ] **Step 3: 跨批次综合 E2E（真实 DB 只读副本 + 受控 mock 场景）**
在临时 `dataDir` 复制真实 `index.sqlite` 并用 `--no-watch` 启动，所有写操作只落在临时库：
1. **1440 宽屏桌面旅程**：打开应用默认「工作台」→ 项目内单「会话」列表无重复 linked 项 → 点开一个会话 → 左栏 `#context-thread-section` 立即显示「当前项目对话」且当前 thread 高亮 → 点击其中另一条同项目对话，**不点返回项目**就直接切过去且聊天区标题与消息同步更新（批次 1 已实现的验收断言，若失败则在此修复并跑红绿测试再提交 bugfix）。
2. **因果插话链**：假 ACP 慢回合发问题 → 插话 → 模型继续回复 → checkpoint/切走切回 → 顺序与段落文本严格符合预期、无重复气泡；运行中主发送按钮始终可见且点击/Enter 一致。
3. **待处理与分叉**：造审批+未读 → 顶栏「待处理」计数正确 → 点入清未读 → 菜单 fork 同 Agent 分叉接流正常。
4. **窄屏半屏**：resize `900×900` → 首屏直接显示当前对话和 composer；侧栏抽屉开合与 Esc；Dock 覆盖抽屉打开「工作」页能看到 Agent 计划/项目未完成、117 完成折叠 → 关 Dock；连续 `999→1000→1001→1440→900` resize 无卡死 fixed 层或透明遮挡。
5. **暗色与中文/英文**：切 dark 与 English 各跑一轮核心视图，断言无裸 i18n 键（页面可见文本不包含如 `dock.tab_work`、`chat.hint_` 这类键名模式）、零 pageerror、零 console.error（CSP/资源 404 也算）、无 body 级横向滚动。
6. **协议状态不落消息**：fake ACP 上报 `state_update` 后状态区有反馈而 `/api/chat/thread` 的新消息 blocks 里没有该状态陈述块；Running 安静事实 ≥120s 出现且不写库。

- [ ] **Step 4: 截图矩阵目检（用 ReadMediaFile 亲自看，不只看 DOM 断言）**
保存到临时目录（验收完清理；若用户要求保留则移到 `docs/` 外不合适，留在临时路径汇报给用户即可）：
- 1440 light / dark：项目工作台（Hero 已收敛、统一会话）、线程（无 Dock、开 Dock「工作」含计划+未完成任务）、「足迹」时间线、「待处理」页、技能矩阵（含选中行与详情）。
- 900 light：thread 首屏、侧栏抽屉展开、Dock 覆盖展开、树形 chevron 与子图标缩进。
逐张用 `ReadMediaFile` 查看并确认：没有文字相互压盖、没有彩虹刺眼默认色、暗色过程块不刺眼、按钮主次分明、chevron 对齐、技能列头与标签完整、长工具参数不撑破宽度。发现视觉问题先修再重新截图，不把丑图当交付证据。

- [ ] **Step 5: 清理进程与临时目录、核对工作区未误带用户文件**
- 所有临时 `serve` 子进程已由脚本 `finally` 关闭；手动复核自己启动过的精确 PID 已退出（禁止 `pgrep | xargs kill`）。删除本批临时 `mktemp` 数据/截图目录（若保留了截图给用户审阅，告知路径并在用户确认后清理）。
- `git status --short`：检查没有测试生成的临时文件、没有改动生产 `~/.session-trail`（隔离库路径确认）、原有工作区脏文件 `AGENTS.md`/`CLAUDE.md`/`KIMI.md` 等未被 stage（它们的既有状态保持原样，不 commit、不 restore 用户改动）。

- [ ] **Step 6: 更新三份记忆文件（append-only 原则）**
1. `.session-trail/DECISIONS.md`：追加一条新日期记录，**不删改历史行**：标题为 `2027-01-01 UI 架构修订已落地事实记录（承接本日“目标方向已批准”条目）`，列出实际落地的提交哈希区间、最终批次说明、与最初提案的任何偏差（例如最终 Worktree 参数边界、断点像素、是否补了「当前项目对话」快捷块）与验证命令结果（cargo 通过数与基线说明）。状态从「待实现」转为「已实现并本地验收」，**未 push/未打 tag 就明确写未 push/未打 tag**。
2. `.session-trail/PROJECT.md`：在「当前状态」列表顶部（现有最新日期条目之上）新增一条同日期摘要：说明完成了哪几个批次、核心架构改变（统一 `/api/conversations`、不可变 seq + 切分、后端信任、`send` 主按钮、待推荐 inbox）、当前版本号是否 bump（若未 bump 就写仍 0.2.54 代码工作区）、是否已安装（未安装明确写运行中桌面进程仍是旧版本，必须退出托盘重开/安装后才生效）、验收结论与遗留事项。
3. `.session-trail/TASKS.md`：把文件末尾那条 `- [ ] **UI/UX 提升计划待拍板…` 更新为 `- [x] **UI/UX 架构提升已实施…`（写明落地批次/计划路径与 commit 范围，去掉“执行前需用户确认”的旧话），并把本次明确选择**未做**的候选项另起 `[ ]` 行写清（例如：原生会话未读跟踪、跨 Agent fork 引导增强、Worktree 存量内部目录迁移——注意存量迁移本来就决定不做则写“不做”理由而非挂假待办；Dock 拖宽等 P2 观察项保持原条目不变）。

- [ ] **Step 7: 提交记忆收口并向用户汇报**
```bash
git add .session-trail/PROJECT.md .session-trail/DECISIONS.md .session-trail/TASKS.md
git commit -m "docs: 回写 UI 架构提升实施结果与新决策事实记录"
```
最终用中文向用户汇报：各批次提交、测试数字与基线事实、用户可感知的前后变化对照、仍未做的外部动作（push/tag/Release/打包安装）。**未经用户明确点头，绝不执行 `package.sh` 覆盖安装、`git push`、打 tag 或 `gh release`。** 若用户随后要求装机，打包命令必须显式 `cd desktop/src-tauri && sh package.sh`（防止 CWD 重置与 target/target-v2 混包教训），且提醒旧进程须托盘退出重启后才生效。
