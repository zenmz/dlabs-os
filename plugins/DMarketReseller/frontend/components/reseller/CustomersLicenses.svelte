<!--
  CustomersLicenses — lisensi NYATA yang diterbitkan cert reseller ini (dibaca
  dari IssuerEvent lokal + LicensePayload privat di vault penerbit). Drill-down
  3 level: daftar → LicenseDetail → MigrateDevice.
-->
<script>
    import { Toolbar, Select, Input, Button, DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { useDmarketReseller } from '../../context.js';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import { licenseState, formatDate } from '../../store/reseller.svelte.js';
    import LicenseDetail from './LicenseDetail.svelte';
    import MigrateDevice from './MigrateDevice.svelte';

    const { ctx, reseller } = useDmarketReseller();

    let statusFilter = $state('all');
    let query = $state('');
    let selectedId = $state(null);
    let flow = $state('detail'); // 'detail' | 'migrate'

    // RUNES: dgn `$:`, `reseller.licenses` tak terlacak — daftar & hitungan hanya menyegar
    // saat filter/kueri lokal berubah, jadi hasil renew/revoke/migrate tak pernah terlihat.
    const filtered = $derived(reseller.licenses.filter((l) => {
        if (statusFilter !== 'all' && licenseState(l) !== statusFilter) return false;
        if (!query.trim()) return true;
        const q = query.toLowerCase();

        return l.id.toLowerCase().includes(q)
            || (l.buyerNode ?? '').toLowerCase().includes(q)
            || l.productId.toLowerCase().includes(q);
    }));

    const counts = $derived({
        active: reseller.licenses.filter((l) => licenseState(l) === 'active').length,
        expired: reseller.licenses.filter((l) => licenseState(l) === 'expired').length,
        revoked: reseller.licenses.filter((l) => licenseState(l) === 'revoked').length,
    });

    // Simpan ID: store me-reload daftar setelah renew/revoke/migrate.
    const selected = $derived(selectedId ? reseller.licenses.find((l) => l.id === selectedId) ?? null : null);

    const COLUMNS = [
        { key: 'id', label: 'LISENSI' },
        { key: 'buyerNode', label: 'BUYER (node)' },
        { key: 'productId', label: 'PRODUK' },
        { key: 'kind', label: 'KIND', sortable: true },
        { key: 'issuedAt', label: 'TERBIT', sortable: true },
        { key: 'state', label: 'STATUS', sortable: true },
    ];

    function back() {
        selectedId = null;
        flow = 'detail';
    }
</script>

<div class="dmr-page">
    {#if selected && flow === 'migrate'}
        <MigrateDevice license={selected} {ctx} {reseller} on:back={() => (flow = 'detail')} on:done={back} />
    {:else if selected}
        <LicenseDetail license={selected} {ctx} {reseller} on:back={back} on:migrate={() => (flow = 'migrate')} />
    {:else}
        <h2 class="dmr-page-title">⛨ Pelanggan &amp; Lisensi</h2>
        <p class="dmr-order-hint">
            Total terbit {reseller.licenses.length} · ● {counts.active} Active · ○ {counts.expired} Expired · ⊘ {counts.revoked} Revoked
        </p>

        <Toolbar>
            <Select
                bind:value={statusFilter}
                options={[
                    { value: 'all', label: 'Semua' },
                    { value: 'active', label: 'Active' },
                    { value: 'expired', label: 'Expired' },
                    { value: 'revoked', label: 'Revoked' },
                ]}
            />
            <Input bind:value={query} placeholder="Cari license_id / node_pubkey / produk" />
            <svelte:fragment slot="end">
                <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Muat ulang" on:click={() => reseller.load()} />
            </svelte:fragment>
        </Toolbar>

        {#if filtered.length === 0}
            <EmptyState
                icon="shield-check"
                title="Belum ada lisensi terbit"
                description="Lisensi yang kamu terbitkan lewat Approve muncul di sini."
            />
        {:else}
            <div class="dmr-grid-wrap">
                <DataGrid columns={COLUMNS} rows={filtered}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'id'}
                            <button type="button" class="dmr-link" on:click={() => (selectedId = row.id)}>{row.id}</button>
                        {:else if column.key === 'state'}
                            <StatusText state={statusState('license', licenseState(row))} text={statusLabel('license', licenseState(row))} />
                        {:else if column.key === 'issuedAt'}
                            {formatDate(row.issuedAt)}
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
        .dmr-order-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dmr-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
        .dmr-link { border: none; background: transparent; color: var(--dlabsos-blue); cursor: pointer; padding: 0; font-size: inherit; }
        .dmr-link:hover { text-decoration: underline; }
        .dmr-mono { font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
    }
</style>
