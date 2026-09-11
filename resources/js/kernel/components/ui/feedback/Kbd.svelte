<!--
  Kbd — hint tombol keyboard (mis. ⌘K). Membungkus atom .dlabsos-kbd. Teks via
  prop `key` atau slot. @dlabsos/ui.
-->
<script>
    export let key = '';
</script>

<kbd>{#if key}{key}{:else}<slot />{/if}</kbd>
