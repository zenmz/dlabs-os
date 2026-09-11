<!--
  Satu ubin pintasan di area desktop. Murni presentasi + penerus event: seluruh
  keputusan seleksi/drag ada di DesktopIcons.svelte, karena keduanya butuh tahu
  tentang ubin LAIN.
-->
<script>
    import { resolveIcon } from '../components/icons.js';

    export let app;
    export let rect;
    export let selected = false;
    export let onPointerDown = null;
    export let onOpen = () => {};

    $: IconComponent = resolveIcon(app.icon ?? 'app-window');
</script>

<!-- Dobel-klik (bukan klik tunggal) membuka app: klik tunggal sudah dipakai
     untuk memilih, persis Finder. -->
<div
    class="desktop-icon"
    class:is-selected={selected}
    data-icon-slug={app.slug}
    style:left="{rect.left}px"
    style:top="{rect.top}px"
    style:width="{rect.width}px"
    style:height="{rect.height}px"
    role="button"
    tabindex="0"
    on:pointerdown={onPointerDown}
    on:dblclick={onOpen}
    on:keydown={(e) => { if (e.key === 'Enter') onOpen(); }}
>
    <span class="desktop-icon-glyph">
        <svelte:component this={IconComponent} size={26} strokeWidth={1.75} />
    </span>
    <span class="desktop-icon-label">{app.name}</span>
</div>

<style>
    .desktop-icon {
        position: absolute;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: flex-start;
        gap: 0.3rem;
        padding: 0.35rem 0.2rem;
        box-sizing: border-box;
        border-radius: var(--dlabsos-radius-lg);
        cursor: default;
        user-select: none;
        pointer-events: auto;
    }

    .desktop-icon.is-selected {
        background: rgb(var(--dlabsos-blue-rgb) / 0.22);
        box-shadow: inset 0 0 0 1px rgb(var(--dlabsos-blue-rgb) / 0.45);
    }

    .desktop-icon-glyph {
        display: flex;
        align-items: center;
        justify-content: center;
        width: 3rem;
        height: 3rem;
        border-radius: var(--dlabsos-radius-lg);
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface-soft);
        -webkit-backdrop-filter: blur(4px) saturate(180%);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: 0 8px 20px -8px rgb(30 41 59 / 0.35);
        color: var(--dlabsos-text);
        flex-shrink: 0;
    }

    /* Label wallpaper bisa mendarat di atas foto terang ATAU gelap, jadi
       keterbacaannya tak boleh bergantung token teks tema saja — pil gelap
       tipis di belakangnya yang menjamin kontras di kedua tema. */
    .desktop-icon-label {
        max-width: 100%;
        padding: 0.05rem 0.35rem;
        border-radius: var(--dlabsos-radius-sm);
        background: rgb(15 23 42 / 0.55);
        color: #fff;
        font-size: 0.68rem;
        line-height: 1.25;
        text-align: center;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .desktop-icon.is-selected .desktop-icon-label {
        background: rgb(var(--dlabsos-blue-rgb) / 0.85);
    }
</style>
