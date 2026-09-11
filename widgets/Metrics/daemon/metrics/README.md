# metricsd

Daemon Go untuk widget System Metrics (`resources/js/widgets/metrics/`). Proses terpisah
yang men-sampling CPU/RAM/disk tiap detik, menyimpan ke SQLite ring buffer, dan menstream
ke browser via **SSE langsung** — beda dari `aichatd` yang cuma diakses dari Laravel lewat
Unix socket. Browser connect langsung ke daemon ini (CORS `*`).

## Lokasi & lifecycle

Milik widget `metrics`, dijalankan `drunnerd` (bukan Supervisor, bukan launchd):

- **Source** (folder ini): `daemons/metrics/` (`main.go`, `collector.go`, `store.go`, tracked, ikut `widget:pack`).
- **Artefak runtime**: `storage/daemons/metrics/` (gitignored) — binary `metricsd` + `metrics.sqlite`.
- **Dibangun** `php artisan daemon:sync`: membaca blok `"daemon"` di
  `resources/js/widgets/metrics/manifest.json` (runtime `go`) lalu `go build` ke
  `{RUNTIME}/metricsd`. Dipicu otomatis oleh `widget:install`, `bin/install.sh`,
  `RebuildAssetsJob`.
- **Dijalankan** `drunnerd`, yang menemukan unit ini dari manifest yang sama —
  `drunnerd status|restart|logs metrics`. Log: `storage/logs/drunner/metrics*.log`.

## Flag (di-set lewat `manifest.daemon.program`)

| Flag | Default | Arti |
|---|---|---|
| `-addr` | `127.0.0.1:3030` | listen address (port = `manifest.daemon.port`, dibaca juga oleh frontend) |
| `-interval` | `1s` | cadence sampling saat ada subscriber |
| `-idle-interval` | `60s` | cadence saat tak ada subscriber (hemat daya) |
| `-history` | `120` | ukuran ring buffer in-memory |
| `-mount` | `/` | mountpoint disk yang dipantau |
| `-db` | `storage/metrics.sqlite` | path SQLite persistence |
| `-persist-interval` | `15s` | cadence tulis ke DB |
| `-retention` | `168h` | jendela retensi data |

Port di-listen eksplisit sebelum serve → **fail-loud** kalau port sudah dipakai.

## Kontrak endpoint (semua CORS `*`, GET)

| Endpoint | Balasan |
|---|---|
| `GET /stream` | **SSE** (`text/event-stream`) — kirim snapshot terkini langsung, lalu tiap sample. Jalur utama widget. |
| `GET /snapshot` | Sample terkini (JSON). `503` kalau belum ada data. |
| `GET /history` | Tanpa `?range` → ring buffer in-memory (live, resolusi penuh). Dengan `?range=<dur>&step=<dur>` → query SQLite + downsample. |
| `GET /info` | Metadata statis `{ model, cores }` (dibaca sekali, di-cache seumur proses). |
| `GET /healthz` | `ok` (200). |

Bentuk `Sample` (dikonsumsi `metricsStore.js`): field CPU total + `per_cpu_pct[]`, RAM, swap, disk.

## Jalan manual (dev, tanpa runner)

```bash
cd daemons/metrics
go build -o ../../storage/daemons/metrics/metricsd .
../../storage/daemons/metrics/metricsd -addr 127.0.0.1:3030 -db ../../storage/daemons/metrics/metrics.sqlite
curl -s http://127.0.0.1:3030/healthz      # → ok
curl -s http://127.0.0.1:3030/snapshot | jq
```

Di produksi dijalankan `drunnerd`. Kontrak sistem daemon (blok manifest, token
`{ROOT}`/`{SOURCE}`/`{RUNTIME}`/`{PORT}`, `daemon:sync`): [`docs/00-reference/50-workspace/20-widgets.md § Daemon widget`](../../../../docs/00-reference/50-workspace/20-widgets.md#daemon-widget-blok-manifest-daemon).
