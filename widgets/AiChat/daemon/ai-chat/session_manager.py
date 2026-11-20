"""In-memory session pool: one persistent ClaudeSDKClient per claude_session_id, reused across chat turns."""
from __future__ import annotations

import asyncio
import time
from dataclasses import dataclass, field
from typing import Optional

import auth
import claude_client
import config


class SessionModeConflict(Exception):
    """The session is already live in the other mode (isolated vs regular) in this process."""


@dataclass
class SessionEntry:
    lock: asyncio.Lock = field(default_factory=asyncio.Lock)
    client: Optional["claude_client.ClaudeSDKClient"] = None
    last_used: float = field(default_factory=time.monotonic)
    # options the current `client` was built with; options only apply at connect, so a change forces a reconnect
    model: str | None = None
    effort: str | None = None
    cwd: str | None = None
    tools: tuple[str, ...] | None = None
    # isolated sessions: the scoped MCP server they were built with; a new token forces a reconnect
    mcp_key: str | None = None
    peer_state: str | None = None
    isolated: bool = False
    # distinguishes a reconnect (must resume) from a brand-new session (new session_id)
    ever_connected: bool = False


class SessionManager:
    def __init__(self) -> None:
        self._sessions: dict[str, SessionEntry] = {}
        self._map_lock = asyncio.Lock()
        self._evict_task: asyncio.Task | None = None

    async def get_or_create(
        self,
        claude_session_id: str,
        *,
        started: bool,
        model: str | None,
        effort: str | None,
        append_prompt: str | None,
        mcp_servers: dict | None = None,
        cwd: str | None = None,
        tools: list[str] | None = None,
        isolated: bool = False,
        peer_state: str | None = None,
    ) -> SessionEntry:
        tools_key = tuple(tools) if tools is not None else None
        mcp_key = repr(sorted((mcp_servers or {}).items())) if isolated else None
        to_disconnect: list = []
        async with self._map_lock:
            entry = self._sessions.get(claude_session_id)
            if entry is None:
                # evict idle LRU sessions first so CLI processes do not pile up
                to_disconnect = self._make_room_locked()
                entry = SessionEntry(isolated=isolated)
                self._sessions[claude_session_id] = entry

        # disconnect LRU victims outside _map_lock
        for client in to_disconnect:
            try:
                await client.disconnect()
            except Exception:
                pass

        # per-session lock: other sessions do not wait; a double-submit to the same session queues here
        async with entry.lock:
            if entry.isolated != isolated:
                raise SessionModeConflict(claude_session_id)
            # changed options: reconnect with resume=claude_session_id so the transcript continues under the new options
            if entry.client is not None and (
                model != entry.model
                or effort != entry.effort
                or cwd != entry.cwd
                or tools_key != entry.tools
                or (isolated and mcp_key != entry.mcp_key)
                or peer_state != entry.peer_state
            ):
                stale_client = entry.client
                entry.client = None
                try:
                    await stale_client.disconnect()
                except Exception:
                    pass

            if entry.client is None:
                # mcp_servers/append_prompt only apply when the client is first built; changes take effect in a new session or after invalidate()
                await self._connect_locked(
                    entry,
                    claude_session_id,
                    # a reconnect must resume even if Laravel sent started=False
                    started=started or entry.ever_connected,
                    model=model,
                    effort=effort,
                    append_prompt=append_prompt,
                    mcp_servers=mcp_servers,
                    cwd=cwd,
                    tools_key=tools_key,
                    isolated=isolated,
                    peer_state=peer_state,
                )
                entry.mcp_key = mcp_key
            entry.last_used = time.monotonic()

        return entry

    async def _connect_locked(
        self,
        entry: SessionEntry,
        claude_session_id: str,
        *,
        started: bool,
        model: str | None,
        effort: str | None,
        append_prompt: str | None,
        mcp_servers: dict | None,
        cwd: str | None,
        tools_key: tuple[str, ...] | None,
        isolated: bool = False,
        peer_state: str | None = None,
    ) -> None:
        entry.client = await claude_client.new_client(
            started=started,
            claude_session_id=claude_session_id,
            model=model,
            effort=effort,
            append_prompt=append_prompt,
            mcp_servers=mcp_servers,
            cwd=cwd,
            tools=list(tools_key) if tools_key is not None else None,
            isolated=isolated,
            auth_env=auth.env(),
            peer_state=peer_state,
        )
        entry.peer_state = peer_state
        entry.model = model
        entry.effort = effort
        entry.cwd = cwd
        entry.tools = tools_key
        entry.isolated = isolated
        entry.ever_connected = True

    async def reconnect_locked(
        self,
        entry: SessionEntry,
        claude_session_id: str,
        *,
        model: str | None,
        effort: str | None,
        append_prompt: str | None,
        mcp_servers: dict | None,
        cwd: str | None,
        tools: list[str] | None,
        isolated: bool = False,
        peer_state: str | None = None,
    ) -> None:
        """Reconnect the session client under the current auth mode. Caller must hold entry.lock (not reentrant)."""
        stale_client = entry.client
        entry.client = None
        if stale_client is not None:
            try:
                await stale_client.disconnect()
            except Exception:
                pass
        await self._connect_locked(
            entry,
            claude_session_id,
            started=True,
            model=model,
            effort=effort,
            append_prompt=append_prompt,
            mcp_servers=mcp_servers,
            cwd=cwd,
            tools_key=tuple(tools) if tools is not None else None,
            isolated=isolated,
            peer_state=peer_state,
        )

    async def invalidate_all(self) -> int:
        """Disconnect all cached clients; each session rebuilds on its next turn (resume keeps the transcript).

        Sessions mid-turn (entry.lock held) are skipped; invalidation applies on their next turn.
        """
        to_disconnect: list = []
        async with self._map_lock:
            for entry in self._sessions.values():
                if entry.lock.locked():
                    continue
                if entry.client is not None:
                    to_disconnect.append(entry.client)
                    entry.client = None

        for client in to_disconnect:
            try:
                await client.disconnect()
            except Exception:
                pass
        return len(to_disconnect)

    def _make_room_locked(self) -> list:
        """Evict idle LRU sessions until under the cap; returns clients for the caller to disconnect.

        Must be called holding self._map_lock. Active sessions are never evicted, so the cap can be exceeded."""
        clients: list = []
        while len(self._sessions) >= config.MAX_SESSIONS:
            candidates = [
                (sid, entry)
                for sid, entry in self._sessions.items()
                if not entry.lock.locked()
            ]
            if not candidates:
                break
            sid, entry = min(candidates, key=lambda kv: kv[1].last_used)
            self._sessions.pop(sid, None)
            if entry.client is not None:
                clients.append(entry.client)
        return clients

    async def evict(self, claude_session_id: str) -> None:
        async with self._map_lock:
            entry = self._sessions.get(claude_session_id)
            if entry is None:
                return
            # never evict a session mid-turn (it holds entry.lock)
            if entry.lock.locked():
                return
            self._sessions.pop(claude_session_id, None)
        if entry.client is not None:
            try:
                await entry.client.disconnect()
            except Exception:
                pass

    def active_count(self) -> int:
        return len(self._sessions)

    async def _sweep_idle(self) -> None:
        if config.IDLE_TTL_SECONDS <= 0:
            return
        now = time.monotonic()
        stale = [
            sid
            for sid, entry in list(self._sessions.items())
            if now - entry.last_used > config.IDLE_TTL_SECONDS
        ]
        for sid in stale:
            await self.evict(sid)

    async def _eviction_loop(self) -> None:
        while True:
            await asyncio.sleep(60)
            try:
                await self._sweep_idle()
            except Exception:
                pass  # one error must not kill the eviction loop

    def start_eviction_loop(self) -> None:
        if config.IDLE_TTL_SECONDS > 0:
            self._evict_task = asyncio.create_task(self._eviction_loop())

    async def shutdown(self) -> None:
        if self._evict_task is not None:
            self._evict_task.cancel()
        async with self._map_lock:
            sessions = list(self._sessions.items())
            self._sessions.clear()
        for _, entry in sessions:
            if entry.client is not None:
                try:
                    await entry.client.disconnect()
                except Exception:
                    pass
