# AGENTS.md

<!-- session-trail:project-memory begin -->
## 项目记忆（session-trail 维护）

以下文件是本项目的权威记忆，任务开始时请先阅读，状态变化时同步更新：

- 项目状态：`.session-trail/PROJECT.md`
- 已有决定：`.session-trail/DECISIONS.md`
- 任务清单：`.session-trail/TASKS.md`
- 各 Agent 在本项目的记忆与历史位置索引：`.session-trail/agent-index.md`（换了 agent 也要先看：它只知道自己那点原生记忆）
<!-- session-trail:project-memory end -->






<!-- user-conventions begin -->
## 工程约定（人工维护）

- **临时文件隔离**：多 agent / 多 worktree 并发时，临时文件与测试目录一律使用 `mktemp -d` 或标准库临时目录接口（跟随 `$TMPDIR`），禁止在 `/tmp` 下使用写死的固定路径名，尤其禁止在 `/tmp` 根目录创建 `.git`。
- **共享机器跑 Rust 测试**：推荐放进私有 `/tmp` 命名空间，避免其他会话沙箱在宿主机 `/tmp` 的挂载目标目录互相干扰：
  `unshare -rm sh -c 'mount -t tmpfs tmpfs /tmp && cd desktop/src-tauri && cargo test'`
<!-- user-conventions end -->



