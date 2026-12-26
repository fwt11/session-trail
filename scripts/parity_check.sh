#!/bin/sh
# Python 版与 Rust 桌面版的扫描结果对照（parity 校验）。
#
# 用法：scripts/parity_check.sh [rust-bin]
#   rust-bin 默认 desktop/src-tauri/target/debug/session-trail-desktop
#
# 同一合成 HOME fixture 上分别跑两版的扫描，比较会话核心字段
# （source/session_id/workdir/title/created_at/updated_at）。

set -e

REPO_ROOT=$(cd "$(dirname "$0")/.." && pwd)
RUST_BIN=${1:-"$REPO_ROOT/desktop/src-tauri/target/debug/session-trail-desktop"}
PY=${SESSION_TRAIL_PYTHON:-python3}

FIXTURE=$(mktemp -d /tmp/st-parity-home-XXXX)
PY_DATA=$(mktemp -d /tmp/st-parity-pydata-XXXX)
RS_DATA=$(mktemp -d /tmp/st-parity-rsdata-XXXX)
trap 'rm -rf "$FIXTURE" "$PY_DATA" "$RS_DATA"' EXIT

# ---- 合成 fixture：kimi-code（会话元数据 + 正文 + ACP/墓碑/陈旧行）与 claude-code ----
mkdir -p "$FIXTURE/.kimi-code/sessions/wm_1/agents/main"
mkdir -p "$FIXTURE/.kimi-code/sessions/wm_acp/agents/main"
mkdir -p "$FIXTURE/.claude/projects/-tmp-parity"

cat > "$FIXTURE/.kimi-code/session_index.jsonl" <<'EOF'
{"sessionId":"wm_1","sessionDir":"sessions/wm_1","workDir":"/home/u/parity"}
{"sessionId":"wm_acp","sessionDir":"sessions/wm_acp","workDir":"/home/u/parity"}
{"sessionId":"wm_gone","sessionDir":"sessions/wm_gone","workDir":"/home/u/parity"}
{"sessionId":"wm_gone","deleted":true}
{"sessionId":"wm_stale","sessionDir":"sessions/wm_stale_missing","workDir":"/home/u/parity"}
EOF
cat > "$FIXTURE/.kimi-code/sessions/wm_1/state.json" <<'EOF'
{"id":"wm_1","cwd":"/home/u/parity","title":"对聚会话","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T01:00:00Z","archived":false}
EOF
cat > "$FIXTURE/.kimi-code/sessions/wm_acp/state.json" <<'EOF'
{"id":"wm_acp","cwd":"/home/u/parity","title":"ACP会话","createdAt":"2026-01-03T00:00:00Z","updatedAt":"2026-01-03T01:00:00Z","archived":false,"clientKind":"acp","visibility":["acp"]}
EOF
cat > "$FIXTURE/.kimi-code/sessions/wm_1/agents/main/wire.jsonl" <<'EOF'
{"type":"context.append_message","time":1767225600,"message":{"role":"user","origin":{"kind":"user"},"content":[{"type":"text","text":"对照第一问"}]}}
{"type":"context.append_message","time":1767225601,"message":{"role":"assistant","content":[{"type":"text","text":"对照第一答"}]}}
EOF

cat > "$FIXTURE/.claude/projects/-tmp-parity/abc.jsonl" <<'EOF'
{"type":"user","sessionId":"abc","cwd":"/home/u/parity","timestamp":"2026-01-02T00:00:00Z","message":{"content":"claude 对照问"}}
{"type":"assistant","sessionId":"abc","timestamp":"2026-01-02T00:05:00Z","message":{"content":[{"type":"text","text":"claude 对照答"}]}}
EOF

# ---- mimo-code 合成库（mimocode.db：session/message/part 三表）----
mkdir -p "$FIXTURE/.local/share/mimocode"
MIMO_DB="$FIXTURE/.local/share/mimocode/mimocode.db"
"$PY" - "$MIMO_DB" <<'PYEOF_DB'
import sqlite3, sys

connection = sqlite3.connect(sys.argv[1])
connection.executescript(
    """
    CREATE TABLE session (id TEXT, directory TEXT, title TEXT, time_created INTEGER,
        time_updated INTEGER, summary_additions INTEGER, summary_deletions INTEGER,
        summary_files INTEGER, time_archived INTEGER, parent_id TEXT);
    CREATE TABLE message (id TEXT, session_id TEXT, time_created INTEGER, data TEXT);
    CREATE TABLE part (message_id TEXT, session_id TEXT, time_created INTEGER, data TEXT);
    INSERT INTO session VALUES ('mm1', '/home/u/parity', 'MiMo 对照会话', 1767225600000,
        1767229200000, 4, 1, 2, NULL, NULL);
    INSERT INTO session VALUES ('mm2', '/home/u/parity', 'MiMo 子代理会话', 1767225600000,
        1767229300000, NULL, NULL, NULL, NULL, 'mm1');
    INSERT INTO session VALUES ('mm3', '/home/u/parity', 'Untitled', 1767225600000,
        1767229400000, NULL, NULL, NULL, NULL, NULL);
    INSERT INTO message VALUES ('m1', 'mm1', 1767225600000, '{"role":"user"}');
    INSERT INTO part VALUES ('m1', 'mm1', 1767225600000, '{"type":"text","text":"mimo 对照问"}');
    INSERT INTO message VALUES ('m2', 'mm1', 1767225601000, '{"role":"assistant"}');
    INSERT INTO part VALUES ('m2', 'mm1', 1767225601000, '{"type":"text","synthetic":true,"text":"注入"}');
    INSERT INTO part VALUES ('m2', 'mm1', 1767225602000, '{"type":"text","text":"mimo 对照答"}');
    """
)
connection.commit()
connection.close()
PYEOF_DB
# 两版都走同一个库（绝对路径覆盖），避免受本机 XDG_DATA_HOME 影响
export MIMOCODE_DB="$MIMO_DB"

# ---- Python 版扫描 + 无头 serve 导出（API 与 Rust 同形，limit 一致）----
cd "$REPO_ROOT"
rm -f /tmp/st-parity-pyserve.log /tmp/st-parity-rs.log
PYTHONPATH=src "$PY" -m session_trail --home "$FIXTURE" --data-dir "$PY_DATA" scan >/dev/null
PYTHONPATH=src "$PY" -m session_trail --home "$FIXTURE" --data-dir "$PY_DATA" serve --no-browser --no-watch --port 17995 \
  > /tmp/st-parity-pyserve.log 2>&1 &
PY_SERVE=$!
i=0
while [ "$i" -lt 30 ]; do
  grep -q "key=" /tmp/st-parity-pyserve.log 2>/dev/null && break
  i=$((i + 1))
  sleep 1
done
PY_URL=$(grep -o "http://127.0.0.1:[0-9]*/?key=.*" /tmp/st-parity-pyserve.log | head -1)
PY_KEY=${PY_URL##*key=}
curl -sf -H "X-Session-Trail-Key: $PY_KEY" "http://127.0.0.1:17995/api/sessions?limit=1000" \
  | "$PY" -c '
import json, sys
data = json.load(sys.stdin)
rows = sorted(data["sessions"], key=lambda item: (item["source"], item["session_id"]))
for row in rows:
    keep = {key: row[key] for key in ("source", "session_id", "workdir", "title", "created_at", "updated_at")}
    print(json.dumps(keep, ensure_ascii=False, sort_keys=True))
' > /tmp/st-parity-py.txt
kill "$PY_SERVE" 2>/dev/null || true

# ---- Rust 版无头 serve + 导出 ----
"$RUST_BIN" serve --port 17999 --home "$FIXTURE" --data-dir "$RS_DATA" --no-watch --no-content-index \
  > /tmp/st-parity-rs.log 2>&1 &
RS_PID=$!
i=0
while [ "$i" -lt 30 ]; do
  grep -q "key=" /tmp/st-parity-rs.log 2>/dev/null && break
  i=$((i + 1))
  sleep 1
done
URL=$(grep -o "http://127.0.0.1:[0-9]*/?key=.*" /tmp/st-parity-rs.log | head -1)
KEY=${URL##*key=}
curl -sf -H "X-Session-Trail-Key: $KEY" "http://127.0.0.1:17999/api/sessions?limit=1000" \
  | "$PY" -c '
import json, sys
data = json.load(sys.stdin)
rows = sorted(data["sessions"], key=lambda item: (item["source"], item["session_id"]))
for row in rows:
    keep = {key: row[key] for key in ("source", "session_id", "workdir", "title", "created_at", "updated_at")}
    print(json.dumps(keep, ensure_ascii=False, sort_keys=True))
' > /tmp/st-parity-rs.txt
kill "$RS_PID" 2>/dev/null || true

# ---- 对照 ----
if diff -u /tmp/st-parity-py.txt /tmp/st-parity-rs.txt; then
  echo "PARITY OK: $(wc -l < /tmp/st-parity-py.txt) sessions identical"
else
  echo "PARITY MISMATCH" >&2
  exit 1
fi
