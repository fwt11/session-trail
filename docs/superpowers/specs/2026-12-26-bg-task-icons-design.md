# 后台运行紧凑图标与任务详情弹窗设计（2026-12-26）

## 意图与为什么

现状：主回合 `end_turn` 后若 Kimi 仍在发后台 `session/update`，界面只显示一张大卡片（标题 + 多行正文预览 + 拼接的「未收束工具」文字 + 时间按钮），且 `tools` 未过滤终态状态。结果是用户看到 `完成于 HH:MM` 以为任务已经结束，或把静态大卡片误认为进展；同时 Kimi detached 工具不给终态，不能盲目承诺「一定正在执行」。

## 目标

- 有回合外后台活动时，界面出现**明显、动态的运行中标志**（旋转动画，不是静态圆点）。
- 后台工具/任务**不占大空间**：每个未收束工具一个紧凑动态小图标，并排放在一条状态栏里。
- 点击某个工具图标，打开**居中独立详情弹窗**，查看该工具的执行命令/参数、状态、最近更新时间和最新输出片段，弹窗打开期间随现有 4 秒轮询自动刷新。
- 诚实呈现新鲜度：60 秒内有新更新显示「最近活动 HH:MM」并正常旋转；超过 60 秒无更新则动画放缓并显示「静默 X 分钟」，避免「活早干完了还在飞快转」的观感。

## 非目标

- 不改变 ACP 回合状态机与 600 秒静默收束窗口（避免违背 0.2.15 现场实证结论）。
- 不做「单独终止某个后台子任务」按钮（ACP 无统一单任务终止接口，防止误杀整个会话）。
- 不动消息流里原有的「思考 / 工具过程」折叠条（用户确认改的是输入框上方回合外横幅区）。

## 方案对比

1. **选中方案：紧凑单行状态栏 + 每工具动态图标 + 居中 `<dialog>` 详情弹窗**
   - 替换 `index.html` 的 `#chat-background` 内部渲染；复用现有 `<dialog>` `.showModal()` 弹窗模式与 `--ok` / `--card` / `--muted` 主题令牌（兼容暗色）。
2. 备选（未选）：图标栏下方就地展开窄面板——长输出阅读体验差；侧边抽屉——遮挡右侧消息区。
3. 备选（未选）：保留大卡片只加旋转动画——不满足「不占这么大空间」的明确要求。

## 具体实现口径

### 后端（Rust `desktop/src-tauri/src/chat/manager.rs`，TDD）

- `PostTurnActivity::record` 处理 `tool_call` / `tool_call_update` 时，为 `tools` 条目补充并原地更新：
  - `command`：优先 `rawInput.command` 非空字符串；否则取 `approval_detail(update)` 的 `texts` 首项（空值更新不覆盖已有非空 `command`）。
  - `output`：从 `update.content` 各文本块（`item.content.text` / `item.text`）或 `rawOutput` 文本拼出最新输出文本，非空时取**尾部最多 2000 字符**写入（滚动式保留最近输出，空更新不覆盖）。
  - `updated_at`：该工具最近一次收到更新的 UTC 时间。
- 新增终态判定：`completed` / `failed` / `cancelled` 视为已收束；`post_turn_summaries` 与 `post_turn_status` 返回的 `tools` **只包含未收束工具**。
- `post_turn_summaries` 与 `post_turn_status` 增加 `quiet_secs`（`last_update.elapsed().as_secs()`），`active` 与 `preview` 语义保持不变；现有 `activity.blocks` 落库逻辑不变。

### 前端（`index.html` / `app.js` / `styles.css` / `i18n.js`）

- 状态栏（仍挂在 `#chat-background`，保持单行紧凑 flex，高约 36px）：
  - 左：CSS 旋转环 spinner + 标签（有工具时「后台仍在运行」，无工具仅有文字时「后台仍在活动」）+ 新鲜度文字（`quiet_secs < 60` 显示「最近活动 HH:MM」；否则加 `.is-quiet` 类并显示「已静默 X 分钟」）。
  - 中：每个未收束工具渲染一个 `<button class="bg-task-icon" data-tool-id="...">`（约 28px 圆角小按钮，外圈旋转小环 + 内部类型符号，终端/execute 用 `>_`，其它用类型首字母/简短符号；悬停 `title` 显示剥掉 `Running:` / `Starting background:` 前缀的干净短标题）。有新增或工具消失时按 `data-tool-id` 复用节点更新，避免轮询每 4 秒重插按钮导致悬停/点击抖动。
  - 右：若 `preview` 非空且无工具时显示单行省略预览；保留一个轻量「查看进展」小按钮（点击 `selectThread(activeThreadId)` 拉取落库消息）。
- 详情弹窗：新增静态 `<dialog id="task-detail-dialog">`（结构仿照 `confirm-dialog`）：
  - 标题「后台任务详情」+ 状态徽标（运行中 / completed / failed 等映射文案）+ 关闭按钮（支持 Esc / 点关闭）。
  - 「命令 / 参数」区（等宽 `<pre>`，优先 `command`，并附 `detail` 中不重复的依据文本/`raw_input`）与「最新输出」区（`<pre>` 展示 `output` 尾部文本，若为空回落当前线程 `preview`），无对应内容时显示「（暂无）」。
  - 底部：最近更新时间 + 当前新鲜度提示 + 「查看对话全部消息」按钮（关闭弹窗并 `selectThread(activeThreadId)`）。
  - 前端在 `chatState.taskToolCache`（按 `threadId:toolId` 存最近一次见到的工具快照）缓存工具详情：弹窗开着时若该工具刚转为完成并从 `activity.tools` 消失，弹窗就地显示缓存详情并把徽标改为「已收束」，不会闪没。
  - 每次 `renderBackgroundNotice()`（4 秒轮询触发）若详情弹窗处于 `open` 状态则原地刷新弹窗内容；输出 `<pre>` 仅当内容变化时更新文本，保留滚动位置（贴底时自动跟到底部）。
- `i18n.js` 中英文同步补齐新键（键数对齐检查 + 浏览器英文界面无裸键名验证）。

## 验证计划

- 后端 TDD：先写单测/集成测试验证终态工具不进入 `tools`、`command`/`output`/`updated_at` 正确填充且不被空更新清空、`quiet_secs` 存在，旧实现下转红，实现后转绿；全量 `cargo test` 与 `parity_check.sh` 回归。
- 隔离无头实例 + 假 ACP（回合结束后发 2 个带 `rawInput.command` 与输出的后台工具，随后第 2 个再发 `completed` 更新）+ 真实 Chromium Playwright：
  - 状态栏紧凑（高度显著小于原卡片）、显示旋转标志、出现 2 个工具图标；
  - 点击第 1 个图标弹出详情弹窗，只显示该工具的命令与输出，且随轮询刷新出新输出；
  - 第 2 个工具转 `completed` 后从图标栏消失（弹窗若开着就地显示已收束）；关闭弹窗正常；英文界面标签正确、零 pageerror；明暗主题截图核对。

## 补充：真子 Agent（subagent）的区分与展示（2026-12-26 同日追加，本地 0.2.26）

真机 `kimi acp` 探针（前台/后台子 agent）+ Claude `claude-agent-acp` `tools.js` 源码取证：
- 一个子 agent 只对应一个 ACP 工具条目，不会把内部 Bash/Read 拆成多个图标。
- Kimi `Agent` 工具 `kind="other"`，标题依次为 `Agent` → `Launching (background )<type> agent: <desc>`，`rawInput={subagent_type,description,prompt,run_in_background}`；参数流式阶段 `content` 推的是半截 JSON 参数串。Claude `Agent`/`Task` 的 `kind="think"`，`content` 是 prompt 回显。
- 前台子 agent 在主回合内完成并收到 `status="completed"`；后台子 agent 立即返回 `task_id` 并 `end_turn`，该 ACP 工具状态永远停在 `in_progress`——子 agent 跑完后 Kimi 不补发 `completed`，而是新开内部回合发汇报文本（`agent_message_chunk`）。

落地口径（用户授权按推荐默认值实施，不再追问）：
1. 后端 `PostTurnActivity` 识别子 agent（`subagent_type` 非空 / `Launching … agent:` 标题 / `title=Agent|Task` 或 `kind=think` 带 prompt / 首帧 `Agent`+`other|think`），在工具条目上持久输出 `is_subagent`、`subagent_type`、`description`、`prompt`、`run_in_background`；子 agent 的 `command` 恒空，非终态 `content` 与 `rawInput` 参数流绝不写入 `output`；终态输出优先取 `rawOutput` 并抽取 `[summary]…（到 resume_hint 前）` 干净摘要。
2. 前端子 agent 图标用 `✦` 与专属强调色（`--subagent-accent`，暗色覆写）区分终端 `>_`，不再显示 `kind` 首字母 `o`/`t`；悬停显示 `subagent_type · description`。
3. 子 agent 详情弹窗标题「子 Agent 任务详情」，展示 `类型 · 前台/后台子 Agent`、如实提示「ACP 未回传结束状态（下方若有汇报可能已完成，也不排除仍在后台动作）」、提示词区（Prompt 原文，不再展示参数 JSON）与「结果摘要 / 最新汇报」区（`tool.output` 为空时回落 `activity.preview`，弹窗打开期间随轮询自动刷新）。普通后台工具展示与行为不变。
4. 生命周期：后台子 agent 图标保留到整体 600s 静默收束（或弹窗关闭后活动收束），不采用「汇报后自动收起」的启发式，避免把仍在跑的子任务误标完成。
