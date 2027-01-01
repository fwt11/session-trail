# 批次 2：不可变因果时间线与插话实施 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 用永不改变的 `timeline_seq` 与「插话处闭合当前段、后续开新段」替代按 id/时间戳/直播标记反复重排 DOM；排队与下发中的插话只在投递条显示，模型确认消费才进历史；恢复运行时可见的主发送按钮并明确各 Agent 交付方式。

**Architecture:** `chat_messages` 增三列表达不可变位置与段元数据；`Turn` 的段缓冲在切分时清空并由 `segment_gate` 串行化，SSE 块事件“先落库拿段 id 再推事件”；前端用纯函数合并持久段与直播段桶、按 `data-message-id` 做 keyed patch。`steer_mode` 由后端单一映射函数提供。

**Tech Stack:** Rust rusqlite transactions / axum / SSE、原生 JS DOM 增量 patch、本机 Playwright Chromium。

**Spec:** `docs/superpowers/specs/2027-01-01-ui-ux-improvement-design.md`

## Global Constraints

- 遵守总路线图 `docs/superpowers/plans/2027-01-01-ui-ux-improvement.md` 全部 Global Constraints（含消息顺序铁律、段与锁纪律、投递诚实、测试锁 `E2E_MUTEX` 教训、浏览器骨架）。
- 前置批次 0、1 已完成；批次 1 的统一会话列表点击 thread 走 `selectThread`，本批继续沿用 `selectThread` 名称与路由参数。
- 绝不修改既有 `id` 主键含义；不物理删旧消息；`timeline_seq` 一旦非 NULL 永不再改。
- 不跨 `.await` 持有 `segment_gate` 或任何 `std::sync::Mutex` guard；所有 Store 调用同步完成，锁顺序固定 `segment_gate` → 缓冲锁/`persist_state`。
- 测试涉及 `make_manager` 或改 PATH 必须全程持 `E2E_MUTEX`（抗毒化 `unwrap_or_else(into_inner)`）；优先用 `chat.test_acp_override` 钉死假 ACP，绝不让测试调到真 CLI。

## Review Focus

- 预建空段行在 `thread_messages` 未过滤时会闪空气泡；过滤空段后首次写入内容又必须仍在预留 seq（→ Task 2.1 测试）。
- 消费回调重复触发时不能把刚清空的新段又切一次（→ Task 2.1 `place_steer_and_close_segment` 幂等 + Task 2.2 重复调用测试）。
- 前段最后是 `text`、后段紧跟 `text` 且切分不清缓冲会被 `record_block` 合并掉前半/后半（→ Task 2.2 连续 text 精确字符串断言）。
- 本地排队插话在 `send_steer` 已落库（小 id）、很久后才 drain；drain 顺序若按 DB id 或提前可见就错位（→ Task 2.1 批量 FIFO 放置 + Task 2.2 dispatch 测试）。
- SSE 块先到但行未落库时用户立即 `selectThread` 会漏段或重复直播气泡；先持久再推 SSE + 前端按 `messageId` 覆盖同节点解决（→ Task 2.2 顺序断言 + Task 2.3 立即拉取测试）。

---

### Task 2.1: `chat_messages` 增列迁移与段/放置 Store 方法

**Files:**
- Modify: `desktop/src-tauri/src/models.rs:168`（`ChatMessage` 增字段）
- Modify: `desktop/src-tauri/src/store.rs`（迁移段 200–226、SELECT/`thread_from_row` 无关不动只改 message 查询 1285–1315、`append_chat_message` 1190、新增段方法、tests）
- Modify: `desktop/src-tauri/src/chat/context_map.rs:648,801`（测试里所有 `ChatMessage { ... }` 字面量补新字段；再 `grep -n 'ChatMessage {' desktop/src-tauri/src` 补齐其余编译报出的字面量）

**Interfaces:**
- `ChatMessage` 增字段（都加 `#[serde(default)]`）：`pub timeline_seq: Option<i64>`、`pub turn_id: Option<String>`、`pub segment_closed: bool`。
- Store 方法精确签名：
  - `append_chat_message` 保持原签名与返回 `Result<i64, rusqlite::Error>`，内部现在于同一事务分配 `timeline_seq`（全局 `COALESCE(MAX(timeline_seq),0)+1`）、写 `segment_closed=1`。
  - `append_steer_message(&self, thread_id: &str, text: &str, created_at: &str, attachments: Option<&Value>) -> Result<i64, rusqlite::Error>`（`role='user'`、`timeline_seq=NULL`、`segment_closed=1`）。
  - `append_segment_message(&self, thread_id: &str, turn_id: &str, text: &str, created_at: &str, thinking: &str, blocks: Option<&Value>, closed: bool) -> Result<(i64, i64), rusqlite::Error>`（`role='assistant'`）。
  - `place_message_in_timeline(&self, message_id: i64) -> Result<(i64, bool), rusqlite::Error>`（返回 `(seq, newly_placed)`）。
  - `place_messages_in_timeline(&self, message_ids: &[i64]) -> Result<(), rusqlite::Error>`（同一事务按传入顺序放未放置行）。
  - `place_steer_and_close_segment(&self, steer_message_id: i64, open_segment_id: Option<i64>) -> Result<Option<i64>, rusqlite::Error>`（返回 `Ok(Some(seq))` 仅表示**本次调用首次放置**；已放置返回 `Ok(None)`，且不改 open_segment 关闭态）。
  - `finalize_chat_segment(&self, message_id: i64, text: &str, thinking: &str, blocks: Option<&Value>, duration_ms: i64, closed: bool) -> Result<(), rusqlite::Error>`（**SQL 不含 `created_at=?`**）。
  - `thread_messages` 只返回 `timeline_seq IS NOT NULL` 且非“全空预建 assistant 段”的行，`ORDER BY timeline_seq ASC LIMIT ?`；同时新增 `get_chat_message(&self, message_id: i64) -> Result<Option<crate::models::ChatMessage>, rusqlite::Error>`（切分时构造 `segment_boundary.message` 用，若已有同名单行查询函数则复用其确切名字，grep 先查）。

- [ ] **Step 1: 写失败的 Store 单测**
在 `store.rs` tests 用 `temp_store` 与 `store.create_thread`：
1. 普通 `append_chat_message` 连续插 user/assistant 后 `timeline_seq` 为 Some 且严格递增；迁移逻辑静态/行为验证：手工向 `chat_messages` 插一行 `timeline_seq` 留 NULL 的模拟未放置行，`thread_messages` 不含它，`place_message_in_timeline` 第一次返 `newly_placed=true`、seq 大于此前最大 seq，第二次返同一 seq + `false`。
2. `append_steer_message` 得到 NULL seq（不在 `thread_messages`），随后连续 `append_chat_message` 写别的 assistant 内容使全局 seq 继续增长，再调用 `place_message_in_timeline` 放这条旧 id 的插话：它出现的 `timeline_seq` 大于那批后写的 assistant seq（证明不按原小 id 排）。
3. `place_messages_in_timeline(&[second_id, first_id])` 按传入数组顺序给 seq（先 second 后 first），而非 DB id 顺序。
4. `append_segment_message(..., closed=false)` 空内容建行后 `thread_messages` 暂不包含它；随后用 `finalize_chat_segment` 写 `text="前半"`、closed=true 后出现在原预留 seq，`created_at` 等于最初建行传入时间未被改写。`place_steer_and_close_segment` 传已放置 steer 第二次调用返回 `None` 且不改变当前其他打开段。
5. 唯一索引存在性：尝试用同一事务外直接 SQL 给同 thread 两行写相同 `timeline_seq` 报 rusqlite 唯一约束错误。
- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo test timeline_seq`
Expected: 编译失败（字段/方法不存在）。
- [ ] **Step 3: 实现迁移与事务方法**
- 迁移在现有 `ALTER` 区追加 `timeline_seq INTEGER`、`turn_id TEXT`、`segment_closed INTEGER NOT NULL DEFAULT 1`（SQLite 加列带 DEFAULT 1 会自动把既有行的 `segment_closed` 填成 1，不需额外 UPDATE）。**关键正确性分支**：`if connection.execute("ALTER TABLE chat_messages ADD COLUMN timeline_seq INTEGER",[]).is_ok() { connection.execute("UPDATE chat_messages SET timeline_seq=id WHERE timeline_seq IS NULL",[])?; }`——历史行回填**只在首次加列成功时执行**；分支外再始终执行 `CREATE UNIQUE INDEX IF NOT EXISTS idx_chat_messages_timeline ON chat_messages(thread_id, timeline_seq) WHERE timeline_seq IS NOT NULL`。绝不能在每次重启时对所有 NULL 行回填，否则把重启前排队的插话误变成可见历史。加专门单测：插入一条 `timeline_seq=NULL` 的排队行后再次调用 Store 的 schema 初始化流程，断言该行仍为 NULL 且不在 `thread_messages`。
- 所有分配 seq 的 helper 必须在**持有同一 SQLite transaction 时**执行 `SELECT COALESCE(MAX(timeline_seq),0)+1 FROM chat_messages` 再 INSERT/UPDATE 同 tx commit（Store `connection` 是 Mutex，事务期间别的 Store 写被同锁串行，天然安全）。
- `thread_messages` SELECT 列末尾追加 `timeline_seq, turn_id, segment_closed`，行映射相应 index；WHERE 加 `timeline_seq IS NOT NULL` 与非空 assistant 条件（原样照规格 5.2 SQL）；`ORDER BY timeline_seq ASC`。同步更新 `thread_messages` 的其他同 SQL SELECT 或 `get_chat_message` 映射保持同一列序（封装一个 `message_from_row` helper 避免两套 index 错位）。`append_chat_message` 改在 transaction 内先取 next seq 再 INSERT（`segment_closed=1, turn_id=NULL`），最后更新 `chat_threads.updated_at` 同 tx commit；`append_steer_message` 写 NULL 时**不要把 `chat_threads.updated_at` 推到未来插队**（排队时间由 SteerItem.created_at 管，只有真正进入时间线或 prompt 更新时才更新 thread.updated_at）。
- `context_map.rs` 等所有 `ChatMessage { ... }` 字面量补 `timeline_seq: Some(id 或 1)`、`turn_id: None`、`segment_closed: true`（context_map 导出历史应按可见 seq 顺序，字面量给 `Some(id)` 即可）。

- [ ] **Step 4: 跑测试与全量 store 回归**
Run: `cd desktop/src-tauri && cargo test timeline_seq && cargo test store::`（注意后台迁移在全新内存库执行顺序无误，老库二次执行幂等测试含在 `timeline_seq` 测试里）。
Expected: 全绿。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/src/models.rs desktop/src-tauri/src/store.rs desktop/src-tauri/src/chat/context_map.rs
git commit -m "feat(chat): 为消息增加不可变 timeline_seq 与分段持久化原语"
```
提交前用 `git diff --cached --name-only` 核对；若编译器还要求改其他 `ChatMessage` 字面量所在文件，把那些文件一并加入本提交。

### Task 2.2: Turn 段缓冲/锁、插话切分挂钩、启动落位与 `steer_mode` 透出

**Files:**
- Modify: `desktop/src-tauri/src/chat/manager.rs`（`Turn` 字段/new 85–125、`record_block` 135、`emit` 245、`persist_into`/`flush_persist`/`checkpoint_tick`/`reset_persist_row` 330–455、`send_steer` 2915、`mark_steer_consumed` 2794、`dispatch_queued_items` 3163、`start_turn_with_options`/`begin_turn` 1576–1845、`settle_turn` 与 `persist_post_turn` 3790 一带）
- Modify: `desktop/src-tauri/src/server/chat_api.rs:142`（threads 或 thread 详情载荷加 `steer_mode`，以及 capabilities 输出处）
- Modify: `desktop/src-tauri/src/chat/manager.rs` tests（既有 checkpoint/steer/插话测试更新 + 新增测试）

**Interfaces:**
- Turn 新结构（`manager.rs` 私有 struct 可放文件顶部）：
  - `struct PersistSegmentState { row_id: Option<i64>, last_sig: (usize, usize, usize) }`
  - `Turn` 将 `persisted_row`/`persist_sig` 收敛为 `persist_state: Mutex<PersistSegmentState>`、`segment_gate: Mutex<()>`、`store_ref: std::sync::OnceLock<Arc<Store>>`（持久化的 `turn_id` 直接使用已有的 `turn.task_id`，不新增重复的 turn id 字段）；`Turn` 加 `pub fn attach_store(&self, store: Arc<Store>)`（内部 `let _ = self.store_ref.set(store)`）。
- `ChatManager::steer_delivery_mode(source: &str) -> &'static str`（`pub(crate)` 纯函数）：`"codebuddy" → "native_steer"`；`"claude-code" | "opencode" | "minimax-code" | "mimo-code" | "codex" → "concurrent_prompt"`；其余 `_ → "queue_turn"`。与 `send_steer` 分支**抽成同一个 match helper**，`send_steer` 自己分支也改调该函数或共享常量表，禁止两套手写映射日后漂移（`send_steer` 分支可 match `steer_delivery_mode(&thread.source)`）。
- 私有 `start_turn_with_options_internal(&self, thread_id, prompt, attachments, record_user, initial_steer_ids: &[i64]) -> Result<String, ChatError>` 持有原 `start_turn_with_options` 函数体，调用私有 `begin_turn(..., initial_steer_ids: &[i64])`；公开 `start_turn_with_options` 改一行委托（initial 传 `&[]`），`dispatch_queued_items` 调 internal 传 `&message_ids`。
- `Turn` 方法：
  - `pub fn place_steer_and_roll_segment(&self, store: &Store, thread_id: &str, steer_message_id: i64) -> bool`
  - 新增只发事件不落块 `pub fn emit_live_only(&self, event: Value)`（批次 4 协议态会正式调用，本批先实现并供 `segment_boundary` 内部在持锁条件下用私有 push helper，避免死锁；批次 4 直接使用它）

- [ ] **Step 1: 写失败单元测试（manager.rs tests，直接访问父模块私有字段/方法）**
1. **连续 text 跨段不串字且重复回调不切第二次**：`temp_store` 建 thread，插入 user 主问题（`append_chat_message`），`Turn::new()` + `attach_store(store.clone())` 并在测试内用 `task_id` 作 turn_id 预建首段行（调 store `append_segment_message` 把 `(id,seq)` 写入 `turn.persist_state`），调 `turn.emit_text("前半", false, true)`，断言此刻 `thread_messages` 已能看到含「前半」的行（先持久后 SSE）。取 steer user 行（`append_steer_message`）后第一次调 `turn.place_steer_and_roll_segment(store, tid, steer_msg_id)` → true；再调一次同 steer → false。随后 `turn.emit_text("后半", false, true)`、`turn.emit_text("，继续", false, true)`，再 `flush_persist(store,tid,true,Some(100))`。断言 `thread_messages` 的可见行角色/文本顺序为 `user("主问题") → assistant("前半") → user("插话")`（`steer_state="consumed"` 若经 manager 状态测试另测）`→ assistant("后半，继续")`，四个（或含闭合段 4 行）`timeline_seq` 严格递增，A1 的 blocks/text **不含「后半」**，A2 也不含「前半」。
2. **段缓冲只含本段**：切分前向 `blocks` 放了 2 块，切分后断言 `turn.blocks.lock().unwrap().is_empty()`、`assistant_text` 空，下一次 `record_block` 首块是全新 text 块。
3. **启动预建首段无空泡且本地队列 FIFO 落位**：扩展 `manager.rs` 现有 steer/queue 测试（文件约 6000 行已有本地 queue/fallback 测试与 fake thread 构造，沿用其 `make_manager` + `E2E_MUTEX` / `test_acp_override` 范式）：
   - 模拟运行中给一个走 `queue_turn` 的源（用 `steer_delivery_mode` 返回 queue_turn 的测试 source 或测试 override 让 ACP client None）调 `send_steer` 两次（文本「插话1」「插话2」）：API/Store `thread_messages` 暂时**不含**这两条插话，`steers_for` 队列条里有它们。
   - 原回合 finish 触发 `drain_local_steers` → `dispatch_queued_items`（假 ACP 缓慢吐后续文本）：新回合真正起后，`thread_messages` 中两条插话按输入顺序出现且 `timeline_seq` 小于新 assistant 段行的 seq、大于旧 assistant 最后一段的 seq；`steer_state` 最终 `dispatched`；队列内存项移除后不双份。
   - 构造 `start_turn_with_options_internal` 在**并发重入/超限早退**（在调用前预置 `starting_threads` 或 busy turn）下传入 `initial_steer_ids`：早退 Err 发生在写库放置前，这些消息 `timeline_seq` 仍全为 NULL（证明副作用门禁顺序）。
4. `steer_delivery_mode` 矩阵断言四档映射与 `send_steer` 分支一致；HTTP `/api/chat/thread?id=...` 顶层含 `"steer_mode"` 且字符串正确。

- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo test steer_segment`
Expected: 编译失败/断言失败（方法未实现、`thread_messages` 仍混排）。
- [ ] **Step 3: 实现 Turn 段持久化与 start/steer 接线**
- **锁内写入工具**：把 `record_block(&self, event)` 拆为 `record_block_locked(&self, event)`（假定调用方已持 `segment_gate`），`record_block` 包装仅拿 `segment_gate` 调它（若其他测试直调保留兼容）。`persist_into`/`flush_persist`/`checkpoint_tick` 也统一在 `segment_gate` 下读**当前段**的 `blocks/assistant_text/thought_text` 与 `persist_state`；由于切分会清空缓冲，这里直接传整个当前段快照，无需 offset 切片。文本从 `assistant_text.join("")`、思考从 `thought_text.join("")` 取（它们也随段清空）。
- **先持久后推 SSE 的 `emit`**：`pub fn emit(&self, event: Value)`：
  - 对 `kind` 为 `"text" | "thought" | "tool" | "system"` 的块事件：拿 `segment_gate` → `record_block_locked(&event)` → 若 `blocks` 非空，读取当前段内容快照（同持久化内容），若 `persist_state.row_id` 为 `None` 调 `store.append_segment_message(thread_id, &self.task_id, ...)` 拿新 `(id,seq)` 写入 `persist_state`；若 `row_id` 已是 Some，按 `last_sig` 比较（或每个 emit 直接 `update_chat_message_content`——直接 update 最简单且保证 HTTP 立即读到最新文字，5s checkpoint 仍保留作故障兜底与 sig 去重优化，可保留 sig 但首次/新文本变化必须 update）调 `update_chat_message_content` 更新当前段行 → 释放内部锁前，往推给 SSE 的 event JSON 对象插入 `"segment_message_id": row_id` 与 `"timeline_seq": seq`，append 到 `self.events` 并 notify。
  - 非块事件（`done`/`error`/`usage` 等）：保持原 push-events 行为不 record（error 当前若要落块沿用原逻辑，核对 `record_block` 对 error 分支原本就不 push blocks，保持原行为不扩大改动）。
  - `emit_live_only`：只 append `events` + notify，绝不碰 `segment_gate` 外的 blocks（也不写 DB）。
  - `store_ref` 未 set（极少数纯单测直接 `Turn::new().emit`）时退化旧路径 record+push 不 panic；生产 `begin_turn` 在 spawn 前必定 `turn.attach_store(self.store.clone())`。
- **切分方法**：`place_steer_and_roll_segment` 拿 `segment_gate` → 调内部 flush（当前段快照写 `row_id` 行；若 row_id None 但当前 blocks 非空先 append_segment 拿 id）→ 调 `store.place_steer_and_close_segment(steer_message_id, current_row_id)` → 若 `None`（已处理过）立刻 return false（不清缓冲、不推 boundary）→ 若 `Some` 清空 `blocks/assistant_text/thought_text`、设 `persist_state = {row_id:None,last_sig:(0,0,0)}` → 用 `store.get_chat_message(steer_message_id)` 拿到完整行 `serde_json::to_value`，构造 `json!({"type":"segment_boundary","message":val})` **直接 append 到 `self.events` 并 notify（不调 `self.emit` 防死锁/防误写块）** → 返回 true。原 `Turn::emit` 不可重入 `segment_gate`，这里全部走 `_locked` 私有 helper。
- **启动顺序改造**（`begin_turn`）：
  - 在 `if record_user` 插入普通用户行之后、compaction 查询之前：若 `!initial_steer_ids.is_empty()` 调 `store.place_messages_in_timeline(initial_steer_ids)`；随后再查询 compaction 统计（此时 `thread_messages` 已包含刚放置的插话）。
  - 保持用户行/ marker/自动命名逻辑后，在 `let turn = Turn::new();` 后立即调 `store.append_segment_message(&thread_id, &turn.task_id, "", &now, "", None, false)` 建首段空行（turn_id 直接用 `turn.task_id`），把 `row_id` 写入 `turn.persist_state.lock().unwrap().row_id`，`turn.attach_store(self.store.clone())`。**随后**才把 turn 插入 `self.turns`、移除 `starting_threads` 并 `tokio::spawn`。
  - `finalize_chat_message` 在 Turn 路径全部换成 `finalize_chat_segment`（收束时 `closed=true` 写 duration，不改 `created_at`）；`reset_persist_row`（重试）改为：拿 `segment_gate` → 若当前 `row_id` Some 先 flush 并置 `segment_closed=1` → 清空段缓冲与 sig、置 `row_id=None`（下一次 emit 建新段并拿新 seq，排在当前最新事件后）。
  - `persist_post_turn` 改用 `append_segment_message`（turn_id 用 `format!("post_turn:{}", activity 标识或 message_id 生成前用固定 turn_id 字段——在 PostTurnActivity 增加/复用唯一 `id`，若无 id 字段用 `activity.started_at_iso` + thread_id 拼稳定串作 `turn_id`）与 `update_chat_message_content` / `finalize_chat_segment`，因为 `append_chat_message` 虽也会分配 seq，但统一段接口能保证 `segment_closed` 在 settled=false 时为 0、终写为 1。post-turn 行创建即落位（回合外内容从产生起就是可见新段）。
- **send_steer 与消费点**：
  - `send_steer` 把第 2915 行 `append_chat_message` 换成 `store.append_steer_message`（NULL seq，不推进 thread.updated_at）；后续 `persist_steer_state` 照旧。分支改 match `steer_delivery_mode(&thread.source)` 映射三档。
  - `mark_steer_consumed`：在成功 `remove_steer_item` 并写完 `consumed` 状态后，若 `item.message_id` 有值：若 `active_turn_for(thread_id)` 有 turn → `turn.place_steer_and_roll_segment(&self.store, thread_id, mid)`；否则调 `store.place_message_in_timeline(mid)`（无活跃回合时后续 post-turn 段会拿更大 seq 排在它后面）。两者都在原 `emit_steer_update` 之前执行，前端收到队列更新后重拉消息即看到已落位行。
  - `dispatch_queued_items`：收集 `items.iter().filter_map(|i| i.message_id).collect::<Vec<_>>()`，调 `start_turn_with_options_internal(thread_id, &prompt, &atts, false, &steer_ids)`；成功后照旧写 `dispatched`。失败回退分支不改 DB seq（正常失败都在放置前）。
- `chat_api.rs`：`chat_thread`（约 400–440 行构造 thread detail JSON 的函数）顶层加 `"steer_mode": ChatManager::steer_delivery_mode(&thread.source)`；`chat_thread` 返回 `messages` 用已更新的 `thread_messages` 自动只含有序可见行。`chat_capabilities` 输出每个 agent 时补 `"steer_mode"`（找到 `chat_capabilities_real` 构造函数逐项 map 加字段）。

- [ ] **Step 4: 跑定向与全量聊天持久化测试**
Run: 私有 `/tmp` 命名空间 `cargo test`（或先 `cargo test steer_segment && cargo test checkpoint && cargo test chat::`）。
重点核对旧测试 `checkpoint_reuses_single_row_per_turn`：无插话切分时仍只用一个段行通过；`reset_persist_row` 相关测试改断言旧段保留在旧 seq 位置且 `segment_closed=1`、新内容在新 seq 行（不再把 `duration_ms==null` 当判据）。`manager.rs` 中凡用 `ORDER BY id` 假设或构造 `ChatMessage` 断言的测试同步按 `timeline_seq` 断言。
Expected: 新增与既有持久化测试全绿（已知 quota 基线除外）。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/src/chat/manager.rs desktop/src-tauri/src/server/chat_api.rs
git commit -m "feat(chat): 插话消费点原子切段并按 timeline_seq 流式持久化"
```
提交前用 `git diff --cached --name-only` 核对只含这两个文件（若测试改动落在同文件内自然一并包含）。

### Task 2.3: 前端按 `timeline_seq` 段渲染与 SSE 分桶增量 patch

**Files:**
- Modify: `desktop/src-tauri/ui/app.js:2034-2060`（`compareMessageTime`/`isLiveCheckpoint` 删除/退役）、`4981-5120`（`pendingSteerMessageIds`、指纹与刷新）、`5692-5745`（`selectThread` / `renderThreadMessageList`）、`6770`（`appendStreamBlock`）、`7008-7065`（`renderBlocksInto`/`makeAssistantBlocksNode`）、`handleChatEvent`（搜函数定义）、`sendPrompt`（7390 附近的乐观气泡段）、`consumeTaskStream`

**Interfaces:**
- `chatState.streams[threadId]` 结构增量约定：在原有对象上增加 `segmentOrder: []`、`segments: {}`（`{}` 作字典，key 为字符串 messageId）及私有非枚举或普通字段均可，但**不要再用单一 `stream.blocks` 代表跨插话整段回合**。提供 `ensureStreamSegments(stream)` 给旧测试手构造的 `{blocks:[]}` 兼容迁移（若无 `segments` 且旧 `blocks` 非空，挂到 `"legacy-live"` 桶）。
- 纯函数：
  - `mergePersistedAndLiveSegments(messages, stream)` → `Array<Descriptor>`，每个 descriptor `{ nodeKey: "m:" + messageId, messageId: String|number, msg: ChatMessage|null, liveBlocks: Array|null, isLive: boolean }`。
  - `segmentBucketForEvent(stream, event)` → 桶数组（在 `segmentOrder` 登记新 key，返回对应 `stream.segments[key]` 引用；key 取 `String(event.segment_message_id || "legacy-live")`）。
- `renderThreadMessageList(container, thread, result)` 改用上述合并与 keyed DOM；`data-message-id` 继续输出且加 `data-timeline-seq`。

- [ ] **Step 1: 写失败纯函数与浏览器乱序/重拉测试**
1. 纯函数：server `messages` 顺序为 `[U(seq1), A1(seq2,id=10), S(seq3,user插话,id=11), A2(seq4,id=12)]`；stream 同时残留 A1 桶（更新中，含新文字）和 A2 桶（比 checkpoint 多一块）：`mergePersistedAndLiveSegments` 输出 nodeKey 顺序精确为 `["m:10","m:11","m:12"]`（`messages` 已按 seq 传入；如果构造调用方传乱序数组，函数内可仅按 `timeline_seq` 数值稳定升序兜底排序——**只允许按不可变 `timeline_seq` 排，绝不用 `created_at`**，定死这一点并在断言里输入乱序 messages 验证输出按 seq），A1 descriptor 的 `liveBlocks` 是 A1 桶而非 A2 桶。
2. 新增 `segment_message_id=99` 的直播桶（DB 还没返回）时 descriptor 排在所有已有 seq 消息之后；再次把含 id=99 的持久化 messages 传入合并，descriptor 仍只有一个 `nodeKey="m:99"`。
3. 浏览器端到端 mock/SSE 或真实假 ACP：
   - 初始 `U → A1` 渲染后，发插话 S，模拟 SSE 推 `segment_boundary`（带 S 完整 ChatMessage，seq=3）以及 A2 两个 `text` 块（均带 `segment_message_id=22`、`timeline_seq=4`），随后模拟 5s checkpoint 完成调 `selectThread` 或 `refreshThreadMessagesFromPostTurn` 重拉包含 `[U,A1,S,A2]` 的 API 响应：**DOM 中 `.chat-msg` 的用户文本顺序为 U、S，且 A1 节点只含「前半」、A2 节点只含「后半」；A2 始终只有 1 个节点；A1 节点对象引用（`isSameNode`）在第二次重拉前后不变**（没有整块重建）。
   - 中断留下的 `duration_ms=null` 但 `segment_closed=1` 的旧 assistant 行不会被移到列表底部（直接放在它 `timeline_seq` 对应的位置）。
   - 模拟 `sendPrompt` 发新提问并 POST `/api/chat/send` 成功（后端在返回前已落用户行）：DOM 中同文本用户气泡只有 **1 个**，不出现乐观气泡+重拉用户行双份。

- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo build` 后跑临时 E2E。
Expected: FAIL（当前 `compareMessageTime` 把未完成沉底，乐观气泡与重拉并存）。

- [ ] **Step 3: 实现纯合并、keyed DOM 与 SSE 分桶**
- 删除/不再调用 `compareMessageTime`、`isLiveCheckpoint`（确认 grep 无其他引用后删除函数）；`pendingSteerMessageIds` 删除过滤（`renderThreadMessageList` 不再按 steers 过滤 `m.id`，因为后端 `thread_messages` 已排除 NULL seq 排队行）。`viewMessagesFingerprint` 改为基于**有序 `(timeline_seq, id, text长度, blocks长度, steer_state, segment_closed)`** 计算（不要只用数组长度，否则同长度内容更新被跳过重绘）。
- `mergePersistedAndLiveSegments(messages, stream)`：
  - `ordered = [...messages].sort((a,b) => (a.timeline_seq ?? a.id) - (b.timeline_seq ?? b.id))`（只对不可变 `timeline_seq` 排，legacy 无 seq 回落 id；**不碰 created_at**）。
  - `ensureStreamSegments(stream)` 后建立 `msgById`；按 ordered 生成 descriptor：若 `stream.segments[id]` 是非空数组则 `liveBlocks` 用该桶、`isLive=true`（该段还在收流），否则 `liveBlocks=null`。记录 seen messageId。
  - 遍历 `stream.segmentOrder` 把未在 seen 且非空的桶追加为 descriptor（`msg: null`）。
- `renderThreadMessageList`：
  - 先渲染 underlay（保持最前，节点 key 用 `u:<index>` 或 `u:<message_id>`），own 部分通过 `mergePersistedAndLiveSegments`。
  - 实现**保留既有节点的 keyed 协调**：建 `existingByKey = new Map([...container.children].filter(el => el.dataset.nodeKey).map(el => [el.dataset.nodeKey, el]))`；逐个 descriptor 找或创建节点：
    - 创建 assistant 节点时复用 `makeAssistantBlocksNode(blocksToUse, { streaming: d.isLive, agent: thread.source, ts: d.msg?.created_at || "", durationMs: d.msg?.duration_ms ?? null })`，设 `node.dataset.nodeKey`、`dataset.messageId`、`dataset.timelineSeq`。
    - 已存在节点：若 `d.liveBlocks` 则找到节点内块容器调既有 `renderBlocksInto(blocksHost, blocks, { streaming:true })` 增量 patch（沿用既有增量语义，不重建正文段落）；若是持久段且内容签名未变则**原节点不动**（保住 `<details>` open 与文字选区），签名变了仅 patch 块区域。不要每次 `container.replaceChildren()`。
    - 按期望顺序排列：维护游标/直接对每个期望位置的节点 `container.appendChild(node)`——注意对已按序的节点频繁 append 会移动 DOM 造成选区丢失，所以先比对当前第 i 个子节点 `children[i] !== node` 才执行插入/移动（正常追加只在末尾动 0 个旧节点）。
  - `selectThread` 中原先「渲染持久消息后 `if (stream) 再 append 一个 live bubble`」的逻辑删除：改为 `renderThreadMessageList` 已经合并了 stream 桶；仍保留 `showTypingIndicator()`（把常驻运行条放消息流最末，不替换段气泡）。所有调用 `removeUnfinishedCheckpoint(container)` / `liveStreamBubble()` 查找单一全局直播气泡的地方改为查找**对应 `segment_message_id` 的节点**或交给统一协调器；删旧函数前 grep 清理引用。
- SSE 事件处理（`handleChatEvent` / `appendStreamBlock` 调用处）：
  - 收到 `text`/`thought`/`tool` 块事件：先 `const bucket = segmentBucketForEvent(stream, event)`，调用现有 `appendStreamBlock(bucket, mappedBlock)` 增量改桶；若当前用户正查看该 thread 且该 messageId 节点存在，可调用轻量增量渲染该节点块区（沿用原流式高频更新路径但只针对这一个段节点），不要触发整列表重建。
  - 收到 `type === "segment_boundary"`：事件里的 `message` 是已落库带 seq 的 steer ChatMessage；若当前正看该 thread，调 `refreshThreadMessagesFromPostTurn`（或轻量 `reconcileCurrentThreadFromServer` 拉 `/api/chat/thread` 一次走上述 keyed 协调）——因为 keyed 协调不重建未变节点，插入 S 只会把新 S 节点放到 A1 与后续段之间，已有 A1 文本节点不动。防并发多次 boundary 用每 thread 一个 in-flight refresh Promise 合并（最后一个完成后若期间又有新 boundary 再补拉一次指纹即可，或简单串行 Promise 链）。
- `sendPrompt` 去掉手动 `container.append(bubble)` 乐观用户气泡：POST 返回成功后（后端 `begin_turn` 同步已写用户行）立刻 `await refreshThreadMessagesFromPostTurn(threadId)`（或 `selectThread` 保留滚动/流桶的安全刷新函数）拉入真实用户行，再 `consumeTaskStream`。发送失败保留原错误展示。`refreshThreadMessagesFromPostTurn` 原实现若内部跳过 `chatState.streams` 进行中（`:198` 曾直播跳过），改为走新的 `renderThreadMessageList` 合并管线，直播桶照样叠加，因此**直播中也可安全刷新持久行**——更新函数内的 early-return 守卫（只在切换了 activeThreadId 时丢弃过期结果）。

- [ ] **Step 4: 验证浏览器全链路与零重复**
Run: `node --check`、i18n 对齐（本任务若无新文案不变）、`cd desktop/src-tauri && cargo build`、Task 2.3 临时 E2E（含 20 次随机交错 `text SSE → boundary → text SSE → 中途 selectThread` 压力序列，每次断言用户顺序与助手段归属正确、每个 `data-message-id` 在 DOM 唯一）。
Expected: 20 次交错无重复气泡、无跨段串字、无横向溢出。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css
git commit -m "feat(ui): 消息流按不可变 timeline_seq 与段桶增量协调"
```

### Task 2.4: 运行时主发送按钮、交付方式提示与投递状态条

**Files:**
- Modify: `desktop/src-tauri/ui/index.html:223-235`（composer 增加持久投递说明 `<p id="chat-send-hint">`）
- Modify: `desktop/src-tauri/ui/app.js:6444`（`updateComposerPlaceholder`）、`7218-7340`（`syncComposerState`、`renderSteerQueue`、`sendSteerPrompt` 回滚、`sendPrompt` 分流）、`selectThread`（记录 `steer_mode`）
- Modify: `desktop/src-tauri/ui/styles.css`（`.composer-send-hint`、`.chat-send-hint`、停止次级按钮样式、投递状态卡）
- Modify: `desktop/src-tauri/ui/i18n.js`（按钮/提示/投递态键）

**Interfaces:**
- Produces: `composerPresentation(active, steerMode)` → `{ sendLabelKey, hintKey }`（空闲 `sendLabelKey="chat.send"`、`hintKey=""`；运行中三态 label/hint 精确按下表）与 `steerMode` 存 `chatState.activeThreadSteerMode`（默认 `"queue_turn"`，selectThread 用 `result.steer_mode` 更新；起始页无 thread 按所选 agent source 映射仅作 idle 发送，不显示 steer 提示）。

- [ ] **Step 1: 写失败的按钮与状态测试**
1. 纯函数 `composerPresentation(true, ...)`：
   - `native_steer` → label 键值文案「发送插话」、hint 含「立即插入当前回合」语义；
   - `concurrent_prompt` → label「发送插话」、hint 含「并发通道」与「时机由 Agent 调度」语义；
   - `queue_turn` → label「排队发送」、hint 含「当前回合结束后」语义；
   - 空闲 `composerPresentation(false, ...)` label「发送」。
2. DOM：有 active stream 时 `#chat-send` **可见**（`sendBtn.hidden === false`、offsetParent 非空）、文案与 steer_mode 对应，且按钮文字不再用占位符承担；`#chat-stop` 同时可见但视觉权重为次级（计算 `backgroundColor` 不是实色 accent 填充，或类名为次级 outline 样式）。在 `queue_turn` 模式分别用**鼠标 click `#chat-send`** 和输入文字按 **Enter**（另验证 `isComposing` 时不发）各发一次，两次都 POST `/api/chat/steer` 而非 `/api/chat/send`。
3. 投递条：mock `/api/chat/steers` / thread 载荷 `steers` 含 3 项——A `{kind:"queue_turn",state:"queued"}`, B `{kind:"native_steer",state:"sending"}`, C `{kind:"native_steer",state:"consumed"}`：投递状态区只渲染 A、B 两张卡（C 已进主历史不在队列重复）；只有 A 有撤回按钮（`.steer-recall-btn`），B 显示「下发中」且无撤回。后端消费 B 后从 steers 移除且 B 的 `message_id` 出现在持久消息中，列表刷新后投递条不再显示 B、主历史出现 B 且不重复。

- [ ] **Step 2: 确认红**
Run: 临时脚本（先 `cargo build`）
Expected: FAIL（`sendBtn.hidden=true` 运行时无按钮，无 hint）。
- [ ] **Step 3: 实现**
- `index.html` 在 `<footer class="composer">` 内 textarea 下方/操作行上方（视觉建议放操作行上方一行小字或并入操作行右侧中间区；推荐 `<div class="composer-meta-line"><p id="chat-send-hint" class="chat-send-hint" hidden></p></div>` 放 `.composer-actions` **上方**紧贴输入框下沿，仅 active 有 hint 时显示，避免空闲噪音）插入 hint 节点。
- `i18n.js` 新增双语键：`chat.send_steer`（「发送插话 / Send steer」）、`chat.send_queue`（「排队发送 / Queue message」）、`chat.hint_steer_native`（「立即插入当前回合 · Enter 发送」/「Interrupts the current turn immediately · Enter」）、`chat.hint_steer_concurrent`（「通过并发通道发送，到达时机由 Agent 调度 · Enter 发送」/「Sent via concurrent channel; timing depends on the agent · Enter」）、`chat.hint_steer_queue`（「本地排队，当前回合结束后自动发送 · Enter 发送」/「Queued locally, auto-sent after this turn · Enter」）、`chat.steer_state_dispatching`（「下发中」/「Sending」）。`updateComposerPlaceholder` 保留原简洁 placeholder（运行中仍可写「补充说明…」但不要求靠它解释唯一操作）。
- `composerPresentation(active, steerMode)` 按上述返回键名（native_steer/concurrent 的 label 都 `chat.send_steer`、hint 分别不同；queue label `chat.send_queue`、hint `chat.hint_steer_queue`）。
- `syncComposerState`：`sendBtn.hidden = false`；`sendBtn.dataset.i18n` 与 `textContent` 用 `composerPresentation` 的 label（确保语言切换/重绘不盖回）；hint 在 active 且非 projectMode 时显示对应文案，否则 `hidden=true`；`stopBtn` 保留 `hidden=!stream` 但移除/不再用实心危险主按钮视觉：class 用 `button composer-send composer-stop-btn`（新增 `.composer-stop-btn` 白底/透明底、锈红边框与文字，与橙色实心 `发送插话` 拉开层级；不是弱化停止可点性，min-height 不变）。
- `selectThread` 在拿到 `result` 后设 `chatState.activeThreadSteerMode = result.steer_mode || "queue_turn"`（并缓存在对应 thread 摘要对象上便于切回即用），然后调 `syncComposerState()`（函数内原顺序已有，确认在最后 sync 前赋值）。`setChatMode` 离开 thread 重置 `activeThreadSteerMode = "queue_turn"`。
- `renderSteerQueue`：`list = all.filter(item => !item.state || item.state === "queued" || item.state === "sending")`；卡片状态 chip：queued 显示「排队中」，sending 显示 `chat.steer_state_dispatching`；撤回按钮仍严格 `item.kind === "queue_turn" && item.state === "queued"`；容器标题文案从「插话队列」调为「待投递消息（{n}）」更贴合 queued+sending 并存（新增或改现有 `chat.steer_queue_title` 值为「待投递（{n}）」/「Pending delivery ({n})」，检查引用仅此容器）。发送失败回滚 `sendSteerPrompt` 原逻辑已恢复 input/附件，保留。

- [ ] **Step 4: 跑测试与 IME/停止安全冒烟**
Run: `node --check`、i18n 对齐命令、临时 E2E。
补充断言：点击运行中的「停止」只 POST cancel、不误发输入框文字；点击「发送插话」绝不停当前回合。窄屏 `900px` 下输入区主按钮+停止+配置 chips 换行无横向溢出。
Expected: 全绿。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/index.html desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/i18n.js
git commit -m "feat(ui): 运行时常驻主发送按钮并明示插话交付方式"
```

## 批次 2 出口验收

- [ ] 私有 `/tmp` 命名空间全量 `cargo test`（除已对照证实的 quota 基线外全绿），`node --check` 与 i18n 对齐过。
- [ ] 用真实假 ACP 慢回合在浏览器跑「先发普通问题 → 中途两次插话（覆盖 native/queue 两模式）→ 切走再切回 → 刷新页面重进线程 → 回合外再补回复」全链，断言消息顺序固定、段内容与后端一致、无重复气泡。
- [ ] 向用户展示插话落位与投递状态截图，确认后进入批次 3。
