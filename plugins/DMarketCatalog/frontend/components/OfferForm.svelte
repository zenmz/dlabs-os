<!--
  OfferForm — dialog body (ctx.ui.dialog, chrome:true) utk menerbitkan VendorOffer
  atas satu ProductDefinition. Dibuka per-baris produk (product di-pass sbg prop,
  pre-fill product_id). Publish lewat ctx.ui.confirm (confirmWord=offer_id) sesuai
  kontrak dialog kernel — TIDAK bikin modal sendiri. Offer content-addressed &
  append-only: tak ada "draft server", langsung publish. endpoint_id/enc_pubkey
  binding di-resolve otomatis server-side (DMarketCatalogController::storeOffer).
-->
<script>
    import { Button, Input, Textarea, Select, Field } from '@dlabsos/ui';

    let { product, admin, ctx, close } = $props();

    const kindOptions = product?.availableKinds ?? ['lifetime'];

    let offerId = $state(`offer-${product?.id ?? 'x'}-${Date.now().toString(36)}`);
    let amountMinor = $state('');
    let currency = $state('IDR');
    let kind = $state(kindOptions[0] ?? 'lifetime');
    let termDays = $state('');
    let validDays = $state('365');
    let note = $state('');

    const canSign = $derived(admin.signer.operational.unlocked);
    const valid = $derived(
        !!offerId.trim() && Number(amountMinor) > 0 && (kind !== 'subscription' || !!termDays),
    );

    function collect() {
        return {
            offerId: offerId.trim(),
            productId: product.id,
            kind,
            termDays: termDays ? parseInt(termDays, 10) : null,
            currency,
            amountMinor: Number(amountMinor),
            validDays: validDays ? parseInt(validDays, 10) : 365,
            note,
        };
    }

    async function doPublish() {
        if (!valid) return;
        const ok = await ctx.ui.confirm({
            message: `Terbitkan offer "${offerId}" untuk ${product.name} (${product.id})? Offer content-addressed & disiarkan ke jaringan — tak bisa dihapus, koreksi = offer baru.`,
            confirmWord: offerId,
            confirmLabel: 'Tanda Tangani Offer',
        });
        if (!ok) return;
        const published = await admin.publishOffer(collect());
        if (published) close();
    }
</script>

<div class="dma-offerform">
    <p class="dma-form-status">Offer baru — {product.name} <span class="dma-muted">({product.id})</span></p>

    <Field label="Offer ID" hint="unik, immutable setelah publish" forId="dma-of-id">
        <Input id="dma-of-id" bind:value={offerId} />
    </Field>

    <div class="dma-form-row">
        <Field label="Kind" forId="dma-of-kind">
            <Select id="dma-of-kind" bind:value={kind} options={kindOptions} />
        </Field>
        {#if kind === 'subscription'}
            <Field label="Term (hari)" forId="dma-of-term">
                <Input id="dma-of-term" type="number" bind:value={termDays} placeholder="365" />
            </Field>
        {/if}
    </div>

    <div class="dma-form-row">
        <Field label="Harga (amount_minor)" hint="satuan terkecil, mis. 50000000 = IDR 50jt" forId="dma-of-amount">
            <Input id="dma-of-amount" type="number" bind:value={amountMinor} placeholder="50000000" />
        </Field>
        <Field label="Currency" forId="dma-of-currency">
            <Select id="dma-of-currency" bind:value={currency} options={['IDR']} />
        </Field>
    </div>

    <Field label="Offer berlaku (hari)" hint="dari sekarang sampai N hari ke depan" forId="dma-of-valid">
        <Input id="dma-of-valid" type="number" bind:value={validDays} placeholder="365" />
    </Field>

    <Field label="Catatan" forId="dma-of-note">
        <Textarea id="dma-of-note" rows={2} bind:value={note} placeholder="opsional" />
    </Field>

    <div class="dma-form-actions">
        <Button type="button" on:click={() => close()}>Batal</Button>
        <Button type="submit" variant="primary" disabled={!canSign || !valid} title={canSign ? '' : 'unlock signer dulu'} on:click={doPublish}>Publish Offer</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dma-offerform { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 26rem; }
        .dma-form-status { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text); }
        .dma-muted { color: var(--dlabsos-text-muted); }
        .dma-form-row { display: grid; grid-template-columns: 1fr 1fr; gap: var(--dlabsos-space-3); }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
