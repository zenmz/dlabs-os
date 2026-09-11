<!--
  ImportSignatureDialog — dialog body (ctx.ui.dialog) utk impor 1 signature
  {key_id,signature} hasil CLI `governance:root:sign-share {request_id} {holder}`
  (dicetak ke stdout, operator paste manual di sini — bukan private key).
-->
<script>
    import { Button, Input, Field } from '@dlabsos/ui';

    export let close;

    let keyId = '';
    let signature = '';
</script>

<div class="dma-import-form">
    <Field label="key_id (holder)" forId="dma-imp-keyid">
        <Input id="dma-imp-keyid" bind:value={keyId} placeholder="A" />
    </Field>
    <Field label="signature (hex, hasil tanda tangan offline root holder)" forId="dma-imp-sig">
        <Input id="dma-imp-sig" bind:value={signature} placeholder="ed25519 signature hex…" />
    </Field>
    <div class="dma-form-actions">
        <Button type="button" on:click={() => close()}>Batal</Button>
        <Button type="submit" variant="primary" disabled={!keyId || !signature} on:click={() => close({ key_id: keyId, signature })}>Impor</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dma-import-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); min-width: 22rem; }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
