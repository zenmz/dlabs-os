<!--
  ReportPaymentGoodsDialog — pembeli melapor transfer manual untuk pesanan barang.

  Terpisah dari `storefront/ReportPaymentDialog.svelte` (vertikal lisensi) karena
  jumlah yang dilaporkan di sini adalah barang + ongkir, dan endpoint-nya berbeda.
-->
<script>
    import { Button, Input, Field } from '@dlabsos/ui';

    export let store;
    export let close;
    export let order;

    const suggested = order?.accepted
        ? Number(order.accepted.item_minor) + Number(order.accepted.shipping_minor)
        : '';

    let transferReference = '';
    let amountClaimed = suggested;
    let passphrase = '';
    let submitting = false;

    $: valid = transferReference.trim() && amountClaimed && passphrase.trim().length >= 14;

    async function submit() {
        if (!valid || submitting) return;
        submitting = true;
        const updated = await store.reportPayment(order.order_id, {
            transfer_reference: transferReference,
            amount_claimed: Number(amountClaimed),
            passphrase,
        });
        submitting = false;
        if (updated) close(true);
    }
</script>

<div class="dm-paygoods">
    <Field label="Referensi transfer" forId="dm-pg-ref">
        <Input id="dm-pg-ref" bind:value={transferReference} placeholder="TRX-2026-0001" />
    </Field>

    <Field label="Jumlah ditransfer" hint="barang + ongkir sesuai angka final penjual" forId="dm-pg-amount">
        <Input id="dm-pg-amount" type="number" bind:value={amountClaimed} />
    </Field>

    <Field label="Passphrase key buyer" forId="dm-pg-pass">
        <Input id="dm-pg-pass" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <p class="dm-paygoods-warn">
        Melaporkan pembayaran <strong>bukan</strong> jaminan barang dikirim. Tak ada dana yang ditahan sistem ini.
    </p>

    <div class="dm-paygoods-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!valid} on:click={submit}>Lapor</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-paygoods { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-paygoods-warn { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-paygoods-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
