<!-- Toolbar: action row (start | spacer | end slot) over the .dlabsos-toolbar atom; `divider` adds a bottom hairline; `windowBar` lifts it into the window's top zone beside the traffic lights when it is the window's leading element; `pane` makes it the bar-height top band of a detail column that drags the window. Part of @dlabsos/ui. -->
<script>
    import { onDestroy, onMount } from 'svelte';
    import { findLeadingWindow, releaseWindowFlag } from '../../../lib/windowRoot.js';

    export let divider = false;
    export let windowBar = false;
    export let pane = false;
    let klass = '';
    export { klass as class };

    let el;
    let barWindow = null;

    onMount(() => {
        if (!windowBar) return;
        barWindow = findLeadingWindow(el);
        barWindow?.classList.add('has-window-bar');
    });

    // Detected at mount only.
    onDestroy(() => releaseWindowFlag(barWindow, 'has-window-bar', '.dlabsos-toolbar.is-window-bar', el));
</script>

<div bind:this={el} class="dlabsos-toolbar {klass}" class:has-divider={divider} class:is-window-bar={barWindow !== null} class:is-pane-bar={pane} {...$$restProps}>
    <slot />
    {#if $$slots.end}
        <span class="dlabsos-toolbar-spacer"></span>
        <slot name="end" />
    {/if}
</div>
