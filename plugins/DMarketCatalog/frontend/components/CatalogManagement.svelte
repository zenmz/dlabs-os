<!--
  CatalogManagement — tabel ProductDefinition (Draft/Verified/Retired) + form
  tambah/edit via ctx.ui.dialog(ProductForm). Retire dieksekusi inline lewat
  ctx.ui.confirm (confirmWord=product_id), pola sama seperti Publish.
-->
<script>
    import { Toolbar, Select, Button, DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { useDmarketCatalog } from '../context.js';
    import { statusState, statusLabel } from '../lib/status.js';
    import { formatOfferPrice } from '../lib/format.js';
    import ProductForm from './ProductForm.svelte';
    import OfferForm from './OfferForm.svelte';

    const { ctx, admin } = useDmarketCatalog();

    let kindFilter = $state('all');
    let statusFilter = $state('all');

    // Runes: baca getter store (admin.products membaca $state) di dalam $derived
    // supaya perubahan setelah loadProducts()/publish ikut ter-render. Pakai `$:`
    // di sini TIDAK reaktif — legacy $: tak melacak akses getter runes store
    // (lihat memory feedback_svelte5-legacy-mode-reactivity).
    const filtered = $derived(
        admin.products.filter(
            (p) => (kindFilter === 'all' || p.kind === kindFilter) && (statusFilter === 'all' || p.status === statusFilter)
        )
    );
    const offers = $derived(admin.offers);

    const COLUMNS = [
        { key: 'name', label: 'NAMA', sortable: true },
        { key: 'id', label: 'PRODUCT_ID' },
        { key: 'kind', label: 'KIND', sortable: true },
        { key: 'catalogVersion', label: 'VERSI' },
        { key: 'status', label: 'STATUS', sortable: true },
    ];

    const OFFER_COLUMNS = [
        { key: 'id', label: 'OFFER_ID' },
        { key: 'productId', label: 'PRODUK' },
        { key: 'kind', label: 'KIND' },
        { key: 'price', label: 'HARGA' },
        { key: 'validUntil', label: 'BERLAKU s/d' },
        { key: 'verifyStatus', label: 'VERIFIKASI' },
    ];

    function openForm(product = null) {
        ctx.ui.dialog({ title: product ? `Edit — ${product.name}` : 'Tambah Produk', component: ProductForm, props: { product, admin, ctx } });
    }

    function openOfferForm(product) {
        ctx.ui.dialog({ title: `Offer — ${product.name}`, component: OfferForm, props: { product, admin, ctx } });
    }

    function refresh() {
        admin.loadProducts();
    }

    function fmtDate(ts) {
        return ts ? new Date(ts * 1000).toLocaleDateString('id-ID') : '—';
    }

    async function retire(product) {
        const ok = await ctx.ui.confirm({
            message: `${product.name} (${product.id}) akan ditandai retired: tak muncul untuk pembelian baru. Lisensi lifetime lama TETAP terverifikasi. Ini object signed baru, bukan hapus.`,
            confirmWord: product.id,
            confirmLabel: 'Retire',
        });
        if (ok) admin.retireProduct(product.id);
    }
</script>

<div class="dma-page">
    <h2 class="dma-page-title">▤ Kelola Katalog</h2>

    <Toolbar>
        <Select bind:value={kindFilter} options={[{ value: 'all', label: 'Semua kind' }, { value: 'core', label: 'core' }, { value: 'plugin', label: 'plugin' }, { value: 'widget', label: 'widget' }]} />
        <Select bind:value={statusFilter} options={[{ value: 'all', label: 'Semua status' }, { value: 'draft', label: 'Draft' }, { value: 'active', label: 'Verified' }, { value: 'retired', label: 'Retired' }]} />
        <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Sinkronkan" on:click={refresh} />
        <svelte:fragment slot="end">
            <Button variant="primary" icon="plus" on:click={() => openForm()}>Produk</Button>
        </svelte:fragment>
    </Toolbar>

    {#if filtered.length === 0}
        <EmptyState icon="package" title="Katalog masih kosong" description="Tambah produk pertama, simpan draft, lalu Publish untuk menyebarkannya.">
            <svelte:fragment slot="action">
                <Button variant="primary" icon="plus" on:click={() => openForm()}>Produk</Button>
            </svelte:fragment>
        </EmptyState>
    {:else}
        <div class="dma-grid-wrap">
            <DataGrid columns={COLUMNS} rows={filtered}>
                <svelte:fragment slot="cell" let:row let:column>
                    {#if column.key === 'name'}
                        <button type="button" class="dma-link" on:click={() => openForm(row)}>{row.name}</button>
                    {:else if column.key === 'status'}
                        <span class="dma-status-cell">
                            <StatusText state={statusState('product', row.status)} text={statusLabel('product', row.status)} />
                            {#if row.verifyStatus}
                                <StatusText state={statusState('productVerify', row.verifyStatus)} text={statusLabel('productVerify', row.verifyStatus)} />
                            {/if}
                            {#if row.status === 'active'}
                                <Button variant="ghost" size="sm" on:click={() => openOfferForm(row)}>Offer</Button>
                                <Button variant="ghost" size="sm" on:click={() => retire(row)}>Retire</Button>
                            {/if}
                        </span>
                    {:else}
                        {row[column.key]}
                    {/if}
                </svelte:fragment>
            </DataGrid>
        </div>
    {/if}

    <h3 class="dma-section-title">Offers</h3>
    {#if offers.length === 0}
        <EmptyState icon="tag" title="Belum ada offer" description="Terbitkan offer dari tombol Offer pada produk aktif — itu yang menentukan harga jual." />
    {:else}
        <div class="dma-grid-wrap">
            <DataGrid columns={OFFER_COLUMNS} rows={offers}>
                <svelte:fragment slot="cell" let:row let:column>
                    {#if column.key === 'price'}
                        {formatOfferPrice(row)} · {row.kind}
                    {:else if column.key === 'validUntil'}
                        {fmtDate(row.validUntil)}
                    {:else if column.key === 'verifyStatus'}
                        <StatusText state={statusState('offer', row.verifyStatus)} text={statusLabel('offer', row.verifyStatus)} />
                    {:else}
                        {row[column.key]}
                    {/if}
                </svelte:fragment>
            </DataGrid>
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dma-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dma-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dma-section-title { margin: var(--dlabsos-space-2) 0 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
        .dma-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
        .dma-link { border: none; background: transparent; color: var(--dlabsos-blue); cursor: pointer; padding: 0; font-size: inherit; }
        .dma-link:hover { text-decoration: underline; }
        .dma-status-cell { display: inline-flex; align-items: center; gap: var(--dlabsos-space-2); }
    }
</style>
