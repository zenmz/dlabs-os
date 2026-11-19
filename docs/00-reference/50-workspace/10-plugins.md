# Sistem Plugin

> Bagian dari [Workspace & Sistem Plugin](README.md). Plugin = **app dock** yang dilaunch manual jadi window. Beda dari [widget](20-widgets.md) (surface persisten yang auto-mount saat desktop load).

Kontrak plugin (dock): tiap `main.js` **wajib** export `mount(container, ctx)` dan `unmount(container)`; sejak kernel 1.5.0 kernel menyerahkan elemen yang sama dengan yang diterima `mount()`, jadi paket yang bisa punya beberapa window menyimpan instance per container (paket lama yang mengabaikan argumennya tetap jalan). `ctx` berisi `windowId`, `apiBase` (`/api/plugins/{slug}`), `theme` (`'light'`/`'dark'`, nilai resolved saat window dibuka — lihat [Theme](00-desktop-kernel.md#theme-darklightauto)), `ui` (`{ confirm, dialog, toast, pip }` — dialog/modal milik core, lihat [Dialog & konfirmasi](00-desktop-kernel.md#dialog--konfirmasi-ctxui)), `window` (chrome window milik core: `setStatus`/`clearStatus` untuk footer & `inspector.open/setTitle/close/onClose` untuk panel kanan — plugin **tidak** menggambar status bar atau panel detail sendiri, lihat [Chrome window](00-desktop-kernel.md#chrome-window-footer--inspector-ctxwindow); plus `onArgs(cb)` sejak kernel 1.4.0 serta `close()` dan `setArgs(args)` sejak kernel 1.5.0, dan `setTitle(title)` sejak kernel 1.6.0, lihat di bawah), `args` (data polos dari pembuka window, `null` kalau tak ada), `openWindow(opts)` (buka window plugin lain; mendukung `args` data-polos + `instanceKey` untuk multi-instance — lihat `windowStore.js` di [`00-desktop-kernel.md`](00-desktop-kernel.md)), `p2p` (SDK P2P bersama, lihat [`70-p2p/`](70-p2p/README.md)), `license` (`{ status, require, refresh, onChange, openMarket }` — cek entitlement fitur-tier, lihat [`60-licensing/`](../60-licensing/README.md); loader gating manifest `license.required` sudah dicek SEBELUM `mount()` dipanggil), `t` (`scopedT(slug)` — terjemahan terikat namespace paket) dan `i18n` (`{ locale, availableLocales, setLocale }`, `setLocale` versi persist — lihat [`90-i18n.md`](90-i18n.md)). Kontrak **widget** beda — lihat [`20-widgets.md`](20-widgets.md).

## Struktur folder plugin

Satu plugin = **satu folder**. Isi folder itu sama persis dengan isi `.zip`-nya, jadi
memasang plugin = mengekstrak satu folder dan mencopotnya = menghapus satu folder.

```
plugins/{Nama}/
├── manifest.json                 # slug, name, backend (= nama folder ini), icon, width, height
├── README.md                     # dokumen paket, ikut plugin:pack
├── {Nama}ServiceProvider.php     # register routes (+ migrations, + bind kontrak kalau ada)
├── routes.php                    # di-mount di /api/plugins/{slug}/*
├── Http/Controllers/
├── Models/                       # opsional — model milik plugin (mis. DWebEnv: Workspace, DWebEnvProject*)
├── Services/                     # opsional — service milik plugin (mis. DWebEnv: Nginx/Supervisor/Health/...)
├── database/migrations/          # opsional — migration milik plugin
├── config/                       # opsional — config paket, di-mergeConfigFrom provider-nya
├── Tests/{Feature,Unit}/         # opsional — test PHP paket, dijalankan host
├── docs/                         # opsional — dokumen mekanisme alat ini, ikut paketnya
├── frontend/
│   ├── App.svelte
│   ├── cards.js                  # opsional — kind kartu chat milik paket (ADR-123)
│   └── main.js                   # export mount(container, ctx) / unmount(container)
└── daemon/{slugDaemon}/          # opsional — source daemon (lihat 35-process-runner.md)
```

PHP sengaja **datar di akar paket**, bukan di subfolder `backend/`: PSR-4 memetakan prefix
namespace ke satu direktori, jadi `"App\\Plugins\\": "plugins/"` di `composer.json` cukup dan
`App\Plugins\{Nama}\…` benar-benar duduk di `plugins/{Nama}/…`. Subfolder `backend/` menuntut
autoloader runtime sendiri — satu bagian bergerak yang gagal senyap.

Nama folder = **PascalCase**, dan manifest menyebutkannya lagi di field `backend`: slug
(`dmarket-reseller-admin`) tak bisa diturunkan balik jadi nama folder (`DMarketResellerAdmin`),
sedangkan `name` adalah label manusia (`"DMarket Reseller Admin"`). Installer memakai field itu
untuk tahu folder mana yang harus ditulis.

`PluginManager` (`app/Support/PluginManager.php`) men-scan `plugins/*/manifest.json` untuk daftar plugin (dipakai endpoint `GET /api/plugins`), dan men-scan `plugins/*/{Nama}ServiceProvider.php` untuk auto-register service provider tiap plugin (dipanggil dari `AppServiceProvider::register()`). Provider plugin juga tempat bind kontrak inti (mis. DWebEnv bind `ProjectDomainResolver`) + daftarkan relasi ke model core via `resolveRelationUsing()`.

⚠️ **Route model binding butuh middleware eksplisit.** Karena `routes.php` plugin di-load lewat `loadRoutesFrom()` di luar grup `web` (lihat `bootstrap/app.php` — hanya `routes/web.php` yang dapat grup `web`), route seperti `Route::get('/projects/{project}', ...)` dengan controller `function show(Project $project)` **tidak otomatis** resolve `{project}` jadi instance Eloquent — tanpa perbaikan, `$project` jadi instance kosong (`new Project()`) tanpa error yang jelas (silent, controller tetap jalan tapi data salah). Tambahkan middleware `Illuminate\Routing\Middleware\SubstituteBindings::class` eksplisit ke grup route plugin kalau plugin butuh route model binding (DWebEnv memakainya — lihat README paket itu). Plugin yang hanya pakai query string (pola DTabula) tidak kena masalah ini.

### Rute browser wajib memakai penjaga asal inti

Rute paket ada di luar grup `web`, jadi **tak kena CSRF sama sekali**: form POST biasa dari
situs mana pun bisa mengubah keadaan tanpa preflight. Setiap grup rute yang dipanggil
workspace (browser) wajib memasang middleware inti `App\Http\Middleware\VerifyBrowserOrigin`
(alias `browser.origin`) — bukan salinan per paket (ADR-125).

```php
Route::prefix('api/plugins/{slug}')
    ->middleware(['browser.origin', SubstituteBindings::class])
    ->group(function () { /* rute browser */ });
```

Aturannya, berurutan:

| Keadaan request | Hasil |
|---|---|
| `Sec-Fetch-Site: same-origin` / `none` | lolos (vonis browser) |
| `Sec-Fetch-Site` bernilai lain (`same-site`, `cross-site`, asing; tak peka huruf) | 403 |
| `Sec-Fetch-Site` absen, `Origin: null` | 403 untuk metode pengubah keadaan, GET/HEAD/OPTIONS lolos |
| `Sec-Fetch-Site` absen, `Origin` ada | lolos hanya bila scheme+host+port sama dengan scheme request + header `Host` (port bawaan 80/443 diisi); selain itu 403 |
| `Sec-Fetch-Site` & `Origin` absen, GET/HEAD/OPTIONS | lolos |
| `Sec-Fetch-Site` & `Origin` absen, metode lain | lolos hanya dengan penanda klien lokal: `Content-Type: application/json` (atau `application/*+json`), `X-Requested-With`, atau `X-DLabsOS-Request`; selain itu 403 |

Metode dihitung dari metode asli **dan** hasil `_method`, jadi spoofing `_method=DELETE` lewat
form tetap diperlakukan sebagai pengubah keadaan. Galat 403 berkontrak `ApiMessage`
(`http.cross_site_rejected`, `http.request_marker_required`). Penjaga ini tidak membaca
`APP_URL` maupun daftar host: panel sah dibuka dari host mana pun.

Penanda di baris terakhir **bukan pemaksa preflight**. Ia jalur untuk klien tanpa `Origin`
maupun `Sec-Fetch-Site` (curl, skrip, proses lokal); browser lintas situs sudah tersaring
oleh `Origin` di baris sebelumnya.

Aturan memasang:

- **Di level grup prefix, termasuk GET.** Pembacaan lintas situs tak boleh bergantung pada
  CORS saja: bawaan Laravel untuk `api/*` adalah `Access-Control-Allow-Origin: *`. Inti
  menimpanya lewat `config/cors.php` (`allowed_origins: []`), tetapi itu jaring kedua — ia
  tak menahan form POST, dan grup yang lupa memasang penjaga tetap terbuka bagi form itu.
- **Sebelum `SubstituteBindings`**, supaya request yang ditolak tak sempat memicu query
  route-model binding.
- **Rute GET wajib bebas efek samping.** GET tanpa `Origin` (navigasi, `<img>`, tautan) tetap
  lolos, jadi menandai terbaca, menstempel, `git fetch`, atau memanggil layanan berbiaya
  harus lewat POST/PUT.
- **Rute ber-token (agent, daemon, MCP) di grup terpisah tanpa penjaga.** Daemon tak mengirim
  `Origin`; tokennya gerbangnya (pola `mcp.token`). Gerbang itu wajib berupa middleware milik
  paket/inti yang nama kelasnya berakhiran `Token` (mis. `VerifyAgentToken`), dipasang langsung
  atau lewat alias.

`tests/Feature/Http/BrowserOriginCoverageTest.php` memeriksa **setiap** rute `api/*` yang
terdaftar — inti maupun paket yang sedang terpasang — dan menggagalkan rute tanpa
`browser.origin`. Satu-satunya pengecualian adalah rute yang membawa middleware berakhiran
`Token` di luar namespace `Illuminate\` (jadi `VerifyCsrfToken` bawaan framework tak
membebaskan). Rute token dengan gerbang bernama lain dianggap rute browser yang lupa dijaga.

Alias `browser.origin` ada sejak `kernel_version` 1.3.0 (`config/workspace.php`). Paket yang
memakainya menyatakan `compat.min_kernel: "1.3.0"`: di kernel lama aliasnya tak dikenal dan
rute paket gagal dimuat.

`ctx.window.onArgs(cb)` ada sejak `kernel_version` 1.4.0 (ADR-126): window yang sudah terbuka
menerima args baru dari `openWindow()` lewat callback ini, sementara args saat lahir tetap di
`ctx.args`. Paket yang ingin tetap terpasang di kernel 1.3.x memanggilnya dengan
`ctx.window.onArgs?.(…)` dan tidak menaikkan `min_kernel`; paket yang bergantung padanya
menyatakan `compat.min_kernel: "1.4.0"`. Semantiknya di
[`00-desktop-kernel.md`](00-desktop-kernel.md#args-untuk-window-yang-sudah-terbuka-ctxwindowonargs).

Kernel 1.5.0 menambah empat hal (ADR-123, ADR-124 P1–P2): `unmount(container)`,
`ctx.window.close()` (window menutup dirinya sendiri, persis tombol tutup),
`ctx.window.setArgs(args)` (ganti args tersimpan tanpa fokus dan tanpa `onArgs`), dan registry
kartu chat. Paket yang memanggil `ctx.window.close?.()` dan punya jalan lain bila tak ada boleh
tetap di `min_kernel` lamanya; paket yang menyumbang `frontend/cards.js` atau merender kartu
lewat registry menyatakan `compat.min_kernel: "1.5.0"`. Lihat
[Window sekali pakai](00-desktop-kernel.md#window-sekali-pakai-ctxwindowclose-dan-unmountcontainer)
dan [Registry kartu chat](00-desktop-kernel.md#registry-kartu-chat-frontendcardsjs).

Kernel 1.6.0 menambah `ctx.window.setTitle(title)`: window mengganti judulnya sendiri (mis.
dokumen yang dibuka di-rename). Di versi yang sama `<Kanban>` mendapat slot opsional `footer`
(`let:column`) di kaki tiap kolom; di kernel lebih lama slot itu tak dirender. Panggil dengan `ctx.window.setTitle?.(…)`; tanpanya judul cuma
basi, jadi `min_kernel` tak perlu naik. Lihat
[Judul window](00-desktop-kernel.md#judul-window-ctxwindowsettitle).

Klien lokal non-browser (curl, skrip) cukup membawa salah satu penanda:

```bash
curl -X POST http://localhost:5758/api/plugins/{slug}/... \
  -H 'Content-Type: application/json' -d '{"name":"x"}'
curl -X DELETE http://localhost:5758/api/plugins/{slug}/... -H 'X-DLabsOS-Request: 1'
```


⚠️ **Memanggil method komponen legacy dari dalam `$effect` membekukan tab.** Komponen anak yang belum runes (`export let`, `$:`) tetap dikompilasi ke sinyal, jadi `let timer = null` di dalamnya adalah state reaktif. Kalau induk runes memanggil method komponen itu dari dalam `$effect` (pola lazim: `bind:this` + `panel.mulai()` untuk menyalakan polling selagi layarnya terlihat), efek induk **berlangganan pada state yang detik itu juga ditulis method-nya** — efek membatalkan dirinya sendiri dan berputar selamanya. Yang muncul BUKAN `effect_update_depth_exceeded`: kalau tiap putaran menyentuh `await`, guard itu tak pernah tercapai, console tetap bersih, dan gejalanya cuma main thread yang mati sampai tab ditutup paksa. Beratnya sebanding beban tiap putaran, jadi ia lolos di data kecil dan baru muncul di data nyata. Perbaikannya `untrack(() => panel.mulai())` (`import { untrack } from 'svelte'`); pola yang sama berlaku untuk `$:` di komponen legacy yang memanggil fungsi yang MEMBACA lalu MENULIS state yang sama. Contoh nyatanya ada di frontend DMigrasi (dua `$effect` di komponen akarnya). Membedahnya butuh `Debugger.pause` lewat CDP — `Profiler.stop` dan `Runtime.evaluate` dilayani main thread yang sedang beku, jadi keduanya cuma ikut menggantung.

## Pack / install / uninstall plugin antar instalasi

Kebutuhan: plugin yang dibuat di satu instalasi (mis. milik pemilik project) bisa dipindah ke instalasi lain (mis. dashboard karyawan) tanpa rebuild manual dari nol. Istilah baku sama dengan widget: **pack / install / uninstall**.

- `php artisan plugin:pack {slug}` — bungkus folder `plugins/{Nama}` apa adanya jadi satu `.zip` (default ke `storage/app/plugin-exports/{slug}.zip`). Isi zip = isi folder: `manifest.json` di akar, PHP datar, `frontend/`, `daemon/{slugDaemon}/`.
- `php artisan plugin:install {zip} [--force]` — extract & salin ke lokasi yang sama di instalasi tujuan. Setelah ini, instalasi tujuan tetap perlu jalankan `npm run build` (atau restart `npm run dev`) dan `php artisan migrate` (kalau plugin itu punya migration sendiri) — dicetak otomatis sebagai instruksi setelah install selesai.
- `php artisan plugin:uninstall {slug} [--force] [--purge]` — hapus folder paketnya. Perilaku migrasi/DB sama dengan widget: default hapus-file-saja (tabel tetap, cuma peringatan), `--purge` untuk sekalian drop tabel. Karena inti 0-dependency ke plugin, mencopot bahkan DWebEnv aman (bind `ProjectDomainResolver` jatuh ke `NullProjectDomainResolver`).
- Logic-nya ada di `app/Support/PluginPackager.php` (dipakai oleh ketiga command widget + ketiga command plugin di `app/Console/Commands/`).

**Zip bentuk lama tetap diterima.** Paket yang sudah beredar memakai bentuk `backend/{Nama}/` +
`frontend/` + `daemon/` tunggal. `import()` mengenalinya dari keberadaan `backend/{Nama}/`, lalu
meratakannya saat ekstraksi — jadi bentuk lama tetap terpasang, tapi zip yang **dihasilkan**
selalu bentuk baru. Sebaliknya tak berlaku: kernel < 1.2.0 tak bisa membaca bentuk baru, karena
itu tiap paket menyatakan `compat.min_kernel` minimal `"1.2.0"`; paket yang memasang
`browser.origin` menyatakan `"1.3.0"` (paket bawaan sudah).

**Paket yang dilindungi.** Manifest boleh membawa `"protected": true` (plugin *dan* widget). Paket bertanda itu **tak bisa dicopot** — `plugin:uninstall`/`widget:uninstall` berhenti sebelum menyentuh migrasi atau file, dan `--force` tidak membukanya (force cuma melewati konfirmasi). Aturannya tinggal di satu tempat, `app/Support/ProtectedPackage.php`, yang juga menurunkan `removable` di `DSystemInventory` sehingga DSystem UI + MCP `UninstallTool` ikut menolak. Penanda itu adalah **satu-satunya** pernyataan tentang mana yang bawaan (ADR-119): paket bertanda dikirim bersama core dan tinggal di repo `dlabs-os/core`, sisanya paket custom yang punya repo sendiri. Yang bertanda hari ini: `DMarket` (App Store — jalur pemulihan lisensi), `DSystem`, `DChat` (komunikasi antar-node, ADR-023), dan widget `AiChat`/`Greeting`/`Metrics`. Vertikal barang, dompet, perkakas penandatangan, dan seluruh plugin operasi kantor **tidak** (ADR-016).

**Paket headless.** Manifest boleh membawa `"headless": true` — paket yang punya service provider, command, dan migration tapi **tanpa window**. `PluginManager::all()` melewatinya, jadi ia tak muncul di dock; `serviceProviderClasses()` tetap memuatnya. Dipakai perkakas yang butuh daur hidup paket tanpa punya wajah: `DMarketIssuance`, `DWalletIssuance` (ADR-017).

Asumsi desain: tiap instalasi (server pemilik vs. server karyawan) adalah **deployment terpisah**, bukan runtime yang saling terhubung — jadi tidak perlu marketplace/registry terpusat, cukup file zip yang dikirim manual.

## Daur hidup paket: satu repo per paket

Tiap paket custom punya repo sendiri di org `dlabs-os`, dan **isi repo = isi folder terpasang
= isi `.zip`-nya** (ADR-013). Ketiganya berbentuk sama, jadi tak ada langkah penyesuaian
antara mengembangkan dan memasang.

| Peran mesin | Cara paket mendarat |
|---|---|
| Mesin pengembang | `git clone git@git.dlabs.id:dlabs-os/{Nama}.git plugins/{Nama}` — foldernya **adalah** clone-nya; sunting dan commit di tempat. Repo core meng-`gitignore` `plugins/*` selain paket bawaan. |
| Mesin pemakai | `plugin:pack` di pengembang → `.zip` → `plugin:install` di tujuan. |

Nama repo **wajib** sama dengan nama folder paket (StudlyCase), karena namespace PSR-4
diturunkan dari basename folder — repo bernama slug melahirkan folder yang kelasnya tak pernah
ketemu, dan gagalnya senyap (ADR-014).

Dua hal yang ditegakkan kode karena bentuk ini:

- `plugin:pack` **membuang `.git`, `node_modules`, `.DS_Store`** dari zip. Tanpa itu folder
  paket yang berupa clone mengirim seluruh riwayat internalnya ke tiap penerima.
- `plugin:uninstall` **menolak menghapus folder yang punya kerja git belum di-push**
  (`app/Support/PackageRepoGuard.php`); `--discard-repo` untuk yang memang mau dibuang.

Sesudah paket ber-frontend mendarat, host tetap perlu `npm run build` +
`php artisan octane:reload`: paket dikirim sebagai **source** dan dikompilasi ulang host
(`vite.config.js` memindai `plugins/*/frontend/main.js`).

## Plugin terpasang

Dokumen ini **tidak** mengenumerasi plugin konkret (inti 0-dependency ke plugin; enumerasi
manual = sumber drift, cepat basi). **Daftar plugin terpasang** = scan `plugins/*/manifest.json`
(field `slug`/`name`/`description`) — sumber kebenarannya, juga dikonsumsi endpoint
`GET /api/plugins`. **Detail tiap paket** (breakdown controller/model/service, dependency,
provision) ada di **README paket**-nya masing-masing: `plugins/{Nama}/README.md` — yang
**ikut `plugin:pack`** sehingga berdiri sendiri saat di-share, sejajar dengan
`widgets/{Nama}/README.md` untuk widget. Menambah plugin baru → buat README
paketnya, jangan tambah baris ke dokumen ini (lihat aturan di
[`00-naming-convention.md`](../../00-naming-convention.md)).

> `system-monitor` (System Monitor yang dibuka dari klik kartu CPU) **bukan** plugin dock — itu surface `kind:'window'` milik paket **widget** `metrics`, lihat [`20-widgets.md`](20-widgets.md).

## Manifest field `category` (opsional)

```json
{
  "slug": "example",
  "icon": "code",
  "category": "development"
}
```

Dipakai **hanya** untuk mengelompokkan app di panel Launchpad/"Applications"
(lihat [`00-desktop-kernel.md`](00-desktop-kernel.md)) — tak ada efek lain, tak
menggerbang apa pun. Nilai yang dikenal: `productivity`, `development`,
`communication`, `marketplace`, `system`, `other`. Sumber kebenarannya konstanta
`CATEGORIES` di `resources/js/kernel/lib/launchpad.js`; menambah kategori =
menambah entri di sana.

Field **opsional dan sengaja permisif**: plugin tanpa `category` — atau dengan
nilai yang tak dikenal, termasuk plugin pihak ketiga yang di-install dari `.zip`
— jatuh ke **Lainnya**, bukan error. `PluginManager::all()` meneruskan field ini
apa adanya ke `GET /api/plugins` (tak divalidasi/di-strip), jadi tak ada
perubahan backend yang perlu menyertainya.

## Manifest field `license` (opsional, informational only)

```json
{
  "slug": "example",
  "license": {
    "product_id": "plugin:example",
    "required": true,
    "trial": { "days": 14 }
  }
}
```

Konvensi dari [`60-licensing/`](../60-licensing/README.md) (DMarket Licensing,
Fase 5) — menandai plugin sebagai produk berbayar. Field opsional, plugin
tanpa `license` tetap free. `PluginManager::all()` meneruskan field ini apa
adanya ke `GET /api/plugins` (tidak divalidasi/di-strip). **Gating frontend
berlaku**: `Window.svelte::gateOrNull()` memanggil `license.require(product_id)` dan
me-mount `kernel/desktop/LicenseGate.svelte` kalau entitlement tak aktif;
ada pula gerbang core (`CORE_PRODUCT_ID` + `kernel/license/restrictedShell.js`,
`core_gate` masih `false`). Untuk
menggerbang route backend plugin, pakai middleware `RequireLicense`
(`app/Http/Middleware/RequireLicense.php`, alias `license`) secara manual
di `routes.php` plugin — independen dari field manifest ini.
