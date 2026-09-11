<!--
  ReleasePublishing — daftar PackageRelease NYATA dari forest package lokal
  (bukan seed mock). "+ Release" & klik baris buka ReleaseForm/ReleaseDetail.
-->
<script>
    import { onMount } from 'svelte';
    import { Toolbar, Button, DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { useDmarketReleasePublishing } from '../context.js';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import { formatSize, releaseState } from '../store/release-publishing.svelte.js';
    import ReleaseForm from './ReleaseForm.svelte';
    import ReleaseDetail from './ReleaseDetail.svelte';

    const { ctx, admin } = useDmarketReleasePublishing();

    let selected = $state(null);

    const COLUMNS = [
        { key: 'productId', label: 'PRODUK' },
        { key: 'version', label: 'VERSI' },
        { key: 'platform', label: 'PLATFORM' },
        { key: 'artifactHash', label: 'SHA256' },
        { key: 'artifactSize', label: 'UKURAN' },
        { key: 'state', label: 'STATUS', sortable: true },
    ];

    onMount(() => admin.load());

    function openForm() {
        ctx.ui.dialog({ title: 'Release baru', component: ReleaseForm, props: { admin, ctx } });
    }

    // Baris terpilih dibaca ulang dari store (simpan ID, bukan objeknya) supaya
    // detail ikut segar setelah withdraw — store me-reload seluruh daftar dan
    // objek lama jadi basi.
    // RUNES: dgn `$:`, `admin.releases` tak terlacak (store datang dari context, bukan prop) →
    // panel detail memegang objek basi sesudah publish/refresh sampai user memilih ulang.
    const current = $derived(selected ? admin.releases.find((r) => r.id === selected) ?? null : null);
</script>

<div class="dma-page">
    {#if current}
        <ReleaseDetail release={current} {ctx} {admin} on:back={() => (selected = null)} />
    {:else}
        <h2 class="dma-page-title">⬒ Publikasi Release</h2>

        <Toolbar>
            <span class="dma-hint">
                {admin.releases.length} release · {admin.summary.releases_quarantined ?? 0} quarantined
            </span>
            <svelte:fragment slot="end">
                <Button on:click={() => admin.load()}>Muat ulang</Button>
                <Button variant="primary" icon="plus" on:click={openForm}>Release</Button>
            </svelte:fragment>
        </Toolbar>

        {#if admin.releases.length === 0}
            <EmptyState
                icon="upload"
                title="Belum ada release"
                description="Pilih artifact hasil plugin:pack/widget:pack, lalu tanda tangani dengan release signer."
            >
                <svelte:fragment slot="action">
                    <Button variant="primary" icon="plus" on:click={openForm}>Release</Button>
                </svelte:fragment>
            </EmptyState>
        {:else}
            <div class="dma-grid-wrap">
                <DataGrid columns={COLUMNS} rows={admin.releases}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'productId'}
                            <button type="button" class="dma-link" on:click={() => (selected = row.id)}>{row.productId}</button>
                        {:else if column.key === 'state'}
                            <StatusText state={statusState('release', releaseState(row))} text={statusLabel('release', releaseState(row))} />
                        {:else if column.key === 'artifactHash'}
                            <code class="dma-hash">{row.artifactHash.slice(0, 12)}…</code>
                        {:else if column.key === 'artifactSize'}
                            {formatSize(row.artifactSize)}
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
        .dma-hash { font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
    }
</style>
