<!--
  Row — satu baris di dalam <SettingsList>: ikon + (judul + deskripsi) + aksi.
  Slot `badges` = di samping judul (mis. tag "backend"); slot `trailing` = aksi
  kanan (mis. tombol uninstall / chevron / hitungan). `icon` boleh komponen
  Lucide atau string key. Bagian dari @dlabsos/ui.
-->
<script>
    import { resolveIcon } from '../../icons.js';

    export let icon = null;
    export let title = '';
    export let description = '';

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

<div class="dlabsos-row">
    {#if IconCmp}
        <div class="dlabsos-row-icon"><svelte:component this={IconCmp} size={18} strokeWidth={1.7} /></div>
    {/if}
    <div class="dlabsos-row-main">
        <div class="dlabsos-row-title"><span class="dlabsos-row-title-text">{title}</span><slot name="badges" /></div>
        {#if description}<div class="dlabsos-row-desc">{description}</div>{/if}
    </div>
    <slot name="trailing" />
</div>
