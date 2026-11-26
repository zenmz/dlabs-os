# Widget: System Metrics (`metrics`)

One rail card (CPU, RAM, storage, network) that opens the **System Monitor** window: live and historical charts, per-core load, per-interface throughput, top processes and threshold events. Live data comes from the embedded `metricsd` service over SSE. Read when touching this widget. Widget contract: [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md).

## Layout

| Contents | Notes |
|---|---|
| `widgets/Metrics/manifest.json` + `frontend/` | `main.js`, `surfaces.js`, `OverviewWidget.svelte` (rail), `SystemMonitorApp.svelte` (window), `metricsStore.js`, `metricsFormat.js`, `lang/` |
| `crates/dlabs-metrics/` | The daemon: sampling (`collector.rs`, `net.rs`, `procs.rs`), persistence and events (`recorder.rs`, `store.rs`), HTTP/SSE (`server.rs`), flags (`config.rs`). Embedded by `dlabs-core::start_metrics_service`; also a standalone `metricsd` binary. |
| `crates/dlabs-mcp/src/tools/metrics.rs` | MCP tools `metrics.snapshot` / `metrics.history` / `metrics.events` (HTTP GET to the daemon base given to `register_metrics_tools`) |
| `crates/dlabs-http` `GET /api/metrics/info` | `{ daemon_base }` for the browser (`METRICS_DAEMON_BASE_PUBLIC`, default `http://127.0.0.1:{ports.metrics}`) |

Runtime data: `{data_dir}/daemons/metrics/metrics.sqlite`.

**The browser talks to the daemon directly via SSE** (`metricsStore.js` → `/stream`), not through the core HTTP server. The daemon binds `127.0.0.1:{ports.metrics}` (3030 + profile offset) and reflects CORS only for the workspace origins on `ports.core`.

## Surfaces

| id | kind | Notes |
|---|---|---|
| `overview` | `rail` | 6×6 card: 2×2 `StatTile`s (CPU, RAM, storage, network) with `Sparkline`/`Meter`. The card is a size container: below ~17rem wide the tiles stack, below ~17rem tall the sparklines hide. |
| `system-monitor` | `window` | 980×680, opened from the card. Toolbar with live state + range (`Live`/`1h`/`24h`/`7d`); summary tiles with `Gauge`; cards for CPU (total or per core), memory (RAM + swap), storage, network (interface picker, live only), top processes and events. `Grid cols="auto" min="22rem"`: one column in a narrow window, two or more when wide. |

Both surfaces use `@dlabsos/ui` only; the rail keeps a small layout-only stylesheet for its 2×2 grid. The window id stays `system-monitor`, and the card sets `data-window-source` to it (via `WidgetCard sourceId`) so the window genie-shrinks toward the card.

## One store, two stream modes

All surfaces share **one `metricsStore`** and one `EventSource`:

- The rail runs on the **lean** stream (`/stream`): totals only.
- While a System Monitor window is open, `metrics.requestDetail()` switches the connection to `/stream?detail=1` (per-core, interfaces, top processes). The returned release function switches back. The daemon samples processes only while a detail subscriber exists.
- The store keeps a 60-point client trend (cpu/ram/swap/disk/rx/tx, plus per-interface rx/tx in detail mode), seeded from the daemon ring buffer (`/history`).
- A tab hidden for 30 s closes the stream, which lets the daemon fall back to its 60 s idle cadence; becoming visible re-seeds and reconnects. Reconnects back off 1 → 2 → 5 → 10 s.
- History ranges and events are fetched on demand (`fetchHistory`, `fetchEvents`; events also refresh every 30 s while the window is open).

## Sampling

- **Cadence**: 1 s while SSE subscribers exist, 60 s otherwise. The first subscriber upshifts at once (CPU/network baselines are re-primed); the last one leaving downshifts on the next tick.
- **CPU**: `sysinfo` total and per-core utilization since the previous read.
- **Network**: per-interface counter deltas (`sysinfo`; 64-bit `NET_RT_IFLIST2` counters on macOS) over *physical* interfaces: up, not loopback, with a MAC, not a VLAN sub-interface (`eth0.100`) and not a known virtual prefix (`veth`, `docker`, `br`, `bond`, `utun`, `awdl`, `vEthernet`, …) whose traffic would be counted twice. Flags come from `getifaddrs` on Unix; on Windows `sysinfo` already lists only connected hardware interfaces. The list refreshes every 30 s; interfaces that never carried traffic are omitted; a counter that goes backwards yields 0 for that interval.
- **Processes**: only while a `/stream?detail=1` subscriber exists. Every `-proc-interval` (3 s) all processes are read once; the top 5 by CPU (top-style, 100 = one core) and by RSS are published. `by_cpu` is `null` until a CPU delta exists. Processes the daemon may not inspect (no readable memory, e.g. other users on macOS) are skipped.

## Logging

- **History**: every `-persist-interval` (5 s) the daemon writes one row holding the window's **average and peak**, so short spikes survive downsampling. Retention 7 days. The partial window is written at shutdown.
- **Events**: CPU/RAM/disk ≥ 90 % or swap ≥ 80 % for 60 s (`-alert-sustain`) opens an event; it closes after 30 s below the threshold minus a hysteresis band (10 points, 2 for disk). Rules use sample timestamps, so they work at the 60 s idle cadence too. Ongoing events show as such in the window and in `metrics.events`.
- **Storage** (`PRAGMA user_version` = 2): `samples` (v1 columns plus `cpu_max`, `ram_max`, `swap_*`, `net_rx_bps`, `net_tx_bps`, `net_rx_max`, `net_tx_max`; a v1 database is migrated in place and its rows keep NULL there) and `events` (`metric`, `threshold`, `peak`, `started_at`, `ended_at` NULL while ongoing). Events left open by a previous run are closed at that run's last sample on startup.

## Endpoints (all GET)

| Endpoint | Response |
|---|---|
| `/stream` | **SSE**: latest sample immediately, then every sample; `: ping` heartbeat every 15 s. Lean payload (no per-core, interfaces or processes). |
| `/stream?detail=1` | Same, plus `per_cpu_pct`, `net.ifaces[]` and `procs` (`{ts, count, by_cpu[], by_mem[]}`); enables process sampling. |
| `/snapshot` | Latest full sample (JSON). `503 {"error":"no data yet"}` before the first sample. |
| `/history` | No `?range`: in-memory ring buffer (live, full resolution). With `?range=` (`30m`, `24h`, `7d`, `2w`) and optional `&step=`: SQLite buckets (AVG levels, MAX peaks). Default step ≈ range/300, never finer than the persist cadence, at most 1500 buckets. `400` on a bad range. |
| `/events?range=24h` | Events overlapping the range (default 24h, ongoing included), newest first, max 200. |
| `/info` | `{ model, cores, mount, interval_ms, interfaces[], processes }`. |
| `/healthz` | `ok` (200). |

`Sample` shape (consumed by `metricsStore.js`): `ts`, `cpu_pct`, `per_cpu_pct[]`, `ram`/`swap`/`disk` `{used,total,pct}`, `net {rx_bps, tx_bps, rx_total, tx_total, ifaces[]}`; history rows add `cpu_max`, `ram_max`, `net.rx_max`, `net.tx_max`, and `legacy: true` on buckets made only of v1 rows (swap and network were not recorded then; plot them as gaps).

## Standalone run (dev)

```bash
cargo test -p dlabs-metrics
cargo run -p dlabs-metrics --bin metricsd -- -addr 127.0.0.1:3039 -db /tmp/metrics-dev.sqlite -allow-origin http://127.0.0.1:5799
curl -s 'http://127.0.0.1:3039/history?range=7d' | jq length
curl -sN 'http://127.0.0.1:3039/stream?detail=1'      # per-core, interfaces, processes
```

Flags (`-name value` or `-name=value`): `-addr`, `-allow-origin`, `-interval` (1s), `-idle-interval` (60s), `-history` (120), `-mount` (`/`, `C:\` on Windows), `-db`, `-persist-interval` (5s), `-retention` (168h), `-proc-interval` (3s), `-alert-cpu`/`-alert-ram`/`-alert-disk`/`-alert-swap` (90/90/90/80), `-alert-sustain` (60s).

See also: [`docs/00-reference/40-feature-map.md`](../../docs/00-reference/40-feature-map.md).
