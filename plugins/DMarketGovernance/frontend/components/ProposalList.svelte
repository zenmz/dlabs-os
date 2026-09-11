<!--
  ProposalList — sisi "Proposal" (daftar proposal aktif + ceremony detail),
  menu sidebar terpisah dari "Root Council" (bootstrap+ajukan operasi, lihat CouncilOps.svelte).
-->
<script>
    import { onMount } from 'svelte';
    import { DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { useDmarketGovernance } from '../context.js';
    import { statusState, statusLabel } from '../lib/status.js';
    import CeremonyDetail from './CeremonyDetail.svelte';

    const { ctx, admin } = useDmarketGovernance();

    // selectedId (bukan objek proposal langsung) supaya `selected` SELALU
    // derive ulang dari admin.proposals — importSignature/applyProposal
    // mengganti seluruh objek di index array, snapshot objek statis tak
    // pernah ikut ter-update.
    let selectedId = $state(null);
    const selected = $derived(admin.proposals.find((p) => p.id === selectedId));
    let loading = $state(true);

    onMount(async () => {
        await admin.loadProposals();
        loading = false;
    });

    const COLUMNS = [
        { key: 'id', label: 'PROPOSAL' },
        { key: 'title', label: 'JENIS' },
        { key: 'signatures', label: 'TANDA TANGAN' },
        { key: 'status', label: 'STATUS', sortable: true },
    ];

    function signatureCount(p) {
        return `${p.council.filter((m) => m.signed).length}/${p.totalCouncil}`;
    }
</script>

<div class="dma-page">
    {#if selected}
        <CeremonyDetail proposal={selected} {ctx} {admin} on:back={() => (selectedId = null)} />
    {:else}
        <h2 class="dma-page-title">Proposal aktif</h2>
        {#if loading}
            <p class="dma-order-hint">Memuat proposal…</p>
        {:else if admin.proposals.length === 0}
            <EmptyState icon="key-round" title="Tidak ada proposal root aktif" description="Governance root jarang berjalan. Ajukan operasi di tab Root Council hanya saat benar-benar perlu." />
        {:else}
            <div class="dma-grid-wrap">
                <DataGrid columns={COLUMNS} rows={admin.proposals}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'id'}
                            <button type="button" class="dma-link" on:click={() => (selectedId = row.id)}>{row.id.slice(0, 8)}…</button>
                        {:else if column.key === 'signatures'}
                            {signatureCount(row)}
                        {:else if column.key === 'status'}
                            <StatusText state={statusState('proposal', row.status)} text={statusLabel('proposal', row.status)} />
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
        .dma-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); display: flex; align-items: baseline; gap: var(--dlabsos-space-3); }
        .dma-order-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dma-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
        .dma-link { border: none; background: transparent; color: var(--dlabsos-blue); cursor: pointer; padding: 0; font-size: inherit; }
        .dma-link:hover { text-decoration: underline; }
    }
</style>
