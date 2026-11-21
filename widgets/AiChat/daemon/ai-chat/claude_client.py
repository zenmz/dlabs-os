"""Builds ClaudeAgentOptions and runs one chat turn through ClaudeSDKClient."""
from __future__ import annotations

import asyncio
import json
import re
import shutil
import urllib.request
from pathlib import Path
from urllib.parse import urlparse

from claude_agent_sdk import ClaudeAgentOptions, ClaudeSDKClient, HookMatcher, ResultMessage

import config


class ClaudeTurnError(Exception):
    """The Claude CLI reported an error while processing this chat turn; the turn may still have cost money."""

    def __init__(self, message: str, cost_usd: float = 0.0, budget_exceeded: bool = False):
        super().__init__(message)
        self.cost_usd = cost_usd
        self.budget_exceeded = budget_exceeded


ISOLATED_ENV = {
    "CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1",
    "CLAUDE_CODE_DISABLE_CLAUDE_MDS": "1",
}


SCOPED_SERVER = "scope"


def scoped_mcp_server(url: str, token: str) -> dict:
    """The only MCP server an isolated session may get: Laravel's per-call agent scope server, on loopback only."""
    parsed = urlparse(url)
    if parsed.scheme != "http" or parsed.hostname not in ("127.0.0.1", "localhost", "::1") or not parsed.path.endswith("/mcp/agent"):
        raise ValueError("scoped_mcp.url must be the loopback /mcp/agent endpoint.")
    if not token:
        raise ValueError("scoped_mcp.token is required.")
    return {SCOPED_SERVER: {"type": "http", "url": url, "headers": {"Authorization": f"Bearer {token}"}}}


WRITE_TOOLS = "Write|Edit|MultiEdit|NotebookEdit"
PEER_STATE_TIMEOUT_S = 2.0
PEER_STATE_PATH = re.compile(r"^/api/ai-chat/[^/]+/state$")


def peer_state_url(url: str) -> str:
    """Laravel's per-session state endpoint, loopback only; the write guard asks it before every file write."""
    parsed = urlparse(url)
    if parsed.scheme != "http" or parsed.hostname not in ("127.0.0.1", "localhost", "::1") or not PEER_STATE_PATH.match(parsed.path):
        raise ValueError("peer_state_url must be the loopback /api/ai-chat/{session}/state endpoint.")
    return url


def fetch_peer_data(url: str) -> bool:
    request = urllib.request.Request(url, headers={"Accept": "application/json"})
    with urllib.request.urlopen(request, timeout=PEER_STATE_TIMEOUT_S) as response:
        return bool(json.load(response).get("peer_data"))


def write_guard(url: str):
    """PreToolUse hook: no file write once the chat holds member data, also inside the turn that brought it in."""

    async def hook(input_data, tool_use_id, context):
        try:
            tainted = await asyncio.to_thread(fetch_peer_data, url)
        except Exception:
            # unknown state counts as tainted, like Laravel's own rule
            tainted = True
        if not tainted:
            return {}
        return {
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": "This chat contains data from other people, so it cannot write or edit files. Tell the owner; they can make the change in a new chat.",
            }
        }

    return hook


def contact_dir() -> Path:
    """Isolated-session working folder, emptied on every use because `@file` references in cwd stay readable."""
    path = config.WORKSPACE_DIR.parent / "contact"
    path.mkdir(parents=True, exist_ok=True)
    for child in path.iterdir():
        if child.is_dir() and not child.is_symlink():
            shutil.rmtree(child)
        else:
            child.unlink()
    if any(path.iterdir()):
        raise RuntimeError(f"Contact folder {path} could not be emptied.")
    return path


def build_options(
    *,
    started: bool,
    claude_session_id: str,
    model: str | None,
    effort: str | None,
    append_prompt: str | None,
    mcp_servers: dict | None = None,
    cwd: str | None = None,
    tools: list[str] | None = None,
    isolated: bool = False,
    auth_env: dict | None = None,
    peer_state: str | None = None,
) -> ClaudeAgentOptions:
    if isolated:
        cwd = str(contact_dir())
        tools = []
        # only the scoped agent server survives; anything else a caller passes is dropped
        mcp_servers = {SCOPED_SERVER: mcp_servers[SCOPED_SERVER]} if mcp_servers and SCOPED_SERVER in mcp_servers and len(mcp_servers) == 1 else None
        model = config.ISOLATED_MODEL
        effort = None
    kwargs: dict = {
        # default is the assistant home, not the repo root; callers may override (e.g. DCode Planner sends a project/worktree cwd)
        "cwd": cwd or str(config.WORKSPACE_DIR),
        "permission_mode": "bypassPermissions",
        # only "user" settings load; this does not stop CLAUDE.md/AutoMem loading (see WORKSPACE_DIR in config.py)
        "setting_sources": ["user"],
        # hides the user's personal skills (carried in via setting_sources=["user"]) to save ~2.4k tokens per turn
        "skills": [],
        # the default would expose every CLI tool (agents, Bash, Skill...); the assistant mostly works through MCP plus .md files
        "tools": tools if tools is not None else ["Read", "Write", "Edit"],
        # the SDK prefixes "--" itself, so keys here must not
        "extra_args": {"dangerously-skip-permissions": None},
    }
    if config.CLAUDE_CLI_PATH:
        kwargs["cli_path"] = config.CLAUDE_CLI_PATH
    if model:
        kwargs["model"] = model
    if effort:
        kwargs["effort"] = effort
    if append_prompt:
        # a raw string REPLACES the whole Claude Code system prompt; chosen to save tokens at the cost of weaker tool-use guidance
        kwargs["system_prompt"] = append_prompt
    if mcp_servers:
        kwargs["mcp_servers"] = mcp_servers
    if auth_env:
        # injected per connection, not via the process env (see auth.py)
        kwargs["env"] = dict(auth_env)
    if peer_state and not isolated:
        kwargs["hooks"] = {"PreToolUse": [HookMatcher(matcher=WRITE_TOOLS, hooks=[write_guard(peer_state)])]}
    if isolated:
        # without strict the CLI still loads user-level MCP (~/.claude.json, claude.ai connectors)
        kwargs["strict_mcp_config"] = True
        kwargs["setting_sources"] = []
        kwargs["env"] = {**kwargs.get("env", {}), **ISOLATED_ENV}
        # --restricted rejects `@file` outside cwd, and the CLI refuses it combined with bypassPermissions
        kwargs["permission_mode"] = "default"
        kwargs["extra_args"] = {"restricted": None}
        kwargs["max_budget_usd"] = config.ISOLATED_MAX_BUDGET_USD
        if mcp_servers:
            # permission_mode default would prompt for MCP tools; allow exactly the scoped server
            kwargs["allowed_tools"] = [f"mcp__{SCOPED_SERVER}"]

    # started=True: the session ran before (any aichatd process), so resume the CLI transcript; otherwise assign the id so it can be resumed later
    if started:
        kwargs["resume"] = claude_session_id
    else:
        kwargs["session_id"] = claude_session_id

    return ClaudeAgentOptions(**kwargs)


MISSING_TRANSCRIPT_MARKER = "No conversation found with session ID"


async def _connect(options_kwargs: dict) -> ClaudeSDKClient:
    client = ClaudeSDKClient(options=build_options(**options_kwargs))
    try:
        await client.connect()
    except Exception:
        try:
            await client.disconnect()
        except Exception:
            pass
        raise
    return client


async def new_client(**options_kwargs) -> ClaudeSDKClient:
    try:
        return await _connect(options_kwargs)
    except Exception as exc:
        # The transcript can be gone (CLI cleanup, or session created on another machine); start fresh under the same id.
        if not options_kwargs.get("started") or MISSING_TRANSCRIPT_MARKER not in str(exc):
            raise
    return await _connect({**options_kwargs, "started": False})


def models_from_server_info(info: dict | None) -> list[dict]:
    """The CLI's own model menu (initialize result), reshaped for Laravel; entries without a value are dropped."""
    out = []
    for m in (info or {}).get("models") or []:
        value = str(m.get("value") or "").strip()
        if not value:
            continue
        out.append({
            "id": value,
            "name": str(m.get("displayName") or value),
            "desc": str(m.get("description") or ""),
            "efforts": [str(e) for e in m.get("supportedEffortLevels") or []],
        })
    return out


async def probe_models(auth_env: dict | None = None) -> list[dict]:
    """Connects a throwaway client without sending a turn, only to read the CLI's model list."""
    kwargs: dict = {
        "cwd": str(config.WORKSPACE_DIR),
        "setting_sources": ["user"],
        "skills": [],
        "tools": [],
        # no MCP servers: the list does not depend on them and they would slow the probe down
        "strict_mcp_config": True,
    }
    if config.CLAUDE_CLI_PATH:
        kwargs["cli_path"] = config.CLAUDE_CLI_PATH
    if auth_env:
        kwargs["env"] = dict(auth_env)
    client = ClaudeSDKClient(options=ClaudeAgentOptions(**kwargs))
    try:
        await client.connect()
        return models_from_server_info(await client.get_server_info())
    finally:
        try:
            await client.disconnect()
        except Exception:
            pass


async def run_turn(client: ClaudeSDKClient, text: str) -> tuple[str, float, dict]:
    """Send one message and return (reply, cost_usd, usage); `usage` is ResultMessage.usage. Raises ClaudeTurnError on is_error."""
    await client.query(text)

    reply = ""
    cost_usd = 0.0
    usage: dict = {}
    got_result = False

    # do not `break` mid-iteration: the SDK docs warn it breaks asyncio cleanup
    async for message in client.receive_response():
        if isinstance(message, ResultMessage):
            got_result = True
            if message.is_error or message.subtype.startswith("error"):
                raise ClaudeTurnError(
                    message.result or "Claude Code CLI reported an error.",
                    cost_usd=float(message.total_cost_usd or 0),
                    budget_exceeded=message.subtype == "error_max_budget_usd",
                )
            reply = message.result or ""
            cost_usd = float(message.total_cost_usd or 0)
            usage = message.usage or {}

    if not got_result:
        raise ClaudeTurnError("No reply from the Claude Code CLI.")

    return reply, cost_usd, usage
