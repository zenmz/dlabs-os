# MCP Tools — the core as MCP server

How the AI assistant (widget `ai-chat`) operates the desktop through MCP tools, and how packages contribute tools. Per-package tool details live in package READMEs.

```
browser → ai-chat guest (WASM) → service::send_message → aichatd (dlabs-agent, in-process) → claude CLI
   claude CLI ──MCP over HTTP (bearer + X-AiChat-Session)──▶ http://127.0.0.1:{ports.core}/mcp/dlabs
```

## Server

- `crates/dlabs-mcp`: JSON-RPC (`initialize`, `ping`, `tools/list`, `tools/call`; notifications answer `202`), `ToolRegistry`, toggles, and the 25 core tools plus the 3 `metrics.*` tools. Tool names, descriptions and schemas are fixed by `crates/dlabs-mcp/fixtures/core_25_tools_snapshot.json`.
- Core tools reach core state only through the `CoreBackend` trait (`crates/dlabs-mcp/src/backend.rs`). `crates/dlabs-http/src/mcp/backend.rs` implements it over the core SQLite tables, the embedded P2P node, the plugin host, and the existing workspace handlers.
- `crates/dlabs-http/src/mcp.rs` mounts `POST /mcp/dlabs` on the core app: loopback peers only, bearer `secrets.mcp_token` (`AICHAT_MCP_TOKEN`, generated on first run; empty = auth skipped).
- Toggles: setting `mcp_tool_toggles` = `{enabled, disabled: [names]}`, read per request; a switched-off tool is neither listed nor callable. `GET/PUT /api/plugins/dsystem/mcp` (same module) lists every registered tool with its group (`core` or the package id) and switch, writes the setting, and returns the client snippets.

## Owner chats and taint

- The ai-chat guest adds `mcp_servers.dlabs` (url + `X-AiChat-Session: <chat id>`) to owner turns only; DChat contact turns go to `isolated-messages`, which accepts no `mcp_servers`.
- The agent runtime (`AgentManager::authorize_mcp`) adds `Authorization: Bearer <token>` to a server pointing at the core's own `/mcp/dlabs`, so no package holds the token.
- Taint per request (`ChatScope`): with the header, the chat is marked when the ai-chat guest reports `peer_data` (`GET /api/ai-chat/{chat}/state`); an unknown or `p2p-*` chat counts as marked. A marked tracked chat is offered only read-only tools and tools that apply the peer rules themselves (`task.create/update`, `workflow.create/advance/attach_artifact`), and what those write carries `p2p_peer_data`. Without the header (the owner's own MCP client) every tool is offered, but sends toward peers (`task.delegate_to_peer`, pairing, workflow assignees) still refuse.
- Reading peer content (`p2p.list_peer_agents`, tasks/workflows carrying peer provenance, `get_desktop_context` with a window title set from content) marks the chat for good through `POST /api/ai-chat/{chat}/peer-data`.
- Package tools receive the calling chat in `_meta` (`dlabs/chat_session`, `dlabs/chat_tainted`), set by the core over whatever the model sent.

## Contributing tools

A package backend exports tools through the WIT `mcp` interface (`list-tools`, `call-tool`), built with the SDK:

```rust
pkg = pkg.mcp_tool_with_schema("dwebenv.health_summary", "...", schema_json, handler);
// read tools and tools that apply the peer rules themselves declare it, or a chat with member data never sees them
pkg = pkg.mcp_tool_annotated("dwebenv.status", "...", schema_json, McpAnnotations { read_only: true, allowed_with_peer_data: false }, handler);
```

The core lists a package's tools the first time a request arrives after it is loaded (`PluginHostManager::list_mcp_tools`), calls them with the package's own permissions (`call_mcp_tool`), drops them when the package is unloaded, and re-lists them after a `PluginChanged` event (install, update, uninstall).

## Guardrails live in the tool

| Tier | Rule |
|---|---|
| READ | Synchronous. |
| HEAVY ACTION | Anything that can hang or is heavy is queued as a package job; the tool returns an `action_id` and a `*.action_status` tool polls it. |
| DESTRUCTIVE | Schema field `confirm:true` is **mandatory**, checked before any side effect. Secrets (e.g. CA private key) are never a tool. |

## Core tools

`desktop.*` (preferences, theme, background in `settings`), `widget.set_position`/`set_size` (`widget_layout` setting), `p2p.*` (CA status, mailbox diagnostics, peer agents, pairing), `system.*` (supervisor health, restart), `task.*` (`workspace_tasks`, delegation over the `dagent` mailbox), `workflow.*` (`workspace_workflows`, relay, artifacts), `workspace.audit_log` (`workspace_activities`), and `get_desktop_context` (plugins, core `projects`, `window_layout`, resolved `widget_layout`, ASCII diagrams). Desktop changes show after a tab reload.

## AiChat tools

Exported by the ai-chat guest (`widgets/AiChat/src/mcp/`): `recall` (read-only; old owner chats in `ai_chat_messages`), and, peer-aware, `agent_list`, `agent_ask_peer`, `agent_invoke`, `agent_request_action`, `agent_results`, `agent_thread` over the core mesh SDK (`/api/sdk/v1/agent-mesh/*`), plus the legacy `ask_peer_agent`. The agent tools answer with an error while the mesh is off and `ask_peer_agent` while it is on. Actions and, in a marked chat, sends toward peers only become owner confirmations (`ai_chat_agent_confirmations`); peer text comes back wrapped between random markers.

## External assistants

`GET /api/plugins/dsystem/mcp` returns the server URL, token, and ready-made snippets, e.g.:

```bash
claude mcp add dlabs http://127.0.0.1:5758/mcp/dlabs --header "Authorization: Bearer <AICHAT_MCP_TOKEN>"
```

## Limits

- Message recall runs on standard indexed queries without SQLite FTS5 (see AiChat widget README).

## Rejected alternatives

- SQLite FTS5 for message recall.
