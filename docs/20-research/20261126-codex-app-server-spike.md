# Codex CLI (`codex app-server`) spike

How `codex-cli` 0.145.0 behaves when driven by a program through `codex app-server` (JSON-RPC over stdio), measured on 26 Nov 2026 with real turns on a ChatGPT `free` account. Input for the Codex driver in [`00-reference/55-agent-providers.md`](../00-reference/55-agent-providers.md). The protocol schema comes from `codex app-server generate-json-schema --out DIR` (add `--experimental` for experimental fields).

## Protocol

- JSON-RPC lines over stdio; the `jsonrpc` field is accepted. The handshake is `initialize {clientInfo, capabilities}` followed by the `initialized` notification.
- Client requests used: `thread/start`, `thread/resume {threadId}`, `turn/start {threadId, input, effort, model}`, `turn/interrupt {threadId, turnId}`, `model/list`, `account/read`, `mcpServerStatus/list`, `skills/list`, `plugin/installed`.
- `thread/start` takes `cwd`, `model`, `approvalPolicy` (`untrusted|on-request|never` or a granular object), `approvalsReviewer` (`user|auto_review|guardian_subagent`), `sandbox` (`read-only|workspace-write|danger-full-access`), `developerInstructions`, `baseInstructions` and `config` (per-thread config overrides, e.g. `mcp_servers`). `dynamicTools` (client-side tools answered through `item/tool/call`) exists only in the experimental API.
- Notifications: `item/started`, `item/completed` (`agentMessage.text`, `commandExecution`, `fileChange`, `mcpToolCall`), `thread/tokenUsage/updated` (tokens only), `turn/completed` (`turn.status` `completed|failed|interrupted`, `turn.error`). **No cost field.**

## Results

| Need | Result |
|---|---|
| Instructions | `developerInstructions` applied |
| Resume | `thread/resume` from a new process restores the conversation; an unknown id fails with "no rollout found" |
| Interrupt | `turn/interrupt` → `turn.status: interrupted` within 0.01 s |
| File change | `item/fileChange/requestApproval` before every write; `decline` leaves no file, `accept` writes it |
| Shell command | `item/commandExecution/requestApproval` for a non-trusted command; `decline` runs nothing |
| MCP over HTTP | `config.mcp_servers.{name} = {url, bearer_token_env_var}` per thread works; every tool call asks `mcpServer/elicitation/request` (`_meta.codex_approval_kind: mcp_tool_call`, `serverName`), answered `{action: accept\|decline\|cancel}` |
| Reads | `cat` ran without a request (`commandActions` type `read`): reads are not gated |
| Models | `model/list` returns the account's catalog (`gpt-5.6-terra`, `gpt-5.6-luna` on `free`); a model from the user's config outside that catalog fails the turn with `model_not_found` |

## The user's `~/.codex` is not a safe home

- `~/.codex/rules/*.rules` (`prefix_rule(..., decision="allow")`) let matching commands run without a request and outside the sandbox: with an `allow` rule for `curl`, `curl https://example.com` succeeded under `sandbox: read-only`.
- Installed plugins (for example Gmail through the `codex_apps` MCP server), user MCP servers, skills, `AGENTS.md` and memories load into every thread; `config.mcp_servers` adds servers but does not remove the user's.
- `approvalsReviewer: user` on the thread overrides a configured reviewer, so approvals do reach the client.
- An empty `CODEX_HOME` starts clean: no MCP servers, plugins, rules or memories, only Codex's bundled skills. It needs its own `codex login`; `account/read` answers `{account: null, requiresOpenaiAuth: true}` until then.

## Consequences for the driver

- Codex runs only with `CODEX_HOME` set to its own directory; without a login there it is unavailable.
- Proven on app-server: `RESUME`, `INTERRUPT`, `SYSTEM_PROMPT`, `WRITE_GUARD` (file and command approvals), MCP approval per server. Not proven: `TOOL_ALLOWLIST` for reads, `NO_NETWORK_TOOLS` in a clean home, `BUDGET_CAP`, `COST_REPORTING`.
- The clean-home checks (network blocked in the sandbox, no rules) were not run: the account could not log in to a second home.

## Sources

- [Python and TypeScript SDKs (openai/codex)](https://zread.ai/openai/codex/23-python-and-typescript-sdks)
- [codex-rs/app-server README](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md)
