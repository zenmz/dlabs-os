<!--
  ColorPicker — swatch <input type=color> native + input hex tersinkron. Membungkus
  atom .dlabsos-colorpicker*. bind:value (hex, mis. '#2088c3'). @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    export let value = '#2088c3';
    export let disabled = false;
    export let size = 'md'; // 'sm' | 'md' | 'lg'

    function onHex(e) {
        let v = e.currentTarget.value.trim();
        if (!v.startsWith('#')) v = '#' + v;
        if (/^#[0-9a-fA-F]{6}$/.test(v)) value = v.toLowerCase();
    }
</script>

<div class="dlabsos-colorpicker" class:sm={size === 'sm'} class:lg={size === 'lg'}>
    <input class="dlabsos-colorpicker-swatch" type="color" {disabled} bind:value on:input on:change />
    <input class="dlabsos-colorpicker-hex" type="text" {disabled} value={value} on:change={onHex} aria-label={$tr('ui.colorPicker.hex')} />
</div>

<style>
    @layer dlabsos.components {
    /* ColorPicker — swatch + input hex. */
    .dlabsos-colorpicker { display: inline-flex; align-items: center; gap: var(--dlabsos-space-2); }
    .dlabsos-colorpicker-swatch {
        box-sizing: border-box;
        width: var(--dlabsos-control-h-md);
        height: var(--dlabsos-control-h-md);
        border-radius: var(--dlabsos-radius-md);
        border: 1px solid var(--dlabsos-panel-border);
        padding: 0;
        cursor: pointer;
        background: none;
    }
    .dlabsos-colorpicker-hex { width: 6rem; }
    .dlabsos-colorpicker.sm .dlabsos-colorpicker-swatch {
        width: var(--dlabsos-control-h-sm);
        height: var(--dlabsos-control-h-sm);
    }
    .dlabsos-colorpicker.sm .dlabsos-colorpicker-hex {
        height: var(--dlabsos-control-h-sm);
        padding: 0 var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-sm);
    }
    .dlabsos-colorpicker.lg .dlabsos-colorpicker-swatch {
        width: var(--dlabsos-control-h-lg);
        height: var(--dlabsos-control-h-lg);
    }
    .dlabsos-colorpicker.lg .dlabsos-colorpicker-hex {
        height: var(--dlabsos-control-h-lg);
        padding: 0 var(--dlabsos-space-4);
        font-size: var(--dlabsos-fs-lg);
    }
    }
</style>
