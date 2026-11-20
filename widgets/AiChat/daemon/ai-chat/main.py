"""aichatd — daemon Python persisten untuk widget AI Chat (Claude Agent SDK).

Diakses HANYA dari Laravel (widgets/AiChat/Services/AiChatService.php) lewat TCP
loopback (127.0.0.1) — tidak pernah langsung dari browser. Lihat README.md untuk kontrak
endpoint dan cara jalan manual.
"""
from __future__ import annotations

import time
from contextlib import asynccontextmanager

from fastapi import FastAPI, HTTPException, Request
from fastapi.responses import JSONResponse
from pydantic import BaseModel, ConfigDict

import auth
import claude_client
import config
from session_manager import SessionManager, SessionModeConflict

sessions = SessionManager()


@asynccontextmanager
async def lifespan(app: FastAPI):
    sessions.start_eviction_loop()
    yield
    await sessions.shutdown()


app = FastAPI(lifespan=lifespan)


class MessageRequest(BaseModel):
    # Field tak dikenal ditolak 422 supaya opsi keamanan yang salah eja tak diam-diam diabaikan.
    model_config = ConfigDict(extra="forbid")

    text: str
    started: bool = False
    model: str | None = None
    effort: str | None = None
    # Teks yang di-APPEND ke system prompt Claude Code (persona + MEMORY.md), disusun Laravel.
    append_prompt: str | None = None
    # MCP servers yang disusun Laravel: server MCP Laravel sendiri (`dlabs` — recall/desktop/
    # tool plugin) + endpoint eksternal user (name → {type:"http", url, headers}).
    mcp_servers: dict | None = None
    # Override opsional dari default asisten AiChat (WORKSPACE_DIR + Read/Write/Edit) — dipakai
    # Planner DCode supaya Claude bisa baca codebase project/worktree task lewat tool filesystem.
    cwd: str | None = None
    tools: list[str] | None = None


class IsolatedMessageRequest(BaseModel):
    model_config = ConfigDict(extra="forbid")

    text: str
    started: bool = False
    append_prompt: str | None = None


@app.exception_handler(HTTPException)
async def http_exception_handler(request: Request, exc: HTTPException) -> JSONResponse:
    return JSONResponse(status_code=exc.status_code, content={"error": exc.detail})


@app.get("/healthz")
async def healthz() -> dict:
    return {
        "status": "ok",
        "claude_cli": config.CLAUDE_CLI_PATH,
        "active_sessions": sessions.active_count(),
        # "keychain" = ikut login Claude di macOS (normal); "fallback_token" = Keychain tak
        # terbaca CLI dan daemon sedang bertahan pakai token .env.
        "auth": auth.mode(),
        "fallback_token_configured": auth.token_configured(),
        "features": ["isolated"],
    }


@app.post("/v1/sessions/{claude_session_id}/messages")
async def send_message(claude_session_id: str, body: MessageRequest) -> dict:
    return await _run(
        claude_session_id,
        body.text,
        isolated=False,
        started=body.started,
        model=body.model,
        effort=body.effort,
        append_prompt=body.append_prompt,
        mcp_servers=body.mcp_servers,
        cwd=body.cwd,
        tools=body.tools,
    )


@app.post("/v1/sessions/{claude_session_id}/isolated-messages")
async def send_isolated_message(claude_session_id: str, body: IsolatedMessageRequest) -> dict:
    """Penjawab kontak P2P (ADR-059); yang dimatikan dirinci di claude_client.build_options."""
    return await _run(
        claude_session_id,
        body.text,
        isolated=True,
        started=body.started,
        model=None,
        effort=None,
        append_prompt=body.append_prompt,
        mcp_servers=None,
        cwd=None,
        tools=None,
    )


async def _run(claude_session_id: str, text: str, *, isolated: bool, **opts) -> dict:
    if not config.CLAUDE_CLI_PATH:
        raise HTTPException(status_code=503, detail="Binary claude CLI tidak ditemukan di aichatd.")

    started = opts.pop("started")
    try:
        entry = await sessions.get_or_create(claude_session_id, started=started, isolated=isolated, **opts)
    except SessionModeConflict as exc:
        raise HTTPException(status_code=409, detail="Sesi ini hidup dalam mode lain (isolated vs biasa).") from exc
    except Exception as exc:
        raise HTTPException(status_code=500, detail=f"aichatd gagal menyambung ke Claude CLI: {exc}") from exc

    async with entry.lock:
        if entry.isolated != isolated:
            raise HTTPException(status_code=409, detail="Sesi ini hidup dalam mode lain (isolated vs biasa).")
        try:
            reply, cost_usd, usage = await claude_client.run_turn(entry.client, text)
        except claude_client.ClaudeTurnError as exc:
            # Gagal BACA kredensial (bukan kredensial salah) → coba sekali lagi dengan token
            # cadangan .env. Sengaja tidak menyerah diam-diam: sesi ini sudah punya transcript.
            if auth.is_credential_error(str(exc)) and auth.activate_fallback(str(exc)):
                try:
                    await sessions.reconnect_locked(entry, claude_session_id, isolated=isolated, **opts)
                    reply, cost_usd, usage = await claude_client.run_turn(entry.client, text)
                except claude_client.ClaudeTurnError as retry_exc:
                    raise HTTPException(status_code=422, detail=str(retry_exc)) from retry_exc
                except Exception as retry_exc:
                    entry.client = None
                    raise HTTPException(
                        status_code=500, detail=f"aichatd gagal memproses pesan: {retry_exc}"
                    ) from retry_exc
            else:
                # Error KONTEN (CLI melapor is_error / tak ada balasan) — koneksi masih sehat,
                # client boleh dipakai lagi untuk turn berikutnya. Jangan reset.
                raise HTTPException(status_code=422, detail=str(exc)) from exc
        except Exception as exc:
            # Error KONEKSI/subprocess (bukan ClaudeTurnError) — anggap client rusak.
            # Buang koneksi best-effort selagi masih pegang lock supaya turn berikutnya
            # bikin ClaudeSDKClient baru alih-alih reuse pipe yang sudah mati.
            client = entry.client
            entry.client = None
            if client is not None:
                try:
                    await client.disconnect()
                except Exception:
                    pass
            raise HTTPException(status_code=500, detail=f"aichatd gagal memproses pesan: {exc}") from exc
        finally:
            # Perbarui di AKHIR turn (bukan hanya saat mulai di get_or_create) supaya turn
            # panjang tak keburu dianggap idle dan kena evict saat masih jalan.
            entry.last_used = time.monotonic()

    return {
        "reply": reply,
        "cost_usd": cost_usd,
        # Token giliran ini (bukan kumulatif sesi) — field asli Anthropic API punya lebih
        # banyak (cache_creation/cache_read dst), cukup ambil input/output utk indikator UI.
        "usage": {
            "input_tokens": usage.get("input_tokens", 0),
            "output_tokens": usage.get("output_tokens", 0),
        },
    }


@app.post("/v1/invalidate")
async def invalidate() -> dict:
    """Disconnect semua client cached supaya turn berikutnya rebuild (reconnect ke MCP server
    Laravel → daftar tool fresh). Dipanggil Laravel setelah plugin install/uninstall. Transcript
    aman karena rebuild pakai resume=claude_session_id."""
    count = await sessions.invalidate_all()
    return {"invalidated": count}
