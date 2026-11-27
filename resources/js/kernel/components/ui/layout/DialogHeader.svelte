<!-- DialogHeader: standard pinned header for Modal / ctx.ui.dialog (title, optional subtitle, leading/actions slots, and dismissible close button). Part of @dlabsos/ui. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import { t } from '@dlabsos/i18n';
    import Button from '../primitives/Button.svelte';

    export let title = '';
    export let subtitle = '';
    export let dismissible = false;
    export let level = 2; // 1..6

    let klass = '';
    export { klass as class };

    const dispatch = createEventDispatcher();
    $: headingTag = `h${Math.min(6, Math.max(1, Number(level) || 2))}`;
</script>

<header class="dlabsos-modal-header {klass}" {...$$restProps}>
    {#if $$slots.leading}
        <div class="dlabsos-modal-header-leading">
            <slot name="leading" />
        </div>
    {/if}

    <div class="dlabsos-modal-header-text">
        {#if title}
            <svelte:element this={headingTag} class="dlabsos-modal-title">{title}</svelte:element>
        {:else}
            <slot />
        {/if}
        {#if subtitle}
            <p class="dlabsos-modal-subtitle">{subtitle}</p>
        {/if}
    </div>

    {#if $$slots.actions || dismissible}
        <div class="dlabsos-modal-header-actions">
            <slot name="actions" />
            {#if dismissible}
                <Button
                    type="button"
                    variant="ghost"
                    icon="x"
                    iconOnly
                    round
                    aria-label={$t('dialog.close')}
                    on:click={() => dispatch('close')}
                />
            {/if}
        </div>
    {/if}
</header>

<style>
    @layer dlabsos.components {
        .dlabsos-modal-header {
            flex-shrink: 0;
            display: flex;
            align-items: flex-start;
            justify-content: space-between;
            gap: var(--dlabsos-space-3);
            margin-bottom: var(--dlabsos-space-4);
        }

        .dlabsos-modal-header-leading {
            flex-shrink: 0;
            display: flex;
            align-items: center;
        }

        .dlabsos-modal-header-text {
            min-width: 0;
            flex: 1 1 auto;
        }

        .dlabsos-modal-title {
            font-size: var(--dlabsos-fs-lg);
            font-weight: var(--dlabsos-fw-bold);
            line-height: 1.3;
            color: var(--dlabsos-text);
            margin: 0;
        }

        .dlabsos-modal-subtitle {
            margin: var(--dlabsos-space-1) 0 0;
            font-size: var(--dlabsos-fs-sm);
            line-height: 1.4;
            color: var(--dlabsos-text-muted);
        }

        .dlabsos-modal-header-actions {
            flex-shrink: 0;
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
        }
    }
</style>
