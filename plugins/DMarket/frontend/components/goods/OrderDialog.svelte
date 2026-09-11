<!--
  OrderDialog — pembeli memesan barang dari sebuah listing.

  Peringatan risiko di bawah WAJIB tampil SEBELUM transaksi dimulai, bukan setelah
  bermasalah (52-marketplace/10-fulfillment-and-disputes.md §5).
-->
<script>
    import { Button, Input, Textarea, Select, Field } from '@dlabsos/ui';

    export let store;
    export let close;
    export let listing;

    let quantity = 1;
    let region = listing?.shipping_regions?.[0] ?? '';
    let note = '';
    let passphrase = '';
    let submitting = false;

    $: valid = quantity >= 1 && region.trim() && passphrase.trim().length >= 14;

    async function submit() {
        if (!valid || submitting) return;
        submitting = true;
        const created = await store.submitOrder({
            listing_id: listing.listing_id,
            quantity: Number(quantity),
            shipping_region: region,
            buyer_note: note || null,
            passphrase,
        });
        submitting = false;
        if (created) close(true);
    }
</script>

<div class="dm-order-form">
    <p class="dm-order-title">{listing.title}</p>

    <Field label="Jumlah" forId="dm-o-qty">
        <Input id="dm-o-qty" type="number" min="1" bind:value={quantity} />
    </Field>

    <Field label="Wilayah kirim" hint="wilayah kasar saja — alamat lengkap dikirim NANTI, setelah penjual menerima" forId="dm-o-region">
        {#if listing.shipping_regions?.length}
            <Select id="dm-o-region" bind:value={region} options={listing.shipping_regions.map((r) => ({ value: r, label: r }))} />
        {:else}
            <Input id="dm-o-region" bind:value={region} placeholder="jawa-barat" />
        {/if}
    </Field>

    <Field label="Catatan untuk penjual" forId="dm-o-note">
        <Textarea id="dm-o-note" bind:value={note} rows={2} />
    </Field>

    <Field label="Passphrase key buyer" hint="min. 14 karakter" forId="dm-o-pass">
        <Input id="dm-o-pass" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <p class="dm-order-warn">
        Pembayaran manual di luar sistem. <strong>Pihak yang membayar lebih dulu menanggung risiko penuh</strong> —
        tak ada dana yang ditahan, dan tak ada yang bisa membatalkan transaksi untukmu.
    </p>

    <div class="dm-order-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!valid} on:click={submit}>Pesan</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-order-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-order-title { margin: 0; font-weight: 700; color: var(--dlabsos-text); }
        .dm-order-warn { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-order-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
