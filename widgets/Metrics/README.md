# Widget: System Metrics (`metrics`)

Empat surface pemantau sistem (CPU/Storage/Memory + window System Monitor), data live dari
daemon `metricsd` via SSE. README ini = **dokumen paket** widget ini (ikut `widget:pack`).
Untuk *cara kerja sistem widget secara umum* (kontrak `mountSurface`, `ctx`, lifecycle)
lihat kontrak platform: [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md).

## Peta paket (`widgets/Metrics/`, satu folder)

| Isi | Keterangan | Git |
|---|---|---|
| `manifest.json` + `MetricsServiceProvider.php` + `Mcp/` | Backend TIPIS — cuma 2 tool MCP (`metrics.snapshot`/`history`), tak ada route/migration | tracked |
| `frontend/` | `main.js`, `WidgetCard.svelte`, `{Metrics,Storage,Memory}Widget.svelte`, `SystemMonitorDetail.svelte`, `metricsStore.js`, `metricsFormat.js` | tracked, wajib |
| `daemon/metrics/` | Source daemon Go `metricsd` + kontrak endpoint | tracked — lihat [`daemon/metrics/README.md`](daemon/metrics/README.md) |

Seluruhnya ikut `widget:pack` sebagai satu folder; artefak build daemon tinggal di
`storage/daemons/metrics/` (per-mesin, gitignored) dan tak pernah ikut zip.

**Browser tetap bicara langsung ke daemon via SSE** (`metricsStore.js` → `/stream`), tak lewat
Laravel — itu jalur utama widget, tak berubah. `widgets/Metrics/` HANYA menyumbang tool MCP
supaya asisten AI juga bisa baca metrics (HTTP GET Laravel → daemon `/snapshot`+`/history`,
lihat [`docs/00-reference/50-workspace/50-mcp-tools.md`](../../docs/00-reference/50-workspace/50-mcp-tools.md)).
Artefak runtime daemon (binary, sqlite) di `storage/daemons/metrics/` (gitignored).

## Surface

| id | kind | Catatan |
|---|---|---|
| `cpu` / `storage` / `memory` | `rail` | Tiga kartu di rail kanan-atas |
| `system-monitor` | `window` | Dibuka via `ctx.openWindow` dari kartu rail; CPU gauge + tren + per-core + RAM + Storage (460×680) |

Keempatnya berbagi **satu `metricsStore`** (satu koneksi SSE dipakai bareng, bukan empat
EventSource ke daemon yang sama). State: `{ online, model, cores, cpu, perCpu, ram, swap, disk }`.

> Kartu Storage/Memory punya tombol placeholder ("Release"/"Free Up") yang **belum fungsional** —
> aksi disk/mem butuh review keamanan (mesin production).

> Invarian genie effect: kartu rail yang membuka window HARUS set `data-window-source` = id
> surface window (`WidgetCard sourceId`), supaya window mengecil ke arah kartunya.

## Port = satu sumber kebenaran

`metricsStore.js` membaca port daemon dari `manifest.daemon.port` (`?? 3030`) — **sama** dengan
yang dipakai `DaemonManager` saat generate plist (`-addr :port`). Ubah port cukup di
`manifest.json`, frontend & daemon ikut otomatis.

## Lihat juga

- Kontrak sistem widget (platform): [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md)
- Daemon `metricsd` (endpoint + flag): [`daemon/metrics/README.md`](daemon/metrics/README.md)
- Peta fitur metrics lintas layer: [`docs/00-reference/40-feature-map.md`](../../docs/00-reference/40-feature-map.md)
