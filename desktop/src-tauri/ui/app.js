"use strict";

const SOURCE_LABELS = Object.freeze({
  "kimi-code": "Kimi Code",
  codebuddy: "CodeBuddy",
  "minimax-code": "MiniMax Code",
  "mimo-code": "MiMo Code",
  zcode: "ZCode",
  "deepseek-harness": "DeepSeek Harness",
  pi: "Pi",
  opencode: "OpenCode",
  codex: "Codex",
  "claude-code": "Claude Code",
});
const t = (key, params) => window.I18N.t(key, params);

function tb(key) {
  const full = `backend.${key}`;
  const text = t(full);
  return text === full ? key : text;
}

const SOURCE_STATUS_KINDS = new Set(["ok", "unavailable", "experimental", "error", "incompatible"]);

// AionUI 式工具徽标：优先用各软件自己的 logo（内联 SVG，零外部资源）。
// openai / claude 路径来自 simple-icons（CC0）；zcode / kimi 等按其官方
// 图标形态定制（黑底圆角方块 + 粗白字母）；未收录的工具退回字母徽标。
const OPENAI_PATH = "M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z";
const CLAUDE_PATH = "m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z";

function svgGlyph(bg, path, scale) {
  const inner = path
    ? `<g transform="translate(4.56 4.56) scale(${scale ?? 0.62})" fill="#fff"><path d="${path}"/></g>`
    : "";
  return `<svg viewBox="0 0 24 24" aria-hidden="true"><rect width="24" height="24" rx="5.5" fill="${bg}"/>${inner}</svg>`;
}

function svgLetter(bg, letter, options = {}) {
  const shape = options.circle
    ? `<circle cx="12" cy="12" r="12" fill="${bg}"/>`
    : `<rect width="24" height="24" rx="5.5" fill="${bg}"/>`;
  const size = options.size ?? 12.5;
  const mono = options.mono ?? false;
  const family = mono ? "JetBrains Mono,Cascadia Mono,monospace" : "Noto Sans CJK SC,PingFang SC,sans-serif";
  const color = options.color ?? "#fff";
  const weight = options.weight ?? 700;
  return `<svg viewBox="0 0 24 24" aria-hidden="true">${shape}<text x="12" y="12.8" text-anchor="middle" dominant-baseline="central" font-family="${family}" font-size="${size}" font-weight="${weight}" fill="${color}">${letter}</text></svg>`;
}

const SOURCE_ICONS = Object.freeze({
  "kimi-code": svgLetter("#141414", "K", { circle: true }),
  zcode: svgLetter("#1c1c1e", "Z"),
  codex: svgGlyph("#0d0d0d", OPENAI_PATH),
  "claude-code": svgGlyph("#D97757", CLAUDE_PATH),
  "minimax-code": svgLetter("#2e7f74", "M"),
  "mimo-code": svgLetter("#ff6900", "MM", { size: 9 }),
  codebuddy: svgLetter("#3f6fa5", "CB", { size: 10 }),
  opencode: svgLetter("#294c40", "&gt;_", { mono: true, size: 8 }),
  pi: svgLetter("#6d8a4e", "P"),
  "deepseek-harness": svgLetter("#4d6bfe", "DS", { size: 10 }),
});

const SOURCE_MARKS = Object.freeze({
  "kimi-code": { mark: "K", tone: "tone-plum" },
  zcode: { mark: "Z", tone: "tone-rust" },
  "minimax-code": { mark: "M", tone: "tone-teal" },
  "mimo-code": { mark: "MM", tone: "tone-mimo" },
  codebuddy: { mark: "CB", tone: "tone-blue" },
  opencode: { mark: "OC", tone: "tone-forest" },
  codex: { mark: "CX", tone: "tone-slate" },
  "claude-code": { mark: "CC", tone: "tone-clay" },
  pi: { mark: "P", tone: "tone-moss" },
  "deepseek-harness": { mark: "DS", tone: "tone-ink" },
});

// 已落盘官方图标（static/logos/，经 /logos/<source> 白名单下发）：
// codebuddy/zcode 来自本机安装包，minimax/kimi/opencode 来自官网。
const FOLDER_SVG = '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M1.5 4.5a1 1 0 0 1 1-1h3.2l1.5 1.8h6.3a1 1 0 0 1 1 1v6.2a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1z"/></svg>';
// ---- 统一图标集（P0-7，借鉴 Kimi Code 的做法）----
// 24×24 描边式内联 SVG：颜色继承 currentColor（随主题/语义色自动变化），
// 尺寸与描边交给 CSS 变量控制。路径为手写几何，零依赖、不引 CDN、不引第三方图标库，
// 也不使用任何外部图标库的路径数据——只对齐「24×24 描边」这一风格约定。
const ICON_SVG_ATTRS = 'viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"';
const ICONS = Object.freeze({
  folder: '<path d="M3.5 8.2c0-1 .8-1.7 1.7-1.7h3.3l1.9 2.4h9.9c1 0 1.7.8 1.7 1.7v7.6c0 1-.8 1.7-1.7 1.7H5.2c-1 0-1.7-.8-1.7-1.7z"/>',
  "folder-open": '<path d="M3.5 8.2c0-1 .8-1.7 1.7-1.7h3.3l1.9 2.4h9.9c1 0 1.7.8 1.7 1.7v1.2H6.4c-.9 0-1.6.8-1.4 1.7l1.2 5.5c.2.8.9 1.3 1.7 1.3h10.9c.8 0 1.5-.6 1.7-1.4l1.2-5.4"/>',
  "folder-plus": '<path d="M3.5 8.2c0-1 .8-1.7 1.7-1.7h3.3l1.9 2.4h9.9c1 0 1.7.8 1.7 1.7v7.6c0 1-.8 1.7-1.7 1.7H5.2c-1 0-1.7-.8-1.7-1.7z"/><path d="M12 11.4v4.8M9.6 13.8h4.8"/>',
  inbox: '<path d="M4 13.2h4.1l1.4 2.3h5l1.4-2.3H20v4.6c0 1-.8 1.7-1.7 1.7H5.7c-1 0-1.7-.8-1.7-1.7z"/><path d="M6.6 6.4h10.8l2.6 6.8"/>',
  "git-branch": '<path d="M7 5.6v9"/><circle cx="7" cy="17.8" r="2.1"/><circle cx="7" cy="5.7" r="2.1"/><circle cx="17" cy="8.6" r="2.1"/><path d="M17 10.7c0 3.4-2.6 5.3-6 5.9"/>',
  file: '<path d="M7 3.8h6.1l4.4 4.4v11.9c0 .6-.4 1-1 1H7c-.6 0-1-.4-1-1V4.8c0-.6.4-1 1-1z"/><path d="M13 3.8v4.6h4.4"/>',
  pencil: '<path d="M4.2 19.8l4.3-1 9.9-9.9a2.1 2.1 0 0 0-3-3L5.5 15.8z"/><path d="M13.9 6.1l4 4"/>',
  tool: '<path d="M15.2 3.6a5 5 0 0 0-4.7 7.7l-6.5 6.5a1.8 1.8 0 0 0 2.5 2.5l6.5-6.5a5 5 0 0 0 6.4-6.4l-3 3-2.6-2.6z"/>',
  link: '<path d="M10.3 13.7a3.6 3.6 0 0 0 5.1 0l2.6-2.6a3.6 3.6 0 0 0-5.1-5.1l-1.2 1.2"/><path d="M13.7 10.3a3.6 3.6 0 0 0-5.1 0l-2.6 2.6a3.6 3.6 0 0 0 5.1 5.1l1.2-1.2"/>',
  "chevron-right": '<path d="M9.5 5.8 16 12l-6.5 6.2"/>',
  "chevron-down": '<path d="M5.8 9.5 12 16l6.2-6.5"/>',
  plus: '<path d="M12 5.5v13M5.5 12h13"/>',
  minus: '<path d="M5.5 12h13"/>',
  maximize: '<rect x="6" y="6" width="12" height="12" rx="1"/>',
  restore: '<rect x="4.5" y="8.5" width="11" height="11" rx="1"/><path d="M8 6.5V5.8A1.3 1.3 0 0 1 9.3 4.5h8.9A1.3 1.3 0 0 1 19.5 5.8v8.9a1.3 1.3 0 0 1-1.3 1.3h-1.2"/>',
  check: '<path d="M5 12.6 9.7 17.3 19 7.6"/>',
  x: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>',
  ellipsis: '<circle cx="6" cy="12" r="1.5" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.5" fill="currentColor" stroke="none"/><circle cx="18" cy="12" r="1.5" fill="currentColor" stroke="none"/>',
  archive: '<path d="M4 8.6h16v10c0 .9-.7 1.6-1.6 1.6H5.6c-.9 0-1.6-.7-1.6-1.6z"/><path d="M3.4 4.6h17.2v4H3.4z"/><path d="M10 12.6h4"/>',
  trash: '<path d="M4.8 7h14.4"/><path d="M9.6 7V4.9h4.8V7"/><path d="M6.8 7l.9 11.6c0 .8.7 1.4 1.5 1.4h5.6c.8 0 1.4-.6 1.5-1.4L17.2 7"/>',
  pin: '<path d="M9 4.6h6l-1 5.6 3.2 3.2H6.8L10 10.2z"/><path d="M12 13.4v6"/>',
  sliders: '<path d="M4 7.4h8.5M17.2 7.4H20M4 16.6h3.3M12 16.6h8"/><circle cx="15" cy="7.4" r="2.2"/><circle cx="9.7" cy="16.6" r="2.2"/>',
  refresh: '<path d="M19.4 12a7.4 7.4 0 1 1-2.2-5.2"/><path d="M19.8 4.6v4.2h-4.2"/>',
  sun: '<circle cx="12" cy="12" r="4.2"/><path d="M12 3.2v2M12 18.8v2M3.2 12h2M18.8 12h2M5.8 5.8l1.4 1.4M16.8 16.8l1.4 1.4M18.2 5.8l-1.4 1.4M7.2 16.8l-1.4 1.4"/>',
  moon: '<path d="M20 14.6A8.4 8.4 0 0 1 9.4 4a8.4 8.4 0 1 0 10.6 10.6z"/>',
  monitor: '<path d="M4 5.8h16v9.6H4z"/><path d="M9.2 19h5.6M12 15.4V19"/>',
  home: '<path d="M4 11.2 12 4.8l8 6.4"/><path d="M6.4 9.8v9.6h11.2V9.8"/>',
  "arrow-up": '<path d="M12 19.6V5.4M6.6 10.8 12 5.4l5.4 5.4"/>',
  "arrow-right": '<path d="M5 12h13M13 7l5 5-5 5"/>',
  terminal: '<path d="M4 6.4h16v11.2H4z"/><path d="M7.6 10.2 10 12.6l-2.4 2.4M12.6 15h4"/>',
  bot: '<path d="M5.4 9.4h13.2v8.2c0 .9-.7 1.6-1.6 1.6H7c-.9 0-1.6-.7-1.6-1.6z"/><path d="M12 5.4v4M9.4 13.2h.01M14.6 13.2h.01"/>',
  layers: '<path d="M12 3.6 20.4 8 12 12.4 3.6 8z"/><path d="M4.4 12.6 12 16.8l7.6-4.2"/>',
  dot: '<circle cx="12" cy="12" r="4.4" fill="currentColor" stroke="none"/>',
  circle: '<circle cx="12" cy="12" r="7.6"/>',
  "circle-half": '<circle cx="12" cy="12" r="7.6"/><path d="M12 4.4a7.6 7.6 0 0 1 0 15.2z" fill="currentColor" stroke="none"/>',
  search: '<circle cx="11" cy="11" r="6.4"/><path d="M15.8 15.8 20 20"/>',
  warning: '<path d="M12 4.2 21 19.4H3z"/><path d="M12 10v4.2M12 16.8h.01"/>',
  "list-todo": '<path d="M4 7.2h2.2M4 12h2.2M4 16.8h2.2M9.4 7.2H20M9.4 12H20M9.4 16.8H20"/>',
  "panel-right": '<path d="M4 5.2h16v13.6H4z"/><path d="M14.2 5.2v13.6"/>',
  "panel-left": '<path d="M4 5.2h16v13.6H4z"/><path d="M9.8 5.2v13.6"/>',
});

function iconSvg(name, extraClass = "") {
  const body = ICONS[name] || ICONS.file;
  const cls = extraClass ? ` icon-svg ${extraClass}` : " icon-svg";
  return `<svg class="${cls}" ${ICON_SVG_ATTRS} aria-hidden="true" focusable="false">${body}</svg>`;
}

// 图标内容是本文件内写死的路径常量（不是外部输入），因此 innerHTML 注入是安全的；
// 与 Markdown 渲染「先转义再渲染」的消毒约束不冲突。
function iconNode(name, extraClass = "") {
  const span = document.createElement("span");
  span.className = extraClass ? `icon ${extraClass}` : "icon";
  span.setAttribute("aria-hidden", "true");
  span.dataset.icon = name;
  span.innerHTML = iconSvg(name);
  return span;
}

// 带自有 class 的图标容器（替换原先用字符占位的 span）
function iconSpan(name, className = "") {
  const span = element("span", className);
  span.dataset.icon = name;
  span.append(iconNode(name));
  return span;
}

function setIcon(el, name) {
  if (!el) return;
  el.innerHTML = iconSvg(name);
  el.dataset.icon = name;
}

// 静态 HTML 里的 <span data-icon="..."> 统一在这里注入
function hydrateIcons(root = document) {
  root.querySelectorAll("[data-icon]").forEach((el) => setIcon(el, el.dataset.icon));
}

// 代码块动作：复制 / 折叠（事件委托——流式重绘会重建代码块 DOM，不能挂单点监听）
function bindCodeActions() {
  document.addEventListener("click", (event) => {
    const target = event.target;
    const button = target && target.closest ? target.closest(".code-action") : null;
    if (!button) return;
    const block = button.closest(".code-block");
    if (!block) return;
    const action = button.dataset.action;
    if (action === "copy") {
      const code = block.querySelector(".code-block-code");
      const text = code ? code.textContent : "";
      const done = () => showToast(t("chat.code_copied"));
      const failed = () => showToast(t("chat.code_copy_failed"));
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(done).catch(failed);
      } else {
        failed();
      }
    } else if (action === "fold") {
      const folded = block.classList.toggle("is-folded");
      button.textContent = folded ? t("chat.code_unfold") : t("chat.code_fold");
    }
  });
}

// 聊天正文里的路径链接：点击 → 后端按线程工作目录解析 → 系统默认程序打开
function bindPathLinks() {
  document.addEventListener("click", (event) => {
    const target = event.target;
    const link = target && target.closest ? target.closest("a.md-path") : null;
    if (!link) return;
    event.preventDefault();
    openPathReference(link.dataset.path || "", link);
  });
}

async function openPathReference(path, link) {
  const raw = String(path || "").trim();
  if (!raw) return;
  // 相对路径的基准由后端按线程工作目录解析（前端只给线程 id，不给基准目录）
  const holder = link.closest("[data-thread-id]");
  const threadId = (holder && holder.dataset.threadId) || chatState.activeThreadId || "";
  try {
    const result = await api("/api/fs/open", {
      method: "POST",
      body: JSON.stringify({ path: raw, thread_id: threadId }),
    });
    showToast(t("chat.path_opened", { path: result.path || raw }));
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("chat.path_open_failed"));
  }
}

const SOURCE_LOGOS = Object.freeze(new Set([
  "codebuddy", "zcode", "minimax-code", "kimi-code", "opencode",
]));

function makeToolMark(source) {
  if (SOURCE_LOGOS.has(source)) {
    const node = element("span", "tool-mark tool-mark-logo");
    node.title = sourceLabel(source);
    const img = document.createElement("img");
    img.src = `/logos/${encodeURIComponent(source)}`;
    img.alt = "";
    node.append(img);
    return node;
  }
  const icon = SOURCE_ICONS[source];
  if (icon) {
    const node = element("span", "tool-mark tool-mark-svg");
    node.title = sourceLabel(source);
    node.innerHTML = icon;
    return node;
  }
  const conf = SOURCE_MARKS[source] || {
    mark: (sourceLabel(source)[0] || "?").toUpperCase(),
    tone: "tone-slate",
  };
  const node = element("span", `tool-mark ${conf.tone}`, conf.mark);
  node.title = sourceLabel(source);
  return node;
}

function statusLabel(kind) {
  return SOURCE_STATUS_KINDS.has(kind) ? t(`srcstatus.${kind}`) : kind;
}
const state = {
  period: "week",
  source: "",
  workdir: "",
  query: "",
  group: "",
  collapse: false,
  sessions: [],
  statuses: [],
  groups: [],
  activeSession: null,
  workbench: { content_enabled: true, chat_enabled: true, session_actions: false, thread_actions: false, thread_meta: false, project_actions: false, memory_enabled: true },
  // 渲染保状态（阶段 1）：上次渲染的会话集指纹 + 展开中的工作段（重建后回放）
  // null = 尚未渲染过（空数组的指纹是 ""，不能用空串当哨兵，否则 0 会话永远跳过首帧渲染）
  renderedFingerprint: null,
  expandedSegments: new Set(),
};
let apiKey = "";
let requestSequence = 0;
let searchTimer = null;
let toastTimer = null;

function localDay(value) {
  const date = new Date(value);
  const pad = (number) => String(number).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function groupWorkSegments(sessions, gapMinutes = 45) {
  const sorted = [...sessions].sort(
    (left, right) => new Date(right.updated_at) - new Date(left.updated_at),
  );
  const groups = [];
  for (const session of sorted) {
    const timestamp = new Date(session.updated_at).getTime();
    const day = localDay(session.updated_at);
    const previous = groups.at(-1);
    const previousSession = previous?.sessions.at(-1);
    const previousTimestamp = previousSession
      ? new Date(previousSession.updated_at).getTime()
      : NaN;
    const gap = previousTimestamp - timestamp;
    if (
      previous &&
      previous.day === day &&
      previous.source === session.source &&
      previous.workdir === session.workdir_normalized &&
      Number.isFinite(timestamp) &&
      gap >= 0 &&
      gap <= gapMinutes * 60_000
    ) {
      previous.sessions.push(session);
    } else {
      groups.push({
        key: `${session.source}:${session.session_id}:${day}`,
        day,
        source: session.source,
        workdir: session.workdir_normalized,
        sessions: [session],
      });
    }
  }
  return groups;
}

function sourceLabel(source) {
  return SOURCE_LABELS[source] || source;
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

function formatTime(value) {
  return new Intl.DateTimeFormat(I18N.locale, {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(new Date(value));
}

function formatFullTime(value) {
  if (!value) return t("common.unknown");
  return new Intl.DateTimeFormat(I18N.locale, {
    year: "numeric",
    month: "long",
    day: "numeric",
    weekday: "short",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  }).format(new Date(value));
}

function dateHeading(day) {
  const today = localDay(new Date());
  const yesterdayDate = new Date();
  yesterdayDate.setDate(yesterdayDate.getDate() - 1);
  const yesterday = localDay(yesterdayDate);
  const date = new Date(`${day}T00:00:00`);
  const formatted = new Intl.DateTimeFormat(I18N.locale, {
    month: "long",
    day: "numeric",
  }).format(date);
  const weekday = new Intl.DateTimeFormat(I18N.locale, { weekday: "long" }).format(date);
  const prefix = day === today ? t("date.today") : day === yesterday ? t("date.yesterday") : formatted;
  return { title: prefix, subtitle: day === today || day === yesterday ? `${formatted} · ${weekday}` : weekday };
}

function sessionTitle(session) {
  return session.title || t("session.unnamed");
}

function appendStats(parent, session) {
  const stats = element("span", "change-stats");
  if (session.additions === null && session.deletions === null && session.files_changed === null) {
    stats.textContent = t("stats.unknown");
  } else {
    if (session.additions !== null) {
      stats.append(element("span", "additions", `+${session.additions} `));
    }
    if (session.deletions !== null) {
      stats.append(element("span", "deletions", `−${session.deletions} `));
    }
    if (session.files_changed !== null) {
      stats.append(document.createTextNode(t("stats.files", { n: session.files_changed })));
    }
  }
  parent.append(stats);
}

async function api(path, options = {}) {
  const response = await fetch(path, {
    ...options,
    headers: {
      "X-Session-Trail-Key": apiKey,
      ...(options.body ? { "Content-Type": "application/json" } : {}),
      ...options.headers,
    },
  });
  if (!response.ok) {
    const error = new Error(`HTTP ${response.status}`);
    error.status = response.status;
    try {
      error.payload = await response.json();
    } catch {
      error.payload = null;
    }
    // 错误码化（阶段 1）：有稳定错误码且词典有译文时替换 message——
    // 现有 tb(message) 调用点零改动即可显示本地化文案（查不到码时维持原文回退）
    const code = error.payload?.code;
    if (code) {
      const key = `errcode.${code}`;
      const translated = t(key);
      if (translated && translated !== key) error.payload.message = translated;
    }
    throw error;
  }
  return response.json();
}

function periodRange(period) {
  if (period === "all") return {};
  const start = new Date();
  start.setHours(0, 0, 0, 0);
  const end = new Date(start);
  end.setDate(end.getDate() + 1);
  if (period === "yesterday") {
    start.setDate(start.getDate() - 1);
    end.setDate(end.getDate() - 1);
  } else if (period === "week") {
    start.setDate(start.getDate() - 6);
  }
  return { since: start.toISOString(), until: end.toISOString() };
}

async function loadTimeline({ quiet = false } = {}) {
  const sequence = ++requestSequence;
  if (!quiet) {
    document.getElementById("loading").hidden = false;
    document.getElementById("empty").hidden = true;
  }
  const params = new URLSearchParams({ limit: "1000", ...periodRange(state.period) });
  if (state.source) params.set("source", state.source);
  if (state.workdir) params.set("workdir", state.workdir);
  if (state.query) params.set("query", state.query);
  if (state.group) params.set("group", state.group);
  try {
    const result = await api(`/api/conversations?${params}`);
    if (sequence !== requestSequence) return;
    const keys = ingestConversations(result.items || []);
    state.timelineTotal = result.total ?? keys.length;
    state.sessions = keys.map((key) => conversationToViewSession(getConversation(key)));
    document.getElementById("error-banner").hidden = true;
    // 指纹未变则跳过全量重建（30s 心跳多数是白重建，还会摧毁展开的工作段与打开中的菜单）
    const fingerprint = timelineFingerprint(state.sessions);
    if (state.renderedFingerprint !== null && fingerprint === state.renderedFingerprint) {
      // 数据未变：跳过重建，但恢复空态可见性（函数开头把 empty 藏了配合 loading）
      document.getElementById("empty").hidden = state.sessions.length !== 0;
      return;
    }
    state.renderedFingerprint = fingerprint;
    renderTimeline();
  } catch (error) {
    if (sequence !== requestSequence) return;
    showError(t("error.load_failed"));
  } finally {
    if (sequence === requestSequence) document.getElementById("loading").hidden = true;
  }
}

// ---- 技能统一管理（矩阵视图）----
let activeSkillId = null;


async function loadSkills() {
  const loading = document.getElementById("skills-loading");
  const table = document.getElementById("skills-table");
  if (!table) return;
  loading.hidden = false;
  let result;
  try {
    result = await api("/api/skills");
  } catch (error) {
    loading.hidden = true;
    table.replaceChildren(element("p", "skills-empty", t("skills.load_failed")));
    return;
  }
  loading.hidden = true;
  document.getElementById("skills-hub").textContent = `${t("skills.hub")}: ${result.hub}`;
  document.getElementById("skills-count").textContent = result.skills.length;
  table.replaceChildren();
  table.style.setProperty(
    "--skill-agent-cols",
    `repeat(${Math.max(result.agents.length, 1)}, minmax(72px, 1fr))`,
  );
  const header = element("div", "skills-row skills-head");
  header.append(element("span", "skills-cell skill-name", t("skills.skill")));
  for (const agent of result.agents) {
    const h = element("span", "skills-cell skill-agent", agent.label);
    h.title = agent.label;
    header.append(h);
  }
  header.append(element("span", "skills-cell skill-actions", ""));
  table.append(header);
  const refresh = (updated) => renderSkillsTable(updated.skills, result.agents);
  for (const skill of result.skills) table.append(buildSkillRow(skill, result.agents, refresh));
}

// 矩阵单行构建：loadSkills 首次渲染与 install/remove 成功后的局部刷新共用，
// refresh 为空时输出纯静态行（无安装/移除按钮）。
function syncSkillSelectionUI() {
  document.querySelectorAll("#skills-table [data-skill-id]").forEach((btn) => {
    const on = btn.dataset.skillId === activeSkillId;
    btn.classList.toggle("is-active", on);
    btn.setAttribute("aria-pressed", String(on));
  });
}

function buildSkillRow(skill, agents, refresh) {
  const row = element("div", "skills-row");
  const isActive = activeSkillId === skill.id;
  const nameCell = element("button", "skills-cell skill-name skill-expand" + (isActive ? " is-active" : ""));
  nameCell.type = "button";
  nameCell.title = skill.description || skill.id;
  nameCell.dataset.skillId = skill.id;
  nameCell.setAttribute("aria-pressed", String(isActive));
  nameCell.addEventListener("click", () => {
    activeSkillId = skill.id;
    syncSkillSelectionUI();
    openSkillPanel(skill);
  });
  nameCell.append(
    element("span", "skill-name-text", skill.name),
    skill.in_hub ? element("span", "skill-hub-tag", t("skills.in_hub")) : element("span", "skill-hub-tag is-loose", t("skills.no_hub")),
  );
  row.append(nameCell);
  for (const agent of agents) {
    const presence = skill.present[agent.source];
    const cell = element("span", `skills-cell skill-presence ${presence ? (presence.kind === "symlink" ? "is-symlink" : "is-entity") : "is-missing"}`);
    if (presence) {
      const pill = element("span", "skill-state-pill");
      pill.append(iconNode(presence.kind === "symlink" ? "link" : "check"));
      pill.append(element("span", "sr-only", presence.kind === "symlink" ? t("skills.symlink") : t("skills.entity")));
      cell.title = presence.kind === "symlink" ? t("skills.symlink") : t("skills.entity");
      cell.replaceChildren(pill);
    } else if (refresh) {
      const install = element("button", "chip-toggle skill-install-btn", t("skills.install"));
      install.type = "button";
      install.setAttribute("aria-label", `${t("skills.install")}: ${skill.name} (${agent.label})`);
      install.addEventListener("click", async (event) => {
        event.stopPropagation();
        if (!skill.hub_path) {
          showToast(t("skills.no_hub_path"));
          return;
        }
        install.disabled = true;
        try {
          const updated = await api("/api/skills/install", {
            method: "POST",
            body: JSON.stringify({ skill_path: skill.hub_path, agents: [agent.source] }),
          });
          showToast(t("skills.installed"));
          refresh(updated);
        } catch (err) {
          install.disabled = false;
          showToast(t("skills.failed"));
        }
      });
      cell.replaceChildren(install);
    }
    row.append(cell);
  }
  const actions = element("span", "skills-cell skill-actions");
  const linked = Object.entries(skill.present).filter(([, v]) => v.kind === "symlink").map(([k]) => k);
  if (linked.length && refresh) {
    const removeBtn = element("button", "text-button skill-remove", t("skills.remove_links"));
    removeBtn.type = "button";
    removeBtn.title = t("skills.remove_links_hint");
    removeBtn.addEventListener("click", async () => {
      removeBtn.disabled = true;
      try {
        const updated = await api("/api/skills/remove", {
          method: "POST",
          body: JSON.stringify({ skill_name: skill.id, agents: linked }),
        });
        showToast(t("skills.removed"));
        refresh(updated);
      } catch (err) {
        removeBtn.disabled = false;
        showToast(t("skills.failed"));
      }
    });
    actions.append(removeBtn);
  }
  row.append(actions);
  return row;
}

// 技能详情对话框：行内数据先填，正文异步拉（/api/skills/detail 为桌面版后端专属，
// 拉取失败时仅展示元信息与安装位置，双版本不破）
// 技能详情面板：行内数据先填，正文异步拉（/api/skills/detail 为桌面版后端专属，
// 拉取失败时仅展示元信息与安装位置，双版本不破）
function openSkillPanel(skill) {
  activeSkillId = skill.id;
  syncSkillSelectionUI();
  const content = document.getElementById("skill-detail-content");
  const empty = document.getElementById("skill-detail-empty");
  if (!content || !empty) return;
  empty.hidden = true;
  content.hidden = false;
  const title = document.getElementById("skill-detail-title");
  title.replaceChildren(
    element("span", "", skill.name || skill.id),
    skill.in_hub ? element("span", "skill-hub-tag", t("skills.in_hub")) : element("span", "skill-hub-tag is-loose", t("skills.no_hub")),
  );
  document.getElementById("skill-detail-desc").textContent = skill.description || "";
  const paths = document.getElementById("skill-detail-paths");
  paths.replaceChildren();
  const pathRow = (label, kind, path) => {
    const row = element("div", "skill-path-row");
    row.append(
      element("span", "skill-path-agent", label),
      element("span", "skill-path-kind", kind === "symlink" ? t("skills.symlink") : t("skills.entity")),
      element("code", "skill-path-value", path || ""),
    );
    return row;
  };
  if (skill.hub_path) paths.append(pathRow(t("skills.hub_label"), "entity", skill.hub_path));
  for (const [source, presence] of Object.entries(skill.present || {})) {
    paths.append(pathRow(sourceLabel(source), presence.kind, presence.path));
  }
  const body = document.getElementById("skill-detail-body");
  const status = document.getElementById("skill-detail-body-status");
  body.replaceChildren();
  status.hidden = false;
  status.textContent = t("messages.loading");
  api(`/api/skills/detail?id=${encodeURIComponent(skill.id)}`)
    .then((detail) => {
      body.innerHTML = markdownToHtml(detail.body || "");
      if (!detail.body) status.textContent = t("skills.body_empty");
      else status.hidden = true;
    })
    .catch(() => {
      status.textContent = t("skills.detail_unavailable");
    });
}

function renderSkillsTable(skills, agents) {
  document.getElementById("skills-count").textContent = skills.length;
  const table = document.getElementById("skills-table");
  table.style.setProperty(
    "--skill-agent-cols",
    `repeat(${Math.max(agents.length, 1)}, minmax(72px, 1fr))`,
  );
  const rows = skills.map((skill) => buildSkillRow(skill, agents, (updated) => renderSkillsTable(updated.skills, agents)));
  const head = table.querySelector(".skills-head");
  table.replaceChildren(...(head ? [head, ...rows] : rows));
}

async function fetchUpdateBadge() {
  const badge = document.getElementById("update-badge");
  if (!badge) return;
  let result;
  try {
    result = await api("/api/update/status");
    // 缓存超过一天（托盘没跑或检查失败）：自动强制刷新一次。
    if ((result.cache_age ?? 0) > 86_400 || (!result.has_update && !result.checked_at)) {
      result = await api("/api/update/check", { method: "POST" });
    }
  } catch (error) {
    return;
  }
  if (result.has_update && result.latest) {
    badge.replaceChildren(iconNode("arrow-up"), element("span", "", result.latest));
    badge.title = t("update.badge_hint", { current: result.current || "?" });
    badge.hidden = false;
  } else {
    badge.hidden = true;
  }
}

async function loadFilterOptions() {
  const result = await api("/api/sessions?limit=1000");
  const sourceSelect = document.getElementById("source-filter");
  const projectSelect = document.getElementById("project-filter");
  const currentProject = projectSelect.value;
  const sources = new Set(result.sessions.map((session) => session.source));
  for (const status of state.statuses) sources.add(status.source);
  sourceSelect.replaceChildren(new Option(t("filter.all_tools"), ""));
  for (const source of [...sources].sort()) {
    sourceSelect.add(new Option(sourceLabel(source), source));
  }
  sourceSelect.value = state.source;
  const projects = new Map();
  for (const session of result.sessions) {
    if (!projects.has(session.workdir_normalized)) {
      projects.set(session.workdir_normalized, session.workdir);
    }
  }
  projectSelect.replaceChildren(new Option(t("filter.all_projects"), ""));
  for (const [normalized, workdir] of [...projects].sort((left, right) => left[1].localeCompare(right[1]))) {
    const option = new Option(workdir, normalized);
    option.title = workdir;
    projectSelect.add(option);
  }
  projectSelect.value = currentProject;
}

// 分组过滤下拉 + state.groups（Python 版后端无此端点：失败时静默，页面保持原样）
async function loadGroups() {
  if (!document.getElementById("group-filter")) return;
  let result;
  try {
    result = await api("/api/sessions/groups");
  } catch (error) {
    return;
  }
  state.groups = result.groups || [];
  const select = document.getElementById("group-filter");
  select.replaceChildren(
    new Option(t("filter.all_groups"), ""),
    new Option(t("filter.ungrouped"), "none"),
  );
  for (const group of state.groups) {
    select.add(new Option(`${group.name} (${group.count})`, group.id));
  }
  select.value = state.group;
  if (select.value !== state.group) state.group = "";
}

// 侧栏「已隐藏会话」：列出隐藏集并支持一键恢复（session_actions 能力；跨时间范围全量列出）
async function loadHiddenSessions() {
  const panel = document.getElementById("hidden-panel"); if (!panel) return;
  let result; try { result = await api("/api/conversations?hidden=true&limit=1000"); } catch (error) { return; }
  const items = result.items || []; ingestConversations(items);
  document.getElementById("hidden-count").textContent = items.length ? String(items.length) : "";
  document.getElementById("hidden-empty").hidden = items.length !== 0;
  const list = document.getElementById("hidden-list"); list.replaceChildren();
  for (const item of items) {
    const row = element("div", "hidden-row"), main = element("button", "hidden-main");
    main.type = "button"; main.title = item.workdir || "";
    main.append(element("span", "hidden-title", item.title || t("session.unnamed")), element("span", "hidden-meta", `${sourceLabel(item.source)} · ${formatTime(item.updated_at)}`));
    main.addEventListener("click", () => openConversationItem(item).catch(() => {}));
    const restore = element("button", "text-button hidden-restore", t("hidden.restore")); restore.type = "button";
    restore.addEventListener("click", async () => { restore.disabled = true; try { await setConversationHiddenByKey(item.key, false); await Promise.all([loadTimeline({ quiet: true }), loadHiddenSessions()]); } catch (error) { restore.disabled = false; } });
    row.append(main, restore); list.append(row);
  }
}

async function loadStatus() {
  const status = await api("/api/status");
  state.statuses = status.sources;
  state.workbench = {
    content_enabled: Boolean(status.content_enabled),
    chat_enabled: Boolean(status.chat_enabled),
    session_actions: Boolean(status.session_actions),
    thread_actions: Boolean(status.thread_actions),
    // P1-3：线程置顶/emoji 是 Rust 版专属端点，Python 版无此能力 → 前端按开关降级
    thread_meta: Boolean(status.thread_meta),
    project_actions: Boolean(status.project_actions),
    memory_enabled: status.memory_enabled !== false,
  };
  projectState.enabled = Boolean(state.workbench.project_actions && state.workbench.chat_enabled);
  projectState.memoryEnabled = state.workbench.memory_enabled;
  applyProjectSidebarLabels();
  loadGroups();
  loadHiddenSessions().catch(() => {});
  loadArchivedThreads().catch(() => {});
  const versionBadge = document.getElementById("brand-version");
  if (versionBadge && status.version) {
    versionBadge.textContent = `v${status.version}`;
    versionBadge.hidden = false;
  }
  fetchUpdateBadge();
  document.getElementById("last-scan").textContent = status.last_scanned_at
    ? t("status.scanned_at", { time: formatTime(status.last_scanned_at) })
    : t("status.not_scanned");
  const available = status.sources.filter((source) => source.kind === "ok").length;
  document.getElementById("source-summary").textContent = t("sources.available", { n: available });
  const list = document.getElementById("source-list");
  list.replaceChildren();
  for (const source of status.sources) {
    const row = element("div", "source-status");
    row.append(
      element("span", "", sourceLabel(source.source)),
      element("span", "source-state", statusLabel(source.kind)),
    );
    if (source.error_count) {
      row.append(element("span", "source-error", t("sources.skipped", { n: source.error_count })));
    }
    list.append(row);
  }
}

function makeSourceBadge(source) {
  const badge = element("span", "source-badge", sourceLabel(source));
  badge.dataset.source = source;
  return badge;
}

function sessionGroupOf(session) {
  return state.groups.find((group) => group.id === session.group_id) || null;
}

function makeSessionButton(session, child = false) {
  const button = element("button", "session-main");
  button.type = "button";
  button.dataset.sessionId = session.session_id;
  button.setAttribute("aria-label", t("card.aria_view", { source: sourceLabel(session.source), workdir: session.workdir }));
  const meta = element("span", "session-meta");
  if (child) {
    meta.append(element("span", "child-time", formatTime(session.updated_at)));
  } else {
    meta.append(makeSourceBadge(session.source));
  }
  const group = sessionGroupOf(session);
  if (group) meta.append(element("span", "group-badge", group.name));
  if (session.source_missing) meta.append(element("span", "missing-badge", t("badge.missing")));
  button.append(
    meta,
    element("span", "session-title", sessionTitle(session)),
    element("span", "session-path", session.workdir),
  );
  const footer = element("span", "session-footer");
  appendStats(footer, session);
  if (!child) footer.append(element("span", "open-hint", t("card.open_hint")));
  button.append(footer);
  button.addEventListener("click", () => { if (session.conversation_key) openConversationItem(session.conversation_key).catch(() => {}); else showDetails(session); });
  return button;
}

// 卡片动作菜单（⋯）：重命名 / 移动到分组 / 隐藏。仅 session_actions 能力开启时渲染
// （Rust 后端专属能力；Python 版无此端点，前端自动退化为无动作按钮）
function attachSessionActions(container, session) {
  if (session.conversation_key) {
    const item = getConversation(session.conversation_key);
    if (item) container.append(makeRowMenuButton(() => conversationMenuEntries(item), t("session.actions")));
    return;
  }
  if (!state.workbench.session_actions) return;
  const more = element("button", "session-more");
  more.type = "button";
  more.replaceChildren(iconNode("ellipsis"));
  more.title = t("session.actions");
  more.setAttribute("aria-label", t("session.actions"));
  more.setAttribute("aria-haspopup", "menu");
  more.setAttribute("aria-expanded", "false");
  more.addEventListener("click", (event) => {
    event.stopPropagation();
    const menu = container.querySelector(".session-action-menu");
    if (!menu) return;
    const wasHidden = menu.hidden;
    for (const other of document.querySelectorAll(".session-action-menu")) other.hidden = true;
    menu.hidden = !wasHidden;
    more.setAttribute("aria-expanded", String(!menu.hidden));
  });
  const menu = element("div", "session-action-menu");
  menu.setAttribute("role", "menu");
  menu.hidden = true;
  const item = (label, handler) => {
    const button = element("button", "session-action-item", label);
    button.type = "button";
    button.addEventListener("click", (event) => {
      event.stopPropagation();
      menu.hidden = true;
      handler();
    });
    menu.append(button);
  };
  item(t("session.rename"), () => openSessionRename(session));
  item(t("session.group_move"), () => openSessionGroupDialog(session));
  item(t("session.hide"), () => hideSession(session));
  container.append(more, menu);
}

// 归档 = 软隐藏（chat_threads.hidden=1）：从线程列表消失，可在侧栏「已归档」分组找回
async function archiveThread(thread) {
  try {
    await api("/api/chat/threads/hide", {
      method: "POST",
      body: JSON.stringify({ thread_id: thread.id, hidden: true }),
    });
    showToast(t("toast.thread_archived"));
    if (chatState.activeThreadId === thread.id) setChatMode("start");
    await Promise.all([loadChatThreads(), loadArchivedThreads()]);
  } catch (error) {
    showToast(t("toast.thread_archive_failed"));
  }
}

async function deleteThread(thread) {
  if (!(await confirmDialog(t("chat.thread_delete_confirm", { title: thread.title || t("chat.title") })))) return;
  try {
    await api("/api/chat/threads/delete", {
      method: "POST",
      body: JSON.stringify({ thread_id: thread.id }),
    });
    showToast(t("toast.thread_deleted"));
    if (chatState.activeThreadId === thread.id) setChatMode("start");
    await Promise.all([loadChatThreads(), loadArchivedThreads()]);
  } catch (error) {
    showToast(t("toast.thread_delete_failed"));
  }
}

// 侧栏底部统一「已归档与已移除」面板：项目归档 / 已移除项目 / 归档对话三个分区合一，不再并排多个近似折叠条
let archivedThreadsCount = 0;

function syncRecoveryPanelVisibility() {
  const panel = document.getElementById("recovery-panel");
  if (!panel) return;
  const pCount = projectState.projects.filter((p) => p.archived).length;
  const hCount = (projectState.hiddenProjects || []).length;
  const tCount = state.workbench.thread_actions ? archivedThreadsCount : 0;
  const total = pCount + hCount + tCount;
  panel.hidden = total === 0;
  document.getElementById("recovery-count").textContent = total ? String(total) : "";
  document.getElementById("recovery-sec-projects").hidden = pCount === 0;
  document.getElementById("recovery-sec-hidden").hidden = hCount === 0;
  document.getElementById("recovery-sec-threads").hidden = tCount === 0 || !state.workbench.thread_actions;
}

// 已归档对话分区：列出归档线程并支持取消归档（thread_actions 能力）
async function loadArchivedThreads() {
  const panel = document.getElementById("recovery-panel");
  if (!panel) return;
  if (!state.workbench.thread_actions) {
    archivedThreadsCount = 0;
    syncRecoveryPanelVisibility();
    return;
  }
  let result = { threads: [] };
  try {
    result = await api("/api/chat/threads?hidden=true");
  } catch (error) {
    return;
  }
  const threads = result.threads || [];
  archivedThreadsCount = threads.length;
  const list = document.getElementById("thread-archive-list");
  list.replaceChildren();
  for (const thread of threads) {
    const row = element("div", "hidden-row");
    const main = element("button", "hidden-main");
    main.type = "button";
    main.title = thread.workdir || "";
    main.append(
      element("span", "hidden-title", thread.title || t("chat.title")),
      element("span", "hidden-meta", `${sourceLabel(thread.source)} · ${formatTime(thread.updated_at)}`),
    );
    main.addEventListener("click", () => selectThread(thread.id).catch(() => {}));
    const restore = element("button", "text-button hidden-restore", t("chat.thread_unarchive"));
    restore.type = "button";
    restore.addEventListener("click", async () => {
      restore.disabled = true;
      try {
        await api("/api/chat/threads/hide", {
          method: "POST",
          body: JSON.stringify({ thread_id: thread.id, hidden: false }),
        });
        showToast(t("toast.thread_unarchived"));
        await Promise.all([loadChatThreads(), loadArchivedThreads()]);
      } catch (error) {
        restore.disabled = false;
        showToast(t("toast.thread_unarchive_failed"));
      }
    });
    row.append(main, restore);
    list.append(row);
  }
  syncRecoveryPanelVisibility();
}

async function hideSession(session) {
  if (!(await confirmDialog(t("session.hide_confirm", { title: sessionTitle(session) })))) return;
  try {
    await api("/api/sessions/hide", {
      method: "POST",
      body: JSON.stringify({ source: session.source, session_id: session.session_id, hidden: true }),
    });
    showToast(t("toast.session_hidden"));
    state.sessions = state.sessions.filter(
      (item) => !(item.source === session.source && item.session_id === session.session_id),
    );
    renderTimeline();
    loadFilterOptions().catch(() => {});
    loadGroups();
    loadHiddenSessions().catch(() => {});
  } catch (error) {
    showToast(t("toast.session_hide_failed"));
  }
}

// ---- 会话重命名 / 分组（session_actions 能力）----

function updateSessionInState(updated) {
  const index = state.sessions.findIndex(
    (item) => item.source === updated.source && item.session_id === updated.session_id,
  );
  if (index >= 0) state.sessions[index] = updated;
  if (
    state.activeSession &&
    state.activeSession.source === updated.source &&
    state.activeSession.session_id === updated.session_id
  ) {
    state.activeSession = updated;
  }
}

function openSessionRename(session) {
  state.activeSession = session;
  const input = document.getElementById("session-rename-input");
  input.value = sessionTitle(session);
  document.getElementById("session-rename-dialog").showModal();
  input.focus();
  input.select();
}

async function applySessionRename() {
  const session = state.activeSession;
  const input = document.getElementById("session-rename-input");
  const title = input.value.trim();
  if (!session || !title) return;
  try {
    const result = await api("/api/sessions/rename", {
      method: "POST",
      body: JSON.stringify({ source: session.source, session_id: session.session_id, title }),
    });
    if (result.session) updateSessionInState(result.session);
    // 详情对话框开着时同步标题；没开则只刷时间线
    if (document.getElementById("session-dialog").open) {
      document.getElementById("detail-title").textContent = sessionTitle(state.activeSession);
    }
    document.getElementById("session-rename-dialog").close();
    renderTimeline();
    showToast(t("toast.session_renamed"));
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("toast.session_rename_failed"));
  }
}

function openSessionGroupDialog(session) {
  state.activeSession = session;
  renderSessionGroupList();
  document.getElementById("session-group-new-name").value = "";
  document.getElementById("session-group-dialog").showModal();
}

function renderSessionGroupList() {
  const session = state.activeSession;
  const list = document.getElementById("session-group-list");
  list.replaceChildren();
  const rowFor = (value, label, checked) => {
    const row = element("label", "session-group-row");
    const radio = document.createElement("input");
    radio.type = "radio";
    radio.name = "session-group-choice";
    radio.value = value;
    radio.checked = checked;
    const name = element("span", "session-group-name", label);
    row.append(radio, name);
    return { row, name };
  };
  const current = session?.group_id || "";
  list.append(rowFor("", t("session.group_none"), current === "").row);
  for (const group of state.groups) {
    const entry = rowFor(group.id, `${group.name} (${group.count})`, current === group.id);
    const renameButton = element("button", "text-button session-group-manage", t("session.group_rename"));
    renameButton.type = "button";
    renameButton.addEventListener("click", (event) => {
      event.preventDefault();
      renameGroupInline(entry.name, group);
    });
    const deleteButton = element("button", "text-button session-group-manage is-danger", t("session.group_delete"));
    deleteButton.type = "button";
    deleteButton.addEventListener("click", async (event) => {
      event.preventDefault();
      if (!(await confirmDialog(t("session.group_delete_confirm", { name: group.name })))) return;
      try {
        await api("/api/sessions/groups/delete", {
          method: "POST",
          body: JSON.stringify({ group_id: group.id }),
        });
        if (state.group === group.id) state.group = "";
        await loadGroups();
        renderSessionGroupList();
        renderTimeline();
        loadFilterOptions().catch(() => {});
        showToast(t("toast.group_deleted"));
      } catch (error) {
        showToast(t("toast.group_delete_failed"));
      }
    });
    entry.row.append(renameButton, deleteButton);
    list.append(entry.row);
  }
}

function renameGroupInline(nameSpan, group) {
  const input = document.createElement("input");
  input.type = "text";
  input.maxLength = 60;
  input.value = group.name;
  input.className = "session-group-rename-input";
  nameSpan.replaceChildren(input);
  input.focus();
  input.select();
  const commit = async () => {
    const name = input.value.trim();
    if (!name || name === group.name) {
      renderSessionGroupList();
      return;
    }
    try {
      await api("/api/sessions/groups/rename", {
        method: "POST",
        body: JSON.stringify({ group_id: group.id, name }),
      });
      await loadGroups();
      renderSessionGroupList();
      renderTimeline();
      showToast(t("toast.group_renamed"));
    } catch (error) {
      showToast(error.payload?.message ? tb(error.payload.message) : t("toast.group_rename_failed"));
      renderSessionGroupList();
    }
  };
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      commit();
    } else if (event.key === "Escape") {
      renderSessionGroupList();
    }
  });
  input.addEventListener("blur", commit);
}

async function createGroupAndAssign() {
  const session = state.activeSession;
  const input = document.getElementById("session-group-new-name");
  const name = input.value.trim();
  if (!session || !name) return;
  try {
    const created = await api("/api/sessions/groups/create", {
      method: "POST",
      body: JSON.stringify({ name }),
    });
    input.value = "";
    await loadGroups();
    renderSessionGroupList();
    const radio = document.querySelector(
      `#session-group-list input[value="${CSS.escape(created.group.id)}"]`,
    );
    if (radio) radio.checked = true;
    showToast(t("toast.group_created"));
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("toast.group_create_failed"));
  }
}

async function applySessionGroup() {
  const session = state.activeSession;
  if (!session) return;
  const radio = document.querySelector(
    '#session-group-list input[name="session-group-choice"]:checked',
  );
  if (!radio) return;
  const groupId = radio.value || null;
  try {
    const result = await api("/api/sessions/assign-group", {
      method: "POST",
      body: JSON.stringify({ source: session.source, session_id: session.session_id, group_id: groupId }),
    });
    if (result.session) updateSessionInState(result.session);
    document.getElementById("session-group-dialog").close();
    renderTimeline();
    loadGroups();
    showToast(t("toast.session_grouped"));
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("toast.session_group_failed"));
  }
}

// 渲染指纹：只取影响时间线呈现的字段。任何一条会话的标题/分组/时间/集合变化都会改变指纹。
function timelineFingerprint(sessions) {
  return sessions
    .map((s) => `${s.conversation_key || s.session_id}:${s.updated_at}:${s.title ?? ""}:${s.group_id ?? ""}`)
    .join("|");
}

function makeSegment(group) {
  const latest = group.sessions[0];
  const entry = element("article", "session-entry");
  entry.dataset.source = group.source;
  entry.dataset.sessionId = latest.session_id;
  const time = element("time", "time-rail", formatTime(latest.updated_at));
  time.dateTime = latest.updated_at;
  const card = element("div", "session-card");
  entry.append(time, card);
  if (group.sessions.length === 1) {
    card.append(makeSessionButton(latest));
    attachSessionActions(card, latest);
    return entry;
  }
  const toggle = element("button", "session-main segment-toggle");
  toggle.type = "button";
  toggle.setAttribute("aria-expanded", "false");
  const meta = element("span", "session-meta");
  meta.append(makeSourceBadge(group.source), element("span", "segment-badge", t("segment.badge", { n: group.sessions.length })));
  const footer = element("span", "session-footer");
  footer.append(
    element("span", "", `${formatTime(group.sessions.at(-1).updated_at)} — ${formatTime(latest.updated_at)}`),
    element("span", "open-hint", t("segment.expand")),
  );
  toggle.append(
    meta,
    element("span", "session-title", sessionTitle(latest)),
    element("span", "session-path", latest.workdir),
    footer,
  );
  const children = element("div", "segment-children");
  children.hidden = true;
  for (const session of group.sessions) {
    const wrap = element("div", "session-child-wrap");
    wrap.append(makeSessionButton(session, true));
    attachSessionActions(wrap, session);
    children.append(wrap);
  }
  const segmentKey = `${group.source}:${latest.session_id}`;
  if (state.expandedSegments.has(segmentKey)) {
    children.hidden = false;
    toggle.setAttribute("aria-expanded", "true");
  }
  toggle.addEventListener("click", () => {
    children.hidden = !children.hidden;
    if (children.hidden) state.expandedSegments.delete(segmentKey);
    else state.expandedSegments.add(segmentKey);
    toggle.setAttribute("aria-expanded", String(!children.hidden));
  });
  card.append(toggle, children);
  return entry;
}


// 首次运行引导（阶段 3）：0 会话 + 「全部」时间段时展示各 Agent 检测状态与隐私说明
function renderOnboarding() {
  const nodes = [
    element("span", "empty-mark", "∅"),
    element("h3", "", t("empty.title")),
    element("p", "", t("empty.text")),
    element("p", "onboard-heading", t("onboarding.heading")),
  ];
  const list = element("ul", "onboard-sources");
  for (const status of state.statuses) {
    const kind = status.kind || "unavailable";
    const detected = kind === "ok" || kind === "experimental";
    const dot = element(
      "span",
      `onboard-dot ${detected ? "is-ok" : kind === "error" ? "is-error" : "is-missing"}`,
    );
    dot.replaceChildren(iconNode(detected ? "dot" : kind === "error" ? "warning" : "minus"));
    const item = element("li", "onboard-source");
    item.append(
      dot,
      element("span", "onboard-name", sourceLabel(status.source)),
      element("span", "onboard-state", t(`onboarding.${detected ? "found" : kind === "error" ? "error" : kind === "incompatible" ? "incompatible" : "missing"}`)),
    );
    list.append(item);
  }
  nodes.push(list);
  nodes.push(element("p", "onboard-note", t("onboarding.privacy")));
  nodes.push(element("p", "onboard-note", t("filter.note")));
  return nodes;
}

function renderTimeline() {
  const timeline = document.getElementById("timeline");
  timeline.replaceChildren();
  const groups = state.collapse
    ? groupWorkSegments(state.sessions)
    : state.sessions.map((session) => ({ day: localDay(session.updated_at), sessions: [session], source: session.source }));
  document.getElementById("result-count").textContent = state.timelineTotal ?? state.sessions.length;
  const emptyPanel = document.getElementById("empty");
  emptyPanel.hidden = state.sessions.length !== 0;
  // 首次运行引导：全部时间段也扫不到任何会话时，给出支持的 Agent 清单与隐私说明
  if (state.sessions.length === 0) {
    emptyPanel.replaceChildren(...renderOnboarding());
  }
  const days = new Map();
  for (const group of groups) {
    if (!days.has(group.day)) days.set(group.day, []);
    days.get(group.day).push(group);
  }
  for (const [day, dayGroups] of days) {
    const block = element("section", "date-block");
    const heading = element("header", "date-heading");
    const text = dateHeading(day);
    const time = element("time", "", text.title);
    time.dateTime = day;
    heading.append(time, element("span", "", text.subtitle));
    const items = element("div", "date-items");
    for (const group of dayGroups) items.append(makeSegment(group));
    block.append(heading, items);
    timeline.append(block);
  }
}

function showDetails(session, options = {}) {
  state.activeSession = session;
  session.__autoLoadMessages = Boolean(options.autoLoadMessages) || Boolean(session.__autoLoadMessages);
  const dialog = document.getElementById("session-dialog");
  const detailRename = document.getElementById("detail-rename");
  if (detailRename) detailRename.hidden = !state.workbench.session_actions;
  document.getElementById("detail-source").replaceChildren(makeSourceBadge(session.source));
  document.getElementById("detail-title").textContent = sessionTitle(session);
  document.getElementById("detail-workdir").textContent = session.workdir;
  document.getElementById("detail-id").textContent = session.session_id;
  document.getElementById("detail-created").textContent = formatFullTime(session.created_at);
  document.getElementById("detail-updated").textContent = formatFullTime(session.updated_at);
  const stats = document.getElementById("detail-stats");
  stats.replaceChildren();
  appendStats(stats, session);
  document.getElementById("detail-locator").textContent = session.source_locator || t("common.unknown");
  const warning = document.getElementById("detail-warning");
  warning.hidden = !session.source_missing;
  warning.textContent = session.source_missing ? t("resume.warning_missing") : "";
  const resume = document.getElementById("resume-button");
  const supported = session.resume_kind === "cli";
  resume.hidden = !supported;
  resume.disabled = !supported || session.source_missing || !session.workdir_exists || session.cli_available === false;
  const reason = document.getElementById("resume-reason");
  if (!supported) {
    reason.textContent = t("resume.reason_view_only");
  } else if (session.source_missing) {
    reason.textContent = t("resume.reason_missing");
  } else if (!session.workdir_exists) {
    reason.textContent = t("resume.reason_noworkdir");
  } else if (session.cli_available === false) {
    reason.textContent = t("resume.reason_no_cli");
  } else {
    reason.textContent = t("resume.reason_ok");
  }
  const handoff = document.getElementById("handoff-button");
  if (handoff) {
    handoff.hidden = !state.workbench.chat_enabled;
    handoff.onclick = () => openHandoffDialog(
      [{ source: session.source, session_id: session.session_id, title: session.title || "", updated_at: session.updated_at || "" }],
      session.workdir,
    );
  }
  resetDetailMessages(session);
  dialog.showModal();
  if (session.__autoLoadMessages) loadSessionMessages(session);
}

function setHandoffMode(mode) {
  const brief = document.getElementById("handoff-mode-brief");
  // 多来源时简报模式不可用（构建器是单会话的），防御性回落到视图
  if (mode === "brief" && brief && brief.disabled) mode = "view";
  chatState.handoffMode = mode;
  if (brief) brief.classList.toggle("is-active", mode === "brief");
  const view = document.getElementById("handoff-mode-view");
  if (view) view.classList.toggle("is-active", mode === "view");
  const desc = document.getElementById("handoff-desc");
  if (desc) desc.textContent = mode === "view" ? t("overlay.desc") : t("handoff.desc");
  const polish = document.querySelector(".handoff-polish");
  if (polish) polish.hidden = mode === "view";
  const hint = document.getElementById("handoff-multi-hint");
  if (hint) hint.hidden = !brief?.disabled;
}

function openHandoffDialog(sessions, workdir) {
  // sessions：选中的会话行（可跨来源，新→旧）。单来源时保留 sourceSession 供简报模式用。
  const list = Array.isArray(sessions) ? sessions : [];
  const first = list[0] || null;
  const multi = new Set(list.map((item) => item.source)).size > 1;
  chatState.handoffSource = {
    sessions: list,
    workdir: workdir || "",
    sourceSession: first && !multi ? `${first.source}:${first.session_id}` : null,
  };
  const brief = document.getElementById("handoff-mode-brief");
  if (brief) brief.disabled = multi; // 先置状态，setHandoffMode 依据它决定多来源提示
  setHandoffMode(multi ? "view" : "brief");
  const pills = document.getElementById("handoff-agents");
  pills.replaceChildren();
  const available = chatState.agents.filter((agent) => agent.available);
  if (!available.length) {
    pills.append(element("span", "pill-empty", t("chat.no_agent")));
  }
  for (const agent of available) {
    const pill = element("button", "agent-pill");
    pill.type = "button";
    pill.dataset.source = agent.source;
    pill.append(makeToolMark(agent.source), element("span", "", sourceLabel(agent.source)));
    pill.addEventListener("click", () => {
      for (const item of pills.querySelectorAll(".agent-pill")) {
        item.classList.toggle("is-active", item.dataset.source === agent.source);
      }
    });
    if (pill === pills.querySelector(".agent-pill")) pill.classList.add("is-active");
    pills.append(pill);
  }
  document.getElementById("handoff-dialog").showModal();
}

// 选中来源 → overlay 层：每来源先取最近会话保证都有代表，再轮转补较新会话（≤8 层，服务端上限）
function buildOverlayLayers(sessions) {
  const bySource = new Map();
  for (const item of sessions || []) {
    if (!bySource.has(item.source)) bySource.set(item.source, []);
    bySource.get(item.source).push(item);
  }
  const layers = [];
  let added = true;
  while (layers.length < 8 && added) {
    added = false;
    for (const list of bySource.values()) {
      const item = list.shift();
      if (!item) continue;
      layers.push({
        kind: "session",
        source: item.source,
        session_id: item.session_id,
        title: item.title || "",
        as_of: item.updated_at || "",
      });
      added = true;
      if (layers.length >= 8) break;
    }
  }
  return layers;
}

async function createHandoff() {
  const info = chatState.handoffSource;
  if (!info) return;
  const selected = document.querySelector("#handoff-agents .agent-pill.is-active");
  const target = selected ? selected.dataset.source : (chatState.agents.find((a) => a.available) || {}).source;
  if (!target) {
    showToast(t("chat.no_agent"));
    return;
  }
  const button = document.getElementById("handoff-create");
  button.disabled = true;
  try {
    const isView = chatState.handoffMode === "view";
    const layers = isView && info.sessions?.length ? buildOverlayLayers(info.sessions) : null;
    const result = await api(isView ? "/api/chat/overlay" : "/api/chat/handoff", {
      method: "POST",
      body: JSON.stringify(isView ? {
        target_source: target,
        workdir: info.workdir || null,
        ...(layers?.length ? { layers } : {}),
      } : {
        source_session: info.sourceSession,
        target_source: target,
        workdir: info.workdir || null,
        polish: document.getElementById("handoff-polish").checked,
      }),
    });
    document.getElementById("handoff-dialog").close();
    await adoptStartedThreadResult(result, isView ? "overlay.created" : "handoff.created");
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("handoff.failed"));
  } finally {
    button.disabled = false;
  }
}

async function adoptStartedThreadResult(result, toastKey) {
  showToast(t(toastKey));
  if (result.project_created) showToast(t("handoff.project_created"));
  if (result.stats?.warning) showToast(result.stats.warning);
  if (document.getElementById("view-chat").hidden) switchView("chat");
  await Promise.all([loadChatThreads(), projectState.enabled ? loadProjects() : Promise.resolve()]);
  if (result.task_id) {
    chatState.streams[result.thread.id] = { taskId: result.task_id, abort: null, cancelTimer: null, text: "", thinking: "", blocks: [] };
    syncComposerState();
  }
  await selectThread(result.thread.id);
  if (result.task_id) {
    consumeTaskStream(result.thread.id).catch(() => {});
  }
}

// ---- Markdown 迷你渲染器：先整体转义，再生成受控标签；正文不经过 innerHTML 原样注入 ----

function escapeHtml(text) {
  return String(text)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

// ---- 聊天正文里的文件路径 → 可点击链接 ----
// 识别规则保守（宁可漏判，也别把普通词/产品名误判成链接）：
//   · 绝对路径（/…）、家目录（~/…）、Windows 盘符（C:\…、C:/…）
//   · 显式相对（./…、../…）
//   · 相对且带扩展名（src/main.rs、docs/report.md）
//   · 裸文件名带行号（app.js:5111）
// 不认：URL（含 ://）、双斜杠开头的协议相对地址、行内代码与围栏代码块、
//      无扩展名的英文词（and/or）、纯产品名（Node.js）、带空格的路径（切词会切坏）。

// 候选 token：不含空白与分隔符的一串字符
const PATH_TOKEN_RE = /[^\s"'\x60<>|,;()[\]{}，。；：！？、）】》」』…]+/g;
// 句尾标点不算路径的一部分
const PATH_TAIL_PUNCT = ".,;:!?)]}'\"\x60，。；：！？）】》」』…";

function trimPathTail(raw) {
  let end = raw.length;
  while (end > 0 && PATH_TAIL_PUNCT.includes(raw[end - 1])) end -= 1;
  return { token: raw.slice(0, end), tail: raw.slice(end) };
}

// 候选词是不是「文件路径」；是则给出要打开的路径与展示文本。
function classifyPathToken(token) {
  if (!token) return null;
  // 行号后缀（app.js:5111）单独拆开：链接只指向文件，行号照常显示在后面
  let text = token;
  let suffix = "";
  const line = /^(.*):([0-9]+)$/.exec(token);
  if (line) {
    text = line[1];
    suffix = ":" + line[2];
  }
  // URL 一律不认（含协议相对地址）
  if (text.includes("://") || text.startsWith("//")) return null;
  // Windows 盘符（C:\ 或 C:/）与家目录（~/ 或 ~\）
  const drive = /^[A-Za-z]:[\\/]/.test(text);
  const home = text === "~" || text.startsWith("~/") || text.startsWith("~\\");
  if (drive || home) return { text, suffix };
  // 绝对路径
  if (text.startsWith("/")) {
    if (text.length < 2) return null;
    return { text, suffix };
  }
  // 显式相对（./ 或 ../）
  if (/^\.{1,2}[\\/]/.test(text)) return { text, suffix };
  // 相对路径：必须带扩展名（src/main.rs）；裸文件名还得带行号（app.js:5111）
  const hasSlash = text.includes("/") || text.includes("\\");
  const hasExt = /\.[A-Za-z][A-Za-z0-9]{1,9}$/.test(text);
  if (hasSlash && hasExt) return { text, suffix };
  if (!hasSlash && hasExt && suffix) return { text, suffix };
  return null;
}

// 普通文本 → HTML：路径变链接，其余照旧转义（原文绝不直接进 innerHTML）。
function escapeTextWithPaths(text) {
  const source = String(text ?? "");
  // 快路径：既没有斜杠也没有「文件名:行号」，不可能有路径
  if (!/[\\/]/.test(source) && !/\.[A-Za-z][A-Za-z0-9]{1,9}:[0-9]+/.test(source)) {
    return escapeHtml(source);
  }
  let out = "";
  let cursor = 0;
  PATH_TOKEN_RE.lastIndex = 0;
  let match;
  while ((match = PATH_TOKEN_RE.exec(source)) !== null) {
    const raw = match[0];
    const { token, tail } = trimPathTail(raw);
    const info = classifyPathToken(token);
    if (!info) continue;
    out += escapeHtml(source.slice(cursor, match.index));
    const label = info.text + info.suffix;
    out += '<a class="md-path" href="#" data-path="' + escapeHtml(info.text) + '" title="' + escapeHtml(label) + '">' + escapeHtml(info.text) + '</a>';
    if (info.suffix) out += escapeHtml(info.suffix);
    if (tail) out += escapeHtml(tail);
    cursor = match.index + raw.length;
  }
  out += escapeHtml(source.slice(cursor));
  return out;
}

// ---- Markdown 渲染（P0-5）----
// 安全约束（硬性）：文本在写出时逐段转义，原始文本绝不直接进 innerHTML；
// 外链只放行 http/https/mailto，其余按纯文本处理；
// 文件路径另走识别（见 escapeTextWithPaths），渲染成 data-path 链接，由后端解析后打开。
// 块级能力：围栏代码块（带头部：语言 / 复制 / 折叠）、标题、有序无序列表（含嵌套）、
// 表格（对齐）、引用、分隔线、段落；行内：行内代码、粗体、斜体、删除线、链接、图片。
// 流式约束：落定块才重算、尾块增量更新（见 renderBlocksInto），本函数不改变该语义。

const HL_KEYWORDS = Object.freeze({
  js: "await async break case catch class const continue debugger default delete do else export extends finally for function get if import in instanceof let new of return set static super switch this throw try typeof var void while yield true false null undefined",
  ts: "as async await break case catch class const continue declare default delete do else enum export extends finally for function get if implements import in interface instanceof let namespace new of private protected public readonly return set static super switch this throw try type typeof var void while yield true false null undefined",
  python: "and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return True try while with yield",
  rust: "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while",
  go: "break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var nil true false",
  java: "abstract assert boolean break byte case catch char class const continue default do double else enum extends final finally float for if implements import instanceof int interface long native new package private protected public return short static strictfp super switch synchronized this throw throws transient try void volatile while true false null",
  shell: "if then else elif fi for while do done case esac function return export local echo cd ls cat grep sed awk",
  sql: "select from where insert into update delete join left right inner outer on group by order limit offset having values set create table alter drop index",
  css: "important media supports keyframes import charset font-face root variable",
  json: "true false null",
});
const HL_HASH_COMMENT = new Set(["python", "shell", "yaml", "toml", "ruby", "r", "makefile", "dockerfile"]);

function safeLinkUrl(url) {
  const value = String(url || "").trim();
  if (/^https?:\/\//i.test(value)) return value;
  if (/^mailto:/i.test(value)) return value;
  return "";
}

// 行内渲染：单趟扫描。普通文本按段转义（不做逐字符 escapeHtml 调用），
// 行内代码/链接等整段取出后只转义其内容，不再被后续规则二次处理。
function markdownInline(text) {
  const source = String(text ?? "");
  let out = "";
  let plain = "";
  let index = 0;
  const flush = () => {
    if (plain) {
      // 普通文本里的文件路径渲染成可点击链接（其余照旧转义）
      out += escapeTextWithPaths(plain);
      plain = "";
    }
  };
  while (index < source.length) {
    const ch = source[index];
    const rest = source.slice(index);
    if (ch === "`") {
      const end = source.indexOf("`", index + 1);
      if (end > index) {
        flush();
        out += `<code>${escapeHtml(source.slice(index + 1, end))}</code>`;
        index = end + 1;
        continue;
      }
    }
    if (ch === "!" && source[index + 1] === "[") {
      const match = /^!\[([^\]\n]*)\]\(([^)\s]+)\)/.exec(rest);
      if (match) {
        const safe = safeLinkUrl(match[2]);
        if (safe) {
          flush();
          out += `<img class="md-img" src="${escapeHtml(safe)}" alt="${escapeHtml(match[1])}" loading="lazy">`;
          index += match[0].length;
          continue;
        }
      }
    }
    if (ch === "[") {
      const match = /^\[([^\]\n]+)\]\(([^)\s]+)\)/.exec(rest);
      if (match) {
        const safe = safeLinkUrl(match[2]);
        if (safe) {
          flush();
          out += `<a href="${escapeHtml(safe)}" target="_blank" rel="noopener noreferrer">${escapeHtml(match[1])}</a>`;
          index += match[0].length;
          continue;
        }
      }
    }
    if (ch === "*" || ch === "_") {
      const bold = /^\*\*([^*]+)\*\*/.exec(rest) || /^__([^_]+)__/.exec(rest);
      if (bold) {
        flush();
        out += `<strong>${escapeTextWithPaths(bold[1])}</strong>`;
        index += bold[0].length;
        continue;
      }
      const em = /^\*([^*\n]+)\*/.exec(rest) || /^_([^_\n]+)_/.exec(rest);
      if (em) {
        flush();
        out += `<em>${escapeTextWithPaths(em[1])}</em>`;
        index += em[0].length;
        continue;
      }
    }
    if (ch === "~" && source[index + 1] === "~") {
      const del = /^~~([^~\n]+)~~/.exec(rest);
      if (del) {
        flush();
        out += `<del>${escapeTextWithPaths(del[1])}</del>`;
        index += del[0].length;
        continue;
      }
    }
    plain += ch;
    index += 1;
  }
  flush();
  return out.replace(/\n/g, "<br>");
}

// 轻量离线词法高亮：字符串 / 注释 / 数字 / 关键字。能力弱于 shiki，但零依赖且随主题变色。
function highlightCode(code, lang) {
  const keywords = new Set((HL_KEYWORDS[lang] || "").split(/\s+/).filter(Boolean));
  const hashComment = HL_HASH_COMMENT.has(lang);
  const out = [];
  let plain = "";
  let index = 0;
  const length = code.length;
  const flush = () => {
    if (plain) {
      out.push(escapeHtml(plain));
      plain = "";
    }
  };
  while (index < length) {
    const ch = code[index];
    const two = code.slice(index, index + 2);
    if (two === "//") {
      flush();
      const stop = code.indexOf("\n", index);
      const end = stop === -1 ? length : stop;
      out.push(`<span class="tok-comment">${escapeHtml(code.slice(index, end))}</span>`);
      index = end;
      continue;
    }
    if (two === "/*") {
      flush();
      const close = code.indexOf("*/", index + 2);
      const end = close === -1 ? length : close + 2;
      out.push(`<span class="tok-comment">${escapeHtml(code.slice(index, end))}</span>`);
      index = end;
      continue;
    }
    if (ch === "#" && hashComment) {
      flush();
      const stop = code.indexOf("\n", index);
      const end = stop === -1 ? length : stop;
      out.push(`<span class="tok-comment">${escapeHtml(code.slice(index, end))}</span>`);
      index = end;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === "`") {
      flush();
      let cursor = index + 1;
      while (cursor < length) {
        if (code[cursor] === "\\") {
          cursor += 2;
          continue;
        }
        if (code[cursor] === ch) {
          cursor += 1;
          break;
        }
        if (ch !== "`" && code[cursor] === "\n") break;
        cursor += 1;
      }
      out.push(`<span class="tok-string">${escapeHtml(code.slice(index, cursor))}</span>`);
      index = cursor;
      continue;
    }
    if (/[0-9]/.test(ch) && !/[A-Za-z0-9_]/.test(code[index - 1] || "")) {
      let cursor = index;
      while (cursor < length && /[0-9a-fA-FxX._]/.test(code[cursor])) cursor += 1;
      flush();
      out.push(`<span class="tok-number">${escapeHtml(code.slice(index, cursor))}</span>`);
      index = cursor;
      continue;
    }
    if (/[A-Za-z_$]/.test(ch)) {
      let cursor = index;
      while (cursor < length && /[\w$]/.test(code[cursor])) cursor += 1;
      const word = code.slice(index, cursor);
      if (keywords.has(word)) {
        flush();
        out.push(`<span class="tok-kw">${escapeHtml(word)}</span>`);
      } else {
        plain += word;
      }
      index = cursor;
      continue;
    }
    plain += ch;
    index += 1;
  }
  flush();
  return out.join("");
}

function renderCodeBlock(lang, code) {
  const label = escapeHtml(lang || "text");
  return `<div class="code-block" data-lang="${label}">`
    + `<div class="code-block-head"><span class="code-block-lang">${label}</span>`
    + `<span class="code-block-actions">`
    + `<button type="button" class="code-action" data-action="copy">${escapeHtml(t("chat.code_copy"))}</button>`
    + `<button type="button" class="code-action" data-action="fold">${escapeHtml(t("chat.code_fold"))}</button>`
    + `</span></div>`
    + `<pre class="code-block-pre"><code class="code-block-code">${highlightCode(code, lang || "")}</code></pre>`
    + `</div>`;
}

function isMarkdownBlockStart(line) {
  if (/^\s*(`{3,}|~{3,})/.test(line)) return true;
  if (/^\s*#{1,6}\s+/.test(line)) return true;
  if (/^\s*>\s?/.test(line)) return true;
  if (/^\s*([-*+]|\d+[.)])\s+/.test(line)) return true;
  if (/^\s*([-*_])\s*(\1\s*){2,}$/.test(line)) return true;
  return false;
}

function splitTableRow(line) {
  let text = line.trim();
  if (text.startsWith("|")) text = text.slice(1);
  if (text.endsWith("|")) text = text.slice(0, -1);
  return text.split("|").map((cell) => cell.trim());
}

function renderMarkdownTable(header, aligns, rows) {
  const cell = (tag, value, index) => {
    const align = aligns[index] ? ` md-align-${aligns[index]}` : "";
    return `<${tag} class="md-td${align}">${markdownInline(value)}</${tag}>`;
  };
  const head = header.map((value, index) => cell("th", value, index)).join("");
  const body = rows
    .map((row) => `<tr>${header.map((_, index) => cell("td", row[index] ?? "", index)).join("")}</tr>`)
    .join("");
  return `<div class="md-table-wrap"><table class="md-table"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>`;
}

function renderMarkdownList(lines, start, baseIndent = null, baseOrdered = null) {
  const items = [];
  let index = start;
  let indent = baseIndent;
  let ordered = baseOrdered;
  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      const next = lines[index + 1] || "";
      if (!/^\s*([-*+]|\d+[.)])\s+/.test(next)) break;
      index += 1;
      continue;
    }
    const match = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/.exec(line);
    if (!match) {
      if (!items.length) break;
      items[items.length - 1].text.push(line.trim());
      index += 1;
      continue;
    }
    const current = match[1].length;
    const currentOrdered = /\d/.test(match[2]);
    if (indent === null) {
      indent = current;
      ordered = currentOrdered;
    } else if (current < indent) {
      break;
    } else if (current === indent && currentOrdered !== ordered) {
      // 有序与无序混排：另起一个列表（否则 "1." 会被并进上面的 "-" 列表）
      break;
    } else if (current > indent) {
      const child = renderMarkdownList(lines, index, current, currentOrdered);
      items[items.length - 1].children.push(child.html);
      index = child.next;
      continue;
    }
    items.push({ text: [match[3]], children: [] });
    index += 1;
  }
  const tag = ordered ? "ol" : "ul";
  const body = items
    .map((item) => `<li>${markdownInline(item.text.join("\n"))}${item.children.join("")}</li>`)
    .join("");
  return { html: `<${tag} class="md-list">${body}</${tag}>`, next: index };
}

function markdownToHtml(raw) {
  const text = String(raw ?? "").replace(/\r\n?/g, "\n");
  const lines = text.split("\n");
  const out = [];
  let index = 0;
  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      index += 1;
      continue;
    }

    // 围栏代码块
    const fence = /^\s*(`{3,}|~{3,})\s*([\w+#.-]*)\s*$/.exec(line);
    if (fence) {
      const marker = fence[1][0];
      const lang = (fence[2] || "").toLowerCase();
      const body = [];
      index += 1;
      while (index < lines.length) {
        if (new RegExp(`^\\s*${marker}{3,}\\s*$`).test(lines[index])) {
          index += 1;
          break;
        }
        body.push(lines[index]);
        index += 1;
      }
      out.push(renderCodeBlock(lang, body.join("\n")));
      continue;
    }

    // 标题
    const heading = /^(#{1,6})\s+(.*?)\s*#*\s*$/.exec(line);
    if (heading) {
      const level = heading[1].length;
      out.push(`<h${level} class="md-h${level}">${markdownInline(heading[2])}</h${level}>`);
      index += 1;
      continue;
    }

    // 分隔线
    if (/^\s*([-*_])\s*(\1\s*){2,}$/.test(line)) {
      out.push('<hr class="md-hr">');
      index += 1;
      continue;
    }

    // 表格：当前行含 | 且下一行是分隔行
    if (line.includes("|") && index + 1 < lines.length && /^\s*\|?[\s:|-]+\|[\s:|-]*$/.test(lines[index + 1])) {
      const header = splitTableRow(line);
      const aligns = splitTableRow(lines[index + 1]).map((cellText) => {
        const value = cellText.trim();
        if (/^:-+:$/.test(value)) return "center";
        if (/^:-+$/.test(value)) return "left";
        if (/^-+:$/.test(value)) return "right";
        return "";
      });
      index += 2;
      const rows = [];
      while (index < lines.length && lines[index].includes("|") && lines[index].trim()) {
        rows.push(splitTableRow(lines[index]));
        index += 1;
      }
      out.push(renderMarkdownTable(header, aligns, rows));
      continue;
    }

    // 引用
    if (/^\s*>\s?/.test(line)) {
      const quoted = [];
      while (index < lines.length && /^\s*>\s?/.test(lines[index])) {
        quoted.push(lines[index].replace(/^\s*>\s?/, ""));
        index += 1;
      }
      out.push(`<blockquote class="md-quote">${markdownToHtml(quoted.join("\n"))}</blockquote>`);
      continue;
    }

    // 列表
    if (/^\s*([-*+]|\d+[.)])\s+/.test(line)) {
      const list = renderMarkdownList(lines, index);
      if (list.next <= index) {
        index += 1; // 兜底：列表解析未消费任何行时不许原地打转
        continue;
      }
      out.push(list.html);
      index = list.next;
      continue;
    }

    // 段落
    const paragraph = [];
    while (index < lines.length && lines[index].trim() && !isMarkdownBlockStart(lines[index])) {
      paragraph.push(lines[index].trim());
      index += 1;
    }
    if (paragraph.length) {
      out.push(`<p>${markdownInline(paragraph.join("\n"))}</p>`);
    } else {
      index += 1;
    }
  }
  return out.join("");
}

function snippetToHtml(snippet) {
  // 后端 snippet() 的 <mark> 包住的是原文；先转义再还原受控的 mark 标签。
  return escapeHtml(snippet).replaceAll("&lt;mark&gt;", "<mark>").replaceAll("&lt;/mark&gt;", "</mark>");
}

// 消息动作图标（编辑/删除/重新生成）
const MESSAGE_ACTION_ICONS = Object.freeze({
  edit: '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M11.3 1.7l3 3L5.2 13.8H2.2v-3z"/><path d="M9.8 3.2l3 3"/></svg>',
  trash: '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4h12M5.5 4V2.5h5V4M4 4l.7 10h6.6L12 4M6.5 6.8v4.7M9.5 6.8v4.7"/></svg>',
  regen: '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M13.5 8a5.5 5.5 0 1 1-1.7-3.95M13.5 1.5v3h-3"/></svg>',
});

function makeMessageNode(role, html, { streaming = false, agent = null, showMeta = true, ts = "", steer = null } = {}) {
  // 布局参照主流聊天界面：用户消息=右侧气泡；助手消息=靠左，左上角
  // 只放 agent 图标（不渲染 "你/AGENT" 文字标签）。
  const node = element("div", `chat-msg role-${role}${streaming ? " is-streaming" : ""}`);
  if (role === "assistant" && agent && showMeta) {
    const meta = element("div", "chat-msg-meta");
    meta.append(makeToolMark(agent));
    node.append(meta);
  }
  const body = element("div", "md-body");
  body.innerHTML = html;
  node.append(body);
  // 插话标记：如实显示「这条是插话 / 怎么投递的 / agent 收到没有」
  if (steer) node.append(makeSteerBadgeNode(steer));
  if (ts) node.append(makeMsgTimeLine(role, ts, null));
  return node;
}

// 插话标记行：插话此前与普通提问完全同形，用户看不出它有没有进入 agent。
// 后端已把来源（kind）与送达状态（state/consumed_at）落库，这里如实显示。
function makeSteerBadgeNode(steer) {
  const wrap = element("div", "chat-msg-steer");
  wrap.append(element("span", "steer-badge", t("chat.steer_badge")));
  const kind = steer.kind || "";
  const state = steer.state || "";
  const consumedAt = steer.consumed_at || "";
  let stateText = t("chat.steer_state_queued");
  if (state === "consumed") {
    stateText = consumedAt
      ? t("chat.steer_state_consumed", { time: formatTime(consumedAt) })
      : t("chat.steer_state_consumed_no_time");
  } else if (state === "dispatched") {
    stateText = t("chat.steer_state_dispatched");
  } else if (state === "sending") {
    stateText = t("chat.steer_state_sending");
  }
  wrap.append(element("span", "steer-state-chip", stateText));
  let kindText = "";
  if (kind === "native_steer") kindText = t("chat.steer_kind_native_steer");
  else if (kind === "native_prompt") kindText = t("chat.steer_kind_native_prompt");
  else if (kind === "queue_turn") kindText = t("chat.steer_kind_queue_turn");
  if (kindText) wrap.append(element("span", "steer-kind-hint", kindText));
  wrap.title = kindText ? `${stateText} · ${kindText}` : stateText;
  return wrap;
}

// 消息时间字段 → 插话标记对象（非插话行返回 null）
function messageSteer(item) {
  if (!item || !item.steer_kind) return null;
  return {
    kind: item.steer_kind,
    state: item.steer_state || "",
    consumed_at: item.steer_consumed_at || "",
  };
}

// 消息流排序键：真实时间序。
// user 行按发送时刻；assistant 行按完成时刻（收束时 created_at 已被改写成
// 完成时刻）；**当前回合**的 assistant checkpoint 行（duration_ms 尚未写入
// 且该线程有活跃 stream）排最后——它此刻正由直播气泡接管，排前面会与直播
// 气泡错位。
// 中断/重试脱钩的未收束残行（reset_persist_row 后 duration_ms 永远为空）
// 必须按时间排回原位，否则它们会永远沉到新消息下面——21:29 的旧回复排在
// 22:40 的新回复之后，用户看到的是时间倒置。
// 旧实现按落库 id 排：助手回合行在回合开始就插入，于是回合进行中发的插话
// 会排在该回合回复之后（视觉时间倒置，用户看不出插话进了哪一轮）。
function makeMsgTimeLine(role, ts, durationMs) {
  const date = new Date(ts);
  const valid = !Number.isNaN(date.getTime());
  const sameDay = valid && localDay(ts) === localDay(new Date().toISOString());
  const timeText = valid
    ? (sameDay ? formatTime(ts) : `${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")} ${formatTime(ts)}`)
    : "";
  const line = element("div", "chat-msg-time");
  if (role === "user") {
    line.textContent = valid ? t("chat.msg_time_sent", { time: timeText }) : "";
  } else {
    const duration = durationMs != null && durationMs > 0 ? formatDuration(durationMs) : null;
    line.textContent = valid
      ? (duration
          ? t("chat.msg_time_done", { time: timeText, duration })
          : timeText)
      : (duration ? t("chat.msg_duration_only", { duration }) : "");
  }
  if (valid) line.title = formatFullTime(ts);
  return line;
}

// 耗时：m:ss / h:mm:ss（语言中立）
function formatDuration(ms) {
  const total = Math.max(0, Math.round(ms / 1000));
  const seconds = total % 60;
  const minutes = Math.floor(total / 60) % 60;
  const hours = Math.floor(total / 3600);
  const pad = (n) => String(n).padStart(2, "0");
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${minutes}:${pad(seconds)}`;
}

// 消息动作行：用户=编辑+删除；助手=重新生成（仅本线程消息，底层只读无动作）
function messageActionRow(thread, item, prevOwnUser) {
  const row = element("div", "chat-msg-actions");
  const make = (kind, title, fn) => {
    const button = element("button", "chat-msg-action");
    button.type = "button";
    button.title = title;
    button.innerHTML = MESSAGE_ACTION_ICONS[kind];
    button.addEventListener("click", fn);
    row.append(button);
  };
  if (item.role === "user") {
    make("edit", t("chat.msg_edit"), () => editMessage(thread, item));
    make("trash", t("chat.msg_delete"), () => rollbackDelete(thread, item));
  } else if (item.role === "assistant" && prevOwnUser) {
    make("regen", t("chat.msg_regenerate"), () => regenerateFrom(thread, prevOwnUser));
  }
  return row;
}

// ---- 会话消息查看器（详情弹窗内） ----

// ---- 通用确认对话框（阶段 2）：替代 window.confirm，Esc/取消=否，确定=是 ----
function confirmDialog(message) {
  return new Promise((resolve) => {
    const dialog = document.getElementById("confirm-dialog");
    document.getElementById("confirm-text").textContent = message;
    dialog.onclose = () => resolve(dialog.returnValue === "true");
    document.getElementById("confirm-ok").onclick = () => dialog.close("true");
    document.getElementById("confirm-cancel").onclick = () => dialog.close("");
    dialog.returnValue = ""; // 清掉上一次的 returnValue（close() 不重置它）
    dialog.showModal();
    document.getElementById("confirm-ok").focus();
  });
}

function resetDetailMessages(session) {
  const button = document.getElementById("load-messages");
  const exportButton = document.getElementById("export-session");
  const status = document.getElementById("detail-messages-status");
  const container = document.getElementById("detail-messages");
  container.replaceChildren();
  status.hidden = false;
  status.textContent = "";
  if (!state.workbench.content_enabled) {
    button.hidden = true;
    exportButton.hidden = true;
    status.textContent = t("messages.status_disabled");
    return;
  }
  button.hidden = false;
  exportButton.hidden = false;
  status.hidden = true;
  button.onclick = () => loadSessionMessages(session);
  exportButton.onclick = () => exportSession(session);
}

// ---- 导出 Markdown（阶段 2）：会话正文与对话线程，按需拉取 + 纯前端下载 ----

function downloadText(filename, content) {
  const blob = new Blob([content], { type: "text/markdown;charset=utf-8" });
  const link = document.createElement("a");
  link.href = URL.createObjectURL(blob);
  link.download = filename;
  link.click();
  URL.revokeObjectURL(link.href);
}

function safeFilename(title) {
  const cleaned = (title || "").replace(/[\\/:*?"<>|\n\r]+/g, " ").trim().slice(0, 60);
  return cleaned || "export";
}

function messagesToMarkdown(title, messages) {
  const lines = [`# ${title}`, ""];
  for (const message of messages) {
    const who = message.role === "user" ? t("export.user") : t("export.assistant");
    lines.push(`## ${who}${message.created_at ? ` · ${message.created_at}` : ""}`, "", message.text || "", "");
  }
  return lines.join("\n");
}

async function exportSession(session) {
  if (!session) return;
  try {
    const result = await api(
      `/api/session/messages?source=${encodeURIComponent(session.source)}&session_id=${encodeURIComponent(session.session_id)}`,
    );
    if (result.status !== "ok") {
      showToast(t(`messages.status_${result.status}`) || result.status);
      return;
    }
    const title = sessionTitle(session);
    downloadText(`${safeFilename(title)}.md`, messagesToMarkdown(title, result.messages || []));
  } catch (error) {
    showToast(t("export.failed"));
  }
}

async function exportThread(thread) {
  if (!thread) return;
  try {
    const result = await api(`/api/chat/thread?id=${encodeURIComponent(thread.id)}`);
    const title = thread.title || t("chat.title");
    downloadText(`${safeFilename(title)}.md`, messagesToMarkdown(title, result.messages || []));
  } catch (error) {
    showToast(t("export.failed"));
  }
}

async function loadSessionMessages(session) {
  const button = document.getElementById("load-messages");
  const status = document.getElementById("detail-messages-status");
  const container = document.getElementById("detail-messages");
  button.hidden = true;
  status.hidden = false;
  status.textContent = t("messages.loading");
  let result;
  try {
    result = await api(
      `/api/session/messages?source=${encodeURIComponent(session.source)}&session_id=${encodeURIComponent(session.session_id)}`,
    );
  } catch (error) {
    status.textContent = t("messages.load_failed");
    return;
  }
  if (result.status === "ok") {
    status.hidden = true;
    container.replaceChildren();
    for (const message of result.messages) {
      container.append(makeMessageNode(message.role, markdownToHtml(message.text)));
    }
    if (!result.messages.length) {
      status.hidden = false;
      status.textContent = t("messages.empty");
    } else if (result.truncated) {
      status.hidden = false;
      status.textContent = t("messages.truncated");
    }
    container.scrollTop = 0;
    return;
  }
  status.textContent = t(`messages.status_${result.status}`) || result.status;
}

// ---- 全局全文搜索 ----

function bindGlobalSearch() {
  const input = document.getElementById("global-search");
  const panel = document.getElementById("search-results");
  const timer = { id: null };
  const close = () => { panel.hidden = true; input.dataset.highlight = ""; };
  const hits = () => [...panel.querySelectorAll(".search-hit")];
  const highlight = (index) => {
    const items = hits();
    if (!items.length) return;
    const next = (index + items.length) % items.length;
    items.forEach((item, i) => item.classList.toggle("is-highlighted", i === next));
    items[next].scrollIntoView({ block: "nearest" });
    input.dataset.highlight = String(next);
  };
  const openHighlighted = () => {
    const items = hits();
    if (!items.length) return;
    const index = Math.min(Number(input.dataset.highlight || 0), items.length - 1);
    items[index].click();
  };
  input.addEventListener("input", () => {
    clearTimeout(timer.id);
    input.dataset.highlight = "";
    const query = input.value.trim();
    if (!query) { close(); panel.replaceChildren(); return; }
    timer.id = setTimeout(() => runGlobalSearch(query).catch(() => {}), 250);
  });
  input.addEventListener("keydown", (event) => {
    if (event.key === "Escape") close();
    if (event.key === "ArrowDown") { event.preventDefault(); highlight(Number(input.dataset.highlight || -1) + 1); }
    if (event.key === "ArrowUp") { event.preventDefault(); highlight(Number(input.dataset.highlight || 1) - 1); }
    if (event.key === "Enter") { event.preventDefault(); openHighlighted(); }
  });
  document.addEventListener("click", (event) => {
    if (!event.target.closest(".global-search")) close();
  });
  // 快捷键：非输入场景按「/」聚焦全文搜索
  document.addEventListener("keydown", (event) => {
    if (event.key !== "/" || event.isComposing || event.ctrlKey || event.metaKey || event.altKey) return;
    const target = event.target;
    if (target instanceof HTMLElement &&
        (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT" ||
         target.isContentEditable || target.closest("dialog[open]"))) return;
    event.preventDefault();
    if (!input.disabled) input.focus();
  });
}

async function runGlobalSearch(query) {
  const panel = document.getElementById("search-results");
  let result;
  try {
    result = await api(`/api/search?q=${encodeURIComponent(query)}`);
  } catch (error) {
    return;
  }
  panel.replaceChildren();
  if (!result.available) {
    panel.append(element("p", "search-note", t("search.disabled")));
  } else if (!result.hits.length) {
    panel.append(element("p", "search-note", t("search.no_results")));
  } else {
    for (const hit of result.hits.slice(0, 8)) {
      const item = element("button", "search-hit");
      item.type = "button";
      const head = element("span", "search-hit-head");
      head.append(
        makeSourceBadge(hit.source),
        element("span", "search-hit-title", hit.session_title || t("session.unnamed")),
      );
      const snippet = element("span", "search-hit-snippet");
      snippet.innerHTML = snippetToHtml(hit.snippet);
      item.append(head, snippet);
      item.addEventListener("click", () => {
        panel.hidden = true;
        openSessionFromSearch(hit);
      });
      panel.append(item);
    }
    const footer = element("p", "search-note", t("search.result_count", { n: result.hits.length }));
    panel.append(footer);
    // 默认高亮第一条：Enter 直接打开
    const first = panel.querySelector(".search-hit");
    if (first) { first.classList.add("is-highlighted"); input.dataset.highlight = "0"; }
  }
  panel.hidden = false;
}

async function openSessionFromSearch(hit) {
  const known = state.sessions.find(
    (session) => session.source === hit.source && session.session_id === hit.session_id,
  );
  if (known) {
    showDetails(known, { autoLoadMessages: true });
    return;
  }
  const partial = {
    source: hit.source,
    session_id: hit.session_id,
    title: hit.session_title,
    workdir: hit.workdir || "",
    updated_at: hit.updated_at,
    __autoLoadMessages: true,
  };
  showDetails(partial, { autoLoadMessages: true });
}

function syncSkipLink(viewName) {
  const safe = ["chat", "timeline", "skills", "attention"].includes(viewName) ? viewName : "chat";
  const link = document.querySelector(".skip-link");
  if (!link) return;
  link.setAttribute("href", `#view-${safe}`);
  link.textContent = t("skip.content");
}

function bindTabListKeyboard(root) {
  if (!root || root.dataset.tabKeysBound === "1") return;
  root.dataset.tabKeysBound = "1";
  root.addEventListener("keydown", (event) => {
    const tab = event.target?.closest?.('[role="tab"]');
    if (!tab || !root.contains(tab) || !["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    const list = tab.closest('[role="tablist"]');
    if (!list) return;
    const tabs = [...list.querySelectorAll('[role="tab"]')].filter((el) => !el.hidden);
    const index = tabs.indexOf(tab);
    if (index < 0 || tabs.length === 0) return;
    let next = index;
    if (event.key === "ArrowRight") next = (index + 1) % tabs.length;
    else if (event.key === "ArrowLeft") next = (index - 1 + tabs.length) % tabs.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = tabs.length - 1;
    event.preventDefault();
    const nextId = tabs[next].id;
    tabs[next].click();
    const freshTabs = [...root.querySelectorAll('[role="tab"]')].filter((el) => !el.hidden);
    const focusTarget = (nextId && freshTabs.find((el) => el.id === nextId)) || freshTabs[next];
    focusTarget?.focus();
  });
}

// ---- 视图切换 ----

function ingestConversations(items) {
  if (!(chatState.conversationByKey instanceof Map)) chatState.conversationByKey = new Map();
  for (const item of Array.isArray(items) ? items : []) if (item?.key) chatState.conversationByKey.set(item.key, item);
  return (Array.isArray(items) ? items : []).map((item) => item.key).filter(Boolean);
}
function getConversation(key) { return chatState.conversationByKey instanceof Map ? chatState.conversationByKey.get(key) : undefined; }
function refreshConversationViews() {
  const wrap = document.getElementById("project-conversations-wrap");
  if (wrap && chatState.mode === "project") { renderProjectConversationRows(wrap, projectState.selectedRoot); updateProjectConversationsTabLabel(); }
  if (projectState.enabled && projectState.sidebarConvByRoot && Object.keys(projectState.sidebarConvByRoot).length) renderThreadList();
}
function patchConversationMetaByThread(threadId, patch) {
  if (chatState.conversationByKey instanceof Map) for (const [key, item] of chatState.conversationByKey) if (item.thread_id === threadId) chatState.conversationByKey.set(key, { ...item, ...patch });
  for (const thread of chatState.threads || []) if (thread.id === threadId) Object.assign(thread, patch);
  refreshConversationViews();
}
function makeRowMenuButton(entriesFn, label) {
  const btn = element("button", "chip-toggle row-menu-btn");
  btn.type = "button"; btn.title = label; btn.setAttribute("aria-label", label);
  btn.setAttribute("aria-haspopup", "menu"); btn.setAttribute("aria-expanded", "false");
  btn.append(iconNode("ellipsis"));
  btn.addEventListener("click", (event) => {
    event.stopPropagation(); closeThreadMenu();
    const rect = btn.getBoundingClientRect(); const entries = entriesFn();
    if (!entries.length) return;
    openThreadMenu(rect.left, rect.bottom + 4, entries); btn.setAttribute("aria-expanded", "true");
  });
  return btn;
}
function conversationMenuEntries(item) {
  if (!item) return [];
  const entries = [];
  if (item.thread_id) entries.push({ label: t("conversation.open"), run: () => { openConversationItem(item).catch(() => {}); } });
  else if (item.native) entries.push({ label: t("conversation.view_native"), run: () => showDetails(item.native) });
  entries.push({ label: t("session.rename"), run: () => { openUnifiedRenameDialog(item).catch(() => {}); } });
  if (item.thread_id) entries.push({ label: t("fork.action", { agent: sourceLabel(item.source) }), run: () => { runForkConversation(item); } });
  entries.push({ label: t("conversation.hide"), run: () => { setConversationHiddenByKey(item.key, true).catch(() => {}); } });
  if (item.thread_id) entries.push({ label: t("conversation.delete_action"), run: () => { deleteUnifiedAppThread(item).catch(() => {}); } });
  return entries;
}
async function openConversationItem(itemOrKey) {
  const item = typeof itemOrKey === "string" ? getConversation(itemOrKey) : itemOrKey;
  if (!item) return;
  if (item.thread_id) { if (document.body.dataset.view !== "chat") switchView("chat"); await selectThread(item.thread_id); }
  else if (item.native) showDetails(item.native);
}
async function setConversationHiddenByKey(key, hidden) {
  await api("/api/conversations/hide", { method: "POST", body: JSON.stringify({ key, hidden }) });
  const current = getConversation(key);
  if (current) chatState.conversationByKey.set(key, { ...current, hidden });
  if (hidden) {
    const had = (projectState.conversationKeys || []).includes(key);
    projectState.conversationKeys = (projectState.conversationKeys || []).filter((k) => k !== key);
    if (had && projectState.conversationTotal != null) projectState.conversationTotal = Math.max(0, projectState.conversationTotal - 1);
  }
  showToast(t(hidden ? "conversation.hidden_toast" : "conversation.restored_toast"));
  refreshConversationViews();
  return true;
}
async function deleteUnifiedAppThread(item) {
  if (!(await confirmDialog(t("project.thread_delete_confirm", { title: item.title || t("chat.title") })))) return;
  await api("/api/chat/threads/delete", { method: "POST", body: JSON.stringify({ thread_id: item.thread_id, hide_native: true }) });
  chatState.conversationByKey?.delete(item.key);
  chatState.threads = (chatState.threads || []).filter((t) => t.id !== item.thread_id);
  {
    const had = (projectState.conversationKeys || []).includes(item.key);
    projectState.conversationKeys = (projectState.conversationKeys || []).filter((k) => k !== item.key);
    if (had && projectState.conversationTotal != null) projectState.conversationTotal = Math.max(0, projectState.conversationTotal - 1);
  }
  showToast(t("conversation.hidden_toast")); refreshConversationViews();
}
function openUnifiedRenameDialog(item) {
  return new Promise((resolve) => {
    const dialog = document.createElement("dialog"); dialog.className = "confirm-dialog conversation-rename-dialog";
    dialog.innerHTML = '<h3 class="section-title"></h3><input type="text" maxlength="200" style="width:100%;margin-top:12px" /><div class="dialog-actions"><button type="button" class="button rename-cancel"></button><button type="button" class="button button-accent rename-save"></button></div>';
    dialog.querySelector("h3").textContent = t("session.rename_title");
    const input = dialog.querySelector("input"); input.value = item.title || "";
    dialog.querySelector(".rename-cancel").textContent = t("dialog.cancel");
    dialog.querySelector(".rename-save").textContent = t("session.rename_save");
    let settled = false;
    const finish = (value) => { if (settled) return; settled = true; resolve(value); dialog.close(); };
    dialog.querySelector(".rename-cancel").addEventListener("click", () => finish(false));
    dialog.querySelector(".rename-save").addEventListener("click", async () => {
      const title = input.value.trim(); if (!title) return;
      const saveBtn = dialog.querySelector(".rename-save"); saveBtn.disabled = true;
      try {
        await api("/api/conversations/rename", { method: "POST", body: JSON.stringify({ key: item.key, title }) });
        const old = getConversation(item.key);
        if (old) chatState.conversationByKey.set(item.key, { ...old, title });
        if (item.thread_id) patchConversationMetaByThread(item.thread_id, { title }); else refreshConversationViews();
        finish(true);
      } catch (error) { saveBtn.disabled = false; showToast(t("chat.send_failed")); }
    });
    dialog.addEventListener("close", () => { finish(false); dialog.remove(); });
    document.body.append(dialog); dialog.showModal(); input.focus(); input.select();
  });
}
function conversationToViewSession(item) {
  return { source: item.source, session_id: item.native_session_id || item.thread_id, workdir: item.workdir, updated_at: item.updated_at, created_at: item.created_at, title: item.title, additions: item.additions, deletions: item.deletions, files_changed: item.files_changed, group_id: item.group_id || null, source_missing: false, conversation_key: item.key };
}
function sidebarConvRowsFor(root) {
  const map = projectState.sidebarConvByRoot || {};
  let keys = Array.isArray(map[root]) ? map[root] : null;
  if (!keys) {
    keys = [];
    if (chatState.conversationByKey instanceof Map) {
      for (const [k, item] of chatState.conversationByKey) {
        if (item && item.thread_id && !item.hidden && (item.project_root || "none") === root) keys.push(k);
      }
    }
  }
  const out = [];
  for (const k of keys) {
    const item = getConversation(k);
    if (item && item.thread_id && !item.hidden) out.push(item);
  }
  return out;
}

// 拉取并缓存某项目在侧栏树里的会话列表；只用于树展开，不写 workspace 分页态。
function loadSidebarProjectConversations(rootPath) {
  const root = rootPath || "none";
  if (!projectState.sidebarConvByRoot) projectState.sidebarConvByRoot = {};
  if (!projectState.sidebarConvInflight) projectState.sidebarConvInflight = {};
  if (projectState.sidebarConvInflight[root]) return projectState.sidebarConvInflight[root];
  const p = api(`/api/conversations?project=${encodeURIComponent(root)}&origin=app&limit=200`).then((result) => {
    const items = Array.isArray(result.items) ? result.items : [];
    const keys = ingestConversations(items).filter((k) => Boolean(getConversation(k)?.thread_id));
    projectState.sidebarConvByRoot[root] = keys;
    if (!projectState.sidebarConvTotal) projectState.sidebarConvTotal = {};
    projectState.sidebarConvTotal[root] = Number(result.total ?? keys.length);
    if (projectState.enabled) renderThreadList();
    return keys;
  }).catch(() => {
    if (!projectState.sidebarConvByRoot[root]) projectState.sidebarConvByRoot[root] = [];
    return projectState.sidebarConvByRoot[root];
  }).finally(() => {
    if (projectState.sidebarConvInflight[root] === p) delete projectState.sidebarConvInflight[root];
  });
  projectState.sidebarConvInflight[root] = p;
  return p;
}

function renderProjectConversationRows(wrap, root) {
  let list = wrap.querySelector(".project-thread-list");
  if (!list) { list = element("div", "project-thread-list"); wrap.append(list); }
  list.replaceChildren();
  for (const key of projectState.conversationKeys || []) {
    const item = getConversation(key); if (!item || item.hidden || !item.thread_id) continue;
    const row = element("div", "project-thread-row"); row.tabIndex = 0; row.setAttribute("role", "button");
    const main = element("div", "project-thread-main");
    main.append(element("span", "project-thread-title", item.title || t("session.unnamed")));
    main.append(element("span", "project-thread-sub", [sourceLabel(item.source), formatTime(item.updated_at), item.workdir].filter(Boolean).join(" · ")));
    const side = element("div", "project-thread-side");
    if (item.approvals_pending > 0) side.append(makeStatusChip("warning", t("chat.approvals_pending_badge", { n: item.approvals_pending }), "warning"));
    side.append(makeRowMenuButton(() => conversationMenuEntries(item), t("session.actions")));
    row.append(main, side);
    row.addEventListener("click", (ev) => { if (ev.target.closest("button")) return; openConversationItem(item).catch(() => {}); });
    row.addEventListener("keydown", (ev) => { if (ev.target === row && (ev.key === "Enter" || ev.key === " ")) { ev.preventDefault(); openConversationItem(item).catch(() => {}); } });
    row.addEventListener("contextmenu", (ev) => { ev.preventDefault(); ev.stopPropagation(); openThreadMenu(ev.clientX, ev.clientY, conversationMenuEntries(item)); });
    list.append(row);
  }
}
let projectConvLoadToken = 0;

function updateProjectConversationsTabLabel() {
  const btn = document.getElementById("project-tab-threads");
  if (!btn) return;
  const base = t("project.tab_conversations");
  btn.textContent = projectState.conversationTotal != null ? `${base} (${projectState.conversationTotal})` : base;
  btn.title = `${btn.textContent} · ${t("conversation.app_only_hint")}`;
}

async function loadProjectConversationsInto(wrap, root, append = false) {
  const origin = "app";
  const token = append ? projectConvLoadToken : ++projectConvLoadToken;
  if (!append) {
    projectState.conversationRoot = root;
    projectState.conversationOrigin = origin;
    projectState.conversationKeys = [];
    projectState.conversationTotal = null;
    updateProjectConversationsTabLabel();
    renderProjectConversationRows(wrap, root);
  }
  const offset = append ? (projectState.conversationKeys || []).length : 0;
  const result = await api(`/api/conversations?project=${encodeURIComponent(root)}&origin=${encodeURIComponent(origin)}&limit=50&offset=${offset}`);
  // 过期响应丢弃：用户已切到别的项目或改了来源筛选，旧结果不得覆盖当前 keys/total/标签
  if (token !== projectConvLoadToken || projectState.conversationRoot !== root) return;
  const keys = ingestConversations(result.items || []);
  projectState.conversationKeys = append ? [...(projectState.conversationKeys || []), ...keys] : keys;
  projectState.conversationTotal = result.total ?? projectState.conversationKeys.length;
  renderProjectConversationRows(wrap, root);
  updateProjectConversationsTabLabel();
  wrap.querySelector(".conversation-load-more")?.remove();
  if (result.has_more) {
    const more = element("button", "chip-toggle conversation-load-more", t("chat.threads_load_more")); more.type = "button";
    more.addEventListener("click", () => { more.disabled = true; loadProjectConversationsInto(wrap, root, true).catch(() => { more.disabled = false; }); });
    wrap.append(more);
  }
}
async function renderUnifiedProjectConversations(wrap, root) {
  // 「会话」Tab 固定只展示本软件应用内对话；原生会话统一在「足迹」页查看。
  projectState.originFilter = "app";
  wrap.replaceChildren();
  wrap.append(element("div", "project-thread-list"));
  await loadProjectConversationsInto(wrap, root, false);
}

function actionableAttentionItems() {
  return (chatState.attentionItems || []).filter((item) => (item.attention_reasons || []).some((r) => r === "approval" || r === "failed" || r === "unread"));
}

function updateAttentionBadge() {
  const badge = document.getElementById("attention-tab-badge");
  if (!badge) return;
  const n = actionableAttentionItems().length;
  badge.hidden = n === 0;
  badge.textContent = n > 99 ? "99+" : String(n);
  const meta = document.getElementById("attention-count-meta");
  if (meta) meta.textContent = t("attention.count_text", { n: String(n) });
}

function removeAttentionUnreadLocal(threadId) {
  chatState.attentionLocalVersion = (chatState.attentionLocalVersion || 0) + 1;
  const next = [];
  for (const item of chatState.attentionItems || []) {
    if (item.thread_id !== threadId) { next.push(item); continue; }
    const reasons = (item.attention_reasons || []).filter((r) => r !== "unread" && r !== "failed");
    if (reasons.includes("approval")) next.push({ ...item, unread: false, attention_reasons: reasons });
  }
  chatState.attentionItems = next;
  updateAttentionBadge();
  if (document.body.dataset.view === "attention") renderAttentionLists();
}

function markThreadRead(threadId, upToSeq) {
  if (!threadId) return Promise.resolve(null);
  if (typeof document !== "undefined" && document.visibilityState !== "visible") return Promise.resolve(null);
  const key = String(threadId);
  if (!chatState.readSeqSent) chatState.readSeqSent = {};
  const prev = chatState.readSeqSent[key] || 0;
  if (upToSeq != null && Number.isFinite(Number(upToSeq)) && Number(upToSeq) <= prev) return Promise.resolve(null);
  const nextSeq = upToSeq != null && Number.isFinite(Number(upToSeq)) ? Math.max(prev, Number(upToSeq)) : prev;
  chatState.readSeqSent[key] = nextSeq;
  removeAttentionUnreadLocal(key);
  const body = { thread_id: String(threadId) };
  if (upToSeq != null && Number.isFinite(Number(upToSeq))) body.up_to_seq = nextSeq;
  return api("/api/chat/threads/read", { method: "POST", body: JSON.stringify(body) }).catch(() => {
    chatState.readSeqSent[key] = prev;
    return null;
  });
}

async function refreshAttentionSummary() {
  const version = chatState.attentionLocalVersion || 0;
  try {
    const result = await api("/api/conversations?attention=true&limit=100");
    if ((chatState.attentionLocalVersion || 0) !== version) return;
    const items = result.items || [];
    ingestConversations(items);
    chatState.attentionItems = items;
    updateAttentionBadge();
    if (document.body.dataset.view === "attention") renderAttentionLists();
  } catch (error) { /* 轮询失败保持旧值 */ }
}

async function renderAttentionView() {
  const seq = (chatState.attentionRenderSeq || 0) + 1;
  chatState.attentionRenderSeq = seq;
  try {
    const [mainRes, runRes] = await Promise.all([
      api("/api/conversations?attention=true&limit=200"),
      api("/api/conversations?running=true&limit=100"),
    ]);
    if (seq !== chatState.attentionRenderSeq) return;
    ingestConversations(mainRes.items || []);
    ingestConversations(runRes.items || []);
    chatState.attentionItems = mainRes.items || [];
    chatState.attentionRunningItems = runRes.items || [];
    chatState.attentionFilter = "all";
    document.querySelectorAll("[data-att-filter]").forEach((b) => b.classList.toggle("is-on", b.dataset.attFilter === "all"));
    updateAttentionBadge();
    renderAttentionLists();
  } catch (error) {
    const host = document.getElementById("attention-main-list");
    if (host) host.textContent = t("error.load_failed");
  }
}

function makeAttentionRow(item, isRunning) {
  const row = element("div", "project-thread-row " + (isRunning ? "attention-running-row" : "attention-main-row"));
  row.tabIndex = 0; row.setAttribute("role", "button");
  const main = element("div", "project-thread-main");
  main.append(element("span", "project-thread-title" + (item.unread ? " is-unread" : ""), item.title || t("session.unnamed")));
  if (!isRunning) {
    const reasons = element("span", "attention-reasons");
    const rs = item.attention_reasons || [];
    if (rs.includes("approval")) reasons.append(element("span", "", t("attention.reason_approval", { n: String(item.approvals_pending || 1) })));
    if (rs.includes("failed")) reasons.append(element("span", "", t("attention.reason_failed")));
    else if (rs.includes("unread")) reasons.append(element("span", "", t("attention.reason_unread")));
    main.append(reasons);
  }
  main.append(element("span", "project-thread-sub", `${sourceLabel(item.source)} · ${formatTime(item.updated_at)}`));
  const side = element("span", "project-thread-side"); if (item.unread) side.append(makeStatusChip("info", t("attention.reason_unread"), "circle-half")); row.append(main, side);
  const open = () => {
    if (!isRunning) removeAttentionUnreadLocal(item.thread_id);
    openConversationItem(item).catch(() => {});
  };
  row.addEventListener("click", open);
  row.addEventListener("keydown", (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); open(); } });
  return row;
}

function renderAttentionLists() {
  const host = document.getElementById("attention-main-list");
  if (!host) return;
  const filter = chatState.attentionFilter || "all";
  const items = actionableAttentionItems().filter((item) => {
    const rs = item.attention_reasons || [];
    if (filter === "approval") return rs.includes("approval");
    if (filter === "unread") return rs.includes("unread") || rs.includes("failed");
    return true;
  });
  host.replaceChildren();
  if (!items.length) host.append(element("p", "project-empty-note", t("attention.empty_main")));
  else for (const item of items) host.append(makeAttentionRow(item, false));
  const running = chatState.attentionRunningItems || [];
  const sum = document.getElementById("attention-running-summary");
  if (sum) sum.textContent = t("attention.running_summary", { n: String(running.length) });
  const rhost = document.getElementById("attention-running-list");
  if (rhost) { rhost.replaceChildren(); for (const item of running) rhost.append(makeAttentionRow(item, true)); }
}

async function forkConversationThread(threadId, targetSource, workdir) {
  return api("/api/chat/handoff", {
    method: "POST",
    body: JSON.stringify({ source_session: "__thread__:" + threadId, target_source: targetSource, workdir: workdir || null, polish: false }),
  });
}

function runForkConversation(item) {
  return forkConversationThread(item.thread_id, item.source, item.workdir)
    .then((result) => adoptStartedThreadResult(result, "fork.toast"))
    .catch((error) => {
      showToast(error.payload?.message ? tb(error.payload.message) : t("handoff.failed"));
    });
}

function setSidebarDrawerOpen(open) {
  const on = Boolean(open) && window.innerWidth <= 1000 && document.body.dataset.view === "chat";
  const sidebar = document.querySelector(".chat-sidebar");
  const toggle = document.getElementById("mobile-sidebar-toggle");
  const backdrop = document.getElementById("chat-drawer-backdrop");
  sidebar?.classList.toggle("is-drawer-open", on);
  if (toggle) {
    toggle.setAttribute("aria-expanded", String(on));
    const label = t(on ? "sidebar.drawer_close" : "sidebar.drawer_open");
    toggle.setAttribute("aria-label", label);
    toggle.title = label;
  }
  if (backdrop) backdrop.hidden = !on;
}

const LAST_THREAD_KEY = "session-trail.last-thread-id";
let startupChatRestoreDone = false;

function getSavedLastThreadId() {
  try { return window.localStorage.getItem(LAST_THREAD_KEY) || ""; } catch (error) { return ""; }
}
function saveLastThreadId(id) {
  try {
    if (id) window.localStorage.setItem(LAST_THREAD_KEY, String(id));
    else window.localStorage.removeItem(LAST_THREAD_KEY);
  } catch (error) { /* 隐私模式 */ }
}

function switchView(view) {
  const allowed = ["chat", "timeline", "skills", "attention"];
  const target = allowed.includes(view) ? view : "chat";
  if (target === "skills" && document.body.dataset.view !== "skills" && ["chat", "timeline", "attention"].includes(document.body.dataset.view)) {
    chatState.lastMainView = document.body.dataset.view;
  }
  try { window.localStorage.setItem("session-trail.view", target); } catch (error) { /* 隐私模式 */ }
  document.body.dataset.view = target;
  syncSkipLink(target);
  const mainMap = { chat: "view-chat", timeline: "view-timeline", skills: "view-skills", attention: "view-attention" };
  for (const [key, id] of Object.entries(mainMap)) {
    const el = document.getElementById(id);
    if (el) el.hidden = key !== target;
  }
  if (target === "skills") loadSkills().catch(() => {});
  if (target === "attention") renderAttentionView().catch(() => {});
  for (const tab of document.querySelectorAll(".view-tab")) {
    const active = tab.dataset.view === target;
    tab.classList.toggle("is-active", active);
    tab.setAttribute("aria-selected", String(active));
    tab.tabIndex = active ? 0 : -1;
  }
  if (target !== "chat") setSidebarDrawerOpen(false);
  if (target === "chat") {
    startActivityPolling();
    if (projectState.enabled) loadProjects().catch(() => {});
    refreshChat()
      .then(() => {
        const allowStartupRestore = !startupChatRestoreDone;
        startupChatRestoreDone = true;
        if (chatState.activeThreadId) return;
        const fallbackHome = () => {
          if (projectState.enabled) {
            const targetRoot = projectState.selectedRoot || projectState.projects.find((p) => !p.archived)?.root_path || "none";
            openProject(targetRoot).catch(() => {});
          } else setChatMode("start");
        };
        // 冷启动回「工作台」优先回到上次打开的对话（无记录用最近活跃对话），进入对话态后右栏随之展开。
        // 手动点项目名不经过这里，不会把用户从项目主页强行拽回。
        if (allowStartupRestore) {
          const savedId = getSavedLastThreadId();
          const candidates = [];
          if (savedId) candidates.push(savedId);
          const recentId = (chatState.threads || []).find((t) => t && t.id)?.id || "";
          if (recentId && !candidates.includes(recentId)) candidates.push(recentId);
          const tryCandidate = (idx) => {
            if (idx >= candidates.length) { fallbackHome(); return; }
            const tid = candidates[idx];
            selectThread(tid).then(() => {
              // 若用户在请求期间手动切了别的会话，放弃自动恢复绝不抢焦点
              if (chatState.activeThreadId && chatState.activeThreadId !== tid) return;
              if (chatState.activeThread && chatState.activeThread.id === tid && chatState.mode === "thread") {
                renderDock();
                return;
              }
              if (savedId === tid) saveLastThreadId("");
              tryCandidate(idx + 1);
            }).catch(() => {
              if (chatState.activeThreadId && chatState.activeThreadId !== tid) return;
              tryCandidate(idx + 1);
            });
          };
          if (candidates.length) { tryCandidate(0); return; }
        }
        fallbackHome();
      })
      .catch(() => {});
  }
}

// ---- 对话（应用内聊天） ----

const chatState = {
  conversationByKey: new Map(),
  lastMainView: "chat",
  attentionItems: [],
  attentionRunningItems: [],
  attentionFilter: "all",
  attentionLocalVersion: 0,
  readSeqSent: {},
  agents: [],
  threads: [],
  selectedAgent: null,
  workdirExpanded: false,
  configCache: {},
  startSettings: {},
  attachments: [],
  // 未发送草稿按线程隔离：threadId → { text, attachments }；起始页/新会话不共享旧草稿
  drafts: {},
  handoffSource: null,
  activeThreadId: null,
  activeThread: null,
  mode: "start",
  presetProjectRoot: null,
  threadQuery: "",
  // 每个线程自己的进行中回合：threadId → { taskId, abort, text, thinking }
  // 后端每线程独立 ACP 会话，多线程并发跑是常态；UI 按线程路由渲染。
  streams: {},
  // 每个线程最近一次回合结局：threadId → "completed" | "cancelled" | "failed"
  outcome: {},
  approvalTimers: {},
  // 回合外活动：agent 在本回合结束后仍在继续工作的线程（后端为准，见 /api/chat/activity）
  activity: {},
  protocolStateByThread: {},
  activityTimer: null,
  thoughtNode: null,
  stepsNode: null,
  // P1-3 分页：项目工作台对话列表的明细（与上面的 threads 全量摘要是两份独立 state，
  // 左栏项目树/搜索仍读 threads 全量，工作台列表读 projectThreads 分页明细）
  projectThreads: [],
  projectThreadsRoot: null,
  projectThreadsTotal: null,
  projectThreadsHasMore: false,
};

// 起始页（AionUI 式）：问候 + Agent 胶囊 + 卡片输入框 + 示例指令；
// 选中线程后切换到 thread 模式（头部 + 消息流）。
function setChatMode(mode) {
  const startMode = mode === "start";
  const projectMode = mode === "project";
  if ((startMode || projectMode) && chatState.activeThreadId) saveComposerDraft();
  chatState.mode = mode;
  document.getElementById("chat-area").classList.toggle("is-start", startMode);
  document.getElementById("chat-area").classList.toggle("is-project", projectMode);
  document.getElementById("chat-header").hidden = mode !== "thread";
  document.getElementById("chat-start").hidden = !startMode;
  document.getElementById("chat-messages").hidden = mode !== "thread";
  const projectWorkspace = document.getElementById("project-workspace");
  if (projectWorkspace) projectWorkspace.hidden = !projectMode;
  const composer = document.getElementById("chat-composer");
  if (composer) composer.hidden = projectMode;
  document.getElementById("workdir-toggle").hidden = !startMode;
  if (startMode || projectMode) {
    document.getElementById("chat-breadcrumb").hidden = true;
    document.getElementById("chat-agent-switch").hidden = true;
    document.getElementById("chat-agent-switch-menu").hidden = true;
    document.getElementById("workdir-row").hidden = projectMode || !chatState.workdirExpanded;
    if (projectMode) document.getElementById("workdir-history").hidden = true;
    chatState.activeThread = null;
    chatState.activeThreadSteerMode = "queue_turn";
    chatState.activeThreadId = null;
    restoreComposerDraft();
    renderSteerQueue(); // 旧线程的插话队列卡不能残留到起始页/新会话
    document.getElementById("chat-title").textContent = t("chat.title");
    document.getElementById("chat-context").textContent = "";
    document.getElementById("chat-messages").replaceChildren();
    releaseMessageImageUrls(); // 旧消息的图片 blob URL 回收
    document.getElementById("chat-messages").dataset.threadId = "";
    for (const item of document.querySelectorAll(".thread-item")) item.classList.remove("is-active");
    chatState.thoughtNode = null;
    chatState.stepsNode = null;
    syncComposerState(); // 起始页没有"当前线程"，按钮状态按无回合复位
  } else {
    document.getElementById("workdir-row").hidden = true;
    document.getElementById("workdir-history").hidden = true;
  }
  if (startMode) {
    renderStartProjectBanner();
    checkWorkdirHistory().catch(() => {}); // 交接面板的来源/计数会过期，进起始页时刷新
  } else {
    const banner = document.getElementById("start-project-banner");
    if (banner) banner.hidden = true;
  }
  updateComposerPlaceholder();
  if (startMode) loadStartConfig().catch(() => {});
  renderDock(); // P1-1：dock 只在有选中线程时可用
}

async function refreshChat() {
  await loadChatCapabilities();
  await loadChatThreads();
}

async function loadChatCapabilities() {
  let result = { agents: [] };
  try {
    result = await api("/api/chat/capabilities");
  } catch (error) {
    /* 状态栏已提示 */
  }
  chatState.agents = result.agents || [];
  const available = chatState.agents.filter((agent) => agent.available);
  const pills = document.getElementById("agent-pills");
  pills.replaceChildren();
  // 全量渲染（含未安装的）：置灰展示，用户能看清"有哪些、缺哪些"。
  if (!available.some((agent) => agent.source === chatState.selectedAgent)) {
    chatState.selectedAgent = available[0]?.source ?? null;
  }
  for (const agent of chatState.agents) {
    const pill = element("button", "agent-pill");
    pill.type = "button";
    pill.dataset.source = agent.source;
    pill.disabled = !agent.available;
    const isActive = agent.source === chatState.selectedAgent;
    pill.classList.toggle("is-active", isActive);
    if (!agent.available) pill.classList.add("is-unavailable");
    pill.title = agent.available ? "" : t("chat.agent_missing_hint");
    pill.append(makeToolMark(agent.source), element("span", "", sourceLabel(agent.source)));
    const quotaTag = quotaBadge(agent);
    if (quotaTag) pill.append(quotaTag);
    if (agent.available) {
      pill.addEventListener("click", () => {
        chatState.selectedAgent = agent.source;
        for (const item of pills.querySelectorAll(".agent-pill")) {
          item.classList.toggle("is-active", item.dataset.source === agent.source);
        }
        updateComposerPlaceholder();
        loadStartConfig().catch(() => {});
      });
    }
    pills.append(pill);
  }
  if (!available.length) {
    pills.append(element("span", "pill-empty", t("chat.no_agent")));
  }
  updateComposerPlaceholder();
}

async function loadChatThreads() {
  let result = { threads: [] };
  try {
    result = await api("/api/chat/threads");
  } catch (error) {
    /* 保留现有列表 */
  }
  chatState.threads = result.threads || [];
  renderThreadList();
  syncUsageFromThreadList();
  // P1-3：全量刷新后同步刷新工作台的分页明细（归档/删除后不留残影）
  if (chatState.mode === "project" && projectState.selectedRoot) {
    await loadProjectThreadsPage(projectState.selectedRoot);
  }
  refreshProjectThreadsBox();
}

// 上下文容量（P0-2）：只呈现 agent 明确上报的数字——没有就整条隐藏，绝不显示假上限。
function formatTokenCount(value) {
  const count = Number(value || 0);
  if (!Number.isFinite(count) || count <= 0) return "0";
  if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M`;
  if (count >= 1_000) return `${(count / 1_000).toFixed(1)}k`;
  return String(count);
}

function renderUsageMeter() {
  const host = document.getElementById("chat-usage");
  if (!host) return;
  const thread = chatState.activeThread;
  const usage = thread && thread.usage ? thread.usage : null;
  const used = usage && usage.used != null ? Number(usage.used) : null;
  const size = usage && usage.size != null ? Number(usage.size) : null;
  host.replaceChildren();
  if (used == null && size == null) {
    host.hidden = true;
    return;
  }
  host.hidden = false;
  host.append(element("span", "chat-usage-label", t("chat.usage_label", { n: formatTokenCount(used) })));
  if (size != null && size > 0 && used != null) {
    const percent = Math.max(0, Math.min(100, Math.round((used / size) * 100)));
    const bar = element("span", "chat-usage-bar");
    bar.setAttribute("role", "meter");
    bar.setAttribute("aria-valuenow", String(percent));
    bar.setAttribute("aria-valuemin", "0");
    bar.setAttribute("aria-valuemax", "100");
    const fill = element("span", "chat-usage-fill");
    fill.style.width = `${percent}%`;
    bar.append(fill);
    host.append(bar, element("span", "chat-usage-size", t("chat.usage_size", { n: formatTokenCount(size) })));
  }
}

// 线程列表里的 usage（轮询刷新时同步到当前线程）
function syncUsageFromThreadList() {
  if (!chatState.activeThreadId) return;
  const fresh = chatState.threads.find((item) => item.id === chatState.activeThreadId);
  if (!fresh) return;
  if (chatState.activeThread) chatState.activeThread.usage = fresh.usage;
  renderUsageMeter();
}

// 侧栏列表渲染：项目中心模式渲染项目列表，否则回退到原扁平线程列表（搜索框纯前端过滤）
function renderThreadList() {
  if (projectState.enabled) {
    renderProjectSidebarList();
    renderPinnedThreadsSection();
    return;
  }
  const query = chatState.threadQuery.trim().toLowerCase();
  const visible = query
    ? chatState.threads.filter(
        (thread) =>
          (thread.title || "").toLowerCase().includes(query) ||
          (thread.workdir || "").toLowerCase().includes(query),
      )
    : chatState.threads;
  const list = document.getElementById("thread-list");
  list.replaceChildren();
  document.getElementById("threads-empty").hidden = visible.length !== 0;
  for (const thread of visible) list.append(makeThreadSidebarItem(thread));
  renderPinnedThreadsSection();
  applyActivityBadges();
}

// 会话状态芯片（P0-4，借鉴 Kimi Code 的等待回答/等待权限/已中止三态）：
// 只呈现我们有证据的状态——待审批数、后台活动、最近一次回合结局；不臆测。
function makeStatusChip(tone, text, iconName) {
  const chip = element("span", `status-chip is-${tone}`);
  chip.append(iconNode(iconName));
  chip.append(element("span", "", text));
  return chip;
}

function threadStatusChips(thread) {
  const chips = [];
  const pending = thread.approvals_pending ?? 0;
  if (pending > 0) {
    chips.push(makeStatusChip("warning", t("chat.status_waiting_permission", { n: String(pending) }), "warning"));
  }
  if (thread.background?.active || chatState.streams[thread.id]) {
    chips.push(makeStatusChip("info", t("chat.status_background"), "circle-half"));
  }
  const outcome = chatState.outcome[thread.id];
  if (outcome === "cancelled") chips.push(makeStatusChip("muted", t("chat.status_cancelled"), "minus"));
  else if (outcome === "failed") chips.push(makeStatusChip("danger", t("chat.status_failed"), "x"));
  return chips;
}

function makeThreadSidebarItem(thread) {
  const item = element("div", "thread-item");
  item.tabIndex = 0;
  item.setAttribute("role", "button");
  item.dataset.threadId = thread.id;
  if (thread.id === chatState.activeThreadId) item.classList.add("is-active");
  const body = element("span", "thread-body");
  const titleEl = makeThreadTitleNode(thread, "thread-title");
  titleEl.title = thread.title || t("chat.title");
  const pathLine = element("span", "thread-path", thread.workdir || "");
  pathLine.title = thread.workdir || "";
  if (!thread.workdir) pathLine.hidden = true;
  const pending = thread.approvals_pending ?? 0;
  let metaText = `${sourceLabel(thread.source)} · ${formatTime(thread.updated_at)}`;
  if (pending > 0) {
    metaText = `${t("chat.approvals_pending_badge", { n: pending })} · ${metaText}`;
    item.title = t("chat.approvals_pending_badge", { n: pending });
    item.setAttribute("aria-label", metaText);
  }
  const running = element("span", "thread-running", t("chat.background_badge"));
  running.hidden = true;
  body.append(
    titleEl,
    pathLine,
    running,
    element("span", "thread-meta" + (pending > 0 ? " has-approval" : ""), metaText),
  );
  const statusChips = threadStatusChips(thread);
  if (statusChips.length) {
    const chipRow = element("span", "thread-status-chips");
    chipRow.append(...statusChips);
    body.append(chipRow);
  }
  item.append(makeToolMark(thread.source), body);
  item.addEventListener("click", () => selectThread(thread.id).catch(() => {}));
  item.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      selectThread(thread.id).catch(() => {});
    }
  });
  attachThreadContextMenu(item, thread, titleEl);
  return item;
}

// ---- P1-3 会话生命周期：置顶分组 / emoji 标记 / 加载更多分页 ----

// 线程标题前的装饰标记：置顶（pin）与 emoji。
// emoji 一律 textContent 写入（服务端已限长 ≤4 字符并拒控制字符），不走 innerHTML。
function makeThreadTitleNode(thread, className) {
  const node = element("span", className);
  if (thread.pinned) {
    const mark = element("span", "thread-pin-mark");
    mark.append(iconNode("pin"));
    mark.title = t("chat.thread_pinned_badge");
    node.append(mark);
  }
  if (thread.emoji) {
    const emo = element("span", "thread-emoji");
    emo.textContent = thread.emoji;
    emo.title = t("chat.thread_emoji_badge");
    node.append(emo);
  }
  node.append(document.createTextNode(thread.title || t("chat.title")));
  return node;
}

// 置顶是"标记"不是搬家：线程仍留在原项目位置，左栏另设「置顶对话」分区做跨项目汇总。
function pinnedThreads() {
  if (!state.workbench.thread_meta) return [];
  return chatState.threads.filter((thread) => thread.pinned);
}

function pinnedSectionExpanded() {
  try {
    return window.localStorage.getItem("session-trail.pinned-fold") !== "0";
  } catch (error) {
    return true;
  }
}

function renderPinnedThreadsSection() {
  const host = document.getElementById("thread-pinned-section");
  const list = document.getElementById("thread-list");
  if (!host || !list) return;
  const pinned = pinnedThreads();
  host.replaceChildren();
  if (!pinned.length) {
    host.hidden = true;
    return;
  }
  host.hidden = false;
  const empty = document.getElementById("threads-empty");
  if (empty) empty.hidden = true;
  const expanded = pinnedSectionExpanded();
  const head = element("button", "thread-pinned-head");
  head.type = "button";
  head.setAttribute("aria-expanded", String(expanded));
  head.append(
    iconNode(expanded ? "chevron-down" : "chevron-right"),
    element("span", "", t("chat.threads_pinned_heading")),
    element("span", "thread-pinned-count", String(pinned.length)),
  );
  head.addEventListener("click", () => {
    try {
      window.localStorage.setItem("session-trail.pinned-fold", expanded ? "0" : "1");
    } catch (error) { /* 隐私模式：折叠态不持久化即可 */ }
    renderThreadList();
  });
  host.append(head);
  if (!expanded) return;
  const items = element("div", "thread-pinned-items");
  for (const thread of pinned) items.append(makeThreadSidebarItem(thread));
  host.append(items);
}

// 置顶/emoji 写回两份 state：菜单可能来自工作台的分页明细（projectThreads），
// 而左栏「置顶对话」分区读的是全量摘要（threads）——只改一份会让分区不出现。
function applyThreadMeta(thread, patch) {
  for (const list of [chatState.threads, chatState.projectThreads]) {
    const hit = list.find((item) => item.id === thread.id);
    if (hit) Object.assign(hit, patch);
  }
  Object.assign(thread, patch);
}

function sortThreadsByPinned(list) {
  list.sort((a, b) => {
    const pa = a.pinned ? 1 : 0;
    const pb = b.pinned ? 1 : 0;
    if (pa !== pb) return pb - pa;
    return String(b.updated_at || "").localeCompare(String(a.updated_at || ""));
  });
}

async function toggleThreadPinned(thread) {
  if (!state.workbench.thread_meta) return;
  const pinned = !thread.pinned;
  try {
    await api("/api/chat/threads/pin", {
      method: "POST",
      body: JSON.stringify({ thread_id: thread.id, pinned }),
    });
    applyThreadMeta(thread, { pinned });
    sortThreadsByPinned(chatState.threads);
    sortThreadsByPinned(chatState.projectThreads);
    renderThreadList();
    refreshProjectThreadsBox();
    showToast(pinned ? t("toast.thread_pinned") : t("toast.thread_unpinned"));
  } catch (error) {
    showToast(t("toast.thread_pin_failed"));
  }
}

// 会话表情：固定网格（不引第三方 picker 库），点选即写库
const THREAD_EMOJIS = [
  "👍", "🎯", "🔥", "✅", "🐛", "💡", "🚀", "📌",
  "👀", "🧭", "🛠️", "📝", "🤔", "⚠️", "⏳", "🎉",
  "❤️", "⭐", "📎", "🧩", "🔍", "🧪", "📦", "🗑️",
  "🔒", "🌱", "🏁", "💬", "🧠", "⏭️", "✨",
];

let emojiPickerNode = null;
function closeEmojiPicker() {
  if (emojiPickerNode) {
    emojiPickerNode.remove();
    emojiPickerNode = null;
  }
}

function openEmojiPicker(x, y, thread) {
  closeEmojiPicker();
  const pop = element("div", "emoji-picker");
  pop.setAttribute("role", "dialog");
  pop.setAttribute("aria-label", t("chat.thread_emoji_title"));
  const grid = element("div", "emoji-grid");
  for (const emoji of THREAD_EMOJIS) {
    const option = element("button", "emoji-option", emoji);
    option.type = "button";
    option.addEventListener("click", () => {
      closeEmojiPicker();
      setThreadEmoji(thread, emoji);
    });
    grid.append(option);
  }
  const clear = element("button", "emoji-clear", t("chat.thread_emoji_clear"));
  clear.type = "button";
  clear.addEventListener("click", () => {
    closeEmojiPicker();
    setThreadEmoji(thread, "");
  });
  pop.append(element("p", "emoji-picker-title", t("chat.thread_emoji_title")), grid, clear);
  document.body.append(pop);
  const rect = pop.getBoundingClientRect();
  pop.style.left = `${Math.max(8, Math.min(x, window.innerWidth - rect.width - 8))}px`;
  pop.style.top = `${Math.max(8, Math.min(y, window.innerHeight - rect.height - 8))}px`;
  emojiPickerNode = pop;
}

async function setThreadEmoji(thread, emoji) {
  if (!state.workbench.thread_meta) return;
  try {
    await api("/api/chat/threads/emoji", {
      method: "POST",
      body: JSON.stringify({ thread_id: thread.id, emoji }),
    });
    applyThreadMeta(thread, { emoji: emoji || null });
    renderThreadList();
    refreshProjectThreadsBox();
    showToast(t("toast.thread_emoji_saved"));
  } catch (error) {
    showToast(t("toast.thread_emoji_failed"));
  }
}

// 项目工作台对话列表：分页拉取。
// 与左栏的全量 threads 是两份独立 state —— project_root 是派生值，服务端按项目过滤
// 后再切片；左栏项目树与标题搜索仍读全量，二者不得混用。
const PROJECT_THREADS_PAGE = 50;
let projectThreadsToken = 0;

async function loadProjectThreadsPage(root, options = {}) {
  const append = Boolean(options.append);
  const offset = append ? chatState.projectThreads.length : 0;
  const token = ++projectThreadsToken;
  if (!append) {
    chatState.projectThreads = [];
    chatState.projectThreadsTotal = null;
    chatState.projectThreadsHasMore = false;
  }
  chatState.projectThreadsRoot = root;
  try {
    const result = await api(
      `/api/chat/threads?project=${encodeURIComponent(root)}&limit=${PROJECT_THREADS_PAGE}&offset=${offset}`,
    );
    if (token !== projectThreadsToken) return;
    const page = Array.isArray(result.threads) ? result.threads : [];
    chatState.projectThreads = append ? chatState.projectThreads.concat(page) : page;
    const total = Number(result.total);
    chatState.projectThreadsTotal = Number.isFinite(total) ? total : null;
    chatState.projectThreadsHasMore = result.has_more === true;
  } catch (error) {
    if (token !== projectThreadsToken) return;
    if (!append) {
      chatState.projectThreads = [];
      chatState.projectThreadsTotal = null;
      chatState.projectThreadsHasMore = false;
    }
  }
}

// ---- P1-1 右侧 dock：待办 / 用量 / 后台（默认折叠，不动 .shell-chat 网格） ----
const LEFT_W_KEY = "session-trail.left-pane-w";
const DOCK_W_KEY = "session-trail.dock-pane-w";
const LEFT_W_DEFAULT = 286, LEFT_W_MIN = 200, LEFT_W_MAX = 480;
const DOCK_W_DEFAULT = 300, DOCK_W_MIN = 240, DOCK_W_MAX = 560;
let currentLeftPaneW = LEFT_W_DEFAULT;
let currentDockPaneW = DOCK_W_DEFAULT;

function clampLeftPaneWidth(w) {
  const n = Number(w);
  if (!Number.isFinite(n) || n <= 0) return LEFT_W_DEFAULT;
  return Math.round(Math.min(LEFT_W_MAX, Math.max(LEFT_W_MIN, n)));
}
function clampDockPaneWidth(w, viewportW = window.innerWidth) {
  const n = Number(w);
  const vw = Number(viewportW) || 1920;
  const maxAllowed = Math.max(DOCK_W_MIN, Math.min(DOCK_W_MAX, Math.floor(vw * 0.5)));
  if (!Number.isFinite(n) || n <= 0) return DOCK_W_DEFAULT;
  return Math.round(Math.min(maxAllowed, Math.max(DOCK_W_MIN, n)));
}
function configurePaneHandle(el, pane) {
  if (!el) return;
  el.setAttribute("role", "separator");
  el.setAttribute("aria-orientation", "vertical");
  el.setAttribute("tabindex", "0");
  el.dataset.pane = pane;
  const label = t(pane === "left" ? "pane.left_resize" : "pane.right_resize");
  el.title = label;
  el.setAttribute("aria-label", label);
  if (pane === "left") {
    el.setAttribute("aria-valuemin", String(LEFT_W_MIN));
    el.setAttribute("aria-valuemax", String(LEFT_W_MAX));
    el.setAttribute("aria-valuenow", String(currentLeftPaneW));
  } else {
    el.setAttribute("aria-valuemin", String(DOCK_W_MIN));
    el.setAttribute("aria-valuemax", String(DOCK_W_MAX));
    el.setAttribute("aria-valuenow", String(currentDockPaneW));
  }
}
function applyLeftPaneWidth(px, save = false) {
  currentLeftPaneW = clampLeftPaneWidth(px);
  const host = document.getElementById("view-chat") || document.documentElement;
  host.style.setProperty("--left-pane-w", currentLeftPaneW + "px");
  if (save) {
    try { localStorage.setItem(LEFT_W_KEY, String(currentLeftPaneW)); } catch (e) { /* ignore */ }
  }
}
function applyDockPaneWidth(px, save = false) {
  currentDockPaneW = clampDockPaneWidth(px);
  const area = document.getElementById("chat-area");
  if (area) area.style.setProperty("--dock-width", currentDockPaneW + "px");
  if (save) {
    try { localStorage.setItem(DOCK_W_KEY, String(currentDockPaneW)); } catch (e) { /* ignore */ }
  }
}
function resetPaneWidth(pane) {
  try { localStorage.removeItem(pane === "left" ? LEFT_W_KEY : DOCK_W_KEY); } catch (e) { /* ignore */ }
  if (pane === "left") applyLeftPaneWidth(LEFT_W_DEFAULT, false);
  else applyDockPaneWidth(DOCK_W_DEFAULT, false);
  document.querySelectorAll('[data-pane="' + pane + '"].pane-resizer').forEach((el) => configurePaneHandle(el, pane));
}

let paneDrag = null;

function initPaneResize() {
  // 启动时恢复持久化宽度（不默认写回 localStorage，保持未拖动时的默认语义）
  try {
    const lw = localStorage.getItem(LEFT_W_KEY);
    if (lw != null) applyLeftPaneWidth(Number(lw), false);
    else applyLeftPaneWidth(LEFT_W_DEFAULT, false);
    const dw = localStorage.getItem(DOCK_W_KEY);
    if (dw != null) applyDockPaneWidth(Number(dw), false);
    else applyDockPaneWidth(DOCK_W_DEFAULT, false);
  } catch (e) {
    applyLeftPaneWidth(LEFT_W_DEFAULT, false);
    applyDockPaneWidth(DOCK_W_DEFAULT, false);
  }
  configurePaneHandle(document.getElementById("left-pane-resizer"), "left");

  const ghostEl = element("div", "pane-drag-ghost");
  ghostEl.setAttribute("aria-hidden", "true");
  const edgeEl = element("div", "pane-drag-ghost-edge");
  const badgeEl = element("span", "pane-drag-guide-badge");
  ghostEl.append(edgeEl, badgeEl);
  document.body.append(ghostEl);

  const paintGuide = () => {
    if (!paneDrag) return;
    const wStr = (paneDrag.pane === "left" ? paneDrag.nextW + paneDrag.leftExtraPx : paneDrag.nextW) + "px";
    if (ghostEl.style.width !== wStr) ghostEl.style.width = wStr;
    const label = paneDrag.nextW + " px";
    if (badgeEl.textContent !== label) badgeEl.textContent = label;
  };
  const scheduleGuidePaint = () => {
    if (!paneDrag || paneDrag.rafId) return;
    paneDrag.rafId = requestAnimationFrame(() => {
      if (paneDrag) paneDrag.rafId = 0;
      paintGuide();
    });
  };

  const cleanupDrag = () => {
    if (!paneDrag) return;
    const d = paneDrag;
    paneDrag = null;
    if (d.rafId) cancelAnimationFrame(d.rafId);
    ghostEl.classList.remove("is-visible");
    if (d.handleEl) d.handleEl.classList.remove("is-dragging");
    document.body.classList.remove("pane-resizing");
    window.removeEventListener("pointermove", onDragMove, true);
    window.removeEventListener("pointerup", onDragUp, true);
    window.removeEventListener("pointercancel", onDragCancel, true);
    window.removeEventListener("keydown", onDragKeyDown, true);
    try {
      if (document.body.hasPointerCapture && document.body.hasPointerCapture(d.pointerId)) {
        document.body.releasePointerCapture(d.pointerId);
      }
    } catch (e) { /* ignore */ }
  };

  const onDragMove = (ev) => {
    if (!paneDrag || ev.pointerId !== paneDrag.pointerId) return;
    const dx = ev.clientX - paneDrag.startX;
    const rawW = paneDrag.pane === "left" ? paneDrag.startW + dx : paneDrag.startW - dx;
    const nextW = paneDrag.pane === "left" ? clampLeftPaneWidth(rawW) : clampDockPaneWidth(rawW);
    if (nextW === paneDrag.nextW) return;
    paneDrag.nextW = nextW;
    scheduleGuidePaint();
  };
  const onDragUp = (ev) => {
    if (!paneDrag || ev.pointerId !== paneDrag.pointerId) return;
    const pane = paneDrag.pane;
    const finalW = paneDrag.nextW;
    cleanupDrag();
    if (pane === "left") applyLeftPaneWidth(finalW, true);
    else applyDockPaneWidth(finalW, true);
    document.querySelectorAll('[data-pane="' + pane + '"].pane-resizer').forEach((el) => configurePaneHandle(el, pane));
  };
  const onDragCancel = (ev) => {
    if (!paneDrag || (ev && ev.pointerId !== undefined && ev.pointerId !== paneDrag.pointerId)) return;
    cleanupDrag();
  };
  const onDragKeyDown = (ev) => {
    if (!paneDrag || ev.key !== "Escape") return;
    ev.preventDefault();
    ev.stopPropagation();
    cleanupDrag();
  };

  let lastHandleTap = null;
  document.addEventListener("pointerdown", (ev) => {
    const handle = ev.target?.closest?.(".pane-resizer");
    if (!handle || ev.button !== 0 || paneDrag) return;
    const pane = handle.dataset.pane;
    if (pane !== "left" && pane !== "right") return;
    if (pane === "left" && window.innerWidth <= 1000) return;
    ev.preventDefault();
    if (lastHandleTap && lastHandleTap.pane === pane
      && ev.timeStamp - lastHandleTap.time < 400
      && Math.abs(ev.clientX - lastHandleTap.x) < 8) {
      lastHandleTap = null;
      resetPaneWidth(pane);
      return;
    }
    lastHandleTap = { pane, time: ev.timeStamp, x: ev.clientX };
    const boxRect = (handle.parentElement || handle).getBoundingClientRect();
    const startW = pane === "left" ? currentLeftPaneW : currentDockPaneW;
    const midArea = document.getElementById("chat-area");
    const leftEdgeX = pane === "left" && midArea ? midArea.getBoundingClientRect().left : boxRect.right;
    paneDrag = {
      pane,
      pointerId: ev.pointerId,
      startX: ev.clientX,
      startW,
      nextW: startW,
      leftExtraPx: pane === "left" ? leftEdgeX - boxRect.left - startW : 0,
      rafId: 0,
      handleEl: handle,
    };
    ghostEl.classList.toggle("for-left", pane === "left");
    ghostEl.classList.toggle("for-right", pane === "right");
    if (pane === "left") {
      ghostEl.style.left = boxRect.left + "px";
      ghostEl.style.right = "auto";
    } else {
      ghostEl.style.left = "auto";
      ghostEl.style.right = Math.round(window.innerWidth - boxRect.right) + "px";
    }
    ghostEl.style.top = Math.round(boxRect.top) + "px";
    ghostEl.style.height = Math.round(boxRect.height) + "px";
    document.body.classList.add("pane-resizing");
    handle.classList.add("is-dragging");
    ghostEl.classList.add("is-visible");
    paintGuide();
    try { document.body.setPointerCapture(ev.pointerId); } catch (e) { /* ignore */ }
    window.addEventListener("pointermove", onDragMove, true);
    window.addEventListener("pointerup", onDragUp, true);
    window.addEventListener("pointercancel", onDragCancel, true);
    window.addEventListener("keydown", onDragKeyDown, true);
  });
  document.addEventListener("keydown", (ev) => {
    if (paneDrag) return;
    const handle = ev.target?.closest?.(".pane-resizer");
    if (!handle) return;
    const pane = handle.dataset.pane;
    if (ev.key === "Home") {
      ev.preventDefault();
      resetPaneWidth(pane);
      return;
    }
    if (ev.key !== "ArrowLeft" && ev.key !== "ArrowRight") return;
    ev.preventDefault();
    const step = ev.key === "ArrowLeft" ? -16 : 16;
    if (pane === "left") applyLeftPaneWidth(currentLeftPaneW + step, true);
    else applyDockPaneWidth(currentDockPaneW - step, true);
    document.querySelectorAll('[data-pane="' + pane + '"].pane-resizer').forEach((el) => configurePaneHandle(el, pane));
  });
}

const DOCK_KEY = "session-trail.dock";
const dockState = { open: false, tab: "work" };
const DOCK_TABS = ["work", "git", "subagents", "usage", "activity"];
let dockExplicitPref = false;

function loadDockState() {
  // 未显式开关过 Dock：默认跟随窗口当前宽度；窗口常先 1280 创建后被最大化，resize 监听会在放大后补齐默认展开。
  // 一旦用户显式开关过（localStorage 存在 open 布尔值），永久尊重其选择，不再随缩放强改。
  dockExplicitPref = false;
  dockState.open = window.innerWidth >= 1360;
  dockState.tab = "work";
  try {
    const raw = window.localStorage.getItem(DOCK_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed.open === "boolean") {
      dockExplicitPref = true;
      dockState.open = parsed.open;
    }
    let tab = parsed.tab === "todos" || parsed.tab === "plan" ? "work" : parsed.tab;
    if (!DOCK_TABS.includes(tab)) tab = "work";
    dockState.tab = tab;
  } catch (error) { /* 隐私模式或损坏 JSON：保留默认 */ }
}

function saveDockState() {
  dockExplicitPref = true;
  try {
    window.localStorage.setItem(DOCK_KEY, JSON.stringify({ open: dockState.open, tab: dockState.tab }));
  } catch (error) { /* 隐私模式：不持久化 */ }
}

function toggleDock() {
  dockState.open = !dockState.open;
  saveDockState();
  renderDock();
}

function renderDock() {
  const host = document.getElementById("chat-dock");
  const area = document.getElementById("chat-area");
  const toggle = document.getElementById("chat-dock-toggle");
  if (!host || !area) return;
  const thread = chatState.activeThread;
  const available = chatState.mode === "thread" && Boolean(thread);
  if (toggle) {
    toggle.hidden = !available;
    toggle.classList.toggle("is-on", dockState.open && available);
    toggle.setAttribute("aria-expanded", String(dockState.open && available));
    toggle.title = t("dock.toggle");
  }
  if (!available || !dockState.open) {
    host.hidden = true;
    area.classList.remove("has-dock");
    return;
  }
  host.hidden = false;
  area.classList.add("has-dock");
  host.replaceChildren();
  const bar = element("div", "chat-dock-bar");
  const tabs = element("div", "chat-dock-tabs");
  tabs.setAttribute("role", "tablist");
  for (const [key, label] of [
    ["work", t("dock.tab_work")],
    ["git", t("dock.tab_git")],
    ["subagents", t("dock.tab_subagents")],
    ["usage", t("dock.tab_usage")],
    ["activity", t("dock.tab_activity")],
  ]) {
    const btn = element("button", "chat-dock-tab" + (dockState.tab === key ? " is-active" : ""), label);
    btn.dataset.tab = key;
    btn.type = "button";
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", String(dockState.tab === key));
    btn.id = `dock-tab-${key}`;
    btn.setAttribute("aria-controls", "chat-dock-panel");
    btn.tabIndex = dockState.tab === key ? 0 : -1;
    btn.title = key === "git" ? t("dock.git_history") : label;
    btn.addEventListener("click", () => {
      dockState.tab = key;
      saveDockState();
      renderDock();
    });
    tabs.append(btn);
  }
  const closeBtn = element("button", "button-icon chat-dock-close");
  closeBtn.id = "chat-dock-close";
  closeBtn.type = "button";
  closeBtn.setAttribute("aria-label", t("dock.close"));
  closeBtn.title = t("dock.close");
  closeBtn.append(iconNode("x"));
  closeBtn.addEventListener("click", () => toggleDock());
  bar.append(tabs, closeBtn);
  const body = element("div", "chat-dock-body");
  body.id = "chat-dock-panel";
  body.setAttribute("role", "tabpanel");
  body.setAttribute("aria-labelledby", `dock-tab-${dockState.tab}`);
  host.append(bar, body);
  const dockRz = element("div", "pane-resizer dock-resizer");
  dockRz.dataset.pane = "right";
  configurePaneHandle(dockRz, "right");
  host.append(dockRz);
  if (dockState.tab === "work") renderDockWork(body, thread);
  else if (dockState.tab === "git") renderDockGit(body, thread);
  else if (dockState.tab === "subagents") renderDockSubagents(body, thread);
  else if (dockState.tab === "usage") renderDockUsage(body, thread);
  else renderDockActivity(body, thread);
}

// ---- agent 上报的执行计划（ACP v2 plan_update / plan_removed）----
// 计划是活状态：agent 每次上报都整体替换该 planId 的计划，所以界面按需重拉。

function planStatusText(status) {
  const key = `dock.plan_status_${status}`;
  const translated = t(key);
  return translated === key ? String(status || "") : translated;
}

function planPriorityText(priority) {
  const key = `dock.plan_priority_${priority}`;
  const translated = t(key);
  return translated === key ? "" : translated;
}

function renderPlanCard(plan) {
  const card = element("div", "chat-dock-plan");
  const head = element("div", "chat-dock-plan-head");
  head.append(element("span", "chat-dock-plan-title", t("dock.plan_title")));
  card.append(head);
  const kind = String(plan?.kind || "items");
  if (kind === "markdown" && plan?.content) {
    card.append(element("pre", "chat-dock-plan-md", String(plan.content)));
    return card;
  }
  const entries = Array.isArray(plan?.entries) ? plan.entries : [];
  if (!entries.length) {
    card.append(element("p", "chat-dock-empty", t("dock.empty_plan")));
    return card;
  }
  const list = element("div", "chat-dock-list");
  for (const entry of entries) {
    const status = String(entry?.status || "");
    const row = element("div", "chat-dock-row" + (status === "completed" ? " is-done" : ""));
    const tags = [planStatusText(status)];
    const priority = planPriorityText(entry?.priority);
    if (priority) tags.push(priority);
    row.append(
      element("span", "chat-dock-row-text", String(entry?.content || "")),
      element("span", "chat-dock-row-status", tags.join(" · ")),
    );
    list.append(row);
  }
  card.append(list);
  return card;
}

async function renderDockPlanSection(container, thread) {
  const threadId = thread?.id;
  if (!threadId) {
    container.append(element("p", "chat-dock-empty", t("dock.empty_plan")));
    return;
  }
  const holder = element("div", "chat-dock-list");
  container.append(holder);
  holder.append(element("p", "chat-dock-hint", t("dock.loading")));
  let plans = Array.isArray(thread.plan) ? thread.plan : [];
  try {
    const result = await api(`/api/chat/plan?thread_id=${encodeURIComponent(threadId)}`);
    if (Array.isArray(result.plans)) plans = result.plans;
  } catch (error) {
    // 用线程载荷里的兜底（agent 没上报就是没有计划，别编）
  }
  if (!holder.isConnected) return; // 期间用户切走了
  holder.replaceChildren();
  if (!plans.length) {
    holder.append(element("p", "chat-dock-empty", t("dock.empty_plan")));
    return;
  }
  for (const plan of plans) holder.append(renderPlanCard(plan));
}

// ---- agent 登记的子会话（ACP v2 subagent_update）----
// 子会话是 agent 自己开的子 session：标题、状态、工作目录都是 agent 报的，
// 我们只是如实显示——没登记就没有，不编。

function subagentStateText(child) {
  const phase = child?.phase;
  if (!phase) return t("dock.subagent_state_unreported");
  const key = `dock.subagent_state_${phase}`;
  const translated = t(key);
  return translated === key ? String(phase) : translated;
}

function renderSubagentCard(child) {
  const card = element("div", "chat-dock-plan");
  const head = element("div", "chat-dock-plan-head");
  head.append(element("span", "chat-dock-plan-title", String(child?.title || child?.session_id || "")));
  card.append(head);
  const meta = [subagentStateText(child)];
  if (child?.description) meta.push(String(child.description));
  card.append(element("p", "chat-dock-hint", meta.join(" · ")));
  if (child?.cwd) {
    card.append(element("p", "chat-dock-hint", t("dock.subagent_cwd", { path: String(child.cwd) })));
  }
  const tools = Array.isArray(child?.tools) ? child.tools : [];
  if (tools.length) {
    const list = element("div", "chat-dock-list");
    for (const tool of tools) {
      list.append(element("div", "chat-dock-row", String(tool?.label || tool?.id || "")));
    }
    card.append(list);
  }
  const preview = String(child?.preview || "").trim();
  if (preview) {
    card.append(element("pre", "chat-dock-plan-md", preview.slice(0, 2000)));
  }
  // 子会话自己的计划：父会话的「计划」页是父的，子计划不能顶替它
  const plans = Array.isArray(child?.plans) ? child.plans : [];
  for (const plan of plans) {
    const entries = Array.isArray(plan?.entries) ? plan.entries : [];
    if (!entries.length) continue;
    const list = element("div", "chat-dock-list");
    for (const entry of entries) {
      list.append(
        element("div", "chat-dock-row", String(entry?.content || "")),
      );
    }
    card.append(list);
  }
  // 子会话收到的会话间消息：记在子会话上，不混进父会话正文
  const messages = Array.isArray(child?.messages) ? child.messages : [];
  for (const message of messages) {
    card.append(element("p", "chat-dock-hint", String(message)));
  }
  return card;
}

async function renderDockSubagents(body, thread) {
  const threadId = thread?.id;
  if (!threadId) {
    body.append(element("p", "chat-dock-empty", t("dock.empty_subagents")));
    return;
  }
  const holder = element("div", "chat-dock-list");
  body.append(holder);
  holder.append(element("p", "chat-dock-hint", t("dock.loading")));
  let children = Array.isArray(thread.subagents) ? thread.subagents : [];
  try {
    const result = await api(`/api/chat/subagents?thread_id=${encodeURIComponent(threadId)}`);
    if (Array.isArray(result.subagents)) children = result.subagents;
  } catch (error) {
    // 用线程载荷里的兜底（agent 没登记就是没有子会话，别编）
  }
  if (!holder.isConnected) return; // 期间用户切走了
  holder.replaceChildren();
  if (!children.length) {
    holder.append(element("p", "chat-dock-empty", t("dock.empty_subagents")));
    return;
  }
  for (const child of children) holder.append(renderSubagentCard(child));
}

function partitionDockTasks(tasks) {
  const active = [], done = [];
  for (const task of Array.isArray(tasks) ? tasks : []) {
    if (task?.status === "done") done.push(task);
    else active.push(task);
  }
  return { active, done };
}

function makeDockTaskRow(task) {
  const row = element("div", "chat-dock-row" + (task.status === "done" ? " is-done" : ""));
  row.append(
    element("span", "chat-dock-row-text", task.text || ""),
    element("span", "chat-dock-row-status", t(`project.task_st_${task.status || "todo"}`)),
  );
  return row;
}

const GIT_LANE_COLORS = ["#2563eb", "#0f766e", "#7c3aed", "#d97706", "#dc2626", "#db2777", "#0891b2", "#65a30d"];

function layoutCommitGraph(commits, options = {}) {
  const list = Array.isArray(commits) ? commits : [];
  const rowH = Number(options.rowH) || 44;
  const colW = Number(options.colW) || 14;
  const padX = Number(options.padX) || 12;
  // 每个泳道槽位 { hash, color } | null：当前行的父提交占用未来行该泳道。
  const lanes = [];
  let colorSeq = 0;
  const freshColor = () => {
    // 尽量挑选当前活跃泳道未使用的颜色，保证同时可见的分支线颜色互不相同
    const activeColors = new Set(lanes.filter(Boolean).map((sl) => sl.color));
    for (let tries = 0; tries < GIT_LANE_COLORS.length; tries++) {
      const c = GIT_LANE_COLORS[colorSeq++ % GIT_LANE_COLORS.length];
      if (!activeColors.has(c)) return c;
    }
    return GIT_LANE_COLORS[colorSeq++ % GIT_LANE_COLORS.length];
  };
  const nodes = [];
  const posByHash = new Map();
  const pending = [];
  let maxLane = 0;

  for (let r = 0; r < list.length; r++) {
    const c = list[r] || {};
    const hash = String(c.hash || "");
    const parents = Array.isArray(c.parents) ? c.parents.map(String).filter(Boolean) : [];
    let lane = lanes.findIndex((sl) => sl && sl.hash === hash);
    let color;
    if (lane >= 0) {
      color = lanes[lane].color;
    } else {
      lane = lanes.findIndex((sl) => sl === null);
      if (lane < 0) { lane = lanes.length; lanes.push(null); }
      color = freshColor();
    }
    const node = {
      hash,
      lane,
      x: padX + lane * colW,
      y: r * rowH + rowH / 2,
      r: parents.length > 1 ? 4.6 : 3.8,
      head: Array.isArray(c.refs) && c.refs.some((r) => r && r.kind === "head"),
      color,
    };
    nodes.push(node);
    if (!posByHash.has(hash)) posByHash.set(hash, node);
    maxLane = Math.max(maxLane, lane);

    // 先释放当前节点占位，再为各父提交分配目标泳道。
    lanes[lane] = null;
    parents.forEach((ph, pi) => {
      let targetLane = lanes.findIndex((sl) => sl && sl.hash === ph);
      let targetColor;
      if (targetLane >= 0) {
        targetColor = lanes[targetLane].color;
      } else if (pi === 0 && lanes[lane] === null) {
        targetLane = lane;
        targetColor = color; // 第一父提交沿当前泳道同色向下延续
      } else {
        targetLane = lanes.findIndex((sl) => sl === null);
        if (targetLane < 0) { targetLane = lanes.length; lanes.push(null); }
        targetColor = freshColor();
      }
      lanes[targetLane] = { hash: ph, color: targetColor };
      maxLane = Math.max(maxLane, targetLane);
      pending.push({ targetHash: ph, lane: targetLane, x1: node.x, y1: node.y, color: pi === 0 ? color : targetColor });
    });
  }

  const height = Math.max(rowH, list.length * rowH);
  const edges = pending.map((e) => {
    const pn = posByHash.get(e.targetHash);
    return {
      x1: e.x1,
      y1: e.y1,
      x2: pn ? pn.x : padX + e.lane * colW,
      y2: pn ? pn.y : height + 8, // 父提交尚未加载（分页边界）画向下延伸的桩线
      color: e.color,
      stub: !pn,
    };
  });
  const width = Math.max(padX * 2 + colW, padX * 2 + (maxLane + 1) * colW);
  return { nodes, edges, width, height, rowH };
}

function buildCommitGraphSvg(layout) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("class", "git-graph-svg");
  svg.setAttribute("width", String(layout.width));
  svg.setAttribute("height", String(layout.height));
  svg.setAttribute("viewBox", `0 0 ${layout.width} ${layout.height}`);
  const rootStyle = getComputedStyle(document.documentElement);
  const cardStroke = rootStyle.getPropertyValue("--card").trim() || "#ffffff";
  const headRingColor = "#e11d48";
  const linesG = document.createElementNS(ns, "g");
  for (const e of layout.edges) {
    const path = document.createElementNS(ns, "path");
    const midY = (e.y1 + e.y2) / 2;
    path.setAttribute("d", `M ${e.x1} ${e.y1} C ${e.x1} ${midY}, ${e.x2} ${midY}, ${e.x2} ${e.y2}`);
    path.setAttribute("fill", "none");
    path.setAttribute("stroke", e.color);
    path.setAttribute("stroke-width", "1.6");
    linesG.append(path);
  }
  const dotsG = document.createElementNS(ns, "g");
  for (const n of layout.nodes) {
    if (n.head) {
      const halo = document.createElementNS(ns, "circle");
      halo.setAttribute("class", "git-head-ring-halo");
      halo.setAttribute("cx", String(n.x));
      halo.setAttribute("cy", String(n.y));
      halo.setAttribute("r", String(n.r + 4.6));
      halo.setAttribute("fill", "none");
      halo.setAttribute("stroke", cardStroke);
      halo.setAttribute("stroke-width", "4.5");
      dotsG.append(halo);
      const ring = document.createElementNS(ns, "circle");
      ring.setAttribute("class", "git-head-ring");
      ring.setAttribute("cx", String(n.x));
      ring.setAttribute("cy", String(n.y));
      ring.setAttribute("r", String(n.r + 4.4));
      ring.setAttribute("fill", "none");
      ring.setAttribute("stroke", headRingColor); ring.setAttribute("stroke-width", "2.4");
      dotsG.append(ring);
    }
    const circle = document.createElementNS(ns, "circle");
    circle.setAttribute("cx", String(n.x));
    circle.setAttribute("cy", String(n.y));
    circle.setAttribute("r", String(n.r));
    circle.setAttribute("fill", n.color);
    circle.setAttribute("stroke", cardStroke);
    circle.setAttribute("stroke-width", "1.4");
    dotsG.append(circle);
  }
  svg.append(linesG, dotsG);
  return svg;
}

const gitDockView = { all: false };

function renderDockGit(container, thread) {
  const workdir = thread?.workdir || thread?.project_root || "";
  const threadId = thread?.id || "";
  const root = element("div", "git-dock-root");
  const bar = element("div", "git-dock-toolbar");
  const branchPill = element("span", "git-branch-pill", thread ? "…" : "");
  const controls = element("div", "git-dock-controls");
  const allBtn = element("button", "chip-toggle git-all-toggle", t("dock.git_all_branches"));
  allBtn.type = "button";
  allBtn.setAttribute("aria-pressed", String(gitDockView.all));
  allBtn.classList.toggle("is-on", gitDockView.all);
  const refreshBtn = element("button", "chip-toggle git-refresh-btn");
  refreshBtn.type = "button";
  refreshBtn.title = t("header.refresh");
  refreshBtn.setAttribute("aria-label", t("header.refresh"));
  refreshBtn.append(iconNode("refresh"));
  controls.append(allBtn, refreshBtn);
  bar.append(branchPill, controls);
  const content = element("div", "git-dock-content");
  root.append(bar, content);
  container.replaceChildren(root);

  let commits = [];
  let hasMore = false;
  let notRepo = false;
  let loading = false;
  let loadSeq = 0;
  let headScrolled = false;

  const renderContent = () => {
    content.replaceChildren();
    allBtn.classList.toggle("is-on", gitDockView.all);
    allBtn.setAttribute("aria-pressed", String(gitDockView.all));
    branchPill.textContent = branchPill.dataset.branch || thread?.branch || "";
    if (loading && !commits.length) {
      content.append(element("p", "chat-dock-hint", t("dock.loading")));
      return;
    }
    if (notRepo) {
      content.append(element("p", "chat-dock-empty", t("dock.git_not_repo")));
      return;
    }
    if (!commits.length) {
      content.append(element("p", "chat-dock-empty", t("dock.git_empty")));
      return;
    }
    const layout = layoutCommitGraph(commits);
    const wrap = element("div", "git-graph-wrap");
    const svg = buildCommitGraphSvg(layout);
    svg.style.position = "absolute";
    svg.style.left = "0";
    svg.style.top = "0";
    svg.style.pointerEvents = "none";
    svg.style.zIndex = "2";
    const list = element("div", "git-commit-list");
    let headRow = null;
    commits.forEach((c) => {
      const allRefs = Array.isArray(c.refs) ? c.refs : [];
      const isHeadCommit = allRefs.some((r) => r && r.kind === "head");
      const row = element("div", "git-commit-row" + (isHeadCommit ? " is-head-commit" : ""));
      if (isHeadCommit && !headRow) headRow = row;
      row.dataset.hash = c.hash || "";
      row.style.height = layout.rowH + "px";
      row.style.paddingLeft = (layout.width + 8) + "px";
      const refs = allRefs.slice(0, 4);
      const line1 = element("div", "git-row-line1");
      for (const ref of refs) {
        const kind = ref.kind === "tag" || ref.kind === "head" ? ref.kind : "branch";
        const badge = element("span", "git-ref-badge kind-" + kind, String(ref.label || ""));
        badge.title = String(ref.label || "");
        line1.append(badge);
      }
      const subj = element("span", "git-row-subject", String(c.subject || ""));
      line1.append(subj);
      const shortHash = String(c.hash || "").slice(0, 7);
      let timeText = "";
      if (Number(c.timestamp) > 0) {
        try { timeText = formatTime(new Date(Number(c.timestamp) * 1000).toISOString()); } catch (e) { timeText = ""; }
      }
      const metaText = [shortHash, c.author || "", timeText].filter(Boolean).join(" · ");
      const line2 = element("div", "git-row-meta", metaText);
      const refText = (Array.isArray(c.refs) ? c.refs : []).map((r) => r.label).filter(Boolean).join(", ");
      row.title = [c.subject || "", `${c.author || ""} · ${timeText}`, c.hash || "", refText].filter(Boolean).join("\n");
      row.append(line1, line2);
      list.append(row);
    });
    wrap.append(svg, list);
    content.append(wrap);
    if (!headScrolled && headRow) {
      headScrolled = true;
      const target = headRow;
      requestAnimationFrame(() => { if (root.isConnected) target.scrollIntoView({ block: "nearest", inline: "nearest" }); });
    }
    if (hasMore) {
      const more = element("button", "chip-toggle git-load-more", t("chat.threads_load_more"));
      more.type = "button";
      more.disabled = loading;
      more.addEventListener("click", () => load(true));
      content.append(more);
    }
  };

  const load = async (append) => {
    if (loading) return;
    loading = true;
    const reqId = ++loadSeq;
    renderContent();
    try {
      const offset = append ? commits.length : 0;
      const data = await api(`/api/git/log?path=${encodeURIComponent(workdir)}&limit=80&offset=${offset}&all=${gitDockView.all ? 1 : 0}`);
      if (reqId !== loadSeq || !root.isConnected || chatState.activeThread?.id !== threadId || dockState.tab !== "git") return;
      notRepo = Boolean(data.not_repo);
      const pageItems = Array.isArray(data.commits) ? data.commits : [];
      if (append) {
        const seen = new Set(commits.map((c) => c.hash));
        commits = [...commits, ...pageItems.filter((c) => c && !seen.has(c.hash))];
      } else {
        commits = pageItems.filter(Boolean);
      }
      hasMore = Boolean(data.has_more);
      branchPill.dataset.branch = data.branch || "HEAD";
      branchPill.textContent = branchPill.dataset.branch;
    } catch (error) {
      if (reqId !== loadSeq || !root.isConnected) return;
      if (!append) commits = [];
      notRepo = false;
      hasMore = false;
      content.replaceChildren(element("p", "chat-dock-empty", t("dock.git_load_failed")));
      loading = false;
      return;
    } finally {
      if (reqId === loadSeq) loading = false;
    }
    if (reqId !== loadSeq || !root.isConnected) return;
    renderContent();
  };

  allBtn.addEventListener("click", () => {
    gitDockView.all = !gitDockView.all;
    commits = [];
    notRepo = false;
    load(false).catch(() => {});
  });
  refreshBtn.addEventListener("click", () => {
    load(false).catch(() => {});
  });
  load(false).catch(() => {});
}

function renderDockWork(body, thread) {
  body.replaceChildren();
  const planSection = element("section", "chat-dock-section");
  planSection.append(element("h3", "chat-dock-section-title", t("dock.work_plan_section")));
  const planHolder = element("div", "dock-work-plan-body");
  planSection.append(planHolder);

  const tasksSection = element("section", "chat-dock-section");
  tasksSection.append(element("h3", "chat-dock-section-title", t("dock.work_tasks_section")));
  const tasksHolder = element("div", "dock-work-tasks-body");
  tasksSection.append(tasksHolder);

  body.append(planSection, tasksSection);
  renderDockPlanSection(planHolder, thread).catch(() => {});
  renderDockTasksSection(tasksHolder, thread).catch(() => {});
}

// 项目 TASKS.md 的只读聚合视图：未完成直接列出，已完成收进默认折叠 details。
async function renderDockTasksSection(container, thread) {
  const threadId = thread?.id || "";
  const prevDetails = container.querySelector(".dock-done-tasks");
  const keepOpen = Boolean(prevDetails?.open && prevDetails.dataset.threadId === threadId);
  const root = thread?.project_root;
  if (!root) {
    container.replaceChildren(element("p", "chat-dock-empty", t("dock.empty_todos")));
    return;
  }
  container.replaceChildren(element("p", "chat-dock-hint", t("dock.loading")));
  try {
    const result = await api(`/api/projects/tasks?root_path=${encodeURIComponent(root)}`);
    if (!container.isConnected) return;
    container.replaceChildren(element("p", "chat-dock-source", t("dock.todos_source")));
    if (result.enabled === false) {
      container.append(element("p", "chat-dock-empty", t("dock.todos_disabled")));
      return;
    }
    const tasks = Array.isArray(result.tasks) ? result.tasks : [];
    if (!tasks.length) {
      container.append(element("p", "chat-dock-empty", t("dock.empty_todos")));
      const jump = element("button", "chip-toggle dock-open-tasks-btn", t("dock.open_project_tasks"));
      jump.type = "button";
      jump.addEventListener("click", () => { openProject(root, { tab: "memory" }).catch(() => {}); });
      container.append(jump);
      return;
    }
    const counts = result.counts || {};
    container.append(element("p", "chat-dock-hint", t("dock.todos_summary", {
      todo: counts.todo || 0,
      done: counts.done || 0,
      blocked: counts.blocked || 0,
    })));
    const { active, done } = partitionDockTasks(tasks);
    if (active.length) {
      const list = element("div", "chat-dock-list dock-active-list");
      for (const task of active) list.append(makeDockTaskRow(task));
      container.append(list);
    } else if (done.length) {
      container.append(element("p", "chat-dock-empty", t("dock.all_tasks_done")));
    }
    if (done.length) {
      const details = element("details", "dock-done-tasks");
      details.dataset.threadId = threadId;
      details.open = keepOpen;
      details.append(element("summary", "", t("dock.done_tasks", { n: done.length })));
      const doneList = element("div", "chat-dock-list");
      for (const task of done) doneList.append(makeDockTaskRow(task));
      details.append(doneList);
      container.append(details);
    }
  } catch (error) {
    if (!container.isConnected) return;
    container.replaceChildren(element("p", "chat-dock-empty", t("dock.todos_unavailable")));
  }
}

// 用量：只呈现 agent 明确上报的数字——没有就整条说明，绝不显示假上限
function renderDockUsage(body, thread) {
  const usage = thread?.usage;
  const used = usage && usage.used != null ? Number(usage.used) : null;
  const size = usage && usage.size != null ? Number(usage.size) : null;
  if (used == null && size == null) {
    body.append(element("p", "chat-dock-empty", t("dock.empty_usage")));
    return;
  }
  const rows = element("div", "chat-dock-list");
  if (used != null) {
    const row = element("div", "chat-dock-row");
    row.append(
      element("span", "chat-dock-row-text", t("dock.usage_used")),
      element("span", "chat-dock-row-status", formatTokenCount(used)),
    );
    rows.append(row);
  }
  if (size != null && size > 0) {
    const row = element("div", "chat-dock-row");
    row.append(
      element("span", "chat-dock-row-text", t("dock.usage_total")),
      element("span", "chat-dock-row-status", formatTokenCount(size)),
    );
    rows.append(row);
    if (used != null) {
      const percent = Math.max(0, Math.min(100, Math.round((used / size) * 100)));
      const bar = element("span", "chat-usage-bar");
      bar.setAttribute("role", "meter");
      bar.setAttribute("aria-valuenow", String(percent));
      bar.setAttribute("aria-valuemin", "0");
      bar.setAttribute("aria-valuemax", "100");
      const fill = element("span", "chat-usage-fill");
      fill.style.width = `${percent}%`;
      bar.append(fill);
      rows.append(bar);
    }
  }
  body.append(rows);
}

// 后台：回合外仍在跑的工具（子代理 / Bash 等），沿用输入框上方横幅的图标与状态口径
function renderDockActivity(body, thread) {
  const activity = thread?.id ? chatState.activity?.[thread.id] : null;
  const tools = activity && Array.isArray(activity.tools) ? activity.tools.filter(Boolean) : [];
  if (!activity || !activity.active || !tools.length) {
    body.append(element("p", "chat-dock-empty", t("dock.empty_activity")));
    return;
  }
  const list = element("div", "chat-dock-list");
  for (const tool of tools) {
    const row = element("div", "chat-dock-tool");
    const title = isBgSubagent(tool) ? bgSubagentLabel(tool) : cleanBgToolTitle(tool.title);
    row.append(
      iconNode(bgToolIcon(tool)),
      element("span", "chat-dock-tool-title", title || t("chat.step_tool")),
      element("span", "chat-dock-tool-status", bgToolStatusBadge(tool, false).text),
    );
    list.append(row);
  }
  if (!list.children.length) {
    body.append(element("p", "chat-dock-empty", t("dock.empty_activity")));
    return;
  }
  body.append(list);
}

// ---- 项目中心工作台 ----

const projectState = {
  enabled: false,
  projects: [],
  hiddenProjects: [],
  treeCollapsed: {},
  sidebarConvByRoot: {},
  sidebarConvTotal: {},
  sidebarShowAll: {},
  sidebarConvInflight: {},
  inbox: { thread_count: 0, approvals_pending: 0, background_count: 0 },
  memoryEnabled: true,
  selectedRoot: null,
  tab: "threads",
  memoryTab: "PROJECT.md",
  memoryFiles: [],
  memoryEditing: false,
  agentIndex: null,
  agentIndexSupported: false,
  tasks: [],
  taskCounts: { todo: 0, done: 0, blocked: 0 },
  tasksEnabled: true,
  organizing: false,
};

function applyProjectSidebarLabels() {
  const heading = document.getElementById("threads-heading");
  const empty = document.getElementById("threads-empty");
  const addBtn = document.getElementById("project-add");
  if (heading) heading.textContent = t(projectState.enabled ? "project.heading" : "chat.threads");
  if (empty) empty.textContent = t(projectState.enabled ? "project.empty" : "chat.threads_empty");
  if (addBtn) addBtn.hidden = !projectState.enabled;
}

async function loadProjects() {
  if (!projectState.enabled) return;
  let result;
  try {
    result = await api("/api/projects");
  } catch (error) {
    return;
  }
  projectState.projects = result.projects || [];
  projectState.hiddenProjects = result.hidden_projects || [];
  projectState.inbox = result.inbox || projectState.inbox;
  if (typeof result.memory_enabled === "boolean") projectState.memoryEnabled = result.memory_enabled;
  renderProjectArchivePanel();
  renderProjectHiddenPanel();
  renderThreadList();
}

function renderProjectHiddenPanel() {
  const list = document.getElementById("project-hidden-list");
  if (!list) return;
  const items = projectState.hiddenProjects || [];
  list.replaceChildren();
  for (const item of items) {
    const row = element("div", "hidden-row");
    const main = element("div", "hidden-main");
    main.append(
      element("span", "hidden-title", item.name),
      element("span", "hidden-meta", item.root_path),
    );
    const actions = element("span", "hidden-actions");
    const restore = element("button", "text-button hidden-restore", t("project.restore_item"));
    restore.type = "button";
    restore.addEventListener("click", async () => {
      restore.disabled = true;
      try {
        await api("/api/projects/delete", {
          method: "POST",
          body: JSON.stringify({ root_path: item.root_path, hidden: false }),
        });
        await Promise.all([loadProjects(), loadChatThreads()]);
        showToast(t("project.restored_ok"));
      } catch (error) {
        restore.disabled = false;
        showToast(error.payload?.message || t("project.save_failed"));
      }
    });
    const delDisk = element("button", "text-button hidden-restore row-delete-btn", t("project.delete_from_disk"));
    delDisk.type = "button";
    delDisk.title = item.root_path;
    delDisk.addEventListener("click", () => deleteProjectFromDiskFlow(item.root_path, item.name).catch(() => {}));
    actions.append(restore, delDisk);
    row.append(main, actions);
    list.append(row);
  }
  syncRecoveryPanelVisibility();
}

function renderProjectArchivePanel() {
  const list = document.getElementById("project-archive-list");
  if (!list) return;
  const archived = projectState.projects.filter((p) => p.archived);
  list.replaceChildren();
  for (const project of archived) {
    const row = element("div", "hidden-row");
    const main = element("button", "hidden-main");
    main.type = "button";
    main.title = project.root_path;
    main.append(
      element("span", "hidden-title", project.name),
      element("span", "hidden-meta", project.root_path),
    );
    main.addEventListener("click", () => openProject(project.root_path).catch(() => {}));
    const actions = element("span", "hidden-actions");
    const restore = element("button", "text-button hidden-restore", t("project.unarchive"));
    restore.type = "button";
    restore.addEventListener("click", () => updateProjectMeta(project.root_path, { archived: false }).catch(() => {}));
    const delDisk = element("button", "text-button hidden-restore row-delete-btn", t("project.delete_from_disk"));
    delDisk.type = "button";
    delDisk.title = project.root_path;
    delDisk.addEventListener("click", () => deleteProjectFromDiskFlow(project.root_path, project.name).catch(() => {}));
    actions.append(restore, delDisk);
    row.append(main, actions);
    list.append(row);
  }
  syncRecoveryPanelVisibility();
}

function projectThreadsFor(root) {
  return chatState.threads.filter((thread) =>
    root === "none" ? !thread.project_root : thread.project_root === root,
  );
}

function findWorktreeChild(root) {
  for (const p of projectState.projects) {
    for (const w of p.worktrees || []) {
      if (w.root_path === root) return { parent: p, child: w };
    }
  }
  return null;
}

function worktreeBranchLabel(w) {
  return w?.branch || `${t("project.wt_detached")} · ${(w?.head || "").slice(0, 8)}`;
}

function workspaceProjectInfo(root) {
  const top = projectState.projects.find((p) => p.root_path === root);
  if (top) return top;
  const found = findWorktreeChild(root);
  if (found) {
    const { parent, child } = found;
    return {
      root_path: root,
      name: `${parent.name} / ${worktreeBranchLabel(child)}`,
      alias: null,
      git_branch: child.branch || null,
      pinned: false,
      archived: false,
      default_source: null,
      thread_count: child.thread_count,
      session_count: child.session_count,
      worktree_parent: parent.root_path,
      is_worktree_child: true,
    };
  }
  return null;
}

function projectDisplayName(root) {
  if (root === "none") return t("project.inbox");
  const info = workspaceProjectInfo(root);
  if (info) return info.name;
  const tail = String(root || "").replace(/\/+$/, "").split("/").pop();
  return tail || root || "";
}

function projectMenuEntries(project, { includeOpenActions = true } = {}) {
  if (!project) return [];
  const root = project.root_path;
  const manage = [
    {
      label: project.pinned ? t("project.unpin") : t("project.pin"),
      run: () => updateProjectMeta(root, { pinned: !project.pinned }).catch(() => {}),
    },
    { label: t("project.rename"), run: () => openProjectNameDialog(project) },
    {
      label: project.archived ? t("project.unarchive") : t("project.archive"),
      run: () => {
        if (project.archived) updateProjectMeta(root, { archived: false }).catch(() => {});
        else archiveProjectByRoot(root).catch(() => {});
      },
    },
    { label: t("project.delete_project"), run: () => deleteProjectByRoot(root, project.name).catch(() => {}) },
  ];
  if (!includeOpenActions) return manage;
  return [
    { label: t("project.open_in_fm"), run: () => openProjectDirInFileManager(root).catch(() => {}) },
    manage[0],
    manage[1],
    { label: t("project.new_worktree"), run: () => openNewWorktreeDialog(root).catch(() => {}) },
    manage[2],
    manage[3],
  ];
}

function worktreeMenuEntries(parent, wt) {
  return [
    { label: t("chat.new"), run: () => startNewThreadInProject(wt.root_path) },
    { label: t("project.open_in_fm"), run: () => openProjectDirInFileManager(wt.root_path).catch(() => {}) },
    { label: t("project.remove_worktree"), run: () => removeWorktreeFlow(parent.root_path, wt.root_path).catch(() => {}) },
  ];
}

function makeProjectSidebarItem(opts) {
  const item = element("div", "thread-item project-item" + (opts.isInbox ? " is-inbox" : ""));
  item.tabIndex = 0;
  item.setAttribute("role", "button");
  item.dataset.projectRoot = opts.root;
  if (opts.lastAt) item.title = t("project.last_active", { time: formatFullTime(opts.lastAt) });
  if (opts.root && opts.root !== "none") item.title = (item.title ? item.title + "\n" : "") + opts.root;
  if (projectState.selectedRoot === opts.root) item.classList.add("is-active");
  const body = element("span", "thread-body");
  const titleRow = element("span", "project-title-row");
  titleRow.append(element("span", "thread-title", opts.name));
  if (opts.gitBranch) titleRow.append(element("span", "project-branch", opts.gitBranch));
  const badges = element("span", "project-badges");
  if (opts.approvals > 0) {
    badges.append(element("span", "project-badge-approval", t("chat.approvals_pending_badge", { n: opts.approvals })));
  }
  if (opts.bgCount > 0) {
    badges.append(element("span", "project-badge-bg", t("chat.background_badge")));
  }
  body.append(titleRow);
  if (opts.pathText) {
    const pathLine = element("span", "thread-path", opts.pathText);
    pathLine.title = opts.pathText;
    body.append(pathLine);
  }
  if (badges.children.length) body.append(badges);

  // 固定四列网格：chevron → folder → 标题 body → ⋯ 菜单。点击区互不抢事件。
  let chevronEl;
  if (opts.expandable) {
    chevronEl = element("button", "project-chevron");
    chevronEl.type = "button";
    const toggleLabel = t(opts.collapsed ? "project.expand_worktrees" : "project.collapse_worktrees");
    chevronEl.title = toggleLabel;
    chevronEl.setAttribute("aria-label", toggleLabel);
    chevronEl.setAttribute("aria-expanded", String(!opts.collapsed));
    chevronEl.append(iconNode(opts.collapsed ? "chevron-right" : "chevron-down"));
    chevronEl.addEventListener("click", (event) => {
      event.stopPropagation();
      projectState.treeCollapsed[opts.root] = !opts.collapsed;
      renderThreadList();
    });
  } else {
    chevronEl = element("span", "project-chevron-spacer");
    chevronEl.setAttribute("aria-hidden", "true");
  }
  const markIcon = opts.isInbox ? "inbox" : opts.expandable && !opts.collapsed ? "folder-open" : "folder";
  const projectMark = element("span", "project-mark project-folder-mark");
  projectMark.append(iconNode(markIcon));

  const sideMenu = opts.project
    ? makeRowMenuButton(() => projectMenuEntries(opts.project), t("session.actions"))
    : element("span", "project-side-spacer");
  item.append(chevronEl, projectMark, body, sideMenu);

  const open = () => openProject(opts.root).catch(() => {});
  item.addEventListener("click", (event) => {
    if (event.target.closest("button")) return;
    open();
  });
  item.addEventListener("keydown", (event) => {
    if (event.target !== item) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      open();
    }
  });
  if (opts.project) attachProjectContextMenu(item, opts.project);
  return item;
}

function makeWorktreeChildItem(parent, wt, opts = {}) {
  const collapsed = Boolean(opts.collapsed);
  const row = element("div", "thread-item project-item project-child-item worktree-node" + (projectState.selectedRoot === wt.root_path ? " is-active" : ""));
  row.tabIndex = 0;
  row.setAttribute("role", "button");
  row.dataset.worktreeRoot = wt.root_path;
  row.dataset.worktreeChild = "1";
  row.title = `${t("project.worktree_badge")}: ${wt.root_path}${wt.last_activity_at ? "\n" + t("project.last_active", { time: formatFullTime(wt.last_activity_at) }) : ""}`;
  const chev = element("button", "project-chevron");
  chev.type = "button";
  const toggleLabel = t(collapsed ? "project.expand_worktrees" : "project.collapse_worktrees");
  chev.title = toggleLabel;
  chev.setAttribute("aria-label", toggleLabel);
  chev.setAttribute("aria-expanded", String(!collapsed));
  chev.append(iconNode(collapsed ? "chevron-right" : "chevron-down"));
  chev.addEventListener("click", (event) => {
    event.stopPropagation();
    projectState.treeCollapsed[wt.root_path] = !collapsed;
    renderThreadList();
  });
  const mark = element("span", "project-wt-mark project-wt-icon");
  mark.append(iconNode("git-branch"));
  const body = element("span", "thread-body");
  const titleRow = element("span", "project-title-row");
  titleRow.append(element("span", "thread-title", worktreeBranchLabel(wt)));
  body.append(titleRow);
  if ((wt.approvals_pending || 0) > 0) {
    const badges = element("span", "project-badges");
    badges.append(element("span", "project-badge-approval", t("chat.approvals_pending_badge", { n: wt.approvals_pending })));
    body.append(badges);
  }
  const menuBtn = makeRowMenuButton(() => worktreeMenuEntries(parent, wt), t("session.actions"));
  row.append(chev, mark, body, menuBtn);

  const open = () => openProject(wt.root_path).catch(() => {});
  row.addEventListener("click", (event) => {
    if (event.target.closest("button")) return;
    open();
  });
  row.addEventListener("keydown", (event) => {
    if (event.target !== row) return;
    if (event.key === "Enter" || event.key === " ") { event.preventDefault(); open(); }
  });
  row.addEventListener("contextmenu", (event) => {
    event.preventDefault();
    event.stopPropagation();
    openThreadMenu(event.clientX, event.clientY, worktreeMenuEntries(parent, wt));
  });
  return row;
}

function worktreeRiskLines(check) {
  if (!check) return "";
  const lines = [];
  if (check.dirty) {
    const files = (check.dirty_files || []).slice(0, 3).join("、");
    lines.push(t("project.wt_dirty_risk", {
      n: check.dirty_count ?? (check.dirty_files || []).length,
      files: files || "...",
    }));
  }
  if (check.unmerged) {
    lines.push(t("project.wt_unmerged_risk", {
      n: check.unmerged_count ?? 0,
      branch: check.main_branch || "HEAD",
    }));
  }
  return lines.join("\n");
}

function worktreeRiskMessage(check) {
  return t("project.wt_risk_confirm", {
    path: check.path || "",
    risks: worktreeRiskLines(check),
  });
}

async function removeWorktreeFlow(parentRoot, wtPath) {
  if (!(await confirmDialog(t("project.wt_remove_confirm", { path: wtPath })))) return;
  let check = null;
  try {
    const result = await api(`/api/projects/worktree/check?root_path=${encodeURIComponent(parentRoot)}&path=${encodeURIComponent(wtPath)}`);
    check = result.check || null;
  } catch (error) {
    showToast(error.payload?.message || t("project.wt_check_failed"));
    return;
  }
  const force = Boolean(check?.needs_confirm);
  if (force && !(await confirmDialog(worktreeRiskMessage(check)))) return;
  const doRemove = async (ack) => api("/api/projects/worktree/remove", {
    method: "POST",
    body: JSON.stringify({ root_path: parentRoot, path: wtPath, force: ack }),
  });
  try {
    await doRemove(force);
  } catch (error) {
    // 检查到检查之间目录状态可能变化：后端返回 409 + 最新检查结论，再向用户确认一次
    if (error.payload?.code === "worktree_needs_confirmation" && error.payload.check) {
      if (!(await confirmDialog(worktreeRiskMessage(error.payload.check)))) return;
      try {
        await doRemove(true);
      } catch (retryError) {
        showToast(retryError.payload?.message || t("project.wt_remove_failed"));
        return;
      }
    } else {
      showToast(error.payload?.message || t("project.wt_remove_failed"));
      return;
    }
  }
  await Promise.all([loadProjects(), loadChatThreads()]);
  if (projectState.selectedRoot === wtPath) {
    await openProject(parentRoot);
  }
  showToast(t("project.wt_removed"));
}

function makeSidebarConversationRow(item) {
  const active = Boolean(item.thread_id) && item.thread_id === chatState.activeThreadId;
  const row = element("div", "thread-item sidebar-conv-item" + (active ? " is-active" : ""));
  row.tabIndex = 0;
  row.setAttribute("role", "button");
  if (item.thread_id) row.dataset.threadId = item.thread_id;
  row.dataset.conversationKey = item.key || "";
  row.title = `${item.title || t("chat.title")}${item.workdir ? "\n" + item.workdir : ""}`;
  row.append(makeToolMark(item.source), element("span", "sidebar-conv-title", item.title || t("chat.title")));
  if ((item.approvals_pending || 0) > 0) {
    const flag = element("span", "sidebar-conv-flag is-approval", String(item.approvals_pending));
    flag.title = t("chat.approvals_pending_badge", { n: item.approvals_pending });
    row.append(flag);
  } else if (item.unread) {
    const flag = element("span", "sidebar-conv-flag is-unread", "");
    flag.title = t("conversation.unread") !== "conversation.unread" ? t("conversation.unread") : "未读";
    row.append(flag);
  }
  if (chatState.streams[item.thread_id]) {
    const flag = element("span", "sidebar-conv-flag is-running", "");
    flag.title = t("chat.running");
    row.append(flag);
  }
  row.append(makeRowMenuButton(() => conversationMenuEntries(item), t("session.actions")));
  const open = () => openConversationItem(item).catch(() => {});
  row.addEventListener("click", (ev) => {
    if (ev.target.closest("button")) return;
    open();
  });
  row.addEventListener("keydown", (ev) => {
    if (ev.target !== row) return;
    if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); open(); }
  });
  row.addEventListener("contextmenu", (ev) => {
    ev.preventDefault(); ev.stopPropagation();
    openThreadMenu(ev.clientX, ev.clientY, conversationMenuEntries(item));
  });
  return row;
}

// 方案 A：左栏只有一棵树。当前项目默认展开并把会话直接挂在项目下；非当前项目默认收起，
// 点 chevron 就地展开即可直接切会话，不再叠一个独立的「当前项目对话」列表。
function appendSidebarConversationList(container, rootPath, convs, { query = "", showAll = false } = {}) {
  const shown = query || showAll ? convs : convs.slice(0, 12);
  for (const conv of shown) container.append(makeSidebarConversationRow(conv));
  if (!query && convs.length > 12) {
    const moreBtn = element("button", "chip-toggle sidebar-more-convs",
      showAll ? t("project.collapse_convs") : t("project.show_more_convs", { n: convs.length - 12 }));
    moreBtn.type = "button";
    moreBtn.dataset.moreFor = rootPath;
    moreBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      projectState.sidebarShowAll[rootPath] = !projectState.sidebarShowAll[rootPath];
      renderThreadList();
    });
    container.append(moreBtn);
  }
}

// 左栏单树：项目（主分支）下直接挂主工作区会话，同时每个 Worktree 也是可展开的二级分支节点，
// 挂自己的多对话列表。当前活动会话所在的父项目与 Worktree 节点自动展开。
function renderProjectSidebarList() {
  const query = chatState.threadQuery.trim().toLowerCase();
  if (!projectState.sidebarConvByRoot) projectState.sidebarConvByRoot = {};
  if (!projectState.sidebarShowAll) projectState.sidebarShowAll = {};
  const convMemo = new Map();
  const convsOf = (r) => {
    if (!convMemo.has(r)) convMemo.set(r, sidebarConvRowsFor(r));
    return convMemo.get(r);
  };

  // 当前线程归属：worktree 会话的 project_root 是 worktree 根，需反查到所属主项目根才能正确展开父链
  const activeThread = chatState.activeThread || (chatState.activeThreadId
    ? (chatState.threads || []).find((t) => t.id === chatState.activeThreadId)
    : null);
  const activeThreadRoot = activeThread?.project_root || projectState.selectedRoot || "none";
  const activeWorkdir = activeThread?.workdir || "";
  let activeParentRoot = activeThreadRoot;
  let activeWtRoot = "";
  outer: for (const p of projectState.projects) {
    for (const w of (p.worktrees || [])) {
      if (w.root_path === activeThreadRoot || (activeWorkdir && (activeWorkdir === w.root_path || activeWorkdir.startsWith(w.root_path + "/")))) {
        activeParentRoot = p.root_path;
        activeWtRoot = w.root_path;
        break outer;
      }
    }
  }
  // 若 selectedRoot 本身就是主项目根而 activeThread 尚未带 project_root，兼容兜底
  const hasProject = (r) => projectState.projects.some((p) => p.root_path === r);
  if (!activeWtRoot && !hasProject(activeParentRoot) && hasProject(projectState.selectedRoot)) {
    activeParentRoot = projectState.selectedRoot;
  }

  const active = projectState.projects.filter((p) => !p.archived);
  const projectNameMatches = (p) =>
    p.name.toLowerCase().includes(query) || p.root_path.toLowerCase().includes(query);
  const projectMatches = (p) => {
    if (!query) return true;
    return projectNameMatches(p) ||
      convsOf(p.root_path).some((it) => (it.title || "").toLowerCase().includes(query)) ||
      (p.worktrees || []).some((w) =>
        childMatches(w) || convsOf(w.root_path).some((it) => (it.title || "").toLowerCase().includes(query))) ||
      projectThreadsFor(p.root_path).some((th) => (th.title || "").toLowerCase().includes(query));
  };
  const childMatches = (w) =>
    worktreeBranchLabel(w).toLowerCase().includes(query) || w.root_path.toLowerCase().includes(query);

  const visible = query ? active.filter(projectMatches) : active;
  const list = document.getElementById("thread-list");
  list.replaceChildren();
  const empty = document.getElementById("threads-empty");
  empty.hidden = visible.length !== 0 || query.length > 0;

  for (const project of visible) {
    const group = element("div", "project-tree-group");
    group.dataset.projectGroup = project.root_path;
    const root = project.root_path;
    const kidsAll = project.worktrees || [];
    const kids = query && !projectMatches(project) ? kidsAll.filter(childMatches) : kidsAll;
    const allConvs = convsOf(root);
    const convs = query && !projectNameMatches(project)
      ? allConvs.filter((it) => (it.title || "").toLowerCase().includes(query))
      : allConvs;
    const hasExplicitToggle = Object.prototype.hasOwnProperty.call(projectState.treeCollapsed, root);
    const collapsed = query
      ? false
      : (hasExplicitToggle ? Boolean(projectState.treeCollapsed[root]) : root !== activeParentRoot);
    const expandable = convs.length > 0 || allConvs.length > 0 || kidsAll.length > 0 || root === activeParentRoot;
    const item = makeProjectSidebarItem({
      root,
      name: project.name,
      gitBranch: project.git_branch,
      project,
      pathText: "",
      approvals: project.approvals_pending,
      bgCount: project.background_count,
      lastAt: project.last_activity_at,
      expandable,
      collapsed,
    });
    group.append(item);

    if (expandable) {
      const kidsHost = element("div", "project-children");
      kidsHost.hidden = collapsed;

      // 先列出 Worktree 分支节点（各自可展开自己的多对话），再列主分支对话，避免 12 条主会话把 Worktree 挤到折叠线以下
      const wtNodes = query && !projectNameMatches(project) ? kids : kidsAll;
      for (const w of wtNodes) {
        const wRoot = w.root_path;
        const wtExplicit = Object.prototype.hasOwnProperty.call(projectState.treeCollapsed, wRoot);
        const wtCollapsed = query ? false : (wtExplicit ? Boolean(projectState.treeCollapsed[wRoot]) : wRoot !== activeWtRoot);
        const wtWrap = element("div", "worktree-branch-group");
        wtWrap.dataset.worktreeRoot = wRoot;
        wtWrap.append(makeWorktreeChildItem(project, w, { collapsed: wtCollapsed }));
        const wtConvsAll = convsOf(wRoot);
        const wLabelMatch = worktreeBranchLabel(w).toLowerCase().includes(query);
        const wtConvs = query && !wLabelMatch
          ? wtConvsAll.filter((it) => (it.title || "").toLowerCase().includes(query))
          : wtConvsAll;
        const wtKidsHost = element("div", "project-children worktree-conv-children");
        wtKidsHost.hidden = wtCollapsed;
        appendSidebarConversationList(wtKidsHost, wRoot, wtConvs, {
          query,
          showAll: Boolean(projectState.sidebarShowAll[wRoot]),
        });
        if (!wtConvs.length && !wtCollapsed && Object.prototype.hasOwnProperty.call(projectState.sidebarConvByRoot, wRoot)) {
          wtKidsHost.append(element("p", "sidebar-wt-empty", t("project.no_app_convs_in_branch")));
        }
        wtWrap.append(wtKidsHost);
        kidsHost.append(wtWrap);
        if (!wtCollapsed && !Object.prototype.hasOwnProperty.call(projectState.sidebarConvByRoot, wRoot)) {
          loadSidebarProjectConversations(wRoot).catch(() => {});
        }
      }

      if (convs.length) {
        if (wtNodes.length) {
          kidsHost.append(element("div", "tree-branch-caption", t("project.main_branch_convs", { branch: project.git_branch || "main" })));
        }
        appendSidebarConversationList(kidsHost, root, convs, {
          query,
          showAll: Boolean(projectState.sidebarShowAll[root]),
        });
      }
      group.append(kidsHost);
      if (!collapsed && !Object.prototype.hasOwnProperty.call(projectState.sidebarConvByRoot, root)) {
        loadSidebarProjectConversations(root).catch(() => {});
      }
    }
    if (kidsAll.some((w) => w.root_path === activeWtRoot)) item.classList.add("has-active-child");
    list.append(group);
  }

  const inboxMatch = !query ||
    projectThreadsFor("none").some((th) => (th.title || "").toLowerCase().includes(query)) ||
    t("project.inbox").toLowerCase().includes(query);
  if (inboxMatch) {
    const inbox = projectState.inbox || {};
    list.append(makeProjectSidebarItem({
      root: "none",
      isInbox: true,
      name: t("project.inbox"),
      pathText: "",
      approvals: inbox.approvals_pending || 0,
      bgCount: inbox.background_count || 0,
      lastAt: inbox.last_activity_at || "",
    }));
  }
}

function attachProjectContextMenu(item, project) {
  item.addEventListener("contextmenu", (event) => {
    event.preventDefault();
    event.stopPropagation();
    openThreadMenu(event.clientX, event.clientY, projectMenuEntries(project));
  });
}

async function openProjectDirInFileManager(root) {
  try {
    await api("/api/open-path", {
      method: "POST",
      body: JSON.stringify({ target: "project_dir", path: root }),
    });
  } catch (error) {
    showToast(error.payload?.error || error.payload?.message || t("project.open_in_fm"));
  }
}

function suggestWorktreeTarget(root, branch) {
  const sep = String(root).includes("\\") ? "\\" : "/";
  const trimmedRoot = String(root || "").replace(/[\\/]$/, "");
  const rawBranch = String(branch || "") || "branch";
  const slug = rawBranch.replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^[-.]+|[-.]+$/g, "") || "branch";
  const join = (a, b) => a.endsWith(sep) ? `${a}${b}` : `${a}${sep}${b}`;
  const cut = trimmedRoot.lastIndexOf(sep);
  const parentDir = cut >= 0 ? trimmedRoot.slice(0, cut) : "";
  const repoName = cut >= 0 ? trimmedRoot.slice(cut + 1) : trimmedRoot;
  if (parentDir && repoName) return join(join(join(parentDir, ".worktrees"), repoName), slug);
  return join(join(trimmedRoot || sep, ".worktree"), slug);
}

async function openNewWorktreeDialog(root) {
  let data;
  try {
    data = await api(`/api/projects/worktree/list?root_path=${encodeURIComponent(root)}`);
  } catch (error) {
    showToast(error.payload?.message || t("project.wt_failed"));
    return;
  }
  if (!data.is_git) {
    showToast(t("project.wt_failed"));
    return;
  }
  const dialog = element("dialog", "session-rename-dialog worktree-dialog");
  const top = element("div", "dialog-topline");
  top.append(element("h3", "section-title", t("project.wt_modal_title")));
  const closeBtn = element("button", "text-button", t("dialog.close"));
  closeBtn.type = "button";
  closeBtn.addEventListener("click", () => dialog.close());
  top.append(closeBtn);
  dialog.append(top);

  const modeRow = element("div", "wt-mode-row");
  const modeNewLabel = element("label");
  const radioNew = document.createElement("input");
  radioNew.type = "radio";
  radioNew.name = "wt-mode";
  radioNew.checked = true;
  modeNewLabel.append(radioNew, document.createTextNode(t("project.wt_mode_new")));
  const modeExistingLabel = element("label");
  const radioExisting = document.createElement("input");
  radioExisting.type = "radio";
  radioExisting.name = "wt-mode";
  modeExistingLabel.append(radioExisting, document.createTextNode(t("project.wt_mode_existing")));
  modeRow.append(modeNewLabel, modeExistingLabel);
  dialog.append(modeRow);

  const branchField = element("label", "field");
  branchField.append(element("span", "", t("project.wt_branch_label")));
  const branchInput = document.createElement("input");
  branchInput.type = "text";
  branchInput.placeholder = t("project.wt_branch_placeholder");
  branchInput.maxLength = 120;
  branchInput.autocomplete = "off";
  branchField.append(branchInput);
  dialog.append(branchField);

  const existingField = element("label", "field");
  existingField.hidden = true;
  existingField.append(element("span", "", t("project.wt_mode_existing")));
  const existingSelect = document.createElement("select");
  for (const b of data.available_branches || []) {
    const opt = document.createElement("option");
    opt.value = b;
    opt.textContent = b;
    existingSelect.append(opt);
  }
  existingField.append(existingSelect);
  dialog.append(existingField);

  const baseField = element("label", "field");
  baseField.append(element("span", "", t("project.wt_base_label")));
  const baseInput = document.createElement("input");
  baseInput.type = "text";
  baseInput.value = "HEAD";
  baseInput.maxLength = 200;
  baseInput.autocomplete = "off";
  baseField.append(baseInput);
  dialog.append(baseField);

  const pathField = element("label", "field");
  pathField.append(element("span", "", t("project.wt_target_label")));
  const pathInput = document.createElement("input");
  pathInput.type = "text";
  pathInput.autocomplete = "off";
  pathField.append(pathInput, element("small", "project-section-hint", t("project.wt_target_hint")));
  dialog.append(pathField);

  const cbLabel = element("label", "wt-mode-row");
  const createThreadCb = document.createElement("input");
  createThreadCb.type = "checkbox";
  createThreadCb.checked = true;
  cbLabel.append(createThreadCb, document.createTextNode(t("project.wt_create_thread")));
  dialog.append(cbLabel);

  const errEl = element("p", "dialog-error");
  errEl.hidden = true;
  dialog.append(errEl);

  const actions = element("div", "dialog-actions");
  const cancelBtn = element("button", "button", t("dialog.cancel"));
  cancelBtn.type = "button";
  cancelBtn.addEventListener("click", () => dialog.close());
  const submitBtn = element("button", "button button-accent", t("project.new_worktree"));
  submitBtn.type = "button";
  actions.append(cancelBtn, submitBtn);
  dialog.append(actions);

  let pathEdited = false;
  const currentBranch = () => (radioNew.checked ? branchInput.value.trim() : existingSelect.value);
  const currentMode = () => (radioNew.checked ? "new" : "existing");
  const suggestPath = () => {
pathInput.value = suggestWorktreeTarget(root, currentBranch());
  };
  const syncMode = () => {
    branchField.hidden = !radioNew.checked;
    baseField.hidden = !radioNew.checked;
    existingField.hidden = radioNew.checked;
    if (!radioNew.checked && !(data.available_branches || []).length) {
      errEl.textContent = t("project.wt_existing_empty");
      errEl.hidden = false;
      submitBtn.disabled = true;
    } else {
      errEl.hidden = true;
      submitBtn.disabled = false;
    }
    if (!pathEdited) suggestPath();
  };
  radioNew.addEventListener("change", syncMode);
  radioExisting.addEventListener("change", syncMode);
  branchInput.addEventListener("input", () => { if (!pathEdited) suggestPath(); });
  existingSelect.addEventListener("change", () => { if (!pathEdited) suggestPath(); });
  pathInput.addEventListener("input", () => { pathEdited = true; });
  suggestPath();

  submitBtn.addEventListener("click", async () => {
    const branch = currentBranch();
    if (!branch) {
      errEl.textContent = t("project.wt_branch_placeholder");
      errEl.hidden = false;
      return;
    }
    submitBtn.disabled = true;
    submitBtn.textContent = t("project.wt_creating");
    errEl.hidden = true;
    try {
      const result = await api("/api/projects/worktree/add", {
        method: "POST",
        body: JSON.stringify({
          root_path: root,
          branch,
          mode: currentMode(),
          base_ref: baseInput.value.trim() || "HEAD",
          path: pathInput.value.trim(),
        }),
      });
      await Promise.all([loadProjects(), loadChatThreads()]);
      dialog.close();
      showToast(t("project.wt_created"));
      const wtRoot = result.path || result.root_path || result.project?.root_path;
      if (createThreadCb.checked) startNewThreadInProject(wtRoot);
      else await openProject(wtRoot);
    } catch (error) {
      errEl.textContent = error.payload?.message || t("project.wt_failed");
      errEl.hidden = false;
      submitBtn.disabled = false;
      submitBtn.textContent = t("project.new_worktree");
    }
  });

  dialog.addEventListener("close", () => dialog.remove(), { once: true });
  document.body.append(dialog);
  dialog.showModal();
  branchInput.focus();
}

async function updateProjectMeta(root, patch, options = {}) {
  try {
    await api("/api/projects/update", {
      method: "POST",
      body: JSON.stringify({ root_path: root, ...patch }),
    });
  } catch (error) {
    showToast(error.payload?.message || t("project.save_failed"));
    return false;
  }
  await loadProjects();
  if (options.toast !== false) showToast(t("project.saved"));
  if (chatState.mode === "project" && projectState.selectedRoot === root && !projectState.memoryEditing && options.rerender !== false) {
    renderProjectWorkspace().catch(() => {});
  }
  return true;
}

async function deleteProjectByRoot(root, name) {
  if (!root || root === "none") return;
  const label = name || projectDisplayName(root) || root;
  if (!(await confirmDialog(t("project.delete_project_confirm", { name: label })))) return;
  try {
    await api("/api/projects/delete", {
      method: "POST",
      body: JSON.stringify({ root_path: root, hidden: true }),
    });
  } catch (error) {
    showToast(error.payload?.message || t("project.save_failed"));
    return;
  }
  await Promise.all([loadProjects(), loadChatThreads()]);
  if (projectState.selectedRoot === root && chatState.mode === "project") {
    const next = projectState.projects.find((p) => !p.archived && p.root_path !== root);
    await openProject(next ? next.root_path : "none");
  }
  showToast(t("project.deleted_toast"));
}

async function deleteProjectFromDiskFlow(root, name) {
  if (!root || root === "none") return;
  const label = name || projectDisplayName(root) || root;
  if (!(await confirmDialog(t("project.delete_from_disk_confirm", { name: label, path: root })))) return;
  const doDelete = async (force) => api("/api/projects/delete-disk", {
    method: "POST",
    body: JSON.stringify({ root_path: root, force }),
  });
  try {
    await doDelete(false);
  } catch (error) {
    // 归档/移除的 linked worktree 同样要过未提交/未合并检查，风险需二次确认
    if (error.payload?.code === "worktree_needs_confirmation" && error.payload.check) {
      if (!(await confirmDialog(worktreeRiskMessage(error.payload.check)))) return;
      try {
        await doDelete(true);
      } catch (retryError) {
        showToast(retryError.payload?.message || t("project.disk_delete_failed"));
        return;
      }
    } else {
      showToast(error.payload?.message || t("project.disk_delete_failed"));
      return;
    }
  }
  await Promise.all([loadProjects(), loadChatThreads()]);
  if (projectState.selectedRoot === root && chatState.mode === "project") {
    const next = projectState.projects.find((p) => !p.archived && p.root_path !== root);
    await openProject(next ? next.root_path : "none");
  }
  showToast(t("project.disk_deleted_toast", { name: label }));
}

async function archiveProjectByRoot(root) {
  const ok = await updateProjectMeta(root, { archived: true }, { rerender: false });
  if (!ok) return;
  if (projectState.selectedRoot === root && chatState.mode === "project") {
    const next = projectState.projects.find((p) => !p.archived && p.root_path !== root);
    await openProject(next ? next.root_path : "none");
  }
}

function openProjectNameDialog(project) {
  const dialog = document.getElementById("project-name-dialog");
  const input = document.getElementById("project-name-input");
  dialog.dataset.root = project.root_path;
  input.value = project.alias || "";
  document.getElementById("project-name-save").onclick = async () => {
    const name = input.value.trim() || null;
    if (await updateProjectMeta(project.root_path, { name }, { rerender: true })) dialog.close();
  };
  dialog.showModal();
  input.focus();
}

async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch (error) {
    const area = document.createElement("textarea");
    area.value = text;
    document.body.append(area);
    area.select();
    let ok = false;
    try { ok = document.execCommand("copy"); } catch (err) { ok = false; }
    area.remove();
    return ok;
  }
}

async function openProject(root, options = {}) {
  const changed = projectState.selectedRoot !== root;
  projectState.selectedRoot = root;
  if (changed) {
    projectConvLoadToken += 1; // 立即作废旧项目的在途响应
    projectState.conversationKeys = [];
    projectState.conversationTotal = null;
    projectState.conversationRoot = root;
  }
  if (changed) projectState.memoryEditing = false;
  projectState.tab = options.tab || (changed || root === "none" ? "threads" : projectState.tab);
  if (root === "none") projectState.tab = "threads";
  if (projectState.tab === "history") projectState.tab = "threads";
  setChatMode("project");
  setSidebarDrawerOpen(false);
  renderThreadList();
  // P1-3：旧分页并行拉，与统一会话骨架渲染并发，openProject 返回时首轮数据已就位
  const legacyThreads = projectState.tab === "threads" ? loadProjectThreadsPage(root) : Promise.resolve();
  await Promise.all([renderProjectWorkspace(), legacyThreads]);
}

async function renderProjectWorkspace() {
  const container = document.getElementById("project-workspace");
  const root = projectState.selectedRoot;
  if (!container || !root || chatState.mode !== "project") return;
  const isInbox = root === "none";
  const project = isInbox ? null : workspaceProjectInfo(root);
  const name = isInbox ? t("project.inbox") : (project?.name || projectDisplayName(root));
  const frag = document.createDocumentFragment();

  const hero = element("div", "project-hero");
  hero.append(element("p", "project-eyebrow", isInbox ? "INBOX" : "PROJECT"));
  const titleRow = element("div", "project-hero-title-row");
  titleRow.append(element("h2", "project-hero-title", name));
  if (project?.git_branch) titleRow.append(element("span", "project-branch", project.git_branch));
  hero.append(titleRow);

  if (!isInbox) {
    const pathRow = element("div", "project-hero-path-row");
    pathRow.append(element("code", "project-hero-path", root));
    const copyBtn = element("button", "chip-toggle", t("project.copy_path"));
    copyBtn.type = "button";
    copyBtn.addEventListener("click", async () => {
      if (await copyText(root)) showToast(t("project.copied"));
    });
    pathRow.append(copyBtn);
    const openDirBtn = element("button", "chip-toggle", t("project.open_dir"));
    openDirBtn.type = "button";
    openDirBtn.addEventListener("click", () => openProjectDirInFileManager(root).catch(() => {}));
    pathRow.append(openDirBtn);
    hero.append(pathRow);
  } else {
    hero.append(element("p", "project-section-hint", t("project.inbox_hint")));
  }

  const actions = element("div", "project-hero-actions project-hero-primary");
  const newBtn = element("button", "button button-accent", isInbox ? t("chat.new") : t("project.new_in_project"));
  newBtn.type = "button";
  newBtn.addEventListener("click", () => startNewThreadInProject(isInbox ? null : root));
  actions.append(newBtn);
  if (!isInbox && project?.git_branch && !project.is_worktree_child) {
    const wtBtn = element("button", "chip-toggle", t("project.new_worktree"));
    wtBtn.type = "button";
    wtBtn.addEventListener("click", () => openNewWorktreeDialog(root).catch(() => {}));
    actions.append(wtBtn);
  }
  if (!isInbox) {
    const moreBtn = element("button", "chip-toggle project-hero-more", t("project.more_actions"));
    moreBtn.type = "button";
    moreBtn.setAttribute("aria-haspopup", "menu");
    moreBtn.setAttribute("aria-expanded", "false");
    moreBtn.addEventListener("click", (event) => {
      event.stopPropagation();
      closeThreadMenu();
      const entries = project?.is_worktree_child
        ? [{ label: t("project.remove_worktree"), run: () => removeWorktreeFlow(project.worktree_parent, root).catch(() => {}) }]
        : projectMenuEntries(project || { root_path: root, name }, { includeOpenActions: false });
      if (!entries.length) return;
      const rect = moreBtn.getBoundingClientRect();
      openThreadMenu(rect.left, rect.bottom + 4, entries);
      moreBtn.setAttribute("aria-expanded", "true");
    });
    actions.append(moreBtn);
  }
  hero.append(actions);
  if (!isInbox && project) {
    const strip = element("div", "project-stat-strip");
    strip.append(
      element("span", "", t("project.thread_count", { n: projectThreadsFor(root).length || project.thread_count })),
      element("span", "", t("project.session_count", { n: project.session_count })),
    );
    const metaConfig = element("span", "project-meta-config");
    const agentLabel = element("label", "project-default-agent");
    agentLabel.append(element("span", "", t("project.default_agent")));
    const select = document.createElement("select");
    const autoOpt = document.createElement("option");
    autoOpt.value = "";
    autoOpt.textContent = t("project.default_agent_auto");
    select.append(autoOpt);
    for (const agent of chatState.agents) {
      if (!agent.available && agent.source !== project?.default_source) continue;
      const opt = document.createElement("option");
      opt.value = agent.source;
      opt.textContent = sourceLabel(agent.source);
      select.append(opt);
    }
    select.value = project?.default_source || "";
    select.addEventListener("change", () => {
      updateProjectMeta(root, { default_source: select.value || null }, { rerender: false }).catch(() => {});
    });
    agentLabel.append(select);
    metaConfig.append(agentLabel);
    strip.append(metaConfig);
    hero.append(strip);
  }
  frag.append(hero);

  const tabsBar = element("div", "project-tabs");
  tabsBar.setAttribute("role", "tablist");
  const tabDefs = isInbox
    ? [["threads", `${t("project.tab_threads")} (${projectThreadsFor("none").length})`]]
    : [
        ["threads", projectState.conversationTotal != null && projectState.conversationRoot === root ? `${t("project.tab_conversations")} (${projectState.conversationTotal})` : t("project.tab_conversations")],
        ["memory", t("project.tab_memory")],
      ];
  for (const [key, label] of tabDefs) {
    const btn = element("button", "project-tab" + (projectState.tab === key ? " is-active" : ""), label);
    btn.type = "button";
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", String(projectState.tab === key));
    btn.id = `project-tab-${key}`;
    btn.setAttribute("aria-controls", "project-tab-panel");
    btn.tabIndex = projectState.tab === key ? 0 : -1;
    btn.title = key === 'threads' ? t('conversation.app_only_hint') : label;
    btn.addEventListener("click", () => {
      projectState.tab = key;
      projectState.memoryEditing = false;
      renderProjectWorkspace().catch(() => {});
    });
    tabsBar.append(btn);
  }
  frag.append(tabsBar);
  const body = element("div", "project-tab-body");
  body.id = "project-tab-panel";
  body.setAttribute("role", "tabpanel");
  body.setAttribute("aria-labelledby", `project-tab-${projectState.tab}`);
  frag.append(body);
  container.replaceChildren(frag);
  await renderProjectTabBody(body, root, isInbox);
}

async function renderProjectTabBody(host, root, isInbox) {
  if (projectState.tab === "threads") {
    const approvalsWrap = element("div", "project-section"); approvalsWrap.id = "project-approvals-wrap"; approvalsWrap.hidden = true;
    const convWrap = element("div", "project-section"); convWrap.id = "project-conversations-wrap";
    host.append(approvalsWrap, convWrap);
    await renderUnifiedProjectConversations(convWrap, root).catch(() => {});
    loadProjectApprovalsInto(approvalsWrap, root).catch(() => {});
    return;
  }
  if (projectState.tab === "memory") {
    const tasksHost = element("div", "project-task-section");
    tasksHost.id = "project-tasks-host";
    host.append(tasksHost);
    await loadProjectTasksInto(tasksHost, root);
    if (chatState.mode !== "project" || projectState.selectedRoot !== root || projectState.tab !== "memory") return;
    host.append(element("div", "memory-section-divider"));
    host.append(element("p", "project-section-hint", t("project.memory_intro")));
    const memoryHost = element("div", "memory-panel-host");
    host.append(memoryHost);
    await loadProjectMemoryInto(memoryHost, root);
  }
}

async function loadProjectHistoryInto(host, root) {
  host.replaceChildren();
  host.append(element("p", "project-empty-note", t("loading.text")));
  const queryBase = `workdir_tree=${encodeURIComponent(root)}`;
  const [result, hiddenResult] = await Promise.all([
    api(`/api/sessions?${queryBase}&exclude_linked_threads=true&limit=100`).catch(() => ({ sessions: [] })),
    api(`/api/sessions?${queryBase}&hidden=true&limit=500`).catch(() => ({ sessions: [] })),
  ]);
  if (!host.isConnected || chatState.mode !== "project" || projectState.tab !== "history" || projectState.selectedRoot !== root) return;
  host.replaceChildren();
  host.append(element("p", "project-section-hint", t("project.history_merged_hint")));
  const sessions = result.sessions || [];
  if (!sessions.length) {
    host.append(element("p", "project-empty-note", t("project.no_sessions")));
  } else {
    for (const session of sessions) {
      const row = element("div", "project-session-row");
      row.tabIndex = 0;
      row.setAttribute("role", "button");
      const main = element("div", "project-session-main");
      const sub = session.workdir && root && session.workdir.startsWith(`${root}/`)
        ? session.workdir.slice(root.length + 1) : "";
      main.append(
        element("span", "project-session-title", sessionTitle(session)),
        element("span", "project-session-meta",
          `${session.workdir || ""}${sub ? ` · ${t("project.relative_dir", { path: sub })}` : ""}${session.updated_at ? " · " + formatTime(session.updated_at) : ""}`),
      );
      const side = element("div", "project-session-side");
      side.append(makeSourceBadge(session.source));
      const delBtn = element("button", "chip-toggle row-delete-btn", t("project.delete_item"));
      delBtn.type = "button";
      delBtn.addEventListener("click", (event) => {
        event.stopPropagation();
        deleteProjectHistorySession(session, root).catch(() => {});
      });
      side.append(delBtn);
      row.append(main, side);
      row.addEventListener("click", (event) => {
        if (event.target.closest("button")) return;
        showDetails(session);
      });
      row.addEventListener("keydown", (event) => {
        if (event.target !== row) return;
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          showDetails(session);
        }
      });
      row.addEventListener("contextmenu", (event) => {
        event.preventDefault();
        event.stopPropagation();
        const entries = [
          { label: t("project.view_detail"), run: () => showDetails(session) },
          { label: t("project.delete_item"), run: () => deleteProjectHistorySession(session, root).catch(() => {}) },
        ];
        openThreadMenu(event.clientX, event.clientY, entries);
      });
      host.append(row);
    }
  }

  const hiddenSessions = hiddenResult.sessions || [];
  const details = element("details", "project-hidden-details");
  details.open = Boolean(projectState.hiddenExpanded);
  details.append(element("summary", "", t("project.hidden_records", { n: hiddenSessions.length })));
  const list = element("div", "project-hidden-list");
  if (!hiddenSessions.length) {
    list.append(element("p", "project-empty-note", t("project.hidden_empty")));
  } else {
    for (const s of hiddenSessions) {
      const r = element("div", "worktree-row");
      const m = element("div", "worktree-main");
      m.append(element("span", "", sessionTitle(s)), element("span", "worktree-path", `${sourceLabel(s.source)} · ${formatTime(s.updated_at)}`));
      const restoreBtn = element("button", "chip-toggle row-more-btn", t("project.restore_item"));
      restoreBtn.type = "button";
      restoreBtn.addEventListener("click", async () => {
        restoreBtn.disabled = true;
        try {
          await api("/api/sessions/hide", {
            method: "POST",
            body: JSON.stringify({ source: s.source, session_id: s.session_id, hidden: false }),
          });
          showToast(t("project.restored_ok"));
          await loadProjects();
          await renderProjectWorkspace();
        } catch (error) {
          restoreBtn.disabled = false;
          showToast(error.payload?.message || t("toast.session_restore_failed"));
        }
      });
      r.append(m, restoreBtn);
      list.append(r);
    }
  }
  details.append(list);
  details.addEventListener("toggle", () => {
    projectState.hiddenExpanded = details.open;
  });
  host.append(details);
}

async function deleteProjectHistorySession(session, root) {
  if (!(await confirmDialog(t("project.history_delete_confirm", { title: sessionTitle(session) })))) return;
  try {
    await api("/api/sessions/hide", {
      method: "POST",
      body: JSON.stringify({ source: session.source, session_id: session.session_id, hidden: true }),
    });
    showToast(t("project.history_deleted_ok"));
    await loadProjects();
    if (chatState.mode === "project" && projectState.tab === "history" && projectState.selectedRoot === root) {
      await renderProjectWorkspace();
    }
  } catch (error) {
    showToast(error.payload?.message || t("toast.session_hide_failed"));
  }
}

function projectThreadMenuEntries(thread, titleEl, row, root) {
  const entries = [];
  if (state.workbench.thread_actions) {
    entries.push({ label: t("chat.thread_rename"), run: () => { renameThreadInline(row, thread, titleEl); } });
  }
  entries.push({
    label: t("chat.thread_archive"),
    run: async () => {
      await archiveThread(thread);
      if (chatState.mode === "project" && projectState.selectedRoot === root) {
        if (chatState.activeThreadId === thread.id) await openProject(root);
        else await renderProjectWorkspace();
      }
    },
  });
  entries.push({ label: t("export.thread_item"), run: () => exportThread(thread) });
  entries.push(...threadMetaMenuEntries(thread));
  entries.push({ label: t("project.delete_item"), run: () => deleteProjectThread(thread, root).catch(() => {}) });
  return entries;
}

// 置顶与表情菜单项（Rust 版专属能力：status.thread_meta 关闭时整段不出现）
function threadMetaMenuEntries(thread) {
  if (!state.workbench.thread_meta) return [];
  return [
    {
      label: thread.pinned ? t("chat.thread_unpin") : t("chat.thread_pin"),
      run: () => toggleThreadPinned(thread),
    },
    {
      label: t("chat.thread_emoji"),
      run: () => openEmojiPicker(threadMenuPos.x, threadMenuPos.y, thread),
    },
  ];
}

async function deleteProjectThread(thread, root) {
  if (!(await confirmDialog(t("project.thread_delete_confirm", { title: thread.title || t("chat.title") })))) return;
  try {
    await api("/api/chat/threads/delete", {
      method: "POST",
      body: JSON.stringify({ thread_id: thread.id, hide_native: true }),
    });
    const stream = chatState.streams[thread.id];
    if (stream) {
      if (stream.cancelTimer) clearTimeout(stream.cancelTimer);
      if (stream.abort) stream.abort.abort();
      delete chatState.streams[thread.id];
    }
    stopApprovalPolling(thread.id);
    if (chatState.steers) delete chatState.steers[thread.id];
    delete chatState.drafts[thread.id];
    const wasActive = chatState.activeThreadId === thread.id;
    if (wasActive) {
      chatState.activeThreadId = null;
      restoreComposerDraft();
      renderSteerQueue();
      syncComposerState();
    }
    showToast(t("toast.thread_deleted"));
    await Promise.all([loadChatThreads(), loadProjects(), loadArchivedThreads()]);
    const targetRoot = root || projectState.selectedRoot || "none";
    if (wasActive) await openProject(targetRoot);
    else if (chatState.mode === "project" && projectState.selectedRoot === targetRoot) await renderProjectWorkspace();
  } catch (error) {
    showToast(error.payload?.message || t("toast.thread_delete_failed"));
  }
}

function renderProjectThreadsInto(wrap, root) {
  wrap.replaceChildren();
  // 分页明细（projectThreads）与左栏全量摘要是两份 state；分页数据没到位时回退全量
  const paged = chatState.projectThreadsRoot === root ? chatState.projectThreads : null;
  const threads = paged || projectThreadsFor(root);
  if (!threads.length) {
    wrap.append(element("p", "project-empty-note", t("project.no_threads")));
    return;
  }
  const list = element("div", "project-thread-list");
  for (const thread of threads) {
    const row = element("div", "project-thread-row");
    row.tabIndex = 0;
    row.setAttribute("role", "button");
    const main = element("div", "project-thread-main");
    const titleEl = makeThreadTitleNode(thread, "project-thread-title");
    const rel = thread.workdir && root !== "none" && thread.workdir.startsWith(`${root}/`)
      ? thread.workdir.slice(root.length + 1) : "";
    const pathText = root === "none" ? (thread.workdir || "") : (rel ? t("project.relative_dir", { path: rel }) : "");
    main.append(
      titleEl,
      element("span", "project-thread-sub",
        `${sourceLabel(thread.source)}${pathText ? " · " + pathText : ""} · ${formatFullTime(thread.updated_at)}`),
    );
    const side = element("div", "project-thread-side");
    side.append(...threadStatusChips(thread));
    const moreBtn = element("button", "chip-toggle row-more-btn");
    moreBtn.append(iconNode("ellipsis"));
    moreBtn.type = "button";
    moreBtn.title = t("session.actions") || t("project.rename");
    moreBtn.addEventListener("click", (event) => {
      event.stopPropagation();
      openThreadMenu(event.clientX, event.clientY, projectThreadMenuEntries(thread, titleEl, row, root));
    });
    const delBtn = element("button", "chip-toggle row-delete-btn", t("project.delete_item"));
    delBtn.type = "button";
    delBtn.addEventListener("click", (event) => {
      event.stopPropagation();
      deleteProjectThread(thread, root).catch(() => {});
    });
    side.append(moreBtn, delBtn);
    row.append(main, side);
    row.addEventListener("click", (event) => {
      if (event.target.closest("button")) return;
      selectThread(thread.id).catch(() => {});
    });
    row.addEventListener("keydown", (event) => {
      if (event.target !== row) return;
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        selectThread(thread.id).catch(() => {});
      }
    });
    if (state.workbench.thread_actions) {
      row.addEventListener("contextmenu", (event) => {
        event.preventDefault();
        event.stopPropagation();
        openThreadMenu(event.clientX, event.clientY, projectThreadMenuEntries(thread, titleEl, row, root));
      });
    }
    list.append(row);
  }
  wrap.append(list);
  if (!paged) return;
  // 分页尾部：计数 + 加载更多（total/has_more 缺失 ⇒ 不显示，退化为全量）
  const foot = element("div", "project-threads-foot");
  const total = chatState.projectThreadsTotal;
  if (total != null) {
    foot.append(element("span", "project-threads-count", t("chat.threads_paged_count", { n: threads.length, total })));
  }
  if (chatState.projectThreadsHasMore) {
    const more = element("button", "chip-toggle project-threads-more", t("chat.threads_load_more"));
    more.type = "button";
    more.addEventListener("click", async () => {
      more.disabled = true;
      await loadProjectThreadsPage(root, { append: true });
      renderProjectThreadsInto(wrap, root);
    });
    foot.append(more);
  }
  if (foot.children.length) wrap.append(foot);
}

function refreshProjectThreadsBox() {
  const wrap = document.getElementById("project-threads-wrap");
  if (wrap && chatState.mode === "project" && projectState.selectedRoot) {
    renderProjectThreadsInto(wrap, projectState.selectedRoot);
    const firstTab = document.querySelector("#project-workspace .project-tab");
    if (firstTab) firstTab.textContent = `${t("project.tab_threads")} (${projectThreadsFor(projectState.selectedRoot).length})`;
  }
}

async function loadProjectApprovalsInto(wrap, root) {
  let result;
  try {
    result = await api(`/api/chat/approvals?project=${encodeURIComponent(root)}`);
  } catch (error) {
    return;
  }
  if (chatState.mode !== "project" || projectState.tab !== "threads" || projectState.selectedRoot !== root) return;
  const approvals = result.approvals || [];
  const signature = approvals.map((a) => a.id).sort().join(",");
  if (wrap.dataset.signature === signature) return;
  wrap.dataset.signature = signature;
  wrap.replaceChildren();
  if (!approvals.length) {
    wrap.hidden = true;
    return;
  }
  wrap.hidden = false;
  const box = element("div", "project-approval-box");
  const head = element("div", "project-section-head");
  head.append(element("h3", "project-section-title", `${t("project.approval_inbox")} (${approvals.length})`));
  box.append(head, element("p", "project-section-hint", t("project.approval_inbox_hint")));
  for (const approval of approvals) {
    const holder = element("div");
    if (approval.thread_title) holder.append(element("div", "project-approval-thread", approval.thread_title));
    holder.append(buildApprovalCard(approval, () => {
      wrap.dataset.signature = "";
      loadProjectApprovalsInto(wrap, root).catch(() => {});
      loadProjects().catch(() => {});
    }));
    box.append(holder);
  }
  wrap.append(box);
}

async function loadProjectMemoryInto(host, root) {
  let result;
  try {
    result = await api(`/api/projects/memory?root_path=${encodeURIComponent(root)}`);
  } catch (error) {
    if (host.isConnected) host.replaceChildren(element("p", "project-empty-note", t("project.memory_save_failed")));
    return;
  }
  if (projectState.selectedRoot !== root) return;
  projectState.memoryFiles = result.files || [];
  projectState.memoryEnabled = result.enabled !== false;
  // 各 agent 的记忆与历史位置（只读）：取不到不阻塞记忆面板
  try {
    const index = await api(`/api/projects/agent-index?root_path=${encodeURIComponent(root)}`);
    projectState.agentIndex = index && index.enabled !== false ? index : null;
    projectState.agentIndexSupported = true;
  } catch (error) {
    // 接口不可用 → 整块不显示，别给用户一个坏掉的入口
    projectState.agentIndex = null;
    projectState.agentIndexSupported = false;
  }
  renderMemoryPanelContent(host, root);
}

function renderAgentIndexSection() {
  if (!projectState.agentIndexSupported) return null;
  const wrap = element("section", "agent-index-section");
  wrap.append(element("h4", "agent-index-title", t("project.agent_index_title")));
  const index = projectState.agentIndex;
  if (!index) {
    wrap.append(element("p", "project-empty-note", t("project.agent_index_unavailable")));
    return wrap;
  }
  wrap.append(element("p", "project-section-hint", t("project.agent_index_hint")));
  const locations = index.locations || [];
  if (!locations.length) {
    wrap.append(element("p", "project-empty-note", t("project.agent_index_empty")));
  } else {
    for (const item of locations) {
      const card = element("div", "agent-index-card");
      const head = element("div", "agent-index-head");
      head.append(element("strong", "", item.label || item.source));
      head.append(element("span", "agent-index-meta", t("project.agent_index_sessions", { count: item.session_count || 0 })));
      card.append(head);
      const rows = [];
      for (const dir of item.session_dirs || []) rows.push(["project.agent_index_history", dir]);
      for (const file of item.session_files || []) rows.push(["project.agent_index_history", file]);
      for (const mem of item.memory_paths || []) rows.push(["project.agent_index_memory", mem]);
      if (!rows.length) card.append(element("p", "project-empty-note", t("project.agent_index_empty")));
      for (const [labelKey, path] of rows) {
        const row = element("div", "agent-index-row");
        row.append(element("span", "agent-index-label", t(labelKey)));
        row.append(element("code", "agent-index-path", path));
        const copyBtn = element("button", "chip-toggle", t("project.agent_index_copy"));
        copyBtn.type = "button";
        copyBtn.addEventListener("click", async () => {
          const ok = await copyText(path);
          showToast(ok ? t("project.agent_index_copied") : t("project.agent_index_copy_failed"));
        });
        row.append(copyBtn);
        card.append(row);
      }
      wrap.append(card);
    }
  }
  if (index.index_path) {
    const row = element("div", "agent-index-row agent-index-file-row");
    row.append(element("span", "agent-index-label", t("project.agent_index_file")));
    row.append(element("code", "agent-index-path", index.index_path));
    wrap.append(row);
  }
  return wrap;
}

function renderMemoryPanelContent(host, root) {
  host.replaceChildren();
  if (!projectState.memoryEnabled) {
    host.append(element("p", "project-empty-note", t("project.memory_disabled_hint")));
    return;
  }
  const topBar = element("div", "memory-top-bar");
  topBar.append(element("p", "project-section-hint", t("project.organize_hint")));
  const orgBtn = element("button", "button button-accent", projectState.organizing ? t("project.organizing") : t("project.organize_memory"));
  orgBtn.type = "button";
  orgBtn.disabled = projectState.organizing;
  orgBtn.addEventListener("click", () => organizeProjectMemory(host, root).catch(() => {}));
  topBar.append(orgBtn);
  host.append(topBar);
  const subtabs = element("div", "memory-subtabs");
  for (const name of ["PROJECT.md", "DECISIONS.md", "TASKS.md"]) {
    const btn = element("button", "chip-toggle" + (projectState.memoryTab === name ? " is-active" : ""), name);
    btn.type = "button";
    btn.addEventListener("click", () => {
      projectState.memoryTab = name;
      projectState.memoryEditing = false;
      renderMemoryPanelContent(host, root);
    });
    subtabs.append(btn);
  }
  host.append(subtabs);

  const name = projectState.memoryTab;
  const entry = projectState.memoryFiles.find((f) => f.name === name) ||
    { name, content: "", exists: false, mtime_ms: null, path: "" };
  const panel = element("div", "memory-file-panel");
  const metaRow = element("div", "memory-file-meta");
  metaRow.append(element("code", "", entry.path || name));
  const right = element("span");
  if (entry.mtime_ms) right.append(element("span", "", t("project.memory_mtime", { time: formatFullTime(entry.mtime_ms) }) + " "));
  const editBtn = element("button", "chip-toggle", t("project.memory_edit"));
  editBtn.type = "button";
  editBtn.addEventListener("click", () => {
    projectState.memoryEditing = true;
    renderMemoryPanelContent(host, root);
  });
  const initBtn = element("button", "chip-toggle", t("project.memory_init"));
  initBtn.type = "button";
  initBtn.addEventListener("click", async () => {
    initBtn.disabled = true;
    try {
      await api("/api/projects/memory/init", {
        method: "POST",
        body: JSON.stringify({ root_path: root }),
      });
      showToast(t("project.memory_init_done"));
      projectState.memoryEditing = false;
      await loadProjectMemoryInto(host, root);
    } catch (error) {
      showToast(error.payload?.message || t("project.memory_init_failed"));
      initBtn.disabled = false;
    }
  });
  if (entry.exists || projectState.memoryEditing) right.append(editBtn);
  if (entry.mtime_ms || projectState.memoryFiles.some((f) => !f.exists)) right.append(initBtn);
  metaRow.append(right);
  panel.append(metaRow);

  if (projectState.memoryEditing) {
    editBtn.hidden = true;
    const textarea = document.createElement("textarea");
    textarea.className = "memory-editor";
    textarea.value = entry.content || "";
    const actions = element("div", "memory-actions");
    const saveBtn = element("button", "button button-accent", t("project.memory_save"));
    saveBtn.type = "button";
    saveBtn.addEventListener("click", async () => {
      saveBtn.disabled = true;
      try {
        const res = await api("/api/projects/memory/save", {
          method: "POST",
          body: JSON.stringify({ root_path: root, file: name, content: textarea.value }),
        });
        const idx = projectState.memoryFiles.findIndex((f) => f.name === name);
        if (idx >= 0) projectState.memoryFiles[idx] = res.file;
        else projectState.memoryFiles.push(res.file);
        projectState.memoryEditing = false;
        showToast(t("project.memory_saved"));
        renderMemoryPanelContent(host, root);
      } catch (error) {
        showToast(error.payload?.message || t("project.memory_save_failed"));
        saveBtn.disabled = false;
      }
    });
    const cancelBtn = element("button", "button", t("project.memory_cancel"));
    cancelBtn.type = "button";
    cancelBtn.addEventListener("click", () => {
      projectState.memoryEditing = false;
      renderMemoryPanelContent(host, root);
    });
    actions.append(saveBtn, cancelBtn);
    panel.append(textarea, actions);
  } else if (entry.exists) {
    const body = element("div", "memory-file-body md-body");
    body.innerHTML = markdownToHtml(entry.content || "");
    panel.append(body);
  } else {
    panel.append(element("p", "project-empty-note", t("project.memory_not_exists")));
  }
  host.append(panel);
  // 各 agent 的记忆与历史位置（只读索引，接手新 agent 时的地图）
  const agentIndexSection = renderAgentIndexSection();
  if (agentIndexSection) host.append(agentIndexSection);
  if (projectState.memoryEditing) {
    const area = panel.querySelector(".memory-editor");
    if (area) area.focus();
  }
}

async function loadProjectTasksInto(host, root) {
  if (!host || !root || root === "none") return;
  let result;
  try {
    result = await api(`/api/projects/tasks?root_path=${encodeURIComponent(root)}`);
  } catch (error) {
    return;
  }
  if (projectState.selectedRoot !== root || !host.isConnected) return;
  projectState.tasks = result.tasks || [];
  projectState.taskCounts = result.counts || { todo: 0, done: 0, blocked: 0 };
  projectState.tasksEnabled = result.enabled !== false;
  renderProjectTasksContent(host, root);
}

function renderProjectTasksContent(host, root) {
  host.replaceChildren();
  const panel = element("div", "task-panel");
  const c = projectState.taskCounts || { todo: 0, done: 0, blocked: 0 };
  const head = element("div", "project-section-head");
  head.append(element("h3", "project-section-title", t("project.tasks_heading")));
  head.append(element("span", "project-section-hint",
    t("project.tasks_summary", { todo: c.todo, done: c.done, blocked: c.blocked })));
  panel.append(head);
  if (!projectState.tasksEnabled) {
    panel.append(element("p", "project-section-hint", t("project.tasks_disabled_hint")));
    host.append(panel);
    return;
  }

  const addRow = element("div", "task-add-row");
  const input = document.createElement("input");
  input.type = "text";
  input.maxLength = 500;
  input.className = "task-add-input";
  input.placeholder = t("project.task_add_placeholder");
  const agentSelect = document.createElement("select");
  agentSelect.className = "task-dispatch-select";
  const project = projectState.projects.find((p) => p.root_path === root);
  for (const agent of chatState.agents.filter((a) => a.available)) {
    const opt = document.createElement("option");
    opt.value = agent.source;
    opt.textContent = sourceLabel(agent.source);
    agentSelect.append(opt);
  }
  if (project?.default_source) agentSelect.value = project.default_source;
  else if (chatState.selectedAgent) agentSelect.value = chatState.selectedAgent;
  const addBtn = element("button", "button button-accent", t("project.task_add"));
  addBtn.type = "button";
  const submitAdd = async () => {
    const text = input.value.trim();
    if (!text) return;
    await mutateProjectTask(host, root, { action: "add", text }, addBtn);
  };
  addBtn.addEventListener("click", submitAdd);
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.isComposing && event.keyCode !== 229) {
      event.preventDefault();
      submitAdd();
    }
  });
  addRow.append(input, agentSelect, addBtn);
  panel.append(addRow);

  const list = element("div", "task-list");
  for (const task of projectState.tasks) {
    const row = element("div", "task-row" + (task.status === "done" ? " is-done" : ""));
    const statusSel = document.createElement("select");
    statusSel.className = "task-status-select";
    for (const [val, key] of [["todo", "project.task_st_todo"], ["done", "project.task_st_done"], ["blocked", "project.task_st_blocked"]]) {
      const opt = document.createElement("option");
      opt.value = val;
      opt.textContent = t(key);
      statusSel.append(opt);
    }
    statusSel.value = task.status;
    statusSel.addEventListener("change", () => {
      mutateProjectTask(host, root, {
        action: "status", line_no: task.line_no, status: statusSel.value, expected_text: task.text,
      }, statusSel).catch(() => {});
    });

    const main = element("div", "task-body-main");
    const titleSpan = element("span", "task-title-text", task.text);
    titleSpan.title = task.text;
    const startEdit = () => {
      const editInput = document.createElement("input");
      editInput.type = "text";
      editInput.maxLength = 500;
      editInput.className = "task-inline-input";
      editInput.value = task.text;
      titleSpan.replaceWith(editInput);
      editInput.focus();
      editInput.select();
      let settled = false;
      const finish = (commit) => {
        if (settled) return;
        settled = true;
        const val = editInput.value.trim();
        if (commit && val && val !== task.text) {
          mutateProjectTask(host, root, {
            action: "edit", line_no: task.line_no, text: val, expected_text: task.text,
          }).catch(() => {});
        } else {
          renderProjectTasksContent(host, root);
        }
      };
      editInput.addEventListener("keydown", (ev) => {
        if (ev.key === "Enter" && !ev.isComposing) { ev.preventDefault(); finish(true); }
        else if (ev.key === "Escape") { ev.preventDefault(); finish(false); }
      });
      editInput.addEventListener("blur", () => finish(true));
    };
    titleSpan.addEventListener("dblclick", startEdit);
    main.append(titleSpan);
    if (task.last_conclusion) {
      const conclEl = element("div", "task-conclusion", `${t("project.task_conclusion_label")}${task.last_conclusion}`);
      conclEl.title = task.last_conclusion;
      main.append(conclEl);
    }

    if (task.thread_id) {
      const linkedLine = element("div", "task-linked-line");
      const running = Boolean(chatState.streams[task.thread_id]) || Boolean(chatState.activity[task.thread_id]?.active);
      const th = chatState.threads.find((x) => x.id === task.thread_id);
      const pending = th?.approvals_pending || 0;
      const label = running ? t("project.task_running")
        : pending > 0 ? t("chat.approvals_pending_badge", { n: pending })
        : (task.thread_title || t("project.task_thread_open"));
      const chip = element("button", "chip-toggle task-linked-chip", label);
      chip.type = "button";
      chip.title = t("project.task_thread_open");
      if (task.thread_exists !== false) chip.addEventListener("click", () => selectThread(task.thread_id).catch(() => {}));
      linkedLine.append(chip);
      main.append(linkedLine);
    }

    const actions = element("div", "task-row-actions");
    const editBtn = element("button", "chip-toggle", t("project.task_edit"));
    editBtn.type = "button";
    editBtn.addEventListener("click", startEdit);
    const dispatchBtn = element("button", "chip-toggle", task.thread_id ? t("project.task_redispatch") : t("project.task_dispatch"));
    dispatchBtn.type = "button";
    dispatchBtn.disabled = Boolean(task.thread_id && chatState.streams[task.thread_id]);
    dispatchBtn.addEventListener("click", () => dispatchProjectTask(root, task, agentSelect.value || undefined));
    const delBtn = element("button", "chip-toggle", t("project.task_remove"));
    delBtn.type = "button";
    delBtn.addEventListener("click", async () => {
      if (!(await confirmDialog(t("project.task_delete_confirm", { title: task.text })))) return;
      mutateProjectTask(host, root, { action: "remove", line_no: task.line_no, expected_text: task.text }, delBtn).catch(() => {});
    });
    actions.append(editBtn, dispatchBtn, delBtn);
    row.append(statusSel, main, actions);
    list.append(row);
  }
  panel.append(list);
  host.append(panel);
}

async function mutateProjectTask(host, root, payload, button) {
  if (button) button.disabled = true;
  try {
    const result = await api("/api/projects/tasks/update", {
      method: "POST",
      body: JSON.stringify({ root_path: root, ...payload }),
    });
    projectState.tasks = result.tasks || [];
    projectState.taskCounts = result.counts || projectState.taskCounts;
    renderProjectTasksContent(host, root);
  } catch (error) {
    if (error.payload?.code === "tasks_changed") {
      showToast(error.payload.message || t("errcode.tasks_changed"));
      await loadProjectTasksInto(host, root);
    } else {
      showToast(error.payload?.message || t("project.task_save_failed"));
      if (button) button.disabled = false;
    }
  }
}

async function dispatchProjectTask(root, task, source) {
  try {
    const result = await api("/api/projects/tasks/dispatch", {
      method: "POST",
      body: JSON.stringify({ root_path: root, line_no: task.line_no, source }),
    });
    await Promise.all([loadChatThreads(), loadProjects()]);
    if (result.warning) showToast(t("project.dispatch_manual"));
    else showToast(t("project.dispatched"));
    if (result.task_id) {
      chatState.streams[result.thread.id] = { taskId: result.task_id, abort: null, cancelTimer: null, text: "", thinking: "", blocks: [] };
    }
    await selectThread(result.thread.id);
    if (result.task_id) consumeTaskStream(result.thread.id).catch(() => {});
  } catch (error) {
    showToast(error.payload?.message || t("project.task_save_failed"));
  }
}

async function organizeProjectMemory(host, root) {
  if (projectState.organizing) return;
  projectState.organizing = true;
  if (host && host.isConnected) renderMemoryPanelContent(host, root);
  try {
    const agentSel = document.querySelector("#project-tasks-host .task-dispatch-select");
    const result = await api("/api/projects/memory/organize", {
      method: "POST",
      body: JSON.stringify({ root_path: root, source: agentSel?.value || undefined }),
    });
    if (result.thread.source && result.thread.source !== (agentSel?.value || result.thread.source)) {
      showToast(t("chat.quota_switched", { agent: sourceLabel(result.thread.source) }));
    } else if (!result.warning) {
      showToast(t("project.organize_started"));
    }
    if (result.warning) showToast(t("project.dispatch_manual"));
    if (result.task_id) {
      chatState.streams[result.thread.id] = { taskId: result.task_id, abort: null, cancelTimer: null, text: "", thinking: "", blocks: [] };
    }
    await selectThread(result.thread.id);
    if (result.task_id) {
      consumeTaskStream(result.thread.id).catch(() => {}).finally(() => {
        projectState.organizing = false;
        const curHost = document.querySelector(".memory-panel-host");
        if (curHost && chatState.mode === "project" && projectState.tab === "memory" && projectState.selectedRoot === root && !projectState.memoryEditing) {
          loadProjectMemoryInto(curHost, root).catch(() => {});
        }
      });
    } else {
      projectState.organizing = false;
    }
  } catch (error) {
    projectState.organizing = false;
    if (host && host.isConnected) renderMemoryPanelContent(host, root);
    showToast(error.payload?.message || t("project.organize_failed"));
  }
}

function startNewThreadInProject(root) {
  if (root && root !== "none") {
    chatState.presetProjectRoot = root;
    chatState.workdirExpanded = false;
    const project = projectState.projects.find((p) => p.root_path === root);
    if (project?.default_source && chatState.agents.some((a) => a.source === project.default_source && a.available)) {
      chatState.selectedAgent = project.default_source;
      for (const pill of document.querySelectorAll("#agent-pills .agent-pill")) {
        pill.classList.toggle("is-active", pill.dataset.source === chatState.selectedAgent);
      }
    }
  } else {
    chatState.presetProjectRoot = null;
    chatState.workdirExpanded = true;
  }
  document.getElementById("chat-workdir").value = chatState.presetProjectRoot || "";
  setChatMode("start");
  document.getElementById("chat-input").focus();
}

function renderStartProjectBanner() {
  const banner = document.getElementById("start-project-banner");
  if (!banner) return;
  document.getElementById("workdir-toggle").hidden = Boolean(projectState.enabled && chatState.presetProjectRoot);
  if (!projectState.enabled || !chatState.presetProjectRoot) {
    banner.hidden = true;
    return;
  }
  banner.hidden = false;
  const clearBtn = element("button", "chip-toggle", t("chat.clear_preset"));
  clearBtn.type = "button";
  clearBtn.addEventListener("click", () => {
    chatState.presetProjectRoot = null;
    chatState.workdirExpanded = true;
    document.getElementById("chat-workdir").value = "";
    setChatMode("start");
    document.getElementById("chat-workdir").focus();
  });
  banner.replaceChildren(
    element("span", "", t("chat.preset_project", { name: projectDisplayName(chatState.presetProjectRoot) })),
    clearBtn,
  );
}

async function addProjectFlow() {
  fsState.mode = "dir";
  fsState.onChoose = (entry) => {
    addProjectByPath(entry.path).catch(() => {});
  };
  const title = document.getElementById("fs-title");
  if (title) title.textContent = t("project.pick_dir");
  const initial = projectState.selectedRoot && projectState.selectedRoot !== "none"
    ? projectState.selectedRoot : null;
  fsNavigate(initial).catch(() => {});
  document.getElementById("fs-dialog").showModal();
}

async function addProjectByPath(path) {
  try {
    const result = await api("/api/projects/add", {
      method: "POST",
      body: JSON.stringify({ path }),
    });
    await Promise.all([loadProjects(), loadChatThreads()]);
    showToast(t("project.added", { name: result.project.name }));
    await openProject(result.project.root_path);
  } catch (error) {
    showToast(error.payload?.message || t("project.add_failed"));
  }
}

// ---- 回合外活动（agent 在本回合结束后仍在继续工作）----
//
// 2026-12-23 现场：kimi 把长跑命令放进 detached 后台任务，ACP 的 session/prompt
// 已经回了 end_turn，agent 之后仍继续发 session/update。我们此前把这些更新整段
// 丢弃，界面却显示「完成于 07:07」——用户不知道 agent 还在干活，很可能直接关掉
// 软件。现在后端把这类线程标出来，界面两处提示：侧栏条目 + 输入框上方横幅。

let attentionPollTick = 0;
async function loadChatActivity() {
  let result = { threads: [] };
  try {
    result = await api("/api/chat/activity");
  } catch (error) {
    return;
  }
  const map = {};
  for (const item of result.threads || []) {
    if (item && item.id) map[item.id] = item;
  }
  chatState.activity = map;
  applyActivityBadges();
  renderBackgroundNotice();
  if (result.active_quiet_secs && typeof result.active_quiet_secs === "object") {
    runStatus.quietSecs = new Map(Object.entries(result.active_quiet_secs).map(([k, v]) => [k, Number(v) || 0]));
  }
  if (result.protocol_states && typeof result.protocol_states === "object") {
    if (!chatState.protocolStateByThread) chatState.protocolStateByThread = {};
    for (const [tid, snap] of Object.entries(result.protocol_states)) {
      if (snap && snap.state_reported !== false) chatState.protocolStateByThread[tid] = snap;
    }
  }
  renderRunningMetaExtras();
  syncPostTurnMessagesToView(map);
  attentionPollTick += 1;
  if (attentionPollTick % 2 === 0 && !document.hidden) refreshAttentionSummary().catch(() => {});
}

// 回合外落库消息同步：后端把回合外内容写进独立 assistant 行（同一 message_id 原地更新，
// 收束时终写并移出 /api/chat/activity）。这里按 persisted_revision 变化或收束信号自动把
// 最新落库内容补进正在查看的消息流，不需要用户发消息或重新点选线程才看见。
const postTurnSyncTrack = {}; // threadId → { revision, messageId, settled }
const postTurnSyncInflight = new Set();

function threadMessagesFingerprint(result) {
  const parts = [];
  const underlay = Array.isArray(result.underlay) ? result.underlay : [];
  for (const u of underlay) {
    parts.push(`u:${u.role || ""}:${(u.text || "").length}:${u.timestamp || ""}`);
  }
  const msgs = Array.isArray(result.messages) ? result.messages : [];
  for (const m of msgs) {
    // 压缩点现在会渲染成可见条目，纳入指纹（跳过会导致新增压缩点不重绘）
    const blocksText = Array.isArray(m.blocks) ? JSON.stringify(m.blocks) : "";
    parts.push(`${m.id}:${m.timeline_seq ?? ""}:${m.segment_closed ? 1 : 0}:${m.role}:${m.text || ""}:${m.steer_state || ""}:${m.duration_ms ?? ""}:${blocksText}:${(m.attachments || []).length}`);
  }
  return parts.join("|");
}

// 还没进聊天历史的插话 id：只有「仍在本机排队、尚未下发给 agent」的才挡在历史外。
// 已下发的（sending / dispatched）已经在 agent 手里，按用户的要求就该进聊天历史，
// 而且之后的模型回复要排在它后面——继续把它挡在历史外，用户看到的顺序就成了
// 「模型回复在前、插话在后」，插话像是跑到了回合末尾。
const messageRenderSigs = new WeakMap();

function ensureStreamSegments(stream) {
  if (!stream) return { segmentOrder: [], segments: {} };
  if (!Array.isArray(stream.segmentOrder)) stream.segmentOrder = [];
  if (!stream.segments || typeof stream.segments !== "object") stream.segments = {};
  if (!Array.isArray(stream.blocks)) stream.blocks = [];
  if (!stream.segments["legacy-live"]) stream.segments["legacy-live"] = stream.blocks;
  else if (stream.segments["legacy-live"] !== stream.blocks) stream.blocks = stream.segments["legacy-live"];
  return stream;
}

function segmentBucketForEvent(stream, event) {
  const s = ensureStreamSegments(stream);
  const key = event && event.segment_message_id != null ? String(event.segment_message_id) : "legacy-live";
  if (!Object.prototype.hasOwnProperty.call(s.segments, key) || !Array.isArray(s.segments[key])) s.segments[key] = [];
  if (!s.segmentOrder.includes(key)) s.segmentOrder.push(key);
  if (key === "legacy-live") s.segments[key] = s.blocks;
  return s.segments[key];
}

function mergePersistedAndLiveSegments(messages, stream) {
  const s = ensureStreamSegments(stream);
  const ordered = [...(Array.isArray(messages) ? messages : [])]
    .sort((a, b) => Number(a.timeline_seq ?? a.id ?? 0) - Number(b.timeline_seq ?? b.id ?? 0));
  const out = [];
  const seen = new Set();
  for (const msg of ordered) {
    if (!msg || msg.id == null) continue;
    const key = String(msg.id);
    seen.add(key);
    const bucket = s.segments[key];
    const liveBlocks = Array.isArray(bucket) && bucket.length ? bucket : null;
    out.push({ nodeKey: "m:" + key, messageId: msg.id, msg, liveBlocks, isLive: Boolean(liveBlocks), ts: msg.timeline_seq });
  }
  for (const rawKey of s.segmentOrder) {
    const key = String(rawKey);
    if (seen.has(key)) continue;
    const bucket = s.segments[key];
    if (Array.isArray(bucket) && bucket.length) {
      out.push({ nodeKey: "m:" + key, messageId: key, msg: null, liveBlocks: bucket, isLive: true, ts: null });
    }
  }
  return out;
}

function steerFingerprint(list) {
  return (Array.isArray(list) ? list : [])
    .map((item) => `${item.id}:${item.state || ""}`)
    .join(",");
}

function viewMessagesFingerprint(result, threadId) {
  return `${threadMessagesFingerprint(result)}|seq:${(result.messages || []).map((m) => `${m.timeline_seq ?? m.id}:${m.segment_closed ? 1 : 0}:${m.steer_state || ""}`).join(",")}`;
}
function syncPostTurnMessagesToView(map) {
  const viewId = chatState.activeThreadId;
  for (const id of Object.keys(postTurnSyncTrack)) {
    if (!map[id] && (id !== viewId || postTurnSyncTrack[id].settled)) {
      delete postTurnSyncTrack[id];
    }
  }
  const doSync = (tid, nextTrack) => {
    if (postTurnSyncInflight.has(tid)) return;
    postTurnSyncInflight.add(tid);
    refreshThreadMessagesFromPostTurn(tid)
      .then((status) => {
        if (status === "ok" || status === "skip") postTurnSyncTrack[tid] = nextTrack;
      })
      .finally(() => { postTurnSyncInflight.delete(tid); });
  };
  const candidates = new Set([...Object.keys(postTurnSyncTrack), ...Object.keys(map)]);
  for (const tid of candidates) {
    const item = map[tid];
    if (tid !== viewId) {
      if (item) {
        postTurnSyncTrack[tid] = {
          revision: Number(item.persisted_revision || 0),
          messageId: item.message_id ?? null,
          settled: false,
        };
      } else {
        delete postTurnSyncTrack[tid];
      }
      continue;
    }
    const prev = postTurnSyncTrack[tid];
    if (item) {
      const next = {
        revision: Number(item.persisted_revision || 0),
        messageId: item.message_id ?? null,
        settled: false,
      };
      if (!prev || prev.settled || prev.revision !== next.revision || prev.messageId !== next.messageId) {
        doSync(tid, next);
      }
    } else if (prev && !prev.settled) {
      doSync(tid, { ...prev, settled: true });
    }
  }
}

async function applyThreadHistoryResult(threadId, result) {
  if (chatState.activeThreadId !== threadId || chatState.mode !== "thread") return "skip";
  const container = document.getElementById("chat-messages");
  if (!container) return "skip";
  const thread = result.thread || chatState.activeThread;
  const prevScrollTop = container.scrollTop;
  const nearBottom = container.scrollHeight - container.scrollTop - container.clientHeight < 80;
  renderThreadMessageList(container, thread, result);
  keepTypingIndicatorLast();
  if (nearBottom) container.scrollTop = container.scrollHeight;
  else container.scrollTop = prevScrollTop;
  return "ok";
}

async function refreshThreadMessagesFromPostTurn(threadId) {
  if (chatState.activeThreadId !== threadId || chatState.mode !== "thread") return "skip";
  let result;
  try { result = await api(`/api/chat/thread?id=${encodeURIComponent(threadId)}`); }
  catch (error) { return "defer"; }
  if (chatState.activeThreadId !== threadId || chatState.mode !== "thread") return "skip";
  const container = document.getElementById("chat-messages");
  if (container && container.dataset.messagesFingerprint === viewMessagesFingerprint(result, threadId)) return "ok";
  return applyThreadHistoryResult(threadId, result);
}


async function refreshThreadMessagesDuringStream(threadId) {
  if (chatState.activeThreadId !== threadId) return "skip";
  return fetchThreadAndApply(threadId);
}

async function fetchThreadAndApply(threadId) {
  let result;
  try { result = await api(`/api/chat/thread?id=${encodeURIComponent(threadId)}`); }
  catch (error) { return "defer"; }
  return applyThreadHistoryResult(threadId, result);
}
const boundaryRefreshChains = new Map();
function scheduleBoundaryRefresh(threadId) {
  const prev = boundaryRefreshChains.get(threadId) || Promise.resolve();
  const run = prev.catch(() => {}).then(() => fetchThreadAndApply(threadId));
  boundaryRefreshChains.set(threadId, run);
  run.finally(() => { if (boundaryRefreshChains.get(threadId) === run) boundaryRefreshChains.delete(threadId); });
}

// 侧栏条目上的「后台运行中」标记（增量改 DOM，不重建列表——重建会打断行内改名）
function applyActivityBadges() {
  for (const item of document.querySelectorAll(".thread-item[data-thread-id]")) {
    const marker = item.querySelector(".thread-running");
    if (!marker) continue;
    const activity = chatState.activity[item.dataset.threadId];
    if (!activity || !activity.active) {
      marker.hidden = true;
      continue;
    }
    marker.hidden = false;
    marker.title = activity.preview || t("chat.background_badge");
  }
}

// 输入框上方的紧凑后台运行条：左侧旋转动画标志 + 每个未收束后台工具一个动态图标
let bgDetailState = null; // { threadId, toolId, lastTool, settled }

function cleanBgToolTitle(raw) {
  const cleaned = String(raw || "").replace(/^(Running|Starting background|Executing)\s*:\s*/i, "").trim();
  return cleaned || String(raw || "").trim() || t("chat.step_tool");
}

function isBgSubagent(tool) {
  return Boolean(tool && (tool.is_subagent || tool.subagent_type));
}

function bgSubagentLabel(tool) {
  const stype = String(tool?.subagent_type || "").trim();
  const desc = String(tool?.description || "").trim()
    || cleanBgToolTitle(tool?.title).replace(/^(background\s+)?\S+\s+agent:\s*/i, "").trim();
  if (stype && desc && stype !== desc) return `${stype} · ${desc}`;
  return stype || desc || cleanBgToolTitle(tool?.title);
}

// 协议上报的后台工作项（权威事实）：把 agent 的 background 列表项映射成
// 与「未收束工具」同构的对象，图标/详情一套逻辑通吃。
// agent 上报了列表就以它为准（规范：快照即事实）；没上报才退回推断。
// id 加 "d:" 前缀，与推断项的 toolCallId 空间隔离，避免同 id 互相覆盖。
function declaredBgTool(item) {
  const kind = String(item?.kind || "");
  const rawId = String(item?.id ?? "");
  const label = String(item?.label ?? "") || rawId;
  const base = {
    id: `d:${rawId}`,
    raw_id: rawId,
    title: label,
    status: "in_progress",
    declared: true,
  };
  if (kind === "subagent") return { ...base, kind: "subagent", is_subagent: true, subagent_type: "" };
  if (kind === "terminal") return { ...base, kind: "execute" };
  return { ...base, kind: "tool" };
}

// 返回 null 表示 agent 从未上报工作列表（= 不能当成「没有」）
function declaredBgTools(activity) {
  const declared = activity?.declared;
  if (!Array.isArray(declared)) return null;
  return declared
    .map(declaredBgTool)
    .filter((tool) => tool.raw_id !== "" || tool.title !== "");
}

// 后台任务图标：已知类型用统一图标集，未知类型用通用工具图标
function bgToolIcon(tool) {
  if (isBgSubagent(tool)) return "bot";
  const kind = String(tool?.kind || "");
  const title = String(tool?.title || "");
  if (kind === "execute" || /^(Running|Starting background|Executing)\s*:/i.test(title)) return "terminal";
  if (kind === "read") return "file";
  if (kind === "edit") return "pencil";
  if (kind === "search") return "search";
  if (kind === "think") return "circle-half";
  if (kind === "fetch") return "link";
  return "tool";
}

function syncBgTaskIcons(host, tools) {
  const byId = new Map();
  for (const btn of Array.from(host.children)) {
    const id = btn.dataset.toolId;
    if (tools.some((tool) => String(tool.id) === id)) byId.set(id, btn);
    else btn.remove();
  }
  const ordered = [];
  for (const tool of tools) {
    const id = String(tool.id);
    let btn = byId.get(id);
    if (!btn) {
      btn = element("button", "bg-task-icon");
      btn.type = "button";
      btn.dataset.toolId = id;
      btn.append(iconSpan(bgToolIcon(tool), "bg-task-glyph"));
      btn.addEventListener("click", () => {
        if (btn._toolSnapshot) openTaskDetailDialog(btn._toolSnapshot);
      });
    }
    btn._toolSnapshot = tool;
    btn.classList.toggle("is-subagent", isBgSubagent(tool));
    const glyph = bgToolIcon(tool);
    const glyphEl = btn.firstElementChild;
    if (glyphEl && glyphEl.dataset.icon !== glyph) {
      glyphEl.innerHTML = iconSvg(glyph);
      glyphEl.dataset.icon = glyph;
    }
    const label = isBgSubagent(tool) ? bgSubagentLabel(tool) : cleanBgToolTitle(tool.title || tool.kind || "");
    const tip = t("chat.bg_open_detail", { label: label.slice(0, 90) });
    if (btn.title !== tip) btn.title = tip;
    if (btn.getAttribute("aria-label") !== tip) btn.setAttribute("aria-label", tip);
    ordered.push(btn);
  }
  let cursor = host.firstElementChild;
  for (const btn of ordered) {
    if (btn === cursor) cursor = cursor.nextElementSibling;
    else host.insertBefore(btn, cursor);
  }
}

function ensureTaskDetailDialog() {
  let dialog = document.getElementById("task-detail-dialog");
  if (dialog) return dialog;
  dialog = document.createElement("dialog");
  dialog.id = "task-detail-dialog";
  dialog.className = "session-dialog task-detail-dialog";
  dialog.setAttribute("aria-labelledby", "task-detail-heading");

  const top = element("div", "dialog-topline");
  const heading = element("h3", "", t("chat.task_detail_title"));
  heading.id = "task-detail-heading";
  top.append(heading);
  const closeBtn = element("button", "text-button", t("dialog.close"));
  closeBtn.type = "button";
  closeBtn.addEventListener("click", () => dialog.close());
  top.append(closeBtn);

  const statusLine = element("div", "task-detail-statusline");
  const badge = element("span", "task-detail-badge", "");
  badge.id = "task-detail-status";
  const toolTitle = element("span", "task-detail-tool-title", "");
  toolTitle.id = "task-detail-tool-title";
  statusLine.append(badge, toolTitle);

  const subMeta = element("div", "task-detail-submeta", "");
  subMeta.id = "task-detail-subagent-meta";
  subMeta.hidden = true;
  const hint = element("div", "task-detail-hint", "");
  hint.id = "task-detail-hint";
  hint.hidden = true;

  const cmdSec = element("div", "task-detail-section");
  const cmdLabel = element("div", "task-detail-label", t("chat.task_detail_command"));
  cmdLabel.id = "task-detail-command-label";
  const cmdPre = element("pre", "task-detail-pre", "");
  cmdPre.id = "task-detail-command";
  cmdSec.append(cmdLabel, cmdPre);

  const outSec = element("div", "task-detail-section");
  const outLabel = element("div", "task-detail-label", t("chat.task_detail_output"));
  outLabel.id = "task-detail-output-label";
  const outPre = element("pre", "task-detail-pre task-detail-output", "");
  outPre.id = "task-detail-output";
  outSec.append(outLabel, outPre);

  const footer = element("div", "task-detail-footer");
  const metaSpan = element("span", "task-detail-meta", "");
  metaSpan.id = "task-detail-meta";
  const viewBtn = element("button", "button button-accent", t("chat.task_detail_view_thread"));
  viewBtn.id = "task-detail-view-thread";
  viewBtn.type = "button";
  viewBtn.addEventListener("click", () => {
    const threadId = bgDetailState?.threadId || chatState.activeThreadId;
    dialog.close();
    if (threadId) selectThread(threadId).catch(() => {});
  });
  footer.append(metaSpan, viewBtn);

  dialog.append(top, statusLine, subMeta, hint, cmdSec, outSec, footer);
  dialog.addEventListener("close", () => { bgDetailState = null; });
  document.body.append(dialog);
  return dialog;
}

function bgToolStatusBadge(tool, settled) {
  const status = String(tool?.status || "");
  if (status === "completed") return { text: t("chat.task_status_completed"), done: true };
  if (status === "failed") return { text: t("chat.task_status_failed"), done: true };
  if (status === "cancelled") return { text: t("chat.task_status_cancelled"), done: true };
  if (settled) return { text: t("chat.task_status_settled"), done: true };
  return { text: t("chat.task_status_running"), done: false };
}

function renderTaskDetailDialog() {
  const dialog = document.getElementById("task-detail-dialog");
  if (!dialog || !dialog.open || !bgDetailState) return;
  if (chatState.activeThreadId !== bgDetailState.threadId) {
    dialog.close();
    return;
  }
  const activity = chatState.activity[bgDetailState.threadId];
  const inferredTools = (activity && Array.isArray(activity.tools)) ? activity.tools : [];
  // 协议上报的后台工作项也要能被找到：否则会被误判成「已结束」
  const liveTools = [...inferredTools, ...(declaredBgTools(activity) || [])];
  const found = liveTools.find((tool) => String(tool?.id) === bgDetailState.toolId);
  if (found) {
    bgDetailState.lastTool = found;
    bgDetailState.settled = false;
  } else {
    bgDetailState.settled = true;
  }
  const tool = bgDetailState.lastTool || {};
  const sub = isBgSubagent(tool);
  const badge = bgToolStatusBadge(tool, bgDetailState.settled);
  const badgeEl = document.getElementById("task-detail-status");
  badgeEl.textContent = badge.text;
  badgeEl.classList.toggle("is-done", badge.done);
  const headingEl = document.getElementById("task-detail-heading");
  if (headingEl) headingEl.textContent = sub ? t("chat.subagent_detail_title") : t("chat.task_detail_title");
  document.getElementById("task-detail-tool-title").textContent = sub
    ? bgSubagentLabel(tool)
    : cleanBgToolTitle(tool.title || tool.kind || "");

  const subMetaEl = document.getElementById("task-detail-subagent-meta");
  const hintEl = document.getElementById("task-detail-hint");
  const cmdLabelEl = document.getElementById("task-detail-command-label");
  const outLabelEl = document.getElementById("task-detail-output-label");
  if (subMetaEl) {
    if (sub) {
      const parts = [];
      if (tool.subagent_type) parts.push(String(tool.subagent_type));
      if (typeof tool.run_in_background === "boolean") {
        parts.push(t(tool.run_in_background ? "chat.subagent_run_bg" : "chat.subagent_run_fg"));
      }
      subMetaEl.textContent = parts.join(" · ");
      subMetaEl.hidden = !parts.length;
    } else {
      subMetaEl.hidden = true;
      subMetaEl.textContent = "";
    }
  }
  if (hintEl) {
    hintEl.hidden = !(sub && !badge.done);
    hintEl.textContent = sub && !badge.done ? t("chat.subagent_no_terminal_hint") : "";
  }
  if (cmdLabelEl) cmdLabelEl.textContent = sub ? t("chat.subagent_prompt_label") : t("chat.task_detail_command");
  if (outLabelEl) outLabelEl.textContent = sub ? t("chat.subagent_result_label") : t("chat.task_detail_output");

  const detail = tool.detail && typeof tool.detail === "object" ? tool.detail : {};
  let cmdText = "";
  if (sub) {
    cmdText = tool.prompt
      || (detail.raw_input && typeof detail.raw_input.prompt === "string" ? detail.raw_input.prompt : "")
      || tool.description
      || "";
  } else if (tool.command) {
    cmdText = tool.command;
  } else if (detail.raw_input && typeof detail.raw_input === "object" && Object.keys(detail.raw_input).length) {
    cmdText = JSON.stringify(detail.raw_input, null, 2);
  } else if (tool.title) {
    cmdText = cleanBgToolTitle(tool.title);
  }
  const cmdEl = document.getElementById("task-detail-command");
  cmdEl.textContent = cmdText || t("chat.task_detail_no_data");

  const outText = tool.output || activity?.preview || t("chat.task_detail_no_data");
  const outEl = document.getElementById("task-detail-output");
  const atBottom = outEl.scrollHeight - outEl.scrollTop - outEl.clientHeight < 40;
  if (outEl.textContent !== outText) {
    outEl.textContent = outText;
    if (atBottom) outEl.scrollTop = outEl.scrollHeight;
  }

  const updated = tool.updated_at || activity?.updated_at;
  let meta = t("chat.task_detail_meta_updated", { time: updated ? formatFullTime(updated) : t("common.unknown") });
  const quietSecs = Number(activity?.quiet_secs || 0);
  if (quietSecs >= 60 && !bgDetailState.settled) {
    meta += ` · ${t("chat.bg_quiet_minutes", { n: Math.max(1, Math.floor(quietSecs / 60)) })}`;
  }
  document.getElementById("task-detail-meta").textContent = meta;
}

function openTaskDetailDialog(tool) {
  const threadId = chatState.activeThreadId;
  if (!threadId || !tool || tool.id == null) return;
  const dialog = ensureTaskDetailDialog();
  bgDetailState = { threadId, toolId: String(tool.id), lastTool: tool, settled: false };
  if (!dialog.open) dialog.showModal();
  renderTaskDetailDialog();
}

function renderBackgroundNotice() {
  const box = document.getElementById("chat-background");
  if (!box) return;
  const activity = chatState.activity[chatState.activeThreadId];
  if (!activity || !activity.active) {
    box.hidden = true;
    renderTaskDetailDialog();
    return;
  }
  let iconsHost = box.querySelector(".bg-task-icons");
  if (!iconsHost) {
    const main = element("div", "bg-status-main");
    main.append(
      element("span", "bg-status-spinner"),
      element("span", "bg-status-label", ""),
      element("span", "bg-status-meta", ""),
    );
    main.children[1].id = "bg-status-label";
    main.children[2].id = "bg-status-meta";
    iconsHost = element("div", "bg-task-icons");
    const preview = element("span", "bg-inline-preview", "");
    preview.id = "bg-inline-preview";
    preview.hidden = true;
    const refresh = element("button", "button chat-background-refresh", t("chat.background_refresh"));
    refresh.id = "bg-refresh-progress";
    refresh.type = "button";
    refresh.onclick = () => {
      if (chatState.activeThreadId) selectThread(chatState.activeThreadId).catch(() => {});
    };
    box.replaceChildren(main, iconsHost, preview, refresh);
  }
  const declaredTools = declaredBgTools(activity);
  const inferredTools = (Array.isArray(activity.tools) ? activity.tools : []).filter((tool) => tool && tool.id != null);
  // 协议上报了列表就是权威事实；没上报才用「未收束工具」推断
  const tools = declaredTools !== null ? declaredTools : inferredTools;
  const quietSecs = Number(activity.quiet_secs || 0);
  const isQuiet = quietSecs >= 60;
  box.classList.toggle("is-quiet", isQuiet);
  const labelEl = document.getElementById("bg-status-label");
  if (declaredTools !== null) {
    labelEl.textContent = tools.length
      ? t("chat.bg_declared_label", { n: String(tools.length) })
      : t("chat.bg_declared_empty");
  } else {
    labelEl.textContent = tools.length ? t("chat.bg_running_label") : t("chat.bg_active_label");
  }
  let meta = isQuiet
    ? t("chat.bg_quiet_minutes", { n: Math.max(1, Math.floor(quietSecs / 60)) })
    : (activity.updated_at ? t("chat.background_updated", { time: formatTime(activity.updated_at) }) : "");
  if (declaredTools === null && tools.length) {
    const hint = t("chat.bg_not_declared");
    meta = meta ? `${meta} · ${hint}` : hint;
  }
  document.getElementById("bg-status-meta").textContent = meta;
  syncBgTaskIcons(iconsHost, tools);
  const previewEl = document.getElementById("bg-inline-preview");
  if (!tools.length && activity.preview) {
    previewEl.hidden = false;
    const fullPreview = String(activity.preview);
    const shortPreview = fullPreview.length > 48 ? `${fullPreview.slice(0, 48)}…` : fullPreview;
    if (previewEl.textContent !== shortPreview) previewEl.textContent = shortPreview;
    previewEl.title = fullPreview;
  } else {
    previewEl.hidden = true;
  }
  box.hidden = false;
  renderTaskDetailDialog();
}

function startActivityPolling() {
  if (chatState.activityTimer) return;
  loadChatActivity().catch(() => {});
  let tick = 0;
  chatState.activityTimer = setInterval(() => {
    if (document.hidden) return;
    const view = document.getElementById("view-chat");
    if (view && view.hidden) return;
    loadChatActivity().catch(() => {});
    if (projectState.enabled) {
      loadProjects().catch(() => {});
      tick += 1;
      if (tick % 2 === 0 && chatState.mode === "project" && projectState.tab === "threads") {
        const wrap = document.getElementById("project-approvals-wrap");
        if (wrap && projectState.selectedRoot) loadProjectApprovalsInto(wrap, projectState.selectedRoot).catch(() => {});
      }
      if (tick % 4 === 0 && chatState.mode === "project" && projectState.tab === "memory" && !projectState.memoryEditing) {
        const tHost = document.getElementById("project-tasks-host");
        if (tHost && projectState.selectedRoot && projectState.selectedRoot !== "none" && !tHost.contains(document.activeElement)) {
          loadProjectTasksInto(tHost, projectState.selectedRoot).catch(() => {});
        }
      }
    }
  }, 4000);
}

// 线程条目右键菜单：重命名 / 归档 / 导出 / 删除。仅 thread_actions 能力开启时启用
// （Rust 后端专属能力；Python 版无这些端点，前端自动退化为无菜单）
function attachThreadContextMenu(item, thread, titleEl) {
  if (!state.workbench.thread_actions) return;
  const entries = () => [
    { label: t("chat.thread_rename"), run: () => renameThreadInline(item, thread, titleEl) },
    ...threadMetaMenuEntries(thread),
    { label: t("chat.thread_archive"), run: () => archiveThread(thread) },
    { label: t("export.thread_item"), run: () => exportThread(thread) },
    { label: t("chat.thread_delete"), run: () => deleteThread(thread) },
  ];
  item.addEventListener("contextmenu", (event) => {
    event.preventDefault();
    event.stopPropagation();
    openThreadMenu(event.clientX, event.clientY, entries());
  });
  // 键盘可达：焦点在条目上按 ContextMenu 键 / Shift+F10 等效于右键
  item.addEventListener("keydown", (event) => {
    if (event.key !== "ContextMenu" && !(event.key === "F10" && event.shiftKey)) return;
    event.preventDefault();
    const rect = item.getBoundingClientRect();
    openThreadMenu(rect.left + 24, rect.top + rect.height / 2, entries());
  });
}

// 全局唯一的右键菜单浮层（挂在 body 上，避免被侧栏 overflow 裁掉）
let threadMenu = null;
let threadMenuPos = { x: 0, y: 0 };
function closeThreadMenu() {
  if (threadMenu) threadMenu.hidden = true;
  for (const btn of document.querySelectorAll('.row-menu-btn[aria-expanded="true"]')) btn.setAttribute("aria-expanded", "false");
  for (const btn of document.querySelectorAll('.project-hero-more[aria-expanded="true"]')) btn.setAttribute("aria-expanded", "false");
}
function openThreadMenu(x, y, entries) {
  threadMenuPos = { x, y };
  if (!threadMenu) {
    threadMenu = element("div", "thread-context-menu");
    threadMenu.setAttribute("role", "menu");
    threadMenu.hidden = true;
    document.body.append(threadMenu);
  }
  threadMenu.replaceChildren();
  for (const entry of entries) {
    const button = element("button", "session-action-item", entry.label);
    button.type = "button";
    button.setAttribute("role", "menuitem");
    button.addEventListener("click", (event) => {
      event.stopPropagation();
      closeThreadMenu();
      entry.run();
    });
    threadMenu.append(button);
  }
  threadMenu.hidden = false;
  // 贴边翻转：超出视口时向内收
  const rect = threadMenu.getBoundingClientRect();
  const left = Math.max(8, Math.min(x, window.innerWidth - rect.width - 8));
  const top = Math.max(8, Math.min(y, window.innerHeight - rect.height - 8));
  threadMenu.style.left = `${left}px`;
  threadMenu.style.top = `${top}px`;
}

function renameThreadInline(item, thread, titleEl) {
  const input = document.createElement("input");
  input.type = "text";
  input.maxLength = 60;
  input.value = thread.title || "";
  input.className = "thread-rename-input";
  titleEl.replaceChildren(input);
  input.focus();
  input.select();
  const commit = async () => {
    const title = input.value.trim();
    if (!title || title === thread.title) {
      renderThreadList();
      refreshProjectThreadsBox();
      return;
    }
    try {
      await api("/api/chat/threads/rename", {
        method: "POST",
        body: JSON.stringify({ thread_id: thread.id, title }),
      });
      thread.title = title;
      if (chatState.activeThreadId === thread.id) {
        const headerTitle = document.getElementById("chat-title");
        headerTitle.textContent = title;
        headerTitle.title = title;
        if (chatState.activeThread) chatState.activeThread.title = title;
      }
      renderThreadList();
      refreshProjectThreadsBox();
      showToast(t("toast.thread_renamed"));
    } catch (error) {
      showToast(t("toast.thread_rename_failed"));
      renderThreadList();
      refreshProjectThreadsBox();
    }
  };
  input.addEventListener("click", (event) => event.stopPropagation());
  input.addEventListener("keydown", (event) => {
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      commit();
    } else if (event.key === "Escape") {
      renderThreadList();
    }
  });
  input.addEventListener("blur", commit);
}

async function selectThread(threadId) {
  saveComposerDraft();
  chatState.activeThreadId = threadId;
  restoreComposerDraft();
  renderBackgroundNotice();
  let result;
  try {
    result = await api(`/api/chat/thread?id=${encodeURIComponent(threadId)}`);
  } catch (error) {
    showToast(t("chat.thread_load_failed"));
    return;
  }
  setChatMode("thread");
  setSidebarDrawerOpen(false);
  for (const item of document.querySelectorAll(".thread-item")) {
    if (item.dataset.threadId) item.classList.toggle("is-active", item.dataset.threadId === threadId);
  }
  const thread = result.thread;
  chatState.activeThread = thread;
  saveLastThreadId(thread.id);
  chatState.activeThreadSteerMode = result.steer_mode || "queue_turn";
  renderUsageMeter();
  renderDock(); // P1-1：dock 内容随选中线程切换
  if (projectState.enabled) {
    projectState.selectedRoot = thread.project_root || "none";
    renderThreadList();
  }
  loadSidebarProjectConversations(thread.project_root || "none").catch(() => {});
  const breadcrumb = document.getElementById("chat-breadcrumb");
  if (breadcrumb) {
    breadcrumb.hidden = !projectState.enabled;
    breadcrumb.replaceChildren();
    if (projectState.enabled) {
      const backBtn = element("button", "chat-breadcrumb-btn",
        t("chat.breadcrumb_back", { name: projectDisplayName(projectState.selectedRoot) }));
      backBtn.type = "button";
      backBtn.addEventListener("click", () => {
        openProject(projectState.selectedRoot || "none").catch(() => {});
      });
      breadcrumb.append(backBtn);
    }
  }
  const header = document.getElementById("chat-header");
  const headerInner = header.querySelector(".chat-header-inner") || header;
  const existingMark = headerInner.querySelector(".tool-mark");
  if (existingMark) existingMark.remove();
  headerInner.prepend(makeToolMark(thread.source));
  const titleEl = document.getElementById("chat-title");
  titleEl.textContent = thread.title || t("chat.title");
  titleEl.title = thread.title || t("chat.title");
  // 项目路径：标题下方显著显示（文件夹图标 + 等宽完整路径）
  const workdirLine = document.getElementById("chat-workdir-line");
  if (thread.workdir) {
    workdirLine.hidden = false;
    workdirLine.title = thread.workdir;
    const icon = element("span", "chat-workdir-icon");
    icon.innerHTML = FOLDER_SVG;  // SVG 需 innerHTML 插入(textContent 会当纯文本)
    workdirLine.replaceChildren(icon, element("span", "chat-workdir-text", thread.workdir));
  } else {
    workdirLine.hidden = true;
  }
  document.getElementById("chat-context").textContent =
    `${sourceLabel(thread.source)} · ${formatTime(thread.updated_at)}`;
  const container = document.getElementById("chat-messages");
  if (container.dataset.threadId !== thread.id) container.replaceChildren();
  chatState.thoughtNode = null;
  chatState.stepsNode = null;
  document.getElementById("chat-approvals").replaceChildren();
  if (!chatState.steers) chatState.steers = {};
  chatState.steers[threadId] = Array.isArray(result.steers) ? result.steers : [];
  renderSteerQueue();
  startApprovalPolling(threadId);
  renderThreadMessageList(container, thread, result);
  {
    const seqs = (result.messages || []).map((m) => Number(m.timeline_seq)).filter((n) => Number.isFinite(n));
    markThreadRead(threadId, seqs.length ? Math.max(...seqs) : undefined);
  }
  container.scrollTop = container.scrollHeight;
  if (result.active_quiet_secs != null) runStatus.quietSecs.set(threadId, Number(result.active_quiet_secs) || 0);
  if (chatState.streams[threadId]) showTypingIndicator();
  renderRunningMetaExtras();
  syncComposerState();
  updateComposerPlaceholder();
  loadThreadConfig(thread).catch(() => {});
  renderAgentSwitch(thread);
  renderViewChip(thread);
}

// 会话视图与本线程消息按时间归并混排渲染（selectThread 初开与回合外增量补显共用同一管线）
function renderThreadMessageList(container, thread, result) {
  const threadId = thread?.id || chatState.activeThreadId;
  const stream = chatState.streams[threadId] || null;
  const underlay = Array.isArray(result.underlay) ? result.underlay : [];
  const specs = [];
  underlay.forEach((item, i) => specs.push({ renderKey: "u:" + i, type: "underlay", item }));
  if (underlay.length) specs.push({ renderKey: "underlay-divider", type: "divider" });
  for (const d of mergePersistedAndLiveSegments(result.messages || [], stream)) {
    const item = d.msg;
    if (item && item.role === "system" && String(item.text || "").startsWith("[compaction-point]")) {
      specs.push({ ...d, renderKey: "m:" + item.id, type: "compaction", item });
    } else {
      specs.push({ ...d, type: "message", item });
    }
  }

  let prevSpeaker = null;
  let lastOwnUser = null;
  const prepared = specs.map((spec) => {
    spec.renderKey = spec.renderKey || spec.nodeKey;
    const item = spec.item;
    let showMeta = true;
    if (spec.type === "divider" || spec.type === "compaction") { prevSpeaker = null; }
    else if (spec.type === "underlay") {
      showMeta = !(item.role === "assistant" && prevSpeaker === (item.source || thread.source));
      prevSpeaker = item.role === "assistant" ? (item.source || thread.source) : "user";
    } else {
      const role = item ? item.role : "assistant";
      showMeta = !(role === "assistant" && prevSpeaker === thread.source);
      spec.prevOwnUser = (role === "assistant" && lastOwnUser) ? { ...lastOwnUser } : null;
      prevSpeaker = role === "assistant" ? thread.source : "user";
      if (role === "user" && item?.id) lastOwnUser = { id: item.id, text: item.text, attachments: item.attachments || [] };
    }
    spec.showMeta = showMeta;
    return spec;
  });

  const buildNode = (spec) => {
    const item = spec.item;
    let node;
    if (spec.type === "underlay") {
      const source = item.source || thread.source;
      node = makeMessageNode(item.role, markdownToHtml(item.text), { agent: source, showMeta: spec.showMeta, ts: item.timestamp || "" });
      node.classList.add("is-underlay");
    } else if (spec.type === "divider") {
      node = element("div", "chat-view-divider", t("overlay.divider"));
    } else if (spec.type === "compaction") {
      node = makeCompactionNoteNode(item);
    } else if (item && item.role !== "assistant") {
      node = makeMessageNode(item.role, markdownToHtml(item.text), { agent: thread.source, showMeta: spec.showMeta, ts: item.created_at || item.ts || "", steer: messageSteer(item) });
    } else {
      const blocks = spec.liveBlocks || (item ? normalizeMessageBlocks(item) : []);
      node = makeAssistantBlocksNode(blocks, { streaming: spec.isLive, agent: thread.source, showMeta: spec.showMeta, ts: item?.created_at || "", durationMs: item?.duration_ms ?? null });
    }
    node.dataset.nodeKey = spec.renderKey;
    if (spec.messageId != null) {
      node.dataset.messageId = String(spec.messageId);
      const seq = item?.timeline_seq ?? spec.ts;
      if (seq != null) node.dataset.timelineSeq = String(seq);
    }
    if (item?.id && spec.type === "message") node.append(messageActionRow(thread, item, spec.prevOwnUser || null));
    if (item?.attachments?.length && spec.type === "message") renderMessageAttachments(node, item.attachments, { previewByUrl: true });
    return node;
  };

  const sigOf = (spec) => JSON.stringify([
    spec.type, spec.showMeta, spec.item?.text || "", spec.item?.duration_ms ?? null, spec.item?.steer_state || "",
    spec.prevOwnUser?.id || null, spec.isLive, spec.liveBlocks || (spec.item?.blocks || null),
  ]);
  const desiredNodes = prepared.map((spec) => {
    const sig = sigOf(spec);
    let node = [...container.children].find((el) => el.dataset.nodeKey === spec.renderKey);
    if (!node) node = buildNode(spec);
    else if (messageRenderSigs.get(node) !== sig) {
      const host = spec.type === "message" && node.querySelector(".chat-msg-blocks");
      const blocks = spec.liveBlocks || (spec.item ? normalizeMessageBlocks(spec.item) : []);
      if (host && (spec.item ? spec.item.role === "assistant" : !spec.item)) {
        renderBlocksInto(host, blocks, { streaming: spec.isLive });
        node.classList.toggle("is-streaming", Boolean(spec.isLive));
      } else {
        node = buildNode(spec);
      }
    }
    messageRenderSigs.set(node, sig);
    return node;
  });

  const typing = container.querySelector(".chat-typing");
  typing?.remove();
  const keepKeys = new Set(prepared.map((s) => s.renderKey));
  for (const child of [...container.children]) {
    if (!child.dataset.nodeKey || !keepKeys.has(child.dataset.nodeKey)) child.remove();
  }
  let cursor = container.firstChild;
  for (const node of desiredNodes) {
    if (cursor === node) cursor = cursor.nextSibling;
    else container.insertBefore(node, cursor);
  }
  if (typing) container.append(typing);
  container.dataset.threadId = threadId;
  container.dataset.messagesFingerprint = viewMessagesFingerprint(result, threadId);
  return prevSpeaker;
}

// 会话视图标记 + 刷新按钮（thread.overlay_ref 存在时显示）
function renderViewChip(thread) {
  const chip = document.getElementById("view-chip");
  const refresh = document.getElementById("view-refresh");
  if (!chip || !refresh) return;
  let layers = [];
  if (thread.overlay_ref) {
    try { layers = JSON.parse(thread.overlay_ref).layers || []; } catch (error) { layers = []; }
  }
  const has = Array.isArray(layers) && layers.length > 0;
  chip.hidden = !has;
  refresh.hidden = !has;
  if (!has) return;
  const sources = [...new Set(layers.map((item) => item.source || item.kind || ""))].filter(Boolean).join("、");
  chip.replaceChildren(iconNode("layers"), element("span", "", `${t("overlay.badge")} · ${layers.length}`));
  chip.title = t("overlay.layers_title", { n: String(layers.length), sources });
  refresh.onclick = async () => {
    refresh.disabled = true;
    try {
      await api("/api/chat/overlay/refresh", {
        method: "POST",
        body: JSON.stringify({ thread_id: thread.id }),
      });
      showToast(t("overlay.refreshed"));
      await selectThread(thread.id);
    } catch (error) {
      showToast(t("overlay.refresh_failed"));
    } finally {
      refresh.disabled = false;
    }
  };
}

// ---- 消息动作：回滚删除 / 编辑预填 / 重新生成 ----

async function rollbackDelete(thread, item) {
  if (!(await confirmDialog(t("chat.msg_delete_confirm")))) return;
  try {
    await api("/api/chat/messages/delete", {
      method: "POST",
      body: JSON.stringify({ thread_id: thread.id, message_id: item.id }),
    });
    await selectThread(thread.id);
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("chat.msg_delete_failed"));
  }
}

async function editMessage(thread, item) {
  if (!(await confirmDialog(t("chat.msg_edit_confirm")))) return;
  try {
    await api("/api/chat/messages/delete", {
      method: "POST",
      body: JSON.stringify({ thread_id: thread.id, message_id: item.id }),
    });
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("chat.msg_delete_failed"));
    return;
  }
  // 回滚完成：原文预填编辑框（附件一并回填为路径引用），由用户改后自行发送
  const input = document.getElementById("chat-input");
  input.value = item.text;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  chatState.attachments = (item.attachments || [])
    .filter((att) => att.path)
    .map((att) => ({ kind: att.kind || "upload", name: att.name, path: att.path, mime: att.mime }));
  renderAttachList();
  showToast(t("chat.msg_edit_rolled_back"));
  await selectThread(thread.id);
  input.focus();
}

async function regenerateFrom(thread, userMsg) {
  if (chatState.streams[thread.id]) return;
  if (!(await confirmDialog(t("chat.msg_regen_confirm")))) return;
  setChatMode("thread");
  try {
    await api("/api/chat/messages/delete", {
      method: "POST",
      body: JSON.stringify({ thread_id: thread.id, message_id: userMsg.id }),
    });
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("chat.msg_delete_failed"));
    return;
  }
  // 先按数据库最新残留重绘一次消息流，清掉刚删除的旧提问与旧回复气泡，避免页面上出现重复提问
  await selectThread(thread.id);
  chatState.streams[thread.id] = { taskId: null, abort: null, cancelTimer: null, text: "", thinking: "", blocks: [] };
  syncComposerState();
  chatState.thoughtNode = null;
  chatState.stepsNode = null;
  const attachmentsPayload = (userMsg.attachments || [])
    .filter((att) => att.path)
    .map((att) => ({ kind: att.kind || "upload", name: att.name, path: att.path, mime: att.mime }));
  const bubble = makeMessageNode("user", markdownToHtml(userMsg.text), {
    ts: new Date().toISOString(),
  });
  if (attachmentsPayload.length) {
    renderMessageAttachments(bubble, attachmentsPayload, { previewByUrl: false });
  }
  const container = document.getElementById("chat-messages");
  container.append(bubble);
  showTypingIndicator();
  startApprovalPolling(thread.id);
  try {
    const result = await api("/api/chat/send", {
      method: "POST",
      body: JSON.stringify({
        thread_id: thread.id,
        prompt: userMsg.text,
        attachments: attachmentsPayload.length ? attachmentsPayload : undefined,
      }),
    });
    chatState.streams[thread.id].taskId = result.task_id;
  } catch (error) {
    delete chatState.streams[thread.id];
    syncComposerState();
    removeTypingIndicator();
    stopApprovalPolling(thread.id);
    container.append(element("div", "chat-error", error.payload?.message ? tb(error.payload.message) : t("chat.send_failed")));
    return;
  }
  await consumeTaskStream(thread.id);
}

// 线程内换 Agent（额度用完/换工具场景）：历史保留，新 agent 接手
// 换 Agent：点击按钮展开候选菜单（自定义弹层，点选才切换）——原生
// select 在此处多次出现点击即触发/监听器堆叠的怪异行为，弃用。
function renderAgentSwitch(thread) {
  const wrap = document.getElementById("chat-agent-switch");
  if (!wrap) return;
  const button = document.getElementById("chat-agent-switch-button");
  const menu = document.getElementById("chat-agent-switch-menu");
  if (!button || !menu) return;
  menu.replaceChildren();
  const candidates = chatState.agents.filter(
    (agent) => agent.available && agent.source !== thread.source,
  );
  if (!candidates.length) { wrap.hidden = true; return; }
  wrap.hidden = false;
  button.disabled = false;  // 每次渲染重置（上次切换的禁用态不残留）
  button.replaceChildren(
    makeToolMark(thread.source),
    element("span", "agent-switch-name", sourceLabel(thread.source)),
    iconSpan("chevron-down", "agent-switch-caret"),
  );
  button.title = t("chat.switch_to");
  for (const agent of candidates) {
    const entry = element("button", "agent-switch-item");
    entry.type = "button";
    entry.append(makeToolMark(agent.source), element("span", "", sourceLabel(agent.source)));
    entry.addEventListener("click", async () => {
      menu.hidden = true;
      button.disabled = true;
      try {
        const switched = await api("/api/chat/agent", {
          method: "POST",
          body: JSON.stringify({ thread_id: thread.id, agent: agent.source }),
        });
        const actual = switched.thread?.source || agent.source;
        if (actual !== agent.source) showToast(t("chat.quota_switched", { agent: sourceLabel(actual) }));
        else showToast(t("chat.agent_switched", { agent: sourceLabel(actual) }));
        const systemNote = element("div", "chat-error", t("chat.agent_switched_note", { agent: sourceLabel(agent.source) }));
        systemNote.classList.add("chat-switch-note");
        document.getElementById("chat-messages").append(systemNote);
        loadChatThreads().catch(() => {});
        await selectThread(thread.id);
      } catch (error) {
        showToast(error.payload?.message ? tb(error.payload.message) : t("chat.switch_failed"));
        button.disabled = false;
      }
    });
    menu.append(entry);
  }
  button.onclick = () => { menu.hidden = !menu.hidden; };
}

// 目录信任（后端权威）：localStorage 不再保存信任；未信任目录由后端返回 409 directory_untrusted，
// 用户确认后才带 trust_dir/trust_parent 重试一次，信任根持久化在服务端 settings.json。
function promptTrustDirectory(workdir, parent) {
  return new Promise((resolve) => {
    const dialog = document.createElement("dialog");
    dialog.className = "confirm-dialog trust-dir-dialog";
    const title = element("h3", "section-title", t("chat.trust_dialog_title"));
    const body = element("p", "trust-dir-body", t("chat.trust_dialog_body"));
    const pathEl = element("code", "trust-dir-path", workdir || "");
    const label = element("label", "trust-parent-label");
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.className = "trust-parent-cb";
    cb.checked = false;
    const hasParent = Boolean(parent) && parent !== workdir;
    if (hasParent) label.append(cb, document.createTextNode(t("chat.trust_parent_label", { parent })));
    else label.hidden = true;
    const actions = element("div", "dialog-actions");
    const cancel = element("button", "button trust-cancel", t("dialog.cancel"));
    cancel.type = "button";
    const ok = element("button", "button button-accent trust-ok", t("chat.trust_confirm"));
    ok.type = "button";
    actions.append(cancel, ok);
    dialog.append(title, body, pathEl, label, actions);
    let settled = false;
    const finish = (val) => {
      if (settled) return;
      settled = true;
      if (dialog.open) dialog.close();
      resolve(val);
    };
    cancel.addEventListener("click", () => finish({ ok: false, trustParent: false }));
    ok.addEventListener("click", () => finish({ ok: true, trustParent: hasParent && cb.checked }));
    dialog.addEventListener("cancel", (ev) => { ev.preventDefault(); finish({ ok: false, trustParent: false }); });
    dialog.addEventListener("close", () => { finish({ ok: false, trustParent: false }); dialog.remove(); });
    document.body.append(dialog);
    dialog.showModal();
    ok.focus();
  });
}

async function apiWithTrustRetry(path, body) {
  try {
    return await api(path, { method: "POST", body: JSON.stringify(body) });
  } catch (error) {
    const code = error.payload?.code || error.payload?.error;
    if (code !== "directory_untrusted") throw error;
    const wd = error.payload?.workdir || body.workdir || "";
    const decision = await promptTrustDirectory(wd, error.payload?.parent || "");
    if (!decision.ok) {
      const cancelled = new Error("trust cancelled");
      cancelled.cancelledTrust = true;
      throw cancelled;
    }
    return api(path, {
      method: "POST",
      body: JSON.stringify({ ...body, trust_dir: true, trust_parent: decision.trustParent }),
    });
  }
}

async function createThread() {
  const source = chatState.selectedAgent;
  if (!source) {
    showToast(t("chat.no_agent"));
    return null;
  }
  const workdir = chatState.presetProjectRoot || document.getElementById("chat-workdir").value.trim();
  try {
    const result = await apiWithTrustRetry("/api/chat/new", {
      source,
      workdir: workdir || null,
      settings: chatState.startSettings,
      respect_quota: true,
    });
    chatState.presetProjectRoot = null;
    if (result.thread.source && result.thread.source !== source) {
      showToast(t("chat.quota_switched", { agent: sourceLabel(result.thread.source) }));
    }
    await loadChatThreads();
    if (projectState.enabled) loadProjects().catch(() => {});
    await selectThread(result.thread.id);
    return result.thread;
  } catch (error) {
    if (error.cancelledTrust) return null;
    showToast(error.payload?.message ? tb(error.payload.message) : t("chat.create_failed"));
    return null;
  }
}

// ---- 附件（路径引用优先，内容上传兜底）----

function renderAttachList() {
  const wrap = document.getElementById("chat-attach-list");
  if (!wrap) return;
  wrap.replaceChildren();
  wrap.hidden = !chatState.attachments.length;
  chatState.attachments.forEach((att, index) => {
    const chip = element("span", "attach-chip");
    const thumb = attachmentThumbnail(att);
    if (thumb) {
      chip.append(thumb);
    } else {
      chip.append(iconSpan(att.kind === "path" ? "link" : "file", "attach-icon"));
    }
    chip.append(element("span", "attach-name", att.name));
    const remove = element("button", "attach-remove", "×");
    remove.type = "button";
    remove.title = t("chat.attach_remove");
    remove.addEventListener("click", () => {
      releaseAttachment(att);
      chatState.attachments.splice(index, 1);
      renderAttachList();
    });
    chip.append(remove);
    wrap.append(chip);
  });
  saveComposerDraft();
}

function imageMimeFromPath(path) {
  const match = String(path || "").toLowerCase().match(/\.([a-z0-9]+)$/);
  if (!match) return "";
  switch (match[1]) {
    case "png": return "image/png";
    case "jpg":
    case "jpeg": return "image/jpeg";
    case "gif": return "image/gif";
    case "webp": return "image/webp";
    case "bmp": return "image/bmp";
    case "avif": return "image/avif";
    default: return "";
  }
}

function isImageAttachment(att) {
  if (!att) return false;
  if (att.kind === "path") return Boolean(imageMimeFromPath(att.path || att.name));
  return String(att.mime || "").startsWith("image/");
}

const localPathImageUrls = new Map();
const LOCAL_IMAGE_CACHE_MAX = 60;

async function loadLocalPathImage(absPath, img) {
  if (!absPath) return;
  const cached = localPathImageUrls.get(absPath);
  if (cached) {
    img.src = cached;
    return;
  }
  try {
    const response = await fetch(`/api/chat/image?path=${encodeURIComponent(absPath)}`, {
      headers: { "X-Session-Trail-Key": apiKey },
    });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const blob = await response.blob();
    const url = URL.createObjectURL(blob);
    localPathImageUrls.set(absPath, url);
    while (localPathImageUrls.size > LOCAL_IMAGE_CACHE_MAX) {
      const oldest = localPathImageUrls.keys().next().value;
      URL.revokeObjectURL(localPathImageUrls.get(oldest));
      localPathImageUrls.delete(oldest);
    }
    img.src = url;
  } catch (error) {
    img.classList.add("is-broken");
    img.title = t("chat.attachment_failed");
  }
}

// 图片附件给缩略图（拖入路径、文件选择、粘贴统一出图）；非图片仍用文件图标。
// upload 缩略图走本地 object URL；path 缩略图经鉴权 /api/chat/image 读取并缓存 blob URL。
function attachmentThumbnail(att) {
  if (att.kind === "path") {
    if (!att.path || !isImageAttachment(att)) return null;
    const img = document.createElement("img");
    img.className = "attach-thumb";
    img.alt = att.name || "";
    loadLocalPathImage(att.path, img);
    return img;
  }
  if (att.kind !== "upload" || !att.file) return null;
  if (!String(att.mime || "").startsWith("image/")) return null;
  if (!att.objectUrl) att.objectUrl = URL.createObjectURL(att.file);
  const img = document.createElement("img");
  img.className = "attach-thumb";
  img.alt = att.name;
  img.src = att.objectUrl;
  return img;
}

function releaseAttachment(att) {
  if (att && att.objectUrl) {
    URL.revokeObjectURL(att.objectUrl);
    att.objectUrl = null;
  }
}

function releaseAttachments(list) {
  (list || []).forEach(releaseAttachment);
}

function addPathAttachment(path, name) {
  if (chatState.attachments.length >= 8) {
    showToast(t("chat.attach_too_many"));
    return;
  }
  if (chatState.attachments.some((item) => item.path === path)) return;
  chatState.attachments.push({ kind: "path", name: name || path.split("/").pop() || path, path, mime: imageMimeFromPath(path) });
  renderAttachList();
}

function addContentAttachments(files) {
  const accepted = [];
  for (const file of files) {
    if (chatState.attachments.length >= 8) {
      showToast(t("chat.attach_too_many"));
      break;
    }
    if (file.size > 6 * 1024 * 1024) {
      showToast(t("chat.attach_too_large"));
      continue;
    }
    chatState.attachments.push({ kind: "upload", name: file.name, mime: file.type || "", file });
    accepted.push(file);
  }
  renderAttachList();
  return accepted;
}

// 剪贴板图片 → File[]。
// Chromium 粘贴剪贴板里的图片时 clipboardData.files 通常是空的，
// 只有 items 里带 image/* 项（getAsFile 才有内容）—— 两条路都试。
function collectClipboardImages(clipboardData) {
  const out = [];
  for (const item of Array.from(clipboardData?.items || [])) {
    if (item.kind !== "file") continue;
    if (!String(item.type || "").startsWith("image/")) continue;
    const file = item.getAsFile ? item.getAsFile() : null;
    if (file) out.push(file);
  }
  if (!out.length) {
    for (const file of Array.from(clipboardData?.files || [])) {
      if (String(file.type || "").startsWith("image/")) out.push(file);
    }
  }
  return out;
}

// 剪贴板图片没有真实文件名（多半叫 image.png）：给个能认出来的名字，
// 否则 agent 那边看到的是一排同名的 image.png，分不清哪张是哪张。
let clipboardImageSeq = 0;
function nameClipboardImage(file) {
  const subtype = String(file.type || "").split("/")[1] || "png";
  const ext = subtype.replace(/[^A-Za-z0-9]/g, "").slice(0, 5) || "png";
  const now = new Date();
  const pad = (n) => String(n).padStart(2, "0");
  const stamp = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
  clipboardImageSeq += 1;
  const name = `pasted-${stamp}-${clipboardImageSeq}.${ext}`;
  try {
    return new File([file], name, { type: file.type, lastModified: now.getTime() });
  } catch (error) {
    return file;
  }
}

// file:// 地址 → 本机绝对路径；其他 scheme 或无路径返回 null。
function fileUrlToPath(value) {
  const text = String(value || "").trim();
  if (!/^file:\/\//i.test(text)) return null;
  try {
    const url = new URL(text);
    if (url.protocol !== "file:" || (url.host && url.host !== "localhost")) return null;
    try {
      return decodeURIComponent(url.pathname) || null;
    } catch (error) {
      return url.pathname || null; // 已解码的路径里带 % 字符
    }
  } catch (error) {
    return null;
  }
}

// 拖放数据 → 附件原料：File 走内容上传，file:// 地址走路径引用（与 ＋附件 一致，零拷贝、无 6MB 限制）。
// - Chrome/WebView2：drop 时 dataTransfer.files 有文件。
// - WebKitGTK（Linux 托盘窗口）：files 为空、uri-list 被清空，只剩 text/html 里 <a> 的文本
//   还带着 file:// 地址；有原生桥（tray/app.py）时等桥给路径，没有才解析这段文本兜底。
function collectDroppedItems(dataTransfer) {
  const result = { files: [], paths: [], folders: 0 };
  const items = Array.from(dataTransfer?.items || []);
  for (const item of items) {
    if (item.kind !== "file") continue;
    const entry = item.webkitGetAsEntry ? item.webkitGetAsEntry() : item.mozGetAsEntry ? item.mozGetAsEntry() : null;
    if (entry && entry.isDirectory) {
      result.folders += 1;
      continue;
    }
    const file = item.getAsFile();
    if (file) result.files.push(file);
  }
  if (!items.length) result.files.push(...Array.from(dataTransfer?.files || []));

  if (!window.__sessionTrailNativeDnd) {
    const paths = new Set();
    const candidates = [dataTransfer?.getData("text/uri-list"), dataTransfer?.getData("text/plain")];
    const html = dataTransfer?.getData("text/html");
    // DOMParser 解析出的文档是惰性的：不执行脚本、不加载图片，拖入的链接内容不会在这里跑起来
    if (html) candidates.push(new DOMParser().parseFromString(html, "text/html").body?.textContent || "");
    for (const text of candidates) {
      for (const token of String(text || "").split(/\s+/)) {
        const path = fileUrlToPath(token);
        if (path) paths.add(path);
      }
    }
    result.paths.push(...paths);
  }
  return result;
}

function addDroppedItems({ files, paths, folders }) {
  const accepted = addContentAttachments(files);
  // Chrome 拖入文件时，同一批文件既在 items(File) 里、也在 uri-list(file:// 路径) 里，
  // 两边都收会变成「一个文件两个附件」。图片我们已经收下内容（还能出缩略图），
  // 就不再重复收路径引用；超大文件被拒收时仍保留路径引用，避免附件凭空消失。
  const uploadedNames = new Set(accepted.map((file) => file.name));
  const keptPaths = paths.filter((path) => {
    const base = path.split("/").pop() || "";
    return !uploadedNames.has(base);
  });
  for (const path of keptPaths) addPathAttachment(path);
  if (folders) showToast(t("chat.attach_folder_unsupported"));
  else if (!accepted.length && !keptPaths.length && !window.__sessionTrailNativeDnd) {
    showToast(t("chat.attach_drop_unreadable"));
  }
}

// 托盘原生桥：GTK 层拿到的本机文件路径（folders 是被挡下的文件夹数量）。
window.sessionTrailNativeDrop = (payload) => {
  const paths = Array.isArray(payload?.paths) ? payload.paths : [];
  const folders = Number(payload?.folders) || 0;
  for (const path of paths) addPathAttachment(path);
  if (folders) showToast(t("chat.attach_folder_unsupported"));
};

function readUploadAttachment(att) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const dataUrl = String(reader.result || "");
      resolve({ kind: "upload", name: att.name, mime: att.mime, data: dataUrl.split(",")[1] || "", preview: dataUrl });
    };
    reader.onerror = () => reject(new Error("read failed"));
    reader.readAsDataURL(att.file);
  });
}

// 消息里的图片：/api/chat/file 走鉴权，而 <img> 标签带不了 key 头
// （直连 src 永远是 403，图片一直是坏图）→ 带 key 取回后转 blob URL。
// 按 rel 缓存，避免消息流重绘时反复下载；超出上限就回收最旧的。
const messageImageUrls = new Map();
const MESSAGE_IMAGE_CACHE_MAX = 60;

async function loadAttachmentImage(rel, img) {
  const cached = messageImageUrls.get(rel);
  if (cached) {
    img.src = cached;
    return;
  }
  try {
    const response = await fetch(`/api/chat/file?name=${encodeURIComponent(rel)}`, {
      headers: { "X-Session-Trail-Key": apiKey },
    });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const blob = await response.blob();
    const url = URL.createObjectURL(blob);
    messageImageUrls.set(rel, url);
    while (messageImageUrls.size > MESSAGE_IMAGE_CACHE_MAX) {
      const oldest = messageImageUrls.keys().next().value;
      URL.revokeObjectURL(messageImageUrls.get(oldest));
      messageImageUrls.delete(oldest);
    }
    img.src = url;
  } catch (error) {
    img.classList.add("is-broken");
    img.title = t("chat.attachment_failed");
  }
}

function releaseMessageImageUrls() {
  for (const url of messageImageUrls.values()) URL.revokeObjectURL(url);
  messageImageUrls.clear();
}

function renderMessageAttachments(parent, attachments, { previewByUrl = false } = {}) {
  if (!attachments || !attachments.length) return;
  const box = element("div", "chat-msg-attachments");
  for (const att of attachments) {
    if (isImageAttachment(att)) {
      const img = document.createElement("img");
      img.className = "chat-msg-image";
      img.alt = att.name || "";
      if (previewByUrl && att.rel) {
        loadAttachmentImage(att.rel, img);
      } else if (att.preview) {
        img.src = att.preview;
      } else if (att.path) {
        loadLocalPathImage(att.path, img);
      } else if (att.rel) {
        loadAttachmentImage(att.rel, img);
      } else {
        img.classList.add("is-broken");
      }
      box.append(img);
    } else {
      const chip = element("span", "attach-chip");
      chip.append(iconSpan(att.kind === "path" ? "link" : "file", "attach-icon"), element("span", "attach-name", att.name));
      // 文本类文件（md/txt/log/json）且带 uploads 内相对引用：点击打开查看器
      if (att.rel && /\.(md|txt|log|json)$/i.test(att.name || "")) {
        chip.classList.add("is-clickable");
        chip.title = t("chat.attachment_open");
        chip.addEventListener("click", () => openAttachmentViewer(att.name, att.rel));
      }
      box.append(chip);
    }
  }
  parent.append(box);
}

// 附件查看器：文本类文件拉取内容渲染（md 渲染为富文本，其余纯文本）
async function openAttachmentViewer(name, rel) {
  let content = "";
  try {
    const response = await fetch(`/api/chat/file?name=${encodeURIComponent(rel)}`, {
      headers: { "X-Session-Trail-Key": apiKey },
    });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    content = await response.text();
  } catch (error) {
    showToast(t("chat.attachment_failed"));
    return;
  }
  const dialog = document.getElementById("file-dialog");
  document.getElementById("file-dialog-title").textContent = name;
  const body = document.getElementById("file-dialog-body");
  if (/\.md$/i.test(name)) {
    body.innerHTML = `<div class="md-body">${markdownToHtml(content)}</div>`;
  } else {
    body.replaceChildren();
    const pre = document.createElement("pre");
    pre.className = "file-dialog-pre";
    pre.textContent = content;
    body.append(pre);
  }
  dialog.showModal();
}

// 额度油表（Orbital quotaDisplay 诚实规则）：显示剩余量；limited 红、
// weekly 剩更少才显示；无快照/过期 = 不显示（未知≠正常）
function quotaBadge(agent) {
  const quota = agent.quota;
  if (!quota) return null;
  const windows = quota.windows || {};
  const nowSec = Date.now() / 1000;
  const alive = (w) => w && (w.resets_at === null || w.resets_at === undefined || w.resets_at > nowSec);
  const five = alive(windows.five_hour) ? windows.five_hour : null;
  const weekly = alive(windows.weekly) ? windows.weekly : null;
  let chosen = five;
  if (weekly && (!chosen || (100 - weekly.used_pct) < (100 - chosen.used_pct))) chosen = weekly;
  if (!chosen) return null;
  const left = Math.max(0, 100 - chosen.used_pct);
  const tag = element("span", `quota-badge ${quota.limited ? "is-limited" : left < 20 ? "is-low" : ""}`, `${left}%`);
  tag.title = quota.limited ? t("quota.limited_hint") : t("quota.left_hint");
  return tag;
}

// ---- 目录感知：工作目录里有其他 agent 的历史会话时提示交接 ----

async function checkWorkdirHistory() {
  const panel = document.getElementById("workdir-history");
  if (!panel) return;
  const workdir = document.getElementById("chat-workdir").value.trim();
  if (!workdir || chatState.activeThreadId) { panel.hidden = true; return; }
  let result;
  try {
    result = await api(`/api/workdir/sessions?workdir=${encodeURIComponent(workdir)}`);
  } catch (error) {
    panel.hidden = true;
    return;
  }
  // 只提示其他 agent 的（本 agent 的会话线程列表里已可见）
  const others = (result.sessions || []).filter((s) => s.source !== chatState.selectedAgent);
  panel.replaceChildren();
  if (!others.length) { panel.hidden = true; return; }
  const bySource = new Map();
  for (const s of others) {
    if (!bySource.has(s.source)) bySource.set(s.source, []);
    bySource.get(s.source).push(s);
  }
  // 选择模型：来源可勾选（一个/多个/全部），勾选后 CTA 交接给当前选中的 Agent
  const selected = new Set();
  const head = element("div", "workdir-history-head");
  head.append(element("span", "workdir-history-title", t("workdir.history_detected")));
  const selectAll = element("button", "workdir-history-selectall text-button");
  selectAll.type = "button";
  head.append(selectAll);
  panel.append(head);
  const sources = element("div", "workdir-history-sources");
  const chips = new Map();
  const cta = element("button", "workdir-history-cta button button-accent");
  cta.type = "button";
  cta.hidden = true;
  const sync = () => {
    for (const [source, chip] of chips) {
      chip.classList.toggle("is-active", selected.has(source));
    }
    const all = selected.size === chips.size;
    selectAll.textContent = all ? t("workdir.history_clear") : t("workdir.history_select_all");
    cta.hidden = !selected.size;
    if (selected.size) cta.textContent = t("workdir.history_handoff_cta", { n: String(selected.size) });
  };
  for (const [source, sessions] of bySource) {
    const chip = element("button", "workdir-history-chip");
    chip.type = "button";
    chip.append(
      makeToolMark(source),
      element("span", "", `${sourceLabel(source)} · ${sessions.length}`),
    );
    chip.addEventListener("click", () => {
      if (selected.has(source)) selected.delete(source);
      else selected.add(source);
      sync();
    });
    chips.set(source, chip);
    sources.append(chip);
  }
  selectAll.addEventListener("click", () => {
    const all = selected.size === chips.size;
    if (all) selected.clear();
    else for (const source of chips.keys()) selected.add(source);
    sync();
  });
  cta.addEventListener("click", () => {
    // 展开选中的会话行（组内已是新→旧），交给对话框：单来源简报/视图可选，多来源仅视图
    const picked = others.filter((s) => selected.has(s.source));
    openHandoffDialog(picked, workdir);
  });
  panel.append(sources, cta);
  sync();
  panel.hidden = false;
}



function updateComposerPlaceholder() {
  const input = document.getElementById("chat-input");
  const thread = chatState.activeThread;
  const agent = thread ? thread.source : chatState.selectedAgent;
  if (!agent) {
    input.placeholder = t("chat.input_placeholder");
    return;
  }
  // 回合在跑时回车是插话（没有独立按钮可点，文案要自己说清楚）
  const streaming = Boolean(chatState.streams[chatState.activeThreadId]);
  input.placeholder = streaming
    ? t("chat.input_placeholder_steer", { agent: sourceLabel(agent) })
    : t("chat.input_placeholder_agent", { agent: sourceLabel(agent) });
}

// 输入框与附件按会话隔离：切走时保存当前线程草稿，切回时恢复；起始页/新会话保持空白
function saveComposerDraft() {
  const tid = chatState.activeThreadId;
  if (!tid) return;
  const input = document.getElementById("chat-input");
  if (!input) return;
  chatState.drafts[tid] = { text: input.value, attachments: chatState.attachments.slice() };
}

function restoreComposerDraft() {
  const input = document.getElementById("chat-input");
  if (!input) return;
  const draft = chatState.activeThreadId ? chatState.drafts[chatState.activeThreadId] : null;
  input.value = draft ? draft.text : "";
  releaseAttachments(chatState.attachments);
  chatState.attachments = draft ? draft.attachments.slice() : [];
  renderAttachList();
}

// ---- 文件夹选择器（服务端目录浏览；浏览器拿不到绝对路径，由本机服务代劳）----

const fsState = {
  path: null,
  parent: null,
  mode: "dir",
  onChoose: null,
  // 隐藏文件显隐（记忆偏好；点开头的文件/目录默认折叠）
  showHidden: (() => {
    try { return window.localStorage.getItem("session-trail.fsHidden") === "1"; } catch (error) { return false; }
  })(),
};

async function fsNavigate(path) {
  let result;
  try {
    const fileParam = fsState.mode === "file" ? "&files=1" : "";
    const query = path ? `?path=${encodeURIComponent(path)}${fileParam}` : (fileParam ? `?files=1` : "");
    result = await api(`/api/fs/list${query}`);
  } catch (error) {
    showToast(t("fs.unreadable"));
    // 地址栏手输的坏路径：回退到最后一个可用目录
    const input = document.getElementById("fs-current");
    if (input && fsState.path) input.value = fsState.path;
    return;
  }
  fsState.path = result.path;
  fsState.parent = result.parent;
  const currentInput = document.getElementById("fs-current");
  if (currentInput) currentInput.value = result.path;
  document.getElementById("fs-up").disabled = !result.parent;
  const entries = result.entries.filter(
    (entry) => fsState.showHidden || !entry.name.startsWith("."),
  );
  const list = document.getElementById("fs-list");
  list.replaceChildren();
  if (!entries.length) {
    const emptyText = result.entries.length ? t("fs.hidden_only") : t("fs.empty");
    list.append(element("p", "fs-empty", emptyText));
  }
  for (const entry of entries) {
    const row = element("button", `fs-entry${entry.is_dir ? "" : " fs-entry-file"}`);
    row.type = "button";
    row.append(
      iconSpan(entry.is_dir ? "folder" : "file", "fs-entry-icon"),
      element("span", "fs-entry-name", entry.name),
    );
    row.addEventListener("click", () => {
      if (!entry.is_dir) {
        // 文件模式：选中文件（零拷贝路径引用），目录则继续导航。
        if (fsState.mode === "file" && fsState.onChoose) {
          fsState.onChoose(entry);
          document.getElementById("fs-dialog").close();
        }
        return;
      }
      fsNavigate(entry.path).catch(() => {});
    });
    list.append(row);
  }
  const recents = document.getElementById("fs-recents");
  recents.replaceChildren();
  for (const recent of result.recents || []) {
    const chip = element("button", "chip-toggle fs-recent", recent.workdir);
    chip.type = "button";
    chip.title = recent.workdir;
    chip.addEventListener("click", () => fsNavigate(recent.workdir).catch(() => {}));
    recents.append(chip);
  }
}

function openFsDialog(mode, onChoose) {
  fsState.mode = mode;
  fsState.onChoose = onChoose || null;
  const title = document.getElementById("fs-title");
  if (title) title.textContent = mode === "file" ? t("fs.pick_file_title") : t("fs.pick_title");
  fsNavigate(null).catch(() => {});
  document.getElementById("fs-dialog").showModal();
}

function bindFsDialog() {
  const dialog = document.getElementById("fs-dialog");
  if (!dialog) return;
  document.getElementById("fs-browse").addEventListener("click", () => {
    const current = document.getElementById("chat-workdir").value.trim();
    fsState.mode = "dir";
    fsState.onChoose = null;
    fsNavigate(current || null).catch(() => {});
    document.getElementById("fs-title").textContent = t("fs.pick_title");
    dialog.showModal();
  });
  document.getElementById("fs-close").addEventListener("click", () => dialog.close());
  dialog.addEventListener("click", (event) => {
    if (event.target === event.currentTarget) dialog.close();
  });
  document.getElementById("fs-home").addEventListener("click", () => fsNavigate(null).catch(() => {}));
  document.getElementById("fs-up").addEventListener("click", () => {
    if (fsState.parent) fsNavigate(fsState.parent).catch(() => {});
  });
  const hiddenButton = document.getElementById("fs-hidden");
  if (hiddenButton) {
    const syncHidden = () => hiddenButton.setAttribute("aria-pressed", fsState.showHidden ? "true" : "false");
    syncHidden();
    hiddenButton.addEventListener("click", () => {
      fsState.showHidden = !fsState.showHidden;
      try { window.localStorage.setItem("session-trail.fsHidden", fsState.showHidden ? "1" : "0"); } catch (error) { /* 隐私模式 */ }
      syncHidden();
      fsNavigate(fsState.path).catch(() => {});
    });
  }
  const currentInput = document.getElementById("fs-current");
  if (currentInput) {
    // 地址栏可手输：Enter 导航；~ 与相对路径由服务端归一化
    currentInput.addEventListener("keydown", (event) => {
      if (event.key !== "Enter") return;
      event.preventDefault();
      const target = currentInput.value.trim();
      if (!target || target === fsState.path) return;
      fsNavigate(target).catch(() => {});
    });
  }
  document.getElementById("fs-choose").addEventListener("click", () => {
    if (fsState.path) {
      if (fsState.mode === "dir" && fsState.onChoose) {
        const cb = fsState.onChoose;
        fsState.onChoose = null;
        dialog.close();
        cb({ path: fsState.path, name: fsState.path.split("/").pop() });
        return;
      }
      const workdirInput = document.getElementById("chat-workdir");
      workdirInput.value = fsState.path;
      // 程序赋值不触发 change：手动派发，目录感知面板（其他 agent 历史提示）才会出现
      workdirInput.dispatchEvent(new Event("change", { bubbles: true }));
    }
    dialog.close();
  });
}

// 用户是否停在消息流底部附近（80px 阈值）：流式期间上翻查看历史时不再被拽回底部
function chatNearBottom() {
  const container = document.getElementById("chat-messages");
  if (!container) return true;
  return container.scrollHeight - container.scrollTop - container.clientHeight < 80;
}

function appendStreamingBubble() {
  const container = document.getElementById("chat-messages");
  const agent = chatState.activeThread ? chatState.activeThread.source : chatState.selectedAgent;
  const bubble = makeMessageNode("assistant", "", { streaming: true, agent });
  container.append(bubble);
  if (chatNearBottom()) container.scrollTop = container.scrollHeight;
  return bubble;
}

// ---- 回合进行中的常驻状态条 ----
// agent 安静时（长跑命令 / 后台任务）以前会弹一条「已 N 秒无流式内容……当前状态未知」，
// 那条提示看着像坏了，反而干扰：2026-12-27 用户明确要求——整轮会话没停时，
// 就让 Running 左边的圈一直转，用户自己知道对话没结束、会等（参考客户端的做法）。
// 所以这里改成常驻状态条：转动的圈 + 「运行中」+ 已运行时长，回合结束才撤。
const runStatus = { startedAt: new Map(), timer: null, quietSecs: new Map() };

function formatRunDuration(secs) {
  const total = Math.max(0, Math.floor(secs));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const rest = total % 60;
  const pad = (n) => String(n).padStart(2, "0");
  return hours > 0
    ? `${hours}:${pad(minutes)}:${pad(rest)}`
    : `${minutes}:${pad(rest)}`;
}

function showTypingIndicator() {
  const container = document.getElementById("chat-messages");
  if (!container) return;
  const threadId = chatState.activeThreadId;
  if (threadId && !runStatus.startedAt.has(threadId)) {
    runStatus.startedAt.set(threadId, Date.now());
  }
  let node = container.querySelector(".chat-typing");
  if (!node) {
    node = element("div", "chat-typing");
    node.append(
      element("span", "run-status-spinner"),
      element("span", "chat-typing-label", t("chat.running")),
      element("span", "chat-typing-elapsed", ""),
      element("span", "chat-protocol-note", ""),
      element("span", "chat-typing-quiet", ""),
    );
    container.append(node);
  }
  updateRunStatusElapsed();
  startRunStatusTimer();
  if (chatNearBottom()) container.scrollTop = container.scrollHeight;
}

function updateRunStatusElapsed() {
  const el = document.querySelector(".chat-typing-elapsed");
  if (!el) return;
  const threadId = chatState.activeThreadId;
  const startedAt = runStatus.startedAt.get(threadId) || Date.now();
  el.textContent = formatRunDuration((Date.now() - startedAt) / 1000);
  renderRunningMetaExtras();
}

function formatQuietNote(seconds) {
  const n = Number(seconds) || 0;
  if (n < 120) return "";
  return t("chat.quiet_minutes", { m: Math.floor(n / 60) });
}

function protocolStateNoteText(state) {
  if (!state || typeof state !== "object") return "";
  if (state.phase === "requires_action") return t("chat.proto_requires_action");
  if (state.phase === "unknown") return t("chat.proto_unknown");
  if (state.phase === "idle" && Array.isArray(state.background) && state.background.length > 0) {
    return t("chat.proto_bg_running", { n: state.background.length });
  }
  return "";
}

function applyProtocolStateSnapshot(threadId, state) {
  if (!threadId || !state) return;
  if (!chatState.protocolStateByThread) chatState.protocolStateByThread = {};
  chatState.protocolStateByThread[threadId] = state;
  if (chatState.activeThreadId === threadId) renderProtocolStateLine();
}

function renderRunningMetaExtras() {
  const node = document.querySelector(".chat-typing");
  if (!node) return;
  const threadId = chatState.activeThreadId;
  const quietEl = node.querySelector(".chat-typing-quiet");
  if (quietEl) quietEl.textContent = formatQuietNote(runStatus.quietSecs?.get(threadId) || 0);
  const protoEl = node.querySelector(".chat-protocol-note");
  if (protoEl) protoEl.textContent = protocolStateNoteText(chatState.protocolStateByThread?.[threadId]);
}

function renderProtocolStateLine() {
  renderRunningMetaExtras();
}

function startRunStatusTimer() {
  if (runStatus.timer) return;
  runStatus.timer = setInterval(() => {
    if (!document.querySelector(".chat-typing")) {
      stopRunStatusTimer();
      return;
    }
    updateRunStatusElapsed();
  }, 1000);
}

function stopRunStatusTimer() {
  if (runStatus.timer) {
    clearInterval(runStatus.timer);
    runStatus.timer = null;
  }
}

// 直播气泡创建在状态条之后，要把它挪到最后：状态条永远在最下面。
function keepTypingIndicatorLast() {
  const container = document.getElementById("chat-messages");
  if (!container) return;
  const node = container.querySelector(".chat-typing");
  if (node && container.lastElementChild !== node) container.append(node);
}

function removeTypingIndicator() {
  stopRunStatusTimer();
  const threadId = chatState.activeThreadId;
  if (threadId) runStatus.startedAt.delete(threadId);
  const old = document.querySelector(".chat-typing");
  if (old) old.remove();
}

// 打字机渐显：一次性到达的大段文本（如 kimi 整条消息）按帧推进渲染，
// token 级增量（claude/codex）则天然近实时。
function startReveal(body) {
  if (body.dataset.revealing === "1") return;
  body.dataset.revealing = "1";
  const container = document.getElementById("chat-messages");
  const step = () => {
    const current = body.dataset.raw || "";
    let shown = Number(body.dataset.shown || 0);
    shown = Math.min(shown + 14, current.length);
    body.dataset.shown = String(shown);
    body.innerHTML = markdownToHtml(current.slice(0, shown));
    if (chatNearBottom()) container.scrollTop = container.scrollHeight;
    if (shown < current.length) {
      requestAnimationFrame(step);
    } else {
      body.dataset.revealing = "0";
    }
  };
  requestAnimationFrame(step);
}

const STEP_STATUS_ICONS = Object.freeze({
  pending: "circle",
  in_progress: "circle-half",
  completed: "check",
  failed: "x",
});

// 旧历史消息没有 blocks_json 时，用 thinking + text 合成有序块，渲染路径统一
function normalizeMessageBlocks(item) {
  if (Array.isArray(item.blocks) && item.blocks.length) {
    return item.blocks;
  }
  const blocks = [];
  if (item.thinking) blocks.push({ type: "thought", text: item.thinking });
  if (item.text) blocks.push({ type: "text", text: item.text });
  return blocks;
}

// 与后端 _record_block 同构：系统事件（审批超时/流停滞提示）落为独立块
function systemNoteText(blk) {
  if (blk && blk.code) {
    // 协议态/客观观测由后端给出完整事实文本时优先直出，避免前端再用含糊模板覆盖
    if ((blk.code === "stream_stall" || blk.code === "session_state") && blk.text) return blk.text;
    const key = `chat.system.${blk.code}`;
    const translated = t(key, blk.code === "stream_stall"
      ? { n: String(blk.n || "") }
      : { title: blk.title || "" });
    if (translated !== key) return translated;
  }
  return (blk && blk.text) || "";
}

// 与后端 _TurnBase._record_block 同构：按时间顺序累加思考/工具/正文块
function appendStreamBlock(blocks, event) {
  if (event.type === "system") {
    blocks.push({ type: "system", code: event.code || null, title: event.title || null, n: event.n || null, text: event.text || "" });
    return;
  }
  if (event.type === "thought" && event.text) {
    const last = blocks[blocks.length - 1];
    if (last && last.type === "thought") last.text += event.text;
    else blocks.push({ type: "thought", text: event.text });
    return;
  }
  if (event.type === "tool" && event.tool) {
    const tool = event.tool;
    const callId = String(tool.toolCallId || "");
    const existing = callId
      ? blocks.find((blk) => blk.type === "tool" && blk.toolCallId === callId)
      : null;
    if (existing) {
      if (tool.title) existing.title = String(tool.title);
      if (tool.kind) existing.kind = String(tool.kind);
      if (tool.status) existing.status = String(tool.status);
      if (tool.args) existing.args = String(tool.args);
    } else {
      blocks.push({
        type: "tool",
        toolCallId: callId,
        title: String(tool.title || ""),
        kind: String(tool.kind || ""),
        status: String(tool.status || "pending"),
        args: String(tool.args || ""),
      });
    }
    return;
  }
  if (event.type === "text" && event.text) {
    const last = blocks[blocks.length - 1];
    if (last && last.type === "text") {
      if (event.replace) last.text = event.text;
      else if (event.delta) last.text += event.text;
      else last.text += `\n\n${event.text}`;
    } else {
      blocks.push({ type: "text", text: event.text });
    }
  }
}

// 将连续的思考/工具块折叠成一组，与正文块按真实时间顺序交错排列
function groupChronologicalBlocks(blocks) {
  const groups = [];
  for (const blk of blocks || []) {
    if (blk.type === "text") {
      if (!blk.text) continue;
      groups.push({ kind: "text", text: blk.text });
    } else if (blk.type === "system") {
      groups.push({ kind: "system", blk });
    } else if (blk.type === "thought" || blk.type === "tool") {
      if (blk.type === "thought" && !blk.text) continue;
      const last = groups[groups.length - 1];
      if (last && last.kind === "process") last.items.push(blk);
      else groups.push({ kind: "process", items: [blk] });
    }
  }
  return groups;
}

// 工具摘要 chips（P0-1，借鉴 Kimi Code 的 tools.chip.* 做法）：
// 按 kind 归类计数 + 失败计数。改动行数与路径清单需要内容级数据
// （当前后端只落工具标题与状态），属独立立项，这里不臆造。
const TOOL_KIND_META = Object.freeze({
  edit: { icon: "pencil", label: "chat.chip_edit" },
  read: { icon: "file", label: "chat.chip_read" },
  execute: { icon: "terminal", label: "chat.chip_exec" },
  search: { icon: "search", label: "chat.chip_search" },
  fetch: { icon: "link", label: "chat.chip_fetch" },
  think: { icon: "circle-half", label: "chat.chip_think" },
});
const TOOL_KIND_ORDER = Object.freeze(["edit", "read", "execute", "search", "fetch", "think"]);

function summarizeToolBlocks(items) {
  const counts = new Map();
  let failed = 0;
  let total = 0;
  for (const item of items || []) {
    if (!item || item.type !== "tool") continue;
    total += 1;
    const kind = String(item.kind || "other");
    counts.set(kind, (counts.get(kind) || 0) + 1);
    if (item.status === "failed") failed += 1;
  }
  return { counts, failed, total };
}

function processSummarySignature(items, running) {
  const { counts, failed, total } = summarizeToolBlocks(items);
  const kinds = [...counts.entries()]
    .sort((a, b) => a[0].localeCompare(b[0]))
    .map(([kind, count]) => `${kind}:${count}`)
    .join(",");
  return `${running ? "1" : "0"}|${total}|${failed}|${kinds}`;
}

function buildProcessSummaryChildren(items, running) {
  const { counts, failed, total } = summarizeToolBlocks(items);
  const hasThought = (items || []).some((item) => item && item.type === "thought" && item.text);
  const nodes = [];
  if (running) nodes.push(element("span", "chat-chip is-live", t("chat.chip_running")));
  for (const kind of TOOL_KIND_ORDER) {
    const count = counts.get(kind);
    if (!count) continue;
    const meta = TOOL_KIND_META[kind];
    const chip = element("span", "chat-chip");
    chip.append(iconNode(meta.icon));
    chip.append(element("span", "", t(meta.label, { n: String(count) })));
    nodes.push(chip);
  }
  let other = total;
  for (const kind of TOOL_KIND_ORDER) other -= counts.get(kind) || 0;
  if (other > 0) {
    const chip = element("span", "chat-chip");
    chip.append(iconNode("tool"));
    chip.append(element("span", "", t("chat.chip_other", { n: String(other) })));
    nodes.push(chip);
  }
  if (failed > 0) {
    const chip = element("span", "chat-chip is-danger");
    chip.append(iconNode("warning"));
    chip.append(element("span", "", t("chat.chip_failed", { n: String(failed) })));
    nodes.push(chip);
  }
  if (!total && hasThought) {
    nodes.push(element("span", "chat-chip-text", t(running ? "chat.thought_running" : "chat.thought_done")));
  }
  return nodes;
}

function patchProcessBody(body, items) {
  // 按位置增量更新过程块内部条目（思考文本 / 工具状态行），避免整块重建导致选中失焦
  while (body.children.length > items.length) {
    body.lastElementChild.remove();
  }
  items.forEach((item, idx) => {
    const existing = body.children[idx];
    if (item.type === "thought") {
      if (existing && existing.classList.contains("chat-thought-body")) {
        if (existing.textContent !== item.text) existing.textContent = item.text;
      } else {
        const node = element("div", "chat-thought-body", item.text);
        if (existing) body.replaceChild(node, existing);
        else body.append(node);
      }
    } else if (item.type === "tool") {
      const iconName = STEP_STATUS_ICONS[item.status] || "circle";
      const iconClass = `chat-step-icon status-${item.status || "pending"}`;
      const titleText = item.title || item.kind || t("chat.step_tool");
      const argsText = item.args ? String(item.args) : "";
      if (existing && existing.classList.contains("chat-step")) {
        if (item.toolCallId) existing.dataset.callId = String(item.toolCallId);
        const iconEl = existing.querySelector(".chat-step-icon");
        const titleEl = existing.querySelector(".chat-step-title");
        if (iconEl) {
          if (iconEl.className !== iconClass) iconEl.className = iconClass;
          if (iconEl.dataset.icon !== iconName) {
            iconEl.innerHTML = iconSvg(iconName);
            iconEl.dataset.icon = iconName;
          }
        }
        if (titleEl && titleEl.textContent !== titleText) titleEl.textContent = titleText;
        let argsEl = existing.querySelector(".chat-step-args");
        if (argsText) {
          if (!argsEl) {
            argsEl = element("div", "chat-step-args");
            const textCol = existing.querySelector(".chat-step-text") || existing;
            textCol.append(argsEl);
          }
          if (argsEl.textContent !== argsText) argsEl.textContent = argsText;
        } else if (argsEl) {
          argsEl.remove();
        }
      } else {
        const row = element("div", "chat-step");
        if (item.toolCallId) row.dataset.callId = String(item.toolCallId);
        const textCol = element("div", "chat-step-text");
        textCol.append(element("span", "chat-step-title", titleText));
        if (argsText) textCol.append(element("div", "chat-step-args", argsText));
        row.append(iconSpan(iconName, iconClass), textCol);
        if (existing) body.replaceChild(row, existing);
        else body.append(row);
      }
    }
  });
}

function buildGroupNode(group, index, running) {
  if (group.kind === "system") {
    return buildSystemNoteNode(group.blk, index);
  }
  if (group.kind === "process") {
    const details = document.createElement("details");
    details.className = "chat-process";
    details.dataset.groupKind = "process";
    details.dataset.groupIdx = String(index);
    details.dataset.running = running ? "1" : "0";
    details.open = running;
    const summary = element("summary");
    summary.dataset.sig = processSummarySignature(group.items, running);
    summary.append(...buildProcessSummaryChildren(group.items, running));
    details.append(summary);
    const body = element("div", "chat-process-body");
    patchProcessBody(body, group.items);
    details.append(body);
    return details;
  }
  const md = element("div", `md-body${running ? " is-streaming-tail" : ""}`);
  md.dataset.groupKind = "text";
  md.dataset.groupIdx = String(index);
  md.dataset.raw = group.text;
  md.innerHTML = markdownToHtml(group.text);
  return md;
}

// 压缩点：此前完全静默（用户不知道上下文已被压缩），改为在对话流里显式标注
function makeCompactionNoteNode(item) {
  const text = String(item.text || "");
  const detail = text.replace(/^\[compaction-point\]\s*/, "").trim();
  const node = element("div", "chat-compaction-note");
  node.append(iconNode("layers"));
  node.append(element("span", "chat-compaction-text", t("chat.compaction_note")));
  if (detail) node.append(element("span", "chat-compaction-detail", detail));
  return node;
}

function buildSystemNoteNode(blk, index) {
  const note = element("div", "chat-system-note", systemNoteText(blk));
  note.dataset.groupKind = "system";
  note.dataset.groupIdx = String(index);
  return note;
}

function renderBlocksInto(blocksHost, blocks, { streaming = false } = {}) {
  const groups = groupChronologicalBlocks(blocks);
  while (blocksHost.children.length > groups.length) {
    blocksHost.lastElementChild.remove();
  }
  groups.forEach((group, index) => {
    const isLast = index === groups.length - 1;
    const running = streaming && isLast;
    const existing = blocksHost.children[index];
    if (existing && existing.dataset.groupKind === group.kind) {
      existing.dataset.groupIdx = String(index);
      if (group.kind === "process") {
        const wasRunning = existing.dataset.running === "1";
        existing.dataset.running = running ? "1" : "0";
        if (wasRunning && !running) {
          existing.open = false; // 刚从活跃尾块落定：自动折叠一次，此后保留用户手工展开状态
        }
        const summary = existing.querySelector("summary");
        const nextSig = processSummarySignature(group.items, running);
        if (summary && summary.dataset.sig !== nextSig) {
          summary.dataset.sig = nextSig;
          summary.replaceChildren(...buildProcessSummaryChildren(group.items, running));
        }
        const body = existing.querySelector(".chat-process-body");
        if (body) patchProcessBody(body, group.items);
      } else if (group.kind === "text") {
        existing.classList.toggle("is-streaming-tail", running);
        // 仅当该正文块文本发生变化时重算 Markdown，前序已落定段落 DOM 引用保持不变（可选中复制）
        if (existing.dataset.raw !== group.text) {
          existing.dataset.raw = group.text;
          existing.innerHTML = markdownToHtml(group.text);
        }
      } else if (group.kind === "system") {
        const next = systemNoteText(group.blk);
        if (existing.textContent !== next) existing.textContent = next;
      }
    } else {
      const node = buildGroupNode(group, index, running);
      if (existing) blocksHost.replaceChild(node, existing);
      else blocksHost.append(node);
    }
  });
}

function makeAssistantBlocksNode(blocks, { streaming = false, agent = null, showMeta = true, ts = "", durationMs = null } = {}) {
  const node = element("div", `chat-msg role-assistant${streaming ? " is-streaming" : ""}`);
  if (streaming) node.dataset.liveStream = "1";
  if (agent && showMeta) {
    const meta = element("div", "chat-msg-meta");
    meta.append(makeToolMark(agent));
    node.append(meta);
  }
  const blocksHost = element("div", "chat-msg-blocks");
  renderBlocksInto(blocksHost, blocks, { streaming });
  node.append(blocksHost);
  if (!streaming && ts) node.append(makeMsgTimeLine("assistant", ts, durationMs));
  return node;
}

// 直播气泡的稳定锚点：用户插话时会在直播气泡后面追加用户气泡，
// 此时 ".chat-msg.is-streaming:last-of-type" 会失效（不再是最后一个 div），
// 导致后续每个流式事件都新建气泡并把累计 blocks 整段重复渲染到插话之后。
function liveStreamBubble(container) {
  return container.querySelector('.chat-msg.is-streaming[data-live-stream="1"]');
}

// 直播气泡接管同一回合的展示时，移除历史里尚未收束的 checkpoint 行，
// 防止 selectThread 重拉历史后「落库行 + 直播气泡」两份完全相同的消息并存。
function removeUnfinishedCheckpoint(container) {
  container.querySelectorAll('.chat-msg[data-unfinished-checkpoint="1"]').forEach((node) => node.remove());
}

// 流式事件按线程路由：累计进该线程的 stream.blocks 缓冲，只有"正在查看这个线程"
// 才写 DOM。切到别的线程时其他线程的回合照跑，切回来由 selectThread 用缓冲恢复。
function handleChatEvent(threadId, event) {
  if (event.type === "session_state" || (event.type === "system" && event.code === "session_state")) {
    if (threadId) applyProtocolStateSnapshot(threadId, event);
    return;
  }
  if (event.type === "steer") {
    if (threadId) loadSteers(threadId).catch(() => {});
    return;
  }
  if (event.type === "config") {
    // agent 改了配置（config_option_update / current_mode_update）：
    // 胶囊要跟着变，否则显示的是过期值
    if (threadId && threadId === chatState.activeThreadId && chatState.activeThread) {
      loadThreadConfig(chatState.activeThread).catch(() => {});
    }
    return;
  }
  if (event.type === "subagents") {
    // agent 登记/更新了子会话：右侧「子会话」页重拉（切到别的页签就不用动）
    if (
      threadId
      && threadId === chatState.activeThreadId
      && dockState.open
      && dockState.tab === "subagents"
    ) {
      renderDock();
    }
    return;
  }
  if (event.type === "plan") {
    // agent 更新了执行计划：右侧「计划」页重拉（切到别的页签就不用动）
    if (
      threadId
      && threadId === chatState.activeThreadId
      && dockState.open
      && dockState.tab === "work"
    ) {
      renderDock();
    }
    return;
  }
  if (event.type === "segment_boundary") {
    if (threadId) scheduleBoundaryRefresh(threadId);
    return;
  }
  const stream = chatState.streams[threadId];
  if (!stream) return;
  ensureStreamSegments(stream);
  const displayed = chatState.activeThreadId === threadId;
  const container = document.getElementById("chat-messages");
  if (displayed && event.type !== "done" && event.type !== "error") showTypingIndicator();
  if (event.type === "title" && event.text) {
    if (displayed) document.getElementById("chat-title").textContent = event.text;
    loadChatThreads().catch(() => {});
    return;
  }

  const patchBucketNode = (key, bucket) => {
    if (!displayed || !container) return;
    let node = [...container.querySelectorAll(".chat-msg[data-node-key]")].find((n) => n.dataset.nodeKey === "m:" + key);
    const sig = JSON.stringify(bucket);
    if (!node) {
      const agent = chatState.activeThread?.source || chatState.threads.find((t) => t.id === threadId)?.source;
      node = makeAssistantBlocksNode(bucket, { streaming: true, agent, showMeta: true });
      node.dataset.nodeKey = "m:" + key;
      if (key !== "legacy-live") { node.dataset.messageId = key; if (Number.isFinite(Number(key))) node.dataset.timelineSeq = String(event.timeline_seq ?? ""); }
      messageRenderSigs.set(node, sig);
      const typing = container.querySelector(".chat-typing");
      if (typing) container.insertBefore(node, typing); else container.append(node);
    } else if (messageRenderSigs.get(node) !== sig) {
      const host = node.querySelector(".chat-msg-blocks");
      if (host) renderBlocksInto(host, bucket, { streaming: true });
      messageRenderSigs.set(node, sig);
    }
    keepTypingIndicatorLast();
    if (chatNearBottom()) container.scrollTop = container.scrollHeight;
  };

  if (event.type === "system" && event.segment_message_id == null) {
    if (!displayed) { showToast(systemNoteText(event)); return; }
    const note = element("div", "chat-system-note", systemNoteText(event));
    container.append(note);
    keepTypingIndicatorLast();
    return;
  }
  if (event.type === "thought" || event.type === "tool" || event.type === "text" || event.type === "system") {
    if (event.type === "text" && event.text && displayed && document.visibilityState === "visible") {
      const seq = Number(event.timeline_seq);
      markThreadRead(threadId, Number.isFinite(seq) && seq > 0 ? seq : undefined);
    }
    const bucket = segmentBucketForEvent(stream, event);
    appendStreamBlock(bucket, event);
    if (displayed) patchBucketNode(event.segment_message_id != null ? String(event.segment_message_id) : "legacy-live", bucket);
    return;
  }
  if (event.type === "error") {
    if (threadId) chatState.outcome[threadId] = "failed";
    if (displayed) {
      const note = element("div", "chat-error", event.text || t("chat.agent_error"));
      container.append(note);
      if (chatNearBottom()) container.scrollTop = container.scrollHeight;
    } else showToast(event.text || t("chat.agent_error"));
    return;
  }
  if (event.type === "done") {
    if (threadId) chatState.outcome[threadId] = event.cancelled ? "cancelled" : "completed";
    if (displayed) container.querySelectorAll(".chat-msg.is-streaming").forEach((n) => n.classList.remove("is-streaming"));
  }
}

// 输入区状态跟随"正在查看的线程"：它在跑就只留停止按钮，否则显示发送。
//
// 插话没有独立按钮：输入框回车即插话（sendPrompt 按有无活动流分流到
// sendSteerPrompt）。此前回合在跑时把发送按钮文案切成「插话」、与停止按钮并排，
// 等于给同一件事两个入口——撤掉按钮，只用占位文案说明回车当下的语义。
function composerPresentation(active, steerMode) {
  if (!active) return { sendLabelKey: "chat.send", hintKey: "" };
  if (steerMode === "native_steer") return { sendLabelKey: "chat.send_steer", hintKey: "chat.hint_steer_native" };
  if (steerMode === "concurrent_prompt") return { sendLabelKey: "chat.send_steer", hintKey: "chat.hint_steer_concurrent" };
  return { sendLabelKey: "chat.send_queue", hintKey: "chat.hint_steer_queue" };
}

function syncComposerState() {
  const stream = chatState.streams[chatState.activeThreadId];
  const active = Boolean(stream);
  const view = composerPresentation(active, chatState.activeThreadSteerMode || "queue_turn");
  const sendBtn = document.getElementById("chat-send");
  const stopBtn = document.getElementById("chat-stop");
  const hint = document.getElementById("chat-send-hint");
  sendBtn.disabled = false;
  sendBtn.hidden = false;
  sendBtn.dataset.i18n = view.sendLabelKey;
  sendBtn.textContent = t(view.sendLabelKey);
  stopBtn.hidden = !active;
  if (hint) {
    hint.hidden = !active || !view.hintKey || chatState.mode === "project";
    hint.textContent = view.hintKey ? t(view.hintKey) : "";
  }
  updateComposerPlaceholder();
}

function renderSteerQueue() {
  const host = document.getElementById("steer-queue");
  if (!host) return;
  const all = chatState.activeThreadId && Array.isArray(chatState.steers?.[chatState.activeThreadId])
    ? chatState.steers[chatState.activeThreadId] : [];
  // 队列卡只留「还没下发给 agent」的：已下发的插话已经进了聊天历史，
  // 两处同时显示就是同一个内容出现两次。
  const list = all.filter((item) => !item.state || item.state === "queued" || item.state === "sending");
  if (!list.length) {
    host.hidden = true;
    host.replaceChildren();
    return;
  }
  host.hidden = false;
  host.replaceChildren();
  host.append(element("div", "steer-queue-title", t("chat.steer_queue_title", { n: list.length })));
  for (const item of list) {
    const card = element("div", "steer-item");
    const stateLabel = item.state === "sending" ? t("chat.steer_state_dispatching") : t("chat.steer_state_queued");
    card.append(element("span", "steer-state-chip", stateLabel));
    card.append(element("span", "steer-item-text", item.text || ""));
    // 只有还没下发给 agent 的本地排队项才能撤回：已发出去了再"撤回"是撒谎。
    if (item.kind === "queue_turn" && item.state === "queued") {
      const recall = element("button", "steer-recall-btn");
      recall.type = "button";
      recall.title = t("chat.steer_recall_title");
      recall.setAttribute("aria-label", t("chat.steer_recall_title"));
      recall.append(iconNode("x"));
      recall.addEventListener("click", () => recallSteer(item.id));
      card.append(recall);
    }
    host.append(card);
  }
}

async function recallSteer(steerId) {
  const threadId = chatState.activeThreadId;
  if (!threadId) return;
  try {
    const result = await api("/api/chat/steer/recall", {
      method: "POST",
      body: JSON.stringify({ thread_id: threadId, steer_id: steerId }),
    });
    if (!chatState.steers) chatState.steers = {};
    chatState.steers[threadId] = Array.isArray(result.steers) ? result.steers : [];
    if (chatState.activeThreadId === threadId) renderSteerQueue();
    // 撤回连带删掉了已落库的用户行：消息流要重拉，否则那条"说过但没发"的话还留在历史里
    if (chatState.activeThreadId === threadId && chatState.mode === "thread") {
      selectThread(threadId).catch(() => {});
    }
    showToast(t("chat.steer_recalled"));
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("chat.steer_recall_failed"));
  }
}

async function loadSteers(threadId) {
  const result = await api(`/api/chat/steers?thread_id=${encodeURIComponent(threadId)}`);
  if (!chatState.steers) chatState.steers = {};
  const prevCount = Array.isArray(chatState.steers[threadId]) ? chatState.steers[threadId].length : 0;
  const prevFp = steerFingerprint(chatState.steers[threadId]);
  const nextList = Array.isArray(result.steers) ? result.steers : [];
  chatState.steers[threadId] = nextList;
  if (chatState.activeThreadId === threadId) {
    renderSteerQueue();
    const nextFp = steerFingerprint(nextList);
    if (nextFp !== prevFp && chatState.mode === "thread") {
      // 插话状态一变（排队 → 已下发 → 已被 agent 接收）就要重排消息流：
      // 它进历史的位置按真实时间算，之后的模型回复必须排在它后面。
      // 回合进行中同样要重排，否则直播气泡会把插话压到后面。
      if (chatState.streams[threadId]) {
        refreshThreadMessagesDuringStream(threadId).catch(() => {});
      } else {
        refreshThreadMessagesFromPostTurn(threadId).catch(() => {});
      }
    }
  }
  // 本地排队的插话由后端在回合结束后自动开新回合：检测到有新活动回合而前端未接流时自动接上
  const activeTaskId = result.active_task_id;
  const cur = chatState.streams[threadId];
  if (activeTaskId && !cur) {
    const s = { taskId: activeTaskId, abort: null, cancelTimer: null, text: "", thinking: "", blocks: [] };
    chatState.streams[threadId] = s;
    if (chatState.activeThreadId === threadId) {
      syncComposerState();
      startApprovalPolling(threadId);
      showTypingIndicator();
    }
    consumeTaskStream(threadId).catch(() => {});
    return;
  }
  // 续回合极快时可能在下一次轮询前已跑完：队列卡清空且当前无线程在跑流时重拉持久化消息补齐展示
  if (!activeTaskId && !cur && prevCount > nextList.length && chatState.activeThreadId === threadId && chatState.mode === "thread") {
    selectThread(threadId).catch(() => {});
  }
}

async function readAttachmentPayload() {
  const out = [];
  try {
    for (const att of chatState.attachments) {
      if (att.kind === "path") out.push({ kind: "path", name: att.name, path: att.path, mime: att.mime || imageMimeFromPath(att.path) });
      else out.push(await readUploadAttachment(att));
    }
    return out;
  } catch (error) {
    return null;
  }
}

async function sendSteerPrompt(prompt) {
  const threadId = chatState.activeThreadId;
  const input = document.getElementById("chat-input");
  const attachmentsPayload = await readAttachmentPayload();
  if (!attachmentsPayload) {
    showToast(t("chat.attachment_failed"));
    return;
  }
  const savedAtt = chatState.attachments.slice();
  input.value = "";
  releaseAttachments(chatState.attachments);
  chatState.attachments = [];
  renderAttachList();
  try {
    const result = await api("/api/chat/steer", {
      method: "POST",
      body: JSON.stringify({
        thread_id: threadId,
        prompt,
        attachments: attachmentsPayload.length ? attachmentsPayload : undefined,
      }),
    });
    if (!chatState.steers) chatState.steers = {};
    chatState.steers[threadId] = Array.isArray(result.steers) ? result.steers : [];
    if (chatState.activeThreadId === threadId) renderSteerQueue();
    loadChatThreads().catch(() => {});
  } catch (error) {
    input.value = prompt;
    chatState.attachments = savedAtt;
    renderAttachList();
    showToast(error.payload?.message ? tb(error.payload.message) : t("chat.send_failed"));
  }
}

async function sendPrompt() {
  const input = document.getElementById("chat-input");
  const prompt = input.value.trim();
  if (!prompt && !chatState.attachments.length) return;
  if (chatState.activeThreadId && chatState.streams[chatState.activeThreadId]) {
    await sendSteerPrompt(prompt);
    return;
  }
  // AionUI 式直达：不先建线程，直接输入即开聊（按当前选中 Agent 创建）。
  if (!chatState.activeThreadId) {
    const thread = await createThread();
    if (!thread) return;
  }
  const threadId = chatState.activeThreadId;
  chatState.streams[threadId] = { taskId: null, abort: null, cancelTimer: null, text: "", thinking: "", blocks: [] };
  syncComposerState();
  chatState.thoughtNode = null;
  chatState.stepsNode = null;
  // 附件负载：路径引用直传；内容上传读为 base64。读失败（如拖入的文件夹）就退回可发送状态。
  const attachmentsPayload = [];
  try {
    for (const att of chatState.attachments) {
      if (att.kind === "path") {
        attachmentsPayload.push({ kind: "path", name: att.name, path: att.path, mime: att.mime || imageMimeFromPath(att.path) });
      } else {
        attachmentsPayload.push(await readUploadAttachment(att));
      }
    }
  } catch (error) {
    delete chatState.streams[threadId];
    syncComposerState();
    showToast(t("chat.attachment_failed"));
    return;
  }
  const container = document.getElementById("chat-messages");
  container.scrollTop = container.scrollHeight;
  input.value = "";
  releaseAttachments(chatState.attachments);
  chatState.attachments = [];
  renderAttachList();
  showTypingIndicator();
  startApprovalPolling(threadId);
  try {
    const result = await apiWithTrustRetry("/api/chat/send", {
      thread_id: threadId,
      prompt,
      attachments: attachmentsPayload.length ? attachmentsPayload : undefined,
    });
    chatState.streams[threadId].taskId = result.task_id;
  } catch (error) {
    delete chatState.streams[threadId];
    syncComposerState();
    removeTypingIndicator();
    stopApprovalPolling(threadId);
    if (error.cancelledTrust) {
      input.value = prompt;
      return;
    }
    const message = error.payload?.message ? tb(error.payload.message) : t("chat.send_failed");
    container.append(element("div", "chat-error", message));
    return;
  }
  await refreshThreadMessagesFromPostTurn(threadId).catch(() => {});
  await consumeTaskStream(threadId);
}

// SSE 事件流消费（sendPrompt 与消息"重新生成"共用），按线程路由渲染
async function consumeTaskStream(threadId) {
  const stream = chatState.streams[threadId];
  if (!stream) return;
  const abort = new AbortController();
  stream.abort = abort;
  syncComposerState();
  try {
    const response = await fetch(`/api/chat/stream?task=${encodeURIComponent(stream.taskId)}`, {
      headers: { "X-Session-Trail-Key": apiKey },
      signal: abort.signal,
    });
    if (!response.ok || !response.body) {
      throw new Error(`HTTP ${response.status}`);
    }
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const chunks = buffer.split("\n\n");
      buffer = chunks.pop();
      for (const chunk of chunks) {
        const line = chunk.split("\n").find((item) => item.startsWith("data: "));
        if (!line) continue;
        try {
          handleChatEvent(threadId, JSON.parse(line.slice(6)));
        } catch (error) { /* 事件行不完整时忽略 */ }
      }
    }
  } catch (error) {
    if (!abort.signal.aborted && chatState.activeThreadId === threadId) {
      document.getElementById("chat-messages").append(element("div", "chat-error", t("chat.stream_failed")));
    }
  } finally {
    if (stream.cancelTimer) {
      clearTimeout(stream.cancelTimer);
      stream.cancelTimer = null;
    }
    if (chatState.streams[threadId] !== stream) return;
    delete chatState.streams[threadId];
    syncComposerState();
    stopApprovalPolling(threadId);
    // 回合收束：这个线程的运行时长记录一并清掉（不看它的时候也会清，别留陈旧起点）
    runStatus.startedAt.delete(threadId);
    // 该线程正在看：清打字指示并重拉持久化历史；没在看就等下次打开时从 store 读
    if (chatState.activeThreadId === threadId) {
      removeTypingIndicator();
      chatState.thoughtNode = null;
      chatState.stepsNode = null;
      selectThread(threadId).catch(() => {});
    }
    loadChatThreads().catch(() => {});
  }
}

async function stopChat() {
  const tid = chatState.activeThreadId;
  const stream = chatState.streams[tid];
  if (!stream) return;
  try {
    await api("/api/chat/cancel", { method: "POST", body: JSON.stringify({ task_id: stream.taskId }) });
    showToast(t("chat.stop_sent"));
    // 不立刻 abort() 抢跑：等后端落盘半截回复并自然推送 done 关闭流，
    // 仅在 4 秒后流仍未关闭时强制 abort 兜底，避免把刚看到的内容刷没。
    if (!stream.cancelTimer) {
      stream.cancelTimer = setTimeout(() => {
        if (chatState.streams[tid] === stream && stream.abort) stream.abort.abort();
      }, 4000);
    }
  } catch (error) {
    showToast(t("chat.stop_failed"));
    if (stream.abort) stream.abort.abort();
  }
}

// ---- 工具审批（ACP request_permission）----

// 审批轮询按线程独立进行（多线程并发跑时各自的 request_permission 互不干扰）；
// 卡片只在"正在查看该线程"时渲染，避免别的线程的审批卡进当前视图。
function startApprovalPolling(threadId) {
  stopApprovalPolling(threadId);
  const poll = async () => {
    loadSteers(threadId).catch(() => {});
    let result;
    try {
      result = await api(`/api/chat/approvals?thread_id=${encodeURIComponent(threadId)}`);
    } catch (error) {
      return;
    }
    if (chatState.activeThreadId === threadId) renderApprovals(result.approvals || []);
  };
  poll().catch(() => {});
  chatState.approvalTimers[threadId] = setInterval(() => poll().catch(() => {}), 2000);
}

function stopApprovalPolling(threadId) {
  if (threadId === undefined) {
    for (const id of Object.keys(chatState.approvalTimers)) stopApprovalPolling(id);
    return;
  }
  if (chatState.approvalTimers[threadId]) {
    clearInterval(chatState.approvalTimers[threadId]);
    delete chatState.approvalTimers[threadId];
  }
  if (chatState.activeThreadId === threadId) renderApprovals([]);
}

// 审批卡片的「依据」：agent 通过 ACP toolCall 给出的命令/路径原文。
// 2026-12-23 现场：卡上只有 "Bash"，用户看不到要跑什么命令，审批没有依据。
// 后端把 toolCall.content 的文本与 rawInput 的结构化入参一并带出（detail）。
function approvalDetailLines(approval) {
  const detail = approval.detail || {};
  const lines = [];
  const seen = new Set();
  const push = (line) => {
    const text = String(line ?? "").trim();
    if (!text || seen.has(text)) return;
    seen.add(text);
    lines.push(text);
  };
  for (const text of Array.isArray(detail.texts) ? detail.texts : []) {
    push(text);
  }
  const raw = detail.raw_input;
  if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    for (const [key, value] of Object.entries(raw)) {
      if (value === null || value === undefined) continue;
      const rendered = typeof value === "string" ? value : JSON.stringify(value);
      if (seen.has(rendered)) continue; // 与文本依据重复的就不补第二遍
      push(`${key}: ${rendered}`);
    }
  }
  return lines;
}

function buildApprovalCard(approval, onDecided) {
  const card = element("div", "chat-approval");
  card.dataset.approvalId = approval.id;
  const head = element("div", "chat-approval-head");
  head.append(
    element("span", "chat-approval-title", `${t("chat.approval_title")}: ${approval.title}`),
  );
  card.append(head);
  // 依据块夹在标题与按钮之间：用户先看到要跑什么，再决定批不批
  const detailLines = approvalDetailLines(approval);
  if (detailLines.length) {
    card.append(element("pre", "chat-approval-detail", detailLines.join("\n")));
  }
  const actions = element("div", "chat-approval-actions");
  const options = Array.isArray(approval.options) && approval.options.length
    ? approval.options
    : [{ optionId: "allow", kind: "allow_once", name: t("chat.approve_once") }, { optionId: "reject", kind: "reject_once", name: t("chat.reject") }];
  for (const option of options) {
    const button = element(
      "button",
      `button ${option.kind && option.kind.startsWith("allow") ? "button-accent" : "button-danger"} chat-approval-button`,
      option.name || option.optionId,
    );
    button.type = "button";
    button.addEventListener("click", async () => {
      button.disabled = true;
      try {
        await api("/api/chat/approvals/decision", {
          method: "POST",
          body: JSON.stringify({ id: approval.id, option_id: option.optionId }),
        });
        card.remove();
        if (onDecided) onDecided(approval);
      } catch (error) {
        button.disabled = false;
        showToast(t("chat.approval_failed"));
      }
    });
    actions.append(button);
  }
  card.append(actions);
  return card;
}

function renderApprovals(approvals) {
  const container = document.getElementById("chat-approvals");
  if (!container) return;
  const existing = new Set(
    [...container.children].map((node) => node.dataset.approvalId),
  );
  for (const approval of approvals) {
    if (existing.has(approval.id)) {
      existing.delete(approval.id);
      continue;
    }
    const card = buildApprovalCard(approval, (item) => {
      // 侧栏角标即时同步：挂起计数减一（下一轮 threads 拉取会以服务端为准校正）
      const thread = chatState.threads.find((entry) => entry.id === item.thread_id) ||
        chatState.threads.find((entry) => entry.id === chatState.activeThreadId);
      if (thread && (thread.approvals_pending ?? 0) > 0) {
        thread.approvals_pending -= 1;
        if (thread.approvals_pending <= 0) delete thread.approvals_pending;
      }
      renderThreadList();
    });
    container.append(card);
    container.scrollIntoView({ block: "nearest" });
  }
  // 已消失（被处理/超时）的卡片移除
  for (const node of [...container.children]) {
    if (existing.has(node.dataset.approvalId)) node.remove();
  }
}

// 部分 agent 的选项名冗长（如 CodeBuddy 的 "Local Environment"）：
// 显示时缩短，实际 value 不动（选择仍发原值）。
const SHORT_OPTION_NAMES = Object.freeze({
  "local environment": "Local",
  "sandbox environment": "Sandbox",
  "cloud environment": "Cloud",
  "k3.1 pro highspeed 2x usage cost": "K3.1 Pro HS",
  "k2.7 code highspeed": "K2.7 Code HS",
});

function shortOptionName(name) {
  if (!name) return name;
  return SHORT_OPTION_NAMES[name.trim().toLowerCase()] || name;
}

// ---- 线程/起始页配置选择器（完全通用：agent 返回什么 configOptions
// 就渲染什么，用 agent 自己的命名——对每个 agent 同等看待）----

function renderConfigChips(options, thread) {
  const wrapper = document.getElementById("chat-config");
  if (!wrapper) return;
  wrapper.replaceChildren();
  let visible = false;
  const threadValues = thread ? thread.config || {} : null;
  for (const option of options || []) {
    if (option.type && option.type !== "select") continue;
    const choices = option.options || [];
    const stored = threadValues ? threadValues[option.id] : chatState.startSettings[option.id];
    const current = option.currentValue || stored || "";
    if (!choices.length && !current) continue;
    visible = true;
    wrapper.append(buildConfigChip(option, choices, current, thread));
  }
  wrapper.hidden = !visible;
}

// 配置 chip 自定义弹层（同"换 Agent"菜单）：点击展开、点选生效——
// 原生 select 的点击行为反复出怪毛病，统一弃用。
function buildConfigChip(option, choices, current, thread) {
  const wrap = element("div", "config-chip-custom");
  const button = element("button", "config-chip-button");
  button.type = "button";
  const menu = element("div", "config-chip-menu");
  menu.hidden = true;

  // 有些 agent（CodeBuddy）会给不同 value 的选项起相同 name
  // （hy4.1-flash 与 hy4.1-flash-paid 都叫 "Hy4.1 flash"）。
  // 仅对同组内重名的候选用真实 value 消歧，value 本身仍原样提交。
  const displayNameOf = (choice) => shortOptionName(choice.name || choice.value);
  const nameCounts = new Map();
  for (const choice of choices) {
    const key = displayNameOf(choice).trim().toLowerCase();
    nameCounts.set(key, (nameCounts.get(key) || 0) + 1);
  }
  const choiceLabel = (choice) => {
    const name = displayNameOf(choice);
    const key = name.trim().toLowerCase();
    if (nameCounts.get(key) < 2 || !choice.value || name === choice.value) return name;
    return `${name} (${choice.value})`;
  };
  const labelOf = (value) => {
    if (!value) return t("chat.config_auto");
    const match = choices.find((choice) => choice.value === value);
    if (!match) return value;
    return choiceLabel(match);
  };
  const syncButton = (value) => {
    button.replaceChildren(
      element("span", "config-chip-label", labelOf(value)),
      iconSpan("chevron-down", "config-chip-caret"),
    );
    button.title = option.name || option.id;
  };
  const markActive = (value) => {
    for (const item of menu.querySelectorAll(".config-chip-item")) {
      item.classList.toggle("is-active", item.dataset.value === value);
    }
  };
  const apply = (value) => {
    menu.hidden = true;
    syncButton(value);
    markActive(value);
    if (thread) {
      api("/api/chat/settings", {
        method: "POST",
        body: JSON.stringify({ thread_id: thread.id, settings: { [option.id]: value } }),
      }).then(() => showToast(t("chat.config_applied"))).catch((error) => {
        showToast(error.payload?.message ? tb(error.payload.message) : t("chat.config_failed"));
      });
    } else {
      chatState.startSettings[option.id] = value;
    }
  };

  // "自动"= 不覆盖，用 agent 自己的默认；置顶。
  const autoItem = element("button", "config-chip-item");
  autoItem.type = "button";
  autoItem.dataset.value = "";
  autoItem.textContent = t("chat.config_auto");
  autoItem.addEventListener("click", () => apply(""));
  menu.append(autoItem);
  for (const choice of choices) {
    const item = element("button", "config-chip-item");
    item.type = "button";
    item.dataset.value = choice.value;
    item.textContent = choiceLabel(choice);
    item.title = [choiceLabel(choice), choice.description].filter(Boolean).join(" · ");
    item.addEventListener("click", () => apply(choice.value));
    menu.append(item);
  }
  button.onclick = () => {
    markActive(current);
    menu.hidden = !menu.hidden;
  };
  syncButton(current);
  if (!choices.length) button.disabled = true;  // 只读型选项（无候选）
  wrap.append(button, menu);
  return wrap;
}

async function loadThreadConfig(thread) {
  let options = [];
  try {
    const result = await api(`/api/chat/config?thread_id=${encodeURIComponent(thread.id)}`);
    options = result.configOptions || [];
  } catch (error) {
    options = [];
  }
  renderConfigChips(options, thread);
}

async function loadStartConfig() {
  const source = chatState.selectedAgent;
  if (!source) {
    renderConfigChips([], null);
    return;
  }
  let options = chatState.configCache[source];
  if (!options || !options.length) {
    // 首次选中：后端后台预建 ACP 会话（1~3 秒），轮询到配置就绪即渲染。
    const agent = chatState.agents.find((item) => item.source === source);
    for (let attempt = 0; attempt < 6; attempt++) {
      try {
        const result = await api(`/api/chat/config-defaults?source=${encodeURIComponent(source)}`);
        options = result.configOptions || [];
      } catch (error) {
        options = [];
      }
      if (options.length) {
        chatState.configCache[source] = options;
        break;
      }
      if (!(agent && agent.acp)) break;
      await new Promise((resolve) => setTimeout(resolve, 1000));
    }
    // 预建仍在进行：稍后补渲染一次（用户没切走才生效）。
    if (!options.length && agent && agent.acp) {
      setTimeout(() => {
        if (chatState.selectedAgent === source && !chatState.activeThreadId) {
          loadStartConfig().catch(() => {});
        }
      }, 2500);
    }
  }
  if (chatState.selectedAgent === source) {
    renderConfigChips(options || [], null);
    // 缓存命中也触发一次后台刷新：agent 升级（configOptions 变化）后自发更新。
    api(`/api/chat/config-refresh?source=${encodeURIComponent(source)}`).catch(() => {});
    setTimeout(() => {
      if (chatState.selectedAgent !== source || chatState.activeThreadId) return;
      api(`/api/chat/config-defaults?source=${encodeURIComponent(source)}`)
        .then((result) => {
          const fresh = result.configOptions || [];
          if (fresh.length && JSON.stringify(fresh) !== JSON.stringify(options)) {
            chatState.configCache[source] = fresh;
            renderConfigChips(fresh, null);
          }
        })
        .catch(() => {});
    }, 3500);
  }
}

function showError(message) {
  const banner = document.getElementById("error-banner");
  banner.textContent = message;
  banner.hidden = false;
}

function showToast(message) {
  const toast = document.getElementById("toast");
  clearTimeout(toastTimer);
  toast.textContent = message;
  toast.hidden = false;
  toastTimer = setTimeout(() => { toast.hidden = true; }, 4500);
}

function bindControls() {
  for (const tab of document.querySelectorAll(".view-tab")) {
    tab.addEventListener("click", () => {
      switchView(tab.dataset.view);
      if (tab.dataset.view === "chat" && projectState.enabled) {
        const target = projectState.selectedRoot ||
          projectState.projects.find((p) => !p.archived)?.root_path || "none";
        openProject(target).catch(() => {});
      }
    });
  }
  bindGlobalSearch();
  const projectAddBtn = document.getElementById("project-add");
  if (projectAddBtn) projectAddBtn.addEventListener("click", () => addProjectFlow());
  const projectNameDialog = document.getElementById("project-name-dialog");
  if (projectNameDialog) {
    document.getElementById("project-name-close").addEventListener("click", () => projectNameDialog.close());
    projectNameDialog.addEventListener("click", (event) => {
      if (event.target === event.currentTarget) event.currentTarget.close();
    });
    document.getElementById("project-name-input").addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        document.getElementById("project-name-save").click();
      }
    });
  }
  document.getElementById("chat-new").addEventListener("click", () => {
    if (projectState.enabled) {
      const preset = projectState.selectedRoot && projectState.selectedRoot !== "none"
        ? projectState.selectedRoot : null;
      startNewThreadInProject(preset);
      return;
    }
    setChatMode("start");
    document.getElementById("chat-input").focus();
  });
  document.getElementById("chat-send").addEventListener("click", sendPrompt);
  document.getElementById("chat-stop").addEventListener("click", stopChat);
  document.getElementById("workdir-toggle").addEventListener("click", () => {
    chatState.workdirExpanded = !chatState.workdirExpanded;
    document.getElementById("workdir-row").hidden = !chatState.workdirExpanded;
    if (!chatState.workdirExpanded) document.getElementById("chat-workdir").value = "";
    else document.getElementById("chat-workdir").focus();
    checkWorkdirHistory().catch(() => {});
  });
  document.getElementById("chat-workdir").addEventListener("change", () => {
    checkWorkdirHistory().catch(() => {});
  });
  document.getElementById("chat-input").addEventListener("keydown", (event) => {
    // 输入法组合中的回车（选词确认）不算发送；keyCode 229 兜底 Safari 的 isComposing 时序差
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing && event.keyCode !== 229) {
      event.preventDefault();
      sendPrompt();
    }
  });
  document.getElementById("chat-input").addEventListener("input", saveComposerDraft);
  bindSuggest();

  // 附件：+ 按钮走服务端文件浏览器（零拷贝路径引用）；文件输入/粘贴走内容上传。
  document.getElementById("chat-attach").addEventListener("click", () => {
    openFsDialog("file", (entry) => addPathAttachment(entry.path, entry.name));
  });
  const fileInput = document.getElementById("chat-file-input");
  fileInput.addEventListener("change", () => {
    addContentAttachments([...fileInput.files]);
    fileInput.value = "";
  });
  const input = document.getElementById("chat-input");
  input.addEventListener("paste", (event) => {
    // 剪贴板里的图片（截屏、网页图片复制）只出现在 clipboardData.items 里，
    // clipboardData.files 往往是空的 —— 只读 files 会让粘贴静默失败。
    const images = collectClipboardImages(event.clipboardData);
    if (images.length) {
      event.preventDefault();
      const named = images.map(nameClipboardImage);
      addContentAttachments(named);
      showToast(t("chat.paste_image_added", { n: String(named.length) }));
      return;
    }
    const files = [...(event.clipboardData?.files || [])];
    if (files.length) {
      event.preventDefault();
      addContentAttachments(files);
    }
  });
  // 拖拽：整块聊天区（起始页、消息流、输入框）都是投放区。文档级接管是因为文件落在
  // 投放区外时 WebView 会默认导航到 file://，整个界面被文件内容替换掉。
  const chatArea = document.getElementById("chat-area");
  let dragDepth = 0;
  const isFileDrag = (event) => {
    const list = Array.from(event.dataTransfer?.types || []);
    return list.includes("Files") || list.includes("text/uri-list");
  };
  const setDragActive = (active) => chatArea.classList.toggle("is-file-dragover", active);
  const resetFileDrag = () => {
    dragDepth = 0;
    setDragActive(false);
  };
  document.addEventListener("dragenter", (event) => {
    if (!isFileDrag(event)) return;
    dragDepth += 1;
    setDragActive(chatArea.contains(event.target));
  });
  document.addEventListener("dragover", (event) => {
    if (!isFileDrag(event)) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
    setDragActive(chatArea.contains(event.target));
  });
  document.addEventListener("dragleave", (event) => {
    if (!isFileDrag(event)) return;
    dragDepth = event.relatedTarget ? dragDepth - 1 : 0;
    if (dragDepth <= 0) resetFileDrag();
  });
  document.addEventListener("drop", (event) => {
    if (!isFileDrag(event)) return;
    event.preventDefault();
    resetFileDrag();
    if (chatArea.contains(event.target)) addDroppedItems(collectDroppedItems(event.dataTransfer));
  });
  // 拖拽进行中不会有普通 mousemove，所以它一到就说明拖拽已经结束：兜底清高亮
  document.addEventListener("mousemove", () => { if (dragDepth) resetFileDrag(); });
  // 托盘原生桥在 drop / 离开窗口时调用：WebKitGTK 在时序竞争下不给页面 drop 事件（见 tray/app.py）
  window.sessionTrailDragReset = resetFileDrag;
  bindFsDialog();
  document.getElementById("handoff-close").addEventListener("click", () => {
    document.getElementById("handoff-dialog").close();
  });
  document.getElementById("handoff-dialog").addEventListener("click", (event) => {
    if (event.target === event.currentTarget) event.currentTarget.close();
  });
  document.getElementById("handoff-create").addEventListener("click", createHandoff);
  // Esc 关闭打开中的动作菜单（并复位 aria-expanded）
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    const open = document.querySelectorAll(".session-action-menu:not([hidden])");
    closeThreadMenu();
    if (open.length) {
      for (const menu of open) menu.hidden = true;
      for (const button of document.querySelectorAll('[aria-haspopup="menu"]')) {
        button.setAttribute("aria-expanded", "false");
      }
      return;
    }
    if (window.innerWidth <= 1000 && document.querySelector(".chat-sidebar")?.classList.contains("is-drawer-open")) {
      setSidebarDrawerOpen(false);
      document.getElementById("mobile-sidebar-toggle")?.focus();
      return;
    }
    if (window.innerWidth <= 1000 && dockState.open && chatState.mode === "thread") {
      toggleDock();
    }
  });
  document.addEventListener("click", () => closeThreadMenu());
  document.addEventListener("contextmenu", () => closeThreadMenu());
  window.addEventListener("resize", () => {
    closeThreadMenu();
    if (window.innerWidth > 1000) setSidebarDrawerOpen(false);
    if (!dockExplicitPref) {
      const want = window.innerWidth >= 1360;
      if (dockState.open !== want) { dockState.open = want; renderDock(); }
    }
  });
  document.addEventListener("scroll", () => closeThreadMenu(), true);
  document.addEventListener("click", (event) => {
    for (const menu of document.querySelectorAll(".config-chip-menu, .agent-switch-menu")) {
      if (menu.hidden) continue;
      const host = menu.closest(".config-chip-custom, #chat-agent-switch");
      if (!host || !host.contains(event.target)) menu.hidden = true;
    }
    for (const menu of document.querySelectorAll(".session-action-menu")) {
      if (menu.hidden) continue;
      const host = menu.closest(".session-card, .session-child-wrap");
      if (!host || !host.contains(event.target)) menu.hidden = true;
    }
  });
  const fileDialog = document.getElementById("file-dialog");
  if (fileDialog) {
    document.getElementById("file-dialog-close").addEventListener("click", () => fileDialog.close());
    fileDialog.addEventListener("click", (event) => {
      if (event.target === event.currentTarget) fileDialog.close();
    });
  }
  const modeBrief = document.getElementById("handoff-mode-brief");
  const modeView = document.getElementById("handoff-mode-view");
  if (modeBrief) modeBrief.addEventListener("click", () => setHandoffMode("brief"));
  if (modeView) modeView.addEventListener("click", () => setHandoffMode("view"));
  document.querySelectorAll("[data-period]").forEach((button) => {
    button.addEventListener("click", () => {
      state.period = button.dataset.period;
      document.querySelectorAll("[data-period]").forEach((item) => {
        item.setAttribute("aria-pressed", String(item === button));
      });
      loadTimeline();
    });
  });
  document.getElementById("source-filter").addEventListener("change", (event) => {
    state.source = event.target.value;
    loadTimeline();
  });
  document.getElementById("project-filter").addEventListener("change", (event) => {
    state.workdir = event.target.value;
    loadTimeline();
  });
  document.getElementById("group-filter").addEventListener("change", (event) => {
    state.group = event.target.value;
    loadTimeline();
  });
  document.getElementById("text-filter").addEventListener("input", (event) => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      state.query = event.target.value.trim();
      loadTimeline();
    }, 250);
  });
  const threadSearch = document.getElementById("thread-search");
  if (threadSearch) {
    threadSearch.addEventListener("input", (event) => {
      chatState.threadQuery = event.target.value;
      renderThreadList();
    });
  }
  const hiddenPanel = document.getElementById("hidden-panel");
  if (hiddenPanel) {
    hiddenPanel.addEventListener("toggle", () => {
      if (hiddenPanel.open) loadHiddenSessions().catch(() => {});
    });
  }
  const recoveryPanel = document.getElementById("recovery-panel");
  if (recoveryPanel) {
    recoveryPanel.addEventListener("toggle", () => {
      if (recoveryPanel.open) loadArchivedThreads().catch(() => {});
    });
  }
  document.getElementById("segment-toggle").addEventListener("change", (event) => {
    state.collapse = event.target.checked;
    renderTimeline();
  });
  document.getElementById("clear-filters").addEventListener("click", () => {
    state.period = "all";
    state.source = "";
    state.workdir = "";
    state.query = "";
    state.group = "";
    document.getElementById("source-filter").value = "";
    document.getElementById("project-filter").value = "";
    document.getElementById("group-filter").value = "";
    document.getElementById("text-filter").value = "";
    document.querySelectorAll("[data-period]").forEach((button) => {
      button.setAttribute("aria-pressed", String(button.dataset.period === "all"));
    });
    loadTimeline();
  });
  document.getElementById("refresh-button").addEventListener("click", async () => {
    const button = document.getElementById("refresh-button");
    button.disabled = true;
    button.classList.add("is-refreshing");
    try {
      await api("/api/refresh", { method: "POST" });
      await Promise.all([loadStatus(), loadFilterOptions(), loadTimeline({ quiet: true })]);
      showToast(t("toast.refreshed"));
    } catch (error) {
      showToast(t("toast.refresh_failed"));
    } finally {
      button.disabled = false;
      button.classList.remove("is-refreshing");
    }
  });
  document.getElementById("close-dialog").addEventListener("click", () => {
    document.getElementById("session-dialog").close();
  });
  const detailRename = document.getElementById("detail-rename");
  if (detailRename) {
    detailRename.addEventListener("click", () => {
      if (state.activeSession) openSessionRename(state.activeSession);
    });
  }
  const renameDialog = document.getElementById("session-rename-dialog");
  if (renameDialog) {
    document.getElementById("session-rename-close").addEventListener("click", () => renameDialog.close());
    renameDialog.addEventListener("click", (event) => {
      if (event.target === event.currentTarget) renameDialog.close();
    });
    document.getElementById("session-rename-save").addEventListener("click", applySessionRename);
    document.getElementById("session-rename-input").addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        applySessionRename();
      }
    });
  }
  const groupDialog = document.getElementById("session-group-dialog");
  if (groupDialog) {
    document.getElementById("session-group-close").addEventListener("click", () => groupDialog.close());
    groupDialog.addEventListener("click", (event) => {
      if (event.target === event.currentTarget) groupDialog.close();
    });
    document.getElementById("session-group-apply").addEventListener("click", applySessionGroup);
    document.getElementById("session-group-new-create").addEventListener("click", createGroupAndAssign);
    document.getElementById("session-group-new-name").addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        createGroupAndAssign();
      }
    });
  }
  document.getElementById("session-dialog").addEventListener("click", (event) => {
    if (event.target === event.currentTarget) event.currentTarget.close();
  });
  document.getElementById("resume-button").addEventListener("click", async () => {
    const session = state.activeSession;
    if (!session) return;
    const button = document.getElementById("resume-button");
    button.disabled = true;
    try {
      const payload = await api("/api/resume", {
        method: "POST",
        body: JSON.stringify({ source: session.source, session_id: session.session_id }),
      });
      showToast(payload.message ? tb(payload.message) : t("toast.resume_sent"));
    } catch (error) {
      const raw = error.payload?.message;
      showToast(raw ? tb(raw) : t("toast.resume_failed"));
    } finally {
      button.disabled = session.resume_kind !== "cli" || session.source_missing || !session.workdir_exists || session.cli_available === false;
    }
  });
}

// ---- 设置页（阶段 2）：扫描间隔 + 索引维护 + 路径直达 ----

function fmtBytes(bytes) {
  if (!bytes || bytes <= 0) return "0 KB";
  if (bytes >= 1048576) return `${(bytes / 1048576).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

async function refreshMaintenance() {
  try {
    const result = await api("/api/maintenance");
    document.getElementById("maintenance-stats").textContent = t("settings.stats_line", {
      sessions: result.stats?.sessions ?? 0,
      threads: result.stats?.threads ?? 0,
      chat: result.stats?.chat_messages ?? 0,
      index: fmtBytes(result.index_bytes),
      uploads: fmtBytes(result.uploads_bytes),
    });
    document.getElementById("settings-datadir").textContent = result.data_dir || "";
  } catch (error) { /* 静默：统计失败不打断设置页 */ }
}

function renderTrustedDirs(dirs) {
  const list = document.getElementById("trusted-dirs-list");
  if (!list) return;
  list.replaceChildren();
  const items = Array.isArray(dirs) ? dirs : [];
  if (!items.length) {
    list.append(element("p", "project-section-hint trusted-empty", t("settings.trusted_empty")));
    return;
  }
  for (const dir of items) {
    const row = element("div", "trusted-dir-row");
    const code = element("code", "trusted-dir-path", dir);
    code.title = dir;
    const btn = element("button", "text-button trusted-revoke", t("settings.trusted_revoke"));
    btn.type = "button";
    btn.addEventListener("click", async () => {
      btn.disabled = true;
      try {
        const next = items.filter((d) => d !== dir);
        const saved = await api("/api/settings", { method: "PUT", body: JSON.stringify({ trusted_dirs: next }) });
        renderTrustedDirs(saved.trusted_dirs || []);
      } catch (error) {
        btn.disabled = false;
        showToast(t("settings.save_failed"));
      }
    });
    row.append(code, btn);
    list.append(row);
  }
}

async function openSettings() {
  document.getElementById("settings-dialog").showModal();
  await refreshMaintenance();
  const settings = await api("/api/settings").catch(() => ({}));
  document.getElementById("settings-interval").value = settings.scan_interval_secs || 300;
  renderTrustedDirs(settings.trusted_dirs);
  renderFontSettings();
}

// ---- 输入区建议：斜杠命令 + @文件/目录提及（P1-2）----
// 斜杠命令只来自 agent 自己广播的 available_commands_update（后端 /api/chat/commands）；
// agent 没广播过 → 不显示菜单，只给一行说明（诚实缺省，绝不编一份通用命令表）。
// @提及基于本机文件树（/api/fs/list），插入相对工作目录的路径文本。
// 两者都只是文本：随 prompt 原文下发，不新增附件语义、不改后端 prompt 组装。
const suggestState = {
  open: false,
  kind: null,        // "command" | "mention"
  items: [],
  index: 0,
  tokenStart: -1,
  tokenEnd: -1,
  commands: null,    // 当前线程的斜杠命令缓存
  commandsThread: null,
  timer: null,
};

function suggestHost() {
  return document.getElementById("chat-suggest");
}

function closeSuggest() {
  const host = suggestHost();
  if (host) {
    host.hidden = true;
    const list = document.getElementById("chat-suggest-list");
    if (list) list.replaceChildren();
    const note = document.getElementById("chat-suggest-note");
    if (note) { note.hidden = true; note.textContent = ""; }
  }
  suggestState.open = false;
  suggestState.items = [];
  suggestState.kind = null;
}

// 光标前的空白分隔词：只有整词以 "/" 或 "@" 开头才算触发
function suggestTokenBeforeCaret(input) {
  const caret = input.selectionStart ?? input.value.length;
  const before = input.value.slice(0, caret);
  const match = before.match(/[^\s]*$/);
  const token = match ? match[0] : "";
  return { token, start: caret - token.length, end: caret };
}

function setSuggestItems(kind, items, tokenStart, tokenEnd, note) {
  suggestState.kind = kind;
  suggestState.items = items;
  suggestState.index = 0;
  suggestState.tokenStart = tokenStart;
  suggestState.tokenEnd = tokenEnd;
  const host = suggestHost();
  if (!host) return;
  const list = document.getElementById("chat-suggest-list");
  const noteEl = document.getElementById("chat-suggest-note");
  if (list) {
    list.replaceChildren();
    items.forEach((item, index) => {
      const row = element("button", "chat-suggest-item");
      row.type = "button";
      row.setAttribute("role", "option");
      row.dataset.index = String(index);
      row.append(element("span", "chat-suggest-label", item.label));
      if (item.description) row.append(element("span", "chat-suggest-desc", item.description));
      row.addEventListener("mousedown", (event) => {
        // mousedown 先于 blur：点选不丢焦点
        event.preventDefault();
        applySuggest(item);
      });
      list.append(row);
    });
  }
  if (noteEl) {
    if (note) { noteEl.textContent = note; noteEl.hidden = false; }
    else { noteEl.textContent = ""; noteEl.hidden = true; }
  }
  host.hidden = false;
  suggestState.open = true;
  paintSuggestSelection();
}

function paintSuggestSelection() {
  const list = document.getElementById("chat-suggest-list");
  if (!list) return;
  [...list.children].forEach((row, index) => {
    row.classList.toggle("is-active", index === suggestState.index);
    if (index === suggestState.index) row.scrollIntoView({ block: "nearest" });
  });
}

function moveSuggest(delta) {
  if (!suggestState.items.length) return;
  const count = suggestState.items.length;
  suggestState.index = (suggestState.index + delta + count) % count;
  paintSuggestSelection();
}

function applySuggest(item) {
  const input = document.getElementById("chat-input");
  if (!input) return;
  const value = input.value;
  const start = Math.max(0, Math.min(suggestState.tokenStart, value.length));
  const end = Math.max(start, Math.min(suggestState.tokenEnd, value.length));
  const before = value.slice(0, start);
  const after = value.slice(end);
  input.value = before + item.value + after;
  const caret = before.length + item.value.length;
  input.setSelectionRange(caret, caret);
  input.focus();
  closeSuggest();
  saveComposerDraft();
}

// 当前线程的斜杠命令（agent 广播的才有；按线程缓存，切换线程失效）
async function suggestCommands(threadId) {
  if (suggestState.commandsThread === threadId && suggestState.commands) {
    return suggestState.commands;
  }
  let commands = [];
  try {
    const result = await api(`/api/chat/commands?thread_id=${encodeURIComponent(threadId)}`);
    commands = Array.isArray(result.commands) ? result.commands : [];
  } catch (error) {
    commands = [];
  }
  suggestState.commands = commands;
  suggestState.commandsThread = threadId;
  return commands;
}

// 相对工作目录的路径（@提及用；跨盘/越界时回退绝对路径）
function suggestRelativePath(base, path) {
  const root = String(base || "").replace(/\/+$/, "");
  if (!root) return path;
  if (path === root) return "";
  if (path.startsWith(root + "/")) return path.slice(root.length + 1);
  return path;
}

function suggestBaseDir() {
  const thread = chatState.activeThread;
  if (thread && thread.workdir) return thread.workdir;
  const input = document.getElementById("chat-workdir");
  return input ? input.value.trim() : "";
}

async function refreshSuggest() {
  const input = document.getElementById("chat-input");
  if (!input) return;
  const { token, start, end } = suggestTokenBeforeCaret(input);
  if (!token.startsWith("/") && !token.startsWith("@")) {
    closeSuggest();
    return;
  }
  if (token.startsWith("/")) {
    const threadId = chatState.activeThreadId;
    if (!threadId) { closeSuggest(); return; }
    const commands = await suggestCommands(threadId);
    if (!commands.length) {
      setSuggestItems("command", [], start, end, t("chat.slash_unsupported"));
      return;
    }
    const needle = token.slice(1).toLowerCase();
    const items = commands
      .filter((command) => command && command.name)
      .filter((command) => !needle || command.name.toLowerCase().startsWith(needle))
      .slice(0, 40)
      .map((command) => ({
        kind: "command",
        label: "/" + command.name,
        description: command.description || "",
        value: "/" + command.name + " ",
      }));
    setSuggestItems("command", items, start, end, items.length ? null : t("chat.slash_no_match"));
    return;
  }
  // @ 提及：路径含 "/" 时按该子目录再列一层
  const fragment = token.slice(1);
  const slash = fragment.lastIndexOf("/");
  const dirPart = slash >= 0 ? fragment.slice(0, slash) : "";
  const namePart = slash >= 0 ? fragment.slice(slash + 1) : fragment;
  const base = suggestBaseDir();
  const dir = dirPart ? `${base.replace(/\/+$/, "")}/${dirPart}` : base;
  let entries = [];
  try {
    const query = `?path=${encodeURIComponent(dir)}&files=1`;
    const result = await api(`/api/fs/list${query}`);
    entries = Array.isArray(result.entries) ? result.entries : [];
  } catch (error) {
    entries = [];
  }
  const needle = namePart.toLowerCase();
  const items = entries
    .filter((entry) => entry && entry.name)
    .filter((entry) => !needle || entry.name.toLowerCase().startsWith(needle))
    .slice(0, 40)
    .map((entry) => {
      const rel = suggestRelativePath(base, entry.path);
      return {
        kind: "mention",
        label: "@" + rel,
        description: entry.is_dir ? t("chat.mention_dir") : "",
        value: "@" + rel + (entry.is_dir ? "/" : " "),
      };
    });
  setSuggestItems("mention", items, start, end, items.length ? null : t("chat.mention_empty"));
}

// 输入时触发（防抖 150ms，避免每敲一个字都打一次接口）
function scheduleSuggest() {
  if (suggestState.timer) clearTimeout(suggestState.timer);
  suggestState.timer = setTimeout(() => {
    suggestState.timer = null;
    refreshSuggest().catch(() => closeSuggest());
  }, 150);
}

function bindSuggest() {
  const input = document.getElementById("chat-input");
  if (!input) return;
  input.addEventListener("input", () => {
    saveComposerDraft();
    scheduleSuggest();
  });
  input.addEventListener("click", () => { scheduleSuggest(); });
  input.addEventListener("blur", () => {
    // 失焦稍后再关：mousedown 选选用例要先跑完
    setTimeout(() => closeSuggest(), 120);
  });
  input.addEventListener("keydown", (event) => {
    if (!suggestState.open) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      moveSuggest(1);
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      moveSuggest(-1);
      return;
    }
    if ((event.key === "Enter" || event.key === "Tab") && suggestState.items.length) {
      event.preventDefault();
      applySuggest(suggestState.items[suggestState.index]);
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      closeSuggest();
    }
  });
}

// ---- 字体四路分离 + 字号档位（P1-4）----
// UI / 正文 / 代码 / 等宽 各自独立，全局字号五档。
// 属纯展示偏好 → 存前端 localStorage（与主题/语言同一取舍，见 settings.rs 头部约定），
// 不动 /api/settings 契约，Python 版零改动天然同构。
const FONT_KEY = "session-trail.fonts";
const FONT_STACKS = {
  system: 'system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif',
  sans: '"Noto Sans CJK SC", "PingFang SC", "Microsoft YaHei", sans-serif',
  serif: '"Noto Serif CJK SC", "Source Han Serif SC", "Songti SC", serif',
  mono: '"JetBrains Mono", "Cascadia Mono", "SFMono-Regular", monospace',
};
const FONT_SCALES = [
  { value: 0.9, key: "settings.font_scale_xs" },
  { value: 0.95, key: "settings.font_scale_sm" },
  { value: 1, key: "settings.font_scale_md" },
  { value: 1.1, key: "settings.font_scale_lg" },
  { value: 1.25, key: "settings.font_scale_xl" },
];
const DEFAULT_FONTS = { ui: "sans", code: "mono", scale: 1 };

function normalizeFontPrefs(parsed) {
  const p = parsed && typeof parsed === "object" ? parsed : {};
  const has = (v) => Object.prototype.hasOwnProperty.call(FONT_STACKS, v);
  const ui = has(p.ui) ? p.ui : (has(p.body) ? p.body : DEFAULT_FONTS.ui);
  const code = has(p.code) ? p.code : (has(p.mono) ? p.mono : DEFAULT_FONTS.code);
  const scale = Number(p.scale);
  return {
    ui,
    code,
    scale: FONT_SCALES.some((step) => step.value === scale) ? scale : DEFAULT_FONTS.scale,
  };
}

function loadFonts() {
  try {
    const raw = localStorage.getItem(FONT_KEY);
    if (!raw) return { ...DEFAULT_FONTS };
    return normalizeFontPrefs(JSON.parse(raw));
  } catch (error) {
    return { ...DEFAULT_FONTS };
  }
}

function applyFonts(fonts) {
  const f = normalizeFontPrefs(fonts);
  const root = document.documentElement;
  root.style.setProperty("--font-ui", FONT_STACKS[f.ui] || FONT_STACKS.sans);
  root.style.setProperty("--font-body", FONT_STACKS[f.ui] || FONT_STACKS.sans);
  root.style.setProperty("--font-code", FONT_STACKS[f.code] || FONT_STACKS.mono);
  root.style.setProperty("--font-mono", FONT_STACKS[f.code] || FONT_STACKS.mono);
  root.style.setProperty("--font-scale", String(f.scale));
}

function saveFonts(fonts) {
  try {
    localStorage.setItem(FONT_KEY, JSON.stringify(normalizeFontPrefs(fonts)));
  } catch (error) { /* 隐私模式：仅本次会话生效 */ }
}

const MOTION_KEY = "session-trail.motion-style";
function loadMotionStyle() {
  try { return localStorage.getItem(MOTION_KEY) === "vivid" ? "vivid" : "calm"; } catch (e) { return "calm"; }
}
function applyMotionStyle(style) {
  document.documentElement.dataset.motionStyle = style === "vivid" ? "vivid" : "calm";
}

// 无边框窗口自绘控件与拖拽：由本地后端直接驱动 Tauri 窗口句柄，不依赖外部页 Tauri IPC。
function setWindowMaximizedUi(maximized) {
  const btn = document.getElementById("win-maximize");
  if (!btn) return;
  const iconName = maximized ? "restore" : "maximize";
  btn.dataset.maximized = String(Boolean(maximized));
  const span = btn.querySelector(".icon");
  if (span) { span.dataset.icon = iconName; span.innerHTML = iconSvg(iconName); }
  const label = t(maximized ? "window.restore" : "window.maximize");
  btn.title = label;
  btn.setAttribute("aria-label", label);
}

async function postWindowControl(action) {
  try {
    const res = await api("/api/window/control", {
      method: "POST",
      body: JSON.stringify({ action }),
    });
    if (typeof res.maximized === "boolean") setWindowMaximizedUi(res.maximized);
  } catch (error) { /* 窗口正在隐藏/关闭时静默忽略 */ }
}

function initWindowControls() {
  const wrap = document.getElementById("window-controls");
  const topbar = document.querySelector(".topbar");
  if (!wrap || !topbar) return;
  setWindowMaximizedUi(false);
  document.getElementById("win-minimize").addEventListener("click", (ev) => {
    ev.stopPropagation(); postWindowControl("minimize");
  });
  document.getElementById("win-maximize").addEventListener("click", (ev) => {
    ev.stopPropagation(); postWindowControl("toggle_maximize");
  });
  document.getElementById("win-close").addEventListener("click", (ev) => {
    ev.stopPropagation(); postWindowControl("close");
  });
  const interactive = (target) => target?.closest?.("button, input, select, textarea, a, label, nav, .window-controls");
  topbar.addEventListener("mousedown", (ev) => {
    if (wrap.hidden || ev.button !== 0 || interactive(ev.target)) return;
    ev.preventDefault();
    postWindowControl("drag");
  });
  topbar.addEventListener("dblclick", (ev) => {
    if (wrap.hidden || interactive(ev.target)) return;
    postWindowControl("toggle_maximize");
  });
  let resizeTimer = null;
  window.addEventListener("resize", () => {
    if (wrap.hidden) return;
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      api("/api/window/state").then((s) => { if (typeof s.maximized === "boolean") setWindowMaximizedUi(s.maximized); }).catch(() => {});
    }, 300);
  });
  api("/api/window/state").then((s) => {
    const show = Boolean(s?.available) || window.__sessionTrailNativeDnd === true;
    wrap.hidden = !show;
    if (typeof s?.maximized === "boolean") setWindowMaximizedUi(s.maximized);
  }).catch(() => {
    if (window.__sessionTrailNativeDnd === true) wrap.hidden = false;
  });
}

function renderMotionSettings() {
  const current = loadMotionStyle();
  document.querySelectorAll("#settings-motion-style [data-motion]").forEach((btn) => {
    const on = btn.dataset.motion === current;
    btn.classList.toggle("is-active", on);
    btn.setAttribute("aria-checked", String(on));
  });
}

// 设置弹窗里的四路字族下拉 + 五档字号
function renderFontSettings() {
  const fonts = loadFonts();
  const routes = [
    ["settings-font-ui", "ui"],
    ["settings-font-code", "code"],
  ];
  for (const [id, route] of routes) {
    const select = document.getElementById(id);
    if (!select) continue;
    if (!select.options.length) {
      for (const key of Object.keys(FONT_STACKS)) {
        const option = element("option", "", t("settings.font_opt_" + key));
        option.value = key;
        select.append(option);
      }
    }
    select.value = fonts[route];
  }
  const scaleHost = document.getElementById("settings-font-scale");
  if (scaleHost) {
    scaleHost.replaceChildren();
    for (const step of FONT_SCALES) {
      const button = element("button", "font-scale-option", t(step.key));
      button.type = "button";
      button.dataset.scale = String(step.value);
      button.setAttribute("role", "radio");
      button.setAttribute("aria-checked", String(step.value === fonts.scale));
      button.classList.toggle("is-active", step.value === fonts.scale);
      button.addEventListener("click", () => {
        const next = loadFonts();
        next.scale = step.value;
        applyFonts(next);
        saveFonts(next);
        renderFontSettings();
      });
      scaleHost.append(button);
    }
  }
  renderMotionSettings();
}

function bindFontSettings() {
  const routes = [
    ["settings-font-ui", "ui"],
    ["settings-font-code", "code"],
  ];
  for (const [id, route] of routes) {
    const select = document.getElementById(id);
    if (!select) continue;
    select.addEventListener("change", () => {
      const next = loadFonts();
      next[route] = select.value;
      applyFonts(next);
      saveFonts(next);
    });
  }

  document.querySelectorAll("#settings-motion-style [data-motion]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const val = btn.dataset.motion === "vivid" ? "vivid" : "calm";
      try { localStorage.setItem(MOTION_KEY, val); } catch (e) { /* ignore */ }
      applyMotionStyle(val);
      renderMotionSettings();
    });
  });}


async function openPath(target) {
  try {
    const result = await api("/api/open-path", {
      method: "POST",
      body: JSON.stringify({ target }),
    });
    showToast(result.path || t("settings.open_ok"));
  } catch (error) {
    showToast(error.payload?.message ? tb(error.payload.message) : t("open.failed"));
  }
}

// ---- 主题（auto/light/dark 三态；首帧前的解析在 index.html 内联脚本里，键与逻辑保持一致）----
const THEME_KEY = "session-trail.theme";

function resolveDark(pref) {
  return pref === "dark" ||
    (pref === "auto" && window.matchMedia("(prefers-color-scheme: dark)").matches);
}

function applyTheme() {
  const pref = localStorage.getItem(THEME_KEY) || "auto";
  document.documentElement.dataset.theme = resolveDark(pref) ? "dark" : "light";
  const button = document.getElementById("theme-toggle");
  if (button) {
    const slot = button.querySelector("[data-icon]") || button;
    setIcon(slot, pref === "auto" ? "monitor" : pref === "dark" ? "moon" : "sun");
    button.title = t("theme." + pref);
    button.setAttribute("aria-label", button.title);
  }
}

function cycleTheme() {
  const order = ["auto", "light", "dark"];
  const next = order[(order.indexOf(localStorage.getItem(THEME_KEY) || "auto") + 1) % order.length];
  try { localStorage.setItem(THEME_KEY, next); } catch (error) { /* 隐私模式 */ }
  applyTheme();
  showToast(t("theme." + next));
}

async function initialize() {
  // 字体与字号（P1-4）：尽早套用，避免首帧用默认字族闪一下
  applyFonts(loadFonts());
  initPaneResize();
  const params = new URLSearchParams(window.location.search);
  const urlKey = params.get("key");
  if (urlKey) sessionStorage.setItem("session-trail-key", urlKey);
  apiKey = sessionStorage.getItem("session-trail-key") || "";
  if (!apiKey) {
    document.getElementById("loading").hidden = true;
    document.getElementById("refresh-button").disabled = true;
    showError(t("error.no_key"));
    return;
  }
  if (urlKey) history.replaceState({}, "", window.location.pathname);
  hydrateIcons();
  bindCodeActions();
  bindPathLinks();
  bindControls();
  // 设置页（阶段 2）
  document.getElementById("settings-button").addEventListener("click", openSettings);
  document.getElementById("open-skills-from-settings")?.addEventListener("click", () => {
    document.getElementById("settings-dialog").close();
    switchView("skills");
  });
  const backBtn = document.getElementById("skills-back-button");
  if (backBtn) {
    backBtn.replaceChildren(iconNode("arrow-left"), element("span", "", t("skill_back")));
    backBtn.addEventListener("click", () => switchView(chatState.lastMainView || "chat"));
  }
  document.querySelectorAll("[data-att-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      chatState.attentionFilter = btn.dataset.attFilter || "all";
      document.querySelectorAll("[data-att-filter]").forEach((b) => b.classList.toggle("is-on", b === btn));
      renderAttentionLists();
    });
  });
  bindFontSettings();
  // P1-1 右侧 dock：状态持久化 + 开关绑定
  loadDockState();
  const dockToggle = document.getElementById("chat-dock-toggle");
  if (dockToggle) dockToggle.addEventListener("click", toggleDock);
  renderDock();
  document.getElementById("settings-close").addEventListener("click", () => {
    document.getElementById("settings-dialog").close();
  });
  document.getElementById("settings-save").addEventListener("click", async () => {
    const seconds = Number(document.getElementById("settings-interval").value) || 300;
    try {
      await api("/api/settings", { method: "PUT", body: JSON.stringify({ scan_interval_secs: seconds }) });
      showToast(t("settings.saved"));
    } catch (error) {
      showToast(error.payload?.message ? tb(error.payload.message) : t("settings.save_failed"));
    }
  });
  document.getElementById("maintenance-backup").addEventListener("click", async (event) => {
    event.target.disabled = true;
    try {
      const result = await api("/api/maintenance/backup", { method: "POST" });
      showToast(t("settings.backed_up", { path: result.path || "" }));
      await refreshMaintenance();
    } catch (error) {
      showToast(t("open.failed"));
    }
    event.target.disabled = false;
  });
  document.getElementById("maintenance-vacuum").addEventListener("click", async (event) => {
    event.target.disabled = true;
    try {
      await api("/api/maintenance/vacuum", { method: "POST" });
      showToast(t("settings.vacuumed"));
      await refreshMaintenance();
    } catch (error) {
      showToast(t("open.failed"));
    }
    event.target.disabled = false;
  });
  for (const target of ["data", "uploads", "backups"]) {
    document.getElementById(`open-${target}`).addEventListener("click", () => openPath(target));
  }
  bindTabListKeyboard(document.getElementById("project-workspace"));
  bindTabListKeyboard(document.getElementById("chat-dock"));
  bindTabListKeyboard(document.getElementById("view-tabs"));
  document.getElementById("mobile-sidebar-toggle")?.addEventListener("click", () => {
    setSidebarDrawerOpen(!document.querySelector(".chat-sidebar")?.classList.contains("is-drawer-open"));
  });
  document.getElementById("chat-drawer-backdrop")?.addEventListener("click", () => setSidebarDrawerOpen(false));
  // 主题：三态循环 + 跟随系统变化
  document.getElementById("theme-toggle").addEventListener("click", cycleTheme);
  applyTheme();
  applyMotionStyle(loadMotionStyle());
  initWindowControls();
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible" && chatState.activeThreadId && chatState.mode === "thread" && document.body.dataset.view === "chat") {
      markThreadRead(chatState.activeThreadId);
    }
  });
  window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
    if ((localStorage.getItem(THEME_KEY) || "auto") === "auto") applyTheme();
  });
  await loadStatus();
  // 工作台能力开关：内容索引/聊天被禁用时收起对应入口。
  const chatTab = document.querySelector('.view-tab[data-view="chat"]');
  if (chatTab) chatTab.hidden = !state.workbench.chat_enabled;
  const searchInput = document.getElementById("global-search");
  if (!state.workbench.content_enabled) {
    searchInput.disabled = true;
    searchInput.placeholder = t("search.disabled_placeholder");
  }
  await Promise.all([loadFilterOptions(), loadTimeline()]);
  // 默认打开对话（AionUI 式工作台主视图）；记住用户上次的选择。
  let initialView = "chat";
  try { initialView = window.localStorage.getItem("session-trail.view") || "chat"; } catch (error) { /* 隐私模式 */ }
  if (initialView === "chat" && !state.workbench.chat_enabled) initialView = "timeline";
  switchView(initialView);
  refreshAttentionSummary().catch(() => {});
  window.setInterval(() => {
    if (!document.hidden) {
      Promise.all([loadStatus(), loadTimeline({ quiet: true })]).catch(() => {});
    }
  }, 30_000);
}

if (typeof document !== "undefined") {
  document.addEventListener("DOMContentLoaded", () => {
    initialize().catch(() => {
      document.getElementById("loading").hidden = true;
      showError(t("error.init_failed"));
    });
  });
}
