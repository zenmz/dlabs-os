<!--
  Divider — garis pemisah (HTML <hr> / Xcode separator). Membungkus atom
  .dlabsos-divider-line. `vertical` untuk pemisah vertikal (dalam flex row).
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
        /* Horizontal <hr> sudah bergaya dari baseline native; hanya varian vertical
           yang perlu style sendiri (native hr tak menutupi pemisah vertikal). */
        .is-vertical {
            border-left: 1px solid var(--dlabsos-divider);
            margin: 0 var(--dlabsos-space-3);
            align-self: stretch;
        }
    }
</style>
