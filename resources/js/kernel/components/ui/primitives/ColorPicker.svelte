<!--
  ColorPicker — swatch <input type=color> native + input hex tersinkron. Membungkus
  atom .dlabsos-colorpicker*. bind:value (hex, mis. '#2088c3'). @dlabsos/ui.
-->
<script>
    export let value = '#2088c3';
    export let disabled = false;

    function onHex(e) {
        let v = e.currentTarget.value.trim();
        if (!v.startsWith('#')) v = '#' + v;
        if (/^#[0-9a-fA-F]{6}$/.test(v)) value = v.toLowerCase();
    }
</script>

<div class="dlabsos-colorpicker">
    <input class="dlabsos-colorpicker-swatch" type="color" {disabled} bind:value on:input on:change />
    <input class="dlabsos-colorpicker-hex" type="text" {disabled} value={value} on:change={onHex} aria-label="Kode hex" />
</div>

<style>
    @layer dlabsos.components {
    /* ColorPicker — swatch + input hex. */
    .dlabsos-colorpicker { display: inline-flex; align-items: center; gap: var(--dlabsos-space-2); }
    .dlabsos-colorpicker-swatch {
        width: 1.9rem;
        height: 1.9rem;
        border-radius: var(--dlabsos-radius-sm);
        border: 1px solid var(--dlabsos-panel-border);
        padding: 0;
        cursor: pointer;
        background: none;
    }
    .dlabsos-colorpicker-hex { width: 6rem; }
    }
</style>
