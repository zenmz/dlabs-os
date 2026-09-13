# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Instruksi untuk Claude Code di Repo Ini

Baca [`docs/README.md`](docs/README.md) **sebelum** mulai eksplorasi kode — itu adalah index dokumentasi project ini, disusun supaya sesi baru (manusia atau AI) tidak perlu crawling kode dari nol.

## Urutan baca yang disarankan

1. [`docs/README.md`](docs/README.md) — index, tentukan dokumen mana yang relevan dengan tugasmu.
2. [`docs/ADR.md`](docs/ADR.md) — **seluruh keputusan arsitektur yang masih berlaku, beserta alternatif yang sudah ditolak.** Dokumen ini dibagi per domain (§0 platform · §1 workspace · §2 kernel P2P · §3 lisensi & DMarket · §4 DWallet · §5 DMigrasi · §6 ketegangan yang belum selesai); **baca bagian yang relevan dengan tugasmu**, tak perlu dari awal sampai akhir. Wajib dibaca sebelum mengusulkan perubahan arsitektur — sebagian besar usulan yang terlintas sudah pernah dipertimbangkan dan ditolak dengan alasan. Keputusan baru dicatat di sini, bukan disebar ke dokumen klaster.
3. `.claude/handovers/pending-work.yml` — pekerjaan yang masih terbuka. Handover per sesi hanya ada kalau kerja perlu diteruskan; konvensi: [`.claude/handovers/README.md`](.claude/handovers/README.md).
4. `docs/00-reference/*` — kalau butuh detail arsitektur/struktur/skema sebelum mengubah kode.
5. [`docs/00-naming-convention.md`](docs/00-naming-convention.md) — kalau tugasmu menyentuh `docs/` (nambah/pindah/hapus file dokumentasi).

`docs/index.yml` = lookup mesin-terbaca (satu baris per dokumen), **opsional** — bukan bacaan wajib tiap sesi.

## Aturan penting spesifik repo ini

- **Single-user, localhost, macOS** — jangan tambahkan auth/RBAC/multi-tenancy, itu di luar scope project.
- **Mesin ini production** — jangan jalankan `bin/install.sh` langsung tanpa review dulu. Lihat [`docs/30-sessions/10-session-context.md`](docs/30-sessions/10-session-context.md) untuk detail.
- **UI = personal workspace Svelte** (`/`, island architecture — lihat [`docs/00-reference/50-workspace/README.md`](docs/00-reference/50-workspace/README.md)). Tidak ada Blade/Alpine di project ini.
- **Kode domain baru milik paketnya, bukan `app/`.** `app/` cuma untuk yang dibutuhkan setiap node; kalau sebuah subsistem bisa tak dipasang, ia paket. Inti dilarang `use App\Plugins\*` — pakai interface, event, atau registry (lihat `PinnedBlobRegistry`, `AuthorityEventStored`).
- **Plugin workspace baru** ikuti struktur `plugins/{Nama}/` (satu folder: PHP datar + `frontend/` + `daemon/`, `config/`, `Tests/`, `docs/` opsional) sesuai `00-reference/50-workspace/` — jangan taruh logic plugin di `app/Services/` inti.
- **Tiap paket custom punya repo sendiri** di org `dlabs-os` (ADR-013): isi repo = isi folder terpasang = isi `.zip`-nya. Di mesin pengembang foldernya **adalah** clone-nya (`git clone …/{Nama}.git plugins/{Nama}`); nama folder wajib sama dengan nama repo karena namespace PSR-4 diturunkan darinya. Paket bawaan (`"protected": true`) menyatu di `dlabs-os/core`.
- **Paket boleh membawa `CLAUDE.md` sendiri** (mis. [`plugins/DMigrasi/daemon/dmigrasi/CLAUDE.md`](plugins/DMigrasi/daemon/dmigrasi/CLAUDE.md), yang mendokumentasikan 120 kelas cacat yang didominasi kegagalan senyap). Baca sebelum menyentuh paket itu — cara mengujinya bisa berbeda dari bagian lain repo.
- **Rust `daemons/p2p/` = kernel, bukan domain logic** — jangan tambah semantik plugin (nama app/payload) ke Rust; pakai `ctx.p2p.mailbox` utk channel baru. Lihat [`docs/10-planning/30-p2p-mesh-fabric.md`](docs/10-planning/30-p2p-mesh-fabric.md).
- **Pekerjaan P2P (`daemons/p2p/`) dan Cloudflare Worker presence (`daemons/p2p/presence-worker/`, `wrangler`)** — jalankan sendiri secara otonom (build, `wrangler deploy`, `daemon:sync --slug=p2p`, restart daemon utk uji) tanpa nunggu konfirmasi tiap langkah, kecuali user secara eksplisit bilang jangan (mis. ada agent lain yang lagi kerja bareng di kode yang sama).
- **Keputusan arsitektur dicatat di [`docs/ADR.md`](docs/ADR.md), satu tempat.** Kalau kamu mengambil keputusan yang punya alternatif yang ditolak — tambahkan barisnya di sana, jangan sebar ke dokumen klaster. Keputusan yang digantikan tidak ditulis ulang: ia jadi satu baris `menggantikan:` di ADR penggantinya, tanpa coretan dan tanpa baris mati yang dibiarkan sebagai jejak.
- Setelah mengubah struktur/arsitektur signifikan, **update dokumen `docs/00-reference/` yang relevan** (dan `docs/index.yml`) di commit yang sama — jangan biarkan docs basi.
- **Handover tidak wajib.** Buat file handover di `.claude/handovers/` **hanya** kalau sesi perlu dipecah/diteruskan (kerja belum tuntas dalam satu sesi) atau diminta user. Kalau membuat: format `YYYYMMDD-NN-topik.md` (lihat [`.claude/handovers/README.md`](.claude/handovers/README.md)), satu file baru — jangan edit/timpa handover sesi sebelumnya, itu snapshot titik waktu. **Jangan hapus/edit handover lama secara otonom** (walau isinya sudah basi/terselesaikan) — boleh dihapus/dirapikan **hanya kalau user eksplisit minta**.
- **`pending-work.yml` = pekerjaan terbuka, bukan gudang riwayat.** Item selesai dihapus barisnya. Pengecualian: selama satu klaster belum tuntas, entri `done`/`reference` miliknya boleh ditahan sebagai arsip pembelajaran (klaster `dmigrasi` memakai keringanan ini). Begitu seluruh pekerjaan klaster tuntas — pindahkan dulu pelajaran yang masih bernilai ke `docs/` atau README paket, lalu hapus seluruh entri klaster itu. Detail: [`.claude/handovers/README.md`](.claude/handovers/README.md).
- **Lingkup test mengikuti yang disentuh** (ADR-039). Sentuh inti → `composer test:core`; sentuh satu paket → `php artisan test plugins/{Nama}/Tests` (atau `widgets/{Nama}/Tests`); `composer test` menyeluruh **hanya kalau user memintanya**. Test milik paket tinggal di `{paket}/Tests/`, bukan di `tests/` — itu yang membuat `--testsuite=Core` benar-benar berarti "OS saja".
- **Build image tak pernah menjalankan test** (ADR-038). Pengetesan milik lingkungan lokal; `Dockerfile`, `.deploy/`, dan `.gitea/workflows/` dijaga `tests/Feature/BuildExcludesTestsTest.php`. Pemeriksaan komposisi artefak di dalam pipeline (mis. `ls` paket di image jadi) boleh — itu menguji hasil build, bukan kode.
- **String user-facing baru wajib lewat `t()`/`ctx.t()`** (lihat [`docs/00-reference/50-workspace/90-i18n.md`](docs/00-reference/50-workspace/90-i18n.md)) — ekstraksi string existing di paket yang belum ikut i18n dilakukan **oportunistik** saat paket itu disentuh untuk kerja lain, bukan proyek terpisah.
- **Verifikasi browser: boleh untuk FUNGSI UI, tidak untuk rasa visual.** Yang boleh diuji sendiri di browser (screenshot, klik-klik via claude-in-chrome/Playwright) tanpa minta izin: perilaku yang bisa benar atau salah — navigasi, toggle/mode, dialog & popover benar-benar terbuka, state tersimpan & pulih sesudah reload, form terkirim, data yang tampil cocok dengan sumbernya, tak ada error console. Termasuk bug fungsional non-visual (logic salah, data salah, error runtime). Yang TETAP bukan ranahmu: menilai "kerasa enak dilihat/dipakai atau tidak" — komposisi, spasi, warna, timing animasi. Itu rasa visual manusia, user yang menilai sendiri. `npm run build` bersih tetap syarat minimum, bukan pengganti uji fungsi. Bersihkan tab yang kamu buka setelah selesai.

## Konvensi bahasa

- Nama file **kode** (`.php`, `.go`, `.rs`, `.svelte`, `.ts`, `.js`) dan identifier (fungsi, variabel, class, package/namespace) ditulis **bahasa Inggris**.
- Komentar kode ditulis **bahasa Inggris**, tunduk pada aturan isi di "Konvensi komentar kode" di bawah (WHY non-obvious saja, dilarang naratif-histori) — dua aturan ini saling melengkapi, bukan menggantikan.
- Dokumentasi (`docs/*.md`, `.claude/handovers/*.md`, README, `pending-work.yml`) — isi **dan** nama filenya — tetap **bahasa Indonesia**.
- **Pengecualian existing, dicatat sebagai utang bukan aturan permanen**: `plugins/DMigrasi/daemon/dmigrasi/` (218 file `.go`, nama package/fungsi/variabel Indonesia — `ekspr`, `gerbang`, `rakit`, `mesin`, `pratinjau`, `skrip`, `telusur`, dst) dan `plugins/DMigrasi/` masih memakai identifier Indonesia peninggalan; `daemons/drunner/` sudah dimigrasi seluruhnya ke bahasa Inggris. Migrasinya dilacak di `.claude/handovers/pending-work.yml` klaster `konvensi_penamaan_kode` — **jangan** dikerjakan sambil `dmigrasid` sedang memproses backfill aktif (restart daemon di tengah migrasi data = risiko kehilangan/duplikasi state).
- Kode **baru** yang ditulis di `plugins/DMigrasi/daemon/dmigrasi/` sejak aturan ini berlaku: identifier & nama file baru pakai bahasa Inggris. Komentar mekanisme-bug spesifik (pengecualian existing di "Konvensi komentar kode" di bawah) tetap boleh, ditulis dalam bahasa Inggris juga, kecuali istilah domain AHU yang memang tak punya padanan wajar (mis. nama service AHU seperti `PERSEROAN_PERORANGAN`) — itu dibiarkan apa adanya, bukan diterjemahkan.

## Konvensi komentar kode

- Default: tidak ada komentar. Tulis komentar **hanya** untuk WHY yang non-obvious — constraint tersembunyi, invariant halus, alasan pilihan implementasi yang tak jelas dari kode itu sendiri.
- **Batas panjang: satu baris pendek.** Jangan menulis blok komentar multi-baris atau docstring multi-paragraf. Kalau alasannya tidak muat satu baris, itu tanda perlu jadi nama fungsi/variabel yang lebih jelas, atau catatan di commit message/docs — bukan komentar makin panjang. Pengecualian: `plugins/DMigrasi/daemon/dmigrasi/` (lihat baris pengecualian di bawah) boleh komentar mekanisme-bug lebih dari satu baris karena kelas cacatnya memang butuh penjelasan runtut.
- **Dilarang** komentar naratif-histori: tanggal sesi debugging, "dulu pakai X sekarang Y", "ditemukan lewat QA manual tanggal Z", "KOREKSI (tanggal): ...", referensi ke nama task/redesign informal. Riwayat itu tempatnya di git log/commit message, bukan di kode yang dibaca berulang-ulang.
- **Dilarang** komentar yang mengklaim invariant/jaminan tanpa kode yang menegakkannya — kalau invariant itu penting, jawabannya satu fungsi/assertion di kode, bukan komentar yang bisa basi diam-diam tanpa ada yang sadar.
- Saat refactor/mengubah kode yang sudah dikomentari: hapus atau perbarui komentar yang jadi stale, jangan dibiarkan menyebut struktur/nama lama yang sudah tak ada.
- **Pengecualian**: `plugins/DMigrasi/daemon/dmigrasi/` punya konvensi sendiri ([`plugins/DMigrasi/daemon/dmigrasi/CLAUDE.md`](plugins/DMigrasi/daemon/dmigrasi/CLAUDE.md)) — komentar yang menjelaskan mekanisme bug spesifik memang disengaja di sana karena kelas cacatnya didominasi kegagalan senyap. Jangan terapkan aturan "no-history" di atas ke paket itu tanpa baca CLAUDE.md-nya dulu.
- Ada penjaga mekanis: `tests/Feature/CommentConventionTest.php` (jalan tiap `composer test`) menolak komentar yang mengandung tanggal ISO + kata kerja naratif ("ditemukan/terbukti/ketahuan/dulu/dst") di baris yang sama, di luar `plugins/DMigrasi/daemon/dmigrasi/`. Heuristiknya sengaja sempit (co-occurrence tanggal+kata kerja) supaya rendah false-positive — bukan pengganti review manual.

## Commands

```bash
composer run dev     # artisan serve + queue:listen + pail + vite, satu jendela (dev sehari-hari)
composer test         # SELURUH suite (inti + semua paket) — hanya kalau diminta
composer test:core    # testsuite Core: tests/Unit + tests/Feature (OS saja)
composer test:packages # testsuite Packages: plugins/*/Tests + widgets/*/Tests
php artisan test plugins/DMarket/Tests    # satu paket saja
php artisan test --filter=NamaTest        # satu test/class tertentu
php artisan test tests/Feature/HealthCenterTest.php  # satu file tertentu
vendor/bin/pint       # code style fix (Laravel Pint, PSR-12-based)
npm run dev            # Vite dev server (frontend saja, biasanya via composer run dev)
npm run build          # build produksi frontend — wajib jalan bersih setelah ubah Svelte/Blade/CSS
php artisan plugin:pack {slug}       # bungkus folder plugins/{Nama} jadi .zip
php artisan plugin:install {zip}     # install plugin dari .zip ke instalasi ini
php artisan plugin:uninstall {slug}  # copot plugin (hapus dir; --purge utk drop tabel, --force skip konfirmasi)
php artisan widget:pack {slug}       # bungkus folder widgets/{Nama} jadi .zip
php artisan widget:install {zip}     # install widget dari .zip (auto daemon:sync kalau ada blok daemon)
php artisan widget:uninstall {slug}  # copot widget (hapus dir; --purge utk drop tabel+artefak daemon, --force skip konfirmasi)
php artisan package:prune-noncore    # buang plugin/widget tanpa "protected": true (dipakai pipeline image core); {--dry-run}
php artisan daemon:sync              # build artefak daemon + suruh drunnerd muat ulang; plist hanya utk slug yg tak dipegang runner; {--slug=} {--purge} {--dry-run} {--abaikan-runner}
php artisan dproject:doctor          # periksa & bereskan data DProject yang tak dijaga FK (komentar yatim, berkas nyasar); {--dry-run} {--force}
```

Test framework: Pest 4 (`tests/Feature`, `tests/Unit`), DB testing pakai SQLite in-memory (lihat `phpunit.xml`). Tidak ada `pint.json` custom — Pint pakai preset default Laravel.

## Arsitektur (ringkas)

Detail lengkap ada di `docs/00-reference/` (baca di sana untuk kerja nyata) — ini cuma orientasi cepat:

- **Laravel = control plane single-user**, bukan multi-tenant. Tidak ada auth/login aktif meski tabel `users` ada.
- **Satu UI: personal workspace** (`/`, route `workspace`) — desktop environment Svelte di browser (island architecture, bukan Inertia). Admin server lama (`/admin`, Blade+Alpine) **sudah dihapus** (2026-07-16) — jangan cari/pakai lagi. Window manager di `resources/js/kernel/desktop/` (+ komponen bersama `resources/js/kernel/components/`); plugin custom **satu folder per app** di `plugins/{Nama}/` — PHP datar di akar (di-scan `PluginManager`), `frontend/` (kontrak `mount(container, ctx)`/`unmount()`), `daemon/{slug}/` kalau ada. Plugin bisa di-pack/install/uninstall via `plugin:pack`/`plugin:install`/`plugin:uninstall`.
- **Widget = surface desktop persisten** (kartu rail, panel overlay, window bawaan) — dipecah dari kernel jadi **paket mandiri** `widgets/{Nama}/` — `frontend/` (kontrak `mountSurface(id, container, ctx)`/`unmountSurface(id)`) + backend **opsional** PHP datar di akar (di-scan `WidgetManager`). Kernel desktop **tak hard-import** fitur konkret — semua lewat registry `kernel/widgetLoader.js`. Daftar widget terpasang = scan `widgets/*/manifest.json` (docs tak mengenumerasi; detail tiap paket di README-nya). Pack/install/uninstall via `widget:pack`/`widget:install`/`widget:uninstall`. Detail + kontrak: [`docs/00-reference/50-workspace/20-widgets.md`](docs/00-reference/50-workspace/20-widgets.md).
- **Web-env = plugin DWebEnv**, paket mandiri "1 paket": manajemen Nginx/Supervisor/Health/Projects/Hosts/Redis/Docker/DB/PHP-FPM ada di `plugins/DWebEnv/` (controllers + models + migrations + services server-management sendiri). **Inti (`app/`) 0-dependency ke plugin & widget** — abstraksi lewat interface `App\Contracts\ProjectDomainResolver`. `app/Services/` inti tinggal yang shared (`DatabaseService`, `AiConfigService` (dipakai widget AiChat), `LockService`, `P2pService`/`P2pAgentService`, `Concerns/MemoizedCache`). Selain control-plane web-env, inti memuat **hanya yang dibutuhkan setiap node**: `app/Licensing/` (gerbang lisensi), `app/KeyVault/` (kustodi kunci penandatangan), `app/Commerce/` (substrat order dua vertikal), `app/Mcp/`. Domainnya sendiri tinggal di paketnya — App Store di `plugins/DMarket/`, barang fisik di `plugins/DMarketGoods/`, ledger logam di `plugins/DWallet/`, dan perkakas penandatangan di paket **headless** `DMarketIssuance`/`DWalletIssuance` yang tak pernah ikut terkirim ke mesin yang bukan penerbit (ADR-016/017).
- **Daemon = milik paket.** Source di dalam paketnya, `{paket}/daemon/{slugDaemon}/` (tracked, ikut `widget:pack`); artefak build/runtime di `storage/daemons/{slugDaemon}/` (gitignored). Deklarasi lewat blok `"daemon"` di `manifest.json` — **widget** (`widgets/{Nama}/`), **plugin** (`plugins/{Nama}/`), **atau core** (`daemons/{slug}/manifest.json`, `kind:"core"` — mis. kernel P2P `p2pd`, `dmigrasid`; hanya daemon core yang masih tinggal di `daemons/`). Yang menjalankannya **`drunnerd`** (`daemons/drunner/`): ia memindai manifest sendiri, jadi paket yang dipasang menyala tanpa langkah manual. `daemon:sync` tetap membangun artefak dan menyuruh runner muat ulang; plist launchd hanya untuk mesin yang tak punya runner. Supervisor **tetap** untuk proses per-project DWebEnv. Detail: [`docs/00-reference/35-process-runner.md`](docs/00-reference/35-process-runner.md) dan [`docs/00-reference/50-workspace/20-widgets.md`](docs/00-reference/50-workspace/20-widgets.md).
  - **Metrics daemon** (`widgets/Metrics/daemon/metrics/`, Go, milik widget `metrics`) — proses terpisah, sampling CPU/RAM/disk, di-stream langsung ke browser via SSE (bukan lewat Laravel). Binary `storage/daemons/metrics/metricsd`.
  - **AI chat daemon** (`widgets/AiChat/daemon/ai-chat/`, Python, milik widget `ai-chat`) — proses persisten, pegang `ClaudeSDKClient` (Claude Agent SDK) per sesi chat. Diakses **hanya dari Laravel** (`AiChatService`) lewat TCP loopback `127.0.0.1:{port}` (`widgets/AiChat/manifest.json`) — **tidak pernah langsung dari browser**, sama seperti metricsd. Auth via `CLAUDE_CODE_OAUTH_TOKEN` di `widgets/AiChat/daemon/ai-chat/.env` sendiri (bukan `.env` Laravel).
- State app tersimpan di SQLite (`database/database.sqlite`) — model inti: `Project`, `ProjectProcess`, `Setting`, `User`; model web-env (`Workspace`, `DWebEnvProject*`) di plugin DWebEnv; model `AiChatSession` di widget AiChat.
- Sebelum mengubah apa pun di `plugins/` atau `widgets/`, baca [`docs/00-reference/50-workspace/README.md`](docs/00-reference/50-workspace/README.md) — ada gotcha route model binding (`SubstituteBindings` middleware wajib eksplisit) dan kontrak dialog (`ctx.ui.confirm`/`ctx.ui.dialog`, jangan bikin modal sendiri).
