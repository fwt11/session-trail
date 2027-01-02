# 项目决定

<!-- append-only：新决定追加在末尾，旧决定不删除 -->

- 2026-11-30 23:30 UTC 项目记忆初始化（来源：zcode sess_595ee22 交接）
- 2026-12-01 “换 Agent 继续”仅在已有对话线程内显示，起始页只用于选择初始 Agent。
- 2026-12-01 版本号策略：v0.9.1 已在 PyPI 发布，标签之后新增的 6 个提交
  （滚动条/附件查看/弹层菜单/起始页修复）统一归入新版本 0.9.2，不移动旧标签。
- 2026-12-01 拖拽附件走路径引用而非内容上传：拖入的本机文件按 `kind=path` 零拷贝加入
  （与 ＋附件 一致、无 6MB 限制）；只有拿不到路径的 File（Chrome/WebView2、粘贴）才走内容上传。
- 2026-12-01 Linux 托盘窗口由 `tray/app.py` 的 `_bind_file_drop` 负责：GTK→JS 桥交付真实路径，
  并用 decide-policy 把窗口钉在 127.0.0.1（拖拽落点竞争时 WebKitGTK 会直接导航到 file://）。
  依据是实测：WebKitGTK 2.54 的 drop 事件 `files` 为空、`text/uri-list` 被清空，只有 `text/html`
  的链接文本还带 file:// 地址（页面侧仅作无桥兜底）；目标刚变化的那次更新不派发 dragover。
- 2026-12-01 文件夹暂不支持作为附件：托盘侧拦下并提示，服务端 `/api/chat/send` 对 `kind=path`
  校验必须是存在的文件（否则 409 `attachment not found`）。
- 2026-12-01 聊天流式状态改为按线程路由（此前是全局单例，切线程即"停"）：`chatState.streams`
  以 threadId 存进行中回合（taskId/SSE abort/累计思考与正文），事件只在"正在查看该线程"时写
  DOM，切走照常累计、切回由 `selectThread` 用缓冲恢复；发送/停止按钮跟随所看线程
  （`syncComposerState`），停止只取消所看线程的任务。后端本就每线程独立 ACP 会话，支持并发，
  无后端改动。实测确认：旧代码里回合并不会被杀，是 UI 渲染泄漏 + 视图重建让它"看起来停了"。
- 2026-12-01 审批轮询（request_permission）同样按线程独立轮询，卡片只在查看对应线程时渲染。
- 2026-12-02 托盘 dbusmenu 按 spec 补齐刷新语义：AboutToShow 用 dirty-flag 答复（revision !=
  上次被面板 GetLayout 的 revision），set_menu 发 LayoutUpdated(revision, 0)，ItemsPropertiesUpdated
  签名修正为规范的 a(ia{sv})as（原先多带 revision 且从未发 LayoutUpdated）。起因：dde 面板只在
  注册时 GetLayout 一次，此后全信 AboutToShow=False 用缓存，菜单状态行永远停在注册瞬间的
  "启动中"（服务实际早就在跑）。
- 2026-12-02 工作目录历史条（起始页交接）改为来源多选模型：胶囊勾选（一个/多个/全选）+ CTA；
  单来源保持简报/视图两种模式，多来源仅"带历史视图"且显式传 layers（广度优先：每来源先取
  最近会话保证代表，再轮转补至 ≤8 层，不依赖 auto_layers 兜底以免无视用户选择）；auto_layers
  本身也从纯时间截断改为按来源轮转。多来源合并简报暂不做（简报构建器是单会话的）。
- 2026-12-02 自升级（`update.py` + `tray/app.py`）以“包实际安装环境”为唯一目标，绝不向系统 Python
  写入或提示 `pip install`：修正 PEP 668 标记路径为 `stdlib / "EXTERNALLY-MANAGED"`（同时 venv 不受
  基环境标记阻拦），托盘 `_reexec_with_system_python` 透传 `SESSION_TRAIL_ORIGIN_PYTHON` /
  `SESSION_TRAIL_ORIGIN_BIN`，升级计划按 原解释器/原启动器 → `site-packages` 所属环境 → `PATH` 启动器
  → 当前可写非重执行环境 解析，且任一候选目标均校验可写与非 PEP 668 受管；无法定位安全环境时返回
  `None`，`manual_hint()` 提示在虚拟环境/pipx 中升级，不再拼出 `/usr/bin/python3 -m pip ...`。
- 2026-12-02 对话视图与顶栏整理：修 5 处错位/泄漏 Bug 并统一视觉降噪——`setChatMode("thread")`
  显式隐藏 `#workdir-history`（CI 第 13 节加回归断言）；顶栏按 `body[data-view]` 只在时间线显示
  扫描元数据、刷新改为 32px 图标按钮并收紧顶栏至 56px；侧栏 `.thread-list` 补 `minmax(0, 1fr)`
  恢复省略号并将「新建对话」降噪为白底卡片按钮；`.chat-header` 去冗余 eyebrow 改为居中 820px
  内层左对齐、移除 `.chat-context` 的 `max-width: 55%` 修复 `CodeBu…` 误截断；对话区铺纯色底
  遮蔽网格并将页眉/消息流/单框输入卡收束到同一 820px 中轴；工具栏统一轻量 chip 风格、将切换区
  改为「当前 Agent」+ 当前选中 Agent（图标+名称+下拉切换），流式期间「停止」原位替代「发送」；
  起始页移除「试试这些指令」示例区块，仅保留问候、Agent 选择、输入框与工作目录/交接区。
- 2026-12-02 ACP 稳定续接与回收保护：`acp.py` 的 `load_session` 以入参 `acp_session_id` 作为
  `_adopt_session` 兜底（解决 CodeBuddy/Kimi 等遵循 ACP 规范不在 `session/load` 响应里回传
  `sessionId` 导致 `client.session_id=None` 进而误触发 `session/new` 失忆的问题）；`chat.py`
  的 `_reap_idle_clients` 跳过仍有活跃回合的线程并在流式更新/审批事件中刷新 `_touch_acp()`，
  防止 10 分钟空闲回收误杀长任务；若底层会话真失效重建，自动将已有 `chat_messages` 物化为
  `thread-history.md` 注入新会话，避免失忆退回最初交接起点。
- 2026-12-02 回合过程持久化与按时间交错渲染：`chat_messages` 新增 `blocks_json` 列，
  `_TurnBase._record_block` 按真实顺序记录 `thought` / `tool`（按 `toolCallId` 原地更新最终
  状态）/ `text`；前端流式（`stream.blocks`）与历史（`blocks_json`，旧消息自动从 `thinking`
  + `text` 合成）共用同一渲染管线，将相邻思考与工具调用折叠为紧凑可展开的 `.chat-process`
  过程块，与正文结论按时间穿插展示，切线程和聊完刷新不再丢失工具历史。
- 2026-12-02 项目记忆目录改为隐藏目录 `.session-trail/`：`project_memory.py` 新建统一写
  `<workdir>/.session-trail/`，通过 `resolve_memory_dir` 平滑兼容读取/沿用已有旧项目中的
  `session-trail/` 目录，避免同一项目并存两套目录；本仓库已同步迁移至 `.session-trail/` 并更新
  `AGENTS.md`/`CLAUDE.md`/`KIMI.md`。
- 2026-12-02 ACP 续接与多线程审核加固：`_ensure_acp_client` 在 `start()` / `load_session()`
  期间使用空 `on_update`/`on_permission` 回调，完成后再经 `_bind_client` 挂载真实回调（屏蔽
  CodeBuddy 等在 `session/load` 返回前全量回放历史通知污染新一轮）；仅 `not thread.acp_session_id`
  的新线程复用 `_pending_sessions`（防空白预建会话劫持旧线程）；`load_session` 失败回退
  `new_session` 时置 `client.resumed_fallback = True` 一次性标记，解决 `thread_config()` 提前
  落盘新 ID 导致漏注 `thread-history.md`；重试前清空半截缓冲、审批 `finally` 补 `_touch_acp`；
  前端 `app.js` `done` 事件补 `if (displayed)` 守卫防止后台线程覆写当前查看线程的直播气泡。
- 2026-12-03 P0/P1/P2 深度审核 7 项加固：
  1. `delete_messages_from` 不额外追加伪消息，而是记 `_needs_history_recovery` 并在新会话首轮
     结合 `_has_prior_conversation` 自动物化注入 `thread-history.md`（重启亦生效），前端
     `regenerateFrom` 删后先 `selectThread` 清除旧气泡；
  2. 拆分 `SYSTEM_SEED_NAMES` 与用户附件：`chat_messages` 只存用户本轮附件，彻底消除附件滚雪球
     与满 8 个锁死线程，系统种子仅在无活跃会话引用（首轮）随 prompt 注入；
  3. `_ensure_acp_client` 按 `thread_id` 加细粒度初始化锁防并发双起进程；`acp.py` 将
     `session/request_permission` 派发到后台线程避免阻塞 `_read_loop`，取消回合时通过
     `_cancel_thread_approvals` 立即唤醒挂起审批；
  4. `start_turn` 原子占位补齐同线程防重入、`MAX_CONCURRENT_TASKS=4` 并发限流与 `_prune_locked()`；
  5. `[compaction-point]` 改为自上次 marker 起每满 200 条非系统消息落一次，前端渲染跳过内部 marker；
  6. `/api/chat/file` 改用 `Path.is_relative_to()` 封堵同前缀兄弟目录与符号链接绕过；
  7. 前端 `consumeTaskStream` 校验 `response.ok`、`stopChat` 等待自然收束（4s 兜底 abort）、
     流式改尾块增量更新保留前序 DOM 节点与文本选中。
- 2026-12-03 换 Agent 交接失忆修复（外部用户实测：新 agent 回“这是对话的开始，没有之前的上下文”
  后到处找记忆文件）：两个叠加缺口——①交接提示语（“你刚接手本线程…请先阅读附件 thread-history.md…”）
  只落库不发模型，agent 实际只收到用户下一句话（如“继续”）；②附件路径只在 `resource_link` 块里，
  最小实现的 ACP agent 会静默丢弃非文本块，模型无从得知文件在哪。修复：`_content_blocks` 有附件时
  追加纯文本 `[附件文件]` 绝对路径块（对齐 one-shot 通道既有惯例；支持 resource_link 的 agent 只多
  读一次，无碍）；`start_turn` 种子并入时按 `HANDOFF_NOTE_MARK`（“请先阅读附件”）识别全部系统交接
  提示并入本回合 prompt（覆盖换 Agent / 起始页 handoff / 会话视图三处，同时不再受“只取首尾种子”漏
  掉中间提示语的限制）。落库仍是用户原话，仅发往 agent 的 prompt 增补。假 ACP agent 端到端验证：
  修复后提示语+路径+resource_link 三样齐达；反向对照撤掉修复后同场景复现“agent 只看到‘继续’”。
- 2026-12-03 CI workbench 步骤长期红（11-29 起全部失败、发布不受影响因此未被发现）根因：Actions
  runner 无真实 agent CLI，blocks_json / 回滚删除段的 `create_thread("codex")` 只需可执行文件存在
  （不跑 agent），但 `resolve_executable` 找不到即抛 executable not found；本机有 mise 装的 codex
  才一直本地全绿。修复：workbench 脚本开头建进程级持久 stub 目录，为所有 CHAT_BACKENDS 可执行名
  放 no-op 桩并前置 PATH；行为敏感段落（5/7/9/10）各自更聪明的 stub PATH 更靠前按序遮蔽。诊断手段：
  docker python:3.10-slim / 3.13-slim 精确复现 runner 失败与修复（GitHub 注解行号是“步骤尾行-88”
  的固定锚点，不携带失败行；匿名拿不到 Actions 日志正文）。补发 stub 后 runner 仍红，给 workbench
  脚本加 `sys.excepthook` 把 traceback 以 `::error::` 工作流命令发成注解才拿到真失败：全局 stub 让
  `which("codex")` 为真而 runner 自带 npx，codex builder 转投 `npx -y @agentclientprotocol/codex-acp`
  桥，第 5 段（one-shot 桩回包测试）在 session/new 收到 codex 未登录的 Authentication required——
  该段显式 `acp_command_builder=None` 钉死 one-shot（假 npx 注入容器模拟验证）。教训：stub 桩会改变
  `shutil.which` 的可用性判定，给“存在性检查”放桩时必须排查所有以 `which` 该名字为开关的分支。
- 2026-12-03 诊断通道沉淀：workbench 失败时 `sys.excepthook` 把 traceback 写入仓库目录
  `_ci_failure.log`，failure 门控步骤推到 `ci-debug-log` 分支（需 `permissions: contents: write`），
  纯 git 协议读取、不占 API 配额（共享出口 IP 的匿名 API 配额长期耗尽）；Windows 侧补齐可移植性：
  section-8 断言用 tempfile 路径 + `Path.as_uri()` 对齐、handoff 段回合测试挪进 posix 守卫、持有
  SQLite 的 with 块加 `ignore_cleanup_errors=True`（Windows 删打开中的文件会掩盖真实错误）。全矩阵
  （ubuntu 3.10/3.13 + windows 3.13 + macos 3.13）首次全绿于 019fc05。
- 2026-12-04 PyApp 单文件启动器作为 Python 版独立分发渠道（与 Rust/Tauri 桌面版 M3 的 deb/AppImage +
  tauri-plugin-updater 并存：前者面向 Python 版 CLI/托盘用户，后者面向 Rust 桌面版）。机制要点：
  本项目启动器以 PYAPP_PASS_LOCATION=true 构建，使运行时注入的 PYAPP 变量携带启动器可执行文件路径
  （默认只注入 1），session_trail.update 的 `_pyapp_launcher()` 据此生成 `<启动器> self update`
  升级命令（PYAPP=1 无路径时不许 pip 直改 PyApp 托管的 venv，诚实降级）；构建时 PYAPP_PROJECT_VERSION
  只管首次安装，self update 从 PyPI 取最新，启动器二进制与版本无关，版本更新仍走既有 tag→PyPI 流水线；
  publish.yml launchers job（linux x64/arm64、macos x64/arm64、windows x64）needs publish（首次引导
  从 PyPI 装包必须等发布成功）+ release-assets 挂 GitHub Release。升级 pyapp 本体时把 workflow 的
  PYAPP_SOURCE_URL 换成钉住的版本号，避免 latest 漂移。
- 2026-12-03 Rust + Tauri v2 桌面版架构决策（M1）：
  1. 代码放本仓库 `desktop/src-tauri/` 子目录，与 Python 版共存；`build.rs` 每次构建从
     `src/session_trail/static/` 同步前端到 `ui/`（单一事实源，前端零改动复用）；
  2. 后端内嵌 axum 回环 HTTP 服务（`127.0.0.1` 随机端口 + 32 字节随机 key + Host/key/POST Origin
     三层校验），Tauri 窗口加载 `http://127.0.0.1:{port}/?key=...&lang=...` 并配 `on_navigation`
     回环守卫；`chat_enabled: false` 驱动前端自动隐藏聊天入口（M1 不含聊天，M2 承接 ACP/chat/handoff）；
  3. 数据层复用 `~/.session-trail/index.sqlite` 与 Python 版完全同构的 SQLite schema（含 FTS5 +
     墓碑 + 幂等迁移），两版可互换查看历史（不同时运行）；
  4. Linux 托盘不用 Tauri 内置 libappindicator（Deepin 23 不渲染），改用 `zbus` 自写
     `StatusNotifierItem` + `com.canonical.dbusmenu`（`tray_sni.rs`，保总线名注册、`AboutToShow`
     dirty-flag、`LayoutUpdated` + `ItemsPropertiesUpdated` 双通道）；单实例走
     `tauri-plugin-single-instance`，开机自启走 `tauri-plugin-autostart`。
- 2026-12-05 桌面版更新检查不走 PyPI/tauri-plugin-updater：deb 单二进制无安全自升级通道，改为查本仓库 GitHub Releases 且只认 `desktop-v` 前缀 tag（Python 版裸 vX.Y.Z 不受影响）；`SESSION_TRAIL_UPDATE_URL` 可覆盖端点，`SESSION_TRAIL_NO_UPDATE_CHECK` 关启动后台刷新，永不静默自动更新——`update` 命令只打印手动 dpkg -i 提示
- 2026-12-05 桌面版 `--no-content-index` 不再连坐关闭 chat（对齐 Python 语义：正文索引关闭时chat still works）；项目记忆由 `--no-memory`/`SESSION_TRAIL_NO_MEMORY` 单独开关
- 2026-12-05 会话改名/隐藏/分组是 Rust 版专属功能（用户拍板不做 Python 版）：会话行由扫描器全列覆盖 upsert，用户改动放独立 session_overlays/session_groups 覆盖层免疫重扫；删除=隐藏（源文件不动，agent 不受影响）；前端经 /api/status 的 session_actions 能力开关优雅降级，双版本共用前端互不破坏
- 2026-12-05 应用内聊天持久化纪律（教训）：流式内容只存内存等于没存——收束必落库 + 回合内 5s checkpoint 原地更新（对齐各 agent CLI 逐事件落盘的习惯）；应用共享 SQLite，Python 版升级时不应引入依赖 Rust 专属列/表的行为
- 2026-12-05 **Python 版停止维护，主线切换到桌面版**（用户拍板）：rust 分支合入 main（a796d16，21 提交，记忆冲突取并集）；ci.yml 删 Python 测试矩阵只留 desktop job、删 publish.yml（PyPI/PyApp 管线退役）、README 中英双语声明存档（a564616）。Python 代码保留在 src/ 不删——src/session_trail/static/ 是桌面版共享前端的单一事实源（build.rs 同步依赖），其余 Python 模块仅作历史参考。此后开发直接在 main 进行，桌面版发版打 desktop-vX.Y.Z tag；rust 分支留作历史指针
- 2026-12-22 交接上下文（种子）的投递判据从「线程还没有 ACP 会话」改为「最后一条助手回复之后是否还有种子消息」：agent 开口即视为已知。前者不可靠——选中线程时前端要拉一次配置项，那次探测就会建出会话并把 acp_session_id 落库，首轮的交接说明/交接文件并入因此被跳过（2026-12-22 22:09 现场：新 agent 只收到「继续」两个字）。该判据只读消息历史，不新增表列、不改迁移、无重置点：换 Agent/回滚删除/会话失效重建后的新会话都会重新拿到种子。
- 2026-12-22 交接与「会话视图」派生新线程后**直接开工**（说明 + 交接文件路径作为首轮提示下发），不再只落库展示等用户手动补话；交接/视图接口返回 task_id，前端据此接上直播流。目标 agent 限流或启动失败时不静默：说明仍落库展示，stats.warning 回传并在 UI 提示，线程可稍后手动开工。
- 2026-12-23 审批行的「内存等待者」与「库中状态」必须同生共死：进程重启后残留的 pending 行既不会被决策也不会被超时收束（超时定时器也随进程没了），前端每 2s 轮询会把它反复加回来。因此启动即把残留 pending 行收束为 orphaned；决策接口遇到无等待者的孤儿行要就地落库收束，而不是回 unknown_approval 让前端乐观移除后又被轮询加回。
- 2026-12-23 审批卡必须带「依据」：ACP 的 `session/request_permission` 里 agent 会把要执行的细节放在 `toolCall.content`（文本块）与 `toolCall.rawInput`（结构化入参），我们必须原样保留并展示——只显示 `toolCall.title`（"Bash"）等于让用户盲批。提取逻辑放在 agent 无关层：content 文本与 rawInput 都存，UI 优先展示文本、回落结构化入参；**不做「按包含关系去冗余」的启发式裁剪**——那会把真正的命令行当成包装语删掉（如 `cd /tmp/workdir && rm -f x` 含 `cd /tmp/workdir`），正确性优先于观感，冗余一行摘要无害、漏掉命令是致命的。
- 2026-12-23 回合外活动（agent 在 ACP prompt 返回之后仍在继续工作）必须被接住并显性提示：「没有活动回合」不等于「agent 没在干活」——agent 可以把长跑工作放进 detached 后台任务，后台任务完成会驱动新的内部回合并继续发 session/update。内容落**独立的 assistant 行**（原回合的「完成于/耗时」是既成事实，混行会让时间戳说谎）；提示放两处（侧栏条目标记 + 输入框上方横幅），因为用户可能正在看别的线程。静默判定窗口取 600s（现场实测最长静默近 5 分钟）——**不用更短的空闲超时**：那会把「还在跑」误判成「跑完了」，正是本次要消灭的坑；也**不依赖「工具调用未收束」做信号**：kimi 的 detached 任务不给终态（tool_call 永远停在 in_progress），据此判断会把早已结束的会话长期标成在跑。
- 2026-12-24 应用中心从「对话」改为「项目」（P0 首批落地，未提交/未发版）：
  - 顶栏入口 `data-view="chat"` / localStorage 键值保持不变（减少兼容面），标签改为「项目 / Projects」，顺序改为「项目 / 时间线 / 技能」，默认落地项目视图；项目内聊天单元仍叫「对话/线程」。
  - 项目身份与归集：新增 `projects` 表（root_path 主键，name/pinned/archived/default_source/manual）与 `projects.rs` 实时归集——手动根最长前缀匹配优先，其次向上找 `.git`（兼容 worktree `.git` 文件），再退普通目录；家目录、文件系统根、空串一律归「收件箱」（不建项目、不写记忆）；工作区/线程的 `project_root` 实时计算而非落列冗余。
  - 审批与隐藏线程：项目待审批计数和 `/api/chat/approvals?project=<root|none>` 均覆盖隐藏线程（归档对话不能让审批请求静默消失）；无 `thread_id` 且无 `project` 参数返回 400。
  - 项目记忆三件套：只在「项目内新建对话（`/api/chat/new` 且 workdir 可解析为项目根）」与手动「初始化项目记忆」两个时机初始化（`/api/projects/add` 不主动建文件，方便先看状态再决定）；桥接只更新已存在的原生记忆文件（AGENTS.md 有则原位更新标记段，绝不自动新建 CLAUDE.md/KIMI.md）；保存走白名单文件名 + 512KB 业务上限 + 临时文件原子替换，路由 body limit 提到 1MB 以避开外层 64KB 拦截。
  - `chat/new` 自动初始化记忆已在 `chat.new` 响应前同步完成；项目概览 Tab 为「对话（含审批收件箱）/ 历史足迹（`/api/sessions?workdir_tree=`）/ 记忆与任务（预览+编辑）」。
  - 教训：rust-embed 前端嵌入重编保险 `SESSION_TRAIL_UI_HASH` 必须在源码里真实经 `env!()` 引用（已在 `server/embed.rs` 补 `UI_CONTENT_HASH` 常量），只写 `println!("cargo:rustc-env=...")` 而代码不读，rustc 不会把它算作重编条件。
- 2026-12-24 项目中心 P0 收尾 + P1 首批落地（随 0.2.17 发布）：
  - 两类会话去重放在 `/api/sessions` 查询参数 `exclude_linked_threads=true`（SQL `NOT EXISTS` 匹配同 source 下可见线程的 `acp_session_id`/`session_ref`，不动 `/api/sessions` 默认语义与时间线 parity）；已隐藏线程的原生会话不去重，保证归档后仍能在历史足迹找回。
  - 项目首轮上下文（记忆路径 + 其他对话/原生会话精简 recap）只在「本回合前无用户消息」时并入 `agent_prompt`，不落 `chat_messages` system 行（不污染消息计数、交接导出与历史重放）；只注入路径不塞记忆正文（AGENTS.md 桥接已声明读取约定）；预算上限 60KB，超出保前略后。
  - TASKS.md 任务以文件为唯一真相源：关联写 HTML 注释 `<!-- thread:<id> -->`（markdown 渲染不可见、重解析保留），前端写操作带 `expected_text` 乐观校验，不一致返回 409 `tasks_changed` 让前端刷新重试，绝不盲写覆盖 agent 并发改动。
  - 任务回合收束回写结论放在回合函数 RAII `TaskProgressGuard::drop`（成功/失败/取消早退都覆盖），只在任务关联行下方原地更新 `  - 最近结论(...)` 子行（不刷屏），**不自动把任务勾成 `[x]`**——回合结束不等于任务已被验证完成，勾选留给用户确认。
  - 真·额度避让：`pick_available_agent` 把 `[preferred, ...其余可执行后端（按 key 排序）]` 交给 `prefer_not_limited`；无额度快照或 preferred 未受限时保持原选择（零行为变化）；全受限返回明确错误 `all_agents_rate_limited`。应用到 `create_thread(respect_quota=true)`、`set_thread_agent` 与任务 dispatch；UI 在自动换选时提示实际 Agent。
- 2026-12-24 记忆整理与交接清理约定（未发版）：
  - **不再把交接简报的 `todos` 计数转成 TASKS.md 假任务**：简报里的待办统计来自历史快照，写入「处理源会话遗留 N 条待办」会反复制造无法核销的僵尸待办（本仓库 TASKS.md 曾被塞 3 条）。`TASKS.md` 只承载用户/Agent 显式添加的结构化任务，新模板零预置任务；交接简报正文只作为「来源简报」在首次创建时写入 `PROJECT.md`。
  - **交接/会话视图的记忆初始化锚定项目根**：统一用 `project_root_of_workdir` 解析项目根再写 `.session-trail/`，避免子目录工作区另建记忆目录与项目主记忆分裂。
  - **「整理记忆」只手动触发、走真实 Agent 回合而非硬编码脚本**：固定规则容易误删上下文，交给 Agent 按明确约束改（先读后改不推倒重写、DECISIONS append-only、TASKS 保留未完成原文和全部 `<!-- thread:... -->` 标记及结论子行、已完成项可集中移底部）；默认不开每轮自动跑 LLM。整理结束复用任务直播流，回项目记忆 Tab 时刷新预览。
  - **测试隔离教训（再次实证）**：桌面启动 `pathenv` 会把 `~/.kimi-code/bin` 前置进进程 PATH，`kimi` ACP 命令在 Unix 又保持裸名 `kimi` 由子进程 PATH 解析——测试只改 `PATH` 环境变量可能仍命中真机 `kimi` 跑真模型（本次无头验收因此误起真 kimi，且新单测一度只断言 `started=true` 没发现回合未收束）。涉及回合行为的测试必须用 `chat.test_acp_override` 绝对路径钉死 ACP 命令，并轮询断言 assistant 回复落库，不能只断言 `started=true`。
- 2026-12-25 Steering 各 Agent ACP 行为地面真值与分层策略（真机探针 + 二进制源码取证）：
  - **codebuddy**：原生扩展 RPC `session/steer`（参数 `sessionId` + `contentBlocks` + `clientUserMessageId`），立即回 `{steered:true}`（不可 steer 或空闲时回 `{steered:false, reason:"idle"}`）；**消费信号 = `user_message_chunk` 通知的 `_meta["codebuddy.ai/messageId"]` 等于我们传入的 `clientUserMessageId`**（探针实测消费后才推该回执并继续同回合推理），卡片因此能做到「模型真正读到才撤下」。普通并发 `session/prompt` 在 codebuddy 会立即假回 `end_turn` 不可依赖，必须用 `session/steer`。
  - **claude-code（claude-agent-acp）**：并发 `session/prompt` 进入 SDK 输入流，SDK 回放用户消息（模型已接收）时 resolve 该 RPC——RPC 响应即消费信号。
  - **opencode**：并发 `session/prompt` 融进当前回合，两条 RPC 同刻结束；minimax/codex：内部排队在下一回合执行。均用 `client.request("session/prompt", ...)` 等待响应撤卡（不走 `prompt_blocks` 的 300s 空闲看门狗以免误 cancel 主会话）。
  - **kimi-code / 其它未知 agent**：kimi ACP 对并发 prompt 立即报 `-32600 turn.agent_busy` 且 ACP 层未暴露自家 steer 接口——不硬塞并发，客户端本地排队卡片置「排队中」，当前回合 `finish()` 后由 `SteerDrainGuard` 自动合并为一个续回合发送；用户消息在入队时已落库，续回合用 `record_user=false` 防重复落库。
  - Worktree 沿用「一个 worktree 一个独立项目根」隔离模型（互不踩工作区），显示名默认 `主仓名 / 分支`；禁止建在主仓库目录内部（防 glob/索引重复扫描），不提供删除 worktree 按钮（避免未提交改动误删）。`/api/open-path` 对项目目录只认已知项目 `root_path` 且不自动创建缺失目录，守住路径白名单边界。
  - 测试桩教训（两条实证）：①Python 假 ACP 服务里用 `threading.Timer` 延迟回 `session/prompt` 时必须 `def fn(mid=mid, txt=txt)` 绑定参数，否则闭包晚绑定会用后续请求的 `id` 去回包导致主回合悬挂（5s checkpoint 落库会掩盖这一悬挂，断言必须检查 `active_task_id` 已归零）；②测试 `claude-code` ACP 分支必须在 PATH 提供 `claude-agent-acp` 桩，否则 `resolve_acp_command()` 返回 None 静默退化成 one-shot。
- 2026-12-25 「回合外活动 / 后台运行中」判定严格限定为真实工作输出：`agent_message_chunk`（非空文本）/`agent_thought_chunk`（非空文本）/`tool_call`（含 update，非空 `toolCallId`），其它 `session/update` 类型一律不创建、不续期、不触发横幅。实证依据（隔离探针抓包）：kimi ACP 在 `session/prompt` 回 `end_turn` 后 **+1ms** 固定发 `usage_update`（上下文 token 用量），在 `session/new` / `session/load` 回包后 **+1ms～8ms** 固定发 `available_commands_update`（斜杠命令表）——它们常在无活动回合时到达（含我们后端 `turn.finish()` 之后的毫秒级竞态），与「agent 后台干活」无关。同时落库与查询接口双重过滤空 `blocks`，并在 `Store::open` 迁移后自动 `DELETE` 历史纯空 assistant 行（`text`/`thinking` 空、`blocks_json` 为 `[]`、`attachments_json` 空，绝不误删工具块或系统行）。
- 2026-12-25 删除语义区分「应用内对话」与「原生会话足迹」并防复活：
  - 应用内对话删除是物理删除（`chat_threads`/`chat_messages`），但**不删 Agent 原始日志文件**；若不同步隐藏关联的原生会话，删掉可见线程后 `exclude_linked_threads`（只排可见线程）失效会让它在「历史足迹」里立刻重现。因此项目 UI 删除对话默认带 `hide_native=true` 同步软隐藏原生会话（API 参数默认 `false` 保持兼容），原始文件不动、可在项目内「已隐藏记录」恢复。
  - 历史足迹的「删除」沿用 0.2.0 定的软隐藏（`session_overlays.hidden=1`）而非物理删文件：重扫不会复活（扫描器需遵守覆盖层墓碑，decision 2026-12-05），用户删错可在同 Tab 底部「已隐藏记录」直接恢复，闭环无需离开项目工作台。
  - 删除运行中的线程先取消并短暂等回合 `finish` 再删库行，防止在飞回合的收束 checkpoint 在删库后写回孤儿消息行。

- 2026-12-25 Kimi 会话扫描兼容追加日志墓碑与缺失文件：Kimi Code 的 `session_index.jsonl` 是追加日志，
  删除会话写 `{"sessionId":...,"deleted":true}` 墓碑行且保留旧行（旧行 sessionDir 已删）。适配器统一按
  sessionId 取最后一行去重、跳过 deleted 与空 sessionDir、指纹与循环前过滤 `state.json` 不存在项
  （计入 `error_count`），不按 `clientKind`/`visibility` 过滤 ACP 会话（ACP 会话在 Kimi v5 索引中为
  `client_kind='acp', visibility_mask=8`，官方 `kimi session list` 有意隐藏它们，但 ACP `session/list` 可见）。
  扫描失败（Err 或 kind=error）不调 `mark_unchanged`、不刷 `adapter_state.last_scanned_at`，保留上次成功
  扫描的指纹与时间戳，返回状态 `last_scanned_at=None`（内存 `kind=error` 仍通过 `/api/status` 透出）。

- 2026-12-25 Worktree 默认位置改为项目内 `.worktree/`：替代原先的同级目录 `<仓库>-<分支>`（用户指出平铺在外部久后会和真项目混淆、难判断是否该删）。
  默认路径 `<root>/.worktree/<branch-slug>`（前端 `suggestPath`），后端 `add_worktree` 仅放行 `<root>/.worktree/` 下的子路径（`.worktree` 容器本身及 `src/` 等其他仓库内子目录仍 400），自动 `create_dir_all` 父目录；`git worktree add` 成功后幂等往 `git rev-parse --git-path info/exclude` 追加 `/.worktree/`（不能硬拼 `<root>/.git/info/exclude`，linked worktree 的 `.git` 是文件；实测写入后 `rg` 与主仓/linked worktree `git status` 均忽略该目录，不改动被跟踪的 `.gitignore`）。外部同级路径手改仍支持且行为不变；项目归集靠 `manual_roots` 最长前缀匹配归到 worktree 自身（名 `主仓名 / 分支`）。

- 2026-12-25 Worktree 卡片友好显示与安全移除：detached HEAD 的 worktree 标题从裸 8 位哈希改为「分离 HEAD / Detached HEAD · 哈希前8位」并加 `Worktree` 徽标（非主目录行），避免看起来像陌生新项目。非主目录 worktree 新增「删除」按钮（`row-delete-btn`），后端新增 `POST /api/projects/worktree/remove`：仅接受该仓库 `git worktree list` 已注册的非主工作树路径（白名单外 400、主工作树 400），执行 `git worktree remove` **不带 `--force`**（保留分支），失败 409 透传 git stderr 首行且保留目录与项目登记；成功后 `store.delete_project_meta` 清理 `projects` 表对应行（不动 chat_threads / 消息历史），防止侧栏残留幽灵项目卡片。确认弹窗明确告知删除磁盘目录、不删分支、有未提交改动会拒绝。

- 2026-12-26 换 Agent 上下文采用「资料地图 + 首轮内联主线 + 按需检索（pull）」，不再单纯扩大 `thread-history.md` 注入量：
  - **原理**：模拟独立 Agent 的关键是让它默认上下文小、但知道记忆/历史档案在哪且检索入口可靠（CodeBuddy `<memory>` + `Finding earlier context` 模式）。每换一次 Agent 都重写一份文字拷贝会层层截断丢信息且占上下文，因此改为每次切换生成指向源头的「活地图」，模型需要细节时用自带 Grep/Read 按需拉取。
  - **读时广读、写回集中**：读取侧开放项目三件套、原生规则文件、检测到的 CodeBuddy 私有记忆（`~/.codebuddy/projects/<slug>/memory` 等）、本线程文字历史与历任原生底稿、同项目历史会话索引；写入侧明确要求统一更新回 `.session-trail/` 三件套，不各写各家私有记忆（防止多次换 Agent 后记忆分叉）。
  - **内联与落库分离**：首轮发给模型的 prompt 必须内联近期主线（最近 6 条非种子消息）与三件套/地图/索引/底稿关键绝对路径（不赌模型一定读附件），但用 `context-map.md` 标记段提取到 `handoff_notes` 内存注入，DB 只落一句短接手说明 + 双系统种子附件，避免 UI 出现巨型用户气泡或下次导出滚雪球；`write_thread_history` 过滤纯系统种子消息。
  - **地图路径真实性纪律**：只列 `is_file()`/`is_dir()` 真实存在的路径（CodeBuddy 自身提示词曾给出不存在的 `<slug>/sessions/` 子目录导致扑空，本机实测 108 个 jsonl 全在 `<slug>/` 根下）；`source_locator` 不等于文本日志——Kimi 是 `state.json` 须解析到同级 `agents/*/wire.jsonl`，MiniMax/OpenCode 等 SQLite 库文件不当 Grep 目标；索引优先提供库中已缓存干净消息物化的 `.md`（对齐应用内详情弹窗的正文解析），原生 JSONL 仅作窄关键词 Grep 底稿；索引保留关联应用内对话的原生会话（`exclude_linked_threads=false`），隐藏会话不进索引，无 `project_root` 时只匹配精确 workdir 且不建记忆目录。

- 2026-12-26 子 Agent（subagent）后台图标与详情采用「专属身份 + 未收束保留到静默」，不用启发式自动收起（用户选问后未答，明确指示「改完本地安装然后关机」，按推荐默认实施）：
  - 实测依据：`kimi acp` 探针前台/后台子 agent + `claude-agent-acp` `tools.js`——Kimi `Agent` 工具 `kind="other"`、标题 `Launching (background )<type> agent: <desc>`、参数流式 `content` 为半截 JSON 参数串；Claude `Task`/`Agent` `kind="think"`、`content` 为 prompt 回显；一个子 agent 只占一个工具条目。后台子 agent（`run_in_background:true`）立即 `end_turn` 且该 ACP 工具状态永远停在 `in_progress`（子 agent 结束后 Kimi 补发的是新内部回合的 `agent_message_chunk` 汇报文本，不是该工具的 `completed`）。
  - 识别与缓存（`PostTurnActivity`）：持久 `is_subagent`/`subagent_type`/`description`/`prompt`/`run_in_background`（后续无 `rawInput` 的 update 不丢字段）；子 agent `command` 恒空；非终态 `content` 绝不进 `output`（只取 `rawOutput` 或终态 content），`[summary]…` 段抽取为干净摘要（去 `resume_hint` 尾注）。
  - 前端：子 agent 图标 `✦` + `--subagent-accent` 主题令牌（暗色覆写），悬停 `subagent_type · description`；详情弹窗改「子 Agent 任务详情」展示类型与前后台元信息、未收束如实提示（ACP 未回传终态，若下方有汇报可能已完成）、Prompt 原文（不展示参数 JSON）、「结果摘要 / 最新汇报」（`output` 空时回落 `activity.preview`，弹窗开着随轮询刷新）。后台子 agent 图标保留到整体 600s 静默收束，不用「汇报后自动收起」避免误报完成。

- 2026-12-26 回合外（post-turn）落库消息自动补进当前消息流，不再只刷横幅（用户现场实证「10:42 的回复到 14:22 发问后才显示」）：
  - 根因：Kimi 在后台任务完成时以 `prompt.steered` 结束当前 `session/prompt`（`turn.ended`）并立刻自起内部新回合（turn 2）继续干活；我们后端把 turn 1 判为 `end_turn` 关 SSE，把 turn 2 全量归入 `PostTurnActivity` 落独立 assistant 行；前端 4s 轮询 `loadChatActivity` 只更新横幅/图标/徽标，从不重拉消息列表，只有 `selectThread` 或用户发消息才拉。
  - 后端信号与顺序：`PostTurnActivity` 新增 `persisted_revision`（每次成功新增/原地更新落库 +1），`/api/chat/activity` 与 `post_turn_status` 透出 `message_id`、`persisted_revision`；收束（600s 静默）改为先在锁外 `finalize_chat_message` 终写落库、再比对 `started_at`/`last_update` 未变才从活动表移除（`flush_post_turn_activities_with_idle`），消除「活动已消失但库行未终写」窗口。
  - 前端增量补显：`selectThread` 的消息构建循环抽成共享 `renderThreadMessageList`（own 节点带 `data-message-id`，并写 `container.dataset.messagesFingerprint`）；`syncPostTurnMessagesToView` 只针对当前查看线程在 `persisted_revision`/`message_id` 变化或 `active→消失` 时调 `refreshThreadMessagesFromPostTurn`（拉 `/api/chat/thread`、按消息指纹去重后才重建 DOM），保留 `<details>` 展开态、非贴底滚动位置（贴底才跟底）与用户文字选区；`chatState.streams[threadId]` 直播进行中或切走时跳过。不调用 `selectThread` 以免重置审批卡、header 与强制滚底。

- 2026-12-26 项目「删除」语义：仅移除项目卡片归属（`projects.hidden` 墓碑），绝不删磁盘目录/代码/对话/原生会话文件：
  - 与已有「归档」（进「已归档项目」面板、归档本身）区分开：删除把 `projects.hidden=1`、`archived=0`、`pinned=0`，`resolve_project_root_filtered` 对命中墓碑根（含子目录）返回 `None`，因此该项目下所有对话与原生会话自然归入「收件箱」（`project_root=null`）且对话行完整保留；墓碑防止 `.git`/历史会话自动归集把卡片立刻重建（若只 `delete_project_meta` 删元数据行，git 根仍在磁盘、会话统计仍在，下次 `list_projects` 会立刻复活）。
  - 恢复闭环：侧栏底部新增「已移除的项目（N）」面板（`GET /api/projects` 返回 `hidden_projects`）一键「恢复」（`POST /api/projects/delete {root_path, hidden:false}`）；手动「添加项目」选同一目录也会自动 `hidden=false` 恢复。Worktree 磁盘目录删除仍走原 `/api/projects/worktree/remove`（`git worktree remove` 不带 `--force`）不变。
  - 入口：侧栏项目行右侧可见小「删除」按钮（复用 `row-delete-btn` 色系）、右键菜单末项「删除项目」（末项自动 rust 危险色）、项目工作台头部「删除项目」按钮；统一弹确认框说明不删磁盘文件、对话移入收件箱可恢复。
- 2026-12-26 Worktree 展示改为「左树子节点、右栏纯对话」，并修嵌套 worktree 归属与标题污染：
  - 展示模型：`GET /api/projects` 顶层 `projects` 只放非 linked-worktree 项目（已归档的 linked worktree 仍以顶层 `archived=true` 返回供恢复面板展示），每个 `ProjectSummary` 新增 `worktrees: Vec<WorktreeChild>` 子节点数组（含全部 `git worktree list` 的非主工作树，**含未注册进 manual meta 的 worktree**，带 `root_path/branch/head/detached/exists/各计数`）。前端左栏 `merge` 下用 `.project-children` 缩进树线 + `▾/▸` 折叠箭头（`projectState.treeCollapsed`）渲染子节点；右键与项目工作台右侧对话 Tab 顶部的巨大「Worktree 列表」卡片已移除，新建/删除/打开目录入口移到父仓头部/右键菜单与子节点菜单/按钮里。子节点右侧「删除」执行真正的 `worktree/remove`（确认框明确删目录、留分支），与主项目卡片「从列表移除（收件箱兜底可恢复）」区分。worktree 子节点头部提供「在此项目新建对话」与「删除 Worktree」。
  - 归属保持精确到 worktree 自身：`resolve_project_root_filtered` 中若嵌套 `.git`（worktree `.git` 文件）根位于外层 manual 根内部，内嵌 worktree 根优先于外层 manual 前缀，避免未单独注册的 `.worktree/<slug>` 对话被主仓 `manual` 根吞掉。`summary_for` 支持查 worktree 子节点并合成原 `ProjectSummary` 形状（`name="主仓名 / 分支"`、`git_branch` 字段不变，保住 `worktree/add`、`projects/add`、归档等旧 API 契约）；`known_project_root` 白名单同时认树内子 worktree（`/api/open-path`、memory 等接口对未注册 worktree 子节点也可用）。隐藏/已删除项目主仓与归档 worktree 的逻辑保留兼容。
  - 标题污染修复：Codex 等 agent 的 `session_info_update.title` 会把首轮 prompt 开头的注入说明 `（系统说明：…` 当标题回传，覆盖后端按用户原话设的首轮标题，使用户误以为多出陌生对话。`should_apply_session_info_title` 拒绝以系统说明前缀开头的 `title` 更新。
  - 共享机器测试隔离教训：其他 worktree 的 Codex/Orca 沙箱会在宿主机 `/tmp` 高频创建/删除 `/tmp/.git` 等挂载目标目录（采样 5 秒内反复出现又消失），导致测试里 `/tmp` 下临时目录的 `find_git_root` 偶发解析成 `/tmp` 而连锁失败（曾一轮挂 9 个测试）。验证命令用 `unshare -rm sh -c 'mount -t tmpfs tmpfs /tmp && cd desktop/src-tauri && cargo test'` 在私有挂载命名空间给测试独立 tmpfs `/tmp`：连续两轮 122/122 全绿且对宿主机与其他 agent 零影响。

- 2026-12-26 多 agent / 多 worktree 临时目录隔离方案（用户确认推荐组合）：
  - **子进程 TMPDIR 注入**：`ChatManager` 新增 `prepare_scoped_tmp_dir` / `apply_scoped_tmp_env`（FNV-1a 64 位哈希 scope 名映射到 `<data_dir>/tmp/t<hash>`，防 `../` 路径穿越，Unix 权限 0700，同时设 `TMPDIR`/`TEMP`/`TMP`），注入 ACP 线程会话启动、预建会话（`prefetch:<source>`）、one-shot（`thread:<id>`）与 polish（`polish:<workdir>`）。目录刻意放在 `data_dir/tmp` 而**不在 `/tmp` 根下**，避免向上找祖先 `.git` 时遇到 `/tmp` 根目录共享对象。回合结束不删（后台 detached 任务可能仍写），物理删除对话（`delete_thread`）时清理该线程目录；启动时 `start_background` 清一次 mtime 超 24h 的孤儿目录（`file_type().is_dir()` 不跟软链）。
  - **硬性边界说明**：`TMPDIR` 对标准库临时目录接口是进程级默认路径硬生效，但拦不住 shell/代码写死 `/tmp/xxx` 字面量，也拦不住 Codex bwrap 沙箱外壳在 `/tmp` 根建的挂载目标目录（不认 `TMPDIR`）。因此**不**默认给第三方 agent 套 `unshare`（嵌套自家沙箱兼容风险），只对测试命令推荐 `unshare -rm` 私有 `/tmp`（已写进 `AGENTS.md` user-conventions 段，位于托管 marker 之外不会被桥接覆盖）。
  - **`.git` 有效性校验**：`has_valid_dotgit`（目录型 `.git` 必须存在 `HEAD` 文件；文件型 `.git` ≤4KB 且去前导空白后以 `gitdir:` 开头），`find_git_root` 与 `is_git_workdir` 共用——Codex 沙箱留下的**无 HEAD 空 `.git` 占位目录**会被跳过继续向上找合法父仓，即使它闪现也污染不了项目归属。同时把测试里写死的 `/tmp/m-a` 字面量改为测试专属 `base` 临时目录。

- 2026-12-26 新增小米 MiMo 智能体支持，源 id 统一为 `mimo-code`（显示名 "MiMo Code"；图标用品牌橙 #ff6900 的 "MM" 字母徽标，暂不落官方 logo 文件）：
  - 数据源以 mimocode 自身解析为准：`MIMOCODE_HOME`（必须绝对路径）→ `<home>/data`，否则 `XDG_DATA_HOME`→`<xdg>/mimocode`，否则平台默认（Linux/macOS `~/.local/share/mimocode`，Windows `%LOCALAPPDATA%/mimocode`）；库为 `<data>/mimocode.db`，`MIMOCODE_DB` 可覆盖（绝对路径直接用、相对路径相对 `<data>`）。
  - 会话口径：`parent_id` 非空 = agent 内部子代理跑出来的子会话 → 不入列表；**消息数为 0 的会话也不入列表**（本应用启动时的 ACP 预建会在用户库里留下空会话行，空会话不是一次对话；用户真发消息后即正常出现）。
  - 正文口径：只取 `type=text` 且非 `synthetic` 的 part（synthetic 是 CLI 注入的 system-reminder，属系统噪声）；`message.data.role` 只认 user/assistant；无正文的消息不产出气泡。
  - 应用内对话：ACP 为主通道（`mimo acp`），one-shot `mimo run --format json` 为回退；tool_use 事件按 callID/part.id 去重（同一工具调用会重复下发）。
  - 恢复与周边：CLI 续接用 `mimo --session <id>`（launcher 白名单放行 `mimo`）；用户技能目录 `~/.config/mimocode/skills`；PATH 探测目录 `~/.mimocode/bin`；交接待办读 mimocode.db 的 todo 表（无 priority 列）。

- 2026-12-26 归档/移除项目与 Worktree 的「从硬盘删除」+ 删除前风险确认（用户需求「已经归档或者移除的项目是可以从硬盘上删除的；worktree 删除时检查未提交文件与是否合并到主分支，存在则需用户确认」）：
  - **两层语义严格区分**：项目卡片的「删除项目」继续只做 `projects.hidden=1` 墓碑（文件与对话全留，可恢复）；新增 `POST /api/projects/delete-disk { root_path, force? }` 只对**已归档或已移除**的项目生效（活动项目 409 `project_not_archived_or_removed`），入口放在左下「已归档与已移除」面板的归档/移除行「从硬盘删除」。物理删除后保留 hidden 墓碑（只墓碑、不删元数据行）防可见线程把幽灵卡片归集回来，同时 `list_projects` 的 `hidden_projects` 过滤磁盘已不存在的目录；对话与历史仍留数据库并归收件箱。
  - **Worktree 安全检查与二次确认**：新增 `GET /api/projects/worktree/check?root_path=&path=` 与 `projects::check_worktree_safety`，检查 `git status --porcelain --untracked-files=normal`（未提交/未跟踪，列前 30 行与计数）和 `git rev-list --count <主工作树当前分支/HEAD tip>..HEAD`（未合并到主分支的提交；主分支取主工作树 `symbolic-ref --short HEAD`，分离 HEAD 回退 main/master/HEAD）。`POST /api/projects/worktree/remove` 与 `delete-disk` 共用门禁：有风险且 `force!=true` 返回 409 `worktree_needs_confirmation` + `check` 结论；前端先弹常规确认，再弹风险明细（未提交文件示例 + 未合并提交数与目标分支），确认后才带 `force:true` 执行 `git worktree remove`（仅 dirty 时加 `--force`，分支保留）。检查与删除之间状态变化的竞态由 409 带最新 `check` 再确认一次兜底。
  - **整仓保护**：主工作树含 linked worktree 时禁止整仓删盘（409 `main_worktree_with_linked`），要求先逐个删 worktree；`delete-disk` 强校验绝对路径、非家目录/根/空路径，路径须命中已登记项目元数据。
  - **确认弹窗**：`.confirm-dialog p` 补 `white-space: pre-wrap; overflow-wrap: anywhere`，否则含 `\n` 的多行确认文案（目录、风险清单）会塌成一行。
  - 验证：新增 2 个后端 e2e + 更新既有 worktree remove 测试，隔离 `cargo test` 129/130（唯一失败为既有环境依赖测试）；i18n 497/497、JS 语法、真实 Chromium 点击全流程（归档删盘/移除删盘/风险 worktree 二次确认+主仓与分支保留/零 pageerror）全过。
- 2026-12-26 对话消息显示顺序与插话重复渲染修复（用户现场截图实证）：
  - **显示顺序只认落库顺序（`ORDER BY id`），不按 `created_at` 排序**：assistant 行的 `created_at` 在回合收束时被 `finalize_chat_message` 改写成「完成时刻」用于显示「完成于 + 耗时」，因此长回合一旦与中途用户插话同时收束，按 `created_at` 排序就会把 assistant 排到插话之后（用户猜测「点停止后的时间当成上面消息生成时间」完全正确）。underlay 属于本线程之前的会话视图，固定排在最前并以分割线隔开，无需按时间戳混排。
  - **直播气泡用专用标记定位而非 `:last-of-type`**：`sendSteerPrompt` 会在直播气泡后追加用户插话气泡，`#chat-messages` 的最后一个 `div` 不再是 `.chat-msg.is-streaming`，旧的 `.chat-msg.is-streaming:last-of-type` 返回 null，导致后续每个流式事件都新建气泡并把累计 `stream.blocks` 整段重复渲染到插话之后（停滞提示也变成独立 `.chat-system-note` 落在插话之后）。改为 `makeAssistantBlocksNode(streaming:true)` 写 `data-live-stream="1"`，`liveStreamBubble()` 统一锚定，error/done 时一并清除标记。
  - **系统块保留 `n`**：`Turn::record_block` 此前丢掉 `stream_stall` 的 `n`，静态重渲染变成「已 秒无流式更新」；落库块补存 `n`。
  - 验证：真实 Chromium 回放现场顺序（396 的 `created_at` 晚于 397 仍排在前、停滞提示含「已 120 秒」）+ 插话后流式事件只更新同一直播气泡且气泡在插话之前；Rust 新单测 `system_block_preserves_stall_seconds_for_static_rerender` 绿，全量 129/130（唯一失败为既有环境依赖的 `quota_avoid_tests::create_and_switch_auto_avoid_limited_agent_among_all_available`）。
- 2026-12-26 聊天正文适应宽度 + 排队插话不提前进历史：
  - 溢出根因不是正文缺 `overflow-wrap: anywhere`，而是 `.chat-msg-blocks` / `.chat-process-body` / `.chat-steps` 的 grid 隐式 `auto` 列被 `.chat-step-title { white-space: nowrap }` 的 min-content 撑到数千像素，连带整条助手消息的 `.md-body` 一起变宽。统一改 `grid-template-columns: minmax(0, 1fr)` 并给 `.chat-step`/`.chat-thought-body` 补 `min-width: 0`、思考正文补 `overflow-wrap: anywhere`；`<pre>` 代码块保留自身 `overflow-x: auto`（代码不应软折行）。
  - 插话 `/api/chat/steer` 在排队时就把用户行写进 `chat_messages`，前端又乐观追加气泡，导致「插话队列」与「聊天历史」同时出现同一条消息。改为 `SteerItem.message_id` 携带落库行 id：前端 `sendSteerPrompt` 不再乐观追加、`viewMessagesFingerprint` 与 `renderThreadMessageList` 过滤仍在 `chatState.steers` 中的 `message_id`，队列卡消费（从 `/api/chat/steers` 移除）后刷新历史显示，保证「排队中只在队列卡，消费后才进历史」。
- 2026-12-26 「项目」与「Agent 原生会话」分离，以 `projects.manual=true` 作为本软件项目的唯一真相源（用户要求「agent 本身的项目在时间线里，项目里应该是专属于我们软件的项目」）：
  - 不新增 schema 列、不迁移、不删历史数据：`load_manual_roots` 只取 `manual && !hidden` 并并入登记父仓下 `git worktree list` 的 linked worktree；`list_projects` 的 `candidate_roots` 只取 `manual && !hidden`，不再从 `sessions.workdir_normalized` / `chat_threads.workdir` 自动派生项目卡；树形分组仅由主工作树发起 worktree 子节点；`hidden_projects` 过滤 `m.hidden && m.manual` 且目录仍存在。
  - `resolve_project_root_filtered` 只认 manual 最长前缀（含内嵌 worktree 优先），未命中一律 `None` 进收件箱，避免未登记目录产生「列表无卡片、收件箱也取不到」的孤儿对话；`resolve_new_project_root` 供 `add_project` 规范化 git 子目录与恢复墓碑根。`known_project_root` 的 meta 分支要求 `m.manual`，`update_project`/`delete_project`/`delete_project_from_disk` 拒绝 `manual=0` 遗留行，防自动行继续被当成项目。
  - **例外（用户随后追加）**：从时间线点击会话并「交给其他 Agent」（`/api/chat/handoff` 与 `/api/chat/overlay`）成功后，由 `ensure_handoff_project` 把源会话工作目录显式登记为 `manual=true` 项目（经 `resolve_new_project_root` 归到 git 根或已登记根，幂等复用；响应带 `project_root`/`project_created`，前端刷新项目侧栏并提示）。这样用户主动交接的会话自然升级为本软件项目，而扫描到的历史 `/tmp` 原生会话不会自作主张生成项目卡。
  - 前端项目侧栏加范围说明 `project.scope_hint`（中英 507/507），收件箱提示同步去掉「时间线临时目录交接」旧措辞。

- 2026-12-26 测试锁教训（实证根因）：`manager::e2e_tests::make_manager` 内部会调 `setup_env` 直接 `set_var("PATH", ...)` 改进程全局 PATH——**任何调用 `make_manager` / `setup_env` 的测试必须全程持有 `E2E_MUTEX`**。本次新写的 `per_thread_tmp_dir...` 单测没拿锁就调 `make_manager`，几毫秒结束释放 `TempDir` 删掉自己的 `<home>/bin` 后，全局 PATH 残留为已删除目录，把并行跑的 `switch_agent_seed...` 测试砸出 `pick_available_agent` 候选为空 `executable not found`（本地概率低、CI 上 3 次挂 2 次）。排查方法论：本机 2 核/最小 PATH 模拟均不复现时，用临时 draft PR 分支在真实 CI 环境打 `eprintln!` 探针（打印失败瞬间 PATH 与文件元数据），一轮即定位是「PATH 指向已不存在的临时目录」，避免盲目改锁顺序猜测。临时 PR 与分支已清理。
- 2026-12-27 **界面借鉴决策：对标 Kimi Code 只取「表达层」，不引框架栈、不改 IA**（依据 `docs/kimi-code-ui-research.md`，清单见 `docs/kimi-code-ui-improvement-plan.md`）：
  - **借什么**：①工作态与叙事分离（待办/计划/子代理/Bash 进右栏 dock，聊天流只留叙事）；②结构化工具摘要 chips（读/写文件数、改动行数、路径清单，替代现在的一行文字摘要）；③上下文容量与压缩点可见（我们目前把 `[compaction-point]` 静默跳过，用户对压缩完全无感知）；④会话状态芯片（等待回答/等待权限/已中止三态）；⑤面板可折叠、可调宽、可搬家；⑥字体按用途分离（UI/正文/代码/终端）+ 字号档位。
  - **不借什么**：不引入 Vue/Tailwind/Radix/markstream/shiki（保持零依赖；代码高亮用轻量离线词法器，能力弱于 shiki 属自觉取舍）；不照搬 Kimi 的设置规模（`settings` 500 键）、插件市场、浏览器控制、电脑操作（属其 agent 能力，非本产品定位）；**不改「项目 / 时间线 / 技能」三视图结构，不动跨 agent 足迹主线**；不把 IA 改成 Kimi 的「工作区 + 会话」中心——我们是「项目 + agent + 会话」。
  - **Markdown 换血硬约束**（若将来实施）：保持「先转义、再渲染」，**不得引入未消毒的 `innerHTML` 直插**；保住「落定块不重建 DOM、尾块增量更新」的既有语义（可选中/复制不丢）；`<pre>` 内代码保留自身横向滚动，不软折行（0.2.32 教训）；高亮器必须离线内置，不引 CDN。
  - **diff 独立立项**：改动行数 / 统一 diff 需要文件内容级前后对比，当前后端只落工具标题与状态；要么从 ACP 侧补 `tool_call` 输入输出快照，要么后端对写文件类工具做前后比对——不塞进 P0-1。
  - **诚实缺省原则**：上下文容量条按「有数据才显示、无数据整条隐藏」，绝不估算、绝不显示假上限（各家 agent 的 `usage_update` 上报不一致）。
  - **本轮范围**：纯调查 + 文档，**零代码改动**；落地范围（只做 P0 还是连带 P1 三栏 dock）、排期、验收标准与后端数据契约（usage 透出、线程状态位）留到下一轮按用户拍板再排。
- 2026-12-27 **左栏图标语言决策：改用一套手写内联 SVG 描边图标，替掉全部 Unicode 字符图标**（用户追加要求「左侧栏比如项目用文件夹图标等等也可以参考下」，调研与清单见 `docs/kimi-code-ui-research.md` §2.9/§3.6 与 `docs/kimi-code-ui-improvement-plan.md` P0-7）：
  - **依据**：Kimi Code 的左栏图标是一套统一基座的描边式 SVG——`viewBox "0 0 24 24"`、`fill "none"`、`stroke "currentColor"`、`stroke-width "2"`、`stroke-linecap/linejoin "round"`，颜色继承文字色随主题变化，尺寸交给 CSS；图标名是 lucide 风格 kebab-case（folder / folder-open / folder-plus / chevron-right / chevron-down / pin / archive / inbox / terminal / files / list-todo / bot）。它的会话"表情"是唯一刻意用 emoji 的地方，且只是可选装饰。
  - **我们的实测短板**：左栏同列混着**四类视觉语言**——彩色 emoji（📄 🔗 📁）、几何块字符（▣ ▤ ▾ ▸ ●）、自造符号（⑂ ✦ ◈）、全角标点（＋）；线程行用彩色品牌 logo、项目行用单色字符块（`makeToolMark` `app.js:84` vs `app.js:2124`）；`▤` 一符两义（收件箱 / 「在项目中工作」`index.html:230`）；worktree 子节点用 `⑂` U+2442（`app.js:2159`）用户根本认不出；顶栏主题静态 `◐`（`index.html:50`）与动态三态 `◐ ☾ ☀`（`app.js:6303`）还不一致。所有字符绑定系统字体，跨 Linux/Windows/macOS 大小基线色彩都漂。
  - **决策**：①图标基座对齐 Kimi 做法（24×24 描边、currentColor、CSS 变量控尺寸与描边）；②**手写 path、零依赖、不引 CDN、不引第三方图标库**（对齐风格即可，**不抄 lucide 具体路径数据**）；③**会话条目的 agent 品牌 logo 保留**（跨 agent 足迹是我们的差异化资产），只统一 16px 尺寸与圆角，不参与字符图标替换；④图标 `aria-hidden="true"`，语义由 `title`/`aria-label` 承担；⑤正文标点类符号（`→ ≤ ≠ ∅ −`）属文字不是图标，**不动**。
  - **安全说明**：SVG 以 `innerHTML` 插入的内容是自写常量（`makeToolMark` 已有先例 `app.js:96`），与 P0-5 的"先转义再渲染"消毒约束不冲突，但需在代码注释写明，避免后人误当外部内容直插。
- 2026-12-27 **P1-2 斜杠命令 + P1-4 字体四路的实施决策**（用户拍板 P1 本轮只做这两项，P1-1 右栏 dock 与 P1-3 会话生命周期另立）：
  - **斜杠命令只认 agent 自己广播的**：ACP `available_commands_update` 的报文（kimi 实测：`{"sessionUpdate":"available_commands_update","availableCommands":[{name,description,input}]}`）由后端采集存 `ChatManager` 的 per-thread map（与 usage 同构，不落库），经 `GET /api/chat/commands?thread_id=` 透出；**agent 没广播就是空数组**，前端据此隐藏菜单并给一行"该 Agent 未提供斜杠命令"——绝不凭猜测补一份"通用命令表"。实施前先用真实 `kimi acp` 探过：确实广播（compact/status/usage/mcp/tasks/help + 技能命令），所以菜单不是死入口。
  - **命令与提及都只是文本**：随 prompt 原文下发，不新增附件语义、不改后端 prompt 组装（避免破坏交接种子与 60KB 预算逻辑）。
  - **@提及复用既有 `/api/fs/list`**（Python 版同构，无需新增后端），只插入**相对工作目录**的路径文本，不做路径转义/校验——含空格路径与 agent 解析口径的差异由 agent 承担。
  - **P1-4 字体存 localStorage 而非 `/api/settings`**：`settings.rs` 头部已写明"主题/语言属纯展示偏好，存前端 localStorage；这里只放需要后端生效的项"——字体同属展示偏好；顺带避开 Python 版根本没有 `/api/settings` 端点的 parity 缺口。
  - **字体四路的默认零变化**：`--font-ui`/`--font-body` 默认无衬线、`--font-code`/`--font-mono` 默认等宽，**默认值与改写前逐字一致** → 默认态渲染零变化；chrome 容器（顶栏/侧栏/输入区）走 `--font-ui` 的规则放在 body 之后、各具体规则之前，后写的等宽/标题规则照旧覆盖它。映射微调：原计划把"等宽标签"归 `--font-code`，实测会让 40+ 条小号标签跟着"代码字体"变；改为归 `--font-mono`（等宽/技术字路线），既保住零变化也让"等宽字体"这一档有实际作用、终端字体不成为死旋钮。
  - **字号五档** 90%/95%/100%/110%/125%，实现为 `--font-scale` 乘子：244 处 `font-size: Npx` 机械改写为 `calc(Npx * var(--font-scale))`，小于 10px 的用 `max(9px, …)` 兜底（最小档也不至于不可读），两处 `clamp()` 两端同样缩放。改写前后声明数必须相等（244=244）。
- 2026-12-27 **CSP 首帧内联脚本的修法：补 sha256 白名单，不外置脚本、不放开 unsafe-inline**（用户拍板）：
  - **问题**：`index.html` 里唯一那段内联脚本（首帧前解析 `session-trail.theme`/`session-trail.lang`）自 0.2.9（e9e21a8）起就被两端 CSP 的 `script-src 'self'` 拦死——暗色用户首帧闪白、`<html lang>` 首解析不正确。取证：Chromium 报出的 CSP 哈希与该脚本内容哈希**逐字节吻合**，确认被拦的就是它。
  - **决策**：两端 CSP 的 `script-src` 补该脚本的 `sha256-…`（Rust `server/embed.rs` 的 `CONTENT_SECURITY_POLICY` 与 Python `server.py` 字面量**必须逐字一致**），**不放 `unsafe-inline`**（削弱安全策略），**不外置脚本**（避免为一次本机请求增加阻塞链路）。
  - **配套兜底**：①仓库根新增 `.gitattributes` 把 `static/*.html|js|css` 固定 LF——哈希按字节算，Windows 检出 CRLF 会让哈希失配、缺陷静默复发；②新增守卫单测：从 `index.html` 重算内联脚本 sha256，断言 Rust CSP、Python CSP 均放行该哈希、且内联脚本**恰好 1 段**（多了会让哈希表失效）——漂移即红。
  - **favicon**：桌面应用/托盘图标 `desktop/src-tauri/icons/icon.png` 复制为 `static/favicon.png`（Python 版直读 `static/`，必须放那儿才两端同构），Rust 加 `/favicon.png` 路由、Python 加 `_static` 分支、`index.html` 补 `<link rel="icon">`——浏览器因此不再自动请求 `/favicon.ico`。
- 2026-12-27 **P0 批次实施决策（Kimi Code 对照清单落地）**：
  - **usage 字段契约**：`AcpUsage { used: Option<u64>, size: Option<u64> }`，由 `parse_usage()` 从 ACP `usage_update` 解析——已用量容错 `used` / `totalTokens` / `total_tokens` / `input+output+cache` 求和；上限取 `size` / `contextSize` / `maxTokens` / `max_tokens`。**只认 agent 明确上报的数字**：解析不出就整个字段缺省（不是 null、不是 0），前端据此整条隐藏容量条；只有 used 没有上限时显示用量但**不画条也不编上限**。
  - **usage 只存进程内 per-thread map**（`ChatManager.usage: Mutex<HashMap<String, AcpUsage>>`），不写库——上下文用量是实时态，落库会带来「重启后显示陈旧用量」的谎报。
  - **工具 chips 只用现有可得事实**（kind 计数 + 失败数）：改动行数与路径清单需要文件内容级前后对比，后端目前只落工具标题与状态，**独立立项**不塞进 P0-1。
  - **会话状态芯片证据驱动**：只呈现有证据的四态（等待权限 / 后台运行 / 已中止 / 失败）；「等待回答」需后端新增线程状态字段，**当前不臆造**；回合结局由前端 `chatState.outcome` 依据 done 事件的 `cancelled` 字段与 error 记录。
  - **目录信任**：只存本机 localStorage（`session-trail.trusted-dirs`），前缀继承（信任父目录则子目录免问），不上传不落库；`createThread()` 时触发确认。
  - **Markdown 引擎重写为「单趟扫描 + 逐段转义」**：行内规则一趟扫描处理（代码/链接/图片/粗斜体/删除线），整段取出后只转义其内容，避免占位符与二次处理冲突；链接只放行 http/https/mailto，其余按纯文本渲染；代码块复制/折叠走**事件委托**（流式重绘会重建代码块 DOM，元素级监听器会丢）。
  - **图标基座**：24×24 描边、`fill:none`、`stroke:currentColor`、`stroke-width:2`、round cap/join，尺寸与描边走 CSS 变量；**手写 path，零依赖，不抄 lucide 路径数据**；SVG 以 `innerHTML` 插入的是自写常量（已在代码注释写明，与「先转义再渲染」消毒约束不冲突）。
  - **既有 CSP 缺陷的处置**：验收发现 `index.html` 的首帧主题/语言内联脚本自 0.2.9（e9e21a8）起就被 `script-src 'self'` 拦死（CSP 报出的 sha256 与该脚本内容哈希逐字节吻合，已实证）。属**既有缺陷、与本轮无关**，且改 CSP 涉及安全策略取舍，**本轮不擅自修改**，仅记录并留给用户拍板（可选方案：给 CSP 补该脚本的 sha256，或把主题解析移入外链 app.js）。
- 2026-12-27 **P1-3 会话生命周期 + P1-1 右栏 dock 的实施决策**（用户拍板：P1-3 做「置顶分组 / emoji / 分页」三项，「复制链接 / fork / 已读未读」三项都不跟；P1-1 做精简三页签版「待办 / 用量 / 后台」，默认折叠不动主网格）：
  - **置顶是「标记」不是「搬家」**：置顶线程仍留在原项目位置（行首带 pin 图标），左栏另设「置顶对话」分区做跨项目汇总。Kimi 是"移走"，我们选"标记+汇总"，避免会话凭空消失、也贴合"项目为中心"的 IA。列表排序 `pinned DESC, updated_at DESC`（置顶置前，组内仍按最近活动）。
  - **emoji 是纯装饰**：固定 32 个 emoji 的自写网格（**不引 emoji-picker 库**），后端限长 ≤4 字符 + 拒控制字符（400），前端一律 `textContent` 渲染；对齐 Kimi `sidebar.setEmoji` 的取舍（唯一刻意用 emoji 的地方，且不影响功能识别）。
  - **分页落在「项目工作台 → 对话」列表而非左栏**：左栏项目树需要全量线程做分组与标题搜索；工作台对话列表才是真正的 DOM 热点。两条路径**必须是两份独立 state**（`chatState.threads` 全量摘要 / `chatState.projectThreads` 分页明细）。踩坑：置顶菜单拿的是分页列表里的对象，只改它会让左栏「置顶对话」分区不出现（要刷新才对）——补 `applyThreadMeta()` 同步两份 state 才修好。
  - **`project_root` 是派生值 ⇒ 分页只能在 API 层做**：它按 workdir 反查项目，SQL 侧不可直接过滤；`list_threads_page()` 先按 SQL 排序取全量再在内存切片，**收益在响应体积与 DOM 节点数，不是数据库层分页**，对外不得宣称后者。无参数请求保持与改前完全一致（全量 + 现有富化），左栏与搜索路径零回归。
  - **新增能力开关 `status.thread_meta`**（Rust 端 true）统管置顶/emoji 两个 Rust 专属端点；Python 端**零改动**，走既有 `session_actions`/`thread_actions`/`project_actions` 的降级范式（见本文件 2026-12-05 条）。Python 端是否严格同构仍留待拍板。
  - **线程不存在沿用同文件既有约定**：409 + 稳定 code `thread_not_found`（`error_code_for` 已映射），不新造 404 通道。
  - **右栏 dock 不改 `.shell-chat` 网格**：dock 是 `.chat-area` 内的绝对定位右栏，展开时 `.chat-area.has-dock { padding-right: 300px }` 让位——**不包裹 `.chat-area` 子元素** ⇒ 折叠态像素级不变，0.2.7「两视图几何差值全部为 0」不变量不受威胁（实测差值全 0）。窄屏（≤1000px）改为对话区下方整宽面板。
  - **dock 三页签只用现成数据**：待办＝项目级 TASKS.md **只读**（写操作仍只在项目工作台，避免两处写同一文件）、用量＝P0-2 的 `usage`、后台＝`/api/chat/activity` 的工具清单（复用 `bgToolIcon`/`bgToolStatusBadge`）。Kimi 的「计划 Plan」页签**不做**——ACP 无 plan 协议（`acp.rs` 内 grep `plan|todo|subagent` 零命中），无数据源不造。
  - **进程纪律（新增）**：停隔离实例必须按精确 PID，禁止 `ps | grep <进程名> | xargs kill` 这类按进程名宽匹配——已安装桌面端二进制与测试实例同名，宽匹配会一并 SIGTERM 掉用户正在用的应用（本次已发生一次：uTools 2 秒后自动拉起，desktop.log 无 panic/segfault、只有干净的启动序列）。
- 2026-12-27 **桌面通知署名规则（实测钉死，12 组探针对照）**：
  - Deepin/DDE 通知服务由 **dde-shell** 持有（`org.deepin.dde.Notification1` + `org.freedesktop.Notifications`，`GetServerInformation` → `DeepinNotifications/Deepin/3.0/1.2`），**不是 uTools**；通知历史落 `~/.local/share/deepin/org.deepin.dde-shell/data.db` 的 `notifications2` 表，调查通知署名直接查这张表即可（表有 AppName/AppId/Icon 列）。
  - **`app_name` 是唯一的署名决定字段**，必须等于**已安装 .desktop 文件的 basename**（我们的是 `session-trail-desktop`）。`app_icon` 只影响图标回退、`desktop-entry` hint **完全不参与署名判定**——两者都救不了错的 `app_name`。
  - `app_name` 查不到时，dde-shell 回退到**发送进程所属的应用**（由应用管理器 AM 按 **cgroup** 反查，journal 有 `Identify from AM failed: can't find application:<unit>`）。我们整个进程树在 `app-DDE-utools@….service` 里，故回退目标恰好是 uTools。
  - **决策：通知 app_id 与桌面项 id 绑定，不再各自硬编码。** `notify.rs` 用 `const APP_ID = "session-trail-desktop"`，并加测试从 `package.sh` 解析 .desktop 文件名断言一致——桌面项改名而通知没跟着改会静默把署名改回别的应用，这是本次事故的根因形态，必须被测试钉住。
  - **推论（勿再误判）**：通知署名与「用 uTools 启动」**无因果关系**。uTools 启动只是让「查不到就回退」的落点恰好是 uTools；换任何启动方式，同样的错 `app_name` 都会回退成另一个应用名。修 `app_name` 才是根治。
- 2026-12-27 **事实更正（append-only 更正旧表述）**：此前 PROJECT.md / DECISIONS.md 里写的「uTools 2 秒后自动拉起」**不准确**——用户 2026-12-27 明确澄清：桌面端是**他自己用 uTools 手动启动的**，并非被 uTools 自动拉起（当时的快速重启只是用户手动重开）。此前基于「自动拉起」的推断一律作废。
- 2026-12-27 **插话队列撤回的语义边界（用户要求「撤回插话队列中的消息」）**：
  - **只有尚未下发给 agent 的本地排队项（kind=queue_turn）可撤回**；已发给 agent 的（native_steer / native_prompt）一律拒（409 + `steer_already_sent`）。理由：撤回的语义是"这句话没发生过"，而消息进了 agent 手里后说没发生过是撒谎——宁可明确拒绝，不给假成功。
  - **撤回必须连带删除已落库的用户消息行**：`send_steer` 入队时就把 user 消息写库了（前端靠 `pendingSteerMessageIds` 把它挡在历史外，只在队列卡里显示）。只删内存队列项会让历史里留下"说过但没发"的话——这与本项目"落库即事实"的既有纪律（2026-12-05「流式内容只存内存等于没存」）直接冲突。**新增 `store::delete_message` 单行删除**，**不复用 `delete_messages_from`**（后者是"回滚重问"语义，会连带清掉后续回答，误用会毁掉真实历史）。
  - **状态芯片与撤回按钮的可见性用同一判据**（kind==queue_turn && state==queued）：已发出态不给按钮，避免用户点了才发现不能撤。
  - **前端撤回后必须 `selectThread` 重拉消息流**：撤掉的是库里的一行，不重拉的话刷新前页面仍留着那条用户气泡。
  - Python 端零改动（Python 版已停维护、无 steer 能力），前端按既有能力开关范式自然降级。
- 2026-12-27 **插话不设独立按钮，回车即插话（用户拍板）**：
  - 此前实现的真相：回车**一直就是**插话（`sendPrompt()` 按有无活动流分流到 `sendSteerPrompt()`），「插话」按钮只是把发送按钮文案切成 `chat.steer_send` 并与停止按钮并排——**同一件事两个入口**，且按钮位置随状态跳变。
  - **决策：回合在跑时隐藏发送按钮，只留停止**；插话的唯一入口是输入框回车。**占位文案必须自己说清楚当下的语义**（跑时「回车插话给 {agent}…」，空闲时「发送消息到 {agent}…」）——撤掉按钮后，文案是用户唯一能知道"回车会干什么"的线索，缺了就等于把功能藏起来。
  - **顺带删除已无引用的 i18n 键 `chat.steer_send`**（中英各一），不留死键。
  - 与 P1-2 斜杠命令/@提及的 `bindSuggest()` 共存不冲突：建议菜单打开时其 Enter/Tab 分支先 `preventDefault()` 并 `return`，不会误触发发送。
- 2026-12-27 **Python 版彻底退出交付范围（用户拍板）**：
  - 用户原话：「python版我们不是不用了嘛，我们已经完全转到rust版本了」——此前待拍板的「Python 端是否严格同构」项**作废**，不再需要用户裁决。
  - 已写好的 Python 端 P1-2 斜杠命令同构实现**保留并随该批次提交**（用户选择「保留已验证成果」），但后续 Rust 专属能力（置顶 / emoji / 分页 / dock / 撤回）**不再要求 Python 端跟进**。
  - 推论：本项目后续发版与功能推进以 Rust 桌面版为唯一交付目标，Python 端视为遗留实现。
- 2026-12-27 **提交与发版策略改为「分批提交 + 打 tag」（用户拍板）**：
  - 此前多轮默认「不提交、不推送、不打 tag」的约定被用户明确推翻。
  - 桌面版 tag 命名沿用既有约定 `desktop-vX.Y.Z`：`release.yml` 按 `desktop-v*` 触发 CI 构建 Linux deb + Windows NSIS + macOS DMG 并创建公开 Release；应用内更新检查只认 `desktop-` 前缀，Python 版裸 `vX.Y.Z` 不受影响。
  - 本次 tag `desktop-v0.2.41`；同时推送 main（此前已领先 origin/main 3 个提交）。

- 2026-12-27 **Python 版彻底退场（用户拍板「python版我们不是不用了嘛，我们已经完全转到rust版本了」）**：
  - 仓库自此**只有 Rust 桌面版一条交付线**：删除 Python 实现（38 个 .py）、打包元数据（pyproject.toml / MANIFEST.in）、历史上误提交的构建残留（src 下的 __pycache__/*.pyc 与 *.egg-info、build/、dist/ 旧 whl）与 scripts/detect_windows_paths.py（独立 Windows 路径探测器，一并删让仓库零 Python——其当年探测结论早已并入 Rust 适配器的候选目录，已用 git grep 确认无跟踪文件引用它）。
  - **前端源从 Python 包目录迁到 desktop/src-tauri/ui/ 并入版本库**（原为 build.rs 每次构建从 src/session_trail/static/ 拷贝）——仓库从「两份前端」变「一份」，Python 一删构建即 panic 的隐患随之消除；tauri.conf.json 的 frontendDist 已是该路径，Tauri 配置零改动；build.rs 改为只做存在性校验 + ui/ 内容哈希注入（保留 0.2.8「前端改了不重编」的修复机制：rust-embed 属宏展开期行为，cargo 不追踪其内容变化）。.gitignore 清空全部 Python 条目；.gitattributes 的 LF 规则改指新路径（CSP 内联脚本 sha256 按字节算，LF 必须锁死）。
  - **parity 校验从「两版对拍」改为「Rust 版对拍黄金期望值」**：原 scripts/parity_check.sh 靠 PYTHONPATH=src python3 -m session_trail 起 Python 版，Python 退场后必坏（CI 的 smoke 步骤正调它）；fixture 原样搬进 Rust 单测（scanner::tests::parity_fixture_scan_matches_expected_sessions），四条跳过规则（删除墓碑、陈旧目录、子代理会话 parent_id、0 消息空会话）与 synthetic 正文一并守住；mimo 适配器 with_root 提升为 pub(crate)，避免测试依赖进程级 XDG_DATA_HOME / MIMOCODE_DB 环境变量。
  - Rust 源码注释里的「对齐 Python 语义」等历史对照说明**保留**（它们记录行为出处，不含任何 Python 代码，不值得为措辞制造大 diff）；README 中英改为「Rust 单一交付」表述，docs/ 四份历史设计文档加存档抬头。
  - 遗留分支 rust / pyapp-launchers（均已并入 main）与旧 tag v0.9.12 **不动**——删除属破坏性且用户未要求。

- 2026-12-27 **聊天里的文件路径变链接 + 点开即打开（用户要求「聊天中的文件路径都以链接显示，让用户可以点击打开」）**：
  - **识别规则取「保守」而非「全」**：只认绝对路径（`/…`）、家目录（`~/…`）、Windows 盘符（`C:\…`）、显式相对（`./…` `../…`）、带扩展名的相对路径（`src/main.rs`）、带行号的裸文件名（`app.js:5111`，行号显示在链接外）。**URL（`://`）、协议相对地址、`and/or`、`Node.js` 一律不认**——宁可漏判，也别把普通词/产品名变成点开就点开的链接。带空格的路径也不认（切词会把 `My Documents/x.md` 切坏）。
  - **相对路径的基准必须是服务端真值**：按**该线程的工作目录**解析（后端从库里查 `chat_threads.workdir`），前端只传 thread_id，**不接受前端传来的基准目录**——否则等于让页面任意指定打开位置。
  - **「打开」不等于「执行」**：`.desktop/.exe/.bat/.cmd/.com/.scr/.msi/.msc/.lnk/.app/.appimage/.sh/.bash/.zsh/.fish/.ps1/.jar` 一律拒绝打开（403 `file_open_blocked`）——聊天正文是 agent 产出的（可能含注入内容），点链接就等于跑代码是不可接受的风险面；且 `.desktop` 会被桌面环境当应用条目直接执行，Windows 的 `.exe/.bat` 双击即运行，某些系统把 `.sh` 交给终端执行，macOS 的 `.app` 同理。
  - **文件不存在就如实报错**（404 `file_not_found`），不谎称已打开；相对路径无基准时报 `file_path_unresolved`（不猜目录）；成功则回显解析后的**绝对路径**（用户看到的是真被打开的那个）。
  - 识别只作用于**行内文本**（`markdownInline` 的普通文本段，含粗体/斜体/删除线内）；**行内代码与围栏代码块保持字面量**——代码块里的路径不变链接（代码是引文，不是引用）。
  - 识别与打开**分离**：前端只负责「认出并渲染成 data-path 链接」，路径能否打开由后端裁决（存在性、可执行类型、基准目录）——前端不猜能不能开。

- 2026-12-27 **剪贴板图片与图片缩略图（用户反馈「粘贴剪贴板图片没反应」+「拖入/粘贴的图片要缩略图」）**：
  - **剪贴板里的图片只在 `clipboardData.items` 里**：Chromium 粘贴截屏/复制的图片时 `clipboardData.files` 是空的，只有 items 里的 image/* 项才有内容（`getAsFile()`）。这是浏览器行为，绕不开——**取图片必须走 items，files 只作兜底**；只读 files 的实现等于「粘贴静默失败」。
  - **剪贴板图片必须起名**：它们多半叫 `image.png`，多张同名会让 agent 那边分不清哪张是哪张 → 统一改成 `pasted-<日期>-<时间>-<序号>.<扩展名>`。
  - **拖入的文件只留一份附件**：Chrome 拖入时同一批文件既出现在 items(File) 又出现在 uri-list(file:// 路径)，两边都收会变成「一个文件两个附件」。已收下内容的图片不再重复收路径引用；**但超大文件（>6MB 被拒收）仍保留路径引用**——否则用户拖的东西会凭空消失。
  - **缩略图走 object URL，不做内存副本**：34px 的缩略图没必要把整张图 base64 一遍；附件移除/切换/发送时回收 URL（重新渲染会按需重建，不漏）。
  - **消息里的图片要带 key 头取回**：`/api/chat/file` 走鉴权，而 `<img src>` 带不了 `X-Session-Trail-Key` 头 → 直连永远是 403，**图片一直是坏图**。改为 fetch + blob URL；**CSP 的 `img-src` 必须放行 `blob:`**（不放行则图片被 CSP 拦掉、只留碎图标）。
  - **取不到图时给占位**：`.chat-msg-image.is-broken` 用虚线边框占位，别在正文里留一个碎图标。
- 2026-12-27 **图片本体内联给 agent，而不是只给路径（用户问「这个是不是这样调整下显示更合理些？」）**：
  - **问题不是排版，是"我们只给了路径"**：agent 侧看到同一个图片两遍——「[附件文件] - /path/x.png」与「Referenced resource: x.png (file:///path/x.png)」。ACP 里图片走的是 `resource_link`，agent 手里只有一个引用，得自己再去打开文件才知道图里是什么；「[附件文件]」文本行又把同一个路径说了一遍，于是同一个文件两种表示、看起来像两个附件。
  - **能力由 agent 自己声明，不靠猜**：ACP initialize 响应里的 `agentCapabilities.promptCapabilities.image` 为真才表示它能吃图片本体（真机探针：kimi / codebuddy / mimo / opencode 全为 true）。**不支持的 agent 收到 image 块可能直接忽略或报错**，所以内联必须按能力开关，不能一刀切。
  - **内联后不再发同名 resource_link**：两份表示说的是同一个文件，说两遍只会让人误会；而**路径文本行必须保留**——agent 可能还要按路径去操作那个文件（改名、移动、引用它做别的）。
  - **回退条件从严**：agent 不支持 / 附件不是图片 / 读不到文件 / 超过 4MB → 一律退回 `resource_link`，并补上 ACP 的可选字段 `mimeType`（原来不带，agent 只能从扩展名猜那是不是图）。
  - **base64 只在构造 prompt 时生成一次**，不落库、不进消息流；超 4MB 直接不内联（免得几 MB 的 base64 塞进 session/prompt）。
  - **codebuddy 的 steer 通道只收文本块** → 该通道传 `inline_images=false`，图片仍以路径行送达；不能因为主通道支持图片就给不支持的通道发 image 块。
- 2026-12-27 **插话进聊天历史的时机与位置（用户澄清截图：箭头从「插话队列」卡指向消息流）**：
  - **用户的判据是「已经被大模型使用了」**：插话不能永远待在队列卡里——它一旦交到 agent 手里，就该是聊天历史里的一条消息，且**之后的模型回复排在它后面**。队列卡画在输入框上方，只要插话留在那儿，视觉上它就永远排在模型回复之后（用户现场截图正是如此）。
  - **「是否已下发」比「是否已消费」更早也更准**：交付状态（`sending`＝已发给 agent、`dispatched`＝已作为下一轮发出）就说明 agent 手里有它了，不必等消费回执；徽标会如实区分「已发给 Agent」与「Agent 已接收 · 时间」，不谎称已消费。
  - **可见与排队是互斥的**：已下发的插话进历史，就不能同时留在队列卡里——同一个内容出现两次正是用户反复在意的毛病（附件重复、路径重复）。队列卡只留「还没下发给 agent」的。
  - **刷新触发要看状态，不只看队列项 id**：队列项从「排队」变成「已下发」时 id 没变，只比 id 就不会触发重排，徽标会停在旧状态。用「id + 状态」指纹。
  - **回合进行中也要能重排消息流**，否则直播气泡会把插话压到后面；重排办法是**摘下直播期间的临时节点再原样接回**，不是重建——重建会打断打字机动画与增量更新。临时节点要用**明确白名单**（直播气泡/打字指示/系统提示条/错误条），不能用「非消息节点都保留」：视图分割线与压缩点提示也是非消息节点，保留会变两份。
  - **顺序不必后端改**：消息流本就按真实时间排（user 按发送时刻、assistant 按完成时刻），插话按发出的那一刻落位就自然满足「之后的回复在它后面」。

- 2026-12-27 **协议事实优先于启发式推断（ACP background 列表接进「后台运行条」，ACP v2 规范对齐 P0-3）**：
  - **agent 说了就照 agent 说的，没说才用推断**：协议上报了 `background` 列表 → 列表就是事实（规范：快照语义，`[]` 表示明确没有）；没上报（`null`）→ **不能当成「没有后台工作」**，退回「未收束工具」的推断，并在界面明说依据（meta 写「未收到 agent 上报的工作列表（按未收束工具推断）」）。两条来源混着用就是撒谎。
  - **「没上报」与「明确为空」必须分得开**：Rust 侧用 `Option<Vec<…>>` 建模（`None`=未上报，`Some(vec![])`=明确为空），文案与界面都按这个区分——把未知说成空，等于替 agent 编了一个结论。
  - **事实必须事件驱动地讲出来，不能等巡检**：agent 的终态 `state_update` 与 `session/prompt` 响应只差几毫秒，15s 一轮的巡检几乎必然错过那个窗口——审计在生产日志里统计到「已陈述协议态」**0** 次命中（同期「回合外活动」47 次），协议事实等于死代码。改成**收到 `state_update` 立刻陈述**，巡检只负责「已上报状态时不再叠一层猜谜」。
  - **同一状态不重复陈述**：签名 = 相位 + 后台工作列表 + stopReason，**列表变了签名就变**（规范要求 agent 在列表变化时重发状态，那是新快照）；再叠一层「文案相同就不重复说」，避免刷屏。
  - **状态变化要落库，刷新后仍在**：回合内走 `turn.emit`（system 块，随回合落库），回合外记进回合外活动（随回合外内容落库）。事实只在内存里飘着等于没说过。
  - **后台列表项要认全方言**：v2 扁平 `{"type":"tool_call","toolCallId":…}`、v1 包装 `{"ToolCall":{…}}`、子会话 `{"type":"subagent","sessionId":…}`（子会话用 sessionId 标识，之前解析成空 id + 空标签，界面上是空名字）。未知类型照样算一项（规范：未知项不使列表失效）。
  - **协议项与推断项的 id 空间隔离**：协议项 id 加 `d:` 前缀——否则协议的 toolCallId 与推断项的 toolCallId 会互相覆盖图标。
  - **协议项的详情弹窗不能误报「已结束」**：详情弹窗原本只在「未收束工具」里找，找不到就判定已结束——协议项不在那儿，会被误标成已结算。查找范围要并上协议项。

- 2026-12-27 **agent 给的事实要接住，而不是只接住一半（ACP v2 plan / config 接进界面）**：
  - **agent 上报的状态就是界面的事实来源**：计划（`plan_update`）与配置（`config_option_update`）都是 agent 明确说的，不是我们猜的。此前我们只在建连时取一次 `configOptions`，之后 agent 改了模型/模式，界面就一直显示旧值——那不是「缓存」，是**过期**。
  - **「整体替换」是规范语义，不能当增量补丁**：`config_option_update` 每次带**完整列表**；`plan_update` 每次换**整份**计划（连 `type` 从 items 变成 markdown 也是替换）。按增量处理就会出现新旧混在一起的鬼内容。
  - **未知的东西要留原样，不要丢**：未知 plan type、未知 entry status/priority 原样保留并照原样显示（规范允许 `_` 前缀的自定义值）；丢掉了就等于替 agent 编了一个「没有」。
  - **未知的 planId 必须忽略**：`plan_removed` 带不存在的 id 时什么都不做（规范明写），更不能顺手删掉别的计划。
  - **界面要知道数据变了**：计划/配置变化都经回合事件流推 `plan` / `config` 事件，界面按需重拉——不做全量轮询，也不让用户手动刷新才看得到 agent 的新状态。
  - **计划与项目待办是两件事**：dock 的「待办」读项目 `TASKS.md`（人来维护），「计划」读 agent 上报的 plan（agent 自己说的）；两者不互相顶替。
  - **markdown 计划按原文渲染**：`type=markdown` 的计划正文是 Markdown 全文，规范说「用 content 展示，与能不能打开那个文件无关」——界面渲染正文，`path` 只是可选信息。

- 2026-12-27 **子会话的更新不能记到父会话头上（ACP v2 子会话归属）**：
  - **状态是会话级的，不是线程级的**：子会话的 state_update、工具调用、计划、配置、用量、正文都不是父会话的。父的计划页被子的计划顶替、模型胶囊被子的模型改写、父子同名的 `call_001` 互相覆盖——都是把子会话的事实说成父会话的事实。
  - **判据是「已登记的子会话」，不是「id 不等于根会话 id」**：规范要求 agent 先发 `subagent_update` 登记、再发带子 sessionId 的更新，所以登记过就是子会话；没登记过的 id 一律当根会话处理。理由是现实里 agent 会用跟 session/new 不同的 id 回报更新（实测就有），按「id 不同即子会话」会把父会话自己的内容吞掉——宁可混在父会话里，也不要凭空丢掉 agent 明明发了的东西。
  - **补丁语义要照规范做三态**：省略 = 不变、null = 清空、有值 = 整体替换。`capabilities` 整体替换不合并（`{}` 与 `null` 都等于什么都不允许）；`state` 整体替换，清空 = 「没有已确认的状态」，**不是** idle。
  - **unknown 态要单独认**：`Unreported`（agent 从没说过）和 `Unknown`（agent 明说「我观察不到了」）是两件事，签名、文案、界面都得分开——把 unknown 说成 idle 是替 agent 编了一个结论。
  - **会话间消息按外层 sessionId 归属**：那是消息所属的会话记录。落在根会话上的进消息流，但必须如实标出发送方/接收方，**不能显示成用户消息**（用户没说过那些话）；落在子会话上的记在子会话上。
  - **子会话的内容不并进父会话正文**：规范允许客户端不提供专门的子会话视图，但不能把子会话的话当成父会话说的。我们的做法是：父会话只显示自己的内容，子会话的内容在「子会话」页里如实展示。
  - **复用的预建会话必须挂更新回调**：预建阶段「更新即弃」是因为那时还没有线程；一旦绑定到线程，这条通道的更新就得归到这个线程——漏挂的后果是整个回合的正文/工具被静默丢弃（用户看到的是空白回复）。

- 2026-12-27 **回合还在跑就别插「像故障」的提示（静默巡检改口径）**：
  - **「进程活着但安静」不是故障**：长命令、后台任务期间 agent 本来就可能几分钟不说话。回合没结束就说明这轮还在跑——界面上一个转着的圈就够了，用户自己知道会等。
  - **提示的措辞比提示本身更要命**：原来的「已 120 秒无流式内容；未完成工具 N 项：…；该 agent 未上报会话状态，当前状态未知」读起来像诊断书，用户会以为坏了。**「状态未知」这类词不要往用户面前放**——agent 没上报状态是我们的观测边界，不是用户的故障。
  - **事实与打扰分开**：客观观测（静默时长、未收束工具、进程存活）继续写日志（排障口径要用），只是不再插进对话流；只有 agent 进程真的退了才提示，那才是故障。
  - **常驻状态条代替瞬时提示**：回合进行中界面底部常驻「◐ 运行中 + 已运行时长」，直到回合结束才撤——与参考客户端同构。原来的打字指示器在每个事件到达时就被撤掉，agent 一安静界面就空了（这才是「像故障」的真正来源）。
  - **事件到达 ≠ 回合结束**：流式更新只是回合里的一个事件，不能拿它当「这一轮结束了」的信号。
- 2026-12-27 左侧面板紧凑化取舍：侧栏项目行不显示对话数与介绍文字（范围说明、收件箱说明），「最后活跃」类时间戳元信息只在悬停 tooltip 显示、不占行内空间；功能徽标（待审批/后台运行中）保持即时可见。路径行保留（截断显示、悬停看全路径）——它是项目身份不是介绍文字。工作台（右侧）的计数与说明不受影响。
- 2026-12-27 左栏树形展开的表达：不用独立展开箭头按钮，父项目图标即开关（folder-open=展开 / folder=收起）；worktree 子项图标必须落在父图标右侧（与父标题文字对齐）——图标位置错位会把父子读成并列。子树左缘的虚线引导线保留。
- 2026-12-27 消息流「直播沉底」规则的适用范围：只对当前回合（该线程有活跃 stream）的 checkpoint 行生效；中断/重试遗留的未收束残行按时间排回原位——残行的 `duration_ms` 永远为空（`reset_persist_row` 脱钩后不再收束），不能拿它当「还在直播」的判据，否则旧回复会永远沉到新消息下面。
- 2026-12-31 跨 agent 位置索引的落点与边界：
  - **索引是生成物，不是记忆**：`.session-trail/agent-index.md` 由程序从索引库反查生成、可随时重建；不进 PROJECT/DECISIONS/TASKS 三件套的可编辑白名单（那三份是人手写的真相源，混进生成物会让人不敢改）。
  - **路径只来自索引库，不猜 slug**：各家 agent 的项目目录规则互不相同（codebuddy 路径连字符化、kimi `wd_<hash>`、codex 日期分层），猜必错；一律用 `sessions` 表里的真实 `source_locator` 反推父目录，codebuddy/claude 的私有记忆目录才用 `codebuddy_slug` 精确推导，且**存在性探测后才列**——不存在就不写，宁可少写不可编造。
  - **未登记目录不落文件**：索引只写进已登记项目根的 `.session-trail/`；普通目录（家目录、未归属目录）只读扫描、只报真实路径，绝不建目录建文件。
  - **main 与 ui 是两份实现，不共用代码**：ui 落后 main 90 个提交、布局不同（Python 线已删、前端路径不同），整体 merge 会打回 main 的新布局；按 main 结构重新移植，宁可重复也不整体 merge。ui 版独有的 Python 同构与 `agent_chain_json` 列不移植（main 的 `OutgoingSession` 已覆盖其作用）。
  - **两个模块的分工**：`chat/context_map` 管**线程级**换 agent 交接（上一任原生底稿 + 本项目历史会话检索索引）；`agent_index` 管**项目级**位置表（各 agent 的原生记忆目录 + 历史存放目录）。项目首轮 / 交接 / 视图共用同一份 `.session-trail/agent-index.md`。
- 2026-12-31 工具行入参的展示口径：**过程块工具行要能看到「具体跑了什么」**（用户：「参数可能更关键，比如 bash，我并不知道具体运行了什么」）。取舍：入参摘要（`tool_args_summary`）落块——bash 的 `command` 直给原文，其余结构化入参折紧凑 JSON，超 300 字符截断（防单行撑爆界面）；**完整入参仍留在 `detail.raw_input`**，详情弹窗可见全量，摘要与全量各司其职。旧消息没有 `args` 字段就**不渲染参数行、也不回填**——历史块是既成事实，不为展示去改写旧数据。

- 2027-01-01 **产品与 UI 架构方向修订（用户明确批准「之前某些决策可能不对，按大师建议修改」；本条只变更目标决策，业务代码尚未实施）**：
  - **权威配套文档**：设计规格 `docs/superpowers/specs/2027-01-01-ui-ux-improvement-design.md`（已推翻重写，废止同路径第一版）与总实施路线图 `docs/superpowers/plans/2027-01-01-ui-ux-improvement.md` + 同目录 5 份可独立验收的批次子计划（严格按批次 0→1→2→3→4 串行，共 20 个 TDD 任务）。实施完成并验收后须另追加一条「已落地事实记录」（附 commit 区间与测试结果），不得改写本条或更早的历史原文。
  - **① 统一会话身份，废止会话层物种隔离**（替代 2026-12-26 `manual=true` 条目中的会话隔离含义、`:148` `exclude_linked_threads` 主界面去重与 `:166` 依赖 `hide_native` 防复活的心智模型）：底层 `chat_threads` 与 `sessions` 表继续分存，左栏项目卡仍只收 `manual=true && !hidden` 与 linked worktree（保住干净项目列表的目标）；但用户看到的项目会话与全局时间线统一消费新聚合读模型 `GET /api/conversations`（配对 `acp_session_id`/`session_ref`，合并结果 `hidden = thread_hidden || native_hidden`）。常规「隐藏（可恢复）」与重命名经 `/api/conversations/hide`、`/rename` 在一个 SQLite 事务里同步两侧；日常隐藏不弹阻断确认框。物理删除应用内记录是明确的高级动作，不与软隐藏共用名字。项目内不再并列「对话」与「历史足迹」两个列表，而是单「会话」列表 + `全部/应用内/原生` 来源筛选。
  - **② 一级可见 IA 重排**（替代 2026-12-27「不改「项目/时间线/技能」三标签与纯项目 IA」的锁定）：可见一级 Tab 改为「工作台（`data-view="chat"`）/ 足迹（`data-view="timeline"`）/ 待处理（`data-view="attention"`）」，内部 `chat`/`timeline` 视图键与 localStorage 值保持兼容；技能视图与 `#view-skills` 代码保留，但入口移进设置弹窗，技能页提供返回原主视图按钮。增加统一的「待处理」页汇聚多 Agent 注意力。
  - **③ 运行时主发送按钮恢复，废止只靠回车插话**（替代 2026-12-27 「插话不设独立按钮，回车即插话」条目）：`#chat-send` 运行时不再 `hidden`，与次级描边样式的「停止」并列；Enter（含 IME 防误发）与点击走同一 `sendPrompt` 分流。投递方式由后端 `ChatManager::steer_delivery_mode(source)`（与 `send_steer` 分支同一映射源）经 `steer_mode` 透出：`native_steer` 提示立即插入当前回合，`concurrent_prompt` 提示并发通道且时机由 Agent 调度，`queue_turn` 按钮写「排队发送」并提示回合结束后自动发。输入框附近给持久可见提示，不把语义只藏在 placeholder。
  - **④ 不可变 `timeline_seq` + 插话切分 assistant 段，废止三轮时间/ id 排序摇摆**（替代 `ORDER BY id` 绝对化、2026-12-27 `:342-348` 的「`sending` 即进历史并按 created_at 排」及 `:386` 的「按 `duration_ms==null` 直播沉底」）：`chat_messages` 增 `timeline_seq`（首次加列迁移时以 `id` 回填旧行，之后永不重填 NULL）、`turn_id`（取 `Turn.task_id`）和 `segment_closed`。本地排队/下发中插话写行时 `timeline_seq=NULL`，只在投递条显示；CodeBuddy 消费回执 / 并发 prompt 确认（统一挂在 `mark_steer_consumed`）或本地 drain 启动新回合时才在 SQLite 事务内分配全局单调递增 seq。插话进入模型输入时闭合当前 assistant 段并清空 Turn 段缓冲，后续正文写进新的段行，按 `ORDER BY timeline_seq` 天然形成「提问 → A1 → 插话 → A2」。线程内只允许按 `timeline_seq` 排，显示时间只展示不参与排序，一旦进入可见历史位置绝不移动。并发纪律：切分/record_block/checkpoint 统一先拿 `segment_gate`，切分后清空 `blocks/assistant_text/thought_text` 防相邻 text 跨段合并；SSE 块事件先落库拿到 `segment_message_id`/`timeline_seq` 再推流。撤回边界不变：仍只有 `queue_turn + queued` 可撤回。
  - **⑤ 工作态与叙事真正分离，协议瞬时状态不再落聊天正文**（替代 2026-12-27 `:355` 「状态变化要随消息落库成 system 块」及 0.2.47 回合外 `record_state_fact` 做法）：新增/使用 `Turn::emit_live_only`（只 push SSE events + notify，绝不调用 `record_block`）；`report_protocol_state` 保留签名去重和 `desktop.log` 留痕，实时状态直接驱动前端运行状态条并经由 `/api/chat/activity` 顶层 `protocol_states` 快照恢复，不写 `chat_messages` 也不写 post-turn system blocks。压缩点、审批超时/拒绝边界、agent 进程退出导致回合未收束等叙事里程碑仍保留；历史已有 system 块不删除。
  - **⑥ 采纳多 Agent 监督能力：开放 fork 与持久化未读**（替代 2026-12-27 P1-3 中「fork / 已读未读明确不做」的优先级决定；emoji 后端与既有标记不删）：未读只针对应用内对话的非空 assistant 正文，存 `chat_threads.last_read_timeline_seq`（后端 `POST /api/chat/threads/read` 单调递增更新，不用墙上时钟），进程结局存 `last_turn_outcome`。「待处理」主列表只放待审批、未读失败新回复中的失败项与未读新回复，按 `approval > failed > unread` 排序；纯后台运行只放次级折叠区。隐藏浏览器窗口或正在看别的线程时不清未读。emoji 不删但不作为主推监督手段。同 Agent 分叉复用现有接口 `POST /api/chat/handoff`（body `source_session="__thread__:<id>"`、`target_source=原 agent`、`polish:false`），抽公共接流函数与交接共用。
  - **⑦ 目录信任下沉后端、精确持久化且可撤销**（替代 2026-12-27 `:272` 的 localStorage 存储 + 隐式宽泛父目录信任 + 仅前端自觉检查）：信任根存 `settings.json` 的 `trusted_dirs`（`settings::save` 全段加进程锁并原子写临时文件后 rename；新增 `add_trusted_dirs` 在锁内做并集写防并发覆盖）。已信任根覆盖其子目录用 `Path` 组件边界判断（防 `/root2` 命中 `/root`）；默认只持久化当前目录根，只有用户在确认弹窗显式勾选才额外持久化父目录根；设置弹窗提供完整信任清单与一键撤销。后端 `ensure_trusted_or_409` 在 `chat_new`、`chat_send`（撤销后重发拦截）及 `chat_handoff`/`chat_overlay` 自动开工/写项目记忆前强制检查；handoff/overlay 未传 `workdir` 时先从源 thread/session 解析真实 workdir。未信任返回 409 `code="directory_untrusted"`，保证零新线程行、零 `.session-trail` 写入、零 agent 启动；用户前端确认带 `trust_dir:true` 重试一次。撤销信任后已在跑的插话流不打断，新 prompt 发送须重新授权。
  - **⑧ 默认动效改品牌色克制流光，活力彩虹作为可选偏好**（修订 0.2.28 以彩虹跑马灯/彩虹环为唯一默认风格的决定；不删用户喜欢的活力选项）：`[data-running="1"]` 基础渐变改为 `--forest`/`--rust` 品牌色柔和过渡；用户切「活力」时写 `localStorage["session-trail.motion-style"]="vivid"`，由 `html[data-motion-style="vivid"]` 高特异性恢复彩虹样式；默认 `"calm"`。`prefers-reduced-motion: reduce` 规则优先级不变。动效属性在外链 `app.js` 初始化设置，首帧内联脚本与 CSP sha256 不动。
  - **⑨ 恢复标准 chevron 并用网格修对齐**（替代 2026-12-27 `:385`「去独立箭头、文件夹图标即开关」）：项目行采用固定网格（chevron 按钮列 / 纯展示 folder 图标列 / 弹性标题列 / 右侧 `⋯` 菜单列）；点击 chevron 只切折叠，点击 folder 或标题进行项目，不再让同一文件夹图标承担双行为。子树用统一 margin 保证子图标落在父 folder 图标右侧，测试在 1440 与 900 抽屉下断言几何关系。
  - **⑩ 新建 Worktree 默认移到仓外集中容器**（替代 2026-12-25 `:179` 默认 `<root>/.worktree/<slug>`）：新建议路径改为 `<父目录>/.worktrees/<主仓名>/<branch-slug>`，后端对仓外合法目标自动安全创建缺失父目录（git 失败只用 `remove_dir` 回滚本次新建的空目录，绝不递归删）；既有 `.worktree/` 目录不迁移，树形侧栏通过 `git worktree list` 继续正常归属。外部路径不往主仓 `.git/info/exclude` 写 `/.worktree/`。
  - **⑪ 静默知情权折中**：保留 2026-12-27 「进程活着不在对话流插像故障的诊断书」的目标，但 Running 常驻状态条在内容静默 ≥120s 时以独立小字 span 显示「已 {m} 分钟无新输出」（数据来自 `Turn.last_content_at` 经 `/api/chat/activity` 的 `active_quiet_secs` map），不往聊天消息里写告警，也不把「无输出」断言成「故障」。常规「项目软移除」可见文案 `project.delete_project` 明确改为「移除项目 / Remove from list」（API 与 hidden 墓碑语义不变，「从硬盘删除」保持原名）。低优先级设置清理：字体四路设置收敛为「界面字体」（同时控 `--font-ui/--font-body`）与「代码字体」（同时控 `--font-code/--font-mono`）+ 原五档字号，旧 localStorage 自动迁移；Dock 可见页签收敛为 4 个「工作 / 子会话 / 用量 / 后台」，「工作」页上半 Agent 计划、下半项目任务（只读、来源标 `TASKS.md`、已完成默认折叠 `<details>`），旧 localStorage 的 `todos`/`plan` 自动迁移为 `work`。
  - **⑫ 进入对话后的快速切换**：在左栏搜索框与项目树之间增加「当前项目对话」紧凑区（仅 thread 模式且无左栏搜索词时显示，经 `/api/conversations?project=<root>&origin=app&limit=6` 取数并复用规范化会话缓存），点击直接 `selectThread`，避免纯项目树迫使每次换对话都先返回项目主页。左栏项目树与置顶汇总区保持原位。
  - **继续保留不变的既有正确决策**：协议事实优先且 `None != Some([])`、`unknown != idle`；审批展示完整依据不裁剪命令；图片按能力内联；路径链接打开不等于执行；回合结束不自动勾完成项目 TASKS；排队插话撤回诚实边界；Rust 单线交付；项目卡只收 manual 项目；零框架/CDN/图标库；手写 SVG 与品牌 logo；CSP 不放宽且首帧内联脚本不动；落定 Markdown DOM 增量更新不破坏选区；只按测试自 spawn 的精确 PID 停进程。

- 2027-01-01：**UI 架构修订已落地事实记录（承接本日“目标方向已批准”条目）**——
  - **状态与提交**：由「目标决策已批准、代码待实施」转为**已实现并在隔离 worktree 本地验收**。分支 `feat/ui-ux-architecture`（worktree `.worktree/ui-arch`），基线 `0c92099`，规格与计划基线提交 `b1fc8ce`，实现至评审修复共 23 个提交，HEAD `0b8ba0d`（范围 `0c92099..0b8ba0d`）。
  - **五批落地结果**：批次 0 主题/AA 对比度/自引用变量守卫、Tab 键盘委托、≤1000px 侧栏抽屉与 Dock 覆盖/Esc 分层；批次 1 `/api/conversations` 统一会话读模型（合并/单边隐藏并集/隐藏/重命名）、工作台单「会话」Tab、左栏「当前项目对话」快捷切换（`#context-thread-section`）、Worktree 默认外部 `<parent>/.worktrees/<repo>/<slug>`；批次 2 `timeline_seq/turn_id/segment_closed`、不可变 seq + 插话切段 + 原子幂等消费、SSE 分桶 keyed DOM 协调、常驻主发送按钮与 `steer_mode` 三模式提示；批次 3 `last_read_timeline_seq`/`last_turn_outcome` 持久化与单调游标、「待处理」一级 Tab/筛选/角标（不含纯后台）、同 Agent fork（复用 `/api/chat/handoff`）、后端 `settings.json` `trusted_dirs` 权威信任 + 原子锁写 + 副作用前 409 门禁与设置撤销；批次 4 协议状态 `emit_live_only` 退出聊天正文、Running 实时状态注记与 ≥120s 静默分钟提示、默认品牌色 calm/可选 vivid 动效、chevron 四列网格与同源项目菜单/Hero 收敛/「移除项目」文案、Dock「当前工作」聚合（完成项折叠）与两路字体、技能矩阵列宽/状态 pill/选中保持。
  - **与原提案的实际偏差/细化**：①外部 Worktree 父目录在 `verify_base` 后自动创建、git 失败 `remove_dir` 回滚空目录，**存量 `.worktree/` 明确不迁移**（树归属按 `git worktree list` 正常识别，迁移无收益且有丢改风险）；②迁移回填只补「非插话」`timeline_seq` NULL 行，排队插话从插入即带 `steer_kind` 永不回填进主历史；③树子图标缩进 `.project-children` 实测 margin-left 28px（26px 时子图标仅 +3px 不达 ≥4px 断言），技能单列断点定 1240px 且媒体规则置于基础覆写之后；④`concurrent_prompt` 插话在发出 `session/prompt` RPC 前先切段落位（原计划在消费时落位，实测 RPC 完成晚于回复 chunk 会把插话排到答案后）；⑤评审修复后 handoff 门禁同时检查目标目录与源项目记忆根，排队插话在进程重启后从 DB 恢复进内存队列卡（不进主历史）而不丢失，未读在隐藏窗口任何路径（含流结束 `selectThread`）都不清除、回到可见再补清。完整 `Ruling` 明细存于 worktree `.superpowers/sdd/2027-01-01-ui-ux-improvement/progress.md`。
  - **验证与评审结论**：普通环境全量 `cargo test` **229 通过 / 1 失败**（唯一失败为既有环境基线 `quota_avoid_tests::create_and_switch_auto_avoid_limited_agent_among_all_available`；另观测到 `handoff_polish_falls_back_with_note_when_too_short` 在并发全量下偶发受全局 `PATH`/`FAKE_POLISH_MODE` 跨测试竞争影响失败，单测连跑 5/5 过、复跑全量亦通过）。私有 `/tmp` unshare 跑法同样触发该偶发项。i18n 中英 692 键对齐、`ui_css`/CSP sha256 守卫、内嵌静态资源逐字一致、B2 双模式因果插话真实假 ACP E2E、信任 409/撤销/重试 E2E、综合旅程（真实库只读 backup 副本，0 pageerror / 0 console.error）与 11 张明暗/宽窄截图目检全部通过。独立新鲜评审（0 Critical / 4 Important / 5 Minor）的 4 项 Important 已先红后绿修复并复测全量；5 项 Minor 明确延后。
  - **版本、装机与对外状态**：版本号仍为 **0.2.54**（未 bump）；**未打包装机**，本机正在运行的桌面进程仍是旧版本（变更尚未在当前桌面生效）；**未 `git push`、未打 tag、未建 GitHub Release**；已按用户决定快进合并回本地 `main`（`0c92099..1a59248`，主仓原未跟踪文档与分支逐字一致、`.session-trail` 旧未提交副本已备份至 `/tmp/st-merge-backup-m9YvFj`，合并结果全量 `cargo test` 229 通过 / 1 既有 quota 基线失败）。
- 2027-01-01：**左栏导航改为「项目单树合一」（替代上方 ⑫ 的独立 `#context-thread-section` 常驻区块方案）**——用户在 0.2.55 真机截图反馈上方「当前项目对话」与下方「项目」两个红框叠放不方便。事实确认：双列表同屏职责重叠、当前项目在上下各出现一次、6 张卡片吃掉近半侧栏高度、Agent 图标与文字副行重复、长标题截断后难区分、项目路径副行无前缀区分度。**新决策**：①删除 `#context-thread-section` 独立 DOM 与渲染/加载函数（连带清掉 `setChatMode` 等残留调用，修复截图发现的 `selectThread` ReferenceError）；②左栏只有一棵「项目」树，**当前项目默认自动展开**，非当前项目默认收起（用户手动点 chevron 的显式折叠状态优先，`treeCollapsed` 按当前渲染 `collapsed` 翻转），点任意项目 chevron 就地展开直接点会话，不需返回项目页；③会话行改为紧凑单行（约 34px：小 Agent 图标 + 标题 ellipsis + 未读/审批/运行小徽标 + 低干扰 `⋯`，复用 `conversationMenuEntries`），去 Agent 文字副行与长路径副行（完整路径放 tooltip）；项目行同样收成单行、去掉路径副行；④展开项目默认最多显示 12 条最近会话，超出用「展开其余 n 个对话 / 收起对话」原地展开，不跳转离开当前线程；数据来自 `/api/conversations?project=<root>&origin=app&limit=200` 缓存 `projectState.sidebarConvByRoot`。**边界**：0.2.55 已推远端并发版（Release 双产物 deb + NSIS 已齐）；**0.2.56 本次只在本地打包装机，未 push、未打 tag、未发版**（版本 commit 见 git log）。
- 2027-01-01：**去掉系统原生窗口标题栏，自绘窗口控制融进应用顶栏（仅本地 `0.2.57`）**——用户明确去掉原生标题栏。窗口构建加 `.decorations(false)`（保留 `resizable(true)`）；由于前端经回环 HTTP External URL 加载、不依赖远程页 Tauri JS ACL，新增带 key 鉴权的本地 HTTP 端点 `GET /api/window/state` 与 `POST /api/window/control`（动作白名单 `minimize`/`toggle_maximize`/`close`/`drag`，`drag` 调 Rust `win.start_dragging()`，headless 无窗口返回 409 `window_unavailable`、非法动作 400），AppHandle 在 `app.rs` setup 经 `OnceLock` 注入。前端在 `.topbar-actions` 末尾加 `#window-controls` 三按钮（关闭到托盘沿用 `win.hide()` 与既有 `CloseRequested` hide 语义，双击顶栏空白区切最大化，品牌/空白区 mousedown 拖拽并排除按钮/输入框/导航，按钮图标随最大化/还原切换；仅 `/api/window/state` `available:true` 或原生注入标记存在时显示，普通浏览器不显示）。验证：真机 Xvfb + kwin_x11 下对装机后的 release 二进制实测 `_MOTIF_WM_HINTS` 装饰=0、点自绘最大化按钮窗口变 `1440×900` 且 `_NET_WM_STATE` 双 MAXIMIZED、再点还原回 `1280×820`、点最小化进入 `Iconic`；全量 cargo **230 通过 / 1 既有 quota 基线失败**，CSP/ui_css 守卫与内嵌静态资源逐字一致通过。**0.2.57 仅本地安装，未 push/tag/发版**。
- 2027-01-01：**左栏树补齐 Worktree 多对话与消除侧栏外白边（本地 `0.2.58`）**——用户真机截图指出侧栏占宽约 540px 但内容仅 270px（根因 `.shell-chat` 居中容器 `width:min(1480px,92vw)` 在 1920 屏产生 220px 左外白边 + 90px 列间距，且 `.chat-sidebar` padding-top 56px），且 Worktree 行只是叶子不能展开。改动：①`@media (min-width:1001px)` 将 `.shell-chat` 改为全宽贴左 `grid-template-columns:286px minmax(0,1fr); gap:10px; padding:0 10px 10px 0`，`.chat-sidebar` padding-top 降为 12px（≤1000px 抽屉规则不动）；②每个 Worktree 行升级为带 chevron 的二级分支节点（去掉占宽的「Worktree」文字 pill 保完整分支名，完整路径进 tooltip），展开后挂**按 worktree 根路径精确请求**（后端 `project_root` 归属 worktree 路径）的对话列表（与主分支同一套 12 条默认上限 + 原地展开更多 + 菜单/徽标），顺序为 Worktree 分支节点在前、后接带 `{branch} 分支对话` 小标题的主分支对话，避免 12 条主会话把 worktree 挤下屏；当前会话属于某 worktree 时自动展开其父项目与该 worktree（按 `activeThread.project_root` 或 `workdir` 前缀反查父项目根）；分支行高亮改字色强调避免与选中会话行叠双白框。③另根治全量测试 `handoff_polish_falls_back_with_note_when_too_short` 偶发真调线上模型的隐患：`try_polish` 原先 `argv[0]` 留裸名导致 spawn 时二次查 PATH，在并发下跑成真 `kimi` 写出 838 字真实简报（`polished=true`），现改为**始终用 `backend.resolve_executable()` 解析出的绝对路径启动**；修复后连跑 3 次全量均稳定 230 通过 / 1 既有 quota 基线失败。浏览器 E2E（侧栏贴左 gap/top gap 断言、worktree 独立多对话拉取与展开/切换、父链自动展开、无横溢，1440/1920 截图目检）与内嵌资源逐字校验通过。**0.2.58 仅本地安装，未 push/tag/发版**。
- 2027-01-01：**修复项目页「会话(N)」数字滞后/为 0 与侧边栏口径不一致（本地 `0.2.59`）**——根因：`renderProjectWorkspace` 画骨架时只用旧的全局 `conversationTotal` 写一次 Tab 文字，异步请求回来后只改 `conversationTotal` 变量和行 DOM，从不回填 `#project-tab-threads`（实测切到 B 后标签停在 A 的 `会话 (4)` 而 B 行是 2）；且 `conversationKeys`/`conversationTotal` 全局单例无请求 token/root/origin 守卫，慢旧响应会覆盖新项目状态。修复：①引入 `projectConvLoadToken` 与 `conversationRoot`/`conversationOrigin` 绑定，非 append 加载开始即清空旧 keys/total 并在拿到响应后同时刷新行、变量和 Tab 标签；过期 token 或项目/筛选不匹配的响应直接丢弃；②`openProject` 切项目时作废在途响应并清计数，旧 `loadProjectThreadsPage` 与统一工作区并发等待，`renderProjectTabBody` `await` 首轮统一会话加载使 `openProject` 返回时标签与列表均已到位；③来源筛选按钮切已选中的不再空发，隐藏/删除同步递减 `conversationTotal` 并刷标签，Tab 在 total 未知时显示纯「会话」不显示假 `(0)`；④侧边项目/Worktree 会话列表从 `origin=app` 改为 `origin=all` 且支持原生条目（`thread_id || native` 非空），与中间默认「全部」同口径，避免「侧边 1、中间 4」口径差（原生行不写 `dataset.threadId="undefined"`）。E2E 覆盖初始计数=4、A 慢 200ms 切 B 不被旧响应污染、应用内/全部筛选切换数字、侧边 worktree 2 条统一列表，全量 cargo **230 通过 / 1 既有 quota 基线失败**（`try_polish` 绝对路径修复后保持零复发）。**0.2.59 仅本地安装未 push/tag**。
- 2027-01-02：**左栏树会话只显示应用内对话（修订 0.2.59 侧边改 `origin=all` 的决定，本地 `0.2.60`）**——用户明确「对话还是只显示我们软件的对话吧」。侧边项目/Worktree 树内嵌会话列表恢复 `origin=app` 且仅接受 `item.thread_id` 非空项（原生 CLI 足迹不进侧栏树，仍可在「足迹」页或中间工作台「会话 → 原生足迹/全部」中查看）。中间工作台「会话」Tab 的「全部/应用内/原生足迹」筛选保持不变。E2E 验证侧边 worktree 请求后只渲染 1 条应用内项（同目录原生项不进树），三组侧栏 E2E 全过；装机 release 内嵌 `app.js` 逐字一致。**0.2.60 仅本地安装，未 push/tag/发版**（远端最新仍为 `desktop-v0.2.55`）。
- 2027-01-02：**顶栏吸顶固定（本地 `0.2.61`）**——用户截图反馈「足迹」视图往下滚后顶栏消失。根因：`html { overflow-y: scroll }` 让足迹/技能/待处理等视图整文档滚动，而 `.topbar` 为静态定位随文档一起滚走（实测滚动 500px 后顶栏 `top=-500`）。修复：`.topbar { position: sticky; top: 0; z-index: 90; }` 保持文档流不改动各 shell 的 `calc(100vh - 56px)` 高度关系（顶栏总高恰 56px，窄屏抽屉 `top:56px` 与遮罩 inset 不受影响）；同步把左侧筛选 `.sidebar` 的 sticky top 改为 56px、双栏态 `.skill-detail` sticky 改为 `top:72px` 并限高 `calc(100vh - 88px)`，防止吸顶后被顶栏盖住顶部。E2E 滚动 500px 断言顶栏 top=0、窗口关闭按钮仍在视口内、点击「工作台」标签正常切换，截图目检通过，`ui_css` 测试与装机内嵌 `styles.css` 逐字一致通过。**0.2.61 仅本地安装未 push/tag**（远端最新仍 `0.2.55`）。
- 2027-01-02：**发版 `desktop-v0.2.61`**——用户确认「发版」，将本地累积的 `0.2.56`～`0.2.61` 全部改动（左栏单树、Worktree 分支多对话展开、消除侧栏外白边、会话 Tab 计数同步与过期响应守卫、侧栏仅应用内对话、无边框窗口及顶栏自绘控件、顶栏吸顶固定、润色绝对路径防跑真模型）连同版本 `0.2.61` 推送远端 `main` 并打 annotated tag `desktop-v0.2.61` 触发 Release CI（Linux deb + Windows NSIS）。
- 2027-01-02：**默认主题改为亮色 B（纯灰青玉）+ 暗色 D（深空石墨），本地 `0.2.62`**——用户从四套实机对比预览中选定「B和D」（预览图与最终真机截图存于 `~/.session-trail/palette-previews/`）。亮色 `:root` 全令牌替换为 B（中性灰底 `#f6f7f8`、纯白卡片、石墨主按钮 `#2d343c`、青玉 CTA `#0f766e`），暗色 `:root[data-theme="dark"]` 替换为 D（深石墨蓝底 `#0e131b`、卡片 `#1a2432`、浅蓝主按钮 `#8ab9f5`、柔沙金 CTA `#e2b071`）；把 `.source-badge`、`.skill-hub-tag`、`.segment-badge`、`.segment-children`、`.notice-error`/`.chat-error`、`.update-badge` 等原先写死浅绿/粉红/暖黄的表面色统一改为 `var(--paper-deep)`/`var(--notice-*)`/`--error-*` 新令牌，暗色组件也干净一致。新增 `--error-bg`/`--error-text` 令牌与 `embed.rs` 永久 WCAG AA 对比度单测（亮暗各 8 组关键配对 ≥4.5 实测全过：亮 5.47–16.54、暗 7.02–13.16 等）。同时把测试偶发调真模型的润色问题彻底收口：新增 `#[cfg(test)] test_polish_exe_override` 注入假二进制绝对路径（与既有 `test_acp_override` 同模式，release 不含该字段），两个润色测试直接注入 `home/bin/kimi` 不再依赖共享全局 PATH——连续 **4 次全量 `cargo test` 均为 231 通过 / 仅 1 既有 quota 基线失败**，内嵌 CSS 逐字一致与浏览器亮暗计算样式断言通过。**0.2.62 仅本地安装，未 push/tag**（`desktop-v0.2.61` 远端 Release 已确认 deb + NSIS 双产物齐全；此前后台 API 轮询撞共享 IP 限速已停掉，改用单次查询确认）。
- 2027-01-02：**右侧空间方案 A 落地（本地 `0.2.63`）与磁盘清理约 94 GiB 构建产物**——用户选批准方案 A：宽屏（≥1360px）未存过 `session-trail.dock` 时默认展开现有右侧 Dock「当前工作」（Agent 执行计划 + 项目未完成任务 + 已完成折叠），用户手动关/开后写 localStorage 永久尊重；阅读列 `--chat-col-w: 880px`（原 820px）在 `.chat-header-inner`/`.chat-messages`/`.composer` 共享变量严格对齐；1001–1359px 中宽屏 Dock 以浮层显示不挤压消息列；项目无任务空态加「打开项目任务页」跳转（导航链接，Dock 任务行仍零写按钮），新增 i18n `dock.open_project_tasks`（zh/en 693 键平衡校验对齐）。浏览器 E2E（1920 默认开、三处列左右边界像素对齐、关后刷新保持关、清 key 恢复默认开、空态跳转、1200/1000/1360/1920 断点、无横溢，亮 B/暗 D 截图目检）与全量 cargo（**231 通过 / 1 既有 quota 基线失败**）、内嵌 `app.js`/`styles.css` 逐字一致通过。另因 `/home` 100% 满盘（仅剩 214MB），经盘点用 `cargo clean` 清理四个纯构建目录：主仓 `target`（76.4GiB，12/6 起未用）、`target-check`（11.1GiB）、旧 worktree `.worktree/ui` 下 `target` 与 `target-v2`（合计 6.5GiB）——共 **94.1 GiB**，`/home` 恢复到 83GB 可用；`.worktree/ui` 的 `ui` 分支未合并进 main，故**保留其源码、worktree 与分支不动只清缓存**；保留 `target-v2/release` 缓存使增量打包快速恢复，新增项目级 `desktop/src-tauri/.cargo/config.toml` `[build] target-dir = "target-v2"`（经 `cargo metadata` 验证生效），防普通 `cargo test` 再生成第二套 `target/`。非源码大户未擅自清空：回收站 `~/.local/share/Trash` 约 19GB、用户 `~/.cache` 约 24GB，留待用户决定是否清。**0.2.63 仅本地安装未 push/tag**（远端 Release 最新为已双产物齐全的 `0.2.61`）。
- 2027-01-02：**dev 构建 profile 防磁盘再膨胀措施（实测有效）**——用户问以后能否避免 target 占几十 GB。根因量化：`target-v2/debug` 里 `incremental`（增量缓存）占 14GB、`deps` 第三方 `.rlib` 完整 DWARF 调试符号占 15GB（单 `libgtk` 80MB，同名库多哈希重复），再叠加 `target` 与 `target-v2` 并行及多 worktree 副本滚到 66–76GB。对策：①沿用已提交的 `.cargo/config.toml` `target-dir = "target-v2"`（路径相对、CI 安全，防 `target`/`target-v2` 双目录）；②`Cargo.toml` 增 `[profile.dev] debug = 1, incremental = false` 与 `[profile.dev.package."*"] debug = 0`（主 crate 保留行号表，依赖不带 DWARF，关增量缓存；`target` 保持 gitignored；release profile 原本已有 `strip = true` 不受影响）。**实测**：先删旧 30GB `target-v2/debug`，从零跑完整 `cargo test`（含重编所有依赖 + 跑测试）仅 **205 秒**，重建后的 `target-v2/debug` 只有 **1.6GB**（比 30GB 缩小约 95%，`target-v2` 整目录含 release 约 6GB），结果仍为 **231 通过 / 1 既有 quota 基线失败**，`/home` 可用空间进一步升到 **约 129GB**。另提醒：新 worktree 默认仍会在各自 checkout 内生成 `target-v2`，但单份 dev 缓存已缩到 ~1.6GB 量级且不再累积 14GB 增量缓存，旧 worktree 合并/废弃后可连 `target-v2` 一起安全 `cargo clean`；本机回收站（19GB）和 `~/.cache`（24GB）仍需用户授权才清。
- 2027-01-02：**修复重启后右栏 Dock 不出现的真机问题（本地 `0.2.64`）**——用户重启程序后右栏没看到。只读排查确认：进程已是新 `0.2.63`（inode 与磁盘一致）、窗口 1920 最大化、当前端口 localStorage 无 `session-trail.dock` 键；真正根因是 `switchView` 首次 `refreshChat()` 后 `activeThreadId` 必为空而调用 `openProject(targetRoot)`，冷启动默认落在**项目主页**而非对话线程，而 Dock 只在 `chatState.mode === 'thread'` 时显示（隐藏右栏与顶栏开关）。修复：①新增 `localStorage['session-trail.last-thread-id']`，每次 `selectThread` 成功后持久化；②冷启动首次进「工作台」优先 `selectThread` 恢复的候选顺序为「上次保存的会话 id → 列表中最近活跃的会话 id」，成功进入 `thread` 模式即 `renderDock()`，失败候选自动跳过并清掉无效 last id；③加用户抢先点击保护（请求返回时若 `activeThreadId` 已被改成别的线程则中止恢复，不抢焦点）；④手动点项目节点仍走 `openProject` 进入项目主页，不会被强行拽回。验证：模拟 E2E（无记录冷启动落最近线程且 Dock 打开、切会话刷新精确恢复该会话标题、手动进项目不被劫持）与真实库只读副本实机验证（冷启动直接打开当前 `74042a...` 线程、`dockState.open=true`、Dock 宽 300px、带出项目真实 14 条待办，截图存 `~/.session-trail/palette-previews/startup-dock-064.png`）全过；全量 cargo **231 通过 / 1 既有 quota 基线失败**，装机内嵌 `app.js` 逐字一致。**0.2.64 仅本地安装未 push/tag**（远端 Release 最新仍为双产物齐全的 `0.2.61`）。
- 2027-01-02：**二次修复「重启后右栏还是没看到」（本地 `0.2.65`）——窗口尺寸初始化时序根因**——用户两张截图：已运行 0.2.64（inode 一致）、已在对话页、右上角面板小图标在，但右栏未展开。读当前端口 localStorage 只有 `lang`/`view`/`last-thread-id` 而无 `session-trail.dock`（无持久化覆盖），定位到真正根因：`WebviewWindowBuilder.inner_size(1280, 820)` 先以 **1280 宽**创建并跑 `initialize()`，此后再被桌面最大化到 1920；`loadDockState()` 只在启动时算一次 `window.innerWidth >= 1360`（1280 时算得 false），后续 window resize 不重算 `dockState.open`。方案 A 之前的 Playwright 测试一开始就把视口设为 1920，漏掉了此时序。修复：引入 `dockExplicitPref`（仅当 localStorage 存有布尔 `open` 或在用户手动开关/切页签调 `saveDockState` 时置 true）；未显式选择时 `resize` 监听按 `window.innerWidth >= 1360` 动态调整 `dockState.open` 并 `renderDock()`，显式关闭后缩放/刷新绝不再强开。验证：Playwright 模拟「1280 加载 → 放大到 1920」先 RED（放大后 open 仍 false）后 GREEN，且手动关闭后缩放/刷新保持关闭、刷新保留显式 false；**并在私有命名空间 `Xvfb + kwin_x11` 中直接运行装机 release 二进制**，先以 1280×820 起窗、`xdotool windowsize` 拉大到 1880×1000 后用 `import` 截真 X11 窗口图亲眼确认右侧 Dock 完整渲染（图存 `~/.session-trail/palette-previews/real-dock-065-after-max.png`）；全量 cargo **231 通过 / 1 既有 quota 基线失败**，装机内嵌 `app.js`/`styles.css` 逐字一致。**0.2.65 仅本地安装未 push/tag**。
- 2027-01-02：**项目主页「会话」列表固定只显示本软件应用内对话（替代批次 1 默认 origin=all 与三来源筛选条；本地 `0.2.66`）**——用户红框指出项目主页「会话 (134)」里混有「原生足迹」行并要求「这里也应该只显示本软件的对话，不通过本软件的对话只要在足迹里面」。改动：①`renderUnifiedProjectConversations` 删除「全部 / 应用内 / 原生足迹」筛选 chips 行（减少整行高度占用、无死控件），Tab 的 `title` tooltip 写明「仅显示本软件内对话；原生会话请在「足迹」查看」（新增双语键 `conversation.app_only_hint`，zh/en 694 键平衡对齐）；②`loadProjectConversationsInto` 固定 `origin = "app"`（不再读可被遗留污染的 `projectState.originFilter`），请求守卫简化为 token + `conversationRoot`（避免固定 origin 与遗留 originFilter 冲突把响应全丢弃）；③`renderProjectConversationRows` 只渲染 `item.thread_id` 非空行，行副行去掉每条重复的「应用内」标签只留 `Agent · 时间 · 路径`；④数量来源直接是 `origin=app` 接口的 `total`，与 Hero 统计行「N 个对话」及左侧树应用内列表一致（收件箱同样走该统一函数一并只显示应用内对话）。原生会话入口收敛到顶部「足迹」页（中间工作台不再提供原生筛选）。验证：E2E（混合 2 app + 3 native 且预置旧 `originFilter='native'` 时仍只拉 `origin=app` 只渲染 2 行、筛选 chips=0、Tab `(2)`、隐藏一条后变 `(1)` 同步标签）通过并截图目检；全量 cargo **231 通过 / 1 既有 quota 基线失败**，装机内嵌 `app.js`/`i18n.js` 逐字一致。**0.2.66 仅本地安装未 push/tag**（远端 Release 最新仍 `0.2.61`）。
- 2027-01-02：**右栏 Dock 新增第 5 个「Git」页签与 gitk 式提交泳道图（本地 `0.2.67`）**——用户附 gitk 截图要求在右侧增加 Git 提交历史图。实现：①后端新增只读接口 `GET /api/git/log?path=<dir>&limit=<1..200>&offset=<0..5000>&all=<0|1>`（`src/server/git_api.rs`，key 鉴权沿用全局中间件）：固定 `git -c core.quotepath=false -c color.ui=false log --no-color --no-show-signature --no-notes --topo-order --format=...`，路径参数不作命令参数注入（用 `.current_dir(path)`），`GIT_TERMINAL_PROMPT=0`、tokio 8s 超时、`kill_on_drop(true)` 防卡死；字段分隔符用 `` 且 subject 放第 6 段 `splitn(6)` 防分隔符错位；`HEAD -> x`、`tag:`、`remotes/` 归一解析为 `{label, kind: head|tag|branch}` 徽章；非 Git 目录返回 200 `not_repo:true`（UI 诚实文案而非报错），不存在路径 400；一次多取 1 条精确算 `has_more` 支持分页；返回当前分支名。②前端 `DOCK_TABS` 增 `git` 并持久化兼容，`renderDock` 增加 `renderDockGit`：取当前线程 `workdir`（worktree 显示该 worktree 分支拓扑）拉取，顶部显示分支胶囊、「全部分支」切换（默认当前分支，开启传 `all=true`）、刷新按钮；「加载更多」（复用 `chat.threads_load_more`）分页去重追加并整体重算布局；布局由纯函数 `layoutCommitGraph`计算：泳道槽位存 `{hash, color}`，第一父提交沿原泳道同色延续、额外父提交走独立新分支色或收敛进已有泳道，SVG 用三次贝塞尔曲线向下连到父节点圆心（父节点不在已加载页时画到图底的延伸桩线），合并节点圆半径略大、圆点带卡片色描边避免交叉混色；提交行固定高 44px（subject 行含 refs 徽章 + 省略，副行短 hash·作者·时间），全部用 `textContent`/SVG DOM 构建绝不 innerHTML 拼接文本（防 XSS）。Dock 页签 CSS 微调让 5 个标签全字显示（`当前工作` 不再被省略号截断）。③配色徽章复用已验证 WCAG 对比度的 `--forest`/`--notice`/`--accent-ink` 组合。验证：后端解析单测 + 真实临时 git 仓 HTTP 集成测试（含未合并 side、merge 双父、tag、拓扑序父晚于子、`all` 开关、分页无重复、非 git 目录、无效路径）；前端 Playwright E2E（纯布局函数分支异道/父 y>子 y、Tab 持久化刷新、全部分支切换、XSS subject 纯文本不执行、5 个页签零省略、80→85 分页加载更多无重复）通过；装机 release 未 mock 接口在真实仓库渲染 80 行/84 线/80 点截图目检通过。全量 cargo **233 通过 / 1 基线 quota 失败**（新增 2 个 Git 测试），i18n 700 键中英平衡对齐。**未 push / 未 tag / 未发版**，远端最新 Release 仍为 `0.2.61`。
- 2027-01-02：**Git 提交图分支独立配色与 HEAD 当前位置高亮（本地 `0.2.68`）**——用户要求不同分支连线不同色并高亮当前所在提交。实现：①泳道配色：支线分叉分配新色时避开当前仍活跃的其他泳道色（8 色循环调色板内优先不重复）；连线着色改为「第一父提交继承当前分支节点色、额外父（分叉）连线用目标支线泳道色」，支线从头到尾保持自己的颜色直到汇入共同祖先圆点，不再合回主线的半截线突变主线色。②HEAD 当前提交高亮：后端无需改接口（后端 `refs` 已含 `kind:'head'`），前端识别 `refs.some(r=>r.kind==='head')`（兼容分支 HEAD 与 detached HEAD）：节点外层画 `#e11d48` 玫红圆环并内衬卡片色 halo 白边、所在行加 `.is-head-commit`（`--notice-bg` 底色 + 细边框 + subject 加粗，保留 `HEAD` 徽章，行内文字用 `--ink`/`--muted` 对比度充足），首次加载 Git 页用 `scrollIntoView({block:'nearest', inline:'nearest'})` 把 HEAD 滚入可视区且只滚一次不干扰分页。**修到一个层叠 bug**：最初 HEAD 行的不透明背景盖住了左侧图表列的节点和外圈（`git-commit-list` 层叠高于 SVG），改为给 `svg` 设 `z-index:2`、`.git-commit-list` `z-index:1` 并让 SVG `pointer-events:none`——图表画在行底色之上、文字在图表列右侧 padding 外不受叠压、鼠标点击穿透到行。验证：E2E 先 RED（旧支线内段颜色等于主线色）后 GREEN（第一父同色延续/支线同色一致/分叉异色、SVG 多色 stroke、HEAD ring 与行背景存在、SVG z-index 高于列表、暗色截图），放大裁剪图目检确认亮暗两色圆环均清晰可见；全量 cargo **233 通过 / 1 既有 quota 基线失败**，装机内嵌 `app.js`/`styles.css` 逐字一致。**0.2.68 仅本地安装，未 push/tag/发版**（远端最新仍 `0.2.61`）。
- 2027-01-02：左右侧栏宽度可拖拽调整并持久化（本地 0.2.69）——左侧栏桌面网格列宽改由 CSS 变量 `--left-pane-w` 控制（默认 286px，仅 `@media (min-width:1001px)` 内生效，不影响 ≤1000px fixed 抽屉），左栏内右缘放 6px 宽透明分隔手柄（位于侧栏 6px 右内边距内不挡内部滚动条）；右侧 Dock 在左缘放 `.dock-resizer`（`left:-4px` 8px 宽跨边框，随 renderDock 重渲染后通过事件委托自动绑定），拖拽同时改 `--dock-width` 驱动 `.chat-dock` 宽度与 `.chat-area.has-dock` 的 `padding-right`（保证消息区同步缩进不重叠），1001–1359px 浮层模式宽度也改用 `var(--dock-width)`。范围限制：左 [200, 480]px、右 [240, min(560, 50%视口宽)]px；`pointerdown/move/up` 用 window capture 监听，拖动时 body 加 `.pane-resizing` 禁文本选择/过渡，松手写入 `localStorage['session-trail.left-pane-w']` 与 `'session-trail.dock-pane-w'`；支持双击手柄恢复默认并清存储、键盘 ArrowLeft/Right ±16px 与 Home 复位、`role=separator` aria-valuenow 同步、悬停/拖动时显示 2px 品牌强调线。验证：Playwright 真实鼠标拖拽 E2E（左 +80→~366、右 -60→~360 且 paddingRight 同步、刷新后宽度保持、双击复位、Arrow/Home、超限存储钳制、900px 下左手柄 display:none 且侧栏仍 fixed 抽屉与 Dock paddingRight 为 0）全过并截图目检；全量 cargo **233 通过 / 1 既有 quota 基线失败**，i18n 702 键平衡对齐，装机内嵌 html/js/css/i18n 逐字一致。未 push / 未 tag / 未发版。
- 2027-01-02：**侧栏拖拽丝滑度优化（本地 `0.2.70`）**——用户反馈拖拽能拖但不够丝滑。根因：每个原始 `pointermove`（一秒可上百次）同步写根节点 `:root` CSS 变量 + `querySelectorAll` 重设 5 个 aria 属性，无 rAF 合并且根变量触发整文档样式重算，面板移动时下方行 `:hover` 风暴重绘。改动：①引入 `paneWidthRaf`/`leftDirty`/`dockDirty` 调度：拖动期间仅记录最新数值并 `requestAnimationFrame` 合并，一帧最多一次 CSS 写入；`pointerup`/`pointercancel` 先把 `paneDragActive=false` 再同步 `flushWidthStylesNow()` 冲掉最后一帧并持久化、更新 aria（不丢末尾位置）。②左栏变量写到 `#view-chat`（`.shell-chat`）元素自身而非 `:root`，样式重算限制在聊天视图内。③拖动期间对「非手柄内容子元素」禁 `pointer-events`（`body.pane-resizing .chat-sidebar > :not(.pane-resizer), .chat-area > :not(#chat-dock), .chat-dock > :not(.pane-resizer)`），避免面板滑动触发下方行 hover 重绘。**关键测试抓到的交互 bug**：最初粗粒度给整个 `.chat-sidebar` 和 `.chat-area` 设 `pointer-events:none` 会连手柄自身也屏蔽，导致按下与松开目标不一致、浏览器不再合成 `dblclick`（双击复位失效）；改为只屏蔽内容子元素并显式 `body.pane-resizing .pane-resizer { pointer-events: auto !important; }` 后手柄点击/双击链路完整。验证：新增可量化测试 hook `CSSStyleDeclaration.prototype.setProperty` 计数——120 次同步 `pointermove` 在 rAF 前写入 **0** 次、等 rAF 后仅写 **1** 次（右栏同样 1 次），最终宽度精确到目标像素；并全过真实鼠标连续拖动、松手持久化、双击恢复 286、键盘 Arrow/Home、刷新恢复存储宽度、900px 抽屉隔离；全量 cargo **233 通过 / 1 既有 quota 基线失败**，装机内嵌 `app.js`/`styles.css` 逐字一致。本地提交后**未 push/tag/发版**（远端最新 Release 仍 `0.2.61`）。
- 2027-01-02：**侧栏拖拽采用「引导线预览、松手落位」而非实时变宽（`0.2.71`）**——曾参考 Kimi Code 视频确认其为实时变宽（Chromium Blink + GPU 合成，60fps）。在本机实测 WebKitGTK 2.54：①deepin 发行版把 `hardware_acceleration_policy` 锁死为 `NEVER`（构建前/后 set 均无效），纯软件后端下只要每帧产生绘制，rAF 即被钉在 ~20fps（p50≈52ms，纯位移 3px 线也一样；不写 DOM 则 16ms）；②左栏改宽触发 200 条 Markdown 气泡重排 + `--left-pane-w` 写在 `#view-chat` 引发全子树自定义属性继承重算，单帧布局实测 60–63ms（仅 8fps），右栏 `--dock-width` 联动 `padding-right` 同理 51ms。因此在 WebKitGTK 上实时变宽在物理上无法达到 Kimi 的丝滑度。决定：拖动过程只用 `position:fixed` 引导线（`will-change:transform`，只写 `transform` 与变化时才改标签 textContent）跟手，主界面宽度保持不动避免文字舞动与滚动条抖动；`pointerup` 一次提交宽度并写 localStorage，`Esc`/`pointercancel` 放弃不提交，指针捕获放 `document.body` 防 `renderDock()` 重建手柄丢捕获；双击复位改在 `pointerdown` 内 400ms/8px 阈值判定（因 `pointerdown` `preventDefault` 抑制 `dblclick` 合成）。
- 2027-01-02：**侧栏拖拽预览从 2px 引导线升级为半透明面板影子（`0.2.72`）**——用户明确要求「拖动时显示一个半透明的面板影子一起动，但文字不重排」。实现：保留松手一次提交宽度的零重排策略（避开 WebKitGTK 每帧 40–60ms Markdown 重排与 20Hz 软绘制定时器限制），预览件改为 `.pane-drag-ghost`（`position:fixed`、`background: color-mix(in srgb, var(--card) 84%, transparent)`、`outline: 1px dashed var(--rust)`、圆角 10px、阴影），子元素 2px 高亮边条与宽度角标通过 `.for-left`（影子左缘固定，线/角标锚 `right`）或 `.for-right`（影子右缘固定，线/角标锚 `left`）CSS 定位；拖动期间 JS 每帧只写 `ghost.style.width` 和变化时的角标 `textContent`（定位偏移仅 pointerdown 读一次 `handle.parentElement.getBoundingClientRect()`），绝不改真实面板宽度或 CSS 变量。
- 2027-01-02：**拖入图片预览统一方案：保留路径零拷贝但补齐本地图片预览通道（`0.2.74`）**——拖入图片不走 `upload` 复制（避免重复占盘与 6MB 限制），而是让 `kind: "path"` 图片附件在前端通过受保护 `/api/chat/image?path=` 读取预览。接口安全边界：由全局 `auth::guard` 中间件校验 `X-Session-Trail-Key` 头，服务端 canonicalize 后必须是存在的普通文件、扩展名在白名单（png/jpg/jpeg/gif/webp/bmp/avif，不含 svg 防矢量脚本面）、大小 ≤32MB。后端 `parse_chat_attachments` 在 mime 为空时按扩展名补光栅 mime 入库，保证历史记录与重发/重生成都有 `mime`。前端 `localPathImageUrls` Map 做 LRU 缓存（上限 60 个 blob URL）供输入缩略图与历史气泡复用，避免重复下载。
