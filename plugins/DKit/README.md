# Plugin: DKit (`dkit`)

Design Kit — **galeri live komponen fondasi `@dlabsos/ui`**: cari, baca deskripsi, dan
preview tiap komponen & variannya dalam light/dark. Berfungsi sebagai **peta status hidup**
design system (mana yang sudah ada, mana yang masih roadmap). README ini = **dokumen paket**
(ikut `plugin:pack`, berdiri sendiri saat di-share). Untuk *cara kerja sistem plugin secara
umum* (kontrak `mount`/`unmount`, `ctx`, lifecycle pack/install) lihat kontrak platform:
[`docs/00-reference/50-workspace/10-plugins.md`](../../docs/00-reference/50-workspace/10-plugins.md) — jangan diduplikasi di sini.

## Peta paket

| Isi | Keterangan |
|---|---|
| `manifest.json` | Satu-satunya berkas backend — plugin frontend-only, tanpa `ServiceProvider`/`routes.php` |
| `frontend/` | Svelte: `main.js` (kontrak `mount`/`unmount`) → `App.svelte` |

## Frontend (`plugins/DKit/frontend/`)

Galeri didorong data dari `catalog/` — satu file per kategori, digabung di `catalog/index.js`:

| Kategori | File | Isi |
|---|---|---|
| Brand | `catalog/brand.js` | Komponen identitas (logo, mark, dsb.) |
| Layout | `catalog/layout.js` | Primitive tata letak |
| Forms | `catalog/forms.js` | Input/kontrol form |
| Feedback | `catalog/feedback.js` | Toast/dialog/state |
| Kernel | `catalog/kernel.js` | Komponen milik shell desktop |
| Roadmap | `catalog/roadmap.js` | Yang direncanakan / belum jadi |

Komponen render: `components/PreviewPanel.svelte` (preview live per varian + light/dark),
`components/DemoDialogBody.svelte` (contoh isi dialog). Kotak cari & filter kategori pakai
`<Input icon="search">`/`<Select>` langsung dari `@dlabsos/ui` di `App.svelte` — tak ada
komponen search lokal lagi.

## Lisensi (`dlabsos-dkit`)

Manifest paket ini menyatakan `license.required` — **subjek nyata pertama** gerbang lisensi
runtime DLabsOS. Saat window dibuka, kernel (`Window.svelte`) menanyakan entitlement
`dlabsos-dkit`; kalau tak ada, DKit masuk **masa coba 30 hari** (jatahnya ditentukan server di
`config/licensing.php`, bukan manifest ini — kalau paket boleh menyebut lama trialnya sendiri,
paket mana pun bisa memberi dirinya trial abadi). Sesudah masa coba habis, yang tampil
`LicenseGate`, bukan galeri.

DKit dipilih jadi yang pertama karena taruhannya paling kecil: ini galeri referensi, bukan alat
kerja — kalau gerbangnya keliru, yang tertutup satu window saja.

## Batas dependency

Frontend-only: hanya `@dlabsos/ui`/`@dlabsos/shared` (peer platform). **Tanpa backend** —
tak ada route, model, migration, atau tool MCP. Copot plugin = hapus satu folder `plugins/DKit/`.

## Lihat juga

- Kontrak `@dlabsos/ui` (token/primitive/atom): [`docs/00-reference/50-workspace/30-design-system.md`](../../docs/00-reference/50-workspace/30-design-system.md)
- Kontrak sistem plugin (platform): [`docs/00-reference/50-workspace/10-plugins.md`](../../docs/00-reference/50-workspace/10-plugins.md)
