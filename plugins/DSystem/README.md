# Plugin: DSystem (`dsystem`)

Pusat Sistem ala macOS System Settings — **kelola (install/uninstall) widget & plugin
workspace secara visual**, di atas CLI `pack`/`install`/`uninstall` + `PluginPackager`.
README ini = **dokumen paket** (ikut `plugin:pack`). Untuk *cara kerja sistem plugin secara
umum* (kontrak `mount`/`unmount`, `ctx`, lifecycle pack/install, guardrail tool MCP) lihat
kontrak platform: [`docs/00-reference/50-workspace/10-plugins.md`](../../docs/00-reference/50-workspace/10-plugins.md)
& [`50-mcp-tools.md`](../../docs/00-reference/50-workspace/50-mcp-tools.md) — jangan diduplikasi di sini.

## Peta paket

| Isi | Keterangan |
|---|---|
| akar paket | Backend Laravel + `manifest.json` + `DSystemServiceProvider` |
| `frontend/` | Frontend Svelte (`main.js` → `App.svelte` + `api.js`) |

## Backend (`plugins/DSystem/`)

| Bagian | Isi |
|---|---|
| `DSystemServiceProvider.php` | `loadRoutesFrom`; register tool MCP ke `McpToolRegistry` |
| `routes.php` | `/api/plugins/dsystem/*`: `GET items`, `POST install`, `POST uninstall`, `GET rebuild/status`, `GET updates`, `GET updates/{name}`, `PUT updates/settings`, `POST updates/apply` |
| `Http/Controllers/DSystemController.php` | List item, install dari upload `.zip` (auto-deteksi widget/plugin dari `surfaces` di manifest), uninstall (confirm + opsi `--purge`) |
| `Support/DSystemInventory.php` | **Sumber kebenaran daftar terpasang**: scan `plugins/*/manifest.json` (plugin) + `widgets/{Nama}/frontend/*/manifest.json` (widget; backend opsional dari field `backend`). DSystem sendiri ditandai `removable:false` (tak boleh copot diri) |
| `Jobs/RebuildAssetsJob.php` | Auto-rebuild penuh tiap aksi: `composer dump-autoload` + `npm run build` + `migrate` + `octane:reload` (+ `daemon:sync` bila perlu — build artefak daemon lalu suruh runner muat ulang), queue `default`; UI polling `GET rebuild/status` |
| `Mcp/Tools/` | `ListItemsTool` (READ), `RebuildStatusTool` (READ), `UninstallTool` (destruktif → confirm wajib) |

**Node bin di queue worker:** `RebuildAssetsJob` butuh `npm`/`node`, tapi PATH launchd queue
worker tak punya nvm → di-resolve via `config/dsystem.php` (`node_bin`, env `DSYSTEM_NODE_BIN`;
null = auto-deteksi `~/.nvm/versions/node/<terbaru>/bin`).

## Frontend (`plugins/DSystem/frontend/`)

`main.js` (kontrak `mount`/`unmount`) → `App.svelte`; `api.js` membungkus endpoint
`/api/plugins/dsystem/*`. UI: daftar widget & plugin terpasang, tombol uninstall (confirm via
`ctx.ui.confirm` + opsi hapus data/`--purge`), upload `.zip` untuk install, indikator rebuild.

**Pembaruan** (`components/UpdatePanel.svelte`): saklar otomatis, tabel keadaan tiap clone git,
commit yang akan masuk, tombol periksa & terapkan. Barisnya digambar dari daftar repo yang tak
menyentuh git, lalu tiap baris menanyakan keadaannya sendiri — spinner per baris, bukan satu
spinner yang menahan seluruh layar selama `git fetch` dua puluhan repo. Saklar yang mati **tidak**
mematikan tombol Terapkan: yang digerbang hanya jalur terjadwal. Logikanya milik core (`app/Support/Updater/`, lihat
[`docs/00-reference/80-pembaruan.md`](../../docs/00-reference/80-pembaruan.md)) — copot DSystem,
layarnya hilang tapi `update:check`/`update:apply` tetap jalan. Repo yang dilewati ditampilkan
berikut alasannya, bukan disembunyikan: alasan paling sering ("ada perubahan yang belum
di-commit") justru keadaan normal di mesin tempat orang bekerja, dan menyembunyikannya membuat
orang menyimpulkan updater-nya mati.

## Batas dependency

Dependency ke inti hanya yang wajar: `PluginPackager`, `PluginManager`/`WidgetManager`
(listing), model core `Setting`. **Inti 0-dependency balik** — copot DSystem = hilang UI
kelola paket, tapi CLI `plugin:*`/`widget:*` tetap jalan.

## Lihat juga

- Lifecycle pack/install/uninstall (platform): [`docs/00-reference/50-workspace/10-plugins.md`](../../docs/00-reference/50-workspace/10-plugins.md) & [`20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md)
- Kontrak tool MCP + guardrail: [`docs/00-reference/50-workspace/50-mcp-tools.md`](../../docs/00-reference/50-workspace/50-mcp-tools.md)
