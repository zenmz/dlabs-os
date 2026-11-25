# Research Spike: Agent Runtime (`dlabs-agent`)

Snapshot: 2026-11-24.
Task: P2.6 Agent Runtime spike evaluating headless Claude Code CLI integration, MCP routing, session persistence/resumption, turn cancellation, Keychain credential resolution, and direct Anthropic Messages API fallback driver.

## 1. Headless Claude Code CLI Invocations

The installed Claude Code CLI (`2.1.328` at `/Users/zen/.local/bin/claude`) supports non-interactive execution with stream JSON protocols:

```bash
claude -p --verbose \
  --output-format stream-json \
  --input-format stream-json \
  --include-partial-messages \
  --mcp-config <config-json-or-path> \
  --session-id <uuid> \
  [--resume <uuid>]
```

### Key Findings
1. **`--verbose` is mandatory:** When `--print` (`-p`) is used with `--output-format=stream-json`, the CLI strictly requires `--verbose`. Without `--verbose`, the CLI exits immediately with code 1 (`Error: When using --print, --output-format=stream-json requires --verbose`).
2. **Stream Protocol:**
   - Input format: Stdin receives line-delimited JSON objects:
     `{"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": "..."}]}}`
   - Output format: Stdout emits line-delimited JSON events:
     - Lifecycle/Hooks: `{"type":"system", "subtype":"hook_started", ...}`, `{"type":"system", "subtype":"init", ...}`
     - Assistant blocks: `{"type":"assistant", "message": {"content": [{"type": "text", "text": "..."}], ...}}`
     - Tool calls: `{"type":"tool_use", ...}` / `{"type":"assistant", "message": {"content": [{"type":"tool_use", "id": "...", "name": "...", "input": {...}}]}}`
     - Tool results: `{"type":"tool_result", ...}`
     - Results / Errors: `{"type":"result", "subtype":"success"|"error", "is_error": bool, "result": "...", "total_cost_usd": float, "usage": {...}}`
3. **Session Resumption:**
   - Creating session: `--session-id <uuid>` assigns an explicit session ID.
   - Resuming session: `--resume <uuid>` resumes the transcript of an existing session.

## 2. MCP Server Configuration (`/mcp/dlabs`)

The CLI accepts `--mcp-config` with either a path to a JSON configuration file or an inline JSON object string:

```json
{
  "mcpServers": {
    "dlabs": {
      "type": "http",
      "url": "http://127.0.0.1:3034/mcp"
    }
  }
}
```

Combined with `--strict-mcp-config`, the CLI isolates tool exposure strictly to configured MCP servers (such as DApps Core MCP at `/mcp/dlabs`), preventing unwanted global user tools or conflicting plugins from leaking into workspace agent sessions.

## 3. macOS Keychain Credentials and Subprocess Environment

1. **Subprocess Environment Isolation:**
   - On macOS, Claude Code resolves OAuth tokens from the system Keychain (`generic-password "Claude Code-credentials"`).
   - In low-privilege or minimal subprocess environments (such as those created by process supervisors), `USER` and `HOME` may not be populated. The CLI determines the Keychain account using `USER`.
   - If `USER` is absent, the CLI immediately fails with `"Not logged in"`.
   - Spawning from Rust: `tokio::process::Command` uses `posix_spawn` on macOS, which maintains proper XPC connectivity to `securityd` provided `USER` and `HOME` are explicitly passed or inherited.
2. **Fallback Token:**
   - In headless VPS nodes, Docker containers, or when Keychain credentials expire (`OAuth session expired and could not be refreshed`), an API key or fallback token (`CLAUDE_CODE_OAUTH_TOKEN` / `ANTHROPIC_API_KEY`) is utilized.

## 4. Turn Cancellation

1. **Child Process Interruption:**
   - For CLI-driven turns, cancellation is accomplished by sending `SIGINT` (or `SIGTERM` / `kill()` on child abort).
   - The CLI terminates child subtasks cleanly without hanging.
2. **Token-level cancellation in Rust:**
   - Implemented via `tokio_util::sync::CancellationToken`.
   - When a cancellation token is triggered, the runner drops or signals the process / HTTP stream, immediately halting downstream processing and emitting `AgentEvent::Done { cancelled: true }`.

## 5. Anthropic Messages API Fallback Driver Architecture

When the CLI is not installed, lacks credentials, or runs in a constrained cloud/container environment:
1. **Fallback Driver:** Direct calls to `POST https://api.anthropic.com/v1/messages` with streaming enabled (`"stream": true`).
2. **Headers:**
   - `x-api-key: <key>`
   - `anthropic-version: 2023-06-01`
   - `content-type: application/json`
3. **SSE Event Stream:**
   - `message_start`
   - `content_block_start` (`text` or `tool_use`)
   - `content_block_delta` (`text_delta`, `input_json_delta`)
   - `content_block_stop`
   - `message_delta` (stop_reason, usage)
   - `message_stop`
4. **Tool Execution Loop:**
   - In API mode, when a `tool_use` block is received, `dlabs-agent` invokes the registered tool callback (or loopback MCP client), generates `tool_result`, and appends it to the turn history before requesting the next turn.

## Conclusion

The spike confirms:
- Headless `claude` CLI execution is fully viable using `--print --verbose --output-format stream-json --input-format stream-json`.
- The direct Anthropic Messages API provides an exact 1:1 fallback driver for streaming tokens and tool calls.
- `dlabs-agent` can unify both drivers under a common `AgentDriver` trait exposing identical `AgentSession` semantics and `AgentEvent` streams.
