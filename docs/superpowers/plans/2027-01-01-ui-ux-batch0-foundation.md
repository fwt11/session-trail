# 批次 0：主题、无障碍与窄屏壳层 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在不动会话数据模型的前提下，修复亮色 CSS 自引用变量、明暗对比度与暗色过程块硬编码底色，补齐键盘 Tab/skip-link，并让 ≤1000px 半屏窗口首屏直接看到对话且侧栏/Dock 成为抽屉。

**Architecture:** 纯前端 `index.html` / `styles.css` / `app.js` / `i18n.js` 增量修改 + `server/embed.rs` CSS 静态守卫。外层 `.shell-chat` 在宽屏几何完全不变；窄屏改 fixed 侧栏抽屉与 absolute Dock 抽屉，状态只读写 DOM class/属性。

**Tech Stack:** Vanilla CSS/JS、Rust rust-embed 单测、隔离 `serve` + 本机 Playwright Chromium。

**Spec:** `docs/superpowers/specs/2027-01-01-ui-ux-improvement-design.md`

## Global Constraints

- 同时遵守总路线图 `docs/superpowers/plans/2027-01-01-ui-ux-improvement.md` 的 Global Constraints、浏览器骨架、i18n 对齐命令与进程纪律。
- 不动 `index.html` 首帧内联脚本（CSP sha256 守卫必须继续绿），不放宽 CSP。
- 本批次不引入 `attention` 视图；`switchView`/`syncSkipLink` 白名单仍为 `chat / timeline / skills`（批次 3 再扩）。
- 本批次保留项目文件夹图标折叠逻辑不动（chevron 恢复到批次 4 统一做），只让窄屏抽屉选中项目/对话后自动收起。
- 测试浏览器前必须先 `cd desktop/src-tauri && cargo build`，临时脚本用总路线图骨架放 `mktemp` 目录、自起自灭。

## Review Focus

- 亮色自引用变量修好后 `--focus-ring` 在非 focus-visible 鼠标点击与键盘 Tab 下行为不同；测试必须显式用键盘或断言 `:focus-visible` 触发后 outline 实线可见（→ Task 0.1 Step 4）。
- 暗色块若漏覆写 `--focus-ring`，浅色 forest 焦点环在深底上看不清；Rust 测试与 computed style 双重断言（→ Task 0.1 Step 1/4）。
- 窗口在抽屉打开时从 1000 resize 到 1001：fixed 样式若残留会把桌面项目栏挤出屏幕（→ Task 0.3 Step 1/4 精确边界断言）。
- Esc 同时遇到菜单、窄屏 Dock、侧栏抽屉时一次只能关一层，不能一键全关或误触停止回合（→ Task 0.3 Step 1/4 层级断言）。
- Tab 重建后事件监听若绑在动态子节点上会丢；委托必须挂静态父 `#project-workspace` / `#chat-dock`（→ Task 0.2 Step 1/4 重渲染后再按键测试）。

---

### Task 0.1: 主题令牌、AA 对比度与过程块主题化

**Files:**
- Modify: `desktop/src-tauri/ui/styles.css:1-49`（`:root`）、`830-839`（`.md-body code`）、`1074-1144`（过程块/args）、`1969-2005`（`[data-theme=dark]`）
- Test: `desktop/src-tauri/src/server/embed.rs`（文件末尾新增 `#[cfg(test)] mod ui_css_tests`）

**Interfaces:**
- Consumes: rust-embed `Ui::get("styles.css")`（embed.rs 内私有静态可被子模块访问）。
- Produces: 亮暗均有效的 `--grid-line`、`--focus-ring`、`--topbar-bg`、`--ok-ring`、`--backdrop`；明暗成对 `--process-bg`、`--process-border`；高对比 `--muted`、`--rust`；`--rust-dark`（亮色覆写）。

- [ ] **Step 1: 写失败的 Rust CSS 静态守卫**
在 `embed.rs` 加两个测试：读取 `Ui::get("styles.css")` 文本，逐行按 `--` 前缀声明解析属性名，断言不存在 `value` 中包含 `format!("var({name})")` 的自引用；并断言 `[data-theme="dark"]` 切片包含 `--focus-ring:` 与 `--process-bg:`，全文含 `--process-border:`。
- [ ] **Step 2: 跑测试确认红**
Run: `cd desktop/src-tauri && cargo test ui_css`
Expected: FAIL（当前 5 个自引用命中、暗色无 focus-ring）。
- [ ] **Step 3: 写精确令牌与过程块规则**
- 亮色 `:root`：`--muted:#59635b; --rust:#b43f20; --rust-dark:#a94024; --grid-line:rgba(41, 76, 64, .035); --focus-ring:#294c40; --topbar-bg:rgba(243, 241, 234, .96); --ok-ring:rgba(76, 133, 105, .16); --backdrop:rgba(23, 38, 33, .32); --process-bg:#faf5e9; --process-border:#c5a15a;`（去掉 5 个自引用行）。
- 暗色块加 `--focus-ring:#9ad7bd; --process-bg:#242b25; --process-border:#8f7434;`（保留暗色现有 `--rust/#e2704a` 等不动）。
- `.chat-thought, .chat-process` 的边框色改 `var(--process-border)`（`border-left` 宽度和样式不变）、背景改 `var(--process-bg)`；`.chat-process summary` 颜色改 `var(--ink)`（不再用暗色 `--notice-text` 配浅底）；`.chat-process-body .chat-step` 背景改 `var(--card)`。
- `.chat-step-args` 改 `font-size:calc(11.5px * var(--font-scale)); opacity:1;`（颜色继续 `var(--muted)`）。
- `.md-body code` 背景改 `var(--code-bg)`。
- [ ] **Step 4: 跑 Rust 测试、cargo build 与 Chromium 计算样式验收**
Run: `cd desktop/src-tauri && cargo test ui_css && cargo build`（随后跑临时 E2E）。
E2E 断言（light/dark 各 reload 一次，页面内插入测试 `<button id="kb">` 和 `.chat-process>summary`）：
1. light topbar 计算背景 alpha > 0；`--focus-ring` trim 非空；用 `page.keyboard.press('Tab')` 聚焦到 `#kb`（先确保它在首个可聚焦顺序）或 `page.evaluate(() => { kb.focus(); })` 配合键盘 Tab 后断言 `getComputedStyle(kb).outlineStyle !== 'none'` 且 `outlineWidth` 像素值 ≥ 2。
2. JS 计算相对亮度，断言 light `--muted` 对 `--paper` ≥ 4.5、白字 `#fffef9` 对 light `--rust` ≥ 4.5、light 与 dark 的过程 summary 计算色对 `--process-bg` 均 ≥ 4.5。
3. dark 下 `.chat-process` 计算 `backgroundColor` 不等于 `rgb(250, 245, 233)`。
Expected: 全绿。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/styles.css desktop/src-tauri/src/server/embed.rs
git commit -m "fix(ui): 修复主题自引用变量与明暗过程块对比度"
```

### Task 0.2: Tab 键盘委托、动态 skip-link 与元信息字号

**Files:**
- Modify: `desktop/src-tauri/ui/index.html:27` 及三个 `<main>`（59、150、251 附近）
- Modify: `desktop/src-tauri/ui/app.js:2339`（`switchView`）、`2917-2938`（`renderDock` tabs）、`4073-4089`（项目 tabs）与初始化绑定段
- Modify: `desktop/src-tauri/ui/styles.css`（元信息字号规则）
- Modify: `desktop/src-tauri/ui/i18n.js`（zh/en `skip.content`）

**Interfaces:**
- Produces:
  - `bindTabListKeyboard(root)`：静态根事件委托，监听 ArrowLeft/ArrowRight/Home/End。
  - `syncSkipLink(viewName)`：白名单 `["chat","timeline","skills"]`，非法值回落 `"chat"`，更新 `href="#view-<name>"` 与 `textContent = t("skip.content")`。

- [ ] **Step 1: 写失败的键盘/skip 浏览器测试**
mock 一个 thread 使 `#chat-dock-toggle` 可见，断言：
1. chat 初始 `.skip-link` `href` 属性为 `#view-chat`；切 timeline 后为 `#view-timeline`；三个 main 均有 `tabindex="-1"`。
2. 打开 Dock，focus active tab 按 ArrowRight 后下一 tab 获焦且 `aria-selected="true"`、旧 tab `tabIndex=-1`；Home/End/循环 ArrowLeft 均正确；手动触发一次 `renderProjectWorkspace()` 重建 tabs 后，ArrowRight 在新节点上仍生效（证明委托在静态根）。
3. 指定 class（`.chat-msg-role,.thread-meta,.thread-path,.project-branch,.chat-dock-hint,.chat-dock-row-status,.filter-note`）存在的样本计算字号均 ≥ 11px（font-scale=1）。
- [ ] **Step 2: 确认红**
Run: `node <临时>/task02.mjs`（已 `cargo build` 或纯前端静态时先 build）
Expected: FAIL（href 仍是 #timeline，ArrowRight 不切）。
- [ ] **Step 3: 实现**
- `index.html`：三个 `<main>` 加 `tabindex="-1"`；skip-link `href="#view-chat"`、`data-i18n="skip.content"`。`i18n.js` 双语删 `skip.timeline`、加 `skip.content`（「跳至当前视图内容」/「Skip to main content」）。
- `app.js` 实现 `syncSkipLink` 并在 `switchView` 及初始化末尾调用。实现 `bindTabListKeyboard(root)`：在 root 监听 keydown，找 `event.target.closest('[role="tab"]')`，只响应四键；`preventDefault()` 后取所在 tablist 内可见 `[role=tab]` 数组算循环 index，执行 `tabs[next].focus(); tabs[next].click();`。初始化时对 `#project-workspace` 与 `#chat-dock` 各调用一次。
- `renderDock` tab 设 `id="dock-tab-"+key`、`aria-controls="chat-dock-panel"`、`tabIndex = active ? 0 : -1`、`title = label`；`.chat-dock-body` 设 `id="chat-dock-panel"`、`role="tabpanel"`、`aria-labelledby` 为当前 tab id。
- 项目 tab 设 `id="project-tab-"+key`、`aria-controls="project-tab-panel"`、`tabIndex` 同上；`.project-tab-body` 设 `id="project-tab-panel"`、`role="tabpanel"`。
- 上述 7 个 class 对应具体 CSS 规则的 font-size 改为 `calc(11px * var(--font-scale))`（有重复规则时改最后生效那条）。
- [ ] **Step 4: 验证绿与 i18n**
Run: `node --check desktop/src-tauri/ui/app.js`、Global Constraints 的 i18n 对齐命令、`cd desktop/src-tauri && cargo test ui_css`、浏览器脚本。
Expected: i18n OK（键总数不变），浏览器断言全绿，英文界面无 `skip.timeline` 残留。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/index.html desktop/src-tauri/ui/app.js desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/i18n.js
git commit -m "feat(ui): 补 Tab 键盘操作、动态跳转链接与字号下限"
```

### Task 0.3: 窄屏侧栏抽屉、首屏对话锁定与窄屏 Dock 覆盖抽屉

**Files:**
- Modify: `desktop/src-tauri/ui/index.html`（`.topbar` brand 前按钮、`.shell-chat` 内遮罩、`.chat-sidebar` id）
- Modify: `desktop/src-tauri/ui/styles.css:109-119`（topbar）、`449-465`、`:568-586`（dock）、`922-932`（`@media max-width:1000px`）
- Modify: `desktop/src-tauri/ui/app.js:2896-2944`（`renderDock`）、`openProject`/`selectThread` 成功入口、`switchView`、全局 Esc/`resize` 监听区（约 7990 附近）
- Modify: `desktop/src-tauri/ui/i18n.js`（`sidebar.drawer_open`、`sidebar.drawer_close`、`dock.close`）

**Interfaces:**
- Produces: `setSidebarDrawerOpen(open)`（唯一抽屉状态函数，开关依据 `.is-drawer-open` class 读取，不另建易漂移布尔变量）；DOM `#mobile-sidebar-toggle`、`#chat-drawer-backdrop`、`#chat-dock-close`。
- Dock 开合仍统一调用既有 `toggleDock()`，不新建 `setDockDrawerOpen` 包装函数。

- [ ] **Step 1: 写失败的 900px / 999 / 1000 / 1001 几何测试**
mock 项目列表与 active thread 后进入 thread，断言：
1. `900×900`：`#chat-area` top ≤ 60px；`.chat-sidebar` computed position 为 fixed 且默认不可见（rect.right ≤ 1 或 transform 矩阵偏移出屏）；`#chat-messages` 首屏可见；composer bottom ≤ 900。
2. 点 `#mobile-sidebar-toggle`：侧栏 `.is-drawer-open`、`aria-expanded="true"`、`#chat-drawer-backdrop` 显示；点击抽屉内某项目行打开项目后抽屉自动关闭、`aria-expanded="false"`。再开抽屉按 Esc 关闭且焦点回 toggle。
3. 同时打开窄屏 Dock 和侧栏抽屉（先开 Dock 再开侧栏）：按一次 Esc **只关侧栏抽屉、Dock 仍开**；再按 Esc 关 Dock；再按 Esc 不触发任何网络 stop 请求（拦截 POST `/api/chat/cancel` 计数为 0）。
4. 在 `999→1000→1001→1200` resize 序列中（抽屉保持打开跨到 1001）：1001 时抽屉强制关闭、`.chat-sidebar` position 非 fixed、内联或计算 transform 不遮挡页面，backdrop 隐藏。
5. `900px` 打开 Dock：`#chat-dock` position absolute、bottom 与 `#chat-area` bottom 差 ≤ 2、top 在 composer top 之上；`#chat-dock-close` 在 tablist **外**且可点击关闭；`.chat-dock-tabs` 内仍只有 `[role=tab]` 节点。
6. `1440px` 打开/关闭 Dock：`.shell-chat` computed `gridTemplateColumns` 不变，关闭后 `.chat-area` `paddingRight === '0px'`。
- [ ] **Step 2: 跑确认红**
Run: 临时脚本
Expected: FAIL（900 下 chat top≈848、sidebar 非 fixed、无按钮）。
- [ ] **Step 3: 实现 HTML/CSS 抽屉与统一关闭链**
- HTML：brand 前插 `<button id="mobile-sidebar-toggle" class="button-icon mobile-sidebar-toggle" type="button" aria-controls="chat-sidebar" aria-expanded="false" data-icon-btn="panel-left"></button>`（在初始化处或 `hydrateIcons` 里给带 `data-icon-btn` 的元素设置 `iconSvg(...)` 自写常量；也可创建后 `replaceChildren(iconNode('panel-left'))`）。给 `<aside class="chat-sidebar">` 加 `id="chat-sidebar"`。`.shell-chat` 内开头插 `<button id="chat-drawer-backdrop" class="chat-drawer-backdrop" type="button" hidden aria-label="关闭侧栏"></button>`。
- 桌面默认 CSS（min-width:1001px）强制 `#mobile-sidebar-toggle, .chat-drawer-backdrop { display:none !important; }`。
- `setSidebarDrawerOpen(open)`：`on = Boolean(open) && innerWidth <= 1000 && document.body.dataset.view === 'chat'`；同步 `.chat-sidebar.classList.toggle('is-drawer-open', on)`、toggle `aria-expanded` 与 aria-label（取两个新 i18n 键）、backdrop.hidden=`!on`；关闭后清理调用方焦点按 Esc 分支显式处理。
- `@media (max-width:1000px)`：
  - `.shell-chat { width:min(960px,100vw); margin:0 auto; gap:0; height:calc(100vh - 56px); grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr); }`
  - `.chat-sidebar { position:fixed; top:56px; bottom:0; left:0; width:min(320px,86vw); height:auto; z-index:40; background:var(--paper); border-right:1px solid var(--line); padding:20px 14px 24px; overflow-y:auto; transform:translateX(-105%); transition:transform .2s ease; }`；`.chat-sidebar.is-drawer-open{transform:translateX(0)}`。
  - `.chat-drawer-backdrop:not([hidden]){display:block;position:fixed;inset:56px 0 0;z-index:35;border:0;background:var(--backdrop)}`。
  - `.chat-area{overflow:hidden;border-radius:0}`、`.chat-area.has-dock{padding-right:0}`；移除/覆盖旧规则里 `.chat-sidebar{overflow:visible}` 和 `.chat-area{overflow:visible}`。
  - `.chat-dock{position:absolute;inset:0 0 0 auto;width:min(360px,100%);max-height:none;z-index:30;border-top:0;border-left:1px solid var(--line);box-shadow:-12px 0 32px rgba(0,0,0,.14)}`。
  - `.mobile-sidebar-toggle{display:inline-flex;margin-right:6px}`，且加 `body:not([data-view="chat"]) #mobile-sidebar-toggle{display:none}`（避免时间线/技能顶栏冒出无关按钮）。`topbar` 在 900px 下现有元素若挤压，保持 `.local-label` 隐藏并给 `.topbar-actions` `min-width:0`，全局搜索 input `max-width:min(200px,28vw)` 保证按钮不溢屏。
- `renderDock` 结构改为 `.chat-dock-bar`（flex）内含 `.chat-dock-tabs`（role=tablist，flex:1,min-width:0）和独立 `<button id="chat-dock-close" class="button-icon" type="button">`（iconNode("x")、aria-label `t("dock.close")`、click `toggleDock()`）。**close 钮绝不放进 tablist**。`host.replaceChildren(bar, body)`，其他 dock body 逻辑不变；所有 tab 保留 `title` 与 `white-space:nowrap`。
- 事件：`#mobile-sidebar-toggle` click 读 `.chat-sidebar.classList.contains('is-drawer-open')` 取反调 `setSidebarDrawerOpen`；backdrop click 调 `setSidebarDrawerOpen(false)`；`openProject` 成功分支和 `selectThread` 的 `setChatMode("thread")` 后调 `setSidebarDrawerOpen(false)`；`switchView` 非 chat 调 false；resize 监听在 `innerWidth > 1000` 调 false。全局 Escape 链在原有关闭右键菜单/配置菜单之后追加：若窄屏且侧栏开着 → 关侧栏并 focus toggle 并 return；否则若窄屏且 dock 开着 → `toggleDock()` 并 return。顺序写“先侧栏（最上层）后 Dock”，与 Step 1 测试先开 Dock 再开侧栏一致。
- [ ] **Step 4: 跑全部边界断言与既有几何不变量**
Run: `node --check`、i18n 对齐命令、`cd desktop/src-tauri && cargo build`、E2E 脚本。
Expected: 999/1000/1001/1200 全过；1440 开合零几何变化；亮色键盘焦点仍可见；无横向溢出。
- [ ] **Step 5: Commit**
```bash
git add desktop/src-tauri/ui/index.html desktop/src-tauri/ui/styles.css desktop/src-tauri/ui/app.js desktop/src-tauri/ui/i18n.js
git commit -m "fix(ui): 窄屏侧栏与 Dock 改抽屉并保住首屏对话"
```

## 批次 0 出口验收

- [ ] 跑 `cd desktop/src-tauri && cargo test ui_css` 与 `cargo test csp_whitelists_exactly_the_boot_inline_script`（全绿）。
- [ ] 用真实 DB 只读副本截图 `1440 light/dark thread + Dock`、`900 light/dark thread 首屏 + 侧栏抽屉`，ReadMediaFile 目检无横向滚动、无低对比过程块、无顶栏遮挡。清理截图前先把结论写入批次汇报（临时目录在汇报后即可删）。
- [ ] 向用户展示 900px 首屏前后对比结论并确认后，才进入批次 1。
