<!--
  Spinner — indikator loading berputar. Membungkus animasi .dlabsos-spin (app.css)
  di sekitar ikon Lucide loader-circle. `size` = px. @dlabsos/ui.
-->
<script>
    import LoaderCircle from '@lucide/svelte/icons/loader-circle';

    export let size = 14;
</script>

<span class="dlabsos-spin" role="status" aria-label="Memuat">
    <LoaderCircle {size} strokeWidth={2} />
</span>
