---
name: plugin-engineer
description: Membuat plugin/window baru untuk personal workspace DLabsOS (rute /workspace) — satu folder mandiri per plugin (plugins/{Nama}: backend Laravel + frontend Svelte + daemon). Gunakan skill ini setiap kali user minta bikin aplikasi/plugin/window/panel baru untuk workspace, menyebut ide dari backlog (task dashboard, calendar, GnuCash-mini, dll), atau minta menambah "app" baru ke dock/desktop — bahkan kalau mereka tidak menyebut kata "plugin" secara eksplisit dan hanya bilang "aku mau bikin fitur X yang bisa dibuka sebagai window".
---

# Plugin Engineer — DLabsOS Workspace

Setiap plugin baru untuk `/workspace` adalah **modul mandiri** — backend Laravel + frontend Svelte yang tidak menyentuh kode inti. Ini keputusan arsitektur sengaja supaya plugin bisa di-export/import ke instalasi lain (lihat bagian akhir). Detail lengkap rasional arsitektur: [`../../../docs/00-reference/50-workspace/README.md`](../../../docs/00-reference/50-workspace/README.md) — baca ini kalau butuh konteks *kenapa*, dokumen ini fokus ke *bagaimana*.

## Struktur wajib untuk plugin baru

Satu plugin = **satu folder**. Isi folder ini persis sama dengan isi `.zip`-nya.

```
plugins/{Nama}/                          # PascalCase, mis. TaskBoard, GnuCashMini
├── manifest.json                        # {slug, name, backend, compat, icon, width, height}
├── README.md                            # dokumen paket, ikut plugin:pack
├── {Nama}ServiceProvider.php            # boot(): $this->loadRoutesFrom(__DIR__.'/routes.php')
├── routes.php                           # Route::prefix('api/plugins/{slug}')->group(...)
├── Http/Controllers/{Nama}Controller.php
├── frontend/                            # kontrak mount/unmount
│   ├── App.svelte
│   └── main.js                          # export mount(container, ctx) & unmount()
└── daemon/{slugDaemon}/                 # opsional, kalau manifest punya blok "daemon"
```

Tiga field manifest yang gampang terlewat: `backend` **wajib** = nama folder ini
(PascalCase) — itu yang dipakai installer untuk tahu folder mana yang ditulis, dan slug
tak bisa diturunkan balik jadi nama folder. `compat.min_kernel` minimal `"1.2.0"` (bentuk
paket satu-folder). `slug` kebab-case, dipakai `apiBase` dan `storage/daemons/{slug}`.

PHP duduk **datar di akar paket**, bukan di subfolder — PSR-4 `App\Plugins\` → `plugins/`.

**Tidak perlu registrasi manual** — `PluginManager` (`app/Support/PluginManager.php`) otomatis men-scan `plugins/*/manifest.json` untuk endpoint `/api/plugins`, dan men-scan `plugins/*/{Nama}ServiceProvider.php` untuk auto-register provider lewat `AppServiceProvider::register()`. Kalau nama folder & nama class provider tidak cocok persis (`{Nama}` di kedua tempat harus identik), auto-discovery-nya gagal diam-diam — cek ini dulu kalau plugin baru tidak muncul di dock.

## Kontrak frontend (`main.js`)

```js
import { mount, unmount } from 'svelte';
import App from './App.svelte';

let instance;
export function mountPlugin(container, ctx) {
    instance = mount(App, { target: container, props: { ctx } });
}
export function unmountPlugin() {
    if (instance) unmount(instance);
}
export { mountPlugin as mount, unmountPlugin as unmount };
```

`ctx` yang diterima `App.svelte`: `{ windowId, apiBase }` — `apiBase` sudah otomatis `/api/plugins/{slug}`, jangan hardcode base URL lain.

⚠️ Setelah menambah file baru di `plugins/{Nama}/frontend/`, **restart `npm run dev`** (atau `npm run build`) — `pluginLoader.js` di kernel memakai `import.meta.glob` atas `plugins/*/manifest.json` + `plugins/*/frontend/main.js` yang di-resolve saat build time, jadi Vite perlu tahu file itu ada dulu. Import ke kernel dari dalam paket pakai alias `@dlabsos/kernel/...`, **bukan** jalur relatif `../../kernel/` — paket harus bisa dipindah.

## Styling: pakai design system bawaan, jangan bikin CSS sendiri

Untuk pola UI umum (sidebar, nav item, daftar baris ala macOS Settings, tombol, badge/tag, status dot/text, status bar) **wajib** pakai design system `@dlabsos/ui` — **jangan copy-paste CSS** dari plugin lain, **jangan** bikin tombol/badge/status lokal sendiri. Detail + arsitektur CSS 4-lapis: [`../../../docs/00-reference/50-workspace/30-design-system.md`](../../../docs/00-reference/50-workspace/30-design-system.md).

```svelte
import { Sidebar, NavItem, SettingsList, Row, StatusBar, resolveIcon } from '@dlabsos/ui';
// atom lepas (class langsung, theme-aware):
//   layout   .dlabsos-split .dlabsos-content
//   nav/list .dlabsos-nav-item(.is-active/.is-selected) .dlabsos-list .dlabsos-row .dlabsos-row-kv(.dlabsos-row-value)
//   tombol   SELALU base .dlabsos-btn + varian: -primary -danger -danger-outline -secondary -ghost -warn -icon -dashed -sm
//   status   .dlabsos-status-dot(.is-running/.is-warn/.is-danger/…) .dlabsos-status-text(.is-running/.is-stopped/…)
//   lain     .dlabsos-badge(-accent) .dlabsos-tag .dlabsos-section-title .dlabsos-muted .dlabsos-empty .dlabsos-code
//            .dlabsos-modal-actions .dlabsos-modal-error
```

- Tombol: **selalu** gabung base `.dlabsos-btn` + varian (`class="dlabsos-btn dlabsos-btn-primary"`) — varian sendirian tak lengkap.
- Helper lama (`resolveIcon`/`InfoTooltip`/`draggableDialog`) via alias `@dlabsos/shared` — jangan pakai path relatif `../../../kernel/components/...` yang rapuh.
- Warna **selalu** lewat token `--dlabsos-*` (theme-aware light/dark), jangan hardcode hex (`#dc2626`→`var(--dlabsos-danger)`, `#16a34a`→`var(--dlabsos-green)`, dst).
- Kelas chrome shell `.desktop-*` (dock/window/taskbar) **off-limits** untuk plugin/widget — itu milik kernel.
- **Override per-modul** sah: kalau butuh warna beda, redefinisi token di container plugin (`.myplugin-root { --dlabsos-blue: #… }`) — cascade membatasi ke subtree plugin, baseline global tetap utuh. Struktur benar-benar khas (tree, kartu, editor) boleh style Svelte-scoped lokal, tapi tetap pakai token.
- `@dlabsos/*` = peer dep platform, **tidak** ikut di-`pack` ke `.zip` (host tujuan yang sediakan). Acuan paling bersih: `plugins/DSystem/frontend/App.svelte` + `plugins/DWebEnv/frontend/components/WorkspaceSwitcher.svelte`.

## Backend: reuse service yang sudah ada

Sebelum menulis logic baru, cek apakah `app/Services/*` sudah punya yang dibutuhkan (contoh nyata: plugin DTabula reuse `DatabaseService::connectionFor()` alih-alih bikin koneksi DB sendiri). Jangan duplikasi logic yang sudah ada di service inti.

**Kalau plugin menerima input yang dipakai untuk membangun query SQL dinamis** (nama tabel, nama database, dll yang tidak bisa di-bind sebagai parameter) — validasi ketat dengan regex whitelist (`^[A-Za-z0-9_]+$`) sebelum diinterpolasi ke SQL, seperti di `DTabulaController`. Ini bukan opsional, ini pencegahan SQL injection.

## Kalau plugin butuh tabel sendiri

Taruh migration di `plugins/{Nama}/database/migrations/`, lalu panggil `$this->loadMigrationsFrom(__DIR__.'/database/migrations')` di `{Nama}ServiceProvider::boot()`. Prefix nama tabel dengan `{slug}_` untuk hindari tabrakan nama dengan tabel inti.

## Setelah plugin jadi

1. Verifikasi plugin benar-benar berfungsi (buka dock, klik, interaksi) — pakai skill **qa-verification-engineer**, jangan cuma percaya kode terbaca benar.
2. **Buat README paket** `plugins/{Nama}/README.md` (pola dari README paket lain, mis. `plugins/DTabula/README.md`) — itu rumah detail plugin, ikut `plugin:pack`. **JANGAN** menambah baris ke docs kernel (`00-reference/50-workspace/`): dokumen itu kontrak platform, tak mengenumerasi plugin konkret (katalog = filesystem `plugins/*/manifest.json` + README paket; lihat aturan di [`../../../docs/00-naming-convention.md`](../../../docs/00-naming-convention.md)). Update `docs/index.yml` hanya kalau menambah *dokumen* baru — atau delegasikan ke skill **docs-engineer**.
3. Kalau plugin ini ditujukan untuk dipakai orang lain (karyawan dsb), ingatkan bahwa ada `php artisan plugin:pack {slug}` / `plugin:install` / `plugin:uninstall` untuk memindahkan/mencopotnya di instalasi lain — logic ada di `app/Support/PluginPackager.php`.

## Referensi contoh

- `plugins/DKit/` — plugin **frontend-only** paling minimal (cuma `manifest.json` + `frontend/`, tanpa ServiceProvider/routes/backend). Mulai dari sini kalau plugin baru tak butuh backend.
- `plugins/DTabula/` — contoh nyata dengan sidebar/list/detail, pagination, dan koneksi ke service inti. Pola paling representatif untuk plugin yang punya data & navigasi.
