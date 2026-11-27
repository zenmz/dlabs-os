<!-- Content: main scroll area inside <Split> (flex:1, scroll-y, padding) on the .dlabsos-content atom; `flush` drops padding and scrolling so children (e.g. <Stack fill scroll>) own them; `is-scrolled` reveals the PageHeader hairline. Part of @dlabsos/ui. -->
<script>
    let className = '';
    export { className as class };
    export let flush = false;
    export let pad = undefined;
    export let direction = undefined; // undefined | 'column' | 'row'
    export let gap = undefined;

    let scrolled = false;

    $: padCss = pad === 0 ? '0px' : typeof pad === 'number' ? `var(--dlabsos-space-${pad})` : pad;
    $: gapCss = gap === 0 ? '0px' : typeof gap === 'number' ? `var(--dlabsos-space-${gap})` : gap;
    $: flexDir = direction ?? (gapCss !== undefined ? 'column' : undefined);
    $: contentStyle = [
        padCss !== undefined ? `--dlabsos-content-pad:${padCss}` : '',
        flexDir ? `display:flex; flex-direction:${flexDir}` : '',
        gapCss !== undefined ? `gap:${gapCss}` : '',
    ].filter(Boolean).join('; ') || null;

    // Shows the PageHeader hairline only once content has scrolled under the band.
    function onScroll(event) {
        scrolled = event.currentTarget.scrollTop > 0;
    }
</script>

<div class="dlabsos-content {className}" class:is-flush={flush} class:is-scrolled={scrolled && !flush} style={contentStyle} {...$$restProps} on:scroll|passive={onScroll} on:scroll><slot /></div>
