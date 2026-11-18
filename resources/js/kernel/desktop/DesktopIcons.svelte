<!--
  Layer pintasan app di area desktop: render ubin, seleksi (klik, modifier,
  rubber band), dan seret banyak sekaligus dengan snap ke grid.

  Dirender DI DALAM .desktop-backdrop supaya ikut translateY saat pindah Space —
  di luar itu, ikon akan menggantung di atas app full-screen. Ia duduk di bawah
  .desktop-widget-grid (z-index 1) supaya widget menang saat berhimpit.

  Perhitungan grid yang bisa gagal senyap (sel bebas terdekat, rubber band,
  Rapikan) ada di ../lib/desktopIcons.js dan bertes — di sini tinggal jembatan
  DOM-nya.
-->
<script>
    import { ContextMenu } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import DesktopIcon from './DesktopIcon.svelte';
    import { cellToRect, cellsInRect, gridMetrics, moveSelection, pointToCell } from '../lib/desktopIcons.js';
    import {
        desktopIcons,
        removeIcon,
        saveDesktopIcons,
        selectedIcons,
        clampIconsToGrid,
    } from './desktopIconStore.js';

    export let apps = [];
    export let onLaunch = () => {};
    export let inDock = new Set();
    export let onToggleDock = () => {};
    export let taskbarHeight = 0;
    // Lebar yang disisakan untuk rail dock di tepi kiri. Diukur dari rail
    // sungguhan oleh Desktop.svelte, bukan konstanta — rail melebar jadi dua
    // kolom saat penuh, dan ikon yang memakai angka tetap akan tertimbun.
    export let railWidth = 0;

    let layerEl;
    let viewportW = typeof window !== 'undefined' ? window.innerWidth : 1600;
    let viewportH = typeof window !== 'undefined' ? window.innerHeight : 900;

    $: metrics = gridMetrics({ width: viewportW, height: viewportH, top: taskbarHeight, left: railWidth });
    $: bySlug = new Map(apps.map((a) => [a.slug, a]));
    // Pintasan yang app-nya sudah tak ada (plugin di-uninstall di tab lain)
    // dilewati di sini juga, bukan cuma dipangkas server saat uninstall.
    $: tiles = $desktopIcons.filter((item) => bySlug.has(item.slug));

    // Jepit ulang saat ruang menyusut supaya ikon tak terdampar di luar layar.
    $: if (metrics.cols && tiles.length) clampIconsToGrid(metrics);

    const DRAG_THRESHOLD = 5;

    let dragStart = null;
    let dragDelta = { col: 0, row: 0 };
    let dragging = false;

    let band = null;

    // Offset preview selagi seret: ubin digeser secara visual dulu, posisi final
    // baru dihitung & disimpan saat pointerup. Tanpa ini tiap pointermove akan
    // menembakkan PUT.
    function previewCell(item) {
        if (!dragging || !$selectedIcons.has(item.slug)) return item;

        return { col: item.col + dragDelta.col, row: item.row + dragDelta.row };
    }

    function selectOnly(slug) {
        selectedIcons.set(new Set([slug]));
    }

    function toggle(slug) {
        selectedIcons.update((set) => {
            const next = new Set(set);
            next.has(slug) ? next.delete(slug) : next.add(slug);
            return next;
        });
    }

    function onIconPointerDown(event, item) {
        if (event.button !== 0) return;

        const additive = event.metaKey || event.ctrlKey || event.shiftKey;
        if (additive) {
            toggle(item.slug);
        } else if (!$selectedIcons.has(item.slug)) {
            // Menyeret ubin yang belum terpilih memindah ubin ITU saja — kalau
            // seleksi lama dibiarkan, seretan tak sengaja akan memindahkan ikon
            // yang tak terlihat sedang terpilih.
            selectOnly(item.slug);
        }

        dragStart = { x: event.clientX, y: event.clientY, col: item.col, row: item.row };
        dragDelta = { col: 0, row: 0 };
        dragging = false;

        window.addEventListener('pointermove', onDragMove);
        window.addEventListener('pointerup', onDragEnd, { once: true });
    }

    function onDragMove(event) {
        if (!dragStart) return;

        if (!dragging) {
            const moved = Math.hypot(event.clientX - dragStart.x, event.clientY - dragStart.y);
            if (moved < DRAG_THRESHOLD) return;
            dragging = true;
        }

        // Delta dihitung dari sel di bawah pointer SEKARANG relatif sel awal
        // ubin yang dipegang — bukan akumulasi gerakan — supaya tak melenceng
        // pelan-pelan saat pointer keluar-masuk grid.
        const cell = pointToCell({ x: event.clientX, y: event.clientY }, metrics);
        dragDelta = { col: cell.col - dragStart.col, row: cell.row - dragStart.row };
    }

    function onDragEnd() {
        window.removeEventListener('pointermove', onDragMove);

        if (dragging && (dragDelta.col || dragDelta.row)) {
            saveDesktopIcons(moveSelection($desktopIcons, [...$selectedIcons], dragDelta, metrics));
        }

        dragStart = null;
        dragDelta = { col: 0, row: 0 };
        dragging = false;
    }

    // Rubber band hanya dimulai kalau pointer mendarat di layer itu sendiri
    // (area kosong), bukan di atas ubin.
    function onLayerPointerDown(event) {
        if (event.button !== 0 || event.target !== layerEl) return;

        if (!(event.metaKey || event.ctrlKey || event.shiftKey)) selectedIcons.set(new Set());

        band = { x1: event.clientX, y1: event.clientY, x2: event.clientX, y2: event.clientY };
        window.addEventListener('pointermove', onBandMove);
        window.addEventListener('pointerup', onBandEnd, { once: true });
    }

    function onBandMove(event) {
        if (!band) return;
        band = { ...band, x2: event.clientX, y2: event.clientY };
        selectedIcons.set(new Set(cellsInRect(tiles, band, metrics)));
    }

    function onBandEnd() {
        window.removeEventListener('pointermove', onBandMove);
        band = null;
    }

    // Escape dengan ikon terpilih = batalkan seleksi. Fase BUBBLE di window, dan
    // tanpa stopPropagation: overlay seperti Launchpad menghentikan Escape-nya
    // sendiri sebelum sampai ke sini, jadi listener fase-capture akan menelan
    // Escape milik mereka dan panelnya tak bisa ditutup.
    function onKeydown(event) {
        if (event.key !== 'Escape' || $selectedIcons.size === 0) return;
        selectedIcons.set(new Set());
    }

    function menuItems(item) {
        const app = bySlug.get(item.slug);

        return [
            { label: app.name, header: true },
            { label: $t('launchpad.menu.open'), onSelect: () => onLaunch(app) },
            { separator: true },
            {
                label: inDock.has(item.slug) ? $t('launchpad.menu.unpinDock') : $t('launchpad.menu.pinDock'),
                onSelect: () => onToggleDock(app),
            },
            { label: $t('desktopIcons.remove'), danger: true, onSelect: () => removeIcon(item.slug) },
        ];
    }

    $: bandRect = band
        ? {
              left: Math.min(band.x1, band.x2),
              top: Math.min(band.y1, band.y2),
              width: Math.abs(band.x2 - band.x1),
              height: Math.abs(band.y2 - band.y1),
          }
        : null;
</script>

<svelte:window bind:innerWidth={viewportW} bind:innerHeight={viewportH} on:keydown={onKeydown} />

<div
    class="desktop-icons-layer"
    bind:this={layerEl}
    role="presentation"
    on:pointerdown={onLayerPointerDown}
>
    {#each tiles as item (item.slug)}
        <ContextMenu items={menuItems(item)} triggerClass="desktop-icon-trigger">
            <DesktopIcon
                app={bySlug.get(item.slug)}
                rect={cellToRect(previewCell(item), metrics)}
                selected={$selectedIcons.has(item.slug)}
                onPointerDown={(event) => onIconPointerDown(event, item)}
                onOpen={() => onLaunch(bySlug.get(item.slug))}
            />
        </ContextMenu>
    {/each}

    {#if bandRect}
        <div
            class="desktop-icons-band"
            style:left="{bandRect.left}px"
            style:top="{bandRect.top}px"
            style:width="{bandRect.width}px"
            style:height="{bandRect.height}px"
        ></div>
    {/if}
</div>

<style>
    /* Di bawah .desktop-widget-grid (z-index 1). Layer-nya sendiri menangkap
       pointer supaya rubber band di wallpaper kosong bisa dimulai; ia tidak
       menghalangi widget/window yang duduk di z-index lebih tinggi, dan tidak
       menghentikan bubbling sehingga klik-kanan wallpaper tetap sampai ke
       handler .desktop. */
    .desktop-icons-layer {
        position: absolute;
        inset: 0;
        z-index: 0;
    }

    /* Pembungkus ContextMenu dibuat lenyap dari layout: kalau tidak, tiap ubin
       menyisakan div setinggi nol yang ikut jadi target pointer, dan pengecekan
       "pointer mendarat di area kosong" (event.target === layerEl) meleset. */
    .desktop-icons-layer :global(.desktop-icon-trigger) {
        display: contents;
    }

    .desktop-icons-band {
        position: absolute;
        border: 1px solid rgb(var(--dlabsos-blue-rgb) / 0.7);
        background: rgb(var(--dlabsos-blue-rgb) / 0.15);
        border-radius: var(--dlabsos-radius-sm);
        pointer-events: none;
    }
</style>
