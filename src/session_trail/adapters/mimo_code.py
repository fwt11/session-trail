"""MiMo Code（小米 mimocode）适配器。

数据布局（真机 mimocode 0.1.18 探测，2026-12-26）：
- 数据根：`MIMOCODE_HOME`（绝对路径）→ `<home>/data`；否则 XDG data home →
  `~/.local/share/mimocode`（Windows：`%LOCALAPPDATA%/mimocode`）。
  这与 mimocode 自身 `Path.data` 的解析一致（探针见 mimo `debug paths`）。
- 库：`<data>/mimocode.db`（SQLite，drizzle 迁移）；`MIMOCODE_DB` 可覆盖
  （绝对路径直接用，相对路径相对 `<data>`）。
- 表：`session`（会话元数据：directory/title/时间戳/增删行数/parent_id）、
  `message`（role 与正文在 `data` JSON 里）、`part`（正文分片，`data` JSON）。
- `parent_id` 非空的是 agent 内部子代理跑出来的子会话（checkpoint-writer
  等），不是用户对话，不进列表。

正文只取 `type=text` 且非 synthetic 的部件：synthetic 是 CLI 注入的
system-reminder（技能目录/记忆路径/MCP 提示），属于系统噪声。
"""

from __future__ import annotations

import json
import os
import sqlite3
import sys
from contextlib import closing
from datetime import datetime
from pathlib import Path
from typing import Any

from ..models import (
    ActivitySession,
    AdapterStatus,
    ChatSupport,
    ConversationContent,
    ConversationMessage,
    ResumePlan,
    ScanResult,
)
from .base import BaseAdapter
from .jsonl_utils import fingerprint_paths, to_utc_iso
from .sqlite_utils import connect_readonly


class MimoCodeAdapter(BaseAdapter):
    source = "mimo-code"
    adapter_version = 1

    @property
    def root(self) -> Path:
        """数据根（<data>），与 mimocode 自身 Path.data 解析一致。"""
        override = os.environ.get("MIMOCODE_HOME")
        if override:
            home = Path(override)
            # mimocode 要求 MIMOCODE_HOME 为绝对路径；非法值退回默认解析。
            if home.is_absolute():
                return home / "data"
        data_home = os.environ.get("XDG_DATA_HOME")
        if data_home:
            return Path(data_home) / "mimocode"
        if sys.platform == "win32":
            base = os.environ.get("LOCALAPPDATA") or self.home / "AppData" / "Local"
            return Path(base) / "mimocode"
        return self.home / ".local" / "share" / "mimocode"

    @property
    def database_path(self) -> Path:
        override = os.environ.get("MIMOCODE_DB")
        if override:
            candidate = Path(override)
            return candidate if candidate.is_absolute() else self.root / candidate
        return self.root / "mimocode.db"

    @property
    def config_root(self) -> Path:
        """配置根（<config>）：用户技能目录 ~/.config/mimocode/skills。"""
        override = os.environ.get("MIMOCODE_HOME")
        if override:
            home = Path(override)
            if home.is_absolute():
                return home / "config"
        config_home = os.environ.get("XDG_CONFIG_HOME")
        if config_home:
            return Path(config_home) / "mimocode"
        if sys.platform == "win32":
            base = os.environ.get("APPDATA") or self.home / "AppData" / "Roaming"
            return Path(base) / "mimocode"
        return self.home / ".config" / "mimocode"

    def watch_roots(self) -> list[tuple[Path, bool]]:
        return [(self.database_path.parent, False)]

    def discover(self) -> AdapterStatus:
        available = self.database_path.is_file()
        return AdapterStatus(source=self.source, kind="ok" if available else "unavailable")

    def scan(self, previous_fingerprint: str | None, now: datetime) -> ScanResult:
        discovery = self.discover()
        if discovery.kind == "unavailable":
            return ScanResult(discovery, None, [], True)
        database_paths = [self.database_path, Path(f"{self.database_path}-wal")]
        fingerprint = fingerprint_paths(
            [path for path in database_paths if path.is_file()], self.adapter_version
        )
        if fingerprint == previous_fingerprint:
            return ScanResult(
                AdapterStatus(source=self.source, kind="ok"), fingerprint, [], False
            )
        try:
            with closing(connect_readonly(self.database_path)) as connection:
                rows = connection.execute(
                    "SELECT id, directory, title, time_created, time_updated, "
                    "summary_additions, summary_deletions, summary_files, time_archived, "
                    "parent_id FROM session"
                ).fetchall()
                # 消息数为 0 的会话不是一次对话（ACP 预建会在库里留下空会话行）→ 不入列表。
                message_counts = dict(
                    connection.execute(
                        "SELECT session_id, COUNT(*) FROM message GROUP BY session_id"
                    ).fetchall()
                )
        except sqlite3.Error as error:
            return ScanResult(self._error_status(error), None, [], True)
        sessions: list[ActivitySession] = []
        error_count = 0
        for row in rows:
            # 子代理会话（parent_id 非空）不是用户对话，跳过。
            if row[9] is not None:
                continue
            # 空会话（没有任何消息）不是一次对话，跳过。
            if not message_counts.get(str(row[0]), 0):
                continue
            try:
                sessions.append(
                    self._record(
                        str(row[0]),
                        {
                            "workdir": row[1],
                            "title": row[2],
                            "created_at": row[3],
                            "updated_at": row[4],
                            "additions": row[5],
                            "deletions": row[6],
                            "files_changed": row[7],
                            "archived": row[8] is not None,
                        },
                        fingerprint,
                        now,
                    )
                )
            except (TypeError, ValueError, OverflowError, OSError):
                error_count += 1
        return ScanResult(
            AdapterStatus(
                source=self.source,
                kind="ok",
                record_count=len(sessions),
                error_count=error_count,
            ),
            fingerprint,
            sessions,
            True,
        )

    def _record(
        self,
        session_id: str,
        record: dict[str, Any],
        fingerprint: str,
        now: datetime,
    ) -> ActivitySession:
        workdir = record.get("workdir")
        if not isinstance(workdir, str) or not workdir:
            raise ValueError("missing workdir")
        updated_at = to_utc_iso(record["updated_at"])
        created_at = to_utc_iso(record["created_at"]) if record.get("created_at") else None
        title = record.get("title")
        if not isinstance(title, str) or not title:
            title = None
        return ActivitySession(
            source=self.source,
            session_id=session_id,
            workdir=workdir,
            updated_at=updated_at,
            title=title,
            title_source="native" if title else "fallback",
            created_at=created_at,
            additions=record.get("additions"),
            deletions=record.get("deletions"),
            files_changed=record.get("files_changed"),
            source_locator=str(self.database_path),
            resume_kind="cli",
            resume_ref=session_id,
            archived=bool(record.get("archived")),
            adapter_version=self.adapter_version,
            source_fingerprint=fingerprint,
            last_scanned_at=now.isoformat(),
        )

    def resume_plan(self, session: ActivitySession) -> ResumePlan:
        if (
            session.source_missing
            or session.resume_kind != "cli"
            or not session.resume_ref
        ):
            return ResumePlan(
                kind="none",
                workdir=session.workdir,
                executable=None,
                args=[],
                reason="source unavailable",
            )
        return ResumePlan(
            kind="cli",
            executable="mimo",
            args=("--session", session.resume_ref),
            workdir=session.workdir,
            reason="",
        )

    def read_messages(self, session: ActivitySession) -> ConversationContent | None:
        if not session.source_locator:
            return None
        try:
            with closing(connect_readonly(self.database_path)) as connection:
                rows = connection.execute(
                    "SELECT id, time_created, data FROM message "
                    "WHERE session_id=? ORDER BY time_created",
                    (session.session_id,),
                ).fetchall()
                part_rows = connection.execute(
                    "SELECT message_id, data FROM part WHERE session_id=? ORDER BY time_created",
                    (session.session_id,),
                ).fetchall()
        except sqlite3.Error:
            return None
        parts: dict[str, list[str]] = {}
        for message_id, raw in part_rows:
            payload = self._load_json(raw)
            if payload is None:
                continue
            text = self._part_text(payload)
            if text:
                parts.setdefault(str(message_id), []).append(text)
        messages: list[ConversationMessage] = []
        for message_id, created, raw in rows:
            payload = self._load_json(raw)
            if payload is None:
                continue
            role = payload.get("role")
            if role not in ("user", "assistant"):
                continue
            text = "\n".join(parts.get(str(message_id), []))
            if not text:
                continue
            messages.append(
                ConversationMessage(
                    role=role,
                    text=text,
                    timestamp=to_utc_iso(created) if created is not None else None,
                )
            )
        return ConversationContent(messages=messages, truncated=False)

    @staticmethod
    def _load_json(raw: object) -> dict | None:
        if isinstance(raw, dict):
            return raw
        if not isinstance(raw, str):
            return None
        try:
            payload = json.loads(raw)
        except (json.JSONDecodeError, UnicodeDecodeError):
            return None
        return payload if isinstance(payload, dict) else None

    @staticmethod
    def _part_text(payload: dict) -> str:
        # synthetic 部件是 CLI 注入的系统文本（提醒/指令），不属于对话正文。
        if payload.get("type") != "text" or payload.get("synthetic"):
            return ""
        text = payload.get("text")
        return text if isinstance(text, str) and text.strip() else ""

    def chat_support(self) -> ChatSupport | None:
        # `mimo run` 是官方无头模式（ACP 为主路径，见 chat_parsers）。
        return ChatSupport(executable="mimo", max_prompt_chars=8000)
