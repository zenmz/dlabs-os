# Sistem Skin / Tema Runtime

> Bagian dari [Workspace & Sistem Plugin](README.md). Berdiri di atas [Design System](30-design-system.md) (token `--dlabsos-*`).

**Dua sumbu tampilan yang ORTOGONAL — jangan dicampur:**

| Sumbu | Atribut | Nilai | Sifat | Dikelola |
|---|---|---|---|---|
| **Mode** (appearance) | `body[data-theme]` | `light` / `dark` / `auto` | terang vs gelap (sistem) | `themeStore.js` — lihat [Kernel §Theme](00-desktop-kernel.md) |
| **Skin** (tema kustom) | `body[data-skin]` | `default` / `{slug}` | palet/identitas (override token) | `skinStore.js` (dok ini) |

Skin **bukan** nilai keempat mode — dia lapisan override token di atas mode apa pun (best practice: GitHub Primer `data-color-mode` vs scheme; Radix `appearance` vs `accentColor`). `default` = tanpa skin (base + mode saja).

## Apa itu "skin"

Paket **CSS murni** yang me-override custom property `--dlabsos-*` di scope `body[data-skin='{slug}']`. Karena semua UI (kernel/plugin/widget) membaca token lewat `var(--dlabsos-*)`, satu blok override langsung menjangkau seluruh desktop — **selama komponen memakai token, bukan nilai hardcoded** (nilai hardcoded = "kebocoran token" yang tak ikut skin; lihat [Design System §Aturan](30-design-system.md)).

Ragam jangkauan (bebas — skin boleh sentuh token apa pun):
- **Accent overlay** — override token brand saja (`--dlabsos-blue*`/`--dlabsos-green*`); luminance (surface/text) tetap dari mode → otomatis punya wujud terang & gelap tanpa palet dobel.
- **Override penuh** — sentuh warna + radius + font + shadow sekaligus (tema "berat"/brutalist).

Catatan disiplin:
- **Token semantik** (`--dlabsos-danger`) sebaiknya JANGAN di-override jadi tak-terbaca-sebagai-error.
- **`--dlabsos-radius-full`** = perintah lingkaran (avatar/status dot/pil). Skin boleh membiarkannya (dot tetap bulat) ATAU menol-kannya (brutalist penuh) — keputusan per-skin.

## Struktur paket

```
resources/themes/{slug}/
  manifest.json   # { "kind":"theme", "slug", "name", "version", "description", "swatch":[…] }
  theme.css       # body[data-skin='{slug}'] { --dlabsos-…: …; }
```

`kind:"theme"` = diskriminator paket (biar tak dikira plugin). `swatch` = 1–3 warna preview untuk switcher.

## Loading — RUNTIME inject (tanpa rebuild)

Beda dari plugin/widget yang 100% build-time (`import.meta.glob`, butuh `npm run build`): tema = CSS murni, tak perlu compile Svelte/Tailwind → di-**inject runtime** via `<link>`. Install & ganti tema **seketika**.

- `skinStore.js` (`resources/js/kernel/desktop/`) — store `skin` + `setSkin()`. `applySkin()` set `body.dataset.skin` + swap `<link id="dlabsos-skin-css" href="/api/themes/{slug}/css">`; `default` = lepas atribut + href. localStorage = cache anti-flash; backend = sumber kebenaran. Reuse kelas `theme-transition` untuk animasi halus. Di-boot dari `Desktop.svelte` (`import './skinStore.js'`).
- Karena `<link>` dimuat **setelah** `app.css` dan selektornya `body[data-skin]` (0,1,1) + **unlayered**, override token-nya menang atas definisi base/mode tanpa `!important`.

## Backend

- `ThemeController` (`app/Http/Controllers/Workspace/`) — `index()` scan `resource_path('themes/*/manifest.json')` → daftar untuk switcher; `css($slug)` sajikan `theme.css` mentah (`text/css`, guard slug regex).
- `DesktopPreferencesController::showSkin/updateSkin` — persist Setting `desktop_skin` (validasi: `default` atau dir `resources/themes/{slug}` ada — dinamis, bukan enum keras seperti `theme`).
- Rute (`routes/desktop.php`, grup `api`): `GET /api/themes`, `GET /api/themes/{slug}/css`, `GET|PUT /api/desktop-preferences/skin`.

## Lifecycle paket (mirip plugin/widget, tanpa rebuild)

`ThemePackager` (`app/Support/`) + command:
- `theme:pack {slug} {--output=}` — zip isi `resources/themes/{slug}/` (root zip = `manifest.json` + `theme.css`).
- `theme:install {zip} {--force}` — extract ke `resources/themes/{slug}` (guard zip-slip + `kind:"theme"`). **Tanpa** rebuild.
- `theme:uninstall {slug} {--force}` — hapus folder; kalau skin aktif = slug itu, balikkan `desktop_skin` ke `default`.

## Switcher

DSystem → kategori **"Tampilan"** (`plugins/DSystem/frontend/App.svelte`): fetch `/api/themes`, render "Default" + tiap tema (swatch + indikator aktif `$skin`), klik → `setSkin(slug)`.

## Katalog

**Tak mengenumerasi skin konkret di sini** (aturan [00-naming-convention](../../00-naming-convention.md)) — katalog = filesystem `resources/themes/*/manifest.json` (dikonsumsi `GET /api/themes`) + README paket bila ada. Skin bawaan dilihat langsung di direktori.
