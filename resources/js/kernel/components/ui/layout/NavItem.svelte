<!-- NavItem: navigation button inside <Sidebar>; `icon` (Lucide component or icons.js key) renders in a `tint`-colored tile unless `tile={false}`; `active` = solid sidebar selection, `current` = tinted secondary selection while the solid highlight is held elsewhere; `pressed` = toggle state for filter items; `trailing` slot for badges. Part of @dlabsos/ui. -->
<script>
    import { resolveIcon, tintColor } from '../../icons.js';

    export let icon = null;
    export let label = '';
    export let active = false;
    export let current = false;
    export let pressed = undefined;
    export let tint = 'blue';
    export let tile = true;

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

<button class="dlabsos-nav-item" class:is-active={active} class:is-current={current && !active} type="button" aria-current={active ? 'page' : current ? 'true' : undefined} aria-pressed={pressed === undefined ? undefined : !!pressed} on:click>
    {#if IconCmp}
        {#if tile}
            <span class="dlabsos-nav-item-tile" style:--dlabsos-tile={tintColor(tint)}>
                <svelte:component this={IconCmp} size={13} strokeWidth={2} />
            </span>
        {:else}
            <svelte:component this={IconCmp} size={15} strokeWidth={1.8} />
        {/if}
    {/if}
    <span class="dlabsos-nav-item-label">{label}</span>
    <slot name="trailing" />
</button>
