# Widget: System Metrics (`metrics`)

Four system-monitor surfaces (CPU/Storage/Memory rail cards + System Monitor window), live data from the `metricsd` daemon over SSE. Read when touching this widget. Widget contract: [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md).

## Layout (`widgets/Metrics/`)

| Contents | Notes | Git |
|---|---|---|
| `manifest.json` + `MetricsServiceProvider.php` + `Mcp/` | Thin backend: only 2 MCP tools (`metrics.snapshot`/`history`); no routes/migrations | tracked |
| `frontend/` | `main.js`, `WidgetCard.svelte`, `{Metrics,Storage,Memory}Widget.svelte`, `SystemMonitorDetail.svelte`, `metricsStore.js`, `metricsFormat.js` | tracked, required |
| `daemon/metrics/` | Go daemon `metricsd` source + endpoint contract | tracked; see [`daemon/metrics/README.md`](daemon/metrics/README.md) |

Daemon build artifacts: `storage/daemons/metrics/` (gitignored, not in the zip).

**The browser talks to the daemon directly via SSE** (`metricsStore.js` → `/stream`), not through Laravel. The backend only contributes MCP tools so the AI assistant can read metrics (Laravel HTTP GET → daemon `/snapshot` + `/history`; see [`50-mcp-tools.md`](../../docs/00-reference/50-workspace/50-mcp-tools.md)).

## Surfaces

| id | kind | Notes |
|---|---|---|
| `cpu` / `storage` / `memory` | `rail` | Three cards on the top-right rail |
| `system-monitor` | `window` | Opened via `ctx.openWindow` from a rail card; CPU gauge + trend + per-core + RAM + Storage (460×680) |

All four share **one `metricsStore`** (one SSE connection, not four EventSources). State: `{ online, model, cores, cpu, perCpu, ram, swap, disk }`.

- Storage/Memory "Release"/"Free Up" buttons are placeholders (disk/memory actions need security review).
- Genie effect invariant: a rail card that opens a window MUST set `data-window-source` = the window surface id (`WidgetCard sourceId`) so the window shrinks toward its card.

## Port: single source of truth

`metricsStore.js` reads the daemon port from `manifest.daemon.port` (`?? 3030`), the same value `DaemonManager` uses for `-addr`. Change the port only in `manifest.json`.

See also: [`daemon/metrics/README.md`](daemon/metrics/README.md), [`docs/00-reference/40-feature-map.md`](../../docs/00-reference/40-feature-map.md).
