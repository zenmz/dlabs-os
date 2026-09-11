<!--
  RootBootstrap — bootstrap root policy lewat UI. Beda dari seluruh
  RootOperations/CeremonyDetail (yang cuma mengorkestrasi ceremony ATAS root
  yang sudah ada), panel ini men-generate root share BARU lewat request HTTP
  ke RootBootstrapController. Endpoint-nya digerbang server-side
  (insecure_mode_enabled) — kalau nonaktif, form tetap tampil (disabled)
  dgn pesan netral, lihat memory project_native-desktop-ui-future-direction
  soal kenapa jalur ini ada.
-->
<script>
    import { Button, Input, Field, Alert } from '@dlabsos/ui';
    import RootSignerList from '@dlabsos/kernel/components/dmarket/RootSignerList.svelte';
    import BootstrapResult from './BootstrapResult.svelte';

    export let admin;

    let signers = [
        { holder: 'A', passphrase: '', confirm: '' },
        { holder: 'B', passphrase: '', confirm: '' },
        { holder: 'C', passphrase: '', confirm: '' },
    ];
    let threshold = 2;
    let submitting = false;
    let formError = '';
    let result = null;

    $: enabled = !!admin.bootstrapStatus?.insecure_mode_enabled;

    async function submit() {
        formError = '';
        if (signers.some((h) => !h.holder.trim() || !h.passphrase)) {
            formError = 'Semua holder wajib punya key_id + passphrase.';
            return;
        }
        if (signers.some((h) => h.passphrase !== h.confirm)) {
            formError = 'Passphrase & konfirmasi tak cocok utk salah satu holder.';
            return;
        }
        if (threshold > signers.length) {
            formError = `threshold (${threshold}) tak boleh lebih besar dari jumlah holder (${signers.length}).`;
            return;
        }

        submitting = true;
        const data = await admin.bootstrapRoot({
            holders: signers.map((h) => ({ key_id: h.holder, passphrase: h.passphrase })),
            threshold,
        });
        submitting = false;
        if (data) result = data;
    }
</script>

<div class="dma-bootstrap">
    {#if !admin.bootstrapStatus}
        <p class="dma-order-hint">Memuat status…</p>
    {:else if result}
        <Alert variant="success" title="Root ter-bootstrap">
            {result.holders.length} holder dibuat, threshold {result.threshold}-of-{result.holders.length}.
            {result.message}
        </Alert>
        <BootstrapResult {result} />
    {:else}
        {#if !enabled}
            <Alert variant="info" title="Pembuatan root policy tidak tersedia">
                Pembuatan root policy tidak tersedia di lingkungan ini.
            </Alert>
        {/if}
        {#if formError}<p class="dma-form-error">{formError}</p>{/if}
        <form class="dma-form" on:submit|preventDefault={submit}>
            <RootSignerList
                bind:signers
                minRows={2}
                withConfirm
                holderLabel="key_id"
                holderPlaceholder="A"
                idPrefix="dma-bs"
                addLabel="+ Tambah Holder"
            >
                <svelte:fragment slot="actions-extra">
                    <Field label="threshold" forId="dma-bs-threshold">
                        <Input id="dma-bs-threshold" type="number" min="1" max={signers.length} bind:value={threshold} />
                    </Field>
                </svelte:fragment>
            </RootSignerList>
            <div class="dma-form-actions">
                <Button type="submit" variant="primary" disabled={submitting || !enabled}>
                    {submitting ? 'Membuat root share…' : 'Bootstrap Root Policy'}
                </Button>
            </div>
        </form>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dma-bootstrap { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); padding: var(--dlabsos-space-3); border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); }
        /* <form> pembungkus — gap sama dgn layout lama & margin:0 (UA stylesheet kadang beri form
           margin bawaan) supaya bungkus form tak mengubah tampilan. */
        .dma-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); margin: 0; }
        .dma-order-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dma-form-error { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-danger); }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
