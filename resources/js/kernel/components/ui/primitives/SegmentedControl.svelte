<!--
  SegmentedControl — pemilih bergaya iOS/macOS/Xcode (satu dari beberapa opsi).
  Membungkus atom .dlabsos-segmented/.dlabsos-segment. options = string[] atau
  {value,label}[]. bind:value ATAU dengarkan event `change` (detail=value) yang
  hanya dipancarkan saat user memilih (bukan saat mount) — hindari pola
  bind+reaktif yang ikut jalan saat inisialisasi. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';

    export let options = [];
    export let value = undefined;

    const dispatch = createEventDispatcher();

    $: normalized = options.map((o) =>
        typeof o === 'object' && o !== null ? { value: o.value, label: o.label ?? o.value } : { value: o, label: String(o) }
    );
    $: if (value === undefined && normalized.length) value = normalized[0].value;

    function select(v) {
        if (v === value) return;
        value = v;
        dispatch('change', v);
    }
</script>

<div class="dlabsos-segmented" role="radiogroup">
    {#each normalized as o}
        <button
            class="dlabsos-segment"
            class:is-active={value === o.value}
            role="radio"
            aria-checked={value === o.value}
            type="button"
            on:click={() => select(o.value)}
        >
            {o.label}
        </button>
    {/each}
</div>

<style>
    @layer dlabsos.components {
    /* SegmentedControl — pemilih bergaya iOS/macOS/Xcode (radio visual). */
    .dlabsos-segmented {
        display: inline-flex;
        padding: 0.15rem;
        gap: 0.15rem;
        background: var(--dlabsos-panel-bg-muted);
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
    }
    .dlabsos-segment {
        padding: var(--dlabsos-space-1) var(--dlabsos-space-3);
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        border-radius: calc(var(--dlabsos-radius-md) - 0.15rem);
        cursor: pointer;
        font-size: var(--dlabsos-fs-sm);
        font-weight: 500;
    }
    .dlabsos-segment.is-active {
        background: var(--dlabsos-panel-bg);
        color: var(--dlabsos-text);
        box-shadow: var(--dlabsos-shadow-sm);
    }
    }
</style>
