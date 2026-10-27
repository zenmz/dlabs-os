# Sistem Widget

> Bagian dari [Workspace & Sistem Plugin](README.md). Widget = **surface desktop persisten** yang auto-mount saat desktop load. Beda dari [plugin](10-plugins.md) (app dock yang dilaunch manual).

Widget = **surface desktop persisten** yang di-mount otomatis saat desktop load (bukan app dock yang dilaunch manual). Beda dari plugin: plugin muncul di dock & dibuka jadi window; widget adalah kartu rail / panel overlay / window bawaan yang jadi bagian permanen desktop. Sejak 2026-07-16 tiap widget = **paket mandiri** yang bisa di-share & di-pack, paralel dengan sistem plugin.

## Struktur paket widget

Satu widget = **satu folder**, isinya sama persis dengan isi `.zip`-nya.

```
widgets/{Nama}/
├── manifest.json                     # { slug, name, backend, icon?, apiBase?, daemon?, surfaces: [...] }
├── README.md                         # dokumen paket, ikut widget:pack
├── {Nama}ServiceProvider.php         # OPSIONAL — hanya kalau butuh route/service (mis. AiChat)
├── routes.php · Http/ · Services/ · Jobs/ · Models/ · database/migrations/
├── frontend/                         # WAJIB
│   ├── main.js                       # export surfaces + mountSurface(id, container, ctx) + unmountSurface(id)
│   └── *.svelte / *.js               # komponen + store milik widget (self-contained, import lokal)
└── daemon/{slugDaemon}/              # OPSIONAL — source daemon kalau manifest punya blok "daemon"
    ├── *.go / *.py / …               # tracked di git, portable, ikut widget:pack
    ├── go.mod|requirements.txt
    └── README.md · .env(.example)    # kontrak endpoint + secret daemon
```

> **Satu folder, tapi tetap tiga siklus hidup.** Frontend (wajib) + backend Laravel (opsional, di-scan `WidgetManager`) + source daemon (opsional, dibangun `DaemonManager`, dijalankan `drunnerd`). Artefak build & runtime daemon **bukan** di dalam paket melainkan di `storage/daemons/{slugDaemon}` (gitignored, per-mesin) — lihat [Daemon widget](#daemon-widget-blok-manifest-daemon) di bawah.

- **Manifest** ada di **akar paket**, sejajar dengan plugin. `surfaces`: array `{ id, kind, order?, title?, width?, height?, grid? }`, `kind` ∈ `rail` (kartu, dulu khusus rail kanan-atas) · `overlay` (panel bebas, mis. greeting/ai-chat) · `window` (dibuka via `ctx.openWindow`, mis. system-monitor). Field `backend` menyebut nama folder paket (PascalCase) — dipakai installer untuk tahu folder mana yang ditulis; `apiBase` opsional (base URL API widget).
- **`grid?: { colSpan, rowSpan, minColSpan?, minRowSpan? }`** (opsional, default `{1,1}`) — HANYA untuk surface `rail`/`overlay`. `colSpan`/`rowSpan` = ukuran DEFAULT (dipakai kalau widget belum pernah di-resize) — sifat bawaan widget, ikut manifest & `widget:pack`. `minColSpan`/`minRowSpan` (opsional, fallback ke `colSpan`/`rowSpan` sendiri kalau tak diisi) = batas kecil resize; widget TANPA `min*` efektif tidak resizable (default == minimum, tak ada ruang mengecil) — begitu cara kartu rail metrics sengaja tidak dapat resize handle. **Beda dari posisi & ukuran-tersimpan** (kolom/baris/`colSpan`/`rowSpan` AKTUAL tempat widget berada) yang BUKAN definisi statis — itu preferensi user runtime, lihat [Grid desktop widget](#grid-desktop-widget-rail--overlay) di bawah.
- **Satu paket bisa punya banyak surface**: paket `metrics` = 3 kartu rail (CPU/Storage/Memory) + 1 window (System Monitor), semua berbagi satu `metricsStore` (satu koneksi SSE).

## Kontrak frontend (`main.js`)

```js
export const surfaces = [{ id: 'cpu', kind: 'rail', order: 1 }, /* ... */];
export function mountSurface(surfaceId, container, ctx) { /* mount(Component, {target: container, props:{ctx}}) */ }
export function unmountSurface(surfaceId) { /* unmount instance yang disimpan di scope modul */ }
```

`ctx` (dirakit `kernel/widgetContext.js`) = `{ args, window, openWindow, theme, ui, p2p, license, apiBase, t, i18n }`:
- `args` — args saat surface `window` lahir (salinan beku, sama seperti `ctx.args` plugin); `null` di rail/overlay atau bila tak ada.
- `window` — chrome window (`setStatus`, `inspector`, `onArgs`, `close`, `setArgs`) hanya untuk surface `window`; `null` di rail/overlay. Lihat [Chrome window](00-desktop-kernel.md#chrome-window-footer--inspector-ctxwindow).
- `openWindow(opts)` — buka window (mis. kartu rail metrics buka window System Monitor). **Memutus** import langsung ke `kernel/windowStore.js`.
- `theme` — store subscribe-able `resolvedTheme` (bukan snapshot). Untuk styling cukup `var(--dlabsos-*)` yang inherit dari `body[data-theme]`; `ctx.theme` hanya untuk logika JS.
- `ui` — `{ confirm, dialog }`, sama seperti plugin (lihat [Dialog & konfirmasi](00-desktop-kernel.md#dialog--konfirmasi-ctxui)).
- `p2p` — SDK P2P bersama (`kernel/p2p/client.js`), lihat [`70-p2p/`](70-p2p/README.md).
- `license` — `{ status(productId), require(productId, opts?), refresh(productId), onChange(productId, cb), openMarket(productId) }` (`kernel/license/client.js`) — cek entitlement fitur-tier sendiri. Loader gating manifest `license.required` (lihat [`60-licensing/`](../60-licensing/README.md)) sudah dicek SEBELUM `mountSurface` dipanggil; field ini untuk widget yang mau cek entitlement TAMBAHAN di dalam kodenya sendiri (mis. fitur premium parsial).
- `apiBase` — dari field manifest `apiBase` (mis. ai-chat: `/api/ai-chat`); `null` untuk widget tanpa backend.
- `t` / `i18n` — `t` = `scopedT(slug)` terikat namespace widget; `i18n` = `{ locale, availableLocales, setLocale }` (`setLocale` versi persist ke server, sejajar plugin) — lihat [`90-i18n.md`](90-i18n.md).

Kernel: `WidgetHost.svelte` (dipakai `Desktop.svelte`) render surface rail/overlay & panggil `mountSurface`; surface `window` didaftarkan ke `Window.svelte` via `findWindowSurface()` (menggantikan `BUILTIN_LOADERS` lama). **Kernel tak pernah meng-import komponen widget spesifik** — semua lewat registry glob.

> Invarian genie effect: kartu rail yang membuka window HARUS set `data-window-source` = id surface window (lihat `WidgetCard sourceId`), supaya window mengecil ke arah kartunya, bukan fallback ke dock.

## Grid desktop widget (rail & overlay)

Sejak 2026-07-19, semua surface `rail` + `overlay` ditata dalam **grid virtual 24 kolom x 14 baris** yang membentang seluruh desktop (`WidgetHost.svelte`, `position:fixed; inset:0; display:grid`) — bukan lagi strip rail fixed di kanan-atas + `position:fixed` hardcode per widget overlay. User bisa men-drag widget ke sel manapun via grip handle (muncul on-hover di pojok tiap widget); surface `overlay` (ai-chat, greeting) juga bisa di-**resize** via 8 handle di tepi/pojok (pola sama `Window.svelte`). Posisi & ukuran dipersist server-side sehingga konsisten lintas browser dan bisa dibaca/diatur lewat MCP tool (AI chat).

- **`.grid-slot` STRETCH mengisi persis `colSpan × rowSpan`** (bukan lagi shrink-to-content) — setiap widget (`WidgetCard.svelte` metrics, `AiChat.svelte`, `Greeting.svelte`) WAJIB fluid (`width:100%; height:100%`), bukan `width` fixed rem. Ini krusial: ukuran render widget harus selalu SAMA PERSIS dengan reservasi grid-nya, supaya deteksi tabrakan (lihat poin anti-overlap) akurat terhadap apa yang benar-benar terlihat di layar.
- **Ukuran = bagian data posisi yang tersimpan** — entry `Setting` key `widget_layout` berbentuk map `{"slug:id": {"col","row","colSpan","rowSpan"}}` (`app/Support/WidgetLayout.php`). `colSpan`/`rowSpan` di manifest `grid` cuma DEFAULT + MINIMUM (lihat field manifest di atas) — begitu widget di-resize, ukuran aktualnya jadi preferensi per-instance yang tersimpan, menimpa default manifest. `widgetLayoutStore.js::layoutFor(key, surface, layout)` meng-gabungkan: field yang tersimpan menang, field yang belum ada jatuh ke default manifest/posisi default.
- **Resize HANYA untuk `kind:'overlay'`** — kartu rail metrics tidak dapat handle resize sama sekali (di template `WidgetHost.svelte`, blok resize handle dibungkus `{#if s.kind === 'overlay'}`). Manifest metrics sengaja tidak declare `minColSpan/minRowSpan` (default == minimum secara implisit → tak ada ruang resize walau HTML handle-nya ditambahkan di masa depan).
- **Anti-overlap: cari slot kosong terdekat** — `findFreeSlot(target, span, others)` (`widgetLayoutStore.js`) melakukan ring/spiral search menjauh dari target (jarak Chebyshev 0,1,2,...) sampai ketemu posisi yang tak bentrok widget lain (`rectsOverlap`). Dipanggil di `stopDrag()` (setelah clamp) dan `stopResize()` (setelah clamp ke `minColSpan/minRowSpan`, resize yang akan bentrok DIPERKECIL bertahap dulu sebelum jatuh ke pencarian slot). Fallback kalau grid benar-benar penuh (tak ada slot bebas): izinkan overlap apa adanya, drpd widget "macet" tak bisa diletakkan di mana pun.
- **Default posisi direnggangkan** — fallback per-`kind` di `layoutFor()`: rail auto-flow kolom kanan urut `order` dengan jeda 1 baris antar kartu, overlay pakai posisi legacy hardcode per surface id dengan buffer dari rail & dari overlay lain — supaya kondisi baru-install (Setting kosong) sudah bebas overlap tanpa perlu `findFreeSlot`.
- **Endpoint**: `GET/PUT /api/widget-layout` (`WidgetLayoutController`), pola persis `DockOrderController` — `show()` baca Setting, `update()` validasi tiap field (`col`,`row`,`colSpan`,`rowSpan`) sebagai **opsional per-entry** (`sometimes`, bukan `required`) karena entry BOLEH parsial (mis. `widget.set_size` cuma menulis `colSpan`/`rowSpan` untuk widget yang belum pernah di-drag). Key `"slug:id"` **tidak** di-whitelist ketat terhadap manifest (backend PHP buta terhadap `manifest.json` widget); entry milik widget yang sudah dicopot otomatis diabaikan frontend, dan `WidgetLayout::remove($slug)` dipanggil `widget:uninstall` untuk memangkas entry-nya dari DB.
- **MCP tool** (`app/Mcp/Tools/`, registrasi core di `AppServiceProvider::boot()`, sejajar `DesktopSetBackgroundTool`): `widget.get_layout` (baca layout apa adanya), `widget.set_position` (`{key,col,row}`, **merge** bukan replace — colSpan/rowSpan tersimpan tak ikut hilang), `widget.set_size` (`{key,colSpan,rowSpan}`, merge serupa). Efek baru terlihat browser setelah reload.
- **Store frontend**: `resources/js/kernel/desktop/widgetLayoutStore.js` — pola persis `dockStore.js` (server-side murni, tanpa localStorage): `loadWidgetLayout()`/`saveWidgetLayout(key, patch)` (merge partial ke entry existing, optimistic write, silent-fail) + helper `layoutFor`/`spanFor`/`minSpanFor`/`clampToGrid`/`rectsOverlap`/`findFreeSlot`.

## Backend widget (opsional)

`widgets/WidgetManager.php` (mirror `PluginManager`) men-scan `widgets/*/{Nama}ServiceProvider.php` dan auto-register dari `AppServiceProvider::register()`. Tiga bentuk backend widget:

- **Pure-frontend** — tak punya folder `widgets/` sama sekali; manifest tanpa field `"backend"`.
- **Backend tipis** — cuma menyumbang tool MCP (HTTP GET ke daemon localhost, tanpa route/migration); manifest butuh field `"backend": "{Nama}"` supaya ikut ter-pack/copot.
- **Backend penuh** — route + migration + model sendiri.

Detail per widget ada di README paketnya. Ketergantungan widget→core yang wajar tetap boleh (mis. sebuah `Service` widget pakai `App\Services\AiConfigService`) — **core 0-dependency balik ke widget** (acid test: hapus folder `widgets/{Nama}` → core tetap boot, route widget itu hilang, sisanya jalan).

> **Konvensi docs paket.** Dokumen ini = **kontrak platform** (cara sistem widget bekerja), **tidak** mengenumerasi widget konkret. Detail *isi satu paket* (surface, route, model, alur widget tertentu) tinggal di **README paket** masing-masing — `widgets/{Nama}/README.md` — yang **ikut `widget:pack`** sehingga berdiri sendiri saat di-share, sejajar dengan README daemon di `daemon/{slugDaemon}/README.md`. Pola yang sama berlaku untuk plugin (`plugins/{Nama}/README.md`). Lihat aturan di [`00-naming-convention.md`](../../00-naming-convention.md).

## Daemon widget (blok manifest `daemon`)

Paket yang butuh proses persisten sendiri mendeklarasikannya lewat blok `"daemon"` di `manifest.json`. Yang menjalankan dan mengawasinya: **`drunnerd`** (`daemons/drunner/`), yang memindai manifest sendiri — kontrak unit lengkap beserta batasnya ada di [`../35-process-runner.md`](../35-process-runner.md). Halaman ini menjelaskan sisi paketnya: apa yang ditulis di manifest, dan apa yang dilakukan `daemon:sync`.

Supervisor **tetap** dipakai untuk proses per-project DWebEnv; di mesin host tak ada daemon DLabsOS di dalamnya — **kecuali di image Docker uji**, lihat catatan di bawah.

> **Jalur khusus image Docker (`Dockerfile` di root + `.deploy/docker/supervisord.conf`).** `DaemonManager` 100% hardcoded ke `launchctl`/macOS, dan `drunnerd` belum dipasang di image itu. Karena itu daemon di image uji dibuild di stage Docker tersendiri lalu dijalankan lewat entri Supervisor, **di luar kontrak `daemon:sync`** di atas: `[program:p2pd]`, `[program:p2plisten]`, `[program:metricsd]`, `[program:aichatd]`, `[program:termd]`, `[program:dcode-agent]` (pola sama seperti `octane`/`queue`). Karena `gopsutil` di dalam container hanya membaca metrik cgroup, data yang tampil adalah metrik **container**, bukan host fisik — trade-off yang diterima khusus untuk image uji ini. `ai-chat` tetap di-omit sepenuhnya dari image Docker (butuh binary `claude` CLI + token).

> **Daemon boleh dimiliki widget, plugin, atau CORE.** `DaemonManager::discover()` men-scan **tiga** glob manifest: `widgets/*/manifest.json`, `plugins/*/manifest.json`, dan `daemons/*/manifest.json` — yang terakhir untuk **daemon core tanpa paket pemilik** (kernel P2P `p2pd`: `daemons/p2p/manifest.json`, `kind:"core"`, selalu hidup, tak bisa di-uninstall). Bentuk blok `"daemon"` sama persis di ketiganya. Yang berbeda cuma letak source-nya, dan itu diturunkan dari **letak manifest**, bukan dari slug: daemon paket di `{paket}/daemon/{slugDaemon}`, daemon core di folder manifestnya sendiri. `storage/daemons/{slugDaemon}` tetap slug-based untuk keduanya. Semua konvensi di bawah = **satu-satunya** rumah kontrak daemon; berlaku sama untuk ketiganya. `runtime` yang dipakai: `go`, `python`, `rust`.

### Konvensi lokasi

| Apa | Di mana | Git |
|---|---|---|
| **Source** daemon | `{paket}/daemon/{slugDaemon}/` (mis. `widgets/Metrics/daemon/metrics`, `plugins/DCode/daemon/dcode-agent`) | tracked, ikut `widget:pack` |
| **Artefak build & runtime** (binary Go, `.venv` Python, unix socket, sqlite) | `storage/daemons/{slugDaemon}/` | gitignored, per-mesin |
| **Log** stdout/stderr | `storage/logs/drunner/{slug}[-error].log` | gitignored — ditulis & dirotasi runner |

Tidak ada artefak perantara antara manifest dan proses yang berjalan: runner membaca manifest, dan itu yang dijalankannya.

Di mesin yang **tak** punya runner (instalasi baru, CI, image Docker), `DaemonManager::renderPlist()` menulis plist `com.dlabs.server-test.daemon.{slug}` ke `~/Library/LaunchAgents/` dan launchd yang menjalankannya. Karena itu substitusi token di kedua pembaca harus setara, dan kesetaraannya ditegakkan `daemons/drunner/fixture/setara-plist-proof.sh`.

### Field blok `daemon`

```jsonc
"daemon": {
  "name": "metricsd",              // nama tampil (opsional)
  "runtime": "go",                 // "go" | "python" — informatif, langkah build ada di "build"
  "build": [                       // perintah build, cwd = {SOURCE}, di-skip kalau "ready" sudah ada
    "go build -ldflags=\"-s -w\" -o {RUNTIME}/metricsd ."
  ],
  "ready": "{RUNTIME}/metricsd",   // artefak penanda "sudah ter-build" (guard idempoten)
  "port": 3030,                    // opsional — juga jadi token {PORT}; frontend baca ini (metricsStore.js), bukan hardcode
  "socket": "{RUNTIME}/x.sock",    // opsional — juga jadi token {SOCKET}
  "program": [ "{RUNTIME}/metricsd", "-addr", "127.0.0.1:{PORT}", "-db", "{RUNTIME}/metrics.sqlite" ],
  "health": "http://127.0.0.1:{PORT}/healthz",  // opsional
  "cwd": "{SOURCE}",               // opsional, default {SOURCE}
  "env": { "LARAVEL_ROOT": "{ROOT}" }          // opsional
}
// Kebijakan restart/backoff/crashloop/requires/health terstruktur/log:
// lihat 00-reference/35-process-runner.md — semuanya opsional, bawaannya
// menyamai perilaku plist launchd.
```

**Token yang disubstitusi** di `build`, `ready`, `program`, `cwd`, `env`, dan `health`: `{ROOT}`=`base_path()` · `{SOURCE}`=source daemon (paket: `{paket}/daemon/{slugDaemon}`; core: folder manifestnya) · `{RUNTIME}`=`storage/daemons/{slugDaemon}` · `{HOME}` · `{UID}` · `{PORT}` · `{SOCKET}`. Dua yang terakhir diambil dari `port`/`socket` blok itu sendiri — gunanya menulis satu nilai lalu memakainya di argv dan health sekaligus; tiga angka port yang ditulis terpisah cepat atau lambat berbeda, dan health yang menunjuk port salah melaporkan daemon sehat sebagai mati. Token yang tak dikenal **dibiarkan utuh**. Contoh nyata: `widgets/Metrics/manifest.json` (runtime `go`, port 3030) & `widgets/AiChat/manifest.json` (runtime `python`, socket + env `LARAVEL_ROOT`).

> **Satu paket bisa punya LEBIH DARI SATU daemon.** Blok `"daemon"` (singular) cuma menampung satu entri, dikunci ke slug PLUGIN/WIDGET pemiliknya sendiri — tak cukup kalau satu paket butuh daemon kedua yang independen (mis. plugin DCode: `"daemon"` = `termd` lama, TAPI juga butuh `dcode-agent` baru, Fase 3). Solusinya blok **`"daemons"`** (jamak, array config) berdampingan dengan `"daemon"` — tiap entri array WAJIB punya field `"name"` sendiri yang jadi **slug daemon itu sendiri** (bukan slug paket pemiliknya), dipakai identik ke semua `tokens()`/path (`daemons/{name}`, `storage/daemons/{name}`). Contoh: `plugins/DCode/manifest.json` punya keduanya sekaligus:
> ```jsonc
> "daemon": { "name": "termd", "runtime": "go", ... },
> "daemons": [
>   { "name": "dcode-agent", "runtime": "python", "build": [...], "ready": "...", "program": [...], "cwd": "{SOURCE}" }
> ]
> ```
> `DaemonManager::discover()` men-scan keduanya per manifest — sepenuhnya backward-compatible, paket yang cuma punya `"daemon"` tunggal (metricsd/aichatd/termd) tak perlu berubah apa pun.

### `php artisan daemon:sync`

`daemon:sync {--slug=} {--purge} {--dry-run} {--abaikan-runner}` **idempoten**:

1. Scan ketiga glob manifest → yang punya blok `daemon`/`daemons`.
2. **Build** artefak kalau `ready` belum ada (`go build` / `python -m venv` + `pip install`), cwd = `{SOURCE}`. Ini berlaku untuk **semua** slug, termasuk yang dipegang runner — artefaknya tetap harus ada. Unit tanpa langkah `build` dilewati tanpa menuntut folder source ada sama sekali (mis. oneshot yang cuma menjalankan `php artisan`).
3. **Suruh runner `POST /reload`**, lalu tanya `GET /units` slug mana yang dipegangnya. Urutannya mengikat: paket yang baru dipasang belum dikenal runner sampai ia diminta membaca ulang, dan PHP yang bertanya lebih dulu akan menyimpulkan slug itu bebas lalu menulis plist untuknya — sejak itu runner melihat plist tersebut dan menolak menjalankannya selamanya.
4. Untuk slug yang **tidak** dipegang runner: generate plist + `launchctl bootstrap`, dan orphan sweep (`bootout` + hapus plist, + artefak kalau `--purge`).

Kalau runner **terpasang tapi diam**, sync berhenti dengan galat alih-alih menebak — diam-diam menulis plist untuk daemon yang sudah hidup berarti salinan kedua yang menunggu login berikutnya. Pelariannya `--abaikan-runner`. Di mesin tanpa runner sama sekali, sync bekerja seperti biasa.

`--dry-run` tidak menyentuh `launchctl` **dan tidak menulis berkas apa pun**. `--slug=` membatasi ke satu paket (dipakai lifecycle install/uninstall).

### Lifecycle otomatis

Jarang dipanggil manual — dipicu otomatis:

- **`widget:pack`** membungkus folder paket apa adanya, jadi `daemon/{slugDaemon}/` ikut tanpa perlakuan khusus — termasuk paket yang punya LEBIH DARI SATU daemon (mis. DCode: `dcode` + `dcode-agent`).
- **`widget:install`** mengekstrak satu folder paket **lalu memanggil `daemon:sync` otomatis** (build artefak; runner yang menjalankannya, tanpa langkah manual).
- **`widget:uninstall`** menghapus folder paket (source daemon ikut) **lalu** memanggil `daemon:sync --purge`; runner menghentikan unit yang manifestnya lenyap.
- **`RebuildAssetsJob`** (jalur UI DSystem) punya step "Sinkronkan runner" = `php artisan daemon:sync`.
- **`bin/install.sh`** STEP 9.6 = `php artisan daemon:sync` (+ bootstrap secret `widgets/AiChat/daemon/ai-chat/.env`).

## Manifest field `license` (opsional, informational only)

```json
{
  "slug": "example",
  "license": { "product_id": "widget:example", "required": true, "trial": { "days": 14 } }
}
```

Sama konvensi dengan [plugin](10-plugins.md#manifest-field-license-opsional-informational-only)
— lihat [`60-licensing/`](../60-licensing/README.md) (DMarket Licensing, Fase 5).
Field opsional, widget tanpa `license` tetap free. **Belum ada
consumer/enforcement**: `widgetLoader.js` cuma mengambil eksplisit
`slug/name/surfaces/apiBase` dari manifest saat ini — field `license` akan
lolos tak terpakai sampai loader gating dibangun (next-step). Backend widget
(`widgets/{Nama}/routes.php`, kalau ada) bisa pakai middleware
`RequireLicense` (alias `license`) secara manual, independen dari field
manifest ini.

## Widget terpasang

Dokumen ini **tidak** mengenumerasi widget konkret (inti 0-dependency ke widget; enumerasi
manual = sumber drift). **Daftar widget terpasang** = scan `widgets/{Nama}/frontend/*/manifest.json`
(field `slug`/`surfaces`/`backend?`/`daemon?`) — sumber kebenarannya, juga dipakai registry
`widgetLoader.js`. Detail tiap paket ada di README-nya: `widgets/{Nama}/README.md`
(ikut `widget:pack`); daemon punya README sendiri di `daemon/{slugDaemon}/README.md`; backend widget
opsional di-scan `WidgetManager` dari `widgets/*`. Menambah widget baru → buat README
paketnya, jangan tambah baris ke dokumen ini.

## Pack / install / uninstall widget

Istilah baku: **pack** (bungkus jadi `.zip`), **install** (pasang dari `.zip`), **uninstall** (copot dari instalasi ini).

- `php artisan widget:pack {slug}` — bungkus folder `widgets/{Nama}` apa adanya jadi `.zip` (default `storage/app/widget-exports/{slug}.zip`).
- `php artisan widget:install {zip} [--force]` — extract jadi satu folder `widgets/{Nama}`, **lalu panggil `daemon:sync` otomatis** (build artefak + suruh runner muat ulang kalau ada blok daemon). Backend & daemon **opsional** (widget frontend-only valid).
- `php artisan widget:uninstall {slug} [--force] [--purge]` — hapus folder paket (frontend + backend + source daemon sekaligus) lalu **panggil `daemon:sync --purge`** (hapus artefak `storage/daemons/{slugDaemon}`, dan plist kalau ada); runner menghentikan unit yang manifestnya lenyap. **Default hapus-file-saja (aman)**: kalau widget punya migrasi, tabel **tidak** di-drop, cuma dicetak peringatan + perintah manual. `--purge` = sekalian `migrate:reset --path=...` (DROP tabel, destruktif). `--force` = lewati konfirmasi.
- Logic sama-sama di `plugins/PluginPackager.php` (`export($backendDir nullable)`, `import(..., requireBackend)` dengan `widget:install` `requireBackend=false`, dan `remove($frontendDir, $backendDir)`). Rollback migrasi (`--purge`) dilakukan di command **sebelum** `remove()` karena file `down()` ikut terhapus.

## Dock

Vertikal di sisi kiri layar (`position: fixed; left; top: 50%`), tiap ikon adalah kotak rounded (squircle ala macOS, `border-radius: 0.9rem`) glass individual (`backdrop-filter: blur(20px)`) — **tidak ada** bar/pill besar yang membungkus semua ikon seperti versi sebelumnya (dulu horizontal, bottom-center, dibungkus satu pill). Taskbar (daftar window minimized) tidak ikut dipindah, tetap di posisi top-center.
