"""Pool session in-memory: satu ClaudeSDKClient persisten per claude_session_id, reuse
lintas beberapa giliran chat alih-alih spawn ulang proses CLI tiap pesan."""
from __future__ import annotations

import asyncio
import time
from dataclasses import dataclass, field
from typing import Optional

import auth
import claude_client
import config


class SessionModeConflict(Exception):
    """Sesi ini sudah hidup dalam mode lain (isolated vs biasa) di proses ini."""


@dataclass
class SessionEntry:
    lock: asyncio.Lock = field(default_factory=asyncio.Lock)
    client: Optional["claude_client.ClaudeSDKClient"] = None
    last_used: float = field(default_factory=time.monotonic)
    # model/effort yang dipakai membangun `client` saat ini — dibandingkan tiap
    # request baru (lihat get_or_create) supaya ganti model/effort di UI mid-chat
    # memicu reconnect, bukan diam-diam diabaikan (ClaudeAgentOptions cuma berlaku
    # saat connect, `client.query()` tak bisa override model per-giliran).
    model: str | None = None
    effort: str | None = None
    cwd: str | None = None
    tools: tuple[str, ...] | None = None
    isolated: bool = False
    # True setelah client PERTAMA berhasil connect di proses ini — dipakai
    # membedakan "reconnect gara-gara ganti model" (harus resume) dari "sesi
    # benar-benar baru" (session_id baru), independen dari nilai model/effort
    # itu sendiri (yang bisa saja None di percobaan pertama).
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
    ) -> SessionEntry:
        tools_key = tuple(tools) if tools is not None else None
        to_disconnect: list = []
        async with self._map_lock:
            entry = self._sessions.get(claude_session_id)
            if entry is None:
                # Cap jumlah sesi: sebelum menambah sesi baru, buang LRU yang tak aktif
                # supaya proses CLI tak menumpuk tanpa batas.
                to_disconnect = self._make_room_locked()
                entry = SessionEntry(isolated=isolated)
                self._sessions[claude_session_id] = entry

        # Disconnect korban LRU di LUAR _map_lock (disconnect async, jangan tahan map lock).
        for client in to_disconnect:
            try:
                await client.disconnect()
            except Exception:
                pass

        # Lock per-sesi (bukan lock global) — request ke sesi LAIN tidak ikut menunggu
        # koneksi/eksekusi sesi ini. Request KEDUA ke sesi yang SAMA (double-submit) akan
        # menunggu di sini sampai request pertama selesai, bukan di-reject.
        async with entry.lock:
            if entry.isolated != isolated:
                raise SessionModeConflict(claude_session_id)
            # Model/effort/cwd/tools beda dari yang dipakai client existing → reconnect (bukan
            # buat sesi baru): disconnect client lama, sambung ulang dgn resume=claude_session_id
            # supaya transcript tetap nyambung, tapi opsi baru kepakai. Tanpa ini, ganti
            # model/effort/cwd di UI selagi chat jalan diam-diam diabaikan (client lama tetap
            # dipakai apa adanya — ClaudeAgentOptions cuma berlaku saat connect).
            if entry.client is not None and (
                model != entry.model
                or effort != entry.effort
                or cwd != entry.cwd
                or tools_key != entry.tools
            ):
                stale_client = entry.client
                entry.client = None
                try:
                    await stale_client.disconnect()
                except Exception:
                    pass

            if entry.client is None:
                # mcp_servers disusun Laravel (AiChatService::buildMcpServers): server MCP
                # Laravel sendiri (`dlabs` — recall/desktop/tool plugin) + endpoint eksternal
                # user. CATATAN lifecycle: mcp_servers/append_prompt hanya dipakai saat client
                # PERTAMA dibuat — perubahan konfigurasi/plugin baru berlaku di sesi baru atau
                # setelah invalidate() (lihat POST /v1/invalidate).
                await self._connect_locked(
                    entry,
                    claude_session_id,
                    # Reconnect (client lama sudah pernah query di proses ini) HARUS resume,
                    # bukan session_id baru — walau `started` yang dikirim Laravel kebetulan False.
                    started=started or entry.ever_connected,
                    model=model,
                    effort=effort,
                    append_prompt=append_prompt,
                    mcp_servers=mcp_servers,
                    cwd=cwd,
                    tools_key=tools_key,
                    isolated=isolated,
                )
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
        )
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
    ) -> None:
        """Sambung ulang client sesi ini dengan mode auth yang berlaku SEKARANG. Pemanggil
        wajib sudah memegang entry.lock — entry.lock bukan lock reentrant."""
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
        )

    async def invalidate_all(self) -> int:
        """Disconnect semua client cached (tanpa membuang mapping sesi). Turn berikutnya tiap
        sesi otomatis rebuild client (dengan resume=claude_session_id → transcript aman) →
        reconnect ke MCP server Laravel → daftar tool fresh. Dipakai saat plugin di-install/
        uninstall supaya tool baru langsung kepakai di sesi yang sudah hidup.

        Sesi yang sedang menjalankan turn (entry.lock terkunci) DILEWATI — turn aktif tetap
        pakai client-nya; invalidasi berlaku di turn berikutnya.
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
        """Evict sesi LRU (last_used terlama) yang TAK aktif sampai ada ruang di bawah cap.
        HARUS dipanggil selagi memegang self._map_lock. Sinkron (tanpa await) supaya aman
        di bawah lock; kembalikan daftar client untuk di-disconnect pemanggil di luar lock.

        Sesi yang sedang dipakai (entry.lock.locked()) TIDAK dievict — kalau semua sesi aktif,
        cap bisa terlampaui sementara (pilihan sadar: lebih baik lewat cap daripada memutus
        turn yang sedang jalan)."""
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
            # Jangan evict sesi yang sedang dipakai — turn aktif memegang entry.lock.
            # last_used kini diperbarui di AKHIR turn (main.send_message), jadi turn panjang
            # tak akan dianggap stale; ini jaring pengaman untuk race sisa.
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
                pass  # eviction loop tidak boleh mati gara-gara satu error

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
