<!--
  PublishListingDialog — pasang/perbarui barang di lapak sendiri.

  Menerbitkan versi baru dari `listing_id` yang sama = menaikkan versinya, bukan
  menimpa: objek lama tetap ada di penerima yang sudah menyimpannya.
-->
<script>
    import { Button, Input, Textarea, Select, Field } from '@dlabsos/ui';

    export let store;
    export let close;
    export let listing = null; // diisi = terbitkan versi baru

    let title = listing?.title ?? '';
    let description = listing?.description ?? '';
    let category = listing?.category ?? 'lainnya';
    let amount = listing?.amount_minor ?? '';
    let regions = (listing?.shipping_regions ?? []).join(', ');
    let shippingNote = listing?.shipping_note ?? '';
    let stockHint = listing?.stock_hint ?? 'available';
    let passphrase = '';
    let submitting = false;

    $: valid = title.trim() && category.trim() && amount !== '' && passphrase.trim().length >= 14;

    async function submit() {
        if (!valid || submitting) return;
        submitting = true;
        const created = await store.publishListing({
            listing_id: listing?.listing_id ?? null,
            title,
            description,
            category,
            currency: listing?.currency ?? 'IDR',
            amount_minor: Number(amount),
            shipping_regions: regions.split(',').map((r) => r.trim()).filter(Boolean),
            shipping_note: shippingNote || null,
            stock_hint: stockHint,
            passphrase,
        });
        submitting = false;
        if (created) close(true);
    }
</script>

<div class="dm-goods-form">
    <Field label="Nama barang" forId="dm-g-title">
        <Input id="dm-g-title" bind:value={title} placeholder="Sapu ijuk gagang kayu" />
    </Field>

    <Field label="Deskripsi" forId="dm-g-desc">
        <Textarea id="dm-g-desc" bind:value={description} rows={3} />
    </Field>

    <Field label="Kategori" forId="dm-g-cat">
        <Input id="dm-g-cat" bind:value={category} placeholder="rumah-tangga" />
    </Field>

    <Field label="Harga (rupiah penuh)" hint="indikatif — angka final kamu tetapkan saat menerima pesanan" forId="dm-g-amount">
        <Input id="dm-g-amount" type="number" bind:value={amount} />
    </Field>

    <Field label="Wilayah kirim" hint="pisahkan dengan koma" forId="dm-g-regions">
        <Input id="dm-g-regions" bind:value={regions} placeholder="jawa-barat, jakarta" />
    </Field>

    <Field label="Catatan ongkir" forId="dm-g-ship">
        <Input id="dm-g-ship" bind:value={shippingNote} placeholder="ongkir dihitung saat pesanan" />
    </Field>

    <Field label="Ketersediaan" forId="dm-g-stock">
        <Select
            id="dm-g-stock"
            bind:value={stockHint}
            options={[
                { value: 'available', label: 'Tersedia' },
                { value: 'limited', label: 'Terbatas' },
                { value: 'out', label: 'Habis' },
            ]}
        />
    </Field>

    <Field label="Passphrase key merchant" hint="min. 14 karakter — dipakai menandatangani barangmu" forId="dm-g-pass">
        <Input id="dm-g-pass" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <p class="dm-goods-hint">
        Barangmu ditandatangani key-mu sendiri, tanpa persetujuan siapa pun. Yang membuktikannya cuma
        "peer ini benar menerbitkannya" — bukan bahwa isinya benar.
    </p>

    <div class="dm-goods-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!valid} on:click={submit}>
            {listing ? 'Terbitkan versi baru' : 'Pasang barang'}
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-goods-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 26rem; }
        .dm-goods-hint { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-goods-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
