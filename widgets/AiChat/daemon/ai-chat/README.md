# aichatd

Persistent Python daemon for the AI Chat widget (`widgets/AiChat/`) using `claude_agent_sdk` (`ClaudeSDKClient`): one CLI process stays alive across turns of a session. Read when changing the daemon, its auth, or its endpoints.

Called ONLY from Laravel (`AiChatService::sendMessage()`) over loopback TCP `127.0.0.1:{PORT}` (`port` in `widgets/AiChat/manifest.json`); **never directly from the browser**.

## Auth

- Primary: the **macOS Claude login** (Keychain item `Claude Code-credentials`, from a global `claude login`). Works as long as the daemon is a process that does not fork() and is spawned from the launchd chain (here: launchd → `drunnerd` → `aichatd`).
- Fallback: `CLAUDE_CODE_OAUTH_TOKEN` in `.env` (from `claude setup-token`; billed to the existing Pro/Max subscription, not separate API billing). Used only after the CLI fails to READ the Keychain credential; the turn is then retried once. Mechanism and why the token must not sit in the process env: `auth.py`.
- Active mode: `GET /healthz` (`auth`). Switching to the fallback writes a `WARNING` to the daemon log.
- The daemon env must contain `USER` (`claude` finds the Keychain item via `security find-generic-password -a <account>`; `drunnerd` builds child env from scratch). `auth.py` injects it; if missing: `Not logged in · Please run /login` despite a healthy login.

## Location & lifecycle

- Source: `widgets/AiChat/daemon/ai-chat/`; runtime (`.venv/`): `storage/daemons/ai-chat/` (gitignored).
- Built by `php artisan daemon:sync` from the `"daemon"` block in `widgets/AiChat/manifest.json` (also via `widget:install`, `bin/install.sh` STEP 9.6, `RebuildAssetsJob`).
- Run by `drunnerd`: `drunnerd status|restart|logs ai-chat`. Log: `storage/logs/drunner/ai-chat*.log`.

## Setup

```bash
cd widgets/AiChat/daemon/ai-chat
cp .env.example .env   # CLAUDE_CODE_OAUTH_TOKEN optional: empty = macOS login only, no fallback
php artisan daemon:sync   # from project root
```

Manual dev run (not in `composer run dev`): create the venv at `storage/daemons/ai-chat/.venv`, `pip install -r requirements.txt`, then `uvicorn main:app --host 127.0.0.1 --port 3037 --reload`.

## Endpoints

### `POST /v1/sessions/{claude_session_id}/messages`

Request:
```json
{ "text": "message body", "started": false, "model": "sonnet", "effort": "high",
  "append_prompt": null, "mcp_servers": null, "cwd": null, "tools": null }
```

- `started`: `false` for the first message (assigns a new `claude_session_id`), `true` to resume the transcript (= `AiChatSession.started`).
- `model`: short alias (`fable`/`opus`/`sonnet`/`haiku`) or full model ID. Empty/null = default.
- `effort`: `low`/`medium`/`high`/`xhigh`/`max`, optional.
- `append_prompt`: system prompt assembled by Laravel (persona, instructions, memory); `null` = CLI preset default.
- `mcp_servers`: MCP servers `{name: {type, url, headers}}`; `null` = none from Laravel.
- `cwd`, `tools`: override working folder and built-in tool set; `tools: []` = no built-in tools at all, `null` = assistant default (Read/Write/Edit).
- Fields outside this list (including `isolated`) are rejected with `422`.
- Changing `model`/`effort`/`cwd`/`tools` on a live session triggers a reconnect; `append_prompt` and `mcp_servers` apply only when the client is created.

### `POST /v1/sessions/{claude_session_id}/isolated-messages`

Session that answers P2P contacts (isolated container; policy in [`widgets/AiChat/README.md`](../../README.md#p2p-contact-path-isolated-session-container)). Request is only:
```json
{ "text": "message body", "started": false, "append_prompt": "contact persona",
  "scoped_mcp": { "url": "http://127.0.0.1:5758/mcp/agent", "token": "…" } }
```
`scoped_mcp` is optional (agent-mesh answers for a capability with scoped tools): the URL must be plain `http` on loopback ending in `/mcp/agent` (else `422`); it becomes the session's only MCP server (`scope`, bearer token), with `allowedTools = ["mcp__scope"]`. A new token for the same session reconnects the client. Any other field (`model`, `effort`, `tools`, `cwd`, `mcp_servers`, ...) is rejected `422`. Enforced by the daemon (`claude_client.build_options(isolated=True)`, guarded by `tests/test_isolated.py`):

- `--tools ""` (no built-in tools) and `--strict-mcp-config`, with no `--mcp-config` except the one `scoped_mcp` server, so user-level MCP (`~/.claude.json`, claude.ai connectors) is not loaded.
- Empty `--setting-sources=` and empty skills.
- `--restricted` + `--permission-mode default`; no `--dangerously-skip-permissions`, no `bypassPermissions` (the CLI rejects restricted + bypass). `--restricted` makes the CLI refuse `@file` outside cwd.
- cwd = `contact/` folder next to `WORKSPACE_DIR` (not the workspace holding `MEMORY.md`/`PERSONA.md`), emptied every time a client is created; client creation fails if the folder cannot be emptied.
- env `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` and `CLAUDE_CODE_DISABLE_CLAUDE_MDS=1`.
- Model = `AICHATD_ISOLATED_MODEL` (default `haiku`), no effort, `--max-budget-usd` = `AICHATD_ISOLATED_MAX_BUDGET_USD` (default `0.05`); both come only from the daemon `.env`, a request cannot change them. Whether the budget is per turn or per client process is up to the CLI; past it the CLI error is forwarded as `422`.
- One `claude_session_id` is bound to one mode while its session entry lives in this process (until evicted/restart): using an isolated session via `/messages` or vice versa returns `409`.

An old daemon answers `404` (Laravel never falls back to the tool-enabled path). `text` arrives already wrapped by Laravel; the daemon does not filter it.

Success (200):
```json
{ "reply": "Claude's reply text", "cost_usd": 0.0123 }
```

Owner sessions may also send `peer_state_url` on `/messages`: plain `http` on loopback with path `/api/ai-chat/{session}/state` (else `422`). With it the client gets a PreToolUse hook on `Write|Edit|MultiEdit|NotebookEdit` that GETs the URL (2 s timeout) before each write and denies it when `peer_data` is true or the call fails.

Failure (non-2xx):
```json
{ "error": "clear error message" }
```
- `422`: invalid body, or the Claude CLI reported an error processing this turn. A failed turn adds `"cost_usd"` (what it still cost) and `"budget_exceeded"` (`true` when the CLI stopped at `--max-budget-usd`, result subtype `error_max_budget_usd`).
- `409`: session already live in the other mode (isolated vs normal).
- `503`: `claude` binary not found on the system.
- `500`: any other unexpected error.

### `GET /v1/models`
```json
{ "models": [ { "id": "opus", "name": "Opus", "desc": "Opus 4.8 · Best for everyday, complex tasks", "efforts": ["low","medium","high","xhigh","max"] } ] }
```
The Claude CLI's own model menu, read from its initialize result (`ClaudeSDKClient.get_server_info()["models"]`) by a throwaway client that never sends a turn. Cached in process until `/v1/invalidate` or a restart; an empty answer is not cached. `502` if the CLI could not be started, `503` without a `claude` binary.

### `GET /healthz`
```json
{ "status": "ok", "claude_cli": "/opt/homebrew/bin/claude", "active_sessions": 2,
  "auth": "keychain", "fallback_token_configured": false, "features": ["isolated", "models"] }
```
`features` is informational; the gate for the contact path is the existence of the `isolated-messages` route. `claude_cli` is `null` if the binary was not found at startup: the daemon stays up, but every message POST answers `503`.

## Automated test

```bash
storage/daemons/ai-chat/.venv/bin/python widgets/AiChat/daemon/ai-chat/tests/test_isolated.py
storage/daemons/ai-chat/.venv/bin/python widgets/AiChat/daemon/ai-chat/tests/test_models.py
```
Checks isolated-mode CLI options and argv, both route schemas, and the `409` mode conflict with a fake client, without running `claude`. Also runs under `pytest` if installed.

## Manual test via curl

```bash
BASE=http://127.0.0.1:3037   # port from widgets/AiChat/manifest.json
curl -s "$BASE/healthz" | jq
SID=$(uuidgen)
curl -s -X POST "$BASE/v1/sessions/$SID/messages" -H 'Content-Type: application/json' \
  -d '{"text":"Halo, ini test pertama","started":false,"model":"sonnet"}' | jq
# repeat with "started": true on the SAME SID; Claude must remember the first message
```

## Why loopback TCP

Reachable from any service manager (launchd, systemd, Task Scheduler) with no code difference; Unix sockets have no native Windows equivalent. Bound to loopback only, called only by Laravel.
