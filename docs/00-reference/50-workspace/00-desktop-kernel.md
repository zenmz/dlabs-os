# Desktop Kernel (Window Manager)

> Bagian dari [Workspace & Sistem Plugin](README.md). Fokus: shell desktop inti — window manager, theme, dialog core, background. Sistem plugin ada di [`10-plugins.md`](10-plugins.md), widget di [`20-widgets.md`](20-widgets.md).

**`resources/js/kernel/desktop/`** (shell inti: window manager, dock, dialog, theme, background, + registry widget `widgetLoader.js`/`WidgetHost.svelte`/`widgetContext.js`) dan **`resources/js/kernel/components/`** (pustaka UI dipakai kernel & plugin: `InfoTooltip`, `draggableDialog`, `icons`, + komponen design system `components/ui/` — lihat [`30-design-system.md`](30-design-system.md)). `resources/js/kernel/desktop/main.js` adalah entry Vite (import `./Desktop.svelte`). Fitur konkret (metrics, greeting, ai-chat) **tidak lagi** di `kernel/desktop/features/` — sudah dipecah jadi paket widget di `widgets/{Nama}/frontend/*` (lihat [`20-widgets.md`](20-widgets.md)); kernel tak meng-import mereka langsung.

**`resources/js/kernel/lib/`** — helper JS polos (bukan komponen) yang dipakai bersama plugin & widget: `createPluginContext.js`, `dmarketStatus.js`, `markdown.js`, `diagram.js`, `formKeys.js`, `log.js`, `sidebarWidth.js`. Diimpor **relatif** (`../../kernel/lib/…`), bukan lewat alias — alias `@dlabsos/*` khusus komponen. Folder ini **bertes** (`kernel/lib/__tests__/`, ikut `npm run test:js`; ada juga `resources/js/__tests__/` untuk penjaga lintas-kernel seperti reaktivitas store & restricted shell), jadi aturan yang perlu dijaga lebih baik tinggal di sini daripada terkubur di dalam `.svelte` yang tak tersentuh harness. ⚠️ `markdown.js` (`safeRenderer`) **wajib** dipakai setiap panel yang menanam markdown lewat `{@html}` — `marked.use()` memutasi instance singleton, jadi panel yang memasang kebijakan sendiri menimpa kebijakan semua panel lain, bukan cuma miliknya. Renderer yang sama mengenali fenced-code ```` ```mermaid ```` / ```` ```dbml ````: keluarannya placeholder `<div data-dlabsos-diagram="{kind}" data-source="{encodeURIComponent}">` yang membungkus blok kode biasa, jadi panel yang tak menghidrasinya tetap menampilkan sumbernya. Panel yang mau diagram memanggil `hydrateDiagrams(rootEl)` dari `@dlabsos/ui` sesudah `{@html}` berubah, lalu memanggil fungsi pelepas yang dikembalikannya sebelum isi diganti. `diagram.js` memegang `renderDiagramSvg` dan pemetaan murni DBML → `erDiagram` (`dbmlToMermaid`); lihat [`30-design-system.md`](30-design-system.md) untuk primitive-nya.

> Tabel di bawah **selektif, bukan inventaris**: isinya file yang perilakunya perlu dijelaskan (ada keputusan/gotcha di dalamnya). Daftar lengkap = `ls resources/js/kernel/desktop/`. Yang ada di sana tapi sengaja tak diberi baris sendiri karena namanya sudah menjelaskan dirinya: `skinStore.js` (lihat [`40-skins.md`](40-skins.md)), `widgetLayoutStore.js`, `pipStore.js`/`PipHost.svelte` (picture-in-picture call), `p2pNotify.js`/`p2pCallNotify.js`, `DockIcon.svelte`/`DockContextMenu.svelte`, `BackgroundPickerDialog.svelte`, `LicenseGate.svelte` (dibahas di [`10-plugins.md`](10-plugins.md)), `LockScreen.svelte`/`lockStore.js`/`WelcomeWizard.svelte`/`onboardingStore.js` (lihat [`60-lock-onboarding.md`](60-lock-onboarding.md)).

| File | Peran |
|---|---|
| `kernel/desktop/windowStore.js` | State semua window (posisi, ukuran, z-index, minimized), persist ke `localStorage` (`workspace.windows.v1`, cache anti-flash) & server (`Setting` key `window_layout` via `GET`/`PUT /api/window-layout`, sumber kebenaran final). `openWindow({pluginSlug,title,width,height,args?,instanceKey?})`: `args` (data polos) diteruskan ke `mount()` plugin lewat `ctx.args` & ikut persist; kalau window yang cocok sudah terbuka, `args` yang dibawa (`null` termasuk, `undefined` tidak) **menggantikan** args tersimpannya lalu diserahkan ke `ctx.window.onArgs` (lihat [Args untuk window yang sudah terbuka](#args-untuk-window-yang-sudah-terbuka-ctxwindowonargs)); `instanceKey` melonggarkan dedup 1-window-per-slug → plugin bisa multi-instance (mis. terminal per-project, `instanceKey='project-{id}'`). **Identitas window (`id`) adalah UUID stabil** (`crypto.randomUUID()`, dibuat sekali di `openWindow()`, dikirim ke server sebagai `windowUid`) — **tidak pernah** direkonstruksi dari posisi array saat hydrate (skema lama `id = indeks array` menyebabkan Svelte keyed-each di `Desktop.svelte` salah reuse instance `Window` saat urutan berubah antar tab, sehingga slot window bisa menampilkan konten plugin lain — sudah diperbaiki 2026-07-29). **Sinkron realtime antar tab/desktop** via Laravel Reverb (WebSocket, channel publik `window-layout`, event `WindowLayoutUpdated` dipancarkan `WindowLayoutController::update()`): tiap PUT menyertakan `originId` (id tab pengirim) supaya tab pengirim mengabaikan gemanya sendiri; broadcast masuk ditunda selama `gestureActive` (drag/resize berlangsung, di-set dari `Window.svelte`) supaya tak "menyentak" gesture user. |
| `kernel/desktop/windowGeometry.js` | Aturan posisi window (fungsi murni, dites di `desktop/__tests__/`). **Titlebar wajib teraih**: `clampPosition(win, vw, vh)` membiarkan window keluar sebagian dari layar (seperti OS), tetapi `x ∈ [96 − width, vw − 96]` (`MIN_VISIBLE`) dan `y ∈ [0, vh − 40]` (`TITLEBAR_GRIP`), jadi titlebar tak pernah lewat tepi atas dan selalu ada ≥96 px yang bisa dipegang. Dipakai drag (`moveWindow`), load/hydrate/Reverb, resize browser, dan `resizeWindowFromEdge` (hanya tepi atas dibatasi `y ≥ 0`; tepi lain boleh melewati viewport; ukuran minimum tetap dihormati). **Window baru lahir utuh di dalam layar**: `openWindow` (cascade maupun child) memakai `clampInside` yang ketat; `fitToViewport(win, clamp)` menerima fungsi clamp-nya (default longgar). Ukuran tetap dikecilkan ke viewport lewat `reqWidth`/`reqHeight`. |
| `kernel/desktop/pluginLoader.js` | `import.meta.glob('../../plugins/*/main.js')` — Vite men-split tiap plugin jadi chunk terpisah, di-load lazy saat window dibuka. |
| `kernel/desktop/pluginRegistry.js` | Cache module-level manifest plugin (`load()` fetch `/api/plugins` idempoten, `getManifest(slug)` sync) — dipakai `Desktop.svelte` (boot) & `Window.svelte` (loader gating lisensi, butuh field manifest `license` yang tak tersedia dari `win.pluginSlug` saja). |
| `kernel/lib/cardRegistry.js` | Registry kartu chat (ADR-123): glob lazy `plugins/*/frontend/cards.js` diisolasi per paket, `ready()`, `kinds()`, `ownerOf(kind)`, `resolve(kind)`, `ensureOwnerCatalog(kind)`, `ownerLicenseBlocked(kind)`, `labelFor(kind)`, `rendererProps(kind, {ref, peer})`. Logika murninya di `kernel/lib/cardRegistryCore.js` (bertes). Lihat [Registry kartu chat](#registry-kartu-chat-frontendcardsjs). |
| `kernel/lib/callWindow.js` | `isCallHandlerWindow(w, slug)` — `p2pCallNotify.js` hanya menganggap window **utama** DChat (tanpa `instanceKey`) sebagai penjawab panggilan; window share dan peta peer milik paket yang sama tidak memasang listener call, jadi menghitungnya membuat offer masuk hilang tanpa notifikasi. Bertes. |
| `kernel/desktop/widgetLoader.js` | Registry paket **widget** — `import.meta.glob('../../widgets/*/manifest.json', {eager})` (metadata surface) + `../../widgets/*/main.js` (lazy). `listWidgetSurfaces()`, `findWindowSurface(key)`, `loadWidget(slug)`. Lihat [`20-widgets.md`](20-widgets.md). |
| `kernel/desktop/WidgetHost.svelte` | Render container per surface `rail`/`overlay` dari `listWidgetSurfaces()`, mount tiap surface via `mountSurface()` paket-nya. Dipakai di `Desktop.svelte`. |
| `kernel/desktop/widgetContext.js` | `buildWidgetCtx()` — rakit `ctx` widget (`{ openWindow, theme, ui, p2p, license, apiBase }`), memutus import langsung widget→internal kernel. |
| `kernel/desktop/Window.svelte` | Frame window ala macOS (traffic-light dots, drag titlebar, resize handle), mount/unmount konten — surface window paket widget (`findWindowSurface` → `mountSurface`) **atau** plugin (lewat `pluginLoader.js`). `BUILTIN_LOADERS` kini kosong (fallback saja). Merakit `ctx` yang dikirim ke `mount()` plugin & `mountSurface()` widget — `ctx` plugin kini memuat `openWindow` juga (paritas dengan `ctx` widget), jadi plugin bisa membuka window plugin lain (mis. "Buka terminal di sini"). **Loader gating**: sebelum mount, cek manifest `license.required` (plugin via `pluginRegistry`, widget via field `license` di surface `listWidgetSurfaces()`) — kalau entitlement tak aktif, mount `LicenseGate.svelte` alih-alih plugin/widget (lihat [`60-licensing/`](../60-licensing/README.md)). |
| `kernel/desktop/Desktop.svelte` | Dock (launch plugin dari `/api/plugins`, draggable-reorder) + taskbar (restore window minimized) + render semua window aktif + mount `Background` + `WidgetHost` (semua surface widget: rail/overlay). Tak lagi hard-import fitur konkret. (Entry statis "Server Admin" sudah dihapus.) |
| `kernel/desktop/Launchpad.svelte` | Panel **"Applications"** — surface kernel untuk mencari & membuka app (lihat bagian [Launchpad](#launchpad-applications) di bawah). Logika kategori/pencarian/navigasi grid ada di `kernel/lib/launchpad.js` (bertes), komponennya murni presentasi. |
| `kernel/lib/placement.js` | Penempatan lapisan yang muncul **di titik kursor** (context menu desktop): `placeAtPoint()` → flip ke sisi seberang titik kalau mepet tepi, clamp kalau flip pun tak muat, `maxHeight` kalau lebih tinggi dari layar. Bertes (`kernel/lib/__tests__/placement.test.js`). Tanpa pemeriksaan ini, menu yang ditaruh persis di `clientX/clientY` bisa hampir seluruhnya jatuh di luar viewport saat klik kanan dekat pojok kanan-bawah. **Bukan** untuk lapisan yang ter-anchor ke elemen (tooltip/dropdown/popover) — itu tetap bits-ui, yang sudah membawa floating-ui. Pendamping `clampToBounds()` untuk kotak yang **diseret** (`FloatingPanel`, `PipHost`): jepit saja, **tanpa** flip — kotak yang melompat ke sisi seberang di tengah gerakan terasa seperti bug. Konsumen: `desktop/ContextMenu.svelte`, `ui/layout/FloatingPanel.svelte`, `desktop/PipHost.svelte`, plus panel catatan milik plugin DCode. |
| `kernel/desktop/dockStore.js` | Store keadaan dock: `dockOrder` (urutan) + `dockHidden` (slug yang dicabut user dari rail). `loadDock()` mengambil keduanya sekali, `saveDockOrder()`/`saveDockHidden()` menulis balik lewat `GET`/`PUT /api/dock-order` (`Setting` key `dock_order` & `dock_hidden`, bukan `localStorage` — supaya konsisten lintas browser). PUT mengirim **hanya field yang berubah**; controller juga menulis per-field, kalau tidak jalur reorder akan mengosongkan daftar tersembunyi (dan sebaliknya). `orderApps()` merge urutan tersimpan dengan daftar app live dari `/api/plugins`. |
| `kernel/lib/dockLayout.js` | Penempatan rail (bertes, `kernel/lib/__tests__/dockLayout.test.js`): `computeDockLayout()` → `{icon, gap, cols, scroll}` dan `insertionIndex()` untuk drag-reorder. Lihat [Rail dua kolom](#rail-dua-kolom) di bawah. |
| `kernel/desktop/desktopIconStore.js`, `DesktopIcons.svelte`, `DesktopIcon.svelte`, `kernel/lib/desktopIcons.js` | Pintasan app di area desktop — lihat [Ikon desktop](#ikon-desktop) di bawah. |
| `kernel/desktop/Background.svelte` | Background animasi desktop — foto abstrak dari Unsplash (`images.unsplash.com`, hotlink langsung, bukan di-download ke repo) sebagai layer dasar dengan efek Ken Burns (scale+pan pelan, 50s), ditutup tint pastel + beberapa blob gradient blur tipis di atasnya untuk shimmer tambahan. Semua layer bereaksi halus ke posisi mouse (parallax, rAF-throttled, `pointer-events: none`). Nonaktif kalau `prefers-reduced-motion: reduce`. Karena hotlink eksternal, foto tidak akan tampil tanpa koneksi internet — fallback-nya gradient CSS statis di `.desktop-background`. |

Fitur konkret (metrics, greeting, ai-chat) kini jadi **paket widget** (`widgets/{Nama}/frontend/*`) — detailnya di [`20-widgets.md`](20-widgets.md).

Urutan ikon dock bisa diubah dengan **tekan-tahan lalu geser** (bukan drag-handle terpisah) — klik singkat tetap membuka app seperti biasa; drag baru aktif kalau pointer bergerak melewati threshold kecil sebelum dilepas. Ikon lain slide ke slot barunya lewat `svelte/animate`'s `flip` (bawaan Svelte, tanpa dependency drag-and-drop eksternal). Urutan final disimpan server-side lewat `PUT /api/dock-order` (`DockOrderController`, `App\Models\Setting` key `dock_order`) — dock ikon `dsystem` (Pusat Sistem) **selalu dipin** di bawah divider, tidak ikut mekanisme reorder ini.

### Keanggotaan dock

Rail = seluruh app **minus** `dock_hidden`. Opt-out, bukan whitelist: plugin yang baru di-install harus muncul sendiri di rail — kalau `dock_order` yang jadi daftar keanggotaan, plugin baru lahir tak terlihat dan `plugin:install` kehilangan satu-satunya umpan balik visualnya.

Dua pintu: klik kanan ikon dock → **Cabut dari Dock**; klik kanan ubin Launchpad → **Pasang di Dock** / **Cabut dari Dock**. Launchpad sengaja menerima daftar **penuh** (`userApps`, bukan `dockApps`) — app yang dicabut hanya bisa ditemukan lagi di sana.

`dsystem` tak bisa dicabut, dijaga **dua tempat**: item menunya disembunyikan, dan `DockOrder::PINNED_SLUGS` menolaknya di validasi controller. Saat plugin di-uninstall, `DockOrder::removeHidden()` ikut dipanggil berdampingan dengan `DockOrder::remove()` — slug tersembunyi yang mengendap akan menyembunyikan plugin yang kebetulan dipasang lagi dengan slug sama.

### Rail dua kolom

Urutan degradasi saat rail kehabisan ruang vertikal, berhenti di yang pertama muat: **(1)** satu kolom ukuran penuh → **(2)** satu kolom, ikon+gap diinterpolasi turun 48px→32px → **(3)** dua kolom ukuran penuh → **(4)** dua kolom diinterpolasi turun → **(5)** dua kolom minimum + scroll. Kolom kedua ditawarkan **sesudah** penyusutan, bukan sebelum: rail yang melebar memakan area desktop yang dipakai window & ikon, sementara menyusut tidak.

`.desktop-dock` karena itu **grid**, bukan flex-column; `--dock-cols` di-set inline dari `computeDockLayout()`. Ikon Launchpad, kedua divider, dan blok DSystem diberi `grid-column: 1 / -1` sehingga rail tetap terbaca "launcher · app · sistem" tanpa slot ompong. `animate:flip` tetap bekerja tanpa perubahan — ia menganimasi posisi terukur, bukan urutan flex.

⚠️ Drag-reorder **tidak boleh** membandingkan Y saja. Di dua kolom, dua ikon bertetangga horizontal punya Y identik, jadi comparator sumbu-Y menaruh item di slot yang salah tanpa error apa pun. `insertionIndex()` membandingkan X *dan* Y dalam urutan baca dan berlaku untuk satu maupun dua kolom — jadi tak ada percabangan per-mode. Ambang mulai-drag juga 2D (`Math.hypot`): geser mendatar ke kolom sebelah adalah drag yang sah.

## Ikon desktop

Pintasan app di area desktop: dobel-klik membuka (lewat `launch()` milik `Desktop.svelte`, yang sudah menangani `app.link` + dedup window — **bukan** `openWindow()` langsung), seret menempel ke grid, bisa dipilih beramai-ramai.

| Berkas | Peran |
|---|---|
| `kernel/lib/desktopIcons.js` | Logika murni & **bertes** (`__tests__/desktopIcons.test.js`): `gridMetrics()`, `cellToRect()`/`pointToCell()`, `findFreeCell()` (ring Chebyshev + tie-break Euclidean), `cellsInRect()` (rubber band), `moveSelection()`, `arrangeAll()`, `firstFreeCell()`. |
| `kernel/desktop/desktopIconStore.js` | `desktopIcons` + `selectedIcons`; `GET`/`PUT /api/desktop-icons` (`Setting` key `desktop_icons`, server-only tanpa cache `localStorage` — susunan ikon tak menyebabkan flash yang perlu ditambal). |
| `kernel/desktop/DesktopIcons.svelte` | Layer: render, seleksi, rubber band, seret banyak. |
| `kernel/desktop/DesktopIcon.svelte` | Satu ubin (glyph + label). |

Yang menahan implementasi ini tetap benar:

- **Jangkar KIRI, bukan kanan.** Kebiasaan macOS menaruh ikon di kanan, tapi di desktop ini tepi kanan ditempati rail widget (`widgetLayoutStore` menaruh surface `rail` di kolom grid paling kanan) — ikon pertama langsung tertimbun di belakangnya. Kolom 0 = tepat di kanan dock; ruang yang disisakan (`railWidth`) **diukur dari `getBoundingClientRect()` rail sungguhan**, bukan dihitung ulang dari `dockIconSize × dockCols`: rail punya gutter & margin negatif sendiri di mode scroll, jadi rumus tandingan meleset persis di keadaan terpadat. Diukur sesudah `tick()` — sebelum itu rect masih memuat ukuran rail yang lama.
- **Layer dirender di dalam `.desktop-backdrop`, sebelum `<WidgetHost />`** — supaya ikut `translateY` saat pindah Space (di luar itu ikon menggantung di atas app full-screen), dan supaya widget menang saat berhimpit.
- **Pembungkus `ContextMenu` wajib `display: contents`** (prop `triggerClass`). Tanpa itu tiap ubin menyisakan `<div>` setinggi nol yang ikut jadi target pointer, dan pemeriksaan "pointer mendarat di area kosong" (`event.target === layerEl`) meleset sehingga rubber band tak pernah mulai. Hal yang sama berlaku di ubin Launchpad, di mana pembungkus itu juga merebut posisi sel `<Grid>`.
- **Escape memakai fase BUBBLE di window, tanpa `stopPropagation`.** Versi fase-capture menelan Escape milik Launchpad (yang menghentikan propagasinya sendiri), sehingga panel tak bisa ditutup selama ada ikon terpilih.
- **`openContextMenu()` menambahkan `.desktop-icon` ke daftar selektornya, BUKAN layer-nya** — layer menutupi seluruh desktop, dan menambahkannya mematikan menu klik-kanan wallpaper sepenuhnya.
- **Validasi `items` pakai `present`, bukan `required`.** Menghapus pintasan terakhir mengirim daftar kosong; `required` menolaknya 422, dan store menelan kegagalan simpan tanpa toast (konvensi error di bawah) — ikon itu akan hidup lagi tiap reload tanpa tanda apa pun.
- Route `api/desktop-icons` terdaftar di pembebasan CSRF (`bootstrap/app.php`), sejajar `api/dock-order`.

## Launchpad ("Applications")

Panel melayang ala macOS 26 untuk **menemukan** app — dock kiri perannya menyempit jadi "favorit yang di-pin". Dibangun sebagai **surface kernel** (`kernel/desktop/Launchpad.svelte`), bukan plugin/widget: launcher itu fungsi dasar OS, tak boleh bisa di-uninstall & tak butuh lisensi.

- **Daftar app** datang dari `Desktop.svelte` sebagai prop (`userApps` + `dsystem`), sudah lewat `orderApps()` — jadi urutan default-nya sama dengan dock. Komponen ini **tidak fetch `/api/plugins` sendiri**: data app baru boleh dimuat setelah unlock + onboarded (`maybeBoot()`).
- **Membuka app** lewat prop `onLaunch` = `launch()` milik `Desktop.svelte` (sudah menangani `app.link` + dedup window). Jangan panggil `openWindow()` langsung dari panel.
- **Overlay** menumpang `<Modal bare shadow={false} draggable={false}>` (`@dlabsos/ui`) — backdrop, focus trap, dan **Escape yang `stopPropagation`** semuanya sudah benar di sana. Ini bukan detail kosmetik: Escape global di `Desktop.svelte` dipakai `exitSpace()`, jadi overlay yang membiarkan Escape menembus akan ikut mengeluarkan user dari space full-screen.
- **Kategori** dibaca dari field manifest `category` (lihat [`10-plugins.md`](10-plugins.md)); nilai tak dikenal/tak ada jatuh ke **Lainnya**. Tab hanya menampilkan kategori yang benar-benar terisi, dan disembunyikan sama sekali kalau cuma tersisa "Semua".
- **Logika yang bisa gagal senyap** (kategori, peringkat hasil cari, navigasi panah di grid) tinggal di `kernel/lib/launchpad.js` dengan test `kernel/lib/__tests__/launchpad.test.js` — repo ini tak punya harness test komponen Svelte, jadi apa pun yang salahnya "kelihatan wajar" tak boleh tinggal di dalam `.svelte`.
- Jumlah kolom untuk ArrowUp/Down dibaca dari **`getComputedStyle().gridTemplateColumns` grid yang sudah di-layout**, bukan dihitung ulang dari lebar/minmax — `auto-fit` punya aturannya sendiri.

Empat pintu masuk, semuanya di `Desktop.svelte`:

| Pintu masuk | Catatan |
|---|---|
| Ikon dock paling atas | Di-pin di luar `.desktop-dock-flip` → tak ikut drag-reorder & tak masuk `dock_order`. Slug anchor-nya `launchpad` (bukan slug plugin mana pun) supaya tak bentrok dengan target genie minimize di `Window.svelte`. |
| `F4` / `⌘⇧A` | Di-cek **sebelum** guard `isEditableTarget` supaya tetap jalan saat fokus di kolom teks plugin. `⌘Space` sengaja dihindari (direbut Spotlight macOS), `⌘K` disisakan untuk `CommandPalette`. |
| Klik kanan desktop | Item `Applications…` paling atas di `ContextMenu.svelte`. |
| Hot corner **kanan-bawah** | Zona 8×8px + jeda 250 ms (pointer yang cuma lewat tak memicu), dengan pil penanda yang muncul samar saat pointer mendekat & ikut sembunyi saat `inSpace` (sama seperti dock). **Bukan kiri-bawah**: dock hidup di tepi kiri dan tingginya tumbuh mengikuti jumlah plugin sampai `viewport-20px`, sementara pil duduk di `viewport-32px` — dua plugin lagi sudah saling tindih. Sudut kanan-bawah kosong di layout ini. |

⚠️ Panel dirender sebagai sibling `DialogHost`/`ToastHost`, **bukan** di dalam `.desktop-backdrop` — backdrop ikut `translateY` saat pindah space dan akan menyeret panel keluar viewport. Hotkey & hot corner dijaga `$locked`/`$onboarded`: listener globalnya hidup juga saat lock screen menutupi desktop (yang di-gate markup-nya, bukan komponennya).

**Aturan visual yang menahan panel ini tetap terbaca** (semuanya lahir dari audit terukur 2026-08-22, bukan selera):

- **Jangan pakai token *glass* untuk elemen di ATAS panel glass.** Ubin ikon sempat memakai `--dlabsos-surface-soft` (putih 60%) + border `--dlabsos-surface-border` (putih 65%) di atas panel `--dlabsos-surface` (putih 62%) — hasilnya praktis tak terlihat di light theme. Ubin sekarang **solid**: `--dlabsos-panel-bg-muted` + `--dlabsos-panel-border`. Aturan yang sama berlaku untuk garis: pemisah di dalam panel pakai `--dlabsos-divider-solid`, bukan `--dlabsos-divider`.
- **`flex-shrink: 0` untuk header & baris meta.** Tanpa itu, panel yang kekurangan ruang vertikal (viewport pendek) memeras keduanya lebih dulu dan teks tab kategori terpotong horizontal di tengah huruf — bukan grid yang jadi scroll.
- **Sorotan ubin = ring biru + terangkat**, bukan isian biru solid (ubinnya memuat ikon berwarna): `0 0 0 3px rgb(var(--dlabsos-blue-rgb) / .35)` — pola kartu terpilih `ThemeDialog`, dipadu `translateY(-2px)` ala `DockIcon`.
- **Jangan pakai atribut `title` untuk deskripsi app** — itu memunculkan tooltip *native* browser (lambat, bergaya OS, bisa satu paragraf) sementara dock di sebelahnya memakai tooltip kustom. Deskripsi app yang tersorot tampil di baris keterangan panel; barisnya selalu ada supaya panel tak melompat.
- **Grid yang bisa di-scroll wajib punya penanda**: macOS memakai overlay scrollbar yang tak terlihat, jadi fade `mask-image` di tepi mengikuti pola `buildDockMaskImage()` milik dock. Pemicunya `results` **dan** `resize` — tinggi panel terikat `78vh`, jadi jendela yang mengecil bisa membuat grid mulai bisa di-scroll tanpa perubahan `results` sama sekali.
- Tombol clear bawaan WebKit (`::-webkit-search-cancel-button`) dimatikan **global** di `app.css` — sampai audit ini tak ada satu pun aturan untuknya di repo, jadi ia muncul sebagai glyph "×" biru gaya sistem di ujung kanan setiap `<input type="search">`.


⚠️ Catatan penting: `import.meta.glob` di-resolve **saat build time**, jadi menambah plugin/widget baru butuh `npm run build` ulang (atau restart `npm run dev`) — bukan hot-swap runtime tanpa rebuild. Ini keputusan sadar (lihat tabel pack/install/uninstall di [`10-plugins.md`](10-plugins.md) & [`20-widgets.md`](20-widgets.md)), bukan bug.

## Theme (dark/light/auto)

`resources/js/kernel/desktop/themeStore.js` — satu store Svelte dipakai bareng oleh seluruh desktop: `theme` (writable, `'light'|'dark'|'auto'`, persist `localStorage` key `workspace.theme.v1`) dan `resolvedTheme` (derived, `'auto'` di-resolve ke preferensi OS lewat `prefers-color-scheme`, reaktif kalau preferensi sistem berubah). `resolvedTheme` men-subscribe dan menulis `document.body.dataset.theme` — semua styling dark/light digerakkan dari atribut ini.

Palet warnanya didefinisikan sebagai CSS custom property (`--dlabsos-blue`, `--dlabsos-green`, `--dlabsos-warn`, `--dlabsos-danger`, `--dlabsos-surface`, `--dlabsos-surface-soft`, `--dlabsos-text`, `--dlabsos-text-muted`, `--dlabsos-status-muted`, dst — lihat `resources/css/app.css`) di `body` (light) & `body[data-theme='dark']` (dark), disample dari logo dLabs (`resources/assets/logo-*.png`: biru `#2088C3`, hijau `#5CD313`). **Prefix `dlabsos`** (bukan `dl` lagi sejak 2026-07-17) — selaras alias `@dlabsos/ui`; token `--dlabsos-*`, kelas `.dlabsos-*`. Kelas chrome shell pakai prefix `.desktop-*`. Rincian lapis & override per-modul: [Arsitektur CSS](30-design-system.md#arsitektur-css-kernelcore--desktop--plugin--widget).

Plugin **otomatis mewarisi** var ini lewat cascade DOM biasa (plugin di-mount di dalam `.desktop-window-body`, yang tetap di dalam `<body>` yang sama) — pakai `var(--dlabsos-text)`, `var(--dlabsos-surface)`, dst di CSS plugin supaya ikut berubah pas user ganti tema, tanpa perlu logic JS apa pun. Kalau plugin butuh tahu tema secara reaktif di level JS (bukan cuma CSS), import store-nya langsung: `import { resolvedTheme } from '../../kernel/desktop/themeStore.js'` (aman di-import lintas-plugin karena tetap satu build Vite yang sama) — `ctx.theme` yang dikirim ke `mount()` cuma snapshot sekali saat window dibuka, bukan reaktif.

Toggle tema ada di context menu desktop (klik kanan di background kosong → "Ubah Tema…") — bukan `<select>`, tapi dialog visual (`ThemeDialog.svelte`) ala macOS System Settings ▸ Appearance: tiga kartu preview Light/Dark/Auto, klik = langsung apply.

Store bahasa aktif sejajar pola `themeStore.js` di atas tapi hidup di `kernel/desktop/localeStore.js` — ia menjembatani `locale` (sumber kebenarannya `lib/i18n/index.js`, dibutuhkan sebelum frame pertama) ke persistensi server (`Setting` key `locale`). Detail lengkap runtime i18n: [`90-i18n.md`](90-i18n.md).

## Chrome window: footer & inspector (`ctx.window`)

**Kontrak resmi (2026-08-16)**: plugin **tidak** menggambar status bar atau panel detail kanan sendiri. Keduanya milik chrome window — dirender `WindowChrome.svelte` (`@dlabsos/ui`), state-nya di `resources/js/kernel/desktop/windowChromeStore.js` (berkunci `windowId`, pola sama `pipStore.js`), dan diekspos ke plugin lewat `ctx.window` yang dirakit `Window.svelte`.

Struktur DOM-nya:

```
.dlabsos-window                (flex column)
├─ .dlabsos-window-titlebar
├─ .dlabsos-window-main        (flex ROW)
│  ├─ .desktop-window-body     (flex:1 — mount-point plugin)
│  └─ .dlabsos-window-inspector (panel kanan, lebar px)
└─ .dlabsos-window-footer      (hanya dirender kalau ada isi)
```

Yang penting: footer & inspector adalah **flex-child**, bukan overlay. Body window **menyusut**, jadi baris terakhir konten tak mungkin tertutup — ini yang memperbaiki cacat `.dlabsos-statusbar` lama yang `position:absolute` dan memaksa plugin menambal `padding-bottom` sendiri.

### Footer

```js
ctx.window.setStatus({
  state: 'idle' | 'running' | 'done' | 'failed',   // mewarnai seluruh baris
  left:  ['12 online', { text: '11 belum dikenal', tone: 'warn' }],
  right: [{ text: 'Pindai 5 jam lalu', tone: 'dim' }],
});
ctx.window.clearStatus();   // footer HILANG sama sekali (bukan bar kosong)
```

Item = **data polos**, bukan markup: `{ text, tone?, icon?, title?, onClick?, spinner? }`. String telanjang otomatis dinormalkan jadi `{ text }`. `tone`: `dim` | `muted` | `warn` | `danger` | `success`. `icon` dirujuk **dengan nama** lewat registry `kernel/components/icons.js` (nama baru = tambah entri di sana) — sengaja bukan komponen, supaya kontraknya bisa dipanggil dari JS mana pun. Item ber-`onClick` dirender sebagai tombol (mis. branch git di DCode yang membuka layout Git).

Karena isinya data, panggil ulang `setStatus()` tiap kali berubah — dari `$:` (legacy) atau `$effect` (runes). **Panggil hanya dari blok reaktif**, jangan dari `setTimeout`/kelanjutan `await` mentah: blok reaktif tak pernah jalan lagi setelah komponennya dibongkar, sedangkan timer/promise yang menyusul bisa menulis status untuk window yang sudah ditutup dan menghidupkan kembali entri chrome-nya.

Item yang tak punya `text`, `icon`, maupun `spinner` **dibuang** — termasuk hasil idiom penjaga `angka && {…}` yang menghasilkan `0`, dan `teks && {…}` yang menghasilkan `''`. Tanpa penyaringan itu, footer menampilkan span kosong yang tetap memakan `gap` dan terlihat seperti spasi menggantung. Kontrol yang **diisi/diklik** (field teks, dsb) tidak masuk sini: footer tempat status, bukan tempat kontrol — taruh di `<Toolbar>` dalam konten.

### Inspector (panel kanan)

```js
const el = ctx.window.inspector.open({ title: '192.168.100.12', width: 340 });
instance = mount(HostDetail, { target: el, props: { … } });   // Svelte 5: mount() dari 'svelte'

ctx.window.inspector.setTitle('192.168.100.45');   // ganti judul tanpa membongkar isi
ctx.window.inspector.onClose(fn);                  // user menekan X di header (kernel)
ctx.window.inspector.close();                      // programatik — TIDAK memicu onClose
```

Kernel menggambar bingkainya: header (judul + tombol lipat + tombol tutup), pegangan seret di tepi kiri, dan state terlipat (menyisakan lidah tipis untuk membukanya lagi). Plugin cuma mengisi badan.

Catatan penting:
- `open()` mengembalikan elemen **seketika** — elemennya dibuat store (detached) lalu disisipkan `WindowChrome`, jadi plugin tak perlu menunggu Svelte selesai merender panelnya.
- `open()` **idempotent**: dipanggil ulang saat panel terbuka mengembalikan kontainer yang sudah dikosongkan. Plugin tetap wajib `unmount()` instance lamanya **sebelum** memanggil `open()` lagi — kernel tak tahu komponen apa di dalam sana.
- Komponen yang di-mount hidup **di luar** pohon komponen plugin, jadi Svelte tak membongkarnya sendiri: `unmount()` di `onDestroy`.
- Prop yang berubah selagi panel terbuka sebaiknya lewat **store** yang dioper sekali (bukan prop biasa, yang cuma jadi snapshot saat mount) — kalau tidak, satu-satunya cara menyegarkan adalah remount, yang membuang isi form yang sedang diketik.
- `onClose` sengaja **tidak** ikut terpicu oleh `close()` programatik: kalau ikut, plugin yang memanggil `close()` dari dalam handler-nya sendiri gampang membuat lingkaran.
- Panel detail milik chrome window, bukan markup plugin, jadi ia **tidak** ikut hilang saat cabang markup yang memunculkannya mati — **syarat tampilnya harus ditulis eksplisit**, kalau tidak panel tetap nangkring di kanan saat user pindah tampilan. Lihat `dnetadmin/App.svelte` (`syncInspector(view === 'devices' && … ? selectedHost : null)`).
- Status **terlipat** di-reset tiap panel dibuka dari keadaan tertutup: melipat adalah keputusan user tentang panel yang sedang itu, bukan preferensi abadi. Tanpa reset, memilih item berikutnya cuma memunculkan lidah tipis dan terasa seperti klik yang tak terjadi apa-apa.

### Persistensi

Lebar & status lipat inspector disimpan **per window** (bukan per plugin — dua window dari plugin yang sama boleh berbeda) di field `chrome` pada record window `windowStore.js`, ikut jalur `saveWindowLayout()` yang sudah ada (localStorage + `Setting window_layout` + sinkron realtime antar-tab). Karena itu `WindowLayoutController` **wajib** mendaftarkan rule `windows.*.chrome` — `validate()` cuma mengembalikan key yang dideklarasikan, jadi field tak terdaftar dibuang diam-diam dan state-nya hilang tiap reload tanpa satu pun error.

`saveWindowLayout()` bersifat **berurutan** (`kernel/lib/serialSave.js`): paling banyak satu PUT sedang berjalan, dan panggilan selama PUT berjalan dilebur menjadi satu PUT susulan yang membawa state terbaru. PUT paralel bisa di-commit server dalam urutan acak. Klik tombol tutup di titlebar memicu commit `pointerup` (payload masih berisi window) tepat sebelum PUT dari `close`; kalau yang pertama tiba belakangan, window yang sudah ditutup hidup lagi setelah reload.

Lebar di-clamp 240–640 px; dobel-klik pegangan = balik ke lebar default. Argumen `width` di `open()` cuma **usulan**: ia diabaikan kalau window itu sudah punya lebar hasil seretan user.

Widget surface `kind:'window'` mendapat `ctx.window` yang sama lewat `buildWidgetCtx({ windowId })`; surface rail/overlay mendapat `null` (tak punya chrome window untuk diisi).

### Args untuk window yang sudah terbuka (`ctx.window.onArgs`)

`openWindow()` men-dedup per `pluginSlug`+`instanceKey`, jadi app lain yang membuka window yang sudah ada hanya memfokuskannya. Args yang dibawa panggilan itu diserahkan ke window tersebut (ADR-126):

```js
const off = ctx.window.onArgs?.((args) => openFrom(args));   // `?.`: kernel < 1.4.0 tak punya hook ini
// off() melepas; listener juga dibuang kernel saat window dibongkar/ditutup.
```

- **Hanya untuk window yang sudah hidup.** Args saat window lahir tetap dibaca dari `ctx.args`; callback tak dipanggil untuknya.
- **Ganti, bukan gabung.** Args baru menimpa `args` di record window (ikut persist), jadi reload berikutnya me-mount dengan args terakhir. Paket yang menerapkan args sekali (membuka dialog, dsb) wajib mengingat sendiri apa yang sudah diterapkan, kalau tidak reload mengulanginya.
- **Tanpa dedup.** Args identik yang dikirim dua kali sampai dua kali: "buka lagi" adalah maksud yang sah, dan penerima yang memutuskan.
- `undefined` (mis. klik dock) tak mengubah apa pun dan tak memanggil callback; `null` sah dan diserahkan.
- **Salinan beku, bukan objek pemanggil.** `openWindow()` menyimpan salinan args yang dibekukan dalam, untuk window baru (`ctx.args`) maupun yang sudah ada (callback): `structuredClone`, atau salinan JSON bila itu gagal (Proxy `$state` Svelte 5, fungsi — yang terakhir ikut terbuang, sama seperti saat persist). Hanya **objek polos atau array** yang diterima; skalar, `Date`, `Map`, instance kelas, dan yang tak bisa diserialisasi (mis. siklik) ditolak dengan `console.warn` tanpa melempar: window tetap dibuka/difokuskan, args lama tetap, window baru lahir dengan `args: null`. Args yang dipulihkan dari layout tersimpan (localStorage, server, siaran antar-tab) disaring dengan aturan yang sama dan ikut dibekukan. Tipe di luar JSON yang lolos `structuredClone` di dalam objek (mis. `Date` di sebuah field) tetap berubah bentuk sesudah reload.
- Hanya di tab browser yang memanggil `openWindow`. Tab lain menerima record barunya lewat sinkron `window_layout`, tanpa callback.
- Exception di satu listener dicatat (`safeCall`) dan tak menghalangi listener lain. Registry-nya `kernel/lib/windowArgs.js`.

### Window sekali pakai (`ctx.window.close()` dan `unmount(container)`)

Sejak kernel 1.5.0 (ADR-124 P1–P2):

```js
ctx.window.close?.();         // `?.`: kernel < 1.5.0 tak punya; sediakan jalan lain (mis. pesan "boleh ditutup")
ctx.window.setArgs?.(args);   // ganti args tersimpan window ini; `false` bila args ditolak
```

- `close()` memanggil `closeWindow(windowId)`, sama dengan tombol tutup: record window dan args-nya hilang dari layout (ikut tersimpan), listener `onArgs` dibuang, lalu window dibongkar: `unmount` paket dipanggil, sesudah itu chrome-nya dibuang. Untuk window sekali pakai yang args-nya tak boleh me-mount ulang sesudah muat ulang (mis. jendela `share` DChat).
- `setArgs(args)` mengganti `args` record window ini dan menyimpan layout, **tanpa** me-restore/memfokuskan window dan **tanpa** memanggil `onArgs`. Aturan salinannya sama dengan `openWindow()` (objek polos/array/`null`, dibekukan; yang lain ditolak dengan `console.warn` dan args lama tetap). Gunanya membuang permintaan sekali pakai dari record sesudah ditangani, supaya muat ulang dan tab lain tak menerapkannya lagi; memanggil `openWindow()` ke diri sendiri untuk itu ikut memfokuskan window dan memicu `onArgs`-nya sendiri.
- Widget surface `kind:'window'` mendapat `close()` dan `setArgs()` yang sama lewat `chromeFor`.
- `Window.svelte` memanggil `pluginModule.unmount(container)` dengan elemen yang sama yang diserahkan ke `mount(container, ctx)`. Paket yang bisa membuka beberapa window sekaligus (lewat `instanceKey`) wajib menyimpan instancenya per container; menyimpan satu variabel modul membuat penutupan satu window membongkar instance window lain.
- Dijaga `resources/js/__tests__/window-lifecycle.test.js` (dibaca dari AST, karena modul window tak bisa di-import di luar Vite).

### Judul window (`ctx.window.setTitle`)

Sejak kernel 1.6.0:

```js
ctx.window.setTitle?.(project.name);   // `?.`: kernel < 1.6.0 tak punya; judul tetap yang diberikan saat dibuka
```

- Judul diambil dari `openWindow({ title })` saat window lahir, dan membuka ulang window yang sudah ada **tidak** menggantinya. `setTitle` adalah satu-satunya jalan bila dokumen yang dibuka di-rename.
- Mengganti `title` record window lalu menyimpan layout, jadi titlebar, taskbar, tab lain (sinkron `window_layout`), dan muat ulang ikut. Tanpa fokus/restore.
- Judul dirapikan `kernel/lib/windowTitle.js` (`cleanWindowTitle`): spasi beruntun jadi satu, dipotong 200 karakter. Kosong atau bukan string ditolak: kembalian `false`, judul lama tetap. Judul yang sama tak memicu simpan.

## Registry kartu chat (`frontend/cards.js`)

Paket menyumbang jenis kartu yang bisa dikirim dan dirender di chat tanpa paket perender (DChat) mengenalnya (ADR-123). `kernel/lib/cardRegistry.js` meng-glob **lazy** `plugins/*/frontend/cards.js` dan memuat semuanya sekali pada `ready()`, masing-masing di bawah `try/catch` sendiri: `cards.js` yang melempar saat di-import atau dibaca hanya kehilangan kartunya sendiri. Modul registry tidak dimuat kernel saat boot; ia ikut chunk paket yang meng-import-nya (DChat), dan tiap `cards.js` jadi chunk kecil sendiri. Isinya tetap hanya peta deskriptor, tanpa efek samping top-level dan tanpa import statis komponen.

```js
// frontend/cards.js milik paket dspec
export default {
    'dspec.doc': { label: 'card.doc', load: () => import('./cards/DocCard.svelte') },
};
```

- **Kind** berbentuk `/^[a-z0-9-]{1,64}\.[a-z0-9-]{1,64}$/` dan **prefiksnya wajib slug manifest paket pemilik** (slug dibaca dari `manifest.json` di folder yang sama, seperti `pluginLoader.js`). Ditolak dengan `console.warn`: kind berprefiks paket lain (mis. `dproject.x` di `cards.js` DSpec), deskriptor tanpa `label` string atau `load` fungsi, `cards.js` tanpa manifest, dan semua kartu dari slug yang diklaim lebih dari satu folder (pemiliknya tak bisa dibedakan). Satu-satunya pengecualian prefiks: kind lama `dnode.package-offer` milik `dchat`.
- `label` adalah key i18n di namespace paket pemilik; komponen dimuat lazy lewat `load()` saat kartunya tampil, dan wajib mengekspor komponen sebagai `default`.
- API: `ready()` (muat semua `cards.js`; sebelum selesai registry kosong); `kinds()` (Set kind terdaftar); `ownerOf(kind)` (slug dari prefiks, tanpa melihat registry); `resolve(kind)` → `{slug, label, load}` atau `null` bila tak terdaftar **atau** paket pemiliknya tak ada di `pluginRegistry.getManifest()` (daftar `/api/plugins`: paket `headless` tak pernah muncul di sana, dan daftar yang belum/gagal dimuat juga kosong); `ensureOwnerCatalog(kind)` (`ensureCatalog(slug, locale)` pemilik); `ownerLicenseBlocked(kind)` (`true` bila blok `license` manifest pemilik menuntut lisensi yang `license.status()` belum izinkan); `labelFor(kind)` (label dalam bahasa aktif, `null` bila tak ter-resolve atau katalognya belum dimuat).
- **Gerbang lisensi.** Perender wajib tidak me-mount komponen kartu yang `ownerLicenseBlocked(kind)`-nya `true`: kartu tak boleh menjadi jalan masuk ke paket yang window-nya digerbang. Jalur kartu hanya membaca `license.status()` (GET) dan **tak pernah memulai masa coba** — `license.require()` yang memulainya dipakai `Window.svelte` saja, karena kartu bisa tampil dari pesan yang dikirim peer mana pun tanpa user meminta. Produk yang trialnya belum dimulai terhitung terkunci; DChat menampilkan stub "butuh lisensi" dengan tombol yang membuka window pemiliknya, dan di sanalah gerbang biasa (termasuk trial) berjalan atas tindakan user.
- **Prop renderer** dari `rendererProps(kind, {ref, peer})`: `{kind, ref, peer, t, apiBase}` dengan `t = scopedT(slug pemilik)` dan `apiBase = /api/plugins/{slug pemilik}` — bukan `ctx.t`/`apiBase` window yang merender. Renderer membaca isi kartu dari backend paketnya sendiri di mesin lokal; yang mengalir di pesan hanya pointer `{kind, ref}`.
- **`peer` adalah klaim, bukan identitas terverifikasi.** Nilainya penulis pesan menurut doc CRDT percakapan, yang ditulis peer. Renderer boleh memakainya untuk tampilan dan sebagai petunjuk pencarian, tetapi tidak pernah untuk memutuskan otorisasi; keputusan itu milik backend paket atas data yang ia verifikasi sendiri.
- Kind yang tak ter-resolve dirender perender sebagai stub ("Kartu dari paket {slug} (tak terpasang)" di DChat), bukan teks sentinel mentah; komponen yang gagal dimuat atau melempar saat render ditangkap `<svelte:boundary>` dan jadi stub "gagal dimuat".

## Dialog & konfirmasi (`ctx.ui`)

**Kontrak resmi**: plugin & widget **tidak** membangun overlay/backdrop/dialog sendiri. Dialog/modal dimiliki dan dirender oleh core (`resources/js/kernel/desktop/DialogHost.svelte`, di-render sekali oleh `Desktop.svelte`, satu instance untuk seluruh desktop) — cukup panggil `ctx.ui.confirm(...)`/`ctx.ui.dialog(...)`, keduanya sudah tersedia otomatis di `ctx` (dirakit `Window.svelte`, tidak perlu import apa pun). Core yang menentukan posisi, drag (`draggableDialog.js`, internal, plugin tidak perlu sentuh langsung lagi), stacking (z-index), dan pembersihan otomatis (dialog milik sebuah window ikut tertutup kalau window-nya ditutup sebelum dialog dijawab).

**Konfirmasi** — pola *tanya lalu tunggu jawaban boolean*, menggantikan pola lama `ConfirmDialog` + state `showConfirm`:

```js
const ok = await ctx.ui.confirm({ message: `Hapus tabel "${name}"?`, confirmWord: name, confirmLabel: 'Hapus' });
if (!ok) return;
```

`confirmWord` opsional (gate tombol konfirmasi sampai user ketik ulang string itu, buat aksi destruktif). Resolve `true` kalau user konfirmasi, `false` kalau batal/klik backdrop/window ditutup duluan.

**Dialog/form standar** — komponen isi (field-field form) tetap ditulis plugin sebagai `.svelte` biasa (nerima props `close` yang disuntik otomatis, dan prop lain sesuai kebutuhan sendiri), tapi shell (backdrop, drag, title bar, footer) dipegang core:

```js
ctx.ui.dialog({
    title: 'Buat tabel baru',
    component: CreateTableFields, // komponen Svelte, dirender core lewat <svelte:component>
    props: { onSubmit: createTable },
});
```
Di dalam `CreateTableFields.svelte`, komponen menerima `close` (function, dipanggil setelah submit sukses) dan menampilkan errornya sendiri lewat class util global `.dlabsos-modal-error`; tombol footer pakai komponen `<Button variant="…">` dari `@dlabsos/ui`. ⚠️ Tidak ada class `.dlabsos-btn*` di `app.css` — gaya tombol hidup di `<style>` scoped `Button.svelte`, jadi mengirim class itu menghasilkan tombol polos tanpa gaya. Util global yang ada hanya `.dlabsos-modal-actions` & `.dlabsos-modal-error`.

**Override penuh (`chrome: false`)** — dipakai kalau konten dialog benar-benar tidak muat pola title+body+footer standar (mis. footer "split" dengan tombol danger di kiri + grup aksi di kanan, atau multi-mode konten seperti `NginxManagerPanel`). Core tetap menyediakan backdrop+drag+posisi+z-index+lifecycle, tapi **tidak** merender title bar maupun footer — komponen plugin merender seluruh isinya sendiri (termasuk title/footer-nya), cukup panggil `close()` (prop yang sama, tetap disuntik otomatis) saat selesai:

```js
ctx.ui.dialog({ component: NginxManagerBody, props: {...}, chrome: false, wide: true });
```

Ukuran: `width` (CSS value bebas) atau shorthand `wide: true` (≈34rem). Semua ini didefinisikan di `resources/js/kernel/desktop/dialogStore.js` (store + fungsi `confirmFor`/`openDialogFor`/`closeDialogsForWindow`, dipakai `Window.svelte`) dan `DialogHost.svelte` (presenter).

### Keyboard: dialog itu `<form>` (sejak 2026-08-07)

Panel dialog dirender sebagai elemen **`<form>`** (`Modal.svelte`, prop `formShell` — aktif kecuali panel `bare`/`chrome:false`, yang tetap kebagian Enter lewat jaring pengaman di `Modal.onKeydown`). Konsekuensinya seluruh semantik form HTML berlaku **gratis**, dan plugin tidak boleh menyimulasikannya sendiri:

| Aksi | Perilaku |
|---|---|
| Enter di `<input>`/`<select>` | Meng-klik tombol `type="submit"` pertama di dalam dialog (*implicit submission*). Tombol yang `disabled` otomatis memblokir — validasi tak perlu diulang di handler keydown. |
| Enter di `<textarea>` | Newline. Tidak diganggu. |
| Cmd+Enter (macOS) / Ctrl+Enter (Win/Linux) | Submit dari mana pun, termasuk dari dalam textarea. |
| Escape | Menutup dialog (`dismissible: false` untuk mematikannya). Di-`stopPropagation` supaya tidak menembus ke `Desktop.svelte` dan keluar dari Space. Dropdown bits-ui yang sedang terbuka dapat Escape lebih dulu. |
| Tab / Shift+Tab | Terkurung di dalam panel dialog. |
| Saat dialog muncul | Fokus otomatis ke `[data-autofocus]`, kalau tak ada ke field pertama, kalau tak ada ke tombol submit. `data-autofocus="select"` menyeleksi isi (untuk dialog rename). Fokus dikembalikan ke pemicunya saat dialog tutup. |
| IME aktif | Enter tidak pernah dianggap submit (`isComposing`) — tanpa ini keyboard prediktif/CJK mengirim kata setengah jadi. |

Yang perlu dilakukan penulis dialog:

- **Footer lewat `actions`** → tidak perlu apa-apa. Action ber-`variant` `primary`/`danger` otomatis jadi tombol default; timpa eksplisit dengan `submit: true|false`.
- **Footer sendiri di dalam body** → beri `type="submit"` pada tombol aksi utama. `on:click` yang sudah ada tetap dipakai (implicit submission meng-*klik* tombol itu, bukan sekadar mengirim event submit).
- **JANGAN** membungkus body dialog dengan `<form>` sendiri — form bersarang tidak sah. Ini termasuk `chrome: false`: panelnya memang bukan `<form>`, tapi Enter di sana ditangani jaring pengaman core, jadi tak perlu form sendiri.
- **JANGAN** menulis `on:keydown={(e) => e.key === 'Enter' && …}` di dalam dialog — itu jadi dobel dengan implicit submission.
- `<button>` **native** di dalam dialog wajib `type="button"` kalau bukan aksi utama. Komponen `Button` (`@dlabsos/ui`) sudah default `type="button"`.

Untuk surface **di luar** dialog (panel inline, wizard), pola yang sama dicapai dengan `<form on:submit|preventDefault={…}>` biasa. Semantik tombolnya (Enter/Shift+Enter/Cmd-Ctrl+Enter/IME/commit-on-blur) diambil dari satu sumber: **`resources/js/kernel/lib/formKeys.js`** (`isEnterSubmit`, `isCommandEnter`, `isComposing`, `composerKeydown`, `commitOnEnter`) — jangan ditulis ulang per komponen, itulah yang dulu melahirkan empat varian berbeda yang semuanya lupa mengecek IME.

### Toast (`ctx.ui.toast`)

Sejak 2026-07-18 `ctx.ui` juga memuat **`toast`** — notifikasi transien global milik core (auto-dismiss), pola sama seperti dialog: plugin/widget **tidak** membangun toast sendiri.

```js
ctx.ui.toast('Tersimpan');                                         // string singkat
ctx.ui.toast({ message: 'Deploy gagal', variant: 'danger', title: 'Error', duration: 0 }); // 0 = sticky
```

`variant`: `info`|`success`|`warn`|`danger`. Global (bukan per-window) karena bersifat notifikasi sistem. Store `resources/js/kernel/desktop/toastStore.js`, presenter `ToastHost.svelte` (di-render sekali oleh `Desktop.svelte`, di samping `DialogHost`).

## Kegagalan simpan/muat & CSRF (`lib/log.js`)

**Curl tanpa header bukan bukti bug CSRF — tapi `Sec-Fetch-Site` juga bukan jaminan.**
`PreventRequestForgery` (Laravel 13, `bootstrap/app.php`) meloloskan write request
yang membawa `Sec-Fetch-Site: same-origin`, terlepas dari daftar `except`. Browser
hanya mengirim header Fetch Metadata itu ke origin *potentially trustworthy*:
`https://…`, `http://localhost`, `http://127.0.0.1`. Panel yang dibuka lewat
`http://server.test:5758` atau `http://{IP LAN}:5758` **tidak** menerimanya, jadi di
sana rute grup `web` yang tak ada di `except` menuntut token CSRF, dan `fetch` polos
tanpa `X-CSRF-TOKEN`/`X-XSRF-TOKEN` berakhir 419.

```bash
# curl polos → 419 (TokenMismatchException), sama seperti browser di http://server.test.
curl -X PUT localhost:5758/api/widget-layout -d '{"layout":{}}'

# beginilah browser menembak dari origin trustworthy (localhost/https):
curl -X PUT localhost:5758/api/widget-layout -H 'Sec-Fetch-Site: same-origin' -d '{"layout":{}}'
```

Karena itu daftar `except` di `bootstrap/app.php` **tidak** redundan: tanpanya
rute kernel yang dipanggil `fetch` tanpa token gagal di origin HTTP non-localhost.
Pengganti CSRF untuk rute-rute itu adalah penjaga asal `browser.origin`
(ADR-125) yang terpasang di seluruh grup `api` `routes/desktop.php`; ia membaca
`Origin` bila `Sec-Fetch-Site` absen.

Diperparah: `PreventRequestForgery::runningUnitTests()` mengorsletkan CSRF
total saat `RefreshDatabase`/Pest jalan — **suite hijau bukan bukti** endpoint
ini tervalidasi dari sisi browser nyata. Kalau meragukan sebuah endpoint POST/PUT
kernel, uji dari browser sungguhan yang membuka panel lewat host yang dipakai
pemakai (mis. `http://server.test:5758`), jangan simpulkan dari `curl` polos
maupun dari tab `localhost`.

**Kegagalan simpan/muat tak boleh senyap total.** Store kernel yang
menulis/membaca state server-side (`window_layout`, `widget_layout`,
`dock_order`, `desktop-preferences/*`, `sidebar_widths`, dst) tak boleh menelan
kegagalan fetch lewat `.catch(() => {})` tanpa jejak — kalau server 500/mati,
kerja menata desktop hilang saat reload tanpa satu baris log pun. Yang dipakai
adalah helper bersama **`resources/js/kernel/lib/log.js`**:

- `warn(scope, message, error)` — `console.warn('[scope] message', error)`.
- `swallow(scope, message)` — versi `warn` yang mengembalikan fungsi, pas
  dipasang langsung sebagai `.catch(swallow('dockStore', 'gagal menyimpan urutan dock'))`.
- `safeCall(scope, fn, arg)` — bungkus callback listener supaya exception di
  dalamnya tak menjatuhkan dispatcher, tapi tetap ter-log (dipakai `p2p/client.js`
  & `license/client.js` — satu sumber, jangan disalin ulang per modul).

Hanya `console.warn`, **tidak** ada toast — kegagalan simpan posisi
widget/dock/tema bukan hal yang perlu diteriakkan ke user tiap drag. Yang
**sengaja** tetap dibiarkan senyap (dan berkomentar menjelaskan kenapa): tulis
`localStorage` (private mode/quota), Web API opsional (`Notification`,
clipboard), dan normalisasi bentuk response (`r.json().catch(() => ({}))`).

## Styling & scoping background

Workspace pakai background animasi (`kernel/desktop/Background.svelte`), di-scope lewat class `desktop-body` di `<body>` (`workspace/index.blade.php`). Kelas chrome shell pakai prefix `.desktop-*` (rename dari `.workspace-*`, 2026-07-17 — lihat [Arsitektur CSS](30-design-system.md#arsitektur-css-kernelcore--desktop--plugin--widget)):

```css
body.desktop-body {
    background: none; /* Background.svelte yang render gradient + blob-nya sendiri */
    overflow: hidden;
}
```

(Workspace adalah satu-satunya UI, jadi class ini murni scope background — bukan pemisah antar-UI. Token `--dlabsos-*` sendiri didefinisikan di `body` polos, bukan digembok ke `.desktop-body`.)
