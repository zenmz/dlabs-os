<!--
  BootstrapResult — pecahan dari RootBootstrap.svelte: tampilan sukses
  setelah root policy ter-bootstrap (daftar holder+pubkey + info machine-bound).
  Dipecah biar RootBootstrap.svelte fokus ke form input saja.
-->
<script>
    import InfoTooltip from '@dlabsos/kernel/components/InfoTooltip.svelte';

    export let result;
</script>

<div class="dma-bootstrap-results">
    {#each result.holders as h (h.key_id)}
        <div class="dma-bootstrap-result-row">
            <div class="dma-bootstrap-result-head">
                <strong>{h.key_id}</strong>
                <span class="dma-order-hint">pubkey: <code>{h.pubkey}</code></span>
            </div>
        </div>
    {/each}
    <p class="dma-order-hint">
        Root share di atas terikat ke mesin ini (Tier-1) — sign rutin cukup passphrase,
        tak perlu recovery secret tiap kali.
        <InfoTooltip text="Disarankan buat backup fisik portable (Tier-2) per holder kalau device ini hilang/rusak." />
    </p>
</div>

<style>
    @layer dlabsos.components {
        .dma-bootstrap-results { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dma-bootstrap-result-row { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); }
        .dma-bootstrap-result-head { display: flex; gap: var(--dlabsos-space-2); align-items: baseline; }
        .dma-order-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
    }
</style>
