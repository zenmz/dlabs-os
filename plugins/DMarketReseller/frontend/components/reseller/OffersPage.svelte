<!--
  OffersPage — halaman BARU (tak ada di prototipe lama). Alasannya bukan
  penambahan fitur iseng: `OrderService::submit()` meresolve order dari
  VendorOffer TERVERIFIKASI di MarketStore, jadi tanpa offer milik reseller,
  kotak order tak akan pernah terisi apa pun.

  Produk tak dibuat di sini — produk authoritative hanya sah dari operational
  admin. Reseller memilih dari produk yang sudah ada di katalog, lalu menetapkan
  harga & masa berlakunya sendiri.
-->
<script>
    import { untrack } from 'svelte';
    import { Toolbar, Button, DataGrid, StatusText, EmptyState, Field, Input, Select } from '@dlabsos/ui';
    import { useDmarketReseller } from '../../context.js';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import { formatDate } from '../../store/reseller.svelte.js';

    const { reseller } = useDmarketReseller();

    // `$state` (bukan `let` biasa) karena komponen ini kini runes-mode — lihat $derived di bawah.
    let showForm = $state(false);
    let submitting = $state(false);

    let productId = $state('');
    let kind = $state('lifetime');
    let termDays = $state(365);
    let currency = $state('idr');
    let amountMinor = $state(0);
    let validDays = $state(365);
    let note = $state('');

    const COLUMNS = [
        { key: 'id', label: 'OFFER' },
        { key: 'productId', label: 'PRODUK' },
        { key: 'kind', label: 'KIND' },
        { key: 'price', label: 'HARGA' },
        { key: 'validUntil', label: 'BERLAKU S/D' },
        { key: 'verifyStatus', label: 'VERIFIKASI' },
    ];

    // RUNES: `$:` tak melacak store, jadi daftar produk beku kosong sampai komponen di-mount
    // ulang — form tawaran praktis tak bisa dipakai sebelum ini.
    const productOptions = $derived(reseller.products.map((p) => p.product_id));
    const canSubmit = $derived(productId && Number(amountMinor) >= 0 && !submitting);
    // Pilihan awal begitu daftar produk tiba. `untrack` pada tulisannya supaya efek ini tak
    // melacak `productId` yang ia set sendiri.
    $effect(() => {
        const opsi = productOptions;
        untrack(() => { if (!productId && opsi.length) productId = opsi[0]; });
    });

    async function submit() {
        submitting = true;
        const done = await reseller.publishOffer({ productId, kind, termDays, currency, amountMinor, validDays, note });
        submitting = false;
        if (done) showForm = false;
    }
</script>

<div class="dmr-page">
    <h2 class="dmr-page-title">⛁ Jual (Offer)</h2>

    <Toolbar>
        <span class="dmr-hint">{reseller.offers.length} offer diterbitkan cert ini</span>
        <svelte:fragment slot="end">
            <Button on:click={() => reseller.load()}>Muat ulang</Button>
            <Button variant="primary" icon="plus" on:click={() => (showForm = !showForm)}>Offer</Button>
        </svelte:fragment>
    </Toolbar>

    {#if showForm}
        <!-- Komponen runes-mode: atribut `onsubmit`, bukan direktif `on:submit`
     (+modifier) yang sudah deprecated di Svelte 5. -->
        <form class="dmr-form" onsubmit={(e) => { e.preventDefault(); submit(); }}>
            <Field label="Produk" hint="dari katalog terverifikasi; produk baru diterbitkan admin, bukan reseller" forId="dmr-offer-product">
                {#if productOptions.length}
                    <Select id="dmr-offer-product" bind:value={productId} options={productOptions} />
                {:else}
                    <p class="dmr-hint">Belum ada produk terverifikasi di katalog lokal.</p>
                {/if}
            </Field>

            <div class="dmr-form-row">
                <Field label="Kind" forId="dmr-offer-kind">
                    <Select id="dmr-offer-kind" bind:value={kind} options={['lifetime', 'subscription']} />
                </Field>
                {#if kind === 'subscription'}
                    <Field label="Term (hari)" hint="tak boleh melebihi max_subscription_days cert" forId="dmr-offer-term">
                        <Input id="dmr-offer-term" type="number" bind:value={termDays} />
                    </Field>
                {/if}
            </div>

            <div class="dmr-form-row">
                <Field label="Harga (minor unit)" forId="dmr-offer-amount">
                    <Input id="dmr-offer-amount" type="number" bind:value={amountMinor} />
                </Field>
                <Field label="Mata uang" forId="dmr-offer-currency">
                    <Input id="dmr-offer-currency" bind:value={currency} />
                </Field>
            </div>

            <Field label="Berlaku (hari)" forId="dmr-offer-valid">
                <Input id="dmr-offer-valid" type="number" bind:value={validDays} />
            </Field>

            <Field label="Catatan (opsional)" forId="dmr-offer-note">
                <Input id="dmr-offer-note" bind:value={note} />
            </Field>

            <p class="dmr-hint">
                Offer ditandatangani ResellerCert-mu dan disebarkan ke feed katalog. Endpoint & kunci
                enkripsi node ini ikut terikat di dalamnya supaya buyer tahu ke mana mengirim order.
            </p>

            <div class="dmr-form-actions">
                <Button type="button" on:click={() => (showForm = false)}>Batal</Button>
                <Button type="submit" variant="primary" loading={submitting} disabled={!canSubmit}>Terbitkan Offer</Button>
            </div>
        </form>
    {/if}

    {#if reseller.offers.length === 0}
        <EmptyState
            icon="tag"
            title="Belum ada offer"
            description="Terbitkan offer supaya buyer punya sesuatu untuk dipesan darimu."
        />
    {:else}
        <div class="dmr-grid-wrap">
            <DataGrid columns={COLUMNS} rows={reseller.offers}>
                <svelte:fragment slot="cell" let:row let:column>
                    {#if column.key === 'price'}
                        {row.amountMinor} {row.currency}
                    {:else if column.key === 'validUntil'}
                        {formatDate(row.validUntil)}
                    {:else if column.key === 'verifyStatus'}
                        <StatusText state={statusState('productVerify', row.verifyStatus)} text={statusLabel('productVerify', row.verifyStatus)} />
                    {:else if column.key === 'kind'}
                        {row.kind}{row.termDays ? ` · ${row.termDays} hr` : ''}
                    {:else}
                        {row[column.key] ?? '—'}
                    {/if}
                </svelte:fragment>
            </DataGrid>
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dmr-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dmr-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmr-hint { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); margin: 0; }
        /* margin:0 — sebagian UA stylesheet memberi <form> margin bawaan; nol-kan supaya layout tak geser. */
        .dmr-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); padding: var(--dlabsos-space-3); border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); max-width: 34rem; margin: 0; }
        .dmr-form-row { display: grid; grid-template-columns: 1fr 1fr; gap: var(--dlabsos-space-3); }
        .dmr-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); }
        .dmr-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
    }
</style>
