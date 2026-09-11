<!--
  ReportPaymentDialog — dialog body (ctx.ui.dialog) buyer melapor transfer manual
  sudah dilakukan (POST app/Plugins/DMarket .../report-payment → OrderService::reportPayment).
-->
<script>
    import { Button, Input, Field } from '@dlabsos/ui';

    export let order;
    export let store;
    export let close;

    let transferReference = '';
    let amountClaimed = order?.accepted_json?.amount_minor ?? '';
    let passphrase = '';
    let submitting = false;

    async function submit() {
        if (!transferReference.trim() || !amountClaimed || !passphrase.trim() || submitting) return;
        submitting = true;
        const updated = await store.reportPayment(order.order_id, {
            transferReference,
            amountClaimed: Number(amountClaimed),
            passphrase,
        });
        submitting = false;
        if (updated) close(true);
    }
</script>

<div class="dm-pay">
    <p class="dm-pay-title">Lapor Pembayaran — {order.order_id}</p>

    <Field label="Referensi transfer" hint="nomor referensi/keterangan transfer bank" forId="dm-pay-ref">
        <Input id="dm-pay-ref" bind:value={transferReference} placeholder="TRX-2026-0001" />
    </Field>

    <Field label="Jumlah ditransfer" forId="dm-pay-amount">
        <Input id="dm-pay-amount" type="number" bind:value={amountClaimed} />
    </Field>

    <Field label="Passphrase key buyer" hint="min. 14 karakter / 5 kata diceware" forId="dm-pay-passphrase">
        <Input id="dm-pay-passphrase" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <div class="dm-pay-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!transferReference.trim() || !amountClaimed || !passphrase.trim()} on:click={submit}>
            Lapor
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-pay { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-pay-title { margin: 0; font-weight: 700; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); }
        .dm-pay-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
