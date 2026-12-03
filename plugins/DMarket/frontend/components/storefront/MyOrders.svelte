<!-- Buyer's orders with the full OrderService state machine: submitted -> accepted -> payment_reported -> approved/delivered (a free offer goes submitted -> approved), or rejected/cancelled/expired. -->
<script>
    import { PageHeader, Stack, Toolbar, Select, Button, DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';
    import { statusState, statusLabel } from '../../lib/status.js';
    import ReportPaymentDialog from './ReportPaymentDialog.svelte';

    const { ctx, store } = useDmarket();
    const t = scopedT('dmarket');

    let statusFilter = $state('all');

    // $derived so updates after loadOrders() render; legacy `$:` does not track the store's rune getters
    const list = $derived(statusFilter === 'all' ? store.orders : store.orders.filter((o) => o.status === statusFilter));

    const COLUMNS = $derived([
        { key: 'order_id', label: $t('orders.colOrder') },
        { key: 'status', label: $t('orders.colStatus'), sortable: true },
        { key: 'action', label: '' },
    ]);

    function refresh() {
        store.loadOrders();
    }

    function openReportPayment(order) {
        ctx.ui.dialog({ title: $t('orders.reportPaymentTitle'), component: ReportPaymentDialog, props: { order, store } });
    }

    async function cancel(order) {
        const ok = await ctx.ui.confirm({
            message: $t('orders.cancelConfirm', { orderId: order.order_id }),
            confirmLabel: $t('orders.cancelLabel'),
        });
        if (ok) store.cancelOrder(order.order_id);
    }
</script>

<PageHeader title={$t('orders.title')} nav={false}>
    <svelte:fragment slot="actions">
        <Select
            bind:value={statusFilter}
            options={[
                { value: 'all', label: $t('orders.all') },
                { value: 'submitted', label: $t('orders.statusSubmitted') },
                { value: 'accepted', label: $t('orders.statusAccepted') },
                { value: 'payment_reported', label: $t('orders.statusPaymentReported') },
                { value: 'approved', label: $t('orders.statusApproved') },
                { value: 'delivered', label: $t('orders.statusDelivered') },
            ]}
        />
        <Button variant="secondary" icon="rotate-cw" iconOnly title={$t('orders.refresh')} on:click={refresh} />
    </svelte:fragment>
</PageHeader>

<Stack gap={3} fill>
    {#if list.length === 0}
        <EmptyState icon="mailbox" title={$t('orders.emptyTitle')} description={$t('orders.emptyDesc')} />
    {:else}
        <div class="dm-orders-grid-wrap">
            <DataGrid columns={COLUMNS} rows={list}>
                <svelte:fragment slot="cell" let:row let:column>
                    {#if column.key === 'status'}
                        <StatusText state={statusState('order', row.status)} text={statusLabel('order', row.status)} />
                    {:else if column.key === 'action'}
                        {#if row.status === 'accepted'}
                            <Button variant="secondary" on:click={() => openReportPayment(row)}>{$t('orders.reportPay')}</Button>
                        {:else if row.status === 'submitted'}
                            {#if row.free}<span class="dm-orders-hint">{$t('orders.freeWaiting')}</span>{/if}
                            <Button variant="ghost" on:click={() => cancel(row)}>{$t('orders.cancelLabel')}</Button>
                        {/if}
                    {:else}
                        {row[column.key]}
                    {/if}
                </svelte:fragment>
            </DataGrid>
        </div>
    {/if}
</Stack>

<style>
    @layer dlabsos.components {
        .dm-orders-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-orders-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dm-orders-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
        .dm-orders-hint { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); margin-right: var(--dlabsos-space-2); }
    }
</style>
