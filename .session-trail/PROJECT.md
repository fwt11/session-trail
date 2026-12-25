# 项目状态

- 初始化：2026-11-30 23:30 UTC（由 zcode sess_595ee22 的交接创建）
- 来源会话简报见交接线程附件

> 2026-12-02：记忆目录从 `session-trail/` 更名为隐藏目录 `.session-trail/`（本仓库自身已迁移）；
> 新建项目统一用 `.session-trail/`，旧项目保留 `session-trail/` 时由 `resolve_memory_dir` 兼容读取。

## 当前状态

- 2026-12-25：**Worktree 卡片显示优化与安全移除入口（本地提交，未推送）**——分离 HEAD worktree 标题改「分离 HEAD · 哈希前8位」（英文 `Detached HEAD · …`）并加 `Worktree` 徽标；非主目录行加「删除」按钮，后端 `POST /api/projects/worktree/remove` 白名单校验本仓已注册 worktree、禁删主工作树、跑不带 `--force` 的 `git worktree remove`（失败 409 透传原因保留目录/登记），成功后清理 `projects` 元数据防幽灵卡片。验证：新 e2e 先红（404）后绿、`cargo test` 105/105、i18n 470/470 对齐、隔离真实 Chromium 取消不误删/脏拒绝保留/干净移除删目录留分支/英文标签与截图全部通过、零 JS 报错。未推送远端（`origin/main` 仍是 0.2.22 对应提交，远端 Release 最新仍为 0.2.22）；本机已用本地 deb（版本号本地提为 `0.2.23`，提交 `408b00d`）覆盖安装并通过装机冒烟（隔离实例自报 0.2.23、`/api/projects/worktree/remove` 主目录 400 / 脏目录 409 拒绝保留 / 干净目录 200 移除且留分支、内嵌新前端校验通过），正式库未动。

- 2026-12-25：**0.2.22 发布成功并装机验证（Kimi ACP 漏扫修复 + Worktree 默认 .worktree/）**（tag → `1941e94`）——随版包含提交 `f6fbd64`（Kimi 追加索引墓碑/陈旧行不再阻断全量扫描，ACP 会话正常进「历史足迹」；扫描失败不再伪刷新 `adapter_state.last_scanned_at`）与 `d6dbcd6`（worktree 默认放 `<root>/.worktree/<slug>`、仅放行该前缀并幂等写 `info/exclude` 排除 `/.worktree/`）。远端 CI（104 测试 + parity）与 Release 全绿，双资产挂齐（deb 6.12MB + Windows NSIS 5.34MB，prerelease）；本机 `dpkg` 已装 0.2.22 并通过隔离冒烟（真实 `~/.kimi-code` 只读扫到临时库 `kind=ok`、319 条、0 错误、29/29 ACP 全进；内嵌新 worktree 默认路径与提示）；装机二进制 `update --check` 返回 `{"current":"0.2.22","has_update":false,"latest":"0.2.22"}` 更新链路闭环。

- 2026-12-25：**Worktree 默认放项目内 `.worktree/`（本地提交，未推送）**——弹窗默认路径改 `<root>/.worktree/<slug>`，后端只放行 `.worktree/` 下子路径（其他仓库内子目录仍 400）、自动建父目录并在 `git worktree add` 成功后幂等写 `/.worktree/` 到 `info/exclude`（经 `rev-parse --git-path` 定位，兼容 linked worktree）；`wt_target_hint` 中英文同步更新。验证：新 e2e 先红后绿、`cargo test` 104/104 绿、`parity_check` OK、隔离实例真实 Chromium 弹窗预填/提示/提交创建全流程通过且主仓 `git status` 干净。与上一项 Kimi 扫描修复（`f6fbd64`）一起留在本地未推送，版本号仍为 0.2.21。

- 2026-12-25：**Kimi ACP 会话漏扫修复（本地提交，按用户要求未推送、未升版本）**——根因：`session_index.jsonl` 追加日志里 15 条删除墓碑（无 `sessionDir`）+ 15 条已删目录旧行使 Rust 指纹计算 `fingerprint stat failed` 每次中止，`scanner.rs` 的 `Err` 分支又调 `mark_unchanged` 刷新 `last_scanned_at` 掩盖失败，库里一直停在 285 条旧快照（漏 28/29 ACP 会话、4 个新 mask=2 CLI 会话等共 35 条）。修复：两端适配器按 `sessionId` 取末行去重、跳过 `deleted:true`/空 `sessionDir`/不存在的 `state.json`，Rust 坏 `updatedAt` 单条跳过；两端扫描器失败时不再写 `adapter_state`（内存仍报 `kind=error`，Rust 记 `desktop.log` warn）；`parity_check.sh` 补墓碑/ACP fixture。验证：`cargo test` 103/103 绿（2 个新测试旧实现下先红后绿）、`PARITY OK`、真实索引只读扫到临时库 Rust/Python 均 319 条 0 错误、29/29 ACP 全收（正式库未动，装机运行需发新版才生效）。同日确认 **0.2.20 与 0.2.21 远端 Release 双资产（deb + Windows NSIS）均已上传成功**。
- 2026-12-25：**0.2.20（后台横幅元数据误报修复）与 0.2.21（对话/历史足迹删除入口与找回）**——0.2.20 CI 绿、本机已装 0.2.20 并在真实库副本验证 20 条纯空助手行清零；随后按用户「临时对话和足迹应能删除」需求完成 0.2.21：随后按用户「临时对话和足迹应能删除」需求完成 0.2.21：项目对话行可见 `删除`/`⋯` 按钮（删除时默认同步软隐藏关联原生会话防止在「历史足迹」复活）、历史足迹行可见「删除」（软隐藏可恢复）、底部「已隐藏记录」一键恢复区、头部 `session_count` 与去重口径对齐、运行中删除先等回合收束防写回。101/101 测试绿 + 真实 Chromium E2E 全过，随 0.2.21 发版。
- 2026-12-25：**desktop-v0.2.19 发布成功并装机**（tag → 099b2c0）：远端 CI 与 Release 均 success，双资产挂齐（deb + Windows NSIS），本机 dpkg 已装 0.2.19 并通过冒烟（内嵌 worktree/插话前端）。另发现的「重启后误弹后台运行横幅」问题已在 **0.2.20** 修复：探针实证 `kimi acp` 在 `end_turn` 后 +1ms 发 `usage_update`、在 `session/load` 返回后 +8ms 发 `available_commands_update`，旧代码把这类无正文无工具的元数据通知当回合外活动（还落成空 assistant 行）。修复：`is_meaningful_post_turn_update` 只放行正文/思考/工具调用，`post_turn_summaries`/`post_turn_status`/落库均过滤空块，`Store::open` 自动清理历史纯空 assistant 行。
- 2026-12-25：**Worktree + 文件管理器打开 + Steering 插话落地并随 0.2.19 发版**——用户发现 0.2.18 只有 P1 尾项、没有此前规划的这三个功能（上次关机指令只提交了 P1 尾项）；本轮三功能一次补齐：项目右键「用文件管理器打开」与头部「打开目录」（open-path `project_dir` 白名单）、项目 Worktree 创建弹窗与列表（独立项目、`主仓名 / 分支` 名、同级目录默认路径、分支参数安全校验）、运行中「插话」（codebuddy 原生 `session/steer` 按 `user_message_chunk` 消费回执撤卡、claude 等并发 prompt、不支持并发的 kimi 本地排队回合后自动续发）。98/98 测试绿 + 隔离无头真实 Chromium 全流程 E2E 通过。详细行为矩阵与测试桩教训见 DECISIONS.md。

- 起始页不再显示“换 Agent 继续”入口；已有对话线程内仍保留切换 Agent 功能。
- 已加入 CI 回归断言，并通过构建、引擎/工作台检查、隔离 wheel 冒烟及 Chrome 端到端交互验证。
- Chrome 端到端验证含反向对照：撤掉修复后同一脚本在“线程 → 新建对话”步骤复现控件残留，修复后隐藏。
- 拖拽加入附件已实现（2026-12-01）：整块聊天区为投放区，拖入的本机文件按路径引用加入；
  Linux 托盘补了 GTK→JS 路径桥与导航守卫。在 Xvfb 下用真实 WebKitGTK 2.54 + GTK 拖源做了
  端到端验证（有桥/无桥两种模式：输入框内、输入框外、文件夹、文本、发送 payload、服务端校验）。
- 会话切换“停会话”问题已修（2026-12-01）：根因是前端流式状态全局单例（渲染不按线程路由、
  selectThread 重建视图丢直播内容、发送键被旧全局守卫吞掉、停止键误伤其他线程任务）；
  已改为 `chatState.streams` 按线程路由。用假 ACP agent（慢速流式）+ 真实 UI 端到端验证：
  切走视图不泄漏、切回恢复累计内容、B 可在 A 运行时并发发送、停止只取消所看线程、
  后端回合全程不受切换影响。CI 引擎/工作台单测本地通过，wheel 可构建。
- 以上两项已随 v0.9.3 发布（2026-12-01：提交 6fcd0d7 + bump ddc923a，标签 v0.9.3 推送触发
  PyPI 发布）。未覆盖：Windows/macOS 的 pywebview 后端（依赖页面侧 `dataTransfer.files`
  路径，未在真机验证）。

## 下一步

- 2026-12-24：**以项目为中心 P0 首批落地（0.2.16 已发布并装机）**——顶栏「对话」改「项目」（顺序 项目/时间线/技能、默认进项目），左侧改项目列表 + 收件箱，新增项目概览工作台（审批收件箱 / 对话 / 历史足迹 / 记忆与任务编辑）与 `projects` 表及配套 API；项目内新建对话自动在项目根初始化三件套（不自动建 CLAUDE.md）；线程内保留聊天体验并加返回项目面包屑。86/86 测试绿 + 隔离实例真实 Chrome E2E 与截图验收通过；顺带修复 `SESSION_TRAIL_UI_HASH` 未被 `env!()` 引用导致前端改动不重编的问题。desktop-v0.2.16 发布成功（deb 6.0MB + NSIS 5.2MB，GitHub Releases API 首个 desktop-v tag 已是 0.2.16，更新链路正常），本机已装 0.2.16。
- 2026-12-24：**P0 两缺口补齐 + P1 首批（结构化任务闭环 + 真额度避让）完成并 bump 0.2.17 发版**——会话与原生历史按 acp_session_id/session_ref 去重；项目新对话首轮自动注入记忆路径与 60KB 预算精简 recap；TASKS.md 结构化任务面板（增删改勾+冲突守卫）、派给 Agent 自动开工与结论回写（不自动勾完成）；新建/换 Agent/派单全候选额度自动避让。91/91 测试绿 + 真实 Chrome E2E 通过。
- 2026-12-24：**手动「一键整理记忆」+ 记忆初始化/结论展示收尾完成（已随 0.2.18 发版，2026-12-25）**——`POST /api/projects/memory/organize` 起项目内「整理项目记忆」对话并按规则安全整理三件套（DECISIONS 只追加、TASKS 保 `thread:` 标记与结论），前端记忆面板顶部按钮一键发起并接直播流，回项目自动刷新预览；简报写入新建 PROJECT.md「来源简报」，TASKS 模板与交接不再生成「源会话遗留 N 条待办」假任务，子目录交接/视图统一在项目根初始化记忆；任务面板展示 `last_conclusion` 最近结论子行。94/94 测试绿 + 隔离无头真实 Chromium E2E 通过。
- 2026-12-25：**desktop-v0.2.18 发布成功并装机**（tag → f4db155）：GitHub CI 全绿，Release 双资产挂齐（deb 6.06MB + Windows NSIS 5.27MB，prerelease）；本机已 dpkg 安装 0.2.18（5.4MB 本地同源包）并通过隔离无头冒烟（自报 0.2.18、内嵌整理记忆前端），装机二进制真实查 GitHub 更新检查返回 `latest: 0.2.18, has_update: false`（更新链路闭环验证）。桌面运行中的旧进程仍需从托盘退出后重开才切到 0.2.18。

- 2026-12-02：v0.9.4 发布（托盘菜单"一直显示启动中"修复 + 工作目录历史条来源多选交接）。
- 2026-12-02：v0.9.5 发布（自升级定位原安装环境 + PEP 668 检测修正，托盘重执行透传原 venv 解释器/启动器，绝不向系统 Python 执行或提示 pip install）。
- 2026-12-02：v0.9.6 发布（对话界面整理与 5 处错位修复 + ACP 10 分钟断线/续接失忆修复 + 工具调用持久化与时间交错渲染 + 项目记忆目录迁至隐藏 `.session-trail/`）。
- 2026-12-03：v0.9.7 发布（ACP 审核 5 项加固：屏蔽 `session/load` 历史回放污染、禁止预建空白会话劫持旧线程、`resumed_fallback` 跨 `thread_config()` 兜底、`app.js` `done` 补 `if (displayed)` 守卫、重试清半截缓冲与审批后 `_touch_acp`）。
- 2026-12-03：v0.9.8 发布（深度审核 7 项加固：回滚删除上下文重建与去重气泡、系统种子与用户附件分离消除滚雪球、ACP 同线程建连锁+异步审批+取消唤醒、并发限流与重入防护、`[compaction-point]` 去重隐藏、`/api/chat/file` `is_relative_to`、前端流式 `response.ok`/优雅停止/尾块增量更新）。
- 2026-12-03：v0.9.9 发布（`session_trail.__version__` 与 `update.current_version()` 统一改为以 `pyproject.toml` / 包元数据为单一真相源，消除硬编码 `0.1.0` 滞后）。
- 2026-12-03：v0.9.10 发布（换 Agent 交接失忆修复：交接提示语并入发往 agent 的 prompt、附件路径以纯文本 `[附件文件]` 块随 resource_link 双通道下发，外部用户实测复现的失忆问题）。
- 2026-12-03：CI 全矩阵首次全绿（11-29 起 20+ 次全败→修复：CLI stub + codex one-shot 钉死 + Windows 可移植性 + 失败日志分支通道），Linux 的 workbench 段新增换 Agent 交接回归断言。
- 2026-12-03：v0.9.11 发布（CI 加固全部随版：回归断言、stub、可移植性、失败诊断通道；产品代码与 v0.9.10 一致）。
- 2026-12-04：v0.9.12 发布（PyApp 单文件启动器独立分发：升级链识别 PyApp 走 `<启动器> self update`，
  publish.yml tag 触发 5 平台启动器构建挂 GitHub Release，README 安装章节）。
- 2026-12-03：Rust + Tauri v2 桌面版 M1 在 `desktop/src-tauri/` 完成并随 `rust` 分支提交（58e4556；含 9 适配器、同构 SQLite/FTS5、notify watcher、zbus SNI 托盘、单实例/自启、parity 对照脚本、CI desktop job；35 单测 0 警告全绿，真机 743 会话与 Python 版 100% 数量/字段对齐）。
- 2026-12-03：M2 进行中（WIP，`rust` 分支）：`chat/acp.rs`（tokio JSON-RPC over stdio 客户端，权限回写不阻塞读循环）、`chat/parsers.rs`（7 家 one-shot argv/行解析 + user_path_dirs 登录 shell 求值）、store 聊天 CRUD、ChatThread/ChatMessage 模型已就位，cargo check 0 错误；待写 `chat/manager.rs`（回合状态机/SSE 重放/审批/限流/回收）、/api/chat/* 端点、handoff/quota/拖拽桥。
- 等待新的产品反馈。
- 2026-12-06：全面提升计划（架构/UI·UX/用户三视角评审 → 分阶段执行）启动并完成**阶段 0（0.2.8）**：P0 四个前端 bug 修复（技能表局部刷新崩溃、i18n 字典污染、IME 回车误发、tauri.conf 版本漂移）+ 交接「润色」开关完整移植到 Rust（try_polish + async create_handoff_thread + 4 个 e2e）+ 发布工程（真仓库确认 fwt11/agent_trail、release.yml、双语 README 重写、bump 0.2.8）；cargo test 62/62 全绿 + 无头实例浏览器验收通过。**待用户确认后打 desktop-v0.2.8 tag 发布首个桌面 Release**（激活应用内更新检查）。
- 2026-12-06：**阶段 1（P1 接线）完成并装机**：额度油表点亮 / underlay 接线（M2-7）/ 审批可见性 / 时间线指纹跳过+展开态回放 / 聊天滚动尊重 / 错误码化 / desktop.log——七项全部 API+浏览器实测通过。另按用户截图反馈完成两处布局平衡修复（时间线左缩进收窄、技能表列宽封顶收紧），对话页骨架未动。0.2.8 deb 已装机上岗（含全部阶段 0+1 成果）。package.sh 静默过期 bug（--target-dir 缺失致旧二进制入包）已修。环境教训见 TASKS.md。阶段 2（暗色模式、设置后端、导出/备份、确认框统一、托盘对齐、handoff 测试+parity 扩展、快捷键）待启动；desktop-v0.2.8 tag 发布仍待用户点头。
- 2026-12-06：**首个桌面 Release 发布成功**：desktop-v0.2.8（tag → 5ec3f49，release.yml 自动构建 deb 5.6MB 挂 GitHub Release，CI 同提交绿）。发布过程中修掉 CI 自 12-05 全线红的根因（e2e 隐式依赖真机 CLI）+ build.rs rust-embed 重编问题。用户桌面 0.2.8 已装机。应用内更新检查自此有真实数据源。阶段 2（暗色模式、设置后端+设置页、导出 Markdown、备份/清理、确认框统一+弹层 a11y、托盘对齐、handoff 测试+parity 扩展、快捷键）待用户确认启动。
- 2026-12-08：**0.2.11 审批/断流三连修 + 归档功能入版**（事故复盘驱动）：①审批 300s 超时从 `cancelled` 杀整回合改为自动 reject_once + 对话流系统提示（14:50 "agent 自己停了"实为超时误杀，chat_approvals 表实锤）；②content_tick/update_tick 拆分 + 15s 停滞巡检 + 回合级日志埋点还账（codebuddy 攒 session/update 等权限才冲刷致断流 7 分钟零告警，agent 侧根因我方不可修但已可观测）；③notify.rs 桌面通知（Linux zbus，win/mac 待真机）+ selectThread 打开线程即轮询审批（原只在发消息时启动）；④审批卡挪进 composer 输入框上方（用户反馈）+ 暗色 notice 令牌；⑤前一 codebuddy 会话完成的归档功能（右键菜单 + 已归档分组找回）随版入库并浏览器实测通过。66/66 测试绿（+1 超时续回合 e2e）。tag desktop-v0.2.11 触发发布。
- 2026-12-22：**0.2.12 交接失忆根因修复 + 交接即开工**（用户现场 22:09 报「交接给新代理没成功」）：取证链 desktop.log（`prompt_chars=2 attachments=0`）+ chat_messages 行 + kimi wire.jsonl（模型只收到「继续」一个文本块）→ 根因是种子并入判据写成「线程还没有 ACP 会话」，而选中线程时前端拉配置项那次探测就会建出会话并落库 acp_session_id，首轮并入被误跳过；新 agent 收到用户随手打的一句话，交接说明与 handoff.md/transcript.md 全丢。修复：判据改为「最后一条助手回复之后是否还有种子消息」（agent 开口即视为已知，Rust `pending_system_seeds` / Python `_pending_system_seeds` 同构）；交接/视图接手改为**直接开工**（说明 + 交接文件路径作为首轮提示下发，响应带 task_id，前端接直播流，限流或启动失败则落库展示并回 warning）。验证：68/68 cargo test 绿（新增 2 个 e2e，其中换 Agent 回归用例在旧判据下确实转红）+ 无头实例真实 HTTP 交接实测（desktop.log `attachments=2`，agent 当场收到说明与两个文件路径）。另随版带上 0.2.11 遗留未提交的托盘图标位图字节序修复（tray_sni.rs：au/u32 误用改为 ay 字节版）。
- 2026-12-22：**desktop-v0.2.12 发布成功**（tag → a06fae1）：交接失忆根因修复 + 交接即开工入版，deb 5.9MB 挂 GitHub Release（prerelease），CI main 绿；Windows NSIS 作业仍在 GitHub 侧构建（与本机无关）。本次随版另含 0.2.11 遗留未提交的托盘图标位图字节序修复。发布前先 rebase 并入远端的「Windows 适配六连修」提交（d486a9e），rebase 后 69/69 测试复跑全绿。
- 2026-12-23：**0.2.13 孤儿审批行修复**（用户现场：「有个 kimi 任务叫『继续』，一直不停的弹工具审批窗口」）：那行是**进程重启前的遗留 pending 审批**（b6f01e24，Bash，2026-12-22 22:51 CST 创建，昨晚关机时 agent 还在等这次审批）——库里状态永远 pending，内存等待者已随进程消失。前端每 2s 轮询把卡片加回来，点击只做乐观移除、服务端只回 unknown_approval 不落库，于是「点了又弹」无限循环；侧栏还长期挂「1 条待批」红标。修复：①启动时把残留 pending 行收束为 orphaned（`store.abandon_pending_approvals`，进程重启后内存等待者必已失联）；②决策接口对孤儿行就地落库收束（`resolve_pending_approval`，`WHERE status='pending'`），让用户的点击真正生效。Rust+Python 同构；71/71 测试绿（新增 2 个 e2e，分别在旧实现下实测转红）。现场另确认：0.2.12 的「交接即开工」在真机生效——新建的交接线程 agent 当场接手干活。
- 2026-12-23：**desktop-v0.2.13 发布成功**（tag → 2b63786）：孤儿审批行修复入版，deb 5.9MB 挂 GitHub Release（prerelease）；Windows NSIS 作业仍在 GitHub 侧构建。0.2.12（交接失忆根因修复 + 交接即开工）亦已发布成功（19m17s），用户当日已装机并在真机验证「交接即开工」生效。
- 2026-12-23：**0.2.14 审批依据修复**（用户现场：「看不到具体运行的什么命令，用户审批没有依据。现在用的是 kimi，不知道是单个 agent 的问题，还是我们程序的问题」）：先取证再下结论——用 Python 包装器代理 `kimi acp` 双向落盘，抓到 kimi 真实 `session/request_permission` 报文：`toolCall.content` 里依次带着命令原文、工作目录、请求摘要（`rm -f /tmp/acp-probe/canary.txt` / `Working directory\n/tmp/acp-probe/work` / `Requesting approval to Running: ...`），结构化入参在 `toolCall.rawInput`。**结论是我们程序的问题，不是 kimi 的**：ACP 客户端把 params 原样透传给 manager，是我们的 `handle_acp_permission` 只取 `toolCall.title`（= "Bash"）就把 content/rawInput 扔了，审批卡只剩一个标题，用户无从判断该不该批。修复：①`chat_approvals` 增 `detail_json` 列（建表 + 老库 ALTER 迁移），落库内容 = `{texts:[去重后的 content 文本], raw_input: rawInput}`；②`GET /api/chat/approvals` 透出 `detail` 字段（Rust/Python 两端同构）；③前端审批卡在标题与按钮之间插等宽 `<pre>` 依据块（优先 texts，回落 raw_input 的 key: value 行，重复的不补第二遍）。72/72 测试绿（新增 e2e `approval_carries_command_detail_from_tool_call_content`，在旧实现下实测转红）。真机验证：无头实例 + 浏览器实拍——卡片显示 `ls -la /tmp` / 工作目录 / 摘要三行，raw_input 形态显示 `file_path: …`；点击 Reject 后卡片消失、2s 轮询不再复活、库行落为 decided。
- 2026-12-23：**0.2.15 回合外活动提示**（用户现场：「后台还进行着任务，但我们界面上没有任何提示，这时候用户如果没仔细看可能会关掉软件」）：取证链 desktop.log + kimi wire.jsonl + 实测 ACP 探针三方一致——kimi 把长跑命令放进 **detached 后台任务**（`task.started` 带 `detached: true`），后台任务完成会驱动**新的内部回合**，继续往同一 ACP 会话发 session/update；而 ACP 的 `session/prompt` 在第一回合结束时就回了 `stopReason=end_turn`。我们此前把「没有活动回合」当成「没有活动」：这些更新整段被丢弃（现场 thread f84c98b6 丢了 2600+ 条，desktop.log `chat update dropped (no active turn)`），界面却显示「完成于 07:07」——用户完全不知道 agent 还在后台干活。**探针实测复现**：prompt 响应 t=8.15s，之后静默 44.5s，然后 agent 继续发 19 条 session/update（agent_thought_chunk / tool_call / tool_call_update / agent_message_chunk / usage_update）；kimi 的 detached 工具调用**不给终态**（tool_call 永远停在 in_progress），因此没有协议级的「还在跑」标记可依赖。修复：①后端接住回合外更新（`PostTurnActivity`：正文/思考/过程块/未收束工具），落库为**独立的 assistant 行**——原回合那行的「完成于/耗时」是既成事实，混行会让时间戳说谎；②新增 `GET /api/chat/activity`，`/api/chat/threads` 每项带 `background`，前端 4s 轮询；③界面两处提示——侧栏条目「● 后台运行中」标记 + 输入框上方横幅（agent 在本回合结束后仍在继续工作 / 未收束工具 / 最近活动 / 查看进展）。静默判定窗口 600s：现场最长静默近 5 分钟（23:07:45→23:12:25），窗口太小会把「还在跑」误判成「跑完了」。Rust+Python 同构；73/73 测试绿（新增 e2e，旧实现下实测转红）。真机验证：真实 kimi 复现同一场景——turn done 后 45s agent 续跑，此前被丢弃的内容（「后台任务已运行完成…」）现以独立气泡落库，浏览器实拍侧栏标记与横幅俱在。
- 2026-12-23：**desktop-v0.2.15 发布成功**（tag → ea6d58f）：回合外活动提示入版，deb 5.67MB + Windows NSIS 4.92MB 挂 GitHub Release（prerelease），CI main 绿。同日 **desktop-v0.2.14**（审批依据修复——工具审批卡展示具体要运行的命令）亦发布成功（deb 5.92MB + NSIS）。两版均未在本机安装（本机仍是 0.2.12，用户应用内更新检查会提示升级；deb 升级须重启应用才生效——关窗口只是藏到托盘、不换进程）。本轮收尾按用户要求关机。
