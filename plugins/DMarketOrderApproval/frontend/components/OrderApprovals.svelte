<!--
  OrderApprovals — antre order lintas produk (Pending/Riwayat). Klik baris → drill
  down lokal ke OrderDetail (bukan dialog), pola sama dmarket/Catalog→ProductDetail.
-->
<script>
    import { Toolbar, Tabs, Button, DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { useDmarketOrderApproval } from '../context.js';
    import { statusState, statusLabel } from '../lib/status.js';
    import OrderDetail from './OrderDetail.svelte';

    const { ctx, admin } = useDmarketOrderApproval();

    let tab = $state('pending');
    let selected = $state(null);

    // Runes $derived: getter store (admin.pendingOrders/historyOrders membaca
    // $state) supaya order yang baru tiba lewat loadOrders() ikut render — legacy
    // $: tak melacak akses getter runes store (memory feedback_svelte5-legacy-mode-reactivity).
    const list = $derived(tab === 'pending' ? admin.pendingOrders : admin.historyOrders);

    const COLUMNS = [
        { key: 'id', label: 'ORDER' },
        { key: 'productId', label: 'PRODUK' },
        { key: 'buyerNode', label: 'BUYER (node)' },
        { key: 'priceLabel', label: 'JUMLAH' },
        { key: 'status', label: 'STATUS', sortable: true },
    ];

    function refresh() {
        admin.loadOrders();
    }
</script>

<div class="dma-page">
    {#if selected}
        <OrderDetail order={selected} {ctx} {admin} on:back={() => (selected = null)} />
    {:else}
        <h2 class="dma-page-title">✉ Approval Order</h2>

        <Tabs tabs={[{ value: 'pending', label: `Pending (${admin.pendingOrders.length})` }, { value: 'riwayat', label: 'Riwayat' }]} bind:active={tab} />

        <Toolbar>
            <span class="dma-hint">{list.length} order</span>
            <svelte:fragment slot="end">
                <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Tarik order baru" on:click={refresh} />
            </svelte:fragment>
        </Toolbar>

        {#if list.length === 0}
            <EmptyState icon="mailbox" title="Tidak ada order pending" description="Order masuk dari buyer/reseller muncul di sini setelah tiba lewat mailbox." />
        {:else}
            <div class="dma-grid-wrap">
                <DataGrid columns={COLUMNS} rows={list}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'id'}
                            <button type="button" class="dma-link" on:click={() => (selected = row)}>{row.id}</button>
                        {:else if column.key === 'status'}
                            <StatusText state={statusState('order', row.status)} text={statusLabel('order', row.status)} />
                        {:else}
                            {row[column.key]}
                        {/if}
                    </svelte:fragment>
                </DataGrid>
            </div>
        {/if}
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dma-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dma-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dma-hint { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dma-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
        .dma-link { border: none; background: transparent; color: var(--dlabsos-blue); cursor: pointer; padding: 0; font-size: inherit; }
        .dma-link:hover { text-decoration: underline; }
    }
</style>
