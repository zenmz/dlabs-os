<!--
  Skeleton — placeholder loading berdenyut. Membungkus atom .dlabsos-skeleton.
  `width`/`height` CSS (mis. '100%'/'1rem'); `radius` override. @dlabsos/ui.
-->
<script>
    export let width = '100%';
    export let height = '1rem';
    export let radius = undefined;
</script>

<span
    class="dlabsos-skeleton"
    style="width:{width}; height:{height};{radius ? ` border-radius:${radius};` : ''}"
    aria-hidden="true"
></span>

<style>
    @layer dlabsos.components {
    .dlabsos-skeleton {
        display: block;
        background: var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-sm);
        animation: dlabsos-skel 1.4s ease-in-out infinite;
    }
    @keyframes dlabsos-skel { 0%, 100% { opacity: 0.5; } 50% { opacity: 0.9; } }
    }
</style>
