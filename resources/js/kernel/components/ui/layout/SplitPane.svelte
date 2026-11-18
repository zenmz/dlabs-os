<!--
  SplitPane — dua pane dengan pegangan seret untuk resize (mengangkat pola
  resizePane.js DWebEnv jadi primitive). Membungkus atom .dlabsos-splitpane*.
  Slot `start` & `end`. `vertical` mengubah orientasi. bind:size (persen pane
  pertama, 10–90). @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { createEventDispatcher } from 'svelte';

    export let vertical = false;
    export let size = 50; // persen untuk pane pertama
    export let min = 10;
    export let max = 90;

    const dispatch = createEventDispatcher();

    let container;
    let dragging = false;

    function onDown(e) {
        dragging = true;
        e.preventDefault();
        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onUp);
    }
    function onMove(e) {
        if (!dragging || !container) return;
        const rect = container.getBoundingClientRect();
        const pct = vertical
            ? ((e.clientY - rect.top) / rect.height) * 100
            : ((e.clientX - rect.left) / rect.width) * 100;
        size = Math.min(max, Math.max(min, pct));
    }
    function onUp() {
        if (!dragging) return;
        dragging = false;
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', onUp);
        // `size` di-bind dua arah; drag sering memutasi objek nested (mis. node
        // pohon terminal) yang TIDAK memicu reaktivitas pemanggil. Emit di akhir
        // drag supaya pemanggil bisa commit/persist ukuran final secara eksplisit.
        dispatch('resizeend', size);
    }
</script>

<div class="dlabsos-splitpane" class:is-vertical={vertical} bind:this={container}>
    <div class="dlabsos-splitpane-pane" style={vertical ? `height:${size}%` : `width:${size}%`}>
        <slot name="start"><div style="padding:0.75rem; color:var(--dlabsos-text-muted); font-size:0.75rem">{$tr('ui.split.start')}</div></slot>
    </div>
    <div
        class="dlabsos-splitpane-divider"
        role="separator"
        aria-orientation={vertical ? 'horizontal' : 'vertical'}
        on:pointerdown={onDown}
    ></div>
    <div class="dlabsos-splitpane-pane" style={vertical ? `height:${100 - size}%` : `width:${100 - size}%`}>
        <slot name="end"><div style="padding:0.75rem; color:var(--dlabsos-text-muted); font-size:0.75rem">{$tr('ui.split.end')}</div></slot>
    </div>
</div>

<style>
    @layer dlabsos.components {
        /* SplitPane — dua pane + pegangan seret. */
        .dlabsos-splitpane { display: flex; width: 100%; height: 100%; }
        .dlabsos-splitpane.is-vertical { flex-direction: column; }
        .dlabsos-splitpane-pane { overflow: auto; min-width: 0; min-height: 0; }
        .dlabsos-splitpane-divider {
            flex-shrink: 0;
            position: relative;
            background: var(--dlabsos-divider);
            transition: background 0.1s;
        }
        /* Hit-area drag lebih lebar dari garis 1px biar gampang di-seret. */
        .dlabsos-splitpane-divider::after { content: ''; position: absolute; inset: -3px; }
        .dlabsos-splitpane:not(.is-vertical) > .dlabsos-splitpane-divider { width: 1px; cursor: col-resize; }
        .dlabsos-splitpane.is-vertical > .dlabsos-splitpane-divider { height: 1px; cursor: row-resize; }
        .dlabsos-splitpane-divider:hover { background: var(--dlabsos-blue); }
    }
</style>
