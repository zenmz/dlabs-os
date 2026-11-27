# Antigravity CLI (`agy`) spike

What `agy` 1.5.16 (ACP server 1.5.17) does when driven by a program, measured on 25 Nov 2026 with real turns. Input for the provider drivers in [`00-reference/55-agent-providers.md`](../00-reference/55-agent-providers.md); transcripts in `widgets/AiChat/daemon/ai-chat/tests/fixtures/agy/` (`record.py` replays the probes).

## Print mode

- `agy -p TEXT --output-format json` answers one object: `conversation_id`, `status` (`SUCCESS`/`ERROR`), `response`, `duration_seconds`, `num_turns`, `usage {input_tokens, output_tokens, thinking_tokens, cache_read_tokens, total_tokens}`. **No cost field.**
- `--output-format stream-json`: `init` (model, cwd, permission_mode, tool list), `step_update` with `text_delta`, `result` (same as json).
- `--conversation <id>` resumes from a new process (the model recalled a code word).
- Not logged in: `status: ERROR`, `error: "authentication failed or timed out"`, and stderr prints a Google OAuth URL while the process waits; a caller must time out.

## ACP (`agy acp`, JSON-RPC over stdio)

| Need | Result |
|---|---|
| `initialize` | `loadSession`, `sessionCapabilities {resume, close, load, list}`, `_meta.antigravity.systemPrompt.append: true`; no `mcpCapabilities` advertised |
| Models | `session/new` lists ids (e.g. `gemini-3.8-flash-medium`); `session/set_config_option` `model` takes a family (`gemini-3.8-flash`) and `thought_level` `low|medium|high|xhigh`; `mode` `default|accept-edits|auto|plan` |
| System prompt | `session/new` `_meta.antigravity.systemPrompt.append` is applied (persona held, also after `session/load`) |
| MCP over HTTP | `mcpServers: [{type: http, name, url, headers}]` works; tools appear as `mcp_{server}_{tool}` |
| Resume | `session/load` from a new process restores the conversation and persona; it replays history as `session/update` before answering |
| Cancel | `session/cancel` notification → `stopReason: cancelled` within the second |
| Usage | `session/prompt` answers `usage {inputTokens, outputTokens, cachedReadTokens, thoughtTokens, totalTokens}`; **no cost** |

## Permissions

- With the user's `toolPermission: always-proceed`, a file write happened **without** `session/request_permission`.
- `--app-data-dir {dir}` (relative to `~/.gemini`) with its own `settings.json` keeps the Google login (credentials live in `~/.gemini`) and gets its own `brain/`, `implicit/` and conversations, so the user's memory is not loaded.
  - `request-review`: a write asks `session/request_permission` (`toolCall {name: write_file, kind: edit, locations, content diff}`, options `allow`/`deny`); answering `deny` leaves no file. MCP tool calls ask too.
  - `strict`: also `run_command` (`kind: execute`, the agent put `curl` inside it) and `read_file` (`kind: read`) ask; `search_web` failed at once without asking.
- Tool names differ by mode: over ACP a write is `write_file` and an edit `edit_file`; print mode's tool list names them `write_to_file` and `replace_file_content`.
- Built-in tools include `run_command`, `read_url_content`, `search_web`, browser tools, `generate_image`, subagents. Whether every network tool is blocked or gated under `strict` is **not proven**.

## Consequences for the driver

- Drive `agy` through ACP, one `agy acp --app-data-dir agy-dlabsos --disable-telemetry` process, with `settings.json` `{"toolPermission": "strict"}` written by the driver, so every tool call reaches the permission callback.
- Proven capabilities: `RESUME`, `INTERRUPT`, `SYSTEM_PROMPT` (append), `WRITE_GUARD`, `TOOL_ALLOWLIST` (via the callback), `NO_USER_CONTEXT` (own app data dir).
- Not proven or absent: `NO_NETWORK_TOOLS`, `BUDGET_CAP`, `COST_REPORTING`, `CALLER_SESSION_ID` (agy mints the id), `SCOPED_MCP_ONLY` (user-level MCP config of the separate app dir is empty, but not enforced). agy therefore does not answer isolated agent-mesh requests.
- Windows binary name not observed (no Windows host in the spike).
