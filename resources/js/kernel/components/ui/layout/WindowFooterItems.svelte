<!--
  WindowFooterItems — one side (left/right) of the window footer. INTERNAL to WindowChrome, not exported from ui/index.js: plugins fill the footer via `ctx.window.setStatus()`.
  Split out only so item markup isn't written twice ({#snippet} can't sit beside <slot />, which WindowChrome needs).
  Item = plain data from windowChromeStore: { text, tone?, icon?, title?, onClick?, spinner? }.
-->
<script>
    import { ICONS } from '../../icons.js';
    import Spinner from '../feedback/Spinner.svelte';

    export let items = [];

    // Icons are referenced by NAME via the kernel registry; deliberately not resolveIcon(), which falls back to a generic window icon — a wrong name should draw nothing.
    const iconOf = (key) => (key ? ICONS[key] ?? null : null);
</script>

{#each items as item}
    {@const Icon = iconOf(item.icon)}
    {#if item.onClick}
        <button class="dlabsos-window-footer-item is-action" data-tone={item.tone ?? null} title={item.title ?? null} on:click={item.onClick}>
            {#if item.spinner}<Spinner size={11} />{:else if Icon}<svelte:component this={Icon} size={12} strokeWidth={1.8} />{/if}
            {item.text ?? ''}
        </button>
    {:else}
        <span class="dlabsos-window-footer-item" data-tone={item.tone ?? null} title={item.title ?? null}>
            {#if item.spinner}<Spinner size={11} />{:else if Icon}<svelte:component this={Icon} size={12} strokeWidth={1.8} />{/if}
            {item.text ?? ''}
        </span>
    {/if}
{/each}

<style>
    .dlabsos-window-footer-item {
        display: inline-flex;
        align-items: center;
        gap: 0.3rem;
        padding: 0;
        border: none;
        background: transparent;
        /* `color: inherit`: the footer's `state` color (done/failed) must reach items without their own tone. */
        color: inherit;
        font: inherit;
        white-space: nowrap;
    }

    .dlabsos-window-footer-item.is-action {
        padding: 0.1rem 0.35rem;
        /* Negative margin offsets the padding so clickable items don't look taller than plain text neighbours. */
        margin: -0.1rem -0.35rem;
        border-radius: var(--dlabsos-radius-sm);
        cursor: pointer;
    }

    .dlabsos-window-footer-item.is-action:hover {
        background: var(--dlabsos-surface-hover);
    }

    .dlabsos-window-footer-item[data-tone='dim'] { color: var(--dlabsos-text-dim); }
    .dlabsos-window-footer-item[data-tone='muted'] { color: var(--dlabsos-text-muted); }
    .dlabsos-window-footer-item[data-tone='warn'] { color: var(--dlabsos-warn); }
    .dlabsos-window-footer-item[data-tone='danger'] { color: var(--dlabsos-danger); }
    .dlabsos-window-footer-item[data-tone='success'] { color: var(--dlabsos-green); }
</style>
