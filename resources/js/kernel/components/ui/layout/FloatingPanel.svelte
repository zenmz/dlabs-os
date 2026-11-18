<!--
  FloatingPanel — kartu mengambang yang bisa diseret (dari header) & di-resize (pojok
  kanan-bawah). Primitive "float" untuk kebutuhan docking mengambang (DockPanel penuh
  multi-zona masih roadmap). Membungkus atom .dlabsos-floating*. Diposisikan absolute
  → letakkan dalam kontainer position:relative. bind:x/y/width/height, bind:open.
  x/y/width/height dalam px (ruang pointer). @dlabsos/ui.
-->
<script>
    import { clampToBounds } from '../../../lib/placement.js';
    import { t } from '../../../lib/i18n/index.js';

    export let title = '';
    export let open = true;
    export let x = 24;
    export let y = 24;
    export let width = 320;
    export let height = 220;

    let panelEl;

    // Panel bisa diseret sepenuhnya keluar layar dan tak ada cara mengembalikannya
    // — pegangan seretnya ikut hilang bersama panelnya. Yang dijaga adalah
    // batas LAYAR, bukan batas kontainer: kontainer bisa jauh lebih kecil dari
    // panelnya (galeri dkit merender panel 260px di dalam sel 166px), dan
    // menjepit ke kontainer di kasus itu membuat panel menempel pojok begitu
    // disentuh. Karena `x`/`y` relatif ke offsetParent, koordinatnya
    // dikonversi ke ruang viewport, dijepit, lalu dikembalikan.
    function clampToScreen(nextX, nextY) {
        const origin = panelEl?.offsetParent?.getBoundingClientRect() ?? { left: 0, top: 0 };
        const fitted = clampToBounds({
            x: origin.left + nextX,
            y: origin.top + nextY,
            width,
            height,
            bounds: { w: window.innerWidth, h: window.innerHeight },
        });
        return { x: fitted.x - origin.left, y: fitted.y - origin.top };
    }

    function startDrag(e) {
        if (e.target.closest('.dlabsos-floating-close')) return;
        e.preventDefault();
        const sx = e.clientX - x, sy = e.clientY - y;
        const move = (ev) => { ({ x, y } = clampToScreen(ev.clientX - sx, ev.clientY - sy)); };
        const up = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up); };
        window.addEventListener('pointermove', move);
        window.addEventListener('pointerup', up);
    }
    function startResize(e) {
        e.preventDefault();
        e.stopPropagation();
        const sx = e.clientX, sy = e.clientY, sw = width, sh = height;
        const move = (ev) => { width = Math.max(160, sw + (ev.clientX - sx)); height = Math.max(100, sh + (ev.clientY - sy)); };
        const up = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up); };
        window.addEventListener('pointermove', move);
        window.addEventListener('pointerup', up);
    }
</script>

{#if open}
    <div class="dlabsos-floating" bind:this={panelEl} style="left:{x}px; top:{y}px; width:{width}px; height:{height}px">
        <div class="dlabsos-floating-head" on:pointerdown={startDrag}>
            <span>{title}</span>
            <button class="dlabsos-floating-close" type="button" aria-label={$t('dialog.close')} on:click={() => (open = false)}>✕</button>
        </div>
        <div class="dlabsos-floating-body"><slot /></div>
        <div class="dlabsos-floating-resize" on:pointerdown={startResize}></div>
    </div>
{/if}

<style>
    @layer dlabsos.components {
        /* FloatingPanel — kartu mengambang draggable + resizable. */
        .dlabsos-floating {
            position: absolute;
            display: flex;
            flex-direction: column;
            background: var(--dlabsos-panel-bg);
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            box-shadow: var(--dlabsos-shadow-lg);
            overflow: hidden;
            z-index: 50;
        }
        .dlabsos-floating-head {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: var(--dlabsos-space-2);
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            background: var(--dlabsos-panel-bg-muted);
            border-bottom: 1px solid var(--dlabsos-divider);
            cursor: grab;
            font-size: var(--dlabsos-fs-sm);
            font-weight: 600;
            user-select: none;
        }
        .dlabsos-floating-head:active { cursor: grabbing; }
        .dlabsos-floating-close { border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer; padding: 0.1rem; }
        .dlabsos-floating-body { flex: 1; overflow: auto; padding: var(--dlabsos-space-3); font-size: var(--dlabsos-fs-sm); }
        .dlabsos-floating-resize {
            position: absolute;
            right: 0;
            bottom: 0;
            width: 0.9rem;
            height: 0.9rem;
            cursor: nwse-resize;
        }
    }
</style>
