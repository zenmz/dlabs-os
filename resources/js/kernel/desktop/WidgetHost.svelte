<script>
    // Host surface widget di desktop — render container per surface `rail`/`overlay`
    // dari daftar paket widget (widgetLoader), lalu panggil mountSurface() paket-nya.
    // Surface `window` TIDAK di sini — itu dibuka via openWindow dan di-mount oleh
    // Window.svelte. Kernel window/desktop dengan begini tak lagi hard-import fitur.
    //
    // Posisi + ukuran tiap surface ditata dalam grid virtual 24x14 yang membentang
    // seluruh desktop (widgetLayoutStore.js). Semua widget di-drag lewat grip handle;
    // HANYA surface `overlay` yang dapat resize handle (rail/metrics ukurannya
    // tetap dari manifest). `.grid-slot` STRETCH mengisi persis colSpan/rowSpan
    // yang direservasi (bukan shrink-to-content) — supaya ukuran render widget
    // selalu sama dengan ukuran yang dipakai untuk deteksi tabrakan (findFreeSlot).
    // Widget (WidgetCard/AiChat/Greeting) sendiri wajib fluid (100%/100%) mengisi
    // slot ini, bukan lagi width fixed rem.
    import { onDestroy, onMount, mount as mountComponent, unmount as unmountComponent } from 'svelte';
    import GripVertical from '@lucide/svelte/icons/grip-vertical';
    import { listWidgetSurfaces, loadWidget } from './widgetLoader.js';
    import { buildWidgetCtx } from './widgetContext.js';
    import { locale, ensureCatalog, t, tSync } from '@dlabsos/i18n';
    import { get } from 'svelte/store';
    import { license } from '../license/client.js';
    import { CORE_PRODUCT_ID, surfacesBlockedByCoreGate } from '../license/restrictedShell.js';
    import LicenseGate from './LicenseGate.svelte';
    import {
        GRID_COLS,
        GRID_ROWS,
        RAIL_ROW_GAP,
        widgetLayout,
        loadWidgetLayout,
        saveWidgetLayout,
        layoutFor,
        minSpanFor,
        hasSavedPosition,
        clampToGrid,
        rectsOverlap,
        findFreeSlot,
    } from './widgetLayoutStore.js';

    const surfaces = listWidgetSurfaces();
    const byOrder = (a, b) => (a.order ?? 0) - (b.order ?? 0);
    const railSurfaces = surfaces.filter((s) => s.kind === 'rail').sort(byOrder);
    const overlaySurfaces = surfaces.filter((s) => s.kind === 'overlay').sort(byOrder);
    const gridSurfaces = [...railSurfaces, ...overlaySurfaces];

    const keyOf = (s) => `${s.slug}:${s.id}`;

    onMount(loadWidgetLayout);

    // Surface yang tertutup gerbang core DISEMBUNYIKAN, bukan diganti gerbang
    // satu per satu: `metrics` sendiri punya 3 kartu rail, dan ai-chat/greeting
    // panel mengambang — memasang LicenseGate di masing-masing mengubah desktop
    // jadi deretan papan peringatan di layar orang yang justru sedang berusaha
    // memulihkan lisensinya. Window tetap menggerbang (Window.svelte): di sana
    // user membukanya sendiri, jadi penjelasannya memang yang dicari.
    let coreBlocked = new Set();
    onMount(async () => {
        coreBlocked = await surfacesBlockedByCoreGate(
            gridSurfaces.map((s) => s.slug),
            async () => (await license.require(CORE_PRODUCT_ID)).allowed,
        );
    });

    let gridEl;

    // Ukuran sel sungguhan — perhitungkan `gap` (lihat .desktop-widget-grid di
    // style di bawah) supaya konversi pixel<->sel akurat, bukan cuma
    // rect.width/GRID_COLS (yang akan meleset kalau ada gap antar sel).
    function cellSize(rect) {
        const cs = getComputedStyle(gridEl);
        const colGap = parseFloat(cs.columnGap) || 0;
        const rowGap = parseFloat(cs.rowGap) || 0;
        return {
            cellW: (rect.width - colGap * (GRID_COLS - 1)) / GRID_COLS,
            cellH: (rect.height - rowGap * (GRID_ROWS - 1)) / GRID_ROWS,
        };
    }

    // --- Drag (posisi) ---
    let dragKey = null;
    let dragSpan = { colSpan: 1, rowSpan: 1 };
    let dragOffset = { x: 0, y: 0 };
    let dragPos = null;

    // --- Resize (ukuran, hanya surface overlay) ---
    let resizeKey = null;
    let resizeDir = null;
    let resizeMinSpan = { minColSpan: 1, minRowSpan: 1 };
    let resizeStart = { col: 0, row: 0, colSpan: 1, rowSpan: 1 };
    let resizeStartPx = { x: 0, y: 0 };
    let resizeBox = null;

    // Posisi/ukuran yang sedang di-drag/resize ditata terpisah dari $widgetLayout
    // supaya preview mengikuti pointer TANPA menulis ke store/PUT tiap frame —
    // baru saveWidgetLayout() sekali saat pointerup (commit).
    $: visibleSurfaces = gridSurfaces.filter((s) => !coreBlocked.has(s.slug));

    $: positioned = (() => {
        let cumulativeRailRow = 0;
        return visibleSurfaces.map((s) => {
            const key = keyOf(s);
            let layout = layoutFor(key, s, $widgetLayout);

            if (s.kind === 'rail') {
                if (!hasSavedPosition(key, $widgetLayout)) {
                    layout = { ...layout, row: cumulativeRailRow };
                }
                cumulativeRailRow += layout.rowSpan + RAIL_ROW_GAP;
            }

            if (dragKey === key && dragPos) layout = { ...layout, col: dragPos.col, row: dragPos.row };
            if (resizeKey === key && resizeBox) layout = { ...resizeBox };
            return { ...s, ...layout, key };
        });
    })();

    function otherRects(excludeKey) {
        return positioned
            .filter((p) => p.key !== excludeKey)
            .map((p) => ({ col: p.col, row: p.row, colSpan: p.colSpan, rowSpan: p.rowSpan }));
    }

    function startDrag(event, s) {
        event.preventDefault();
        if (!gridEl) return;

        const key = keyOf(s);
        const layout = layoutFor(key, s, $widgetLayout);
        const rect = gridEl.getBoundingClientRect();
        const { cellW, cellH } = cellSize(rect);

        dragKey = key;
        dragSpan = { colSpan: layout.colSpan, rowSpan: layout.rowSpan };
        dragPos = { col: layout.col, row: layout.row };
        dragOffset = {
            x: event.clientX - (rect.left + layout.col * cellW),
            y: event.clientY - (rect.top + layout.row * cellH),
        };

        window.addEventListener('pointermove', onDrag);
        window.addEventListener('pointerup', stopDrag, { once: true });
    }

    function onDrag(event) {
        if (!dragKey || !gridEl) return;
        const rect = gridEl.getBoundingClientRect();
        const { cellW, cellH } = cellSize(rect);
        const col = Math.round((event.clientX - dragOffset.x - rect.left) / cellW);
        const row = Math.round((event.clientY - dragOffset.y - rect.top) / cellH);
        const target = clampToGrid(col, row, dragSpan.colSpan, dragSpan.rowSpan);
        // Resolve tabrakan LIVE selama drag (bukan cuma sekali saat dilepas) —
        // supaya preview yang kelihatan SAMA PERSIS dengan posisi final yang
        // tersimpan. Tanpa ini, widget bisa terlihat "pas" di preview (padahal
        // menabrak, tak kentara krn transparansi kartu), lalu melompat ke posisi
        // lain saat pointerup — kaget & terasa seperti bug.
        dragPos = findFreeSlot(target, dragSpan, otherRects(dragKey));
    }

    function stopDrag() {
        if (dragKey && dragPos) {
            saveWidgetLayout(dragKey, { col: dragPos.col, row: dragPos.row });
        }
        dragKey = null;
        dragPos = null;
        window.removeEventListener('pointermove', onDrag);
        // pointerup dipasang { once: true } (auto-lepas saat fire normal); lepas
        // eksplisit juga supaya bersih kalau dipanggil dari onDestroy sebelum fire.
        window.removeEventListener('pointerup', stopDrag);
    }

    function startResize(event, dir, s) {
        event.preventDefault();
        event.stopPropagation();
        if (!gridEl) return;

        const key = keyOf(s);
        const layout = layoutFor(key, s, $widgetLayout);

        resizeKey = key;
        resizeDir = dir;
        resizeMinSpan = minSpanFor(s);
        resizeStart = { col: layout.col, row: layout.row, colSpan: layout.colSpan, rowSpan: layout.rowSpan };
        resizeStartPx = { x: event.clientX, y: event.clientY };
        resizeBox = { ...resizeStart };

        window.addEventListener('pointermove', onResize);
        window.addEventListener('pointerup', stopResize, { once: true });
    }

    function onResize(event) {
        if (!resizeKey || !gridEl) return;
        const rect = gridEl.getBoundingClientRect();
        const { cellW, cellH } = cellSize(rect);
        const dCol = Math.round((event.clientX - resizeStartPx.x) / cellW);
        const dRow = Math.round((event.clientY - resizeStartPx.y) / cellH);

        let { col, row, colSpan, rowSpan } = resizeStart;

        if (resizeDir.includes('e')) colSpan = resizeStart.colSpan + dCol;
        if (resizeDir.includes('s')) rowSpan = resizeStart.rowSpan + dRow;
        if (resizeDir.includes('w')) {
            colSpan = resizeStart.colSpan - dCol;
            col = resizeStart.col + dCol;
        }
        if (resizeDir.includes('n')) {
            rowSpan = resizeStart.rowSpan - dRow;
            row = resizeStart.row + dRow;
        }

        // Clamp minimum — kalau kena batas, tarik balik sisi yang digeser supaya
        // sisi berlawanan tidak ikut bergeser (edge tetap di tempatnya).
        if (colSpan < resizeMinSpan.minColSpan) {
            if (resizeDir.includes('w')) col -= resizeMinSpan.minColSpan - colSpan;
            colSpan = resizeMinSpan.minColSpan;
        }
        if (rowSpan < resizeMinSpan.minRowSpan) {
            if (resizeDir.includes('n')) row -= resizeMinSpan.minRowSpan - rowSpan;
            rowSpan = resizeMinSpan.minRowSpan;
        }

        // Clamp ke batas grid.
        col = Math.max(0, col);
        row = Math.max(0, row);
        if (col + colSpan > GRID_COLS) colSpan = GRID_COLS - col;
        if (row + rowSpan > GRID_ROWS) rowSpan = GRID_ROWS - row;

        // Resolve tabrakan LIVE selama resize (bukan cuma sekali saat dilepas) —
        // sama alasannya dengan drag: preview yang kelihatan harus SAMA PERSIS
        // dengan yang tersimpan, supaya tak ada lompatan mengagetkan saat lepas.
        resizeBox = resolveResizeCollision({ col, row, colSpan, rowSpan }, otherRects(resizeKey));
    }

    // Kalau ukuran/posisi bentrok widget lain, kecilkan bertahap dulu (turun ke
    // minimum) sebelum jatuh ke findFreeSlot (yang kalau perlu memindahkan
    // posisi, dan sebagai last resort mengizinkan overlap).
    function resolveResizeCollision(box, others) {
        let { col, row, colSpan, rowSpan } = box;
        while (
            others.some((o) => rectsOverlap({ col, row, colSpan, rowSpan }, o)) &&
            (colSpan > resizeMinSpan.minColSpan || rowSpan > resizeMinSpan.minRowSpan)
        ) {
            if (colSpan > resizeMinSpan.minColSpan) colSpan -= 1;
            if (rowSpan > resizeMinSpan.minRowSpan) rowSpan -= 1;
        }
        const resolved = findFreeSlot({ col, row }, { colSpan, rowSpan }, others);
        return { col: resolved.col, row: resolved.row, colSpan, rowSpan };
    }

    function stopResize() {
        if (resizeKey && resizeBox) {
            saveWidgetLayout(resizeKey, resizeBox);
        }
        resizeKey = null;
        resizeBox = null;
        window.removeEventListener('pointermove', onResize);
        window.removeEventListener('pointerup', stopResize);
    }

    onDestroy(() => {
        stopDrag();
        stopResize();
    });

    // Action: mount surface widget ke node saat dibuat, unmount saat node dilepas.
    // loadWidget(slug) memakai cache modul ES — surface dari slug sama berbagi satu
    // instance bundle (mis. metricsStore singleton) walau di-mount terpisah.
    //
    // Loader gating (Fase 5 lanjutan): kalau s.license.required=true dan entitlement
    // tak aktif, mount LicenseGate alih-alih loadWidget/mountSurface. Manifest tanpa
    // `license` (mayoritas saat ini) fail-open — lolos seperti biasa.
    //
    // Gerbang CORE tidak lewat sini (surface-nya disembunyikan lebih dulu) —
    // beda perlakuan yang disengaja, lihat catatan di `coreBlocked`.
    function surface(node, s) {
        let bundle;
        let gateInstance;
        const ctx = buildWidgetCtx({ dialogKey: `widget:${keyOf(s)}`, apiBase: s.apiBase, slug: s.slug });

        (async () => {
            // Gerbang CORE tak ditangani di sini: surface-nya sudah disaring
            // keluar sebelum dirender (lihat `coreBlocked`/`visibleSurfaces`).
            // Yang tersisa gerbang PER-PAKET — widget premium yang butuh
            // entitlement sendiri, dan itu memang layak menjelaskan diri di
            // tempatnya berdiri.
            if (s.license?.required && s.license?.product_id) {
                const decision = await license.require(s.license.product_id);
                if (!decision.allowed) {
                    gateInstance = mountComponent(LicenseGate, {
                        target: node,
                        props: {
                            productId: s.license.product_id,
                            decision,
                            openMarket: ctx.license.openMarket,
                        },
                    });
                    return;
                }
            }
            try {
                bundle = await loadWidget(s.slug);
                // Katalog paket lazy — dipastikan siap sebelum mount supaya frame
                // pertama rail/overlay tak menampilkan key mentah (no-op kalau
                // widget itu tak punya manifest.i18n).
                await ensureCatalog(s.slug, get(locale));
                bundle.mountSurface(s.id, node, ctx);
            } catch (err) {
                node.textContent = tSync('desktop.widgetLoadFailed', { message: err.message });
            }
        })();

        return {
            destroy() {
                bundle?.unmountSurface?.(s.id);
                if (gateInstance) unmountComponent(gateInstance);
            },
        };
    }
</script>

{#if positioned.length > 0}
    <div class="desktop-widget-grid" bind:this={gridEl}>
        {#each positioned as s (s.key)}
            <div
                class="grid-slot"
                class:is-dragging={dragKey === s.key}
                class:is-resizing={resizeKey === s.key}
                style="grid-column:{s.col + 1} / span {s.colSpan}; grid-row:{s.row + 1} / span {s.rowSpan};"
            >
                <button
                    type="button"
                    class="grid-slot-handle"
                    aria-label={$t('widgetHost.move', { name: s.widgetName })}
                    title={$t('widgetHost.drag')}
                    on:pointerdown={(e) => startDrag(e, s)}
                >
                    <GripVertical size={14} strokeWidth={2} aria-hidden="true" />
                </button>
                <div class="desktop-widget-slot" use:surface={s}></div>

                {#if s.kind === 'overlay'}
                    <div class="resize-edge resize-edge-n" on:pointerdown={(e) => startResize(e, 'n', s)}></div>
                    <div class="resize-edge resize-edge-s" on:pointerdown={(e) => startResize(e, 's', s)}></div>
                    <div class="resize-edge resize-edge-e" on:pointerdown={(e) => startResize(e, 'e', s)}></div>
                    <div class="resize-edge resize-edge-w" on:pointerdown={(e) => startResize(e, 'w', s)}></div>
                    <div class="resize-corner resize-corner-nw" on:pointerdown={(e) => startResize(e, 'nw', s)}></div>
                    <div class="resize-corner resize-corner-ne" on:pointerdown={(e) => startResize(e, 'ne', s)}></div>
                    <div class="resize-corner resize-corner-sw" on:pointerdown={(e) => startResize(e, 'sw', s)}></div>
                    <div class="resize-corner resize-corner-se" on:pointerdown={(e) => startResize(e, 'se', s)}></div>
                {/if}
            </div>
        {/each}
    </div>
{/if}

<style>
    .desktop-widget-grid {
        position: fixed;
        /* Inset dari tepi layar (bukan 0) — widget tak boleh nempel persis ke
           pinggir desktop. `cellSize()`/drag/resize di script pakai
           `gridEl.getBoundingClientRect()`, yang otomatis sudah memperhitungkan
           inset ini (rect elemen fixed ini sendiri sudah menyusut), jadi tak
           perlu penyesuaian logic pixel<->sel. */
        inset: 1rem;
        /* Di bawah desktop-windows-layer (z-index 5) supaya window menutupi grid
           widget, bukan sebaliknya — berperilaku seperti widget desktop, bukan HUD. */
        z-index: 1;
        display: grid;
        grid-template-columns: repeat(24, 1fr);
        grid-template-rows: repeat(14, 1fr);
        /* Jarak antar sel — tanpa ini widget yang bersinggungan (drag/anti-overlap
           menempatkannya tepat berdampingan) kelihatan menempel tanpa margin sama
           sekali. cellSize() di script memperhitungkan gap ini juga saat konversi
           pixel<->sel drag/resize, supaya tetap akurat. */
        gap: 0.75rem;
        /* Area kosong grid tak boleh memblokir klik desktop di belakangnya — tiap
           .grid-slot yang benar-benar berisi widget yang mengaktifkan lagi. */
        pointer-events: none;
    }

    .grid-slot {
        position: relative;
        pointer-events: auto;
        /* STRETCH (default grid item, tidak di-override) — ukuran render widget
           TAK BOLEH melebihi colSpan/rowSpan yang direservasi (supaya deteksi
           tabrakan findFreeSlot akurat & tak overflow ke sel tetangga). Widget
           overlay (AiChat/Greeting) wajib fluid (100%/100%) mengisi ini penuh,
           terutama karena resizable — box-nya HARUS mencerminkan ukuran pilihan
           user, walau kontennya lebih pendek dari itu. */
        min-width: 0;
        min-height: 0;
    }

    .grid-slot.is-dragging,
    .grid-slot.is-resizing {
        z-index: 1;
        opacity: 0.85;
    }

    .desktop-widget-slot {
        display: contents;
    }

    /* Grip drag — tersembunyi sampai slot di-hover, supaya tak mengganggu visual
       widget (terutama greeting yang murni dekoratif/click-through). Token
       --dlabsos-* (app.css) dipakai supaya konsisten dengan chrome window/dock,
       bukan warna hardcode. z-index 3 (di atas resize-corner 2) supaya tetap
       bisa diklik walau berhimpit dgn resize-corner-ne di pojok kanan-atas. */
    .grid-slot-handle {
        position: absolute;
        top: 0.25rem;
        right: 0.25rem;
        z-index: 3;
        display: flex;
        align-items: center;
        justify-content: center;
        width: 1.5rem;
        height: 1.5rem;
        padding: 0;
        border: 1px solid var(--dlabsos-surface-border);
        border-radius: var(--dlabsos-radius-sm);
        background: var(--dlabsos-surface-strong);
        color: var(--dlabsos-text);
        opacity: 0;
        cursor: grab;
        transition: opacity 0.15s ease;
    }

    .grid-slot:hover .grid-slot-handle,
    .grid-slot-handle:active {
        opacity: 0.8;
    }

    .grid-slot-handle:active {
        cursor: grabbing;
    }

    /* Resize handle — hanya dirender untuk surface overlay (lihat template).
       Pola identik Window.svelte (edge tipis di tiap sisi + handle persegi di
       tiap sudut, sudut menang atas edge di area tumpang tindih). Tersembunyi
       sampai slot di-hover, sama seperti grip drag. */
    .resize-edge,
    .resize-corner {
        position: absolute;
        opacity: 0;
        transition: opacity 0.15s ease;
    }

    .grid-slot:hover .resize-edge,
    .grid-slot:hover .resize-corner {
        opacity: 1;
    }

    .resize-edge {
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

    .resize-corner {
        z-index: 2;
        width: 0.9rem;
        height: 0.9rem;
    }

    .resize-corner-nw { top: 0; left: 0; cursor: nwse-resize; }
    .resize-corner-se { bottom: 0; right: 0; cursor: nwse-resize; }
    .resize-corner-ne { top: 0; right: 0; cursor: nesw-resize; }
    .resize-corner-sw { bottom: 0; left: 0; cursor: nesw-resize; }
</style>
