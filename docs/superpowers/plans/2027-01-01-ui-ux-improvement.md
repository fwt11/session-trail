# UI/UX 架构提升 Master Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 按已批准的新产品原则重建「一个会话一种身份、不可变 seq 因果时间线、状态与叙事分家、多 Agent 注意力统一出口」，并在安全主题令牌与窄屏抽屉底盘上完成渐进披露和视觉收口。

**Architecture:** 底层 SQLite 表保持分治，在 Rust 新增 `conversations` 聚合服务与 `/api/conversations` 统一读写接口；`chat_messages` 增 `timeline_seq / turn_id / segment_closed`，在插话真实消费点做原子落位并切分 assistant 段；前端主视图统一消费会话摘要与按 `timeline_seq` 排序的段消息，瞬时协议状态改走只发 SSE 不落块的 `emit_live_only`；目录信任下沉 `settings.json` 与后端副作用前门禁。

**Tech Stack:** Rust（rusqlite transactions、axum、serde、rust-embed）+ 零依赖原生 HTML/CSS/JS（`app.js` 仍为单文件经典脚本），本机全局 Playwright + `/usr/bin/google-chrome` 做隔离 E2E；无新运行时依赖、无前端框架。

**Spec:** `docs/superpowers/specs/2027-01-01-ui-ux-improvement-design.md`

## 可独立执行的子计划（严格 0 → 1 → 2 → 3 → 4 顺序）

本规格涉及多个独立子系统，按 writing-plans 的 Scope Check 拆成 5 份各自可测试、可交付的批次实施计划。**不要跨批次并行修改同一文件。**

- [ ] **批次 0（无前置）**：`docs/superpowers/plans/2027-01-01-ui-ux-batch0-foundation.md`
  - Task 0.1 主题令牌、AA 对比度与过程块/内联代码主题化
  - Task 0.2 Tab 键盘、skip-link 与元信息字号下限
  - Task 0.3 窄屏侧栏抽屉、首屏对话锁定与窄屏 Dock 覆盖抽屉
- [ ] **批次 1（前置：0）**：`docs/superpowers/plans/2027-01-01-ui-ux-batch1-unified-conversations.md`
  - Task 1.1 `conversations` 纯合并器 + Store 原子隐藏/改名（含单边隐藏防复活）
  - Task 1.2 `/api/conversations` 列表与原子 hide/rename HTTP 接口（含注入标题清洗）
  - Task 1.3 前端统一会话列表（项目单「会话」Tab + 统一足迹 + 同源 `⋯` 菜单 + 单源元信息更新 + 回收站恢复）
  - Task 1.4 新建 Worktree 默认改仓外集中目录（既有目录不迁）
- [ ] **批次 2（前置：1）**：`docs/superpowers/plans/2027-01-01-ui-ux-batch2-causal-steer-timeline.md`
  - Task 2.1 `chat_messages` 增 `timeline_seq/turn_id/segment_closed` 与段/放置事务方法
  - Task 2.2 Turn 段缓冲与 `segment_gate`、回合启动原子建段、插话消费切分（含防跨段 text 合并）与 `steer_mode` 透出
  - Task 2.3 前端按段消息渲染与 SSE 分桶增量 patch，彻底移除时间戳排序和直播单气泡假设
  - Task 2.4 运行时可见主发送按钮、按 `steer_mode` 的投递提示与 queued/sending 投递条（保留撤回边界）
- [ ] **批次 3（前置：1、2）**：`docs/superpowers/plans/2027-01-01-ui-ux-batch3-attention-ia-trust.md`
  - Task 3.1 持久化 `last_read_timeline_seq` / `last_turn_outcome`、read 接口与统一 attention 计算
  - Task 3.2 顶栏改「工作台 / 足迹 / 待处理」、技能移到设置、待处理一级视图
  - Task 3.3 同 Agent「在此处分叉」复用 `/api/chat/handoff` 并抽公共接流函数
  - Task 3.4 目录信任落 `settings.json`、后端副作用前 409 门禁与设置撤销 UI
- [ ] **批次 4（前置：1、2、3）**：`docs/superpowers/plans/2027-01-01-ui-ux-batch4-experience-polish.md`
  - Task 4.1 `Turn::emit_live_only`、协议状态退出聊天正文、Running 安静事实与简洁/活力动效开关
  - Task 4.2 恢复固定三列 chevron、项目根菜单与 Hero 收敛、「移除项目」术语
  - Task 4.3 Dock 四页签「当前工作」合并计划与项目任务（已完成默认折叠）、字体两路收敛
  - Task 4.4 技能矩阵列宽/状态/选中态收口
  - Task 4.5 全量跨批次验收、截图目检与项目记忆回写

## Global Constraints（所有子计划共享，逐字执行）

- **零新依赖与零框架**：不引 Vue/React/Tailwind/Radix/图标库/CDN；运行时源码不加 npm 依赖。图标为手写 24×24、`fill="none"`、`stroke="currentColor"`、`stroke-width="2"`、round cap/join SVG；Agent 品牌 logo 保留；emoji 只作可选装饰，不作功能图标。
- **安全渲染**：正文经现有 `markdownToHtml` 先转义再渲染；不直插未消毒 `innerHTML`；自写 SVG 常量 `innerHTML` 注释照旧；落定 Markdown DOM 与 `<details>` 状态不因流式/轮询重建丢失；`<pre>` 保持自身横滚。
- **CSP 与首帧脚本**：`index.html` 现有唯一内联首帧脚本**逐字节不动**，`server/embed.rs` 的 `CONTENT_SECURITY_POLICY` 不放宽、不加 `unsafe-inline`；动效风格等新属性在外链 `app.js` 初始化设置。
- **IA 与视图键兼容**：可见一级标签改为「工作台（`data-view="chat"`）/ 足迹（`data-view="timeline"`）/ 待处理（`data-view="attention"`）」，内部 `data-view` 值与 localStorage 视图 key 不改 `chat/timeline`；`skills` 视图与 DOM `#view-skills` 保留，从设置进入。
- **数据与项目规则**：项目卡列表仍只认 `manual=true && !hidden` 与 linked worktree；底层 `chat_threads` 与 `sessions` 不物理并表；旧 API 保留兼容但主 UI 走 `/api/conversations`；不删历史 system 消息或用户 overlay 标题，不迁移已有 `.worktree/`。
- **消息顺序铁律**：`timeline_seq` 一旦非 NULL 永不改变；`thread_messages` 只返回 `timeline_seq IS NOT NULL` 且按 `timeline_seq ASC` 排序的行；前端渲染顺序只取服务端数组顺序或明确更大 seq 的新增段追加，禁止 `created_at` 排序、禁止按 `duration_ms == null` 判直播、禁止因 `selectThread`/checkpoint 重排已有节点。
- **段与锁纪律**：`Turn.blocks / assistant_text / thought_text` 只代表当前打开段；`record_block`、checkpoint、steer roll 统一先拿 `segment_gate`（锁顺序只准 `segment_gate` → 各内容锁/persist_state，不跨 `.await`）；切分后清空段缓冲防止相邻 text 合并进上一段；`emit_live_only` 绝不调用 `record_block`。
- **投递诚实**：未确认消费的 `sending` 插话只出现在投递状态条，不进主聊天历史；仅 `kind=="queue_turn" && state=="queued"` 可撤回；后端 `steer_delivery_mode(source)` 是前端 `steer_mode` 唯一来源。
- **注意力诚实**：未读仅针对应用内 `thread_id` 的非空 assistant 正文且按 `last_read_timeline_seq` 计算；窗口隐藏或查看其他线程时不自动清未读；正常后台运行不挤进「需要处理」主列表；不臆造「等待用户回答」。
- **目录信任副作用**：未信任请求返回 409 `code="directory_untrusted"` 时，必须零新增 `chat_threads` 行、零新建 `.session-trail`、零启动 agent；信任根写入 settings 与放行在同一后端请求完成；路径包含判断用 `Path` 组件而非字符串前缀。
- **分页措辞诚实**：因 `project_root` 是派生值，`/api/conversations` 的过滤/分页在 Rust 内存完成，注释、文档与汇报只写「减少传输与 DOM」，禁止宣称 SQL 层分页。
- **纯展示偏好 localStorage**：仅 `session-trail.motion-style`、Dock 状态、字体等纯展示偏好存 localStorage；目录信任、已读位置、回合结局必须落后端存储。
- **字体缩放**：字号继续写 `calc(Npx * var(--font-scale))`（最小档规则不删），默认 `--font-scale: 1`。
- **临时目录与进程纪律**：临时 DB、假 HOME、测试脚本和截图目录一律 `mktemp -d` / `fs.mkdtempSync(os.tmpdir())` 并清理，禁止固定 `/tmp` 路径和 `/tmp` 下 `.git`；只停脚本自己 spawn 的精确 PID（`child.kill()`），严禁 `pkill -f` 或按进程名宽匹配杀掉用户桌面端。
- **嵌入与构建验证**：改 `ui/` 后跑浏览器前必须 `cd desktop/src-tauri && cargo build`（让 `SESSION_TRAIL_UI_HASH` 触发重嵌）；验证新前端用页面内 `fetch('/app.js').then(r=>r.text())` 与磁盘文件逐字比对，不靠 `grep` 压缩二进制。
- **既有测试基线**：若全量 `cargo test` 仅失败 `chat::manager::quota_avoid_tests::create_and_switch_auto_avoid_limited_agent_among_all_available`，用干净 HEAD 对照确认后才可记为既有环境基线；任何新增失败不得归为基线蒙混。
- **Rust 验证推荐命令**（AGENTS.md 私有 `/tmp` 约定）：
  `unshare -rm sh -c 'mount -t tmpfs tmpfs /tmp && cd /home/fwt/workspace/projects/merge/desktop/src-tauri && cargo test'`（沙箱不支持 `unshare` 时退为 `cd desktop/src-tauri && cargo test` 并记录）。
- **i18n 键集合对齐命令**（每次改 `i18n.js` 后必跑，zh/en 键数与集合同时相等）：
  `node -e 'const fs=require("fs"),vm=require("vm");const c={};vm.createContext(c);vm.runInContext(fs.readFileSync("desktop/src-tauri/ui/i18n.js","utf8")+"\n;globalThis.__D=I18N_DICT;",c);const z=Object.keys(c.__D["zh-CN"]),e=Object.keys(c.__D["en"]);if(z.length!==e.length||z.some(k=>!e.includes(k))||e.some(k=>!z.includes(k))){console.error({z:z.length,e:e.length});process.exit(1)}console.log("i18n OK",z.length)'`

## 浏览器验收统一骨架（每个 Task 在 `mktemp -d` 里写 `test.mjs` 使用）

仓库不把 Playwright 写进 npm 依赖；E2E 脚本放临时目录（不进 git），通过绝对路径 import 本机已装的全局 Playwright。模板如下，各 Task 把 `runAssertions` 换成自己 Step 1 列出的具体断言（失败必须 `throw`，进程非 0 退出）：

```js
import { chromium } from '/home/fwt/.local/lib/node_modules/playwright/index.mjs';
import { spawn } from 'node:child_process';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path';
const assert = (cond, msg) => { if (!cond) throw new Error('ASSERT FAILED: ' + msg); };
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'st-ui-data-'));
const home = fs.mkdtempSync(path.join(os.tmpdir(), 'st-ui-home-'));
const bin = process.env.ST_BIN || '/home/fwt/workspace/projects/merge/desktop/src-tauri/target/debug/session-trail-desktop';
const child = spawn(bin, ['serve', '--port', '0', '--data-dir', tmp, '--home', home, '--no-watch'], { stdio: ['ignore', 'pipe', 'pipe'] });
let stderr = ''; child.stderr.on('data', d => { stderr += d; });
const url = await new Promise((resolve, reject) => {
  let out = ''; const timer = setTimeout(() => reject(new Error('serve timeout ' + stderr)), 30000);
  child.stdout.on('data', d => { out += d; const m = out.match(/http:\/\/127\.0\.0\.1:\d+\/\?key=\S+/); if (m) { clearTimeout(timer); resolve(m[0]); } });
});
const browser = await chromium.launch({ executablePath: '/usr/bin/google-chrome', headless: true, args: ['--no-sandbox'] });
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 960 } });
  const pageErrors = []; page.on('pageerror', e => pageErrors.push(String(e)));
  await page.goto(url, { waitUntil: 'networkidle' });
  await runAssertions(page, url, assert, tmp);
  assert(pageErrors.length === 0, 'pageErrors: ' + pageErrors.join('; '));
} finally {
  await browser.close(); child.kill('SIGTERM');
  fs.rmSync(tmp, { recursive: true, force: true });
  fs.rmSync(home, { recursive: true, force: true });
}
async function runAssertions(page, url, assert, dataDir) { /* 替换为该 Task 的具体断言 */ }
```

约定：
- 优先用 `page.route('**/api/...', route => route.fulfill({ json: ... }))` 造受控数据，测试不触达真实 CLI、不启动真 Agent；需要真实 DB 验证时只对 `~/.session-trail/index.sqlite` 复制到临时 `dataDir` 的副本操作，绝不把生产数据目录传给 `--data-dir`。
- 需要调前端纯函数时直接 `await page.evaluate(([a,b]) => fnName(a,b), [arg1,arg2])`（经典脚本顶层函数在 window 作用域可调）。
- 若修改了注入 `innerHTML` 的首帧内联脚本（本计划禁止），CSP sha256 测试必红；所以不会触发重算哈希的借口。

## Review Focus（跨批次最可能咬人的五类组合，均有归属测试）

1. **旧库迁移时混有“应用线程隐藏但原生可见 / 原生隐藏但应用线程可见”的单边隐藏对，且 native `session_id` 含 `:`**：统一列表两种候选合并后必须只出现 1 条且 `hidden` 取并集，点击恢复后两侧同时可见，key 往返解析不截断（→ Batch 1 Task 1.1 纯合并/键测试 + Task 1.2 HTTP 恢复测试）。
2. **本地排队插话提前落库占了一个很小的 DB `id`，很久以后才真正 drain；或多个插话同时排队后合并成一个模型回合**：未 drain 时主历史看不到；drain 后各插话按 FIFO 获得新 `timeline_seq` 并排在旧 assistant 之后、首个新 assistant 段之前（→ Batch 2 Task 2.1 Store 事务测试 + Task 2.2 manager 测试）。
3. **插话前最后一块是流式 `text`，插话后模型紧接着继续输出 `text`，随后 5s checkpoint 与重复消费回调同时发生**：前一段与后一段文字绝不跨段合并/漏字，重复消费回调不二次切段，A1/A2 内容各自精确完整（→ Batch 2 Task 2.1 原子幂等测试 + Task 2.2 `segment_gate` 并发/连续文本测试）。
4. **SSE 已到但 5s checkpoint 尚未落库时点 `selectThread`；用户切到别的标签页时后台线程收到新回复**：切回后同 `segment_message_id` 就地 patch 不双气泡；隐藏窗口不清未读，打开查看后才清未读（→ Batch 2 Task 2.3 渲染测试 + Batch 3 Task 3.1 未读测试）。
5. **撤销某目录信任后调用 `/api/chat/handoff` 且未显式传 `workdir`（workdir 在源 thread/session 里），或构造 `/trusted/root2` 试图命中 `/trusted/root` 前缀**：后端先从源记录解析真实 workdir 并做 `Path` 组件匹配，未信任在创建线程、写 `.session-trail` 和 spawn 之前 409 拒绝（→ Batch 3 Task 3.4 安全负面对照测试）。

---

## 执行与批次门禁

- **推荐执行方式：Native 按批次内联执行**（主会话按上述严格顺序逐 Task TDD/commit），理由：20 个任务共享 `conversations.rs`、`store.rs`、`manager.rs`、`Turn` 段状态与 `app.js` 大量内部函数，跨任务接口错误代价高；子 agent 并行反而极易在同文件冲突。若用户坚持 Subagent-driven，也必须按批次串行分派，每 Task 完成后做独立 review。
- **每 Task 最小闭环**：写测试 → 跑命令确认预期红 → 最小实现 → 定向测试绿 + `node --check`（涉 JS 时）+ i18n 对齐（涉文案时）→ 只 `git add` 本任务文件提交。**禁止 `git add -A`**（工作区存在用户的 `AGENTS.md`/`CLAUDE.md`/`KIMI.md` 等既有改动，永不纳入）。
- **每批次结束门禁**：除子计划各 Task 绿外，起隔离实例跑该批次新增前端 + 旧能力冒烟（发消息路径用假 ACP stub，不碰真 CLI）、保存亮色/暗色截图复核、向用户汇报结果与剩余风险；用户确认后才进入下一批次。
- **对外动作单独授权**：全程未经用户明确确认，不执行 `git push`、打 `desktop-v*` tag、创建 GitHub Release 或覆盖安装 deb。装机/发版另起一轮执行。

- [ ] **批次间总检查 Step 1：确认前一批已提交且无残留测试进程/临时目录**
  Run: `git status --short && git log --oneline -5`
  Expected: 只有本批待做文件或既有用户改动；无脚本遗留的临时 DB 目录。
- [ ] **批次间总检查 Step 2：全部批次结束后执行 Batch 4 Task 4.5 的最终全量验收与记忆回写**，并在 `DECISIONS.md` 把 2027-01-01 那条「目标决策已批准，代码待实施」追加一条「已实施落地」的事实记录（原决策记录 append-only 不改写）。
