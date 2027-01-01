# Session Trail 产品与 UI/UX 架构提升规格（2027-01-01 修订版）

> 本文件**替代并废止**同路径 2027-01-01 第一版设计规格。第一版把旧 IA、消息时间排序和插话交互当作不可改约束，只做表层收纳；本版按用户 2027-01-01 批准的方向重做底层心智与状态模型。当前仅落文档与决策修订，业务代码尚未实施。

## 1. 核心诊断

项目的长期优势是跨 Agent 的本地历史索引、共享记忆和交接能力；当前体验恶化的根因不是配色或按钮大小，而是四个结构性问题：

1. **同一用户概念有两套身份**：应用内线程存 `chat_threads/chat_messages`，原生会话存 `sessions` + `session_overlays`。为了让「项目」只显示 `manual=true` 项目而引入 `exclude_linked_threads` SQL 去重，又为了防止删后“复活”在删除应用内对话时联动 `hide_native=true`。底层表可以分开，用户心智里的“一条会话”不应分裂。
2. **用可变显示时间/落库 id/直播标记反复修补消息顺序**：assistant 行在回合开始插入、收束改写 `created_at`、本地排队插话入队即写行（`id` 早于后续助手内容，真正下发却在后面）。`ORDER BY id`、`compareMessageTime`（user 发送时、assistant 完成时）、`isLiveCheckpoint` 沉底三条规则互相打架。
3. **局部救火靠删控件/藏信号**：插话只留回车导致鼠标可发现性差、只剩「停止」成主按钮；删掉树箭头却留下“点图标折叠、点文字开项目”双行为；为了不让 120s 诊断文字吓人，变成无限静默只转圈；同时协议 `state_update` 又通过 `Turn::emit` 落进聊天 system 块，违背了自己“工作态与叙事分离”的原则。
4. **多 Agent 监督缺主战场**：已读未读（回答“我看过没有”）被进程状态芯片（回答“进程怎么了”）替代，fork 能力现成却不暴露，低频「技能」却占一级 Tab。注意力应聚焦「谁在等我审批 / 谁有新结果我没看 / 谁失败了」，而不是让用户逐个翻项目。

## 2. 设计原则（新的上位约束）

1. **一个会话，一种用户身份**：`chat_threads` 与 `sessions` 只是存储来源，API 层输出统一 `ConversationSummary`。底层两表继续保留，不为统一而做高风险物理并表。
2. **位置一旦进入可见时间线，永不移动**：显示时间只用于文案，不参与排序；每条可见历史消息有不可变 `timeline_seq`。仍在本地排队或网络下发中的插话只出现在 composer 上方投递条，进入模型输入/确认消费时才获得位置并进入历史。
3. **插话边界切分 assistant 段**：一个长回合不再是一个横跨所有插话的原子气泡。初始用户提问后生成 assistant 段 A1；插话被 agent 消费时，A1 收尾闭合，插话用户消息落位，模型随后产生的块写进新的 assistant 段 A2。按 `timeline_seq` 排序即天然得到 `提问 → A1 → 插话 → A2`。
4. **工作态与叙事分家**：协议相位、后台快照、静默观测属于实时状态区与 Dock；只把用户真正需要的叙事、压缩点、审批超时边界、进程退出未收束留在消息流。调试事实继续完整写 `desktop.log`。
5. **渐进披露不等于隐藏能力**：主上下文始终有一个明确主发送按钮，停止是并列次级按钮；树形恢复标准 chevron 但用固定三列布局保证对齐；危险/低频动作进同源 `⋯` 菜单，文案写清真实后果。
6. **默认克制、个人口味可选**：默认运行动效使用品牌色系而非彩虹光谱；用户偏好的彩色活力通过 `session-trail.motion-style = "vivid"` 可选开启，`prefers-reduced-motion` 永远优先。
7. **安全边界在后端**：目录信任不能只靠前端 localStorage 自觉；后端在创建会话/写项目记忆/自动起 agent 前检查持久化信任根，未信任返回 409 且不产生任何线程或目录副作用，用户确认后才重试放行。

## 3. 目标与非目标

### 目标

- 项目内不再分「对话 / 历史足迹」两套会话列表：统一「会话」视图可按「全部 / 应用内 / 原生」筛选；时间线消费同一 `/api/conversations` 读模型；隐藏与改名原子同步两侧存储，不依赖 `hide_native` 临时补丁。
- 插话四通道的真实时效在发送前可理解，发送后状态为 `queued → sending → consumed/dispatched`；点击按钮与 Enter 等价；排隊项仅未下发可撤回规则保留。
- 不可变 `timeline_seq` 保证初开、5s checkpoint、SSE 直播、回合外补显、切线程往返后 DOM 顺序完全一致且不出现重复气泡；段内容不串写。
- 顶栏提供「工作台 / 足迹 / 待处理」三个日常工作入口；技能视图保留但从设置进入；「待处理」汇聚待审批、未读新回复与未读失败，运行中任务放次级折叠区。
- 同 Agent「在此处分叉」复用现有交接/开工链路；目录信任后端持久化、精确根授权（可选显式信任父根）、设置页可查看与撤销；新建 Worktree 默认在仓外集中目录。
- 900px 半屏窗口首屏直接看到当前对话与 composer，侧栏与 Dock 为抽屉；亮色/暗色文本、焦点环与过程块满足 AA 对比度。

### 非目标

- 不删除历史 `chat_messages`、旧 system 状态块或用户已设置的 emoji/标题覆盖；不改写 Agent 原生日志文件。
- 不物理合并 `chat_threads` 与 `sessions` 表；旧 `/api/sessions`、`/api/chat/threads` 端点保留兼容（前端主视图不再调用它们的重复去重参数）。
- 不给原生 CLI 会话制造“未读”红点：未读/待处理 MVP 只针对本软件应用内对话（`thread_id` 非空），原生项只在有真实 overlay/审批事实时显示对应信息。
- 不臆造「等待用户回答」协议态：未读只代表存在尚未阅读的新 assistant 正文；失败原因只在 `last_turn_outcome == "failed"` 且结果未读时进入待处理主队列（用户打开读过即出队，失败徽标仍留在对话上）。
- 不迁移已有 `.worktree/` 目录；不删除 emoji 后端能力或已设置标记；不自动 push、打 tag、发 Release 或覆盖安装。

## 4. 废止与替代的旧决策关系

完整原文保留在 `.session-trail/DECISIONS.md` 供追溯；本次追加一条带 `Supersedes` 清单的正式替代记录（标注「目标决策已批准，代码待实施」）：

| 旧决策位置 | 旧口径 | 新口径 |
|---|---|---|
| 2026-12-26 `:236`、`:148`、`:166` | 项目只认 manual 与原生会话身份隔离；`exclude_linked_threads` 去重；删线程 `hide_native` 防复活 | `manual=true` 仅继续约束**左栏项目卡收录**；会话展示统一读模型，隐藏与改名由统一接口原子同步两侧存储 |
| 2026-12-27 `:243-245`、`:140-141` | 锁死「项目 / 时间线 / 技能」三标签与纯项目 IA | 可见一级标签改「工作台（`data-view=chat`）/ 足迹（`timeline`）/ 待处理（`attention`）」；技能页保留并从设置进入 |
| 2026-12-27 `:299-301` | 运行时隐藏发送按钮，插话只走回车，placeholder 提示 | 主发送按钮运行时常驻且文案随交付模式变，停止并列；按钮/Enter 同路径；输入区上方给持久投递说明 |
| 2026-12-26 `:228`、2026-12-27 `:342-348`、`:386` | `ORDER BY id`、按 created_at 时间序、`sending` 提前进历史、直播沉底 | 未进模型输入的插话不进主历史（`timeline_seq IS NULL`）；消费/下发时才分配永不变化的 `timeline_seq` 并切分 assistant 段；前端只按服务端 seq 序渲染 |
| 2026-12-27 `:355` 与 0.2.47 状态事实落库 | `state_update` 经 `Turn::emit` 落 system 块、回合外记 post-turn system 块 | 新增 `Turn::emit_live_only`（只推 SSE 不落块）；协议态直接驱动实时状态区与 activity 快照，日志照记；崩溃未收束等少数关键告警才进叙事 |
| 2026-12-27 `:276`（fork、已读未读不做） | 选 emoji/置顶，放弃 fork 与未读 | 开放同 Agent fork（复用 `__thread__` handoff）与持久化 `last_read_timeline_seq`；emoji 后端和既有标记不删，不再作为主推能力 |
| 2026-12-27 `:272` | 目录信任存 localStorage、父目录自动前缀继承、仅前端检查 | `settings.json` 持久化精确信任根、默认不继承父目录（显式勾选才信任父根）、设置可撤销；`chat_new` / handoff / overlay 后端在副作用前强制检查 |
| 0.2.28 彩虹动画默认 | 多色彩虹跑马灯与彩虹环为唯一风格 | 默认品牌色（forest→rust）细腻流光；`vivid` 可选恢复彩虹；reduced-motion 规则不动 |
| 2026-12-27 `:385` | 去独立箭头、folder 图标做开关 | 固定三列 `20px chevron 按钮 + 20px folder 非交互图标 + 1fr 标题`，子图标对齐在父图标右侧；布局修根因而非删标准控件 |
| 2026-12-25 `:179` | 新建 Worktree 默认 `<root>/.worktree/<slug>` | 默认改为 `<父目录>/.worktrees/<主仓名>/<branch-slug>`；既有目录不动；仍可在高级路径里显式输入其他仓外路径；后端安全创建缺失的仓外目标父目录 |
| 2026-12-27 `:378` 中「只转圈」的极端解释 | 进程活着永不显示任何安静信息 | 不往聊天流插诊断卡，但 Running 状态条在静默 ≥120s 后显示客观事实「已 X 分钟无新输出」 |

明确继续保留：审批完整命令依据不裁剪、图片按能力内联、文件打开拒绝可执行类型、协议 `None != Some([])` 与 `unknown != idle`、回合结束不自动勾完成 TASKS、排队插话撤回边界、Rust 单线交付、项目卡只收 `manual=true` 与 linked worktree。

## 5. 核心数据契约（跨批次一致，执行者不得改名）

### 5.1 统一会话（批次 1 建立，批次 3 扩展注意力字段）

Rust `models.rs` 新增 `ConversationSummary`（`Serialize/Deserialize`，字段含 serde default 以兼容分批编译）：

- 标识与关联：`key: String`（`"thread:<thread_id>"` 或 `"native:<source>:<session_id>"`，解析函数 `parse_conversation_key` 对 `native:` 后内容只 `split_once(':')`，兼容 session_id 含冒号）、`thread_id: Option<String>`、`native_session_id: Option<String>`、`native: Option<ActivitySession>`（供原生详情弹窗直接使用完整字段）。
- 展示：`source`、`origin: String`（有 thread 则 `"app"`，否则 `"native"`）、`title`、`workdir`、`project_root: Option<String>`、`created_at`、`updated_at`、`hidden: bool`、`pinned: bool`、`emoji: Option<String>`、`group_id: Option<String>`（取 native 覆盖层分组）、`additions/deletions/files_changed: Option<i64>`。
- 状态：`approvals_pending: i64`（批次 1 填真实值）、`is_running: bool`（批次 1 由 active turn/activity 填）、`unread: bool`（批次 1 默认 false，批次 3 实算）、`last_turn_outcome: Option<String>`（批次 1 None，批次 3 实填）、`attention_reasons: Vec<String>`（批次 1 空，批次 3 由 `{approval, unread, failed, running}` 计算）。

纯合并接口（新文件 `desktop/src-tauri/src/conversations.rs`）：

- 输入候选 `ThreadCandidate { thread: ChatThread, project_root: Option<String>, hidden: bool }` 与 `NativeCandidate { session: ActivitySession, project_root: Option<String>, hidden: bool }`。
- `pub fn merge_conversations(threads: Vec<ThreadCandidate>, natives: Vec<NativeCandidate>) -> Vec<ConversationSummary>`：
  - 链接判据与现 SQL 一致：`ct.source == s.source` 且非空 `ct.acp_session_id == s.session_id` 或非空 `ct.session_ref == s.session_id`。
  - 先把可见与隐藏候选放在一起配对（同一 native 命中多条 thread 时取 `updated_at` 最新、再 `id` 字典序稳定者），配对项 `hidden = thread_hidden || native_hidden`；因此旧库单边隐藏也不会在另一边“复活”。
  - 标题优先级：thread 标题经注入前缀清洗后非空 → 清洗后的 native 标题（store 已应用 `title_override`）→ workdir 目录基名 → `"未命名会话"`由前端 `t` 兜底（后端空串也可，统一在 helper 返空让前端翻译）。重命名原子写两侧。
  - 排序 `pinned DESC, updated_at DESC, key ASC`（时间字符串只作排序键，不作消息内顺序）。
- Store 原子写：
  - `set_conversation_hidden(&self, thread_id: Option<&str>, native_key: Option<(&str, &str)>, hidden: bool) -> Result<(), rusqlite::Error>`（一个 transaction 更新 `chat_threads.hidden` 并 upsert `session_overlays.hidden`，保留 `title_override/group_id`）。
  - `rename_conversation(&self, thread_id: Option<&str>, native_key: Option<(&str, &str)>, title: &str, now: &str) -> Result<(), rusqlite::Error>`（同步写 `chat_threads.title` 与 `session_overlays.title_override`）。
- HTTP（新文件 `server/conversations_api.rs`）：
  - `GET /api/conversations` → `{ items: ConversationSummary[], total, has_more }`。查询参数：`project`（`"none"` 指未归属收件箱；具体 root 按精确派生 `project_root` 匹配，避免把 worktree 子项全吞进主仓）、`origin=all|app|native`（默认 all）、`hidden=true|false`（默认 false）、`source`（单个来源，兼容现有时间线筛选）与 `sources`（逗号分隔多来源）、`workdir`（精确或子目录边界匹配，供项目目录筛选）、`group`（兼容现有分组筛选：`none` 或 group_id，匹配摘要 `group_id`）、`query`、`since`、`until`、`attention=true`（批次 3 生效）、`limit`、`offset`。`project_root` 是派生值，配对/过滤后内存分页，**文档与代码注释如实写“减少传输与 DOM，不宣称 SQL 分页”**。
  - `POST /api/conversations/hide { key, hidden }`、POST `/api/conversations/rename { key, title }`：由 service 按 key 找到合并项，把它的 `thread_id` 与关联 native `(source, session_id)` 一起传给原子 Store 方法；找不到 409（沿用 `thread_not_found`/`session_not_found` 映射规则，新增稳定 code `conversation_not_found` 需在 `error_code_for` 映射）。

左栏对话切换补充（批次 1 同步落地）：在搜索框与项目树之间设 `#context-thread-section`，仅在 thread 模式且无左栏搜索词时显示「当前项目对话」（向 `/api/conversations` 请求当前 `project_root` 的 `origin=app&limit=6`），行存规范化 Map 的 key 并复用 `selectThread`，让用户进入对话后无需先返回项目即可一键切换最近对话；项目树与置顶区位置不动。

### 5.2 因果时间线（批次 2）

`chat_messages` 幂等增列与索引：
- `timeline_seq INTEGER`（NULL = 已落库但尚未进入模型输入/可见历史；只有这一类行对 `thread_messages` 不可见）、`turn_id TEXT`（普通回合取 `Turn.task_id`，回合外段取 `post_turn:<id>` 或旧数据 NULL）、`segment_closed INTEGER NOT NULL DEFAULT 1`（显式标记段已闭合，前端绝不拿 `duration_ms IS NULL` 猜直播）。
- 迁移回填：`UPDATE chat_messages SET timeline_seq = id WHERE timeline_seq IS NULL`、`segment_closed = 1`（启动迁移时无直播流，全部视为历史段）；部分唯一索引 `CREATE UNIQUE INDEX IF NOT EXISTS idx_chat_messages_timeline ON chat_messages(thread_id, timeline_seq) WHERE timeline_seq IS NOT NULL`。
- 分配器：在**同一个 SQLite transaction** 内取全表 `COALESCE(MAX(timeline_seq),0)+1` 分配（全局单调，线程内自然也严格递增；允许有间隙，绝不允许复用/回退）。

Store 方法签名：
- `append_chat_message` **签名不变**，内部改为立即分配 `timeline_seq`、`segment_closed=1`（普通用户提问与既有调用方自动落位）。禁止用它创建排队插话占位行。
- 排队插话占位：`append_steer_message(&self, thread_id: &str, text: &str, created_at: &str, attachments: Option<&Value>) -> Result<i64, rusqlite::Error>`，插 `role='user'`、`timeline_seq=NULL`。
- 段创建：`append_segment_message(&self, thread_id: &str, turn_id: &str, text: &str, created_at: &str, thinking: &str, blocks: Option<&Value>, closed: bool) -> Result<(i64, i64), rusqlite::Error>`（参数顺序严格为 `thread_id, turn_id, text, created_at, thinking, blocks, closed`，`role` 固定写 `"assistant"`，返回 `(message_id, timeline_seq)`）。本计划内所有分段行（含回合外补写段）都是 assistant 角色。
- 单行幂等放置：`place_message_in_timeline(&self, message_id: i64) -> Result<(i64, bool), rusqlite::Error>`：在 transaction 内若该行 `timeline_seq` 已非 NULL 原样返回 `(seq, false)`；若为 NULL 分配下一个全局单调 seq 并写入，返回 `(seq, true)`。批次 2 的无活跃回合插话与批次 3 未读逻辑都用它。
- 批量幂等放置本地队列插话：`place_messages_in_timeline(&self, message_ids: &[i64]) -> Result<(), rusqlite::Error>`：一个 transaction 内按数组顺序给 `timeline_seq IS NULL` 的行分配下一个全局 seq，已放置的行原样跳过。在 `begin_turn` 写完普通 `record_user` 用户行之后、compaction 统计与 marker 写入**之前**调用（初始 steer ids 通过 `start_turn_with_options` 私有 internal 参数 → `begin_turn` 私有参数传入，`dispatch_queued_items` 传 items 的 `message_id` 列表）。
- 初始 assistant 段同步预建：在 `begin_turn` 完成用户行/插话放置/compaction marker/标题命名后，先 `let turn = Turn::new()`（拿到 `turn.task_id` 作为 turn_id），在**把 turn 放进 `self.turns` 注册表与 `tokio::spawn` 之前**调 `append_segment_message` 插入首个 assistant 段空行（`segment_closed=0`），把 `(row_id, timeline_seq)` 写进 Turn 的 `persist_state` 后再注册与 spawn。全链路同步无 `.await`，不会插入“先于 steer 的段行”或重复首行。
- 原生插话消费时放置并关闭当前段：`place_steer_and_close_segment(&self, steer_message_id: i64, open_segment_id: Option<i64>) -> Result<Option<i64>, rusqlite::Error>`：若 steer 行 `timeline_seq` 已非 NULL（重复消费回调/重试）返回 `Ok(None)` 且不关闭段；否则分配 steer seq、在同一事务把 `open_segment_id` 的 `segment_closed` 置 1，返回 `Ok(Some(steer_seq))`。
- 段终写：`finalize_chat_segment(&self, message_id: i64, text: &str, thinking: &str, blocks: Option<&Value>, duration_ms: i64, closed: bool)`：更新内容与耗时/闭合标记，**不改写 `created_at`**（显示时间不再被改去干扰排序；段显示时间用段开始时刻，整回合完成时刻放在回合末尾元信息）。保留旧 `finalize_chat_message` 供未迁移测试/调用兼容，Turn 与 PostTurn 改用新函数。
- `thread_messages` 改查 `WHERE thread_id=? AND timeline_seq IS NOT NULL AND (role <> 'assistant' OR TRIM(COALESCE(text,'')) <> '' OR (blocks_json IS NOT NULL AND TRIM(blocks_json) NOT IN ('','[]')) OR TRIM(COALESCE(thinking,'')) <> '') ORDER BY timeline_seq ASC LIMIT ?`——因此**已预建但尚无内容的空 assistant 行不会闪空气泡**，一旦写入首个非空块/正文立即按预留 seq 出现在正确位置；排队未下发的 `timeline_seq IS NULL` 行同样不可见。新增 `max_timeline_seq(&self, thread_id: &str) -> Result<i64, rusqlite::Error>` 与未读查询 `has_unread_assistant_text(&self, thread_id: &str, after_seq: i64) -> Result<bool, rusqlite::Error>`（判据 `role='assistant' AND TRIM(COALESCE(text,'')) <> '' AND timeline_seq > after_seq`，空预建段不制造未读）。

Turn 持久化模型与并发纪律：
- `turn_id` 直接使用 `Turn.task_id`（不新增重复的 turn id 字段）；新增 `persist_state: Mutex<PersistSegmentState { row_id: Option<i64>, last_sig: (usize, usize, usize) }>`，替代单独分散易漂移的 persisted_row/persist_sig 用法（`reset_persist_row` 重试时先闭合当前段、清空段缓冲再让下一段另起新行）。
- **段缓冲语义**：`Turn.blocks / assistant_text / thought_text` 只存**当前未闭合段**的内容，不再跨段累积；新增 `segment_gate: Mutex<()>`，所有 `record_block`、checkpoint flush、steer roll 都先拿 `segment_gate` 再读写缓冲与 persist_state（严格固定锁顺序 `segment_gate -> blocks/thought_text/assistant_text/persist_state`，永不反向、不跨 `.await` 持锁）。
- `emit` 当前行为保持给正文/工具块（内部走受 gate 保护的 `record_block`）；新增 `pub fn emit_live_only(&self, event: Value)`：只把 event 推入 `events` 并 notify，**绝不调用 `record_block`**。
- 切分方法 `Turn::place_steer_and_roll_segment(&self, store: &Store, thread_id: &str, steer_message_id: i64) -> bool`：拿 `segment_gate` → 先 flush 当前段缓冲到当前 `row_id` → 调 `place_steer_and_close_segment` → 若返回 `Some`：清空 `blocks/assistant_text/thought_text` 与 sig、置 `row_id=None`（旧块已从缓冲清走，下一块绝不与前段 text 合并），并在持锁状态下用内部不重复加锁的 push-events 函数推一个 `{ type: "segment_boundary", message: <含新 timeline_seq 的 steer ChatMessage> }` SSE 事件（从 DB 读出该消息保证字段完整）→ 释放锁。返回是否真正切了段。失败/重复消费返回 false 且绝不清缓冲。
- 回合启动：`start_turn_with_options` 保留原公开签名并委托给私有 `start_turn_with_options_internal(..., initial_steer_ids: &[i64])`（原函数体移入 internal），再把 ids 传给私有 `begin_turn` 新增的最后参数 `initial_steer_ids: &[i64]`（`begin_turn` 全仓仅一个内部调用点）。本地 `dispatch_queued_items` 调 internal 并传 items 的 `message_id` 列表；`begin_turn` 按上述顺序先放插话 seq、再预建首段行写入 Turn `persist_state`、再注册/spawn。这样若启动在事务/DB 写入前失败，插话仍保持 `timeline_seq=NULL` 的纯队列态；一旦进入 `begin_turn` 已放置且随后 DB 失败属罕见故障，不再做“改回 NULL”的逆向覆盖，而是由 `steer_state` 如实显示状态。正常校验/并发重入失败均发生在放置之前，不会提前落位。
- 原生插话挂钩：`mark_steer_consumed` 在确认从队列移除并写 `consumed` 状态后，查 `item.message_id`：有 active turn 调 `turn.place_steer_and_roll_segment`；无 active turn 调 `store.place_message_in_timeline`（原子放置单行方法，幂等返回 `(seq, newly_placed)`）。这样 CodeBuddy 回执、并发 prompt RPC 完成全部在统一真实消费点落位。
- SSE block 事件携带段标识且保证 DB 可查到：`Turn` 增加 `store_ref: OnceLock<Arc<Store>>`（`begin_turn` 在 spawn 前 `set(self.store.clone())`，既有无 store 的纯单测可用 `attach_store` 或直接测无 SSE 持久路径）。`Turn::emit` 对 `text/thought/tool/system` 类在持有 `segment_gate` 下先 `record_block` → 若当前 `persist_state.row_id` 为 None 立即用当前段缓冲调 `append_segment_message(..., closed=false)` 建行（或已有行则按 checkpoint 条件更新，保证新块已持久）→ 取到 `(segment_message_id, timeline_seq)` 后给推入 SSE 的 event JSON 附这两个字段再入 `events` 队列并 notify。**先落库、后推 SSE**，客户端收到事件后立刻重拉 `/api/chat/thread` 也必然能读到同一行并按预留 seq 落位。`done`/`error`/`segment_boundary`/`session_state` 不当作普通段内容走这条块分支。

前端流缓冲与渲染契约：
- `chatState.streams[threadId]` 增加 `segmentOrder: string[]` 与 `segments: Record<string, Array>`（key 为 segment messageId）；事件按 `segment_message_id` 放入对应桶（无字段的旧测试事件回落 `"legacy-live"` 桶），`appendStreamBlock` 继续只改对应桶。
- 消息流**只按 `/api/chat/thread` 返回的 `messages` 数组顺序**渲染（删除 `compareMessageTime`/`isLiveCheckpoint` 排序与 `pendingSteerMessageIds` 过滤；未放置插话后端已不返回）。`underlay` 固定最前。
- 渲染器把持久化行做成 `[data-message-id="<id>"][data-timeline-seq="<seq>"]` 节点；对每个直播桶：若该 `messageId` 的持久节点已在 DOM，就地用桶内容增量 patch 该节点（不新建第二气泡）；若还没有持久节点（checkpoint 未返回），按 `segmentOrder` 顺序 append 到消息流末尾（这些 seq 一定比已见段大）。切线程/重拉历史只 patch 或补缺，从不按时间戳重排。
- `segment_boundary` SSE 事件：把事件里的 `message` 按 `timeline_seq` 顺序直接插入当前 DOM（若 `data-message-id` 已存在则不重复插），同时从桶映射中准备后续新段；不打断已有段文字选区。

### 5.3 插话交付与主按钮（批次 2）

- 后端对外暴露 `steer_mode`：由 Rust `ChatManager::steer_delivery_mode(source) -> &'static str` 单一返回 `"native_steer" | "concurrent_prompt" | "queue_turn"`（映射与 `send_steer` 分支完全一致），在线程详情响应顶层 `steer_mode` 与 `/api/chat/capabilities` 每项上透出。前端**不另写一份 agent source 映射**。
- 纯函数 `composerPresentation(active: boolean, steerMode: string)` → `{ sendLabelKey, hintKey, primaryAction }`：
  - 空闲：`chat.send`（发送）。
  - 运行中 `native_steer`：按钮文案「立即插话」、持久提示「发送后立即交给当前回合的 Agent」。
  - 运行中 `concurrent_prompt`：按钮文案「并行发送」、提示「将作为并行消息交给 Agent（部分 Agent 会在本轮后执行）」——因为 MiniMax/Codex 内部可能下一轮执行，提示诚实说“由 Agent 调度”更准：统一用「发给当前 Agent（由其协议通道接收）」，短标签按钮「发送插话」用于 native_steer/concurrent 两者，避免按钮文字过长；具体差异放 hint 中：`native_steer` 提示「立即插入当前回合」，`concurrent_prompt` 提示「通过并发通道发送，到达时机由 Agent 调度」，`queue_turn` 按钮「排队发送」、提示「本地排队，当前回合结束后自动发送」。
- `syncComposerState` 中 `#chat-send` 永不为隐藏（`sendBtn.hidden = false`），`#chat-stop` 仅 stream 活跃显示且为次级描边样式；`sendPrompt` 分流逻辑保留（有 stream 走 `sendSteerPrompt`），回车（IME 防误发规则不动）与点击同一入口。
- 投递状态条（沿用 `#steer-queue` 容器，视觉改为紧凑「投递状态」区）：显示 `queued`（排队中，queue_turn 可撤回）与 `sending`（下发中/等待 Agent 确认，不可撤回）项；一旦 `consumed/dispatched` 从内存队列移除，后端消息已带 `timeline_seq` 进历史，不再两处显示。`sending` 不提前塞进聊天历史。

### 5.4 未读、待处理、分叉与信任（批次 3）

- `chat_threads` 增 `last_read_timeline_seq INTEGER NOT NULL DEFAULT 0` 与 `last_turn_outcome TEXT`；`ChatThread` 模型与 `THREAD_COLUMNS` 同步加字段（所有 Rust 结构体字面量构造点编译器会指出，含测试）。
- `POST /api/chat/threads/read { thread_id, up_to_seq? }`：`up_to_seq` 缺省时取该 thread `max_timeline_seq()`，更新 `last_read_timeline_seq = MAX(last_read_timeline_seq, up_to_seq)`（只增不减，防乱序请求倒退）并返回 `{ last_read_timeline_seq, unread }`。
- 回合结局写入：`start_turn_internal` 写 `"running"`；统一包装 `ChatManager::finish_tracked_turn(&self, thread_id: &str, turn: &TurnHandle, outcome: &str)`（内部先写 `last_turn_outcome` 再 `turn.finish()`），替换 `manager.rs` 内普通完成、取消、错误 `settle_turn` 后所有 `turn.finish()` 调用点（错误路径传 `"failed"`、cancel 传 `"cancelled"`、正常 `"completed"`）。`Turn::is_cancelled()` 已有可用。
- 注意力的计算在 `conversations.rs`：`unread = thread_id.is_some() && store.has_unread_assistant_text(tid, last_read_timeline_seq)`；`attention_reasons`：`approvals_pending>0 → "approval"`；`unread → "unread"`；`unread && last_turn_outcome=="failed" → "failed"`（展开排序时 `"approval"` > `"failed"` > `"unread"`，主待处理只含前三类；`is_running` 仅作次级「仍在后台运行」区依据，不让正常长跑挤满待处理主列表）。
- 标记已读时机：`selectThread` 完成并渲染后用已加载最大 `timeline_seq` 调 read 接口并本地清除该 thread 的 unread/attention；SSE 文本到达时**只有**当前正打开该 thread 且 `document.visibilityState === "visible"` 才用该事件携带的 `timeline_seq` 调 read；后台线程、隐藏窗口绝不自动清未读。
- Fork：前端纯请求封装 `forkConversationThread(threadId, targetSource, workdir)` 调既有 `POST /api/chat/handoff`，body 精确为 `{ source_session: "__thread__:" + threadId, target_source: targetSource, workdir, polish: false }`。把现有 `createHandoff` 成功后的公共流程（toast、`switchView("chat")`、load threads/projects、设置 `chatState.streams`、selectThread、接 `consumeTaskStream`）抽成 `adoptStartedThreadResult(result, toastKey)` 供交接与分叉共用，不复制直播逻辑。入口：对话菜单「用当前 Agent 分叉」，跨 Agent 仍用既有「交接给其他 Agent」。
- 一级 IA：顶栏 `#view-tabs` 内三个按钮顺序为 `[工作台 data-view=chat, 足迹 data-view=timeline, 待处理 data-view=attention]`；「技能」按钮移出 tablist，放进 `#settings-dialog` 顶部一个明显的「技能管理」入口按钮（点击关闭 dialog 后 `switchView("skills")`）。`#view-skills` 头部加「返回工作台」按钮（回到进入 skills 前的最后一个主视图，记忆在 `chatState.lastMainView`）。新增 `<main id="view-attention" class="attention-area" hidden>`。`switchView` 白名单改 `["chat","timeline","skills","attention"]`，同步 `.view-tab` active（skills 激活时三个 tab 都不亮是正常降级，避免伪装选中）、`<main>` hidden、skip-link。`view.chat` 中文值改「工作台」（en `"Workspace"`），`view.timeline` 改「足迹」（en `"Footprint"`，或保留 Timeline 英文一致性，英文用 `"History"` 更易懂，定 `"History"`）。
- `#view-attention` 数据来自 `GET /api/conversations?attention=true`：默认上半「需要处理」列表按 attention 优先级显示待审批/失败未读/未读新回复，右上显示计数并同步 `#attention-tab-badge`；下半 `<details class="attention-running">` 默认折叠显示 `is_running` 项。点击行 `thread_id` 非空 → `switchView("chat")` + `selectThread(thread_id)`（标记已读由 selectThread 负责）；有 `approvals_pending` 的行点击后在对话 composer 上方审批卡处理（复用现有审批卡，不另造一套审批逻辑）。
- 目录信任（后端权威）：
  - `settings.json` 白名单新增 `trusted_dirs: Vec<String>`（规范化为绝对路径、去尾分隔符、去重、上限 200 条、每条 ≤1000 字符；`/api/settings` PUT 支持整表替换以撤销）。Rust helper `trusted_root_for(data_dir, workdir, allow_parent=false) -> Option<String>`：用 `Path` 组件边界匹配（不是字符串 `starts_with`，防 `/foo/bar2` 匹配 `/foo/bar`）；保存的项为精确目录时默认只信任**该目录本身**还是子目录？
    **决策定死**：项目根信任应覆盖该项目子目录（否则项目内子目录工作目录要反复问），所以匹配规则为 `workdir == trusted || workdir` 在 `trusted` 路径组件内；区别是**是否自动把用户刚确认的目录的父目录加入信任表**——默认绝不把父目录写入 `trusted_dirs`，只有用户在弹窗显式勾选「同时信任父目录 `<parent>`」才把父目录写进列表。`trusted_dirs` 里已明确保存的根覆盖其子目录是预期继承，设置页完整可见且可撤销。
  - 统一后端门禁函数 `ensure_workdir_trusted(state: &SharedState, workdir: &str, trust_dir: bool, trust_parent: bool) -> Result<(), Response>`：已信任直接 Ok；未信任且 `trust_dir != true` 返回 **409** JSON `{ error: "directory_untrusted", code: "directory_untrusted", workdir, parent }`（映射 `error_code_for`）；未信任且 `trust_dir == true` 时**先把所选精确根（若 `trust_parent=true` 则父根）原子写进 settings 再返回 Ok**。
  - 覆盖入口必须全部走门禁：`chat_new`（在 `chat.create_thread` 与 `auto_init_memory_for_workdir` **之前**）、`chat_handoff` 与 `chat_overlay`（在 `create_handoff_thread` 自动开工与 `auto_init_memory_for_workdir` **之前**——先解析目标 workdir：handoff 若未传 workdir 需先从源 thread/session 查出真实 workdir 再过门禁，不能拿 None 漏过）。已有线程继续发消息（`chat_send`/`chat_steer`）不重复询问，因为创建时已授权，撤销信任后对新启动的回合是否拦截：安全语义应**撤销后对新回合 `chat_send` 也生效**；为避免回合中途路径问题复杂化，本期门禁覆盖所有新建/交接/视图自动开工入口 + `chat_send`（`chat_send` 若撤销后 409 由前端同样弹一次信任确认后带 `trust_dir` 重试），`chat_steer` 属于已在跑会话不打断。
  - 前端删除 `trustedDirs()`/`isTrustedDir` 的 localStorage 权威逻辑；`createThread` 直接调 `/api/chat/new`，捕获 `code === "directory_untrusted"` 后弹确认（显示完整目录 + 未勾选父目录复选框），确认后带 `{ trust_dir: true, trust_parent }` 重试一次，取消则安静返回 `null`。设置弹窗新增「已信任目录」列表，每行路径 +「撤销」按钮（PUT 去掉该项后的完整数组）。旧 localStorage 键不自动迁移（防止把旧的宽泛父前缀悄悄导入安全库），首次再确认一次即可。

### 5.5 协议状态、动效与渐进披露（批次 4）

- `report_protocol_state`：保留 `state_signature` 去重与 `logging::info!`，把回合内分支改为 `turn.emit_live_only(json!({"type":"session_state", ...}))`；无活跃 turn 时**不再调** `record_state_fact` / 写 post-turn blocks，只更新签名与 `live_thread_states`（或直接由 `/api/chat/activity` 每次读 `client.session_state()` 快照透出，推荐后者：后端不维护第二份实时状态，`post_turn_status` 已有 `session_state` 快照机制可复用），签名标记已见并打日志。前端 `handleChatEvent` 新增 `"session_state"` 分支只更新运行状态条/后台 meta，不 append `.chat-system-note`；activity 轮询也用同一渲染函数。`stream_stall` 进程退出的唯一告警与压缩点仍保留在消息流。旧库已有 system 块不删除。
- Running 安静时长：`/api/chat/activity` 的活动回合状态增加 `active_quiet_secs`（从 `last_content_tick` 计算，无活跃回合不返回或 null），前端常驻「运行中 m:ss」条在 `active_quiet_secs >= 120` 时追加 `· 已 {m} 分钟无新输出`（1 分钟内秒数不必跳，按整分钟向下取整），永不写进 `chat_messages`。
- 动效：`styles.css` 把 `[data-running="1"]` 光带渐变收敛为 `var(--forest)` 与 `var(--rust)` 的双色柔和过渡；`html[data-motion-style="vivid"]` 选择器恢复原彩虹渐变。`localStorage["session-trail.motion-style"]` 默认 `"calm"`，首帧设置仍在**外链 `app.js` 初始化**里做（为避免 FOUC 不动 CSP 白名单内的首帧内联脚本，所以接受首帧 calm 默认不闪彩虹）；设置弹窗提供「简洁 / 活力」两档并立即写属性与 localStorage。
- 树形恢复 chevron：`makeProjectSidebarItem` 行内改固定三列网格（`.project-tree-grid`）：第 1 列 `<button class="project-chevron" aria-expanded="...">`（仅可展开 Worktree 时有功能，不可展开渲染同宽占位 span 保持对齐），第 2 列 `<span class="project-mark">` 纯展示 folder 图标（不再是 button，点击行任何非菜单位置都进项目），第 3 列 `.thread-body` 标题/徽标；右侧仍放 `⋯` 菜单按钮（行网格加第 4 个 auto 列或 side 独立 flex）。CSS 子树缩进断言子 git 图标左缘 ≥ 父 folder 图标右缘 + 8px。
- 菜单与 Hero：沿用前一版计划的同源 `projectMenuEntries`、`worktreeMenuEntries`、`threadSidebarMenuEntries`、`historySessionMenuEntries`（不过历史行现在在统一会话列表里，所以菜单统一由 `conversationMenuEntries(item, context)` 输出，见下）与 `makeRowMenuButton`：
  - 批次 4 在统一会话列表落地后只需一个 `conversationMenuEntries(item, { threadTitleEl, row, root })`：若 `item.thread_id` 有则包含重命名、置顶（如有）、分叉、交接、隐藏/归档、导出（thread_id 有才可用）、删除应用内记录（确认后原 delete API + `hide_native:true`）；若 `native_session_id` 有则追加查看原生详情/重命名覆盖/隐藏（均走统一 rename/hide API，不各写一套状态）；危险/隐藏项放分隔末端，菜单项 label 严格区分「隐藏（可恢复）」与「删除应用内记录」。旧的项目菜单 `projectMenuEntries` 只管项目根，不再塞会话动作。
  - 工作台项目行可见按钮收进 `⋯`，Hero 主区只留「在此项目新建对话」「新建 Worktree」「更多操作」，`默认 Agent` 移次级统计/配置行；项目软移除 i18n `project.delete_project` 改「移除项目 / Remove from list」。由于统一会话列表在批次 1 已先行，**把会话行的 `⋯` 同源菜单与隐藏动作在批次 1 直接做对**（批次 1 就引入 `conversationMenuEntries` 与 `makeRowMenuButton`），批次 4 不再返工这块，只补 Hero/项目根菜单与 chevron。后文子计划严格按此顺序：`makeRowMenuButton`、`conversationMenuEntries` 在批次 1 定义并供批次 4 复用。
- Dock：默认四个可见 tab——`work`（当前工作）、`subagents`（子会话）、`usage`（用量）、`activity`（后台）。旧 localStorage 中保存的 `todos` 或 `plan` 在读取时迁移为 `"work"`（白名单校验一次，兼容用户原有存储）。`work` 面板分上下两个清晰小节：上半「Agent 执行计划」（复用计划卡片渲染，无计划时一行诚实空态），下半「项目任务（TASKS.md）」（来源副标题 + 计数 + 未完成任务 + 默认关闭的「已完成（N）」details）。项目任务仍只读，编辑去项目「记忆与任务」。计划与项目任务在后端与标题上明确标源，不用户猜。
- 字体设置收敛为两路：`界面字体` 同时写 `--font-ui` 与 `--font-body`，`代码/等宽字体` 同时写 `--font-code` 与 `--font-mono`，保留五档字号；旧 localStorage 中四个独立键读取时迁移合并（优先非默认值或 body/code 主值），刷新持久一致。

## 6. 批次划分与依赖

| 批次 | 子计划文件 | 独立可交付价值 | 前置依赖 |
|---|---|---|---|
| 0 基础视觉与窄屏壳层 | `docs/superpowers/plans/2027-01-01-ui-ux-batch0-foundation.md` | CSS 自引用/对比度/暗色过程卡修复，a11y 基础，900px 抽屉布局（不动业务数据模型） | 无 |
| 1 统一会话读模型 | `...-batch1-unified-conversations.md`（同目录完整名见总路线图） | `/api/conversations` + 原子隐藏/改名；项目「会话」单列表与足迹共用；仓外 Worktree 默认；会话行同源菜单先做好 | 批次 0（CSS 令牌/抽屉） |
| 2 因果时间线与插话 | `...-batch2-causal-steer-timeline.md` | `timeline_seq`、段持久化与原子切分、SSE 段标识、按 seq 渲染不漂移、主发送按钮与交付提示 | 批次 1（会话列表直接打开 thread，不再依赖旧分页重复逻辑） |
| 3 监督队列、一级 IA 与安全信任 | `...-batch3-attention-ia-trust.md` | 持久化未读与回合结局、「待处理」一级页、fork、技能移到设置、后端权威目录信任与撤销 | 批次 1（统一读模型提供 attention 数据源）+ 批次 2（未读比较用 `timeline_seq`） |
| 4 状态叙事分家与质感收口 | `...-batch4-experience-polish.md` | `emit_live_only` 让协议态不进聊天流、Running 安静事实、品牌色默认动效、chevron 恢复、Hero/菜单/Dock/字体/技能矩阵收口与全量验收 | 批次 1–3（在统一会话与新 IA 上收口，不返工） |

每个批次子计划本身独立执行「先红测试 → 最小实现 → 转绿 → 每 Task commit」，批次结束跑跨任务综合回归并向用户展示截图。完整依赖顺序严格为 **0 → 1 → 2 → 3 → 4**，不并行改同一个 `app.js` / `manager.rs` / `store.rs`。
