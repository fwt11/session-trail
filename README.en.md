# Agent Trail (Agent 足迹)

[中文](README.md) | English

## Install (desktop, current primary line)

Requires Linux x86_64; a Windows NSIS installer ships with each release (real-machine verification ongoing); macOS is not planned.

### deb package (Debian / Ubuntu / Deepin, etc.)

Download `session-trail-desktop_<version>_amd64.deb` from
[GitHub Releases](https://github.com/fwt11/session-trail/releases) (published per `desktop-v*` tag), then:

```bash
sudo dpkg -i session-trail-desktop_*_amd64.deb
```

Launch "Agent 足迹" from the app menu, or run `session-trail-desktop` directly.
The in-app update check only notifies and never auto-installs: when the header badge shows a new
version, download and install the new deb the same way.

### Build from source

```bash
git clone https://github.com/fwt11/session-trail.git
cd session-trail/desktop/src-tauri
sh package.sh                                  # release build + deb packaging
sudo dpkg -i target-v2/session-trail-desktop_*_amd64.deb
```

Build dependencies: Rust stable and the WebKitGTK dev libraries (see `.github/workflows/ci.yml`).

> **The project has a single delivery line: the Rust + Tauri v2 desktop app**: see
> [`desktop/`](desktop/src-tauri/). Linux install: `cd desktop/src-tauri && sh package.sh && sudo dpkg -i target-v2/session-trail-desktop_*.deb`.
> One binary, no runtime dependencies (no Python, no Node service).
>
> **The Python version is fully retired (2026-12-27)**: the PyPI package and the PyApp launcher
> stopped shipping long ago; the Python implementation, its packaging metadata and the parity
> script that depended on it are now removed from the repository. The frontend moved out of the
> Python package into `desktop/src-tauri/ui/` (the single source of truth, living with Rust).
> The old implementation is still reachable through git history.


A local agent workbench: on one side a cross-agent session timeline — it discovers the sessions your agents already saved on this machine and lines them up on one dated view; on the other side in-app chat that streams conversations with your installed agent CLIs, with every byte staying on this machine. Answers the "I did something yesterday… with which tool, in which directory?" problem.

![Timeline screenshot](docs/screenshot.png)

## Features

- **Automatic discovery**: read-only scanning of the sessions each agent already stores locally (JSONL / JSON / SQLite); nothing about your existing habits changes
- **One timeline**: grouped by local date, newest first; filter by today/yesterday/last 7 days, agent, project directory, and title/directory text
- **Session message viewer**: read the actual messages of a session in the detail dialog (with Markdown rendering), lazily parsed and stored locally only
- **Full-text search**: a local FTS5 index over message bodies, searchable from the header box with highlighted snippets that jump to the session (falls back to LIKE when FTS5 is unavailable)
- **In-app chat**: start threads and talk to Kimi Code (`kimi -p`, verified on a real machine), Claude Code (`claude -p`), Codex (`codex exec`), OpenCode (`opencode run`) or MiMo Code (`mimo acp`, verified on a real machine) with streaming replies; thread history persists, resumes across turns, and can be stopped at any time
- **Chat attachments**: send images and files with a message — zero-copy on the same machine (server-side file browser selects the file, only the path is passed and the agent reads the original), drag/paste/upload auto-saves under `chat_uploads/`; transported via ACP `resource_link`
- **Live updates**: on Linux, inotify watches the source files and reflects new sessions within seconds (falls back to interval polling automatically)
- **Work segments**: sessions from the same tool, same directory, within 45 minutes fold into one segment — expandable down to every original session
- **Resume original session**: for tools whose resume path is verified, opens a new terminal in the original working directory
- **Privacy first**: message bodies are indexed locally only (disable everything with `--no-content-index`) and never leave the machine; the HTTP console binds to 127.0.0.1 with a per-start high-entropy access token
- **Honest degradation**: no native title → "Unnamed session"; unverified resume paths → no resume button; missing CLI → plainly reported. It never fakes capabilities
- **Updates**: daily silent check against GitHub Releases (`desktop-v*` version metadata only, opt-out via `SESSION_TRAIL_NO_UPDATE_CHECK`), surfaced as a header badge; notify-only, upgrading = installing the new deb
- **i18n**: the console UI and tray menu ship in Simplified Chinese and English; the console follows your browser language (`?lang=en` / `?lang=zh-CN` to override), the tray follows `LANG` (`SESSION_TRAIL_LANG` overrides)

## Platform support

| Capability | Linux | Windows | macOS |
| --- | --- | --- | --- |
| scan / list / serve web console | ✅ | ✅ | ✅ |
| Live change watching | inotify (seconds) | polling ≈5s | polling ≈5s |
| System tray + embedded window | ✅ (native SNI + WebKit2GTK) | planned | planned |
| Resume original session (verified tools) | ✅ | depends on each agent's CLI availability | same |

Data paths: Windows/macOS locations for the open-source CLIs are confirmed from their sources/docs — Codex (`dirs::home_dir()/.codex`, same layout everywhere), Claude Code (`%USERPROFILE%/.claude`), OpenCode (Windows = `%LOCALAPPDATA%/opencode`, macOS same as Linux), Pi (`~/.pi/agent` everywhere); the adapters also honor their official override vars (`CODEX_HOME` / `CLAUDE_CONFIG_DIR` / `OPENCODE_DATA`); MiMo Code honors `MIMOCODE_HOME` / `MIMOCODE_DB` and the XDG directory convention (`~/.local/share/mimocode` by default). Closed-source tools were verified on a real Windows machine via snapshot diffing: Kimi Code, ZCode and MiniMax Code use the exact same layout as Linux (adapters work as-is); DeepSeek on Windows is a desktop product where only the `.dsh/storages` subset applies; CodeBuddy CN stores sessions under `%LOCALAPPDATA%/CodeBuddyExtension/Data` and is not supported yet.

## Supported agents

| Agent | Timeline | Messages | In-app chat | Resume | Notes |
| --- | :-: | :-: | :-: | :-: | --- |
| Kimi Code | ✅ | ✅ | ✅ | ✅ | chat `kimi -p --output-format stream-json` (verified on a real machine, `--session` resume supported) |
| ZCode | ✅ | ✅ | ✅ | ➖ | **ACP main path** via the community zcode-acp-server driving the official headless `zcode app-server --stdio` (zcode.cjs auto-discovered; verified on a real machine — streaming, session resume, approvals inherit the official harness); bodies read from the CLI db |
| MiniMax Code | ✅ | ✅ | ➖ | ✅ | bodies read from `local_runtime_message_rows` (msg_type=1 display messages); resume `mcode --session <id>` verified |
| MiMo Code (Xiaomi mimocode) | ✅ | ✅ | ✅ | ✅ | **ACP main path** (`mimo acp`, probed on a real machine 0.1.18 — loadSession, session/new with model configOptions, session/load resume, session/prompt round trip); one-shot `mimo run --format json` fallback; bodies read from the `mimocode.db` message/part tables; resume `mimo --session <id>` |
| CodeBuddy | ✅ | ✅ | ➖ | ✅ | bodies read from project JSONL; `ai-title` records serve as native titles; resume `codebuddy --resume <id>` verified |
| OpenCode | ✅ | ✅ | ✅ | ✅ | chat `opencode run`; resume `opencode --session <id>`, verified |
| Codex | ✅ | ✅ | ✅ | ➖ | chat `codex exec`; resume needs an interactive directory-trust decision |
| Claude Code | ⚠️ | ✅ | ✅ | ➖ | metadata/messages are experimental parsing; chat `claude -p` (prompt via stdin) |
| Pi | ✅ | ✅ | ➖ | ➖ | bodies read from session JSONL; resume unverified |
| DeepSeek Harness | ✅ | ➖ | ➖ | ➖ | bodies are zstd-compressed and not parsed under the zero-dependency rule; resume unverified |

## Usage

The desktop app is a single binary, `session-trail-desktop`: run it for the GUI (window + system
tray), or use the subcommands from a terminal:

```bash
session-trail-desktop             # start the desktop app (window + tray)
session-trail-desktop scan        # scan once, print per-source status and record counts
session-trail-desktop list        # print all session metadata as JSON Lines
session-trail-desktop serve       # headless: serve locally without a window (entry URL on stdout)
session-trail-desktop update      # check GitHub Releases for a new version (--check to only check)
session-trail-desktop version     # print the current and latest version info
```

Common `serve` options:

```bash
session-trail-desktop serve --port 8731        # fixed port (0 = random by default)
session-trail-desktop serve --no-watch         # disable inotify, poll on an interval
session-trail-desktop serve --no-content-index # disable body indexing (privacy-first: search & message views off, chat still works)
session-trail-desktop serve --no-memory        # disable the project-memory trio
```

The console URL carries a one-time high-entropy token (`http://127.0.0.1:8731/?key=…`); the token lives in the browser's sessionStorage and every API call is checked. The refresh button triggers a scan immediately.

### Workbench: messages / search / chat

- **Messages & search**: supported sources are indexed in the background after each scan; the header search box full-texts message bodies, and clicking a hit opens the session with its messages. The index lives only in `~/.session-trail/index.sqlite`, capped at 2000 messages per session and 20 KB per message.
- **Chat**: switch to the "Chat" view → pick an agent and working directory → new chat. Threads are auto-titled from the first message, agent replies stream in with Markdown rendering, and each finished turn is persisted. For CLIs that support it (claude/codex/opencode) the session reference is remembered so a thread can continue across turns. "Stop" terminates the whole process group (agent-spawned tool processes included).
- Chat needs no server: all traffic stays on loopback behind the token, and agent subprocesses run inside the working directory you choose.

## Desktop tray

The desktop app ships with its own system tray, speaking the native StatusNotifierItem /
DBusMenu protocol (no third-party tray dependency). The tray menu offers: open console, refresh
now, launch at login, check for updates, about, and quit. Closing the window only hides it — quit
lives in the tray menu.

Deepin 23's dde-session-dae does not render native SNI, so the app ships a hand-written SNI
fallback (see the comments in `desktop/src-tauri/src/tray_sni.rs`). The tray icon and the app's
notifications both use the id `session-trail-desktop`: the notification service resolves the
desktop entry by `app_name`, and a wrong value gets the notification attributed to another
application (e.g. uTools) — a regression test pins this.

The embedded WebView defaults to software compositing (`WEBKIT_DISABLE_DMABUF_RENDERER` /
`WEBKIT_DISABLE_COMPOSITING_MODE`, overridable via env), avoiding blank windows on sessions without
DRM access. On headless machines (SSH/servers), use `session-trail-desktop serve` — no tray
needed.

## How it works

```
Agent session data               this tool                       presentation
──────────────────      ─────────────────────────      ─────────────────
JSONL / JSON / SQLite  ─▶  9 read-only adapters  ─▶  metadata index  ─▶  local web console
  ~/.kimi-code/…           normalized model         (SQLite)        127.0.0.1 + token
  ~/.zcode/…               fingerprinted deltas                     filters / details / resume
  ~/.codex/…               inotify-triggered rescans                message views / full-text search
                                                                     in-app chat (SSE streaming)
claude / codex / opencode ─▶  ChatManager (argv whitelist) ─▶  subprocess stdout events ─▶  persisted threads
```

- **Adapter contract**: one adapter per agent implementing discover / scan / status / resume_plan, plus optional read_messages (bodies) and chat_support (headless chat); incompatible formats are reported, never guessed
- **Incremental scans**: a fingerprint over source paths, sizes, mtimes and adapter version; unchanged sources skip in milliseconds
- **Live watching**: `watcher.rs` calls libc inotify directly (staying dependency-free); directory-level watches cover atomic renames and WAL sidecars; debounce + minimum spacing merge write bursts
- **Resume safety**: resume commands come from an adapter whitelist and run as argument arrays — never through a shell; the API only accepts session identifiers and regenerates the plan server-side
- **Chat safety**: chat subprocesses launch from a double whitelist (backend registry + shutil.which) with argv arrays; the prompt goes through stdin or a single argv element; POSIX runs them in their own process group and cancels kill the whole group; concurrency and wall-clock timeouts are capped
- **Source data is read-only**: SQLite sources open with `mode=ro`; deleted source records keep their last metadata, flagged missing with resume disabled

## Privacy & security

- Never reads credentials, auth, token, or key files of any agent
- Message bodies are indexed and shown locally only, never uploaded; `--no-content-index` turns body features off entirely
- HTTP binds to the loopback interface only; refresh, resume and chat are POST with Origin checks (and the token), so foreign web pages cannot drive the local service
- The web console loads no third-party scripts, fonts or analytics

## Known limitations

- Message viewing covers Kimi Code, ZCode, MiniMax Code, MiMo Code, CodeBuddy, OpenCode, Codex, Claude Code and Pi; DeepSeek Harness bodies are zstd-compressed and not parsed under the zero-dependency rule
- In-app chat requires the CLI in PATH (kimi / claude / codex / opencode); ZCode, CodeBuddy and MiniMax have no verifiable headless mode yet and fall back to terminal resume
- Some sessions appear as "Unnamed session", identified by directory and time
- Adapters target current on-disk formats; tool upgrades may require adapter updates
- "Back to the work site" means the original agent session and directory — unsaved files or desktop layout are not restored

## Development docs

- [Design document](docs/design.md) (Chinese)
- [Implementation plan](docs/implementation-plan.md) (Chinese)

## License

[MIT](LICENSE)
