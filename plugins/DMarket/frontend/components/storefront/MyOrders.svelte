<!--
  MyOrders — order pembelian dlabsos-core milik buyer ini. State machine
  penuh dari OrderService (35-order-protocol.md): submitted → accepted →
  (report-payment) → payment_reported → approved/delivered, atau
  rejected/cancelled/expired.
-->
<script>
    import { Toolbar, Select, Button, DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import ReportPaymentDialog from './ReportPaymentDialog.svelte';

    const { ctx, store } = useDmarket();

    let statusFilter = $state('all');

    // Runes $derived: baca getter store.orders ($state) supaya update setelah
    // loadOrders() ikut render (legacy $: tak melacak getter runes store — lihat
    // memory feedback_svelte5-legacy-mode-reactivity).
    const list = $derived(statusFilter === 'all' ? store.orders : store.orders.filter((o) => o.status === statusFilter));

    const COLUMNS = [
        { key: 'order_id', label: 'ORDER' },
        { key: 'status', label: 'STATUS', sortable: true },
        { key: 'action', label: '' },
    ];

    function refresh() {
        store.loadOrders();
    }

    function openReportPayment(order) {
        ctx.ui.dialog({ title: 'Lapor Pembayaran', component: ReportPaymentDialog, props: { order, store } });
    }

    async function cancel(order) {
        const ok = await ctx.ui.confirm({
            message: `Batalkan order ${order.order_id}?`,
            confirmLabel: 'Batalkan',
        });
        if (ok) store.cancelOrder(order.order_id);
    }
</script>

<div class="dm-orders-page">
    <h2 class="dm-orders-title">✉ Pesanan Saya</h2>

    <Toolbar>
        <Select
            bind:value={statusFilter}
            options={[
                { value: 'all', label: 'Semua' },
                { value: 'submitted', label: 'Submitted' },
                { value: 'accepted', label: 'Accepted' },
                { value: 'payment_reported', label: 'PaymentReported' },
                { value: 'approved', label: 'Approved' },
                { value: 'delivered', label: 'Delivered' },
            ]}
        />
        <svelte:fragment slot="end">
            <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Refresh" on:click={refresh} />
        </svelte:fragment>
    </Toolbar>

    {#if list.length === 0}
        <EmptyState icon="mailbox" title="Belum ada order" description="Order yang kamu ajukan dari halaman produk muncul di sini." />
    {:else}
        <div class="dm-orders-grid-wrap">
            <DataGrid columns={COLUMNS} rows={list}>
                <svelte:fragment slot="cell" let:row let:column>
                    {#if column.key === 'status'}
                        <StatusText state={statusState('order', row.status)} text={statusLabel('order', row.status)} />
                    {:else if column.key === 'action'}
                        {#if row.status === 'accepted'}
                            <Button variant="secondary" size="sm" on:click={() => openReportPayment(row)}>Lapor Bayar</Button>
                        {:else if row.status === 'submitted'}
                            <Button variant="ghost" size="sm" on:click={() => cancel(row)}>Batalkan</Button>
                        {/if}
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
        .dm-orders-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-orders-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dm-orders-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
    }
</style>
