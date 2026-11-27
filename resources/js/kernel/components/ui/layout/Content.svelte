<!-- Content: main scroll area inside <Split> (flex:1, scroll-y, padding) on the .dlabsos-content atom; `flush` drops padding and scrolling so children (e.g. <Stack fill scroll>) own them; `is-scrolled` reveals the PageHeader hairline. Part of @dlabsos/ui. -->
<script>
    let className = '';
    export { className as class };
    export let flush = false;

    let scrolled = false;

    // Shows the PageHeader hairline only once content has scrolled under the band.
    function onScroll(event) {
        scrolled = event.currentTarget.scrollTop > 0;
    }
</script>

<div class="dlabsos-content {className}" class:is-flush={flush} class:is-scrolled={scrolled && !flush} {...$$restProps} on:scroll|passive={onScroll} on:scroll><slot /></div>
