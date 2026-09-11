<!--
  ResellerManagement — daftar ResellerCert NYATA dari forest governance lokal
  + kuota efektif (base + top-up) vs terpakai (issue_counter). Klik baris →
  drill-down lokal ResellerDetail.

  Tak ada tombol "+ ResellerCert": penerbitan cert reseller BARU adalah
  keputusan Root Council lewat root ceremony di plugin DMarket Governance,
  bukan wewenang panel operasional ini.
-->
<script>
    import { onMount } from 'svelte';
    import { Toolbar, Button, DataGrid, StatusText, Meter, EmptyState } from '@dlabsos/ui';
    import { useDmarketResellerAdmin } from '../context.js';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import { resellerState } from '../store/reseller-admin.svelte.js';
    import ResellerDetail from './ResellerDetail.svelte';

    const { ctx, admin } = useDmarketResellerAdmin();

    let selected = $state(null);

    const COLUMNS = [
        { key: 'certId', label: 'CERT' },
        { key: 'scope', label: 'SCOPE' },
        { key: 'kuota', label: 'KUOTA' },
        { key: 'exp', label: 'BERLAKU S/D' },
        { key: 'state', label: 'STATUS', sortable: true },
    ];

    onMount(() => admin.load());

    // Simpan cert_id, bukan objeknya — store me-reload seluruh daftar setelah
    // topup/revoke, jadi objek lama langsung basi.
    // RUNES: dgn `$:`, `admin.resellers` tak terlacak → detail reseller basi setelah top-up
    // kuota / revoke, sampai baris lain dipilih.
    const current = $derived(selected ? admin.resellers.find((r) => r.certId === selected) ?? null : null);

    function formatDate(unix) {
        return unix ? new Date(unix * 1000).toISOString().slice(0, 10) : '—';
    }
</script>

<div class="dma-page">
    {#if current}
        <ResellerDetail cert={current} {ctx} {admin} on:back={() => (selected = null)} />
    {:else}
        <h2 class="dma-page-title">⚑ Kelola Reseller</h2>

        <Toolbar>
            <span class="dma-hint">{admin.resellers.length} cert · {admin.activeResellers.length} aktif</span>
            <svelte:fragment slot="end">
                <Button on:click={() => admin.load()}>Muat ulang</Button>
            </svelte:fragment>
        </Toolbar>

        {#if admin.resellers.length === 0}
            <EmptyState
                icon="users"
                title="Belum ada reseller"
                description="ResellerCert diterbitkan lewat root ceremony di plugin DMarket Governance; begitu cert-nya tiba di forest, reseller muncul di sini."
            />
        {:else}
            <div class="dma-grid-wrap">
                <DataGrid columns={COLUMNS} rows={admin.resellers}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'certId'}
                            <button type="button" class="dma-link" on:click={() => (selected = row.certId)}>{row.certId}</button>
                        {:else if column.key === 'kuota'}
                            <div class="dma-kuota-cell">
                                <span>{row.used}/{row.effectiveQuota}</span>
                                <Meter value={row.used} max={row.effectiveQuota} warnAt={80} dangerAt={90} />
                            </div>
                        {:else if column.key === 'exp'}
                            {formatDate(row.notAfter)}
                        {:else if column.key === 'state'}
                            <StatusText state={statusState('reseller', resellerState(row))} text={statusLabel('reseller', resellerState(row))} />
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
        .dma-kuota-cell { display: flex; flex-direction: column; gap: 0.2rem; min-width: 6rem; font-size: var(--dlabsos-fs-xs); }
    }
</style>
