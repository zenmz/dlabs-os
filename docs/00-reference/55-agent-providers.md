# Agent providers (Claude, Antigravity, Codex)

Which agent CLI answers an AI Chat turn and what each one is trusted with. Read this before adding a provider or changing how the AiChat widget talks to `aichatd`. Evidence for agy: [`20-research/20261126-agy-cli-spike.md`](../20-research/20261126-agy-cli-spike.md); for Codex: [`20261126-codex-app-server-spike.md`](../20-research/20261126-codex-app-server-spike.md).

## Pieces

| Piece | Role |
|---|---|
| `crates/dlabs-core/src/services/ai_config_service.rs` | `PROVIDERS = [claude, agy, codex]`, labels, binary detection (`binary_path`), settings `ai.default_provider`, `ai.isolated_provider`, `ai.providers.{p}.{default_model,models,binary_path}`, `provider_status()` with `reason` |
| `widgets/AiChat/src/{service,routes}.rs` | locks a chat's `provider` when it is created, sends `provider` + `resume_handle` for non-Claude turns, stores the returned handle in `ai_chat_sessions.provider_session_id` |
| `crates/dlabs-agent` (`aichatd`) | one `ProviderDriver` per CLI: `provider/claude.rs`, `provider/agy.rs`, `provider/codex.rs`; `provider/service.rs` holds the health report and the session pool |
| `crates/dlabs-agent/src/provider/{mod.rs,policy.rs}` | shared contracts: `Cap`, `SessionSpec`, `ProviderTurn`, `TurnError`/`TurnCode`, `require`, `isolated_ok`, tool-name policy |
| Package daemons | may drive a non-Claude CLI through the same crate; the tools they give the agent are served as a loopback MCP server (`McpHttp`) instead of an in-process server |

Binary lookup is `crates/dlabs-agent/src/provider/binaries.rs` (install dirs of npm/bun/volta/asdf/nvm/fnm and Homebrew, then `PATH`); a provider's configured `binary_path` wins.

## Capabilities

| Capability | Claude | agy | Codex |
|---|---|---|---|
| `resume` (across daemon restarts) | yes | yes (`session/load`) | claimed, unverified (`exec resume`) |
| `interrupt` | yes | yes (`session/cancel`) | yes (kill) |
| `system_prompt` | yes (replace) | yes (append, `_meta.antigravity.systemPrompt`) | no (first message) |
| `write_guard` (refuse a file change inside the turn) | PreToolUse hook | permission callback | no |
| `tool_allowlist` | yes | permission callback + `policy::allows` | no (sandbox only) |
| `no_user_context` | yes (isolated mode) | yes (own app data dir) | no |
| `scoped_mcp_only`, `no_network_tools`, `budget_cap`, `cost_reporting` | yes | no | no |

`/healthz` reports each provider with `available`, `reason` (why it cannot run now), `binary`, `isolated_ok`, `capabilities` and `experimental`. `available` is `reason == null`. Codex is `experimental`: the driver runs `codex exec`, while the measured behaviour is `codex app-server`.

## Rules

- **A chat keeps its provider.** New owner chats use `ai.default_provider`; a chat that has run a turn keeps its provider when the default changes, one that never ran follows the new default. One-shot prompts (Greeting, DSpec generator) follow the default and get no tools when it is not Claude.
- **No write tools without a write guard.** A provider without `write_guard` always gets the read-only `PEER_DATA_TOOLS`, also in a clean chat, and `aichatd` refuses `peer_state_url` for it (`capability_missing`).
- **Peers are answered only with all isolation guarantees** (`ISOLATED_REQUIRED`): otherwise `aichatd` answers 422 `isolation_unsupported`. Today only Claude qualifies.
- **Provider refusals carry the reason.** `/v1/models` and `/v1/messages` answer 503 `{error: reason, code: "provider_unavailable"}` when `unavailable_reason()` is set, so the chat shows the login hint instead of a bare failure.

## agy specifics

- One `agy acp --app-data-dir agy-dlabsos --disable-telemetry` process per session. The driver writes `~/.gemini/agy-dlabsos/settings.json` as exactly `{"toolPermission":"strict"}` and refuses a turn when it changed, because the user's own `toolPermission` (often `always-proceed`) skips the permission callback. The Google login is shared through `~/.gemini`; memory and conversations are not.
- `policy::allows` decides by tool **name**: reads, writes (`write_file`/`edit_file`, `write_to_file`/`replace_file_content`, `sed_file`), commands and web tools map to the neutral names (`Read`, `Write`, `Edit`, `Bash`, `Glob`, `Grep`, `WebFetch`, `WebSearch`); MCP tools pass only for servers in the session (`mcp_{server}_{tool}`); planning tools (`update_steps`, `finish`) pass; every other name is refused whatever `kind` agy reports. Writes and commands also ask the write guard.
- A non-internal tool that completes without our approval fails the turn and closes the session. Prompts starting with `/` are refused, since agy's slash commands act outside this policy.
- Model ids from `agy models` (`gemini-3.8-flash-medium`) split into the `model` family and `thought_level`.
- No cost is reported: turns answer `cost_known: false` and count 0 toward the daily caps.

## Codex specifics

- Codex runs only with its own home: `DLABS_CODEX_HOME` when set, else `~/.codex-dlabsos` (`provider/codex.rs::HOME_DIR`, `AiConfigService::CODEX_HOME`). Every turn exports `CODEX_HOME`, applied after the process env, the driver env and the session env, so the user's `~/.codex` is never read: its execpolicy rules could run commands such as `curl` unsandboxed, and its plugins, MCP servers and memories would load into every thread.
- Without `<home>/auth.json` Codex is unavailable: `/healthz` answers `available: false` with a `reason` naming the home, turns answer `provider_unavailable`, `AiConfigService::provider_status()` reports `reason: needs_own_login`, DCode's heartbeat drops `codex`, and the AiChat widget refuses the turn before any daemon call.
- Log in once: `CODEX_HOME=~/.codex-dlabsos codex login`. Copying `~/.codex/auth.json` instead makes two homes share one refresh token, and a rotation in one signs the other out.
- `codex exec` runs with `--ignore-rules`, so neither user nor project execpolicy `.rules` files apply.
- Models offered to a ChatGPT account are its `model/list` catalog; a model outside it fails the turn.

## aichatd contract

Requests (`/v1/sessions/{id}/messages`, `/isolated-messages`) accept `provider` (`claude|agy|codex`, default `claude`) and `resume_handle`; `/messages` also `ephemeral` (close a non-Claude session after the turn). Responses add `provider`, `resume_handle`, `cost_known`.

Errors carry `code`: `provider_unavailable` 503, `auth` 503, `capability_missing` 422, `isolation_unsupported` 422, `provider_conflict` 409 (the session key is live under another provider), `timeout` 504, `cancelled` 409, `cli` 500. `GET /v1/models?provider=agy` lists that CLI's models.

Owner turns still run inside the HTTP request, so a turn longer than the host's 30 s HTTP capability fails. Background turns are not implemented yet; when they land, the request will answer 202 and the result will be polled.
