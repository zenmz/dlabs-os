<!-- Horizontal dock-style bar for labelled items inside one window (like desktop/DockIcon.svelte, but section switching). -->
<script>
    import { createEventDispatcher } from 'svelte';
    import X from '@lucide/svelte/icons/x';
    import { t } from '../../../lib/i18n/index.js';

    export let items = [];
    export let active = null;

    const dispatch = createEventDispatcher();
</script>

<div class="dlabsos-dock" role="tablist">
    {#each items as item (item.key)}
        <div class="dlabsos-dock-item" class:is-active={active === item.key}>
            <button
                class="dlabsos-dock-btn"
                type="button"
                role="tab"
                aria-selected={active === item.key}
                on:click={() => dispatch('select', item.key)}
            >
                {#if item.icon}<svelte:component this={item.icon} size={13} strokeWidth={2} />{/if}
                <span class="dlabsos-dock-label">{item.label}</span>
            </button>
            {#if item.removable}
                <button
                    class="dlabsos-dock-x"
                    type="button"
                    aria-label={$t('ui.dock.remove', { label: item.label })}
                    on:click={() => dispatch('remove', item.key)}
                >
                    <X size={11} strokeWidth={2.2} />
                </button>
            {/if}
        </div>
    {/each}

    <slot name="trailing" />
</div>

<style>
@layer dlabsos.components {
    .dlabsos-dock {
        display: inline-flex;
        align-items: center;
        gap: var(--dlabsos-space-1);
        padding: var(--dlabsos-space-1);
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-surface-soft);
        border: 1px solid var(--dlabsos-surface-border);
        backdrop-filter: blur(4px) saturate(180%);
        -webkit-backdrop-filter: blur(4px) saturate(180%);
        box-shadow: var(--dlabsos-shadow-md);
    }

    .dlabsos-dock-item {
        position: relative;
        display: inline-flex;
        align-items: center;
        border-radius: var(--dlabsos-radius-full);
        transition: transform 150ms ease, box-shadow 150ms ease, background 150ms ease;
    }

    .dlabsos-dock-btn {
        display: inline-flex;
        align-items: center;
        gap: 0.35rem;
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
        padding: 0.3rem 0.7rem;
        border-radius: var(--dlabsos-radius-full);
        font-size: var(--dlabsos-fs-xs);
        font-weight: var(--dlabsos-fw-semibold);
        white-space: nowrap;
    }

    /* Removable item: label shifts slightly so the x doesn't touch the text. */
    .dlabsos-dock-item:has(.dlabsos-dock-x) .dlabsos-dock-btn {
        padding-right: 0.35rem;
    }

    /* Dock-style hover lift, horizontal version: the item rises instead of sliding sideways. */
    .dlabsos-dock-item:hover {
        transform: translateY(-2px);
    }
    .dlabsos-dock-item:hover .dlabsos-dock-btn {
        color: var(--dlabsos-text);
    }

    /* Active: filled pill + shadow. */
    .dlabsos-dock-item.is-active {
        background: var(--dlabsos-panel-bg);
        box-shadow: var(--dlabsos-shadow-sm);
    }
    .dlabsos-dock-item.is-active .dlabsos-dock-btn {
        color: var(--dlabsos-blue);
    }

    .dlabsos-dock-x {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
        padding: 0.15rem;
        margin-right: 0.25rem;
        border-radius: var(--dlabsos-radius-full);
    }
    .dlabsos-dock-x:hover { color: var(--dlabsos-danger); }
}
</style>
