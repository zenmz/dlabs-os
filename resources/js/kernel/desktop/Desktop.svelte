<script>
    import { onMount, tick } from 'svelte';
    import { t } from '@dlabsos/i18n';
    import { flip } from 'svelte/animate';
    import { windows, openWindow, focusWindow, restoreWindow, activeSpaceId, goToSpace, exitSpace } from './windowStore.js';
    import { dockHidden, dockOrder, loadDock, saveDockHidden, saveDockOrder, orderApps } from './dockStore.js';
    import { pluginRegistry } from './pluginRegistry.js';
    import Window from './Window.svelte';
    import Background from './Background.svelte';
    import DockIcon from './DockIcon.svelte';
    import DockContextMenu from './DockContextMenu.svelte';
    import ContextMenu from './ContextMenu.svelte';
    import Launchpad from './Launchpad.svelte';
    import BackgroundPickerDialog from './BackgroundPickerDialog.svelte';
    import ThemeDialog from './ThemeDialog.svelte';
    import TaskDialog from './TaskDialog.svelte';
    import P2pCaDialog from './P2pCaDialog.svelte';
    import DaemonHealthDialog from './DaemonHealthDialog.svelte';
    import { systemHealthStore } from './systemHealthStore.js';
    import DialogHost from './DialogHost.svelte';
    import ToastHost from './ToastHost.svelte';
    import PipHost from './PipHost.svelte';
    import WidgetHost from './WidgetHost.svelte';
    import DesktopIcons from './DesktopIcons.svelte';
    import LockScreen from './LockScreen.svelte';
    import LockSettingsDialog from './LockSettingsDialog.svelte';
    import WelcomeWizard from './WelcomeWizard.svelte';
    import { locked, pinEnabled, lock } from './lockStore.js';
    import { onboarded } from './onboardingStore.js';
    import { displayFullscreen, displayFullscreenSupported, toggleDisplayFullscreen, escapeBelongsToFullscreen } from './displayStore.js';
    import { isEditableTarget } from '../lib/formKeys.js';
    import { computeDockLayout, insertionIndex, DOCK_ICON_MAX, DOCK_ICON_MIN } from '../lib/dockLayout.js';
    import { gridMetrics } from '../lib/desktopIcons.js';
    import { addIcon, arrangeIcons, loadDesktopIcons } from './desktopIconStore.js';
    import './themeStore.js';
    import './skinStore.js';

    let apps = [];
    let contextMenu = null;
    let backgroundPickerOpen = false;
    let themeDialogOpen = false;
    let taskDialogOpen = false;
    let p2pCaDialogOpen = false;
    let lockSettingsOpen = false;
    let launchpadOpen = false;
    let taskbarVisible = false;
    let taskbarEl;
    let taskbarHeight = 0;
    let dockListEl;

    // Urutan degradasi rail (mengecil -> 2 kolom -> scroll) ada di
    // ../lib/dockLayout.js bersama test-nya; di sini tinggal ruang tersedianya.
    const DOCK_EDGE_MARGIN = 40; // buffer aman atas+bawah di luar taskbar
    const DOCK_FADE_SIZE = '1.25rem';

    let dockViewportHeight = typeof window !== 'undefined' ? window.innerHeight : 800;
    let canScrollUp = false;
    let canScrollDown = false;

    function updateDockViewportHeight() {
        dockViewportHeight = window.innerHeight;
    }

    function onDockScroll() {
        if (!dockListEl) return;
        canScrollUp = dockListEl.scrollTop > 0;
        canScrollDown = dockListEl.scrollTop < dockListEl.scrollHeight - dockListEl.clientHeight - 1;
    }

    function buildDockMaskImage(scrollMode, up, down) {
        if (!scrollMode) return 'none';
        const topStop = up ? DOCK_FADE_SIZE : '0px';
        const bottomStop = down ? `calc(100% - ${DOCK_FADE_SIZE})` : '100%';
        return `linear-gradient(to bottom, transparent 0, black ${topStop}, black ${bottomStop}, transparent 100%)`;
    }

    // Selagi drag reorder berlangsung, urutan "draft" ini yang dipakai buat
    // render (bukan $dockOrder langsung) — supaya ikon lain bisa slide preview
    // real-time sebelum urutan final di-commit & disimpan saat pointerup.
    let draftOrder = null;
    let dragSlug = null;
    // Posisi ikon yang di-drag, dihitung ULANG tiap pointermove langsung dari
    // posisi pointer saat ini relatif ke dockListEl (bukan akumulasi delta
    // sejak drag mulai) — supaya tidak "lompat" ketika slot flex-nya sendiri
    // ikut bergeser akibat reorderDraft() menyisipkannya ke index lain.
    let dragPosX = 0;
    let dragPosY = 0;
    let dragRaf = 0;

    const DRAG_THRESHOLD = 6;

    $: topZIndex = Math.max(0, ...$windows.filter((w) => !w.minimized).map((w) => w.zIndex));

    // Sistem Spaces (full-screen). `inSpace` = sedang menampilkan sebuah app
    // full-screen (bukan desktop biasa). `hasFullscreen` = ada minimal satu app
    // full-screen (syarat scroll/Cmd bisa memindah space).
    $: inSpace = $activeSpaceId !== null;
    // Indeks halaman space aktif ([desktop, app1, app2, ...]). Backdrop desktop
    // (wallpaper + widget) ikut digeser translateY = -activeIndex*100vh supaya
    // SELURUH desktop meluncur pergi saat masuk full-screen — bukan cuma window-nya
    // (kalau backdrop diam, app full-screen terlihat seperti overlay di atas desktop statis).
    $: fsIds = $windows
        .filter((w) => w.mode === 'fullscreen' && !w.minimized)
        .map((w) => w.id);
    $: activeIndex = Math.max(0, [null, ...fsIds].indexOf($activeSpaceId));
    $: desktopShift = -activeIndex * 100; // vh
    $: if ($activeSpaceId !== undefined && typeof window !== 'undefined') {
        window.scrollTo(0, 0);
    }
    // Dock auto-hide saat di full-screen; muncul lagi (peek) saat pointer nempel
    // tepi kiri layar — feel macOS full-screen ("dock di luar desktop").
    let dockPeek = false;

    // DSystem = plugin bawaan (Pusat Sistem). Dipisah dari plugin biasa supaya
    // bisa di-pin paling bawah dock, di bawah divider — konvensi "aplikasi sistem
    // selalu di dasar". Tidak ikut drag-reorder — selalu statis di bawah divider.
    $: baseUserApps = apps.filter((a) => a.slug !== 'dsystem');
    $: userApps = orderApps(baseUserApps, draftOrder ?? $dockOrder);
    $: systemApp = apps.find((a) => a.slug === 'dsystem');

    // Yang dirender rail = seluruh app MINUS yang dicabut user. Launchpad tetap
    // menerima daftar penuh (userApps), jadi app yang dicabut masih bisa
    // ditemukan & dipasang kembali dari sana.
    $: dockApps = userApps.filter((app) => !$dockHidden.includes(app.slug));
    $: inDock = new Set([...dockApps.map((a) => a.slug), ...(systemApp ? [systemApp.slug] : [])]);

    $: dockAvailableHeight = Math.max(DOCK_ICON_MIN, dockViewportHeight - taskbarHeight - DOCK_EDGE_MARGIN);
    $: dockLayout = computeDockLayout({
        appCount: dockApps.length,
        hasSystem: !!systemApp,
        available: dockAvailableHeight,
    });
    $: dockIconSize = dockLayout.icon;
    $: dockGap = dockLayout.gap;
    $: dockCols = dockLayout.cols;
    $: dockScrollMode = dockLayout.scroll;
    $: dockGlyphSize = Math.max(14, Math.round(22 * (dockIconSize / DOCK_ICON_MAX)));
    $: dockMaskImage = buildDockMaskImage(dockScrollMode, canScrollUp, canScrollDown);
    // Recompute fade state tiap kali daftar app / mode scroll berubah — DOM
    // (scrollHeight/clientHeight) baru akurat setelah render berikutnya.
    $: if (dockListEl) { dockApps; systemApp; dockScrollMode; dockCols; tick().then(onDockScroll); }

    // Keanggotaan dock. DSystem dijaga di sini DAN di controller — ia satu-satunya
    // pintu masuk Pusat Sistem dari rail.
    function toggleDock(app) {
        if (app.slug === 'dsystem') return;

        const hidden = $dockHidden.includes(app.slug)
            ? $dockHidden.filter((s) => s !== app.slug)
            : [...$dockHidden, app.slug];

        saveDockHidden(hidden);
    }

    // Ruang yang disisakan ikon desktop untuk rail = tepi kanan rail, diukur dari
    // DOM alih-alih dihitung ulang dari dockIconSize/dockCols: rail punya gutter
    // dan margin negatif sendiri saat mode scroll, jadi rumus tandingan akan
    // meleset persis di keadaan paling padat. Diukur SESUDAH render (tick) —
    // sebelum itu rect masih memuat ukuran rail yang lama.
    let railWidth = 0;
    $: measureRail(dockIconSize, dockCols, dockScrollMode, dockApps);

    function measureRail() {
        tick().then(() => {
            const rect = dockListEl?.getBoundingClientRect();
            if (rect) railWidth = rect.right;
        });
    }

    function desktopGridMetrics() {
        return gridMetrics({
            width: window.innerWidth,
            height: window.innerHeight,
            top: taskbarHeight,
            left: railWidth,
        });
    }

    function addDesktopIcon(app) {
        addIcon(app.slug, desktopGridMetrics());
    }

    // Drag reorder dock — tekan-tahan lalu geser (bukan drag-handle terpisah):
    // klik singkat tanpa lewat threshold tetap buka app seperti biasa (event
    // click native di tombol DockIcon jalan normal), baru dianggap "drag" kalau
    // pointer bergerak melewati DRAG_THRESHOLD sebelum dilepas.
    // data-dock-slug juga dipasang DockIcon.svelte sendiri (dipakai Window.svelte
    // buat target efek genie minimize) — query reorder di bawah SELALU discope
    // via descendant selector '.desktop-dock-flip [data-dock-slug]' supaya cuma
    // kena elemen milik user-app yang draggable, bukan wrapper-nya sendiri, dan
    // bukan ikon dsystem (dirender di luar .desktop-dock-flip, statis/tidak ikut drag).
    const DOCK_ITEM_SELECTOR = '.desktop-dock-flip [data-dock-slug]';

    function onDockPointerDown(event, slug) {
        if (event.button !== 0) return;
        // Satu drag aktif dalam satu waktu — pointer kedua (multi-touch) diabaikan
        // supaya tidak berebut state global dragSlug/draftOrder yang sama.
        if (dragSlug !== null) return;

        const startX = event.clientX;
        const startY = event.clientY;
        let thresholdPassed = false;
        let lastPointer = { x: startX, y: startY };
        // Offset dari titik pointerdown ke pojok kiri-atas item — dipakai supaya
        // item tidak "meloncat" ke bawah kursor, posisinya tetap sesuai titik
        // yang dipegang saat drag mulai.
        let grabOffsetX = 0;
        let grabOffsetY = 0;

        function updateDragPosition(clientX, clientY) {
            const listRect = dockListEl.getBoundingClientRect();
            dragPosX = clientX - listRect.left - grabOffsetX;
            // + scrollTop: style:top item di-drag itu relatif ke konten dock yang
            // bisa ter-scroll (mode shrink-lalu-scroll), bukan ke viewport-nya.
            dragPosY = clientY - listRect.top - grabOffsetY + dockListEl.scrollTop;
        }

        function beginDrag() {
            thresholdPassed = true;
            dragSlug = slug;
            draftOrder = dockApps.map((a) => a.slug);

            const itemEl = dockListEl.querySelector(`.desktop-dock-flip [data-dock-slug="${slug}"]`);
            const itemRect = itemEl.getBoundingClientRect();
            grabOffsetX = startX - itemRect.left;
            grabOffsetY = startY - itemRect.top;
            updateDragPosition(startX, startY);
        }

        function onMove(moveEvent) {
            lastPointer = { x: moveEvent.clientX, y: moveEvent.clientY };

            if (!thresholdPassed) {
                // Ambang dihitung 2D: di rail dua kolom, geser mendatar ke kolom
                // sebelah adalah drag yang sah — ambang sumbu-Y saja menahannya.
                const moved = Math.hypot(moveEvent.clientX - startX, moveEvent.clientY - startY);
                if (moved < DRAG_THRESHOLD) return;
                beginDrag();
            }

            updateDragPosition(moveEvent.clientX, moveEvent.clientY);
            cancelAnimationFrame(dragRaf);
            dragRaf = requestAnimationFrame(() => reorderDraft(slug, lastPointer));
        }

        // Ditembak juga oleh 'click' (capture, sekali) supaya klik native yang
        // otomatis muncul setelah pointerup TIDAK ikut membuka app — tanpa ini,
        // tiap selesai drag-reorder app di bawah kursor bakal ikut kebuka.
        function suppressGhostClick(clickEvent) {
            clickEvent.preventDefault();
            clickEvent.stopPropagation();
        }

        function cleanup() {
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', onEnd);
            window.removeEventListener('pointercancel', onEnd);
        }

        function onEnd() {
            cleanup();
            if (!thresholdPassed) return;

            // Flush reorder rAF yang mungkin masih pending supaya posisi drop
            // terakhir (persis saat pointerup) tidak hilang.
            cancelAnimationFrame(dragRaf);
            reorderDraft(slug, lastPointer);

            const finalOrder = draftOrder;
            dragSlug = null;
            draftOrder = null;
            // Slug yang dicabut dari rail tak punya posisi di layar; taruh di
            // ekor supaya urutannya tetap tersimpan utuh & tak hilang dari
            // dock_order hanya karena sedang tersembunyi.
            saveDockOrder([...finalOrder, ...$dockHidden.filter((s) => !finalOrder.includes(s))]);

            // Kalau 'click' beneran tidak pernah muncul (mis. input touch/pen
            // yang tidak selalu men-sintesis click setelah pointerup), lepas
            // sendiri setelah sesaat — supaya tidak nyangkut & menelan klik
            // user berikutnya yang sama sekali tidak terkait drag ini.
            window.addEventListener('click', suppressGhostClick, { capture: true, once: true });
            setTimeout(() => window.removeEventListener('click', suppressGhostClick, { capture: true }), 300);
        }

        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onEnd, { once: true });
        window.addEventListener('pointercancel', onEnd, { once: true });
    }

    // Hitung ulang posisi slug yang di-drag di dalam draftOrder. Kotak item LAIN
    // diukur langsung dari DOM lewat data-dock-slug (bukan dari state) supaya
    // selalu sinkron dengan hasil render {#each} sebelumnya; index sisipnya
    // ditentukan insertionIndex() yang membandingkan X *dan* Y dalam urutan baca,
    // jadi ia benar di rail satu kolom maupun dua kolom.
    function reorderDraft(slug, pointer) {
        if (!dockListEl || !draftOrder) return;

        const rects = Array.from(dockListEl.querySelectorAll(DOCK_ITEM_SELECTOR))
            .filter((el) => el.dataset.dockSlug !== slug)
            .map((el) => el.getBoundingClientRect());

        const targetIndex = insertionIndex(rects, pointer);

        const currentIndex = draftOrder.indexOf(slug);
        if (targetIndex !== currentIndex) {
            const next = draftOrder.filter((s) => s !== slug);
            next.splice(targetIndex, 0, slug);
            draftOrder = next;
        }
    }

    function openContextMenu(event) {
        // Context menu "Ubah Background…" cuma relevan kalau klik kanan kena
        // desktop background kosong — kalau target-nya window, dock, taskbar,
        // atau widget rail, biarkan (context menu default browser / komponen
        // lain yang urus, jangan paksa munculkan menu ubah background di sana).
        if (event.target.closest('.desktop-window, .desktop-dock, .desktop-taskbar, .desktop-widget-grid, .desktop-icon')) {
            return;
        }
        event.preventDefault();
        contextMenu = { x: event.clientX, y: event.clientY };
    }

    function closeContextMenu() {
        contextMenu = null;
    }

    function openBackgroundPicker() {
        backgroundPickerOpen = true;
    }

    function closeBackgroundPicker() {
        backgroundPickerOpen = false;
    }

    function openThemeDialog() {
        themeDialogOpen = true;
    }

    function closeThemeDialog() {
        themeDialogOpen = false;
    }

    function openTaskDialog() {
        taskDialogOpen = true;
    }

    function closeTaskDialog() {
        taskDialogOpen = false;
    }

    function openP2pCaDialog() {
        p2pCaDialogOpen = true;
    }

    function closeP2pCaDialog() {
        p2pCaDialogOpen = false;
    }

    function openSystemHealthDialog() {
        systemHealthStore.openModal();
    }

    function openLockSettings() {
        lockSettingsOpen = true;
    }

    function closeLockSettings() {
        lockSettingsOpen = false;
    }

    // Launchpad ("Applications") — empat pintu masuk: ikon dock, hotkey,
    // klik-kanan desktop, dan hot corner kiri-bawah.
    function openLaunchpad() {
        cancelHotCorner();
        launchpadOpen = true;
    }

    function closeLaunchpad() {
        launchpadOpen = false;
    }

    // Hot corner KANAN-bawah. Butuh jeda ~250ms supaya pointer yang cuma LEWAT
    // tak membuka panel tanpa diminta.
    //
    // Bukan sudut kiri-bawah: dock hidup di tepi kiri dan TUMBUH ke bawah
    // mengikuti jumlah plugin (tingginya bisa mencapai viewport-20px), sementara
    // pil penanda duduk di viewport-32px — dengan 17 plugin sisanya tinggal 14px,
    // dua plugin lagi sudah saling tindih. Sudut kanan-bawah kosong di layout
    // ini (dock kiri, taskbar atas), jadi aman dipakai.
    const HOT_CORNER_SIZE = 8;
    const HOT_CORNER_NEAR = 120;
    const HOT_CORNER_DELAY = 250;
    let hotCornerTimer = null;
    let hotCornerNear = false;

    function cancelHotCorner() {
        if (hotCornerTimer) {
            clearTimeout(hotCornerTimer);
            hotCornerTimer = null;
        }
        hotCornerNear = false;
    }

    function updateHotCorner(event) {
        // Listener global ini hidup juga saat lock screen / wizard menutupi
        // desktop (markup-nya yang di-gate, bukan komponennya) — jangan sampai
        // hot corner membuka Launchpad di balik layar kunci.
        if (launchpadOpen || $locked || !$onboarded) return cancelHotCorner();
        const inCorner =
            event.clientX >= window.innerWidth - HOT_CORNER_SIZE &&
            event.clientY >= window.innerHeight - HOT_CORNER_SIZE;
        // Zona "dekat" jauh lebih besar dari zona pemicu — cuma untuk memunculkan
        // pil penanda, supaya hot corner-nya bisa ditemukan mata, bukan dihafal.
        hotCornerNear =
            event.clientX >= window.innerWidth - HOT_CORNER_NEAR &&
            event.clientY >= window.innerHeight - HOT_CORNER_NEAR;

        if (inCorner) {
            if (!hotCornerTimer) hotCornerTimer = setTimeout(openLaunchpad, HOT_CORNER_DELAY);
        } else if (hotCornerTimer) {
            clearTimeout(hotCornerTimer);
            hotCornerTimer = null;
        }
    }

    function onWheel(event) {
        // meta/ctrl + scroll bawah → munculkan taskbar. Perpindahan space TIDAK
        // pakai scroll (biar tak bentrok dengan gulir konten) — pakai keyboard.
        if (!(event.metaKey || event.ctrlKey)) return;
        if (event.deltaY > 0) taskbarVisible = true;
    }

    function onKeyDown(event) {
        // Launchpad: F4 (tombol Launchpad di keyboard Apple) atau Cmd+Shift+A
        // ("Applications", meniru Finder). Cmd+Space sengaja dihindari — direbut
        // Spotlight macOS sebelum sampai ke browser. Dicek SEBELUM guard
        // isEditableTarget supaya tetap jalan saat fokus ada di kolom teks
        // sebuah plugin; kombinasinya tak bertabrakan dengan pengetikan.
        if (event.key === 'F4' || (event.metaKey && event.shiftKey && (event.key === 'a' || event.key === 'A'))) {
            if ($locked || !$onboarded) return;
            event.preventDefault();
            launchpadOpen = !launchpadOpen;
            return;
        }
        // Layar penuh browser (bukan zoom/space level window). Sama seperti
        // Launchpad, dicek sebelum guard isEditableTarget — F11 & Cmd+Shift+F
        // bukan karakter yang diketik.
        if (event.key === 'F11' || (event.metaKey && event.shiftKey && (event.key === 'f' || event.key === 'F'))) {
            if ($locked || !$onboarded) return;
            event.preventDefault();
            toggleDisplayFullscreen();
            return;
        }
        // Selagi Launchpad terbuka, keyboard sepenuhnya miliknya (Escape ditelan
        // Modal, panah/Enter oleh panel) — jangan ada shortcut desktop yang ikut
        // menyala di belakangnya.
        if (launchpadOpen) return;
        if (isEditableTarget(event)) return;
        // Cmd+↓ / Cmd+↑ = pindah space (cadangan andal selain scroll).
        if (event.metaKey && event.key === 'ArrowDown') { event.preventDefault(); goToSpace(1); }
        else if (event.metaKey && event.key === 'ArrowUp') { event.preventDefault(); goToSpace(-1); }
        // Esc yang dipakai browser utk keluar layar penuh jangan sekaligus
        // menutup space — satu tekan, satu efek.
        else if (event.key === 'Escape' && escapeBelongsToFullscreen()) { return; }
        // Esc di sebuah space → balik ke desktop biasa.
        else if (event.key === 'Escape' && $activeSpaceId !== null) { exitSpace(); }
    }

    // Reveal dock saat pointer menempel tepi kiri (hanya relevan saat full-screen).
    function onPointerMove(event) {
        updateHotCorner(event);
        if ($activeSpaceId === null) { if (dockPeek) dockPeek = false; return; }
        if (dockPeek) {
            const rect = dockListEl?.getBoundingClientRect();
            if (rect && event.clientX > rect.right + 24) dockPeek = false;
        } else if (event.clientX <= 6) {
            dockPeek = true;
        }
    }

    function onGlobalPointerDown(event) {
        if (taskbarVisible && taskbarEl && !taskbarEl.contains(event.target)) {
            taskbarVisible = false;
        }
    }

    // Boot desktop (fetch plugin + dock) hanya dijalankan saat sudah onboarded &
    // TIDAK terkunci — supaya konten desktop tak di-load/terlihat di belakang
    // wizard/lock screen (privasi + hemat). Sekali boot, tak diulang.
    let booted = false;
    let isLocked = true;
    let isOnboarded = false;
    async function maybeBoot() {
        if (booted || isLocked || !isOnboarded) return;
        booted = true;
        const [manifests] = await Promise.all([pluginRegistry.load(), loadDock(), loadDesktopIcons()]);
        apps = manifests;
    }

    onMount(() => {
        const unsubLock = locked.subscribe((v) => { isLocked = v; maybeBoot(); });
        const unsubOnb = onboarded.subscribe((v) => { isOnboarded = v; maybeBoot(); });

        window.addEventListener('wheel', onWheel, { passive: true });
        window.addEventListener('pointerdown', onGlobalPointerDown, true);
        window.addEventListener('keydown', onKeyDown);
        window.addEventListener('pointermove', onPointerMove, { passive: true });
        window.addEventListener('resize', updateDockViewportHeight);
        return () => {
            cancelHotCorner();
            unsubLock();
            unsubOnb();
            window.removeEventListener('wheel', onWheel);
            window.removeEventListener('pointerdown', onGlobalPointerDown, true);
            window.removeEventListener('keydown', onKeyDown);
            window.removeEventListener('pointermove', onPointerMove);
            window.removeEventListener('resize', updateDockViewportHeight);
        };
    });

    function launch(app) {
        if (app.link) {
            window.location.href = app.link;
            return;
        }
        openWindow({ pluginSlug: app.slug, title: app.name, width: app.width, height: app.height });
    }

    function selectFromTaskbar(win) {
        if (win.minimized) {
            restoreWindow(win.id); // sudah masuk space kalau window full-screen
        } else if (win.mode === 'fullscreen') {
            activeSpaceId.set(win.id); // pindah ke space-nya, bukan sekadar fokus
            focusWindow(win.id);
        } else {
            activeSpaceId.set(null); // window biasa → pastikan di desktop
            focusWindow(win.id);
        }
        taskbarVisible = false;
    }
</script>

{#if !$onboarded}
    <WelcomeWizard />
{:else if $locked}
    <LockScreen />
{:else}
<div class="desktop" on:contextmenu={openContextMenu}>
    <!-- Backdrop desktop = "space" halaman-0: wallpaper + widget. Digeser vertikal
         bareng window normal saat pindah ke full-screen, jadi transisinya benar-benar
         "pindah space" (bukan overlay di atas desktop diam). transform di sini juga
         jadi containing block untuk Background/WidgetHost yang position:fixed. -->
    <div
        class="desktop-backdrop"
        style:--space-shift="{desktopShift}vh"
        style:transform={desktopShift !== 0 ? `translateY(${desktopShift}vh)` : null}
    >
        <Background />

        <!-- Pintasan app di area desktop. Di DALAM backdrop supaya ikut meluncur
             saat pindah space, dan sebelum WidgetHost supaya widget menang saat
             berhimpit. -->
        <DesktopIcons
            apps={[...userApps, ...(systemApp ? [systemApp] : [])]}
            onLaunch={launch}
            {inDock}
            onToggleDock={toggleDock}
            {taskbarHeight}
            {railWidth}
        />

        <!-- Semua surface widget dari paket (resources/js/widgets/*) — rail (metrics),
             overlay (greeting, ai-chat), window (system-monitor) — di-mount via
             WidgetHost. Kernel desktop tak lagi hard-import fitur konkret apa pun. -->
        <WidgetHost />
    </div>

    {#if contextMenu}
        <ContextMenu
            x={contextMenu.x}
            y={contextMenu.y}
            onClose={closeContextMenu}
            onOpenLaunchpad={openLaunchpad}
            onOpenTasks={openTaskDialog}
            onOpenP2pCa={openP2pCaDialog}
            onOpenSystemHealth={openSystemHealthDialog}
            onChangeBackground={openBackgroundPicker}
            onChangeTheme={openThemeDialog}
            onLock={$pinEnabled ? lock : null}
            onLockSettings={openLockSettings}
            onArrangeIcons={() => arrangeIcons(desktopGridMetrics())}
        />
    {/if}

    {#if lockSettingsOpen}
        <LockSettingsDialog onClose={closeLockSettings} />
    {/if}

    {#if backgroundPickerOpen}
        <BackgroundPickerDialog onClose={closeBackgroundPicker} />
    {/if}

    {#if themeDialogOpen}
        <ThemeDialog onClose={closeThemeDialog} />
    {/if}

    {#if taskDialogOpen}
        <TaskDialog onClose={closeTaskDialog} />
    {/if}

    {#if p2pCaDialogOpen}
        <P2pCaDialog onClose={closeP2pCaDialog} />
    {/if}

    <DaemonHealthDialog />

    <DialogHost />
    <ToastHost />
    <PipHost />

    {#if launchpadOpen}
        <!-- Sengaja di luar .desktop-backdrop: backdrop ikut translateY saat
             pindah space, dan panel yang ikut terseret akan keluar viewport. -->
        <!-- Daftar PENUH, bukan `dockApps`: app yang dicabut dari rail harus tetap
             bisa ditemukan di sini — itu satu-satunya jalan memasangnya kembali. -->
        <Launchpad
            apps={[...userApps, ...(systemApp ? [systemApp] : [])]}
            onLaunch={launch}
            onClose={closeLaunchpad}
            {inDock}
            onToggleDock={toggleDock}
            onAddToDesktop={addDesktopIcon}
        />
    {/if}

    <!-- Penanda hot corner kanan-bawah: muncul samar saat pointer mendekat, biar
         pintu masuk ini bisa ditemukan mata dan bukan cuma dihafal. Ikut sembunyi
         saat berada di full-screen space, sama seperti dock. -->
    <button
        class="desktop-hotcorner"
        class:is-near={hotCornerNear && !launchpadOpen && !inSpace}
        type="button"
        aria-label={$t('desktop.openLaunchpad')}
        on:click={openLaunchpad}
    >Applications</button>

    <div
        class="desktop-windows-layer"
        style={taskbarVisible ? `clip-path: inset(${taskbarHeight}px 0 0 0);` : ''}
    >
        {#each $windows as win (win.id)}
            <Window {win} />
        {/each}
    </div>

    {#if $windows.length > 0}
        <div class="desktop-taskbar" class:is-visible={taskbarVisible} bind:this={taskbarEl} bind:clientHeight={taskbarHeight}>
            {#each $windows as win (win.id)}
                <button
                    class="desktop-taskbar-item"
                    class:is-minimized={win.minimized}
                    class:is-active={!win.minimized && win.zIndex === topZIndex}
                    on:click={() => selectFromTaskbar(win)}
                >
                    {win.title}
                </button>
            {/each}
        </div>
    {/if}

    <div
        class="desktop-dock"
        class:is-space={inSpace}
        class:is-peek={dockPeek}
        class:is-scrolling={dockScrollMode}
        bind:this={dockListEl}
        on:scroll={onDockScroll}
        style:--dock-icon-size="{dockIconSize}px"
        style:--dock-gap="{dockGap}px"
        style:--dock-cols={dockCols}
        style:max-height={dockScrollMode ? `${dockAvailableHeight}px` : ''}
        style:mask-image={dockMaskImage}
        style:-webkit-mask-image={dockMaskImage}
    >
        <!-- Ikon Launchpad: di-pin di puncak dock, DI LUAR .desktop-dock-flip —
             jadi tak ikut drag-reorder dan tak masuk dock_order. Slug 'launchpad'
             bukan slug plugin mana pun, jadi aman dipakai anchor tooltip tanpa
             bentrok dengan target genie minimize (Window.svelte). -->
        <DockIcon
            icon="layout-grid"
            name="Applications"
            slug="launchpad"
            glyphSize={dockGlyphSize}
            onClick={openLaunchpad}
        />
        <div class="desktop-dock-divider"></div>

        {#each dockApps as app (app.slug)}
            <div
                class="desktop-dock-flip"
                class:is-dragging={app.slug === dragSlug}
                animate:flip={{ duration: app.slug === dragSlug ? 0 : 180 }}
                style:left={app.slug === dragSlug ? `${dragPosX}px` : ''}
                style:top={app.slug === dragSlug ? `${dragPosY}px` : ''}
            >
                <DockContextMenu
                    app={app}
                    onRemoveFromDock={toggleDock}
                    onAddToDesktop={addDesktopIcon}
                    let:menuOpen
                >
                    <DockIcon
                        icon={app.icon ?? 'app-window'}
                        name={app.name}
                        slug={app.slug}
                        dragging={app.slug === dragSlug}
                        {menuOpen}
                        glyphSize={dockGlyphSize}
                        onClick={() => launch(app)}
                        onPointerDown={(event) => onDockPointerDown(event, app.slug)}
                    />
                </DockContextMenu>
            </div>
        {/each}

        {#if dockApps.length === 0}
            <span class="desktop-dock-empty">{$t('dock.empty')}</span>
        {/if}

        <!-- Kelompok sistem: layar penuh + pengaturan berbagi SATU divider —
             keduanya kontrol desktop, bukan app yang bisa di-reorder. -->
        {#if displayFullscreenSupported || systemApp}
            <div class="desktop-dock-divider"></div>
            <div class="desktop-dock-system">
                {#if displayFullscreenSupported}
                    <DockIcon
                        icon={$displayFullscreen ? 'minimize' : 'maximize'}
                        name={$displayFullscreen ? $t('desktop.exitFullscreen') : $t('desktop.fullscreen')}
                        slug="fullscreen"
                        glyphSize={dockGlyphSize}
                        onClick={toggleDisplayFullscreen}
                    />
                {/if}
                {#if systemApp}
                    <DockContextMenu app={systemApp} onAddToDesktop={addDesktopIcon} let:menuOpen>
                        <DockIcon icon={systemApp.icon ?? 'settings'} name={systemApp.name} slug={systemApp.slug} {menuOpen} glyphSize={dockGlyphSize} onClick={() => launch(systemApp)} />
                    </DockContextMenu>
                {/if}
            </div>
        {/if}
    </div>
</div>
{/if}

<style>
    .desktop {
        position: fixed;
        inset: 0;
        overflow: clip;
    }

    /* Backdrop desktop (wallpaper + widget) sebagai halaman-0 sistem Spaces.
       Ikut meluncur vertikal saat pindah space — samakan easing dgn window
       (.desktop-window) supaya bergerak sinkron. */
    .desktop-backdrop {
        position: absolute;
        inset: 0;
        transform: none;
        transition: transform 600ms cubic-bezier(0.33, 0, 0.2, 1);
    }

    .desktop-windows-layer {
        position: fixed;
        inset: 0;
        /* Window "space" yang tidak aktif digeser keluar viewport (translateY
           ±100vh) untuk transisi slide — clip di sini supaya tak bikin scroll. */
        overflow: clip;
        /* Di atas desktop-widgets-rail — window.svelte sendiri mengatur urutan
           antar-window lewat z-index inline per win.zIndex, tapi itu di-scope
           di dalam stacking context layer ini. Layer ini sendiri full-viewport
           tapi kebanyakan areanya kosong — pointer-events:none di sini, lalu
           .desktop-window (Window.svelte) pasang pointer-events:auto sendiri,
           supaya area kosong tidak memblokir klik/hover ke widget di belakangnya. */
        pointer-events: none;
        z-index: 5;
    }

    /* Grid, bukan flex-column: begitu satu kolom tak muat lagi (computeDockLayout
       di ../lib/dockLayout.js), --dock-cols jadi 2 dan ikon mengalir ke kolom
       kedua. Divider, ikon Launchpad, dan DSystem tetap satu baris penuh. */
    .desktop-dock {
        position: fixed;
        top: 50%;
        left: 1.25rem;
        transform: translateY(-50%);
        z-index: 10;
        display: grid;
        grid-template-columns: repeat(var(--dock-cols, 1), auto);
        justify-items: center;
        align-content: start;
        gap: var(--dock-gap, 0.85rem);
        transition: transform 0.28s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.28s ease;
    }

    /* Anak langsung rail yang BUKAN ubin app: ikon Launchpad (.desktop-dock-item,
       dirender DockIcon tanpa pembungkus), kedua divider, pembungkus menu milik
       DSystem (.dockmenu-trigger — ubin app punya pembungkus .desktop-dock-flip
       sendiri, jadi selector anak-langsung ini tak mengenainya), dan teks
       "Dock kosong". Semuanya satu baris penuh. */
    .desktop-dock > :global(.desktop-dock-item),
    .desktop-dock > :global(.dockmenu-trigger),
    .desktop-dock-divider,
    .desktop-dock-empty {
        grid-column: 1 / -1;
    }

    /* Shrink-lalu-scroll: kalau icon+gap di ukuran minimum masih kelebihan
       (computeDockLayout di script), dock jadi scrollable dengan mask-image
       (bukan overlay warna) sebagai fade hint di ujung yang masih ada konten. */
    .desktop-dock.is-scrolling {
        overflow-y: auto;
        overflow-x: hidden;
        /* Scrollbar disembunyikan — fade-mask atas/bawah (mask-image) sudah jadi
           afordansi "masih ada konten", persis dock macOS. Scrollbar `thin` 4px
           memakan lebar konten dan, dikombinasikan dengan overflow-x:hidden,
           memotong tepi kanan ikon rata. Scroll tetap jalan via wheel/drag. */
        scrollbar-width: none;
        /* Gutter horizontal supaya hover translateX(6px) + box-shadow ikon tak
           kepotong overflow-x:hidden; margin negatif meniadakannya dari layout
           sehingga posisi visual dock TIDAK bergeser saat masuk/keluar mode
           scroll (left: 1.25rem tetap, ikon tetap di tempat). */
        padding-inline: 0.75rem;
        margin-inline: -0.75rem;
    }

    .desktop-dock.is-scrolling::-webkit-scrollbar {
        display: none;
    }

    /* Full-screen (di dalam sebuah Space): dock geser keluar tepi kiri; muncul
       lagi saat pointer menempel tepi (is-peek) — feel macOS full-screen. */
    .desktop-dock.is-space {
        transform: translate(calc(-100% - 1.25rem), -50%);
        opacity: 0;
        pointer-events: none;
    }

    .desktop-dock.is-space.is-peek {
        transform: translateY(-50%);
        opacity: 1;
        pointer-events: auto;
    }

    /* Selagi di-drag, ikon dilepas dari flex flow (position:absolute, relatif
       ke .desktop-dock yang jadi containing block-nya lewat transform) supaya
       posisinya murni ditentukan style:left/top yang mengikuti pointer —
       tidak lagi ikut serta di flex layout / animate:flip milik sibling. */
    .desktop-dock-flip.is-dragging {
        position: absolute;
        z-index: 20;
    }

    .desktop-dock-empty {
        font-size: 0.65rem;
        color: var(--dlabsos-text-muted);
        text-align: center;
        max-width: 4.5rem;
    }

    /* Pemisah antara plugin user (atas) dan aplikasi sistem bawaan / DSystem (bawah). */
    .desktop-dock-divider {
        width: 1.5rem;
        height: 1px;
        background: var(--dlabsos-surface-border);
    }

    /* Kelompok sistem ikut kolom dock (bukan satu baris penuh seperti item pinned
       lain) — wadahnya yang memenuhi baris, isinya berdampingan seperti ubin app. */
    .desktop-dock-system {
        grid-column: 1 / -1;
        display: grid;
        grid-template-columns: repeat(var(--dock-cols, 1), auto);
        justify-items: center;
        gap: var(--dock-gap, 0.85rem);
    }

    /* Hot corner kiri-bawah → Launchpad. Selalu ada di DOM (dan bisa diklik
       langsung), tapi nyaris tak terlihat sampai pointer mendekat — pintu masuk
       tanpa jejak visual sama saja dengan tidak ada. */
    .desktop-hotcorner {
        position: fixed;
        right: var(--dlabsos-space-4);
        bottom: var(--dlabsos-space-4);
        z-index: 60;
        padding: var(--dlabsos-space-1) var(--dlabsos-space-3);
        border-radius: var(--dlabsos-radius-full);
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface-soft);
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-xs);
        cursor: pointer;
        opacity: 0;
        pointer-events: none;
        transform: translateY(4px);
        transition: opacity 200ms ease, transform 200ms ease;
    }

    .desktop-hotcorner.is-near {
        opacity: 1;
        pointer-events: auto;
        transform: none;
    }

    /* Keyboard: pil ini juga jadi target Tab yang sah, jadi ia harus terlihat
       saat ter-fokus meski pointer tak pernah mendekat. */
    .desktop-hotcorner:focus-visible {
        opacity: 1;
        pointer-events: auto;
        transform: none;
        outline: 2px solid var(--dlabsos-blue);
        outline-offset: 2px;
    }

    .desktop-taskbar {
        position: fixed;
        top: 0;
        left: 0;
        right: 0;
        width: 100%;
        z-index: 50;
        box-sizing: border-box;
        display: flex;
        align-items: center;
        justify-content: center;
        gap: 0.4rem;
        padding: 0.55rem 1rem;
        border-bottom: 1px solid var(--dlabsos-divider);
        background: var(--dlabsos-surface-soft);
        backdrop-filter: blur(4px) saturate(160%);
        box-shadow: 0 8px 24px -8px rgb(15 23 42 / 0.35);
        opacity: 0;
        pointer-events: none;
        transform: translateY(-100%);
        transition: opacity 0.16s ease, transform 0.16s ease;
    }

    .desktop-taskbar.is-visible {
        opacity: 1;
        pointer-events: auto;
        transform: translateY(0);
    }

    .desktop-taskbar-item {
        font-size: 0.75rem;
        font-weight: 500;
        color: var(--dlabsos-text);
        border: none;
        border-radius: var(--dlabsos-radius-md);
        padding: 0.3rem 0.65rem;
        background: transparent;
        cursor: pointer;
    }

    .desktop-taskbar-item.is-active {
        background: rgb(var(--dlabsos-blue-rgb) / 0.18);
        box-shadow: inset 0 0 0 1px rgb(var(--dlabsos-blue-rgb) / 0.35);
    }

    .desktop-taskbar-item.is-minimized {
        color: var(--dlabsos-text-muted);
    }
</style>
