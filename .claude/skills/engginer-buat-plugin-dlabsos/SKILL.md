---
name: engginer-buat-plugin-dlabsos
description: Playbook engineering end-to-end untuk membangun & mengubah fitur DLabsOS workspace (rute /) — plugin (plugins/{Nama}) dan widget (widgets/{Nama}) — masing-masing satu folder mandiri, surface onboarding/lock, DAN memperluas design system @dlabsos/ui (primitive/token/motion baru). Bukan cuma skeleton: mencakup loop kerja nyata build→octane:reload→test→verify, konvensi tema/animasi/CSRF/Setting, dan cara adopsi UX yang dipoles. Gunakan skill ini setiap kali user minta bikin/ubah plugin, widget, window, panel, layar (lock/wizard/splash), komponen fondasi @dlabsos/ui, atau mengeluh soal tampilan/animasi/tema di /workspace — bahkan bila mereka hanya bilang "bikin fitur X", "kok kurang enak dilihat", "tambah primitive Y", atau "poles animasinya". Selalu ikuti loop build→reload→verify di sini; jangan pernah anggap "sudah jalan" dari kode yang terbaca benar saja.
---

# Engineer DLabsOS — Playbook Build Plugin & Fitur Workspace

Ini playbook *bagaimana mengerjakan* fitur DLabsOS dari nol sampai terverifikasi — bukan cuma struktur file. Untuk **skeleton plugin** (folder, ServiceProvider, kontrak `mount`/`unmount`, packaging) pakai skill **`plugin-engineer`** (lebih detail per-file); skill ini melapisi **disiplin engineering** di atasnya: loop build/verify, konvensi yang gampang terlewat, dan cara memperluas fondasi `@dlabsos/ui`.

**Baca dulu bila butuh konteks arsitektur/*kenapa*:** [`../../../docs/00-reference/50-workspace/README.md`](../../../docs/00-reference/50-workspace/README.md) (index workspace) + [`30-design-system.md`](../../../docs/00-reference/50-workspace/30-design-system.md). Dokumen `docs/00-reference/` adalah sumber kebenaran yang dijaga — kalau menemukan yang basi, perbaiki di commit yang sama.

## Aturan repo yang tidak bisa ditawar

- **Single-user, localhost, macOS.** Jangan tambah auth/RBAC/multi-tenancy — di luar scope. Lock screen PIN yang ada = gerbang privasi UX, **bukan** auth (API tetap terbuka).
- **Mesin ini production.** Jangan jalankan `bin/install.sh`. Jangan restart Supervisor/DB dari panel (bisa bikin `supervisorctl` hang → saturasi worker Octane → panel down). Kalau perlu memverifikasi, gunakan cara yang tak mengganggu proses berjalan.
- **Inti (`app/`) 0-dependency ke plugin & widget.** Abstraksi lewat interface (`App\Contracts\*`). Jangan taruh logic plugin di `app/Services/` inti.

## Loop kerja: build → reload → test → verify

Ini urutan yang selalu dipakai. Melewati satu langkah = bug yang lolos.

1. **`npm run build`** setelah tiap ubah Svelte/CSS/JS. Pastikan bersih (no error). Ini juga menangkap error kompilasi Svelte yang tak kelihatan saat menulis.
2. **`php artisan octane:reload`** WAJIB setelah build. Worker Octane (FrankenPHP, port 5758) meng-cache manifest Vite; tanpa reload, halaman blank / aset 404 karena worker menyajikan manifest lama. Ini bukan opsional — lupa reload = "kok halamanku kosong".
3. **Test backend** dengan Pest bila menyentuh controller/service: `php artisan test --filter=NamaTest`. Gaya di repo = PHPUnit-class + `use RefreshDatabase` (DB SQLite in-memory). Uji happy path + validasi (422) + edge (mis. throttle 429, hash tak bocor ke response).
4. **`vendor/bin/pint`** pada file PHP yang diubah (style PSR-12 preset Laravel).
5. **Verifikasi perilaku:**
   - **Perubahan visual/UX iteratif** (warna, layout, "kerasa enak dilihat") → cukup `npm run build` bersih lalu berhenti; **user yang menilai di browser**. Jangan buang waktu screenshot untuk soal rasa.
   - **Bug fungsional non-visual** (logic salah, data salah, runtime error, "fiturnya nggak muncul") → **boleh & sebaiknya** buka browser (claude-in-chrome) untuk membuktikan: navigate localhost:5758, screenshot, `read_console_messages` (pattern error). Catatan: tab automasi men-*throttle* transisi CSS saat tak fokus — jangan salah simpulkan "beku" sebagai bug; buktikan logika via `getComputedStyle` bila perlu.
   - **Fitur interaktif kompleks** (drag/pointer/timer/input PIN/animasi berurut) → build/test hijau **tidak cukup**. Minta subagent **Opus** me-review implementasi (fokus race/edge/focus/leak), lalu perbaiki temuan nyata sebelum lapor selesai.

## Reuse & perluas design system `@dlabsos/ui` (aditif)

Untuk pola UI umum **wajib** reuse primitive/atom `@dlabsos/ui` (import via barrel `@dlabsos/ui`, helper via `@dlabsos/shared`) — jangan copy CSS, jangan hardcode hex. Detail atom/komponen: [`30-design-system.md`](../../../docs/00-reference/50-workspace/30-design-system.md).

**Kalau primitive/token yang dibutuhkan belum ada**, perluas fondasi — jangan bikin one-off lokal yang menghalangi reuse. Kontrak **aditif & backward-compatible** (jangan ganti/hapus prop lama; ini API stabil lintas instalasi). Pola menambah (persis yang dipakai saat menambah `PinInput`, token display, dan modul `motion`):

1. **Komponen** → `resources/js/kernel/components/ui/{primitives|layout|feedback|brand}/Nama.svelte`, bungkus atom `.dlabsos-*` + token. Export dari barrel `ui/index.js`.
2. **Token** → tambah `--dlabsos-*` di `resources/css/app.css` blok `body` (dan `body[data-theme='dark']` bila perlu beda). Skala harus token, bukan angka literal; unit `rem` (bukan `px`, kecuali hairline border & math pixel-space & ukuran ikon Lucide).
3. **Helper/animasi** → `resources/js/kernel/components/*.js` (alias `@dlabsos/shared/*`). Animasi lewat preset `@dlabsos/shared/motion` (GSAP: `dur`/`ease`/`shake`/`drawStroke`) supaya konsisten, bukan angka easing tersebar.
4. **Ikon** → daftarkan di `resources/js/kernel/components/icons.js` (map key→Lucide) lalu pakai `<Icon name="..." />`; jangan emoji lintas-platform.
5. **Katalogkan** komponen baru di galeri **`dkit`** (`plugins/DKit/frontend/catalog/*.js`) — deklaratif (id/name/description/backedBy/variants/props). Bila komponen butuh container khusus untuk preview (mis. full-screen absolute), tambah special-case di `PreviewPanel.svelte`.
6. **Dokumentasikan** perubahan di `30-design-system.md` + `docs/index.yml` di commit yang sama.

**Sebuah primitive/komponen `@dlabsos/ui` baru belum "selesai" sampai ketiga hal ini ada: (a) export barrel `ui/index.js`, (b) entri katalog `dkit`, (c) baris di `30-design-system.md`.** Melewatkan katalog `dkit` adalah kelalaian paling umum — tanpa itu, komponen tak terlihat di galeri hidup dan orang lain tak tahu ia ada, jadi reuse-nya mati. Kalau cuma sempat satu, prioritaskan barrel (biar bisa di-import); tapi target selesai = ketiganya.

## Konvensi & gotcha yang gampang terlewat

- **Tema light/dark** digerakkan `themeStore.js` yang set `document.body.dataset.theme`. Komponen **cukup pakai token** `var(--dlabsos-*)` → otomatis ikut tema. **Jangan** set `data-theme` sendiri, jangan baca tema manual. Pergantian tema kini halus se-OS (kelas `theme-transition` sementara di app.css) — kalau butuh transisi warna, itu sudah ditangani; untuk crossfade gambar/gradien (yang tak bisa di-transition), pakai dua lapisan + opacity.
- **Hormati `prefers-reduced-motion`** untuk animasi apa pun (parallax, aurora, auto-cycle): sediakan jalur non-animasi.
- **CSRF — beda antara route inti vs route plugin/widget** (gampang salah): route di `routes/desktop.php` **ikut grup `web`**, jadi endpoint `api/*` yang dipanggil via `fetch` **harus** didaftarkan di `validateCsrfTokens(except: [...])` di `bootstrap/app.php` (mis. `api/lock/*`, `api/onboarding/*`, `api/desktop-preferences/*`) — lupa = 419. TAPI route **plugin/widget** yang diregistrasi lewat `loadRoutesFrom()` di ServiceProvider berada **di luar grup `web`**, jadi **tak kena CSRF sama sekali** dan **tak perlu** masuk daftar `except` (lihat `plugins/DTabula/routes.php` yang punya POST/PUT/DELETE tanpa entry except). Jadi: bikin plugin baru → jangan tambah ke except; nambah endpoint inti di `desktop.php` → wajib tambah. Yang tetap perlu untuk route plugin: attach `SubstituteBindings` eksplisit bila pakai route-model-binding.
- **Persistensi state**: pilih tempat sesuai bentuk data. Preferensi/flag **tunggal** (tema, PIN, "onboarding selesai") → key-value `App\Models\Setting` (`value` cast array; `Setting::updateOrCreate(['key'=>K],['value'=>V])`), jangan bikin tabel 1-baris. Data **koleksi** (daftar catatan, task, transaksi) → **tabel milik plugin sendiri** di `plugins/{Nama}/database/migrations/`, prefix nama tabel `{slug}_`, di-`loadMigrationsFrom` di ServiceProvider — inti tetap 0-dependency.
- **Anti-flash saat boot bergerbang** (lock/onboarding): inject state awal inline ke Blade shell (`window.__DLABS_BOOT__ = @json($boot)`) supaya frontend tahu kondisi SEBELUM fetch apa pun. Hati-hati: `@json($x ?? [array literal])` bisa memecah parser Blade — sediakan default di controller, cukup `@json($boot)`.
- **Route model binding plugin/widget**: middleware `SubstituteBindings` harus eksplisit (lihat gotcha di docs) — bukan otomatis seperti route web biasa.
- **Widget vs plugin**: widget = surface desktop persisten (rail/overlay/window), kontrak `mountSurface`/`unmountSurface`, di-load lewat registry `kernel/widgetLoader.js` (kernel tak hard-import fitur). Layar penuh yang menutupi desktop (lock/wizard) = komponen kernel di `Desktop.svelte`, **bukan** widget. Detail: [`20-widgets.md`](../../../docs/00-reference/50-workspace/20-widgets.md).
- **Daemon = milik widget** (launchd via `daemon:sync`), tapi `daemon:sync` **tidak** rebuild binary Go yang sudah ada — kalau ubah source daemon, build manual ke path runtime + kickstart, jangan percaya output "built".

## Mengadopsi UX yang dipoles (bukan asumsi)

Kalau meniru pola dari produk lain (mis. "ala macOS"), **riset dulu** perilaku aslinya (WebSearch/WebFetch) — jangan mengarang. Contoh nyata: Setup Assistant macOS itu full-screen tanpa kartu/stepper angka, ikon glyph per langkah, tombol di tengah bawah, transisi slide — bukan wizard-card generik. Setelah paham, adopsi dengan token/komponen `@dlabsos/ui`, dan **taruh keberanian di satu signature element**, sisanya tenang. Detail rasa visual biar user yang menilai; tugasmu memastikan strukturnya benar & idiomatik.

## Setelah selesai

1. Verifikasi sesuai loop di atas (interaktif → Opus review; fungsional → browser bukti; visual → build bersih + user menilai).
2. Update `docs/00-reference/50-workspace/*` yang relevan + `docs/index.yml` (atau delegasikan ke skill **docs-engineer**). Untuk plugin baru, tambah barisnya di README workspace.
3. Kalau ditujukan untuk dibagikan: ingatkan `php artisan plugin:pack {slug}` / `widget:pack {slug}` (+ install/uninstall). `@dlabsos/*` peer-dep, tak ikut di-zip.

## Referensi cepat

- Skeleton plugin per-file & packaging → skill **`plugin-engineer`**.
- Verifikasi interaktif di browser → skill **`qa-verification-engineer`**.
- Contoh plugin representatif: `plugins/DTabula/` (sidebar/list/detail, reuse `DatabaseService`). Skeleton minimal frontend-only: `plugins/DKit/` (cuma `manifest.json` + `frontend/`).
- Contoh fitur kernel bergerbang (lock/onboarding, boot-state, gerbang render, primitive+token+motion baru): [`60-lock-onboarding.md`](../../../docs/00-reference/50-workspace/60-lock-onboarding.md).
