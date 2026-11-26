<!-- Row: one line in <SettingsList> (icon + title/description + trailing); `iconTint` tiles the icon, `value`/`chevron` show a muted value and disclosure arrow, `interactive` makes the whole row a button (keep the trailing slot free of controls then); slots `leading`, `badges`, `description`, `meta`, `trailing`. Part of @dlabsos/ui. -->
<script>
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import { resolveIcon, tintColor } from '../../icons.js';

    export let icon = null;
    export let title = '';
    export let description = '';
    export let iconTint = null;
    export let value = '';
    export let chevron = false;
    export let interactive = false;

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<svelte:element
    this={interactive ? 'button' : 'div'}
    type={interactive ? 'button' : undefined}
    class="dlabsos-row"
    class:is-interactive={interactive}
    on:click
>
    {#if $$slots.leading}<div class="dlabsos-row-leading"><slot name="leading" /></div>{/if}
    {#if IconCmp}
        {#if iconTint}
            <div class="dlabsos-row-icon is-tile" style:--dlabsos-tile={tintColor(iconTint)}>
                <svelte:component this={IconCmp} size={17} strokeWidth={2} />
            </div>
        {:else}
            <div class="dlabsos-row-icon"><svelte:component this={IconCmp} size={18} strokeWidth={1.7} /></div>
        {/if}
    {/if}
    <div class="dlabsos-row-main">
        <div class="dlabsos-row-title"><span class="dlabsos-row-title-text">{title}</span><slot name="badges" /></div>
        {#if description || $$slots.description}<div class="dlabsos-row-desc"><slot name="description">{description}</slot></div>{/if}
        {#if $$slots.meta}<div class="dlabsos-row-meta"><slot name="meta" /></div>{/if}
    </div>
    <slot name="trailing" />
    {#if value}<span class="dlabsos-row-value">{value}</span>{/if}
    {#if chevron}<span class="dlabsos-row-chevron" aria-hidden="true"><ChevronRight size={15} strokeWidth={2} /></span>{/if}
</svelte:element>
