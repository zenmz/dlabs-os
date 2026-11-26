# Plugin: DSystem (`dsystem`)

Package manager UI (macOS System Settings style): install/uninstall workspace widgets and plugins visually, plus the updater panel. Built on the `pack`/`install`/`uninstall` CLI and `PluginPackager`. Read when touching this package; platform rules: [`10-plugins.md`](../../docs/00-reference/50-workspace/10-plugins.md), [`50-mcp-tools.md`](../../docs/00-reference/50-workspace/50-mcp-tools.md).

## Layout

Package root: Laravel backend + `manifest.json` + `DSystemServiceProvider`; `frontend/`: Svelte (`main.js` → `App.svelte` + `api.js`).

## Backend

| Part | Contents |
|---|---|
| `DSystemServiceProvider.php` | `loadRoutesFrom`; registers MCP tools in `McpToolRegistry` |
| `routes.php` | `/api/plugins/dsystem/*`: `GET items` (with `sdk`/`permissions`), `POST inspect` (manifest, SDK verdict, labelled permissions, `new` on upgrade; nothing written), `POST install`, `POST uninstall`, `GET rebuild/status`, `GET updates`, `GET updates/{name}`, `PUT updates/settings`, `POST updates/apply` |
| `Http/Controllers/DSystemController.php` | List items; install from `.zip` upload (widget/plugin auto-detected from manifest `surfaces`); uninstall (confirm + `--purge` option) |
| `Support/DSystemInventory.php` | **Source of truth for the installed list**: scans `plugins/*/manifest.json` (plugins) + `widgets/{Name}/frontend/*/manifest.json` (widgets; backend optional via `backend` field). DSystem itself is `removable:false` |
| `Jobs/RebuildAssetsJob.php` | Full rebuild after every action: `composer dump-autoload` + `npm run build` + `migrate` + `octane:reload` (+ `daemon:sync` when needed), queue `default`; UI polls `GET rebuild/status` |
| `Mcp/Tools/` | `ListItemsTool` (READ), `RebuildStatusTool` (READ), `UninstallTool` (destructive, confirm required) |

**Node bin in the queue worker:** `RebuildAssetsJob` needs `npm`/`node`, but the launchd queue worker's PATH has no nvm. Resolved via `config/dsystem.php` (`node_bin`, env `DSYSTEM_NODE_BIN`; null = auto-detect latest `~/.nvm/versions/node/<latest>/bin`).

## Frontend

`main.js` → `App.svelte`; `api.js` wraps `/api/plugins/dsystem/*`. UI: installed list, uninstall (confirm via `ctx.ui.confirm` + `--purge` option), `.zip` upload → `inspect` → permission dialog (`components/PermissionReview.svelte`) → install, rebuild indicator.

### Updates panel (`components/UpdatePanel.svelte`)

Auto-update toggle, per-clone git status table, incoming commits, check and apply buttons.
- Rows render from a repo list that never touches git, then each row asks for its own status (per-row spinner, not one spinner blocking the screen during `git fetch` of ~20 repos).
- Toggle off does **not** disable the Apply button; only the scheduled path is gated.
- Skipped repos are shown with the reason, not hidden ("uncommitted changes" is the normal state on a working machine).
- Logic belongs to core (`app/Support/Updater/`, see [`docs/00-reference/80-updates.md`](../../docs/00-reference/80-updates.md)). Removing DSystem removes the screen; `update:check`/`update:apply` keep working.

## Dependency boundary

Depends on core only via `PluginPackager`, `PluginManager`/`WidgetManager`, and the `Setting` model. Removing DSystem removes the UI; the `plugin:*`/`widget:*` CLI keeps working.

See also: [`10-plugins.md`](../../docs/00-reference/50-workspace/10-plugins.md), [`20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md).
