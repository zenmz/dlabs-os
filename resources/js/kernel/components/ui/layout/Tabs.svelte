<!--
  Tabs — bar tab horizontal. Membungkus atom .dlabsos-tabs/.dlabsos-tab (app.css).
  `tabs` = array string ATAU { value, label, icon?, badge? }. `bind:active` menyimpan
  value tab terpilih. `variant`: 'underline' (default) | 'pills'.
  `size`: null | 'sm'. Panel konten diurus konsumen (mis. {#if active === 'x'}). @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { resolveIcon } from '../../icons.js';

    export let tabs = [];
    export let active = undefined;
    export let variant = 'underline'; // underline | pills
    export let size = null; // null | 'sm'

    let klass = '';
    export { klass as class };

    const dispatch = createEventDispatcher();

    $: normalized = tabs.map((t) => {
        if (typeof t === 'object' && t !== null) {
            const rawIcon = t.icon;
            const iconCmp = typeof rawIcon === 'string' ? resolveIcon(rawIcon) : rawIcon;
            return {
                value: t.value,
                label: t.label ?? t.value,
                icon: iconCmp,
                badge: t.badge ?? null,
            };
        }
        return { value: t, label: String(t), icon: null, badge: null };
    });

    $: if (active === undefined && normalized.length) active = normalized[0].value;

    function select(val) {
        if (active !== val) {
            active = val;
            dispatch('change', val);
        }
    }
</script>

<div
    class="dlabsos-tabs {klass}"
    class:variant-pills={variant === 'pills'}
    class:size-sm={size === 'sm'}
    role="tablist"
>
    {#each normalized as t}
        <button
            class="dlabsos-tab"
            class:is-active={active === t.value}
            role="tab"
            aria-selected={active === t.value}
            type="button"
            on:click={() => select(t.value)}
        >
            {#if t.icon}
                <span class="dlabsos-tab-icon">
                    <svelte:component this={t.icon} size={size === 'sm' ? 13 : 15} strokeWidth={1.8} />
                </span>
            {/if}
            <span class="dlabsos-tab-label">{t.label}</span>
            {#if t.badge !== null && t.badge !== undefined && t.badge !== ''}
                <span class="dlabsos-tab-badge">{t.badge}</span>
            {/if}
        </button>
    {/each}
</div>

<style>
    @layer dlabsos.components {
        /* Tabs — bar tab horizontal */
        .dlabsos-tabs {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            border-bottom: 1px solid var(--dlabsos-divider);
        }

        .dlabsos-tab {
            display: inline-flex;
            align-items: center;
            gap: 0.35rem;
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            border: none;
            background: transparent;
            color: var(--dlabsos-text-muted);
            cursor: pointer;
            font-size: var(--dlabsos-fs-md);
            font-family: inherit;
            border-bottom: 2px solid transparent;
            margin-bottom: -1px;
            white-space: nowrap;
            transition: color 0.15s ease, background-color 0.15s ease, border-color 0.15s ease;
        }

        .dlabsos-tab:hover {
            color: var(--dlabsos-text);
        }

        .dlabsos-tab.is-active {
            color: var(--dlabsos-blue);
            border-bottom-color: var(--dlabsos-blue);
        }

        .dlabsos-tab-icon {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            flex-shrink: 0;
        }

        .dlabsos-tab-badge {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            font-size: 0.65rem;
            font-weight: 600;
            padding: 0.1rem 0.35rem;
            border-radius: var(--dlabsos-radius-full);
            background: var(--dlabsos-panel-bg-muted);
            color: var(--dlabsos-text-muted);
            border: 1px solid var(--dlabsos-panel-border);
            line-height: 1;
        }

        .dlabsos-tab.is-active .dlabsos-tab-badge {
            background: rgb(var(--dlabsos-blue-rgb) / 0.12);
            color: var(--dlabsos-blue);
            border-color: rgb(var(--dlabsos-blue-rgb) / 0.25);
        }

        /* Variant: Pills (misal navigasi toolbar / sub-header) */
        .variant-pills {
            border-bottom: none;
            gap: 0.25rem;
        }

        .variant-pills .dlabsos-tab {
            border-bottom: none;
            margin-bottom: 0;
            border-radius: var(--dlabsos-radius-md);
            border: 1px solid transparent;
        }

        .variant-pills .dlabsos-tab:hover {
            background: var(--dlabsos-hover-bg);
            color: var(--dlabsos-text);
        }

        .variant-pills .dlabsos-tab.is-active {
            background: rgb(var(--dlabsos-blue-rgb) / 0.1);
            color: var(--dlabsos-blue);
            border-color: rgb(var(--dlabsos-blue-rgb) / 0.2);
            font-weight: 600;
        }

        /* Size: sm */
        .size-sm .dlabsos-tab {
            padding: 0.25rem 0.5rem;
            font-size: var(--dlabsos-fs-sm);
        }
    }
</style>
