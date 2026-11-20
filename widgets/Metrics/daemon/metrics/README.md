# metricsd

Go daemon for the System Metrics widget (`widgets/Metrics/`). Samples CPU/RAM/disk every second, keeps a SQLite ring buffer, streams to the browser over **direct SSE** (CORS `*`). Read when changing the daemon, its flags, or endpoints.

## Location & lifecycle

Owned by the `metrics` widget, run by `drunnerd` (not Supervisor, not launchd):

- **Source** (this folder): `widgets/Metrics/daemon/metrics/` (`main.go`, `collector.go`, `store.go`).
- **Runtime artifacts**: `storage/daemons/metrics/` (gitignored): `metricsd` binary + `metrics.sqlite`.
- **Built** by `php artisan daemon:sync`: reads the `"daemon"` block in `widgets/Metrics/manifest.json` (runtime `go`), then `go build` to `{RUNTIME}/metricsd` (also triggered by `widget:install`, `bin/install.sh`, `RebuildAssetsJob`).
- **Run** by `drunnerd`, which discovers the unit from the same manifest: `drunnerd status|restart|logs metrics`. Log: `storage/logs/drunner/metrics*.log`.

## Flags (set via `manifest.daemon.program`)

| Flag | Default | Meaning |
|---|---|---|
| `-addr` | `127.0.0.1:3030` | listen address (port = `manifest.daemon.port`, also read by the frontend) |
| `-interval` | `1s` | sampling cadence while subscribers exist |
| `-idle-interval` | `60s` | cadence with no subscribers (saves power) |
| `-history` | `120` | in-memory ring buffer size |
| `-mount` | `/` | monitored disk mountpoint |
| `-db` | `storage/metrics.sqlite` | SQLite persistence path |
| `-persist-interval` | `15s` | DB write cadence |
| `-retention` | `168h` | data retention window |

The port is bound explicitly before serving, so a busy port **fails loudly**.

## Endpoints (all GET, CORS `*`)

| Endpoint | Response |
|---|---|
| `GET /stream` | **SSE** (`text/event-stream`): latest snapshot immediately, then every sample. Main widget path. |
| `GET /snapshot` | Latest sample (JSON). `503` if no data yet. |
| `GET /history` | No `?range`: in-memory ring buffer (live, full resolution). With `?range=<dur>&step=<dur>`: SQLite query + downsample. |
| `GET /info` | Static metadata `{ model, cores }` (read once, cached for the process lifetime). |
| `GET /healthz` | `ok` (200). |

`Sample` shape (consumed by `metricsStore.js`): total CPU + `per_cpu_pct[]`, RAM, swap, disk.

## Manual run (dev, no runner)

```bash
cd widgets/Metrics/daemon/metrics
go build -o ../../../../storage/daemons/metrics/metricsd .
../../../../storage/daemons/metrics/metricsd -addr 127.0.0.1:3030 -db ../../../../storage/daemons/metrics/metrics.sqlite
curl -s http://127.0.0.1:3030/healthz      # → ok
curl -s http://127.0.0.1:3030/snapshot | jq
```

Daemon manifest contract (block, tokens `{ROOT}`/`{SOURCE}`/`{RUNTIME}`/`{PORT}`, `daemon:sync`): [`20-widgets.md § Daemon widget`](../../../../docs/00-reference/50-workspace/20-widgets.md#daemon-widget-blok-manifest-daemon).
