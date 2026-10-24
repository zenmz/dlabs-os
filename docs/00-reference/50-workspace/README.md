# Workspace & Sistem Plugin — Index

> Topik ini berbentuk **folder**, bukan satu file, karena sudah jadi klaster 4 subsistem mandiri — lihat aturan skala dokumen di [`../../00-naming-convention.md`](../../00-naming-convention.md).

Dokumentasi arsitektur produk **personal workspace** — desktop environment Svelte di browser dengan plugin & widget custom.

## Sub-dokumen

| Dokumen | Isi |
|---|---|
| [`00-desktop-kernel.md`](00-desktop-kernel.md) | Window manager (`resources/js/kernel/desktop/` + komponen bersama `resources/js/kernel/components/`), theme (dark/light/auto), dialog & konfirmasi core (`ctx.ui`), background & styling scoping. |
| [`10-plugins.md`](10-plugins.md) | Sistem **plugin** (dock apps): struktur modul `plugins/{Nama}` + `plugins/{Nama}/frontend`, kontrak `mount`/`unmount` (`ctx` incl. `openWindow`), gotcha route model binding, pack/install/uninstall. **Tak mengenumerasi plugin konkret** — katalog = filesystem + README paket. |
| [`20-widgets.md`](20-widgets.md) | Sistem **widget** (surface desktop persisten rail/overlay/window): paket mandiri `widgets/{Nama}/frontend` + backend opsional `widgets/{Nama}`, kontrak `mountSurface`, kontrak daemon-milik-paket, pack/install/uninstall. Tak mengenumerasi widget konkret. |
| [`30-design-system.md`](30-design-system.md) | Design system `@dlabsos/ui`: atom `.dlabsos-*` + komponen `shared/ui/` (Sidebar/NavItem/Row/…), arsitektur CSS `@layer` (baseline native di `dlabsos-base`), aturan peer-dependency (tak divendor ke `.zip`). |
| [`40-skins.md`](40-skins.md) | **Sistem skin / tema runtime**: sumbu `data-skin` (tema kustom) ortogonal dari mode light/dark (`data-theme`); tema = paket CSS `resources/themes/{slug}` di-inject `<link>` runtime tanpa rebuild; `skinStore.js`/`ThemeController`; `theme:pack/install/uninstall`. Tak mengenumerasi skin konkret. |
| [`50-mcp-tools.md`](50-mcp-tools.md) | **MCP tools** — Laravel jadi MCP server (`laravel/mcp`); asisten AI mendapat "tangan" untuk baca/operasikan desktop. Kontrak plugin/widget menyumbang tool (`McpToolRegistry`), guardrail level plugin (aksi queued), dynamic load (event `PluginChanged` → invalidate sesi). |
| [`60-lock-onboarding.md`](60-lock-onboarding.md) | **Lock screen (PIN) & Welcome Wizard** — gerbang render layar penuh di `Desktop.svelte` (boot state inline), state `Setting` (`lock_pin`/`onboarding_completed`/…), `LockService`/`LockController`/`OnboardingController`, kunci layar UX (bukan auth sungguhan). |
| [`80-svelte-legacy-reactivity.md`](80-svelte-legacy-reactivity.md) | **Reaktivitas store runes di komponen Svelte legacy-mode** — kapan blok `$:`/template beku vs aman (dibuktikan dari kode hasil kompilasi), penjaga otomatis `test:js`, cara verifikasi runtime yang valid. |

## Konsep

Root `/` project ini adalah personal workspace — desktop environment di browser: window manager mengambang (drag, resize, minimize) yang me-load "plugin" custom sebagai jendela terpisah, dimulai kosong (tanpa window terbuka) dan diisi lewat dock.

**UI web-env (Nginx, Supervisor, Health, Projects, dst) sekarang ada di plugin DWebEnv** (Svelte, di dalam workspace) — bukan lagi halaman admin `/admin` terpisah. Admin server lama (Blade+Alpine) sudah dihapus; tidak ada lagi entry statis "Server Admin" di dock.

## Keputusan arsitektur

| Aspek | Pilihan | Alasan |
|---|---|---|
| Frontend desktop + plugin | **Svelte** (bukan Vue/React) | Compile ke vanilla JS tanpa runtime dibawa-bawa → tiap plugin jadi bundle kecil, sesuai target "UI enteng". |
| Pola integrasi Laravel | **Island architecture**, bukan Inertia.js | Inertia untuk SPA page-to-page routing; kebutuhan di sini adalah mount/unmount komponen ke window, bukan navigasi halaman. |
| Struktur plugin | Modul Laravel mandiri per plugin | Supaya plugin bisa di-export/import terpisah (lihat [`10-plugins.md`](10-plugins.md)) tanpa menyentuh kode inti. DWebEnv membuktikan pola ini skala penuh: controllers + models + migrations + services web-env semua di dalam paket. |
| Halaman admin lama | **Dihapus** (2026-07-16) | Digantikan penuh oleh DWebEnv. Tidak ada lagi Blade/Alpine di project ini. |

## Rute terkait

Setiap rute `/api/*` memasang penjaga asal inti `browser.origin` (ADR-125), kecuali rute yang dipanggil daemon/agent dengan middleware token — kontraknya di [`10-plugins.md`](10-plugins.md#rute-browser-wajib-memakai-penjaga-asal-inti).

| Route | Fungsi |
|---|---|
| `GET /` | Halaman desktop (`resources/views/workspace/index.blade.php`, `<body class="desktop-body">`), full-page, mount shell Svelte. Nama route: `workspace`. |
| `GET /workspace` | Redirect 301 ke `/` — URI lama, dipertahankan supaya bookmark/localStorage lama tidak mati. |
| `GET /api/plugins` | Daftar plugin terpasang (dari `PluginManager::all()`). |
| `GET\|PUT\|DELETE\|POST /api/lock/*` | Kunci layar PIN (status/pin/idle/verify) — `verify` di-throttle. CSRF-exempt. Lihat [`60-lock-onboarding.md`](60-lock-onboarding.md). |
| `POST /api/onboarding/complete` | Selesai wizard "Welcome" first-run. CSRF-exempt. |
| `GET /api/plugins/dtabula/*` | Route milik plugin DTabula, didaftarkan lewat `DTabulaServiceProvider`. |
| `GET /api/plugins/dwebenv/*` | Route milik plugin DWebEnv (workspaces, projects, nginx-locations, edges, graph, **dashboard/** health/nginx/supervisor/env-global/hosts/redis-keys/system, mkcert), didaftarkan lewat `DWebEnvServiceProvider`. Di-wrap `browser.origin` + `SubstituteBindings` eksplisit (lihat [`10-plugins.md`](10-plugins.md)). |
| `GET\|POST\|PUT\|PATCH\|DELETE /api/plugins/dcode/*` | Route milik plugin **DCode** (roots/files/file, git log/status/diff/branches, terminal config/close, workspaces/open-projects/projects/{project}/state/schedule untuk tab-bar multi-project + Jadwal, **tasks/agent/\*** untuk task-queue coding agent Fase 3, **mission-control/running** lintas-project Fase 5), didaftarkan lewat `DCodeServiceProvider`. Rute browser di-wrap `browser.origin` + `SubstituteBindings` eksplisit; `/agent/*` di grup sendiri tanpa penjaga asal, diproteksi shared-secret token (`VerifyAgentToken`, khusus daemon `dcode-agent`, bukan browser). Terminal PTY sendiri lewat WebSocket **langsung** ke daemon `termd` (`127.0.0.1:3031`), bukan via Laravel. Detail: [`plugins/DCode/README.md`](../../../plugins/DCode/README.md). |
| `GET\|POST\|PUT\|PATCH\|DELETE /api/plugins/dnetadmin/*` | Route milik plugin **DNetAdmin** (config daemon, hosts/observe/{host}/ports, **quarantine/arm-disarm + hosts/{host}/quarantine**) — riwayat & penamaan perangkat LAN + karantina (memutus perangkat via ARP blackhole, gate PIN kunci layar + audit). **Pemindaian & injeksi frame tidak lewat Laravel**: browser membuka SSE langsung ke daemon `dnetadmind` (`127.0.0.1:3032`), dan karantina di-eksekusi helper root `arp-guard` yang di-spawn daemon (pola metricsd/termd). Arm/disarm di-throttle. Di-wrap `browser.origin` (penjaga asal inti, ADR-125) + `SubstituteBindings` eksplisit. Detail: [`plugins/DNetAdmin/README.md`](../../../plugins/DNetAdmin/README.md). |
| `GET\|POST /api/ai-chat/*` | Route milik **widget** ai-chat (model/command/memory/persona/settings/kirim-pesan — daftar persisnya di `routes.php` widget itu, jangan disalin ke sini), didaftarkan lewat provider widget-nya. URI di-exempt CSRF di `bootstrap/app.php` (dipanggil via fetch). |
| `POST /mcp/dlabs` | **MCP server** Laravel (`laravel/mcp`, `routes/ai.php`) yang diakses asisten AI — tool recall/desktop/plugin. Bearer `AICHAT_MCP_TOKEN`. Lihat [`50-mcp-tools.md`](50-mcp-tools.md). |

(`/admin` sudah dihapus — admin server lama tidak ada lagi.)
