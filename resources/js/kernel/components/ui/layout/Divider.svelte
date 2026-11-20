<!--
  Divider — separator line (<hr> / Xcode separator) wrapping .dlabsos-divider-line; `vertical` for flex rows.
  @dlabsos/ui.
-->
<script>
    export let vertical = false;
</script>

{#if vertical}
    <span class="is-vertical" role="separator" aria-orientation="vertical"></span>
{:else}
    <hr />
{/if}

<style>
    @layer dlabsos.components {
        /* Horizontal <hr> is styled by the native baseline; only the vertical variant needs its own style. */
        .is-vertical {
            border-left: 1px solid var(--dlabsos-divider);
            margin: 0 var(--dlabsos-space-3);
            align-self: stretch;
        }
    }
</style>
