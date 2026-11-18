<!--
  Thumbnail — pratinjau gambar ringan untuk grid/lampiran: lazy-load + decode async,
  rasio tetap (tak ada lompatan layout), fallback ikon saat src kosong/gagal.
  `src` gambar kecil (thumb, bukan berkas asli); `icon` key icons.js/komponen Lucide
  untuk fallback; `ratio` CSS aspect-ratio; `fit` cover|contain; `label` teks di
  bawah ikon fallback. Slot `overlay` untuk badge/durasi di atas gambar.
  `clickable`/`selected` seperti Card. Event `error` saat gambar gagal dimuat. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import Icon from '../primitives/Icon.svelte';

    export let src = '';
    export let alt = '';
    export let icon = 'file';
    export let label = '';
    export let ratio = '1 / 1';
    export let fit = 'cover';
    export let clickable = false;
    export let selected = false;
    export let style = '';
    let klass = '';
    export { klass as class };

    const dispatch = createEventDispatcher();

    let failed = false;
    let loaded = false;
    $: src, (failed = false), (loaded = false);

    function activate(e) {
        if (clickable) dispatch('click', e);
    }

    function onKeydown(e) {
        if (clickable && (e.key === 'Enter' || e.key === ' ')) {
            e.preventDefault();
            dispatch('click', e);
        }
    }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
    class="dlabsos-thumb {klass}"
    class:is-clickable={clickable}
    class:is-selected={selected}
    class:is-loaded={loaded}
    style="aspect-ratio:{ratio};{style ? ` ${style}` : ''}"
    role={clickable ? 'button' : undefined}
    tabindex={clickable ? 0 : undefined}
    aria-label={clickable ? alt || label || undefined : undefined}
    aria-pressed={clickable && selected ? true : undefined}
    on:click={activate}
    on:keydown={onKeydown}
    {...$$restProps}
>
    {#if src && !failed}
        <img
            {src}
            {alt}
            loading="lazy"
            decoding="async"
            draggable="false"
            style="object-fit:{fit}"
            on:load={() => (loaded = true)}
            on:error={() => { failed = true; dispatch('error'); }}
        />
    {:else}
        <span class="dlabsos-thumb-fallback">
            <Icon name={icon} size={28} />
            {#if label}<span class="dlabsos-thumb-label">{label}</span>{/if}
        </span>
    {/if}
    {#if $$slots.overlay}
        <span class="dlabsos-thumb-overlay"><slot name="overlay" /></span>
    {/if}
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-thumb {
        position: relative;
        display: block;
        width: 100%;
        overflow: hidden;
        border-radius: var(--dlabsos-radius-md);
        border: 1px solid var(--dlabsos-panel-border);
        background: var(--dlabsos-panel-bg-muted);
        transition: border-color 0.15s ease, box-shadow 0.15s ease;
    }
    .dlabsos-thumb img {
        width: 100%;
        height: 100%;
        display: block;
        opacity: 0;
        transition: opacity 0.2s ease;
    }
    .dlabsos-thumb.is-loaded img { opacity: 1; }
    .dlabsos-thumb.is-clickable { cursor: pointer; user-select: none; }
    .dlabsos-thumb.is-clickable:hover { border-color: var(--dlabsos-panel-border-strong); }
    .dlabsos-thumb.is-clickable:focus-visible { outline: 2px solid var(--dlabsos-blue); outline-offset: 2px; }
    .dlabsos-thumb.is-selected {
        border-color: var(--dlabsos-blue);
        box-shadow: 0 0 0 1px var(--dlabsos-blue);
    }
    .dlabsos-thumb-fallback {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: var(--dlabsos-space-1);
        padding: var(--dlabsos-space-2);
        color: var(--dlabsos-text-dim);
    }
    .dlabsos-thumb-label {
        max-width: 100%;
        font-size: var(--dlabsos-fs-xs);
        color: var(--dlabsos-text-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .dlabsos-thumb-overlay {
        position: absolute;
        inset: auto var(--dlabsos-space-1) var(--dlabsos-space-1) var(--dlabsos-space-1);
        display: flex;
        justify-content: flex-end;
        gap: var(--dlabsos-space-1);
        pointer-events: none;
    }
    }
</style>
