<!--
  Body sederhana untuk demo Dialog/Confirm di galeri. Dirender oleh DialogHost core
  lewat ctx.ui.dialog({ component: DemoDialogBody }). `close` disuntik core.
-->
<script>
    import { Button } from '@dlabsos/ui';

    export let text = '';
    export let close = () => {};
</script>

<p class="dk-demo-text">{text}</p>
<div class="dlabsos-modal-actions">
    <Button variant="primary" on:click={() => close()}>Tutup</Button>
</div>

<style>
    .dk-demo-text {
        margin: 0 0 0.8rem;
        font-size: var(--dlabsos-fs-md);
        color: var(--dlabsos-text);
    }
</style>
