<script>
    import { mount as mountComponent, unmount as unmountComponent, onMount, onDestroy } from 'svelte';
    import { activeSpaceId, closeWindow, focusWindow, moveWindow, openWindow, resizeWindowFromEdge, saveWindowLayout, setGestureActive, setInspectorChrome, toggleFullscreen, toggleMinimize, toggleZoom, windows } from './windowStore.js';
    import { loadPlugin } from './pluginLoader.js';
    import { findWindowSurface, loadWidget } from './widgetLoader.js';
    import { buildWidgetCtx } from './widgetContext.js';
    import { pluginRegistry } from './pluginRegistry.js';
    import { license } from '../license/client.js';
    import { CORE_PRODUCT_ID, isCoreGateArmed, isRecoverySurface } from '../license/restrictedShell.js';
    import { gateOrNull } from '../license/gateManifest.js';
    import LicenseGate from './LicenseGate.svelte';
    import { resolvedTheme } from './themeStore.js';
    import { confirmFor, openDialogFor, closeDialogsForWindow } from './dialogStore.js';
    import { toast } from './toastStore.js';
    import { pipFor, clearPipForWindow } from './pipStore.js';
    import { chromeFor, clearChromeForWindow, closeInspectorByUser, windowChromes } from './windowChromeStore.js';
    import { p2p } from '../p2p/client.js';
    import { WindowChrome } from '@dlabsos/ui';
    import { locale, availableLocales, scopedT, ensureCatalog, tSync } from '@dlabsos/i18n';
    // setLocale PERSIST (bukan runtime-only dari '@dlabsos/i18n') — ctx.i18n.setLocale
    // yang dipanggil plugin harus ikut ter-simpan ke Setting server-side, sejajar
    // pemilih tema/bahasa kernel sendiri. Lihat localeStore.js.
    import { setLocale } from './localeStore.js';
    import { get } from 'svelte/store';

    // Window "bawaan" desktop — bukan plugin dock (tidak di app/Plugins/, tidak
    // muncul di dock/export-import), tapi tetap dibuka lewat mesin window yang sama.
    // Dipicu langsung via openWindow({ pluginSlug: '<key surface window>' }).
    // Kini seluruh window bawaan datang dari paket widget (surface kind:'window',
    // lihat widgetLoader). BUILTIN_LOADERS disisakan sebagai jalur fallback kosong
    // untuk window yang belum/tidak dijadikan paket widget.
    const BUILTIN_LOADERS = {};

    export let win;

    // Isi chrome (footer + inspector) yang sedang di-set plugin lewat ctx.window.
    $: chrome = $windowChromes.find((c) => c.windowId === win.id) ?? null;

    // Seretan tepi inspector: tandai gesture aktif supaya broadcast dari tab lain
    // tidak menyentak lebar yang sedang ditarik (alasan sama dengan drag/resize
    // window), dan commit ke server hanya sekali di pointerup.
    function onInspectorResize({ width, commit }) {
        setGestureActive(!commit);
        setInspectorChrome(win.id, { width }, { commit });
    }

    $: topZIndex = Math.max(0, ...$windows.filter((w) => !w.minimized).map((w) => w.zIndex));
    $: isFocused = !win.minimized && win.zIndex === topZIndex;
    $: isFullscreen = win.mode === 'fullscreen';
    // Sistem Spaces sebagai "halaman" vertikal: urutan [desktop, app1, app2, ...].
    // Tiap window digeser translateY = (indeks halaman-nya − indeks aktif) × 100vh,
    // jadi pindah space = animasi slide ala macOS (desktop di atas, app di bawah).
    $: fsIds = $windows
        .filter((w) => w.mode === 'fullscreen' && !w.minimized)
        .map((w) => w.id);
    $: activeIndex = Math.max(0, [null, ...fsIds].indexOf($activeSpaceId));
    // Window normal/zoom = halaman 0 (desktop). Window full-screen = halaman 1..N.
    // Bila window ini punya parentWindowId dan parent-nya sedang mode full-screen,
    // window ini ikut halaman space parent-nya agar tampil langsung di atas parent.
    $: parentWin = win.parentWindowId ? $windows.find((w) => w.id === win.parentWindowId) : null;
    $: myIndex = isFullscreen
        ? fsIds.indexOf(win.id) + 1
        : parentWin && parentWin.mode === 'fullscreen'
            ? fsIds.indexOf(parentWin.id) + 1
            : 0;
    $: spaceShift = (myIndex - activeIndex) * 100; // satuan vh
    // Off-screen (bukan halaman aktif & bukan sebelah) → matikan interaksi.
    $: spaceInert = spaceShift !== 0;

    let bodyEl;
    // Window bisa dibongkar SELAGI onMount masih menunggu (gerbang lisensi, registry
    // plugin, import bundle). `applyServerState()` mengganti seluruh daftar window
    // dengan objek baru, dan {#each} berkunci id membongkar komponen lama begitu
    // id-nya berganti — jadi ini keadaan biasa, bukan kasus tepi.
    let destroyed = false;
    let pluginModule;
    // Disimpan sendiri karena `bodyEl` bisa sudah dilepas binding-nya saat onDestroy berjalan.
    let pluginContainer;
    let builtinInstance;
    let widgetBundle;
    let widgetSurfaceId;
    let licenseGateInstance;
    let dragging = false;
    let dragOffset = { x: 0, y: 0 };
    let resizing = false;
    let resizeDir = null;
    let resizeStart = { x: 0, y: 0, width: 0, height: 0, left: 0, top: 0 };

    // Efek "jelly"/genie ala macOS saat minimize-restore: window mengecil ke
    // arah ikon dock-nya (atau widget yang membukanya, kalau tidak ada di
    // dock) lewat transform-origin dinamis + scale, bukan langsung hilang.
    const GENIE_DURATION = 320;
    let prevMinimized = win.minimized;
    let hiddenNow = win.minimized;
    let collapsed = win.minimized;
    let genieOrigin = '50% 100%';
    let genieTimer = null;

    function computeGenieOrigin() {
        const slug = win.pluginSlug ?? '';
        const targetEl =
            document.querySelector(`[data-dock-slug="${CSS.escape(slug)}"]`) ??
            document.querySelector(`[data-window-source="${CSS.escape(slug)}"]`) ??
            document.querySelector('.desktop-dock');
        if (!targetEl) return '50% 100%';
        const target = targetEl.getBoundingClientRect();
        const originX = ((target.left + target.width / 2 - win.x) / win.width) * 100;
        const originY = ((target.top + target.height / 2 - win.y) / win.height) * 100;
        return `${originX}% ${originY}%`;
    }

    $: if (win.minimized !== prevMinimized) {
        prevMinimized = win.minimized;
        handleMinimizedChange(win.minimized);
    }

    function handleMinimizedChange(toMinimized) {
        clearTimeout(genieTimer);
        genieOrigin = computeGenieOrigin();
        if (toMinimized) {
            collapsed = true;
            genieTimer = setTimeout(() => { hiddenNow = true; }, GENIE_DURATION);
        } else {
            hiddenNow = false;
            collapsed = true;
            requestAnimationFrame(() => requestAnimationFrame(() => { collapsed = false; }));
        }
    }

    /**
     * Gerbang lisensi CORE. Berlaku untuk SEMUA window kecuali permukaan
     * pemulihan — tanpa pengecualian itu, desktop tanpa lisensi core tak
     * menyisakan satu pun jalan untuk membeli lisensinya.
     * Inert selama `core_gate` server masih false.
     */
    async function coreGateOrNull(slug) {
        if (await isRecoverySurface(slug)) return null;
        if (!(await isCoreGateArmed())) return null;
        const decision = await license.require(CORE_PRODUCT_ID);
        return decision.allowed ? null : decision;
    }

    /**
     * True kalau pemasangan harus dibatalkan karena komponennya sudah dibongkar.
     *
     * SENGAJA memeriksa `destroyed`, bukan `!bodyEl`: `bodyEl` yang hilang padahal
     * komponennya masih hidup adalah cacat sungguhan, dan guard yang menelan keduanya
     * mengubahnya jadi window blank tanpa satu pun petunjuk.
     */
    function dibatalkan() {
        return destroyed;
    }

    function mountLicenseGate(productId, decision) {
        licenseGateInstance = mountComponent(LicenseGate, {
            target: bodyEl,
            props: {
                productId,
                decision,
                openMarket: (pid) => openWindow({ pluginSlug: 'dmarket', args: { product_id: pid } }),
            },
        });
    }

    onMount(async () => {
        try {
            // 0) Gerbang core mendahului gerbang per-paket: kalau OS-nya sendiri
            //    tak berlisensi, tak ada gunanya menanyakan lisensi masing-masing.
            const coreDecision = await coreGateOrNull(win.pluginSlug);
            if (dibatalkan()) return;
            if (coreDecision) {
                mountLicenseGate(CORE_PRODUCT_ID, coreDecision);
                return;
            }
            // 1) Surface window milik paket widget (mis. metrics → 'system-monitor').
            const winSurface = findWindowSurface(win.pluginSlug);
            if (winSurface) {
                const gateDecision = await gateOrNull(winSurface.license);
                if (dibatalkan()) return;
                if (gateDecision) {
                    mountLicenseGate(winSurface.license.product_id, gateDecision);
                    return;
                }
                const [bundle] = await Promise.all([
                    loadWidget(winSurface.slug),
                    ensureCatalog(winSurface.slug, get(locale)),
                ]);
                if (dibatalkan()) return;
                widgetBundle = bundle;
                widgetSurfaceId = winSurface.id;
                widgetBundle.mountSurface(
                    winSurface.id,
                    bodyEl,
                    buildWidgetCtx({ dialogKey: win.id, apiBase: winSurface.apiBase, windowId: win.id, slug: winSurface.slug, args: win.args ?? null }),
                );
                return;
            }
            // 2) Fallback: window bawaan yang belum jadi paket widget.
            const builtinLoader = BUILTIN_LOADERS[win.pluginSlug];
            if (builtinLoader) {
                const mod = await builtinLoader();
                if (dibatalkan()) return;
                builtinInstance = mountComponent(mod.default, { target: bodyEl });
                return;
            }
            // 3) Plugin dock — cek gating dari manifest.
            //    DITUNGGU, bukan dibaca dari cache: `getManifest()` sinkron
            //    mengembalikan null baik untuk "plugin tak dikenal" maupun
            //    "registry belum dimuat", dan window bisa mount dari localStorage
            //    pada tick yang sama saat Desktop.svelte BARU memulai fetch-nya.
            //    Membaca lebih awal = gerbang lolos tanpa satu pun panggilan.
            const registrySiap = await pluginRegistry.ready();
            if (dibatalkan()) return;
            if (!registrySiap) {
                // Tak bisa memutuskan bukan berarti boleh. Kalau daftar manifest
                // tak terjangkau, kita tak tahu paket ini menuntut lisensi atau
                // tidak — dan menebak "tidak" persis cara gerbang ini dilewati.
                mountLicenseGate(null, {
                    product_id: null, status: 'absent', allowed: false,
                    reason_code: 'daftar-plugin-tak-terjangkau', trial: null,
                });
                return;
            }
            const pluginManifest = pluginRegistry.getManifest(win.pluginSlug);
            const gateDecision = await gateOrNull(pluginManifest?.license);
            if (dibatalkan()) return;
            if (gateDecision) {
                mountLicenseGate(pluginManifest?.license?.product_id ?? null, gateDecision);
                return;
            }
            // Modul disimpan ke `pluginModule` HANYA setelah gerbang terakhir: onDestroy
            // memanggil pluginModule.unmount(), dan modul yang tak pernah di-mount tak
            // punya instance untuk dibongkar.
            // Dipanggil paralel dengan ensureCatalog() supaya frame pertama plugin tak
            // menampilkan key mentah tanpa harus menunggu serial setelah bundle selesai.
            const [modul] = await Promise.all([
                loadPlugin(win.pluginSlug),
                ensureCatalog(win.pluginSlug, get(locale)),
            ]);
            if (dibatalkan()) return;
            pluginModule = modul;
            pluginContainer = bodyEl;
            pluginModule.mount(bodyEl, {
                windowId: win.id,
                apiBase: `/api/plugins/${win.pluginSlug}`,
                // Terikat namespace = slug plugin ini — `$t('key')` me-resolve
                // ke `{slug}:key` tanpa plugin menulis prefiksnya sendiri.
                t: scopedT(win.pluginSlug),
                i18n: { locale, availableLocales, setLocale },
                // Argumen awal saat window dibuka (mis. dari plugin lain lewat
                // ctx.openWindow({ pluginSlug, args })). Data polos, ikut persist.
                args: win.args ?? null,
                // Plugin boleh membuka window plugin lain (mis. DWebEnv → DCode
                // terminal di cwd project).
                windowId: win.id,
                openWindow: (opts) => openWindow({ parentWindowId: win.id, ...opts }),
                // Nilai resolved saat mount ('light'/'dark', bukan 'auto'). Untuk
                // reaktif ikut perubahan tema live, plugin sebaiknya import
                // `resolvedTheme` store langsung dari '../../kernel/desktop/themeStore.js'
                // (lihat docs/00-reference/50-workspace/00-desktop-kernel.md) — CSS var
                // (--dlabsos-*) juga otomatis ke-inherit tanpa plugin perlu baca ctx ini.
                theme: $resolvedTheme,
                // Dialog/modal milik core — plugin panggil ctx.ui.confirm()/ctx.ui.dialog()
                // alih-alih membangun overlay sendiri. Lihat dialogStore.js + DialogHost.svelte
                // dan docs/00-reference/50-workspace/00-desktop-kernel.md bagian "Dialog & konfirmasi".
                // PiP mengambang milik core (video call dsb tetap terlihat saat pindah
                // window) — plugin panggil ctx.ui.pip.show(component,props)/.hide().
                // Lihat pipStore.js + PipHost.svelte.
                ui: { confirm: confirmFor(win.id), dialog: openDialogFor(win.id), toast, pip: pipFor(win.id) },
                // Chrome window milik core — plugin TIDAK menggambar status bar atau
                // panel detail sendiri lagi: ctx.window.setStatus() mengisi footer,
                // ctx.window.inspector.open() mengembalikan kontainer panel kanan
                // (kernel yang mengurus header, tombol tutup, seret, dan lipat).
                // Lihat windowChromeStore.js + WindowChrome.svelte.
                window: chromeFor(win.id),
                // Core communication P2P bawaan — plugin (mis. DChat) pakai ctx.p2p
                // untuk chat/transfer/presence tanpa import internal kernel.
                p2p,
                // Entitlement lisensi — plugin boleh cek fitur-tier sendiri via
                // ctx.license.status(). Loader gating (manifest.license.required)
                // sudah dicek SEBELUM titik ini (lihat gateOrNull di atas).
                license: { ...license, openMarket: (pid) => openWindow({ pluginSlug: 'dmarket', args: { product_id: pid } }) },
            });
        } catch (err) {
            // Pembongkaran di tengah penantian sudah ditangani `dibatalkan()` di atas,
            // jadi yang sampai ke sini adalah kegagalan muat yang sungguhan. `bodyEl`
            // tetap diperiksa: kalau ia hilang padahal komponennya hidup, sebab aslinya
            // harus tetap muncul dan tidak boleh ditelan jadi window blank.
            if (bodyEl) bodyEl.textContent = tSync('window.loadFailed', { message: err.message });
            else console.error(`[window ${win.pluginSlug}] gagal memuat:`, err);
        }
    });

    onDestroy(() => {
        destroyed = true;
        // Kalau window ditutup di tengah drag/resize, handler pointermove/pointerup
        // masih terpasang di `window` — lepas di sini supaya tidak ada listener bocor
        // (stopDrag/stopResize idempotent, aman dipanggil walau tidak sedang gesture).
        stopDrag();
        stopResize();
        closeDialogsForWindow(win.id);
        clearPipForWindow(win.id);
        pluginModule?.unmount?.(pluginContainer);
        if (widgetBundle && widgetSurfaceId) widgetBundle.unmountSurface?.(widgetSurfaceId);
        if (builtinInstance) unmountComponent(builtinInstance);
        if (licenseGateInstance) unmountComponent(licenseGateInstance);
        // SESUDAH plugin dibongkar, bukan sebelum: plugin lazim memanggil
        // ctx.window.inspector.close()/clearStatus() di teardown-nya sendiri, dan
        // kalau chrome sudah dibuang duluan panggilan itu akan menghidupkan kembali
        // entri untuk window yang sudah tak ada.
        clearChromeForWindow(win.id);
        clearTimeout(genieTimer);
    });

    function startDrag(event) {
        // Full-screen: titlebar tak bisa di-drag (keluar full-screen dulu via
        // tombol hijau / Cmd+↑ / Esc). Zoom masih boleh — moveWindow otomatis
        // melepasnya jadi window normal.
        if (isFullscreen) return;
        focusWindow(win.id);
        dragging = true;
        setGestureActive(true);
        dragOffset = { x: event.clientX - win.x, y: event.clientY - win.y };
        window.addEventListener('pointermove', onDrag);
        window.addEventListener('pointerup', stopDrag, { once: true });
    }

    function onDrag(event) {
        if (!dragging) return;
        moveWindow(win.id, event.clientX - dragOffset.x, event.clientY - dragOffset.y);
    }

    function stopDrag() {
        // Commit posisi final ke server SEKALI di sini (bukan tiap piksel gerak
        // di onDrag) — dijaga `wasDragging` supaya panggilan idempotent dari
        // onDestroy (window ditutup tanpa sedang di-drag) tidak ikut nge-PUT.
        const wasDragging = dragging;
        dragging = false;
        setGestureActive(false);
        window.removeEventListener('pointermove', onDrag);
        // pointerup dipasang { once: true } (auto-lepas saat fire normal); lepas
        // eksplisit juga supaya bersih kalau dipanggil dari onDestroy sebelum fire.
        window.removeEventListener('pointerup', stopDrag);
        if (wasDragging) saveWindowLayout();
    }

    function startResize(event, dir) {
        event.stopPropagation();
        focusWindow(win.id);
        resizing = true;
        setGestureActive(true);
        resizeDir = dir;
        resizeStart = { x: event.clientX, y: event.clientY, width: win.width, height: win.height, left: win.x, top: win.y };
        window.addEventListener('pointermove', onResize);
        window.addEventListener('pointerup', stopResize, { once: true });
    }

    function onResize(event) {
        if (!resizing) return;
        const dx = event.clientX - resizeStart.x;
        const dy = event.clientY - resizeStart.y;

        let width = resizeStart.width;
        let height = resizeStart.height;
        let x = resizeStart.left;
        let y = resizeStart.top;

        if (resizeDir.includes('e')) width = resizeStart.width + dx;
        if (resizeDir.includes('s')) height = resizeStart.height + dy;
        if (resizeDir.includes('w')) {
            width = resizeStart.width - dx;
            x = resizeStart.left + dx;
        }
        if (resizeDir.includes('n')) {
            height = resizeStart.height - dy;
            y = resizeStart.top + dy;
        }

        resizeWindowFromEdge(win.id, resizeDir, { x, y, width, height });
    }

    function stopResize() {
        // Sama seperti stopDrag — commit sekali di sini, dijaga `wasResizing`
        // supaya panggilan idempotent dari onDestroy tidak ikut nge-PUT.
        const wasResizing = resizing;
        resizing = false;
        setGestureActive(false);
        resizeDir = null;
        window.removeEventListener('pointermove', onResize);
        window.removeEventListener('pointerup', stopResize);
        if (wasResizing) saveWindowLayout();
    }
</script>

<div
    class="desktop-window"
    class:is-minimized={hiddenNow}
    class:is-genie-collapsed={collapsed}
    class:is-space-inert={spaceInert}
    class:is-fullscreen={isFullscreen}
    style="left:{win.x}px; top:{win.y}px; width:{win.width}px; height:{win.height}px; z-index:{win.zIndex};"
    style:transform-origin={genieOrigin}
    on:pointerdown={() => focusWindow(win.id)}
>
    <!-- Lapisan "slide" sistem Spaces — dipisah dari transform genie/minimize di
         .desktop-window supaya durasi geser antar-space bisa lebih pelan tanpa ikut
         memperlambat animasi minimize. Hanya pasang transform saat spaceShift !== 0
         agar window di space aktif bebas dari ekstra layer transform. -->
    <div
        class="desktop-window-slide"
        style:--space-shift="{spaceShift}vh"
        style:transform={spaceShift !== 0 ? `translateY(${spaceShift}vh)` : null}
    >
        <WindowChrome
            title={win.title}
            focused={isFocused}
            status={chrome?.status ?? null}
            inspector={chrome?.inspector ?? null}
            inspectorWidth={win.chrome?.inspectorWidth ?? null}
            inspectorCollapsed={win.chrome?.inspectorCollapsed ?? false}
            on:titlepointerdown={(e) => startDrag(e.detail)}
            on:close={() => closeWindow(win.id)}
            on:minimize={() => toggleMinimize(win.id)}
            on:zoom={() => toggleZoom(win.id)}
            on:fullscreen={() => toggleFullscreen(win.id)}
            on:inspectorclose={() => closeInspectorByUser(win.id)}
            on:inspectorcollapse={(e) => setInspectorChrome(win.id, { collapsed: e.detail })}
            on:inspectorresize={(e) => onInspectorResize(e.detail)}
        >
            <div class="desktop-window-body" bind:this={bodyEl}></div>
        </WindowChrome>

        {#if !isFullscreen}
            <div class="resize-edge resize-edge-n" on:pointerdown={(e) => startResize(e, 'n')}></div>
            <div class="resize-edge resize-edge-s" on:pointerdown={(e) => startResize(e, 's')}></div>
            <div class="resize-edge resize-edge-e" on:pointerdown={(e) => startResize(e, 'e')}></div>
            <div class="resize-edge resize-edge-w" on:pointerdown={(e) => startResize(e, 'w')}></div>
            <div class="resize-corner resize-corner-nw" on:pointerdown={(e) => startResize(e, 'nw')}></div>
            <div class="resize-corner resize-corner-ne" on:pointerdown={(e) => startResize(e, 'ne')}></div>
            <div class="resize-corner resize-corner-sw" on:pointerdown={(e) => startResize(e, 'sw')}></div>
            <div class="resize-corner resize-corner-se" on:pointerdown={(e) => startResize(e, 'se')}></div>
        {/if}
    </div>
</div>

<style>
    .desktop-window {
        position: absolute;
        /* desktop-windows-layer (parent) pakai pointer-events:none supaya area
           kosongnya tidak memblokir widget di belakang — window ini sendiri yang
           perlu menangkap klik/drag, jadi di-aktifkan lagi di sini. */
        pointer-events: auto;
        transform: none;
        opacity: 1;
        /* Easing dengan sedikit overshoot (angka > 1 di titik ketiga) biar berasa
           "jelly"/lentur ala genie effect macOS, bukan sekadar scale linear. */
        transition: transform 320ms cubic-bezier(0.34, 1.56, 0.64, 1), opacity 260ms ease;
    }

    /* Lapisan slide antar-space (vertikal). Durasi lebih pelan dari genie biar
       perpindahan space terasa kalem/mewah ala macOS. transform:none saat di
       space aktif supaya kontainer scroll di dalam window mendapat fast-path GPU. */
    .desktop-window-slide {
        position: absolute;
        inset: 0;
        transform: none;
        transition: transform 600ms cubic-bezier(0.33, 0, 0.2, 1);
    }

    /* Bingkai visual (frame glass + titlebar traffic-light + body) ada di
       komponen WindowChrome (@dlabsos/ui, mengisi inset:0). Div ini murni
       lapisan geometri/state: posisi, ukuran, z-order, transform genie. */
    .desktop-window.is-genie-collapsed {
        transform: scale(0.04) skewY(8deg);
        opacity: 0;
        pointer-events: none;
    }

    .desktop-window.is-minimized {
        display: none;
    }

    /* Window yang sedang tergeser keluar viewport (bukan halaman space aktif):
       tetap di DOM & ikut animasi slide, tapi tak menangkap interaksi. */
    .desktop-window.is-space-inert {
        pointer-events: none;
    }

    /* Full-screen: edge-to-edge tanpa sudut membulat + OPAQUE (bukan kaca tembus
       pandang) supaya terasa app penuh/space sendiri, bukan overlay di atas desktop. */
    .desktop-window.is-fullscreen :global(.dlabsos-window),
    .desktop-window.is-fullscreen :global(.dlabsos-window.is-focused) {
        border-radius: 0;
        border: none;
        background: var(--dlabsos-surface-strong);
        backdrop-filter: none;
    }

    /* Mount-point isi plugin/widget — flex-child di dalam WindowChrome (kolom).
       Dimiliki Window (bind:this) supaya siap sebelum onMount, bukan lewat
       binding lintas komponen. */
    /* overflow:clip (bukan hidden) — hidden tetap membentuk scroll container yang
       bisa digeser terprogram (mis. focus-scroll browser saat checkbox di dalamnya
       diklik), menyebabkan scrollTop-nya ikut bergerak sendiri walau user tak bisa
       scroll manual, dan desync dari scroll internal plugin (.dlabsos-content) —
       konten jadi ke-offset ganda & tampak blank. clip menolak scroll sama sekali,
       memaksa satu-satunya pemilik scroll adalah elemen di dalam plugin. */
    .desktop-window-body {
        flex: 1;
        overflow: clip;
        min-height: 0;
        /* Sejak inspector jadi kolom sebelah (WindowChrome .dlabsos-window-main =
           flex ROW), tanpa ini body menolak menyusut di bawah lebar isinya dan
           panel kanan akan terdorong keluar window. */
        min-width: 0;
        position: relative;
    }

    /* Indikator muat ringan saat bundle plugin masih di-fetch di onMount — otomatis
       hilang begitu komponen ter-mount ke bodyEl (tidak lagi :empty), mencegah
       kesan window nge-blank putih sesaat. */
    .desktop-window-body:empty::after {
        content: '';
        position: absolute;
        top: calc(50% - 0.65rem);
        left: calc(50% - 0.65rem);
        width: 1.3rem;
        height: 1.3rem;
        border-radius: 50%;
        border: 2px solid var(--dlabsos-panel-border);
        border-top-color: var(--dlabsos-blue);
        animation: dlabsos-rot 0.8s linear infinite;
        pointer-events: none;
    }

    /* Handle tipis di sepanjang tiap sisi (bukan cuma pojok kanan-bawah), plus
       handle persegi di tiap sudut yang di-stack di atasnya (z-index lebih
       tinggi) supaya sudut menang atas edge saat area-nya tumpang tindih. */
    .resize-edge {
        position: absolute;
        z-index: 1;
    }

    .resize-edge-n,
    .resize-edge-s {
        left: 0.7rem;
        right: 0.7rem;
        height: 0.45rem;
        cursor: ns-resize;
    }

    .resize-edge-n { top: 0; }
    .resize-edge-s { bottom: 0; }

    .resize-edge-e,
    .resize-edge-w {
        top: 0.7rem;
        bottom: 0.7rem;
        width: 0.45rem;
        cursor: ew-resize;
    }

    .resize-edge-e { right: 0; }
    .resize-edge-w { left: 0; }

    /* Handle sudut pakai offset non-negatif (top/left/right/bottom:0) — sibling
       WindowChrome (overflow:hidden untuk rounded corner) tidak meng-clip handle
       karena handle bukan anaknya; offset non-negatif juga menjaga hit-area tetap
       di dalam box window. */
    .resize-corner {
        position: absolute;
        z-index: 2;
        width: 0.9rem;
        height: 0.9rem;
    }

    .resize-corner-nw { top: 0; left: 0; cursor: nwse-resize; }
    .resize-corner-se { bottom: 0; right: 0; cursor: nwse-resize; }
    .resize-corner-ne { top: 0; right: 0; cursor: nesw-resize; }
    .resize-corner-sw { bottom: 0; left: 0; cursor: nesw-resize; }
</style>
