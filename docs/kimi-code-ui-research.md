# Kimi Code 界面对照研究

- 研究对象：本机 Kimi Code 桌面版（`/home/fwt/Applications/KimiCode/KimiCode.AppImage`，Electron 壳 v1.8.0，内嵌 `kimi-code` 主机 2.11.0）
- 对照对象：Agent 足迹桌面端前端 `src/session_trail/static/`（`app.js` 6404 行 / `styles.css` 2008 行 / `i18n.js` 1096 行 / `index.html` 434 行）
- 研究日期：2026-12-27
- 研究目的：判断 Kimi Code 的界面有哪些设计值得我们借鉴（借鉴清单见 [kimi-code-ui-improvement-plan.md](kimi-code-ui-improvement-plan.md)）
- 研究方法：二进制内嵌资源静态分析 + 本机**已在运行**实例的只读抓取 + 我们源码逐行核对
- 性质：**纯调查，零代码改动**

---

## 0. 结论摘要

Kimi Code 领先的不是"更花哨"，而是三件事：

1. **工作态与叙事分离**——待办 / 计划 / 子代理 / Bash / 终端全部进右栏 dock 面板，聊天流只保留叙事。
2. **流式表达力**——item 级增量协议（可表达"删掉又改写"）+ 结构化工具摘要 chips + 统一 diff + 代码高亮/公式/图表。
3. **会话状态可见**——等待回答 / 等待权限 / 已中止 / 上下文容量 / 压缩点，全部摆在明面上。

我们领先的那条轴——**跨 agent 的足迹、时间线、项目记忆、交接**——Kimi Code 完全没有。它的 IA 以"工作区 + 会话"为中心，我们的以"项目 + agent + 会话"为中心，**不能整体照抄**。

---

## 1. 证据来源与获取方式

| 证据 | 获取方式 | 用途 |
|---|---|---|
| 桌面壳结构 | AppImage 内 squashfs（offset 188392）→ `resources/app.asar` → 逐文件读 header 树 | 确认"Electron 壳 + 内嵌 kimi-code 二进制"形态 |
| 前端技术栈 | `kimi-code` 二进制（192MB）内 `web/linux-x64/web-dist/` 明文资源 | 反推渲染层与 DOM/CSS 结构 |
| 运行时真身 | `~/.kimi-code/server/instances/01MATKNVTZ89KP2QH99V8GMCF1.json` → pid 151431，`127.0.0.1:40665`，product=`kimi-code-desktop`，host_version=2.11.0 | 抓真实在跑的 `main-*.js` 与完整 i18n 键表 |
| 我们的实现 | `src/session_trail/static/*` 源码核对 | 逐项对照 |

复核命令（只读，随时可复现）：

```bash
# 桌面壳与内嵌前端
unsquashfs -o 188392 -l /home/fwt/Applications/KimiCode/KimiCode.AppImage | head -40
grep -aoE 'web/linux-x64/web-dist/[a-zA-Z0-9_./@-]{1,120}' ~/.kimi-code/bin/kimi | sort -u | head

# 运行中实例的界面入口与 i18n 键
cat ~/.kimi-code/server/instances/*.json
curl -s http://127.0.0.1:40665/ | head -30
curl -s http://127.0.0.1:40665/assets/main-*.js | grep -oE '"[a-z]+\.[a-zA-Z0-9_-]+"' | sort -u | head -100
```

**调查手段的局限（如实记录）**：MiniMax Code 的 Chrome 扩展未安装，浏览器自动化不可用，**没有拿到 Kimi Code 的实时截图**；结论建立在静态/运行时资源分析上，视觉观感层面（具体像素、留白、动效）只覆盖到类名与设计令牌层。

---

## 2. Kimi Code 界面实况

### 2.1 技术底座

- **渲染层**：Vue 3 + Vite + Tailwind + Radix 风格原语（`ui-badge` / `ui-card` / `ui-dialog` / `ui-menu-item` / `ui-pill` / `ui-panel-header` / `ui-radio-cards`）。
- **内容渲染**：`markstream`（流式 Markdown）+ `shiki`（190+ 语言高亮）+ `KaTeX`（公式）+ `mermaid`（图表，带弹窗查看器）+ `PhotoView`（图片缩放）+ 独立 `turnDiff.worker`（diff 计算放 worker，不卡主线程）。
- **终端**：内嵌 `xterm`（含 webgl addon），标签页可新建 / 重启 / 关闭 / 折叠。
- **设计令牌**：CSS 967KB / **1426 个类名** / **297 个自定义属性**。`--ms-*` 语义层成体系：间距阶梯 `--ms-space-1..12`、字号阶梯 `--ms-text-h1..body` 与 `--ms-leading-*`、`--ms-radius-*`、`--ms-shadow-*`、`--ms-duration-*`（含 `--ms-duration-stream`）、`--ms-ease-*`（含 `--ms-ease-spring`），代码/差异/图表/提示框各有独立变量组。
- **字体策略**：`boot.js` 里 UI / transcript / code / terminal **四类字体与字号分离**，另有 5 档全局缩放（small→xlarge），持久化在 `localStorage` 的 `kimi-web.*` 键。

### 2.2 壳层与布局

- 三段式：`custom-titlebar`（自绘标题栏）→ `toolbar-left` / `toolbar-right` → 左栏 `sidebar` / 中央 `chat` / 右栏 `chat-dock`。
- **左右栏都可折叠、可拖拽调宽**：`sidebar-collapsed`、`leftbar-arrow` / `rightbar-arrow`、`layout.resizeHandleAria`。
- **面板可搬家**：文件树可放左或右（`fileTree.positionLeft/Right`），终端可在右栏或底部（`terminal.moveToRightPanel/moveToBottomPanel`）。

### 2.3 左栏（工作区 + 会话）

- 工作区 = 文件夹：支持**多文件夹**（`workspace.addFolders`）、目录树搜索、目录树增删。
- 会话分组：**置顶分组**（`sidebar.pinned`，可展开/折叠，可选紧凑或按工作区两种展示）、加载更多分页（`sidebar.loadingMore/showMore`）。
- 会话动作覆盖完整生命周期：置顶/取消置顶、归档、重命名、**fork**、导出、复制会话 ID/链接、标记已读/未读、标记完成、删除、重开、**给会话设 emoji**（带分类 emoji 选择器）。
- **会话状态芯片**直接显示在列表条目上：`workspace.awaitingAnswer`（等待回答）、`workspace.awaitingPermission`（等待权限）、`workspace.aborted`（已中止）。

### 2.4 中央对话与流式协议

- **item 级增量协议**：`turn.started/updated/ended` + `item.started/updated/ended/delta/removed`。`removed` 让"这段被改写了"能被表达——我们的 block 模型（thought/tool/text/system）做不到这件事。
- **结构化工具摘要**：`tools.chip.created/edited/lines/results/todos` + `tools.summary.inScope`（具体路径）；运行态有 `tools.activity.doing.bash|browser`、`activity.busy`、`activity.failedClause`、`activity.liveDonePrefix`。
- **回合可折叠**（`turn-fold`）、**工具成组展示**（`tool-group` / `tool-line`）。
- **diff 是一等公民**：统一 diff、行号、折叠 hunk、左右分栏（`markstream-pre__diff-pane--original|modified`）、变更统计（`code-diff-stats`）。
- **压缩点可见**：`panel.tabs.compaction`、`conversation.compactedPlain`、`composer.compactScheduled`（可取消计划中的压缩）。
- 富内容：代码块头部（标题/复制/折叠/更多）、表格可复制可选中、脚注、admonition（note/tip/warn/danger）、图片视频内联预览、文件预览面板（PDF/源码/图片，可"在编辑器打开"）。

### 2.5 右栏工作面板

`panel-tab-bar` / `ptb-tab` 驱动的 dock 工作面板：**待办 Todos**、**目标 Goal**（带预算/令牌/回合数/状态 active-blocked-complete）、**子代理 Subagent**、**Bash**、**计划 Plan**（含 `plan-review` 审阅态）；另有文件树面板与终端面板。

### 2.6 输入区

- 左侧：**加文件**、**截图**、**斜杠命令菜单**（分组、带参数提示）、**@提及**（文件/目录 + 具名提及）。
- 中部：附件药丸（图片/视频）、粘贴文本处理（独立弹窗）、**插话队列**（待发/已发/可编辑队列项 `composer.editQueued`）。
- 右侧：**模型胶囊** + **思考等级**（切换会二次确认：`model.switchConfirmTitle` / `model.switchEffortConfirmTitle`）、**权限模式胶囊**、**上下文容量卡**（`ctx-card` / `ctx-capacity-list`）、发送/停止。
- 运行中输入框有专门占位文案（`composer.placeholderRunning`）。

### 2.7 设置与个性化（体量参考）

56 个命名空间、**2490 个 i18n 键**：`settings` 500、`browser` 252、`tools` 233、`sidebar` 131、`providers` 108、`conversation` 106、`composer` 87、`workspace` 80、`shortcuts` 69、`panel` 68、`worktreeCreate` 58、`worktreeManage` 44、`approval` 24、`fileTree` 22、`terminal` 20、`diff` 12……含字体四路分离、模型/供应商管理（拉取模型列表、导入覆盖、思考等级）、插件与额度、快捷键、远程主机与远程控制。

### 2.8 安全与信任

目录信任确认（`workspace.trust.title/desc/trustAction/rejectAction`）、截图与屏幕录制权限（`permissions.screenRecording/accessibility`）、站点权限请求。

### 2.9 左栏图标体系（补充调研）

- **一套统一 SVG 图标基座**：图标 chunk（`assets/icons-*.js`，626KB）里所有图标共用同一组属性——`width/height 24`、`viewBox "0 0 24 24"`、`fill "none"`、`stroke "currentColor"`、`stroke-width "2"`、`stroke-linecap/linejoin "round"`，即 lucide 风格的**描边式**图标：颜色继承 `currentColor`（随主题与语义色自动变化），尺寸交给 CSS 控制。
- **命名是 lucide 风格 kebab-case**：bundle 与二进制里可见 `folder`(71 处)、`folder-open`、`folder-plus`、`chevron-right`(46)、`chevron-down`(35)、`pin`(16)、`archive`(36)、`inbox`(2)、`terminal`(468)、`search`(78)、`plus`(32)、`ellipsis`(26)、`pencil`(21)、`trash`(15)、`copy`(124)、`download`(35)、`history`(16)、`settings`、`square`、`play`、`check`、`x`、`info`、`moon`。
- **左栏的具体图标语义**：
  - 工作区/文件夹：`folder` / `folder-open`（展开态切换）、多文件夹行 `folder-row--multi`、新增工作区 `folder-plus`；
  - 树形展开：`chevron-right` / `chevron-down`；整栏收放另有 `leftbar-arrow` / `rightbar-arrow`；
  - 分组折叠：`sb-sec-fold`、置顶区 `pinned-fold`；
  - 会话与状态：置顶 `pin`、归档 `archive`、收件箱 `inbox`、状态用 dot；**会话"表情"刻意用 emoji 而非图标**（`sidebar.setEmoji` + 分类 emoji 选择器），是可选装饰而非功能标识；
  - 右栏面板：`panel-right`、终端 `terminal`、文件 `files`、待办 `list-todo`、子代理 `bot`。
- **图标样式也吃设计令牌**：`.ui-ico` / `.ui-ava` 用 `--space-*`、`--color-surface-raised`、`--p-hairline`、`--radius-lg`、`--duration-fast`、`--ease-out` 统一控制尺寸、描边与动效。
- **结论**：Kimi 的左栏图标是**一套有语义、有状态、随主题变色的描边图标系统**；唯一刻意用 emoji 的地方是会话表情，且不影响功能识别。

---

## 3. 我们当前的界面实况

### 3.1 壳层

- 顶栏：品牌 + 三视图（项目 / 时间线 / 技能）+ 全局搜索 + 中英切换 + 主题 + 设置 + 刷新（`index.html:27-56`）。
- 聊天视图：`.shell-chat` 为 `270px + minmax(0,1fr)` 两列（`styles.css:435`），阅读列 820px 居中（`styles.css:636`）；项目模式下左栏是**项目树**（manual 项目 + worktree 子节点，`app.js:2273`），右下有项目级工作台 `#project-workspace`（对话 / 记忆 / 待办）。
- 时间线视图：过滤侧栏 + 会话卡片（跨 agent 原生足迹）；技能视图：技能矩阵 + 详情面板。

### 3.2 左栏

- 会话条目（`app.js:1892`）：agent 图标 + 标题 + 路径 + meta（来源 · 时间）+「N 条待审批」红标 +「● 后台运行中」标（`app.js:1911`、`app.js:3699`）。
- 右键菜单：重命名 / 归档 / 删除。**没有**置顶、fork、导出、复制链接、emoji、已读未读。
- 项目树已具备 worktree 子节点与从硬盘删除（带未提交/未合并风险二次确认）——这是我们比 Kimi Code 更强的地方。

### 3.3 中央对话

- **Markdown 是自研极简实现**：`markdownToHtml`（`app.js:1365`）只按 ``` 切围栏 + 行内标记，**不渲染标题、列表、表格、引用、链接语法**，**无语法高亮**；行内标记见 `markdownInlineHtml`（`app.js:1351`）。
- **过程块摘要只有一行文字**：`formatProcessSummary`（`app.js:5111`）输出如"思考 + 3 个工具"；工具行**只有图标 + 标题**（`patchProcessBody`，`app.js:5123` 起），无路径、无结果统计、无 diff。
- 消息级：agent 图标、时间戳（发送/完成+耗时）、编辑/删除/重生成；直播气泡用 `data-live-stream="1"` 稳定锚点 + 未收束 checkpoint 行去重（0.2.36 已修）。
- **压缩点完全静默**：`[compaction-point]` 在两处渲染路径都被 `continue` 跳过（`app.js:3587` 历史回放、`app.js:4263` 线程消息渲染）——用户永远不知道上下文被压缩过。

### 3.4 输入区

textarea + 附件 chip + config chips（agent / model / thinking）+ agent 切换 + **审批卡**（`index.html:211` → `app.js:5724`）+ **插话队列卡**（`index.html:212` → `app.js:5374`）+ **后台活动横幅**（`index.html:210` → `app.js:3947`）。**没有**斜杠命令、@提及、权限模式胶囊、上下文容量条、队列项可编辑。

### 3.5 规模对比

| 维度 | Kimi Code | 我们 |
|---|---|---|
| i18n 键 | 2490（56 命名空间） | 约 499（project 242 / chat 240 / 其余约 40 个命名空间） |
| CSS 自定义属性 | 297 | 74 |
| 前端规模 | main bundle 2.2MB + CSS 967KB + 多 chunk | app.js 6404 + styles.css 2008 + i18n.js 1096 + index.html 434 行 |
| 框架 | Vue3 + Vite + Tailwind + Radix + markstream + shiki | **零依赖原生 JS + CSS**（自研渲染管线） |

### 3.6 我们左栏的图标现状（补充调研）

我们**没有图标系统**，全靠 Unicode 字符充当图标，风格互相打架：

| 位置 | 现用字符 | 问题 |
|---|---|---|
| 项目行标记 | `▣` U+25A3（`app.js:2124`） | 语义错位：项目是「目录」，方块不是文件夹 |
| 收件箱行标记 | `▤` U+25A4（`app.js:2124`） | 与项目同族的方块字符，辨识度低 |
| 「在项目中工作」按钮 | `▤`（`index.html:230`） | **同一符号两义**（收件箱 / 工作目录） |
| worktree 子节点 | `⑂` U+2442（`app.js:2159`） | OCR 字符，用户几乎不可能认得 |
| 文件浏览条目 | `📄` U+1F4C4 / `▸` U+25B8（`app.js:4866`） | 彩色 emoji 与几何字符混排 |
| 附件 kind | `🔗` / `📄`（`app.js:4523`、`app.js:4657`） | 彩色 emoji，与纸墨调性冲突 |
| 树形展开 | `▾` U+25BE / `▸` U+25B8（`app.js:2304`、`app.js:5821`） | 绑定系统字体，字号与基线随平台漂移 |
| 后台子代理标记 | `✦` U+2726（`app.js:3732`） | 自造符号，无既定语义 |
| underlay 视图徽标 | `◈` U+25C8（`app.js:4319`） | 同上 |
| 符号链接 / 目录标记 | `⇄` / `●`（`app.js:375`） | 拿文字字符当状态点 |
| 审批状态 | `○` `✓` `✗`（`app.js:5016-5019`） | 与其他族不同，颜色要逐个 CSS 覆盖 |
| 主题按钮 | 静态 `◐`（`index.html:50`）/ 三态 `◐ ☾ ☀`（`app.js:6303`） | 静态标记与动态三态不一致 |
| 新建 / 添加 | `＋` U+FF0B 全角（`index.html:156`、`index.html:216`、`app.js:4581`） | 全角字宽偏大，与半角文本不齐 |
| 状态点 | `●`（`index.html:143`、`app.js:1115`） | 文字字符当圆点 |
| 其余按钮 | `⚙` `↻` `📁` `⌂` `↑` `⋯` | 跨来源混合，无统一基座 |

> 保留项：`→` `≤` `≠` `∅` `−` 属正文标点或数值符号，不属于图标体系，改造时不要动。

**对照结论**：我们左栏一列里同时出现**彩色 emoji**（📄 🔗 📁）、**几何块字符**（▣ ▤ ▾ ▸ ●）、**自造符号**（⑂ ✦ ◈）和**全角标点**（＋）四类视觉语言；线程行用彩色品牌 logo（`makeToolMark`，`app.js:84`）、项目行用单色字符块——同一列两套语言。所有字符都绑定系统字体，Linux / Windows / macOS 上大小、基线、色彩各不相同；`⑂`（U+2442）这种字符用户几乎不可能认得。

---

## 4. 逐项差距表

| # | 维度 | Kimi Code 做法 | 我们现状 | 判断 |
|---|---|---|---|---|
| 1 | 工作态与叙事分离 | 右栏 dock：Todos/Goal/Subagent/Bash/Plan + 文件树 + 终端 | 审批卡、后台横幅全挤在输入框上方；待办只挂项目级工作台 | **Kimi 更合理**——叙事流保持干净，状态进面板 |
| 2 | 工具摘要表达 | 结构化 chips：created/edited/lines/results + 路径 | 一行文字"思考 + N 个工具"，工具行只有图标+标题 | **Kimi 更合理**——扫读成本差一个量级 |
| 3 | 差异呈现 | 独立 diff worker + 行号 + 折叠 hunk + 分栏 | 无 diff，只有工具标题 | **Kimi 更合理**——agent 的主要产出就是改动 |
| 4 | 流式协议 | item 级 started/updated/delta/**removed** | block 级（thought/tool/text/system），无法表达"删掉又改写" | Kimi 更强，但改造面大 |
| 5 | 上下文与压缩 | 容量卡 + 压缩点可见 + 可取消计划压缩 | **完全无感知**（marker 被静默跳过） | **Kimi 更合理**——这是我们最该补的 |
| 6 | 会话状态 | 等待回答 / 等待权限 / 已中止 三种芯片 | 仅"N 条待审批" + "后台运行中" | **Kimi 更合理**——状态维度更细 |
| 7 | 输入区表达力 | 斜杠命令 / @文件 / 权限模式胶囊 / 队列可编辑 / 截图 | 附件 chip + config chips + agent 切换 + 插话队列（不可编辑） | Kimi 更完整；我们的插话队列是亮点 |
| 8 | 侧栏会话管理 | 置顶/fork/导出/复制链接/emoji/已读/分页 | 重命名/归档/删除 | Kimi 生命周期更完整 |
| 9 | 内容渲染 | markstream + shiki + KaTeX + mermaid + 表格 + 脚注 + admonition | 自研极简 Markdown，标题/列表/表格都不渲染 | **Kimi 更合理**——直接影响可读性 |
| 10 | 个性化 | 字体四路分离 + 5 档字号 + 明暗跟随 | 单一字号、明/暗/自动 | Kimi 更细 |
| 11 | 面板编排 | 左右栏折叠 + 拖拽调宽 + 面板搬家（左/右/底） | 固定两列，不可调宽 | **Kimi 更合理**——但改造面最大 |
| 12 | 目录信任 | 信任确认弹层 | 无（自动在任意目录建 `.session-trail/`、自动起 agent） | **我们更弱**——安全缺口，比任何视觉项都重要 |
| 13 | 跨 agent 足迹/时间线/项目记忆/交接 | 无（单 agent 自家会话） | 已有，是产品主线 | **我们更强**——不可被带跑 |

---

## 5. 研究结论

Kimi Code 更合理的六点：

1. **工作态与叙事分离**：待办/计划/终端/子代理是"正在做什么"，聊天流是"说了什么"，混在一起两头都不好用；我们把审批与后台提示塞进输入框上方，正是把工作态挤进了叙事流。
2. **结构化工具摘要**：一次 Bash 或一次 Edit 的信息量应该是"改了 3 个文件 / +128 −34 行 / 路径清单"，而不是"Bash"。提升的是**扫读效率**，是最便宜的高价值借鉴。
3. **上下文容量与压缩点可见**：我们已在做 ACP 证据驱动状态（0.2.34），但上下文预算与压缩对用户仍是黑箱；用户最怕"agent 忘了前面说过什么"，而我们恰好把压缩点藏了起来。
4. **会话状态芯片**：等待回答 / 等待权限 / 已中止三态，比"待审批条数 + 后台运行"更能让用户一眼看出会话卡在哪。
5. **面板可折叠、可调宽、可搬家**：工具面板跟着当下任务走（左树右终端），比固定两列更适合多项目并行。
6. **字体与字号分用途**：正文可大、代码可小、终端可独立；我们只有一档字号。
7. **图标要成体系，而不是 Unicode 字符堆**：Kimi 的左栏是一套描边式 SVG 图标（24×24、`stroke: currentColor`）——文件夹就是文件夹、worktree 就是分支图标；我们用 `▣ ▤ ⑂ ✦ ◈ 📄 🔗 ＋` 拼出来的左栏在三个系统上长得都不一样，还出现同一符号两义（`▤` 同时表示收件箱与「在项目中工作」）。换成 SVG 图标后顺带解决主题跟随、尺寸统一与可访问性。

可落地的借鉴清单与优先级见 [kimi-code-ui-improvement-plan.md](kimi-code-ui-improvement-plan.md)。