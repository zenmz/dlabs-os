<!--
  OrderInbox — order NYATA masuk dari buyer (arah berlawanan dari "Pesanan Saya"
  milik buyer). Klik baris → OrderDetail → (kalau payment_reported) ApproveIssue.
-->
<script>
    import { Toolbar, Select, Button, DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { useDmarketReseller } from '../../context.js';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import OrderDetail from './OrderDetail.svelte';
    import ApproveIssue from './ApproveIssue.svelte';

    const { ctx, reseller } = useDmarketReseller();

    let statusFilter = $state('all');
    let selectedId = $state(null);
    let flow = $state('detail'); // 'detail' | 'approve'

    // RUNES: dgn `$:`, `reseller.orders` TIDAK terlacak — daftar hanya ikut berubah saat filter
    // lokal diubah, jadi order yang masuk/berubah status setelah load() tak pernah tampil.
    const list = $derived(statusFilter === 'all' ? reseller.orders : reseller.orders.filter((o) => o.status === statusFilter));
    // Simpan ID: store me-reload daftar setelah tiap aksi, objek lama jadi basi.
    const selected = $derived(selectedId ? reseller.orders.find((o) => o.id === selectedId) ?? null : null);

    const COLUMNS = [
        { key: 'id', label: 'ORDER' },
        { key: 'productId', label: 'PRODUK' },
        { key: 'buyerNode', label: 'BUYER (node)' },
        { key: 'kind', label: 'KIND' },
        { key: 'status', label: 'STATUS', sortable: true },
    ];

    function back() {
        selectedId = null;
        flow = 'detail';
    }
</script>

<div class="dmr-page">
    {#if selected && flow === 'approve'}
        <ApproveIssue order={selected} {ctx} {reseller} on:back={() => (flow = 'detail')} on:done={back} />
    {:else if selected}
        <OrderDetail order={selected} {ctx} {reseller} on:back={back} on:openApprove={() => (flow = 'approve')} />
    {:else}
        <h2 class="dmr-page-title">✉ Kotak Order</h2>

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
                    { value: 'rejected', label: 'Rejected' },
                ]}
            />
            <svelte:fragment slot="end">
                <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Muat ulang" on:click={() => reseller.load()} />
            </svelte:fragment>
        </Toolbar>

        {#if list.length === 0}
            <EmptyState
                icon="mailbox"
                title="Belum ada order"
                description="Order dari buyer muncul di sini begitu tiba lewat P2P mailbox — pastikan kamu sudah menerbitkan offer di halaman Jual."
            />
        {:else}
            <div class="dmr-grid-wrap">
                <DataGrid columns={COLUMNS} rows={list}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'id'}
                            <button type="button" class="dmr-link" on:click={() => (selectedId = row.id)}>{row.id}</button>
                        {:else if column.key === 'status'}
                            <StatusText state={statusState('order', row.status)} text={statusLabel('order', row.status)} />
                        {:else if column.key === 'buyerNode'}
                            <code class="dmr-mono">{(row.buyerNode ?? '').slice(0, 16)}…</code>
                        {:else}
                            {row[column.key] ?? '—'}
                        {/if}
                    </svelte:fragment>
                </DataGrid>
            </div>
        {/if}
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dmr-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dmr-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmr-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
        .dmr-link { border: none; background: transparent; color: var(--dlabsos-blue); cursor: pointer; padding: 0; font-size: inherit; }
        .dmr-link:hover { text-decoration: underline; }
        .dmr-mono { font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
    }
</style>
