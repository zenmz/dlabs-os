<!--
  ToastHost — presenter toast global milik core (dirender sekali oleh Desktop.svelte).
  Tipis: cuma mengikat primitive Toaster (@dlabsos/ui) ke tema aktif. Konfigurasi
  tampilan + override token ada di komponen Toaster. Plugin/widget memicu lewat
  ctx.ui.toast() (lihat toastStore.js).
-->
<script>
    import { Toaster } from '@dlabsos/ui';
    import { resolvedTheme } from './themeStore.js';
</script>

<Toaster theme={$resolvedTheme} />
