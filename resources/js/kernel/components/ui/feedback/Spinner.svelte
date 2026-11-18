<!--
  Spinner — indikator loading berputar. Membungkus animasi .dlabsos-spin (app.css)
  di sekitar ikon Lucide loader-circle. `size` = px. @dlabsos/ui.
-->
<script>
    import LoaderCircle from '@lucide/svelte/icons/loader-circle';
    import { t } from '../../../lib/i18n/index.js';

    export let size = 14;
</script>

<span class="dlabsos-spin" role="status" aria-label={$t('ui.spinner.loading')}>
    <LoaderCircle {size} strokeWidth={2} />
</span>
