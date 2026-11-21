"""aichatd: persistent Python daemon for the AI Chat widget (Claude Agent SDK), reached only from Laravel over loopback."""
from __future__ import annotations

import asyncio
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
_models: list[dict] | None = None
_models_empty_until = 0.0
_models_lock = asyncio.Lock()
MODELS_PROBE_TIMEOUT_S = 15.0
MODELS_EMPTY_TTL_S = 60.0


@asynccontextmanager
async def lifespan(app: FastAPI):
    sessions.start_eviction_loop()
    yield
    await sessions.shutdown()


app = FastAPI(lifespan=lifespan)


class MessageRequest(BaseModel):
    # unknown fields are rejected (422) so a misspelled safety option is not silently ignored
    model_config = ConfigDict(extra="forbid")

    text: str
    started: bool = False
    model: str | None = None
    effort: str | None = None
    append_prompt: str | None = None
    # built by Laravel: name -> {type:"http", url, headers}
    mcp_servers: dict | None = None
    # optional overrides of the assistant defaults (WORKSPACE_DIR + Read/Write/Edit)
    cwd: str | None = None
    tools: list[str] | None = None
    # owner sessions: Laravel's state endpoint, asked by the write guard before every file write
    peer_state_url: str | None = None


class ScopedMcp(BaseModel):
    model_config = ConfigDict(extra="forbid")

    # the per-call agent MCP server Laravel serves on loopback; its token reaches only one capability's scoped tools
    url: str
    token: str


class IsolatedMessageRequest(BaseModel):
    model_config = ConfigDict(extra="forbid")

    text: str
    started: bool = False
    append_prompt: str | None = None
    scoped_mcp: ScopedMcp | None = None


class TurnFailed(HTTPException):
    """A failed turn that still reports what it cost, so Laravel can charge it to the right daily cap."""

    def __init__(self, detail: str, cost_usd: float, budget_exceeded: bool = False):
        super().__init__(status_code=422, detail=detail)
        self.cost_usd = cost_usd
        self.budget_exceeded = budget_exceeded


@app.exception_handler(HTTPException)
async def http_exception_handler(request: Request, exc: HTTPException) -> JSONResponse:
    content = {"error": exc.detail}
    if isinstance(exc, TurnFailed):
        content["cost_usd"] = exc.cost_usd
        content["budget_exceeded"] = exc.budget_exceeded
    return JSONResponse(status_code=exc.status_code, content=content)


@app.get("/healthz")
async def healthz() -> dict:
    return {
        "status": "ok",
        "claude_cli": config.CLAUDE_CLI_PATH,
        "active_sessions": sessions.active_count(),
        "auth": auth.mode(),
        "fallback_token_configured": auth.token_configured(),
        "features": ["isolated", "models"],
    }


@app.get("/v1/models")
async def models() -> dict:
    """Model menu as the Claude CLI reports it; cached until /v1/invalidate or a restart."""
    global _models, _models_empty_until
    if not config.CLAUDE_CLI_PATH:
        raise HTTPException(status_code=503, detail="The claude CLI binary was not found by aichatd.")
    async with _models_lock:
        if _models is None:
            # a failed or empty probe is not retried for a minute, so each caller does not spawn a CLI
            if time.monotonic() < _models_empty_until:
                return {"models": []}
            try:
                found = await asyncio.wait_for(claude_client.probe_models(auth.env()), MODELS_PROBE_TIMEOUT_S)
            except Exception as exc:
                _models_empty_until = time.monotonic() + MODELS_EMPTY_TTL_S
                raise HTTPException(status_code=502, detail=f"aichatd could not read the model list: {exc!r}") from exc
            if not found:
                _models_empty_until = time.monotonic() + MODELS_EMPTY_TTL_S
                return {"models": []}
            _models = found
    return {"models": _models}


@app.post("/v1/sessions/{claude_session_id}/messages")
async def send_message(claude_session_id: str, body: MessageRequest) -> dict:
    peer_state = None
    if body.peer_state_url is not None:
        try:
            peer_state = claude_client.peer_state_url(body.peer_state_url)
        except ValueError as exc:
            raise HTTPException(status_code=422, detail=str(exc)) from exc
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
        peer_state=peer_state,
    )


@app.post("/v1/sessions/{claude_session_id}/isolated-messages")
async def send_isolated_message(claude_session_id: str, body: IsolatedMessageRequest) -> dict:
    """P2P contact answerer; what is disabled is detailed in claude_client.build_options."""
    scoped = None
    if body.scoped_mcp is not None:
        try:
            scoped = claude_client.scoped_mcp_server(body.scoped_mcp.url, body.scoped_mcp.token)
        except ValueError as exc:
            raise HTTPException(status_code=422, detail=str(exc)) from exc
    return await _run(
        claude_session_id,
        body.text,
        isolated=True,
        started=body.started,
        model=None,
        effort=None,
        append_prompt=body.append_prompt,
        mcp_servers=scoped,
        cwd=None,
        tools=None,
    )


async def _run(claude_session_id: str, text: str, *, isolated: bool, **opts) -> dict:
    if not config.CLAUDE_CLI_PATH:
        raise HTTPException(status_code=503, detail="The claude CLI binary was not found by aichatd.")

    started = opts.pop("started")
    try:
        entry = await sessions.get_or_create(claude_session_id, started=started, isolated=isolated, **opts)
    except SessionModeConflict as exc:
        raise HTTPException(status_code=409, detail="The session is live in the other mode (isolated vs regular).") from exc
    except Exception as exc:
        raise HTTPException(status_code=500, detail=f"aichatd failed to connect to the Claude CLI: {exc}") from exc

    async with entry.lock:
        if entry.isolated != isolated:
            raise HTTPException(status_code=409, detail="The session is live in the other mode (isolated vs regular).")
        try:
            reply, cost_usd, usage = await claude_client.run_turn(entry.client, text)
        except claude_client.ClaudeTurnError as exc:
            # failed to READ credentials (not wrong ones): retry once with the .env fallback token
            if not exc.budget_exceeded and auth.is_credential_error(str(exc)) and auth.activate_fallback(str(exc)):
                try:
                    await sessions.reconnect_locked(entry, claude_session_id, isolated=isolated, **opts)
                    reply, cost_usd, usage = await claude_client.run_turn(entry.client, text)
                    cost_usd += exc.cost_usd
                except claude_client.ClaudeTurnError as retry_exc:
                    raise TurnFailed(str(retry_exc), exc.cost_usd + retry_exc.cost_usd, retry_exc.budget_exceeded) from retry_exc
                except Exception as retry_exc:
                    entry.client = None
                    raise HTTPException(
                        status_code=500, detail=f"aichatd failed to process the message: {retry_exc}"
                    ) from retry_exc
            else:
                # content error: the connection is healthy, keep the client for the next turn
                raise TurnFailed(str(exc), exc.cost_usd, exc.budget_exceeded) from exc
        except Exception as exc:
            # connection/subprocess error: drop the client (best effort, under the lock) so the next turn builds a fresh one
            client = entry.client
            entry.client = None
            if client is not None:
                try:
                    await client.disconnect()
                except Exception:
                    pass
            raise HTTPException(status_code=500, detail=f"aichatd failed to process the message: {exc}") from exc
        finally:
            # refreshed at turn END so a long turn is not treated as idle and evicted
            entry.last_used = time.monotonic()

    return {
        "reply": reply,
        "cost_usd": cost_usd,
        # this turn's tokens (not cumulative); input/output suffice for the UI indicator
        "usage": {
            "input_tokens": usage.get("input_tokens", 0),
            "output_tokens": usage.get("output_tokens", 0),
        },
    }


@app.post("/v1/invalidate")
async def invalidate() -> dict:
    """Disconnect all cached clients so the next turn rebuilds (fresh MCP tool list); called after plugin install/uninstall."""
    global _models, _models_empty_until
    _models = None
    _models_empty_until = 0.0
    count = await sessions.invalidate_all()
    return {"invalidated": count}
