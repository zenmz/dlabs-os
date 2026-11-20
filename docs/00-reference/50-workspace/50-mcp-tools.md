# MCP Tools — Laravel as MCP Server

How the AI assistant (widget `ai-chat`) operates the desktop through MCP tools, and how packages contribute tools. Per-package tool details live in package READMEs.

Laravel is MCP client and server: `AiChatService` injects its own `dlabs` server plus external endpoints into the daemon, which connects back through the claude CLI.

```
browser → AiChatController → AiChatService::sendMessage → unix socket → aichatd → claude CLI
   claude CLI ──MCP over HTTP (bearer)──▶ http://127.0.0.1:5758/mcp/dlabs (DlabsServer)
                                            tools run plugin PHP (READ sync / ACTION queued)
```

## Server

- `laravel/mcp`; `routes/ai.php`: `Mcp::web('/mcp/dlabs', DlabsServer::class)->middleware('mcp.token')`.
- `app/Mcp/Servers/DlabsServer.php`: pure aggregator; `boot()` fills tools from the registry per request (new plugin appears after `octane:reload`).
- Auth: `app/Http/Middleware/VerifyMcpToken.php` (alias `mcp.token`): bearer `AICHAT_MCP_TOKEN` (`.env`; empty = skipped for dev). Read via `env()`, so it breaks under `config:cache`. URL+token reach the daemon via `config('services.aichatd.mcp_url'|'mcp_token')` → `AiChatService::buildMcpServers()`.

## Contributing tools

`app/Support/McpToolRegistry.php` (singleton bound at the top of `AppServiceProvider::register()`). A package registers in `{Name}ServiceProvider::boot()`:

```php
$this->app->make(McpToolRegistry::class)->register([Mcp\Tools\FooTool::class]);
```

No dependency on any package; an uninstalled package registers nothing. A tool class `extends Laravel\Mcp\Server\Tool` in `plugins|widgets/{Name}/Mcp/Tools/`:

```php
class FooTool extends Tool
{
    protected string $name = 'namespace.name';   // e.g. dwebenv.health_summary
    protected string $description = '...';       // the model reads this
    public function schema(JsonSchema $schema): array { /* optional */ }
    public function handle(Request $request, SomeService $svc): Response  // container-injected
    { return Response::json([...]); }            // or ::text / ::error
}
```

## Guardrails live in the tool

| Tier | Rule |
|---|---|
| READ | Synchronous. |
| HEAVY ACTION | Anything that can hang or is heavy **must be queued**: dispatch a `ShouldQueue` Job, return `action_id`, write the result to `Cache`, poll via `*.action_status` (a synchronous action holds an Octane worker). One Job for many operations (`operation` + `params`) keeps mutations auditable (`DWebEnv/Jobs/DWebEnvOperationJob`, `ProcessActionJob`; [`plugins/DWebEnv/README.md`](../../../plugins/DWebEnv/README.md)). Queue `database`, launchd worker `com.dlabs.server-test-queue` ([runtime paths](../30-runtime-paths.md)). |
| DESTRUCTIVE | Schema field `confirm:true` is **mandatory**, checked in `handle()` BEFORE dispatch (else error, no side effect). Secrets (e.g. CA private key) are never a tool. |

## Dynamic load

- New sessions: install/uninstall runs `octane:reload` (`app/Support/PluginLifecycle.php::steps()`).
- Live sessions: `PluginLifecycle::rebuild()` dispatches `App\Events\PluginChanged` → `widgets/AiChat/Listeners/InvalidateSessionsOnPluginChange` → aichatd `POST /v1/invalidate` → next turn reconnects (via `resume`) with a fresh tool list. Event = core, listener = widget.

## Active tools

Not enumerated (derived per request from `McpToolRegistry`). Per package: scan `Mcp/Tools/` + package README. **Core tools** (`app/Mcp/Tools/`, registered in `AppServiceProvider::boot()`): `desktop.*` (`get_preferences` READ; `set_theme`/`set_background` light ACTION writing `Setting`), `widget.set_position`/`widget.set_size`, installed-package inventory (`DesktopListPackagesTool`).

Desktop background/theme live in `Setting` + `GET/PUT /api/desktop-preferences/{background,theme}` (CSRF-exempt), not localStorage (unreachable from MCP); changes show after a tab reload.

### `get_desktop_context` (AiChat widget)

- Windows from `Setting` `window_layout` (`App\Support\WindowLayout`, written by `windowStore.js`): server-authoritative, with position/size/z-index; read-only (AI cannot move/close windows).
- Widget grid (`widgets.grid` + `widgets.layout`, `App\Support\WidgetLayout::resolveAll()`) is read here; writes stay in the core widget tools.
- `diagrams` (`GetDesktopContextTool::buildDiagrams()` + `DesktopAsciiRenderer`): `windows` (`render()`), `widgets` (24×14 grid, `renderFull()`), `full` (both; widgets always on the bottom layer, grid coords converted to window pixel space), ending with a `[dock, not opened: ...]` text line of unopened plugin slugs (a list, never invented coordinates). Empty keys are omitted.

## File map

| File | Role |
|---|---|
| `routes/ai.php` | endpoint registration |
| `app/Mcp/Servers/DlabsServer.php` | aggregator |
| `app/Support/McpToolRegistry.php` | registry |
| `app/Support/McpToggleStore.php` | on/off toggles for tools/servers |
| `app/Http/Middleware/VerifyMcpToken.php` | bearer auth |
| `app/Events/PluginChanged.php` | install/uninstall signal |
| `app/Mcp/Tools/Desktop*Tool.php` | core tools |
| `plugins/DSystem/README.md` | MCP management API (`GET/PUT /api/plugins/dsystem/mcp`), panel with config export |
| `app/Http/Controllers/Workspace/DesktopPreferencesController.php` | background/theme endpoints |

## External assistants

```bash
claude mcp add dlabs http://127.0.0.1:5758/mcp/dlabs --header "Authorization: Bearer <AICHAT_MCP_TOKEN>"
```

Cursor/Windsurf/Antigravity: `{ "mcpServers": { "dlabs": { "url": "http://127.0.0.1:5758/mcp/dlabs", "headers": { "Authorization": "Bearer <AICHAT_MCP_TOKEN>" } } } }`. Both are generated by `GET /api/plugins/dsystem/mcp`.

## Limits

- A turn holds 1 Octane worker and each MCP call borrows another (nested). FrankenPHP worker mode is a **fixed** pool: `--workers` in `com.dlabs.server-test.plist`, currently 8.
- Message recall runs on standard indexed queries without SQLite FTS5 (see AiChat widget README).

## Rejected alternatives

- SQLite FTS5 for message recall.
