<!--
  SegmentedControl — pemilih bergaya iOS/macOS/Xcode (satu dari beberapa opsi).
  Membungkus atom .dlabsos-segmented/.dlabsos-segment. options = string[] atau
  {value,label,icon?,iconOnly?}[] — `icon` string key atau komponen Lucide;
  `iconOnly` menyembunyikan teks dan memakai `label` sebagai aria-label. bind:value ATAU dengarkan event `change` (detail=value) yang
  hanya dipancarkan saat user memilih (bukan saat mount) — hindari pola
  bind+reaktif yang ikut jalan saat inisialisasi. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { resolveIcon } from '../../icons.js';

    export let options = [];
    export let value = undefined;

    const dispatch = createEventDispatcher();

    $: normalized = options.map((o) =>
        typeof o === 'object' && o !== null
            ? { value: o.value, label: o.label ?? o.value, icon: typeof o.icon === 'string' ? resolveIcon(o.icon) : o.icon ?? null, iconOnly: !!o.iconOnly }
            : { value: o, label: String(o), icon: null, iconOnly: false }
    );
    $: if (value === undefined && normalized.length) value = normalized[0].value;

    function select(v) {
        if (v === value) return;
        value = v;
        dispatch('change', v);
    }
</script>

<div class="dlabsos-segmented" role="radiogroup" {...$$restProps}>
    {#each normalized as o}
        <button
            class="dlabsos-segment"
            class:is-active={value === o.value}
            class:icon-only={o.iconOnly && o.icon}
            role="radio"
            aria-checked={value === o.value}
            type="button"
            aria-label={o.iconOnly && o.icon ? o.label : undefined}
            title={o.iconOnly && o.icon ? o.label : undefined}
            on:click={() => select(o.value)}
        >
            {#if o.icon}<svelte:component this={o.icon} size={14} strokeWidth={1.8} />{/if}
            {#if !(o.iconOnly && o.icon)}{o.label}{/if}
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
        display: inline-flex;
        align-items: center;
        gap: var(--dlabsos-space-1);
    }
    .dlabsos-segment.icon-only {
        padding: var(--dlabsos-space-1) var(--dlabsos-space-2);
    }
    .dlabsos-segment.is-active {
        background: var(--dlabsos-panel-bg);
        color: var(--dlabsos-text);
        box-shadow: var(--dlabsos-shadow-sm);
    }
    }
</style>
