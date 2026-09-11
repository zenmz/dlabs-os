<!--
  AcceptOrderDialog — penjual menerima pesanan dengan harga & ongkir FINAL.

  Keduanya diisi terpisah karena ongkir adalah hal yang paling sering
  diperselisihkan; total gabungan membuat perselisihan itu tak bisa dibuktikan dari
  objek bertanda tangan mana pun.
-->
<script>
    import { Button, Input, Textarea, Field } from '@dlabsos/ui';

    export let store;
    export let close;
    export let order;

    let itemMinor = order?.request?.quantity ? '' : '';
    let shippingMinor = '';
    let deadlineDays = 3;
    let instructions = '';
    let passphrase = '';
    let submitting = false;

    $: total = Number(itemMinor || 0) + Number(shippingMinor || 0);
    $: valid = itemMinor !== '' && shippingMinor !== '' && passphrase.trim().length >= 14;

    async function submit() {
        if (!valid || submitting) return;
        submitting = true;
        const updated = await store.acceptOrder(order.order_id, {
            item_minor: Number(itemMinor),
            shipping_minor: Number(shippingMinor),
            currency: 'IDR',
            payment_deadline_days: Number(deadlineDays),
            payment_instructions: instructions,
            passphrase,
        });
        submitting = false;
        if (updated) close(true);
    }
</script>

<div class="dm-accept-form">
    <Field label="Harga barang (rupiah penuh)" forId="dm-a-item">
        <Input id="dm-a-item" type="number" bind:value={itemMinor} />
    </Field>

    <Field label="Ongkir final" forId="dm-a-ship">
        <Input id="dm-a-ship" type="number" bind:value={shippingMinor} />
    </Field>

    <p class="dm-accept-total">Total: IDR {total.toLocaleString('id-ID')}</p>

    <Field label="Batas waktu bayar (hari)" forId="dm-a-deadline">
        <Input id="dm-a-deadline" type="number" min="1" max="30" bind:value={deadlineDays} />
    </Field>

    <Field label="Instruksi pembayaran" hint="rekening/QR — dikirim PRIVAT ke pembeli, tak pernah disiarkan" forId="dm-a-instr">
        <Textarea id="dm-a-instr" bind:value={instructions} rows={2} placeholder="Transfer BCA 123456 a.n. …" />
    </Field>

    <Field label="Passphrase key merchant" forId="dm-a-pass">
        <Input id="dm-a-pass" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <p class="dm-accept-hint">
        Setelah ini pembeli mengirim alamatnya. Barang baru bisa dikirim sesudah alamat masuk.
    </p>

    <div class="dm-accept-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!valid} on:click={submit}>Terima pesanan</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-accept-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-accept-total { margin: 0; font-weight: 700; color: var(--dlabsos-text); }
        .dm-accept-hint { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-accept-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
