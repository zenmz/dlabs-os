<!--
  RequestQueue — Fase 2 "Antrean". Daftar semua SigningRequest + toolbar filter
  status/cari/refresh, klik baris buka RequestDetail (tinjau + terbitkan, atau
  lihat hasil/error). Pola sama ProposalList.svelte di dmarket-governance
  (selectedId, bukan objek proposal langsung, supaya detail selalu ikut update
  dari `ops.requests`).
-->
<script>
    import { onMount } from 'svelte';
    import { DataGrid, StatusText, EmptyState, SegmentedControl, Input, Button, Skeleton } from '@dlabsos/ui';
    import { useDmarketOps } from '../context.js';
    import { statusState, statusLabel } from '../lib/status.js';
    import RequestDetail from './RequestDetail.svelte';

    // onAjukan(prefill?) — pindah ke tab "Ajukan"; prefill diteruskan apa
    // adanya (null = kosong, atau objek SigningRequest gagal utk "Ajukan Ulang").
    // $props() (bukan `export let`) — file ini sudah pakai $state/$derived,
    // Svelte 5 tak izinkan campur `export let` dgn rune apa pun di file yang sama.
    let { onAjukan = (prefill) => {} } = $props();

    const { ops } = useDmarketOps();

    let selectedId = $state(null);
    const selected = $derived(ops.requests.find((r) => r.request_id === selectedId));
    let loading = $state(true);
    let refreshing = $state(false);
    let statusFilter = $state('all');
    let search = $state('');

    onMount(async () => {
        await ops.loadRequests();
        loading = false;
    });

    async function refresh() {
        refreshing = true;
        await ops.loadRequests();
        refreshing = false;
    }

    const COLUMNS = [
        { key: 'cert_id', label: 'CERT_ID' },
        // Antrean menampung beberapa cert type sekaligus — tanpa kolom ini
        // pengaju reseller & release-signer tak bisa dibedakan sekilas.
        { key: 'cert_type', label: 'TIPE' },
        { key: 'holder_label', label: 'CATATAN' },
        { key: 'created_at', label: 'DIAJUKAN' },
        { key: 'status', label: 'STATUS', sortable: true },
    ];

    // Pemisah titik-tengah, bukan spasi — label segment di-nowrap (lihat
    // .dmo-filters di <style>), jadi "Semua 6" tak lagi pecah jadi dua baris
    // dan tinggi segmented control tetap sejajar dgn kolom search di sebelahnya.
    const FILTER_OPTIONS = $derived([
        { value: 'all', label: `Semua · ${ops.requests.length}` },
        { value: 'pending', label: `Menunggu · ${ops.requests.filter((r) => r.status === 'pending').length}` },
        { value: 'issued', label: `Terbit · ${ops.requests.filter((r) => r.status === 'issued').length}` },
        { value: 'failed', label: `Gagal · ${ops.requests.filter((r) => r.status === 'failed').length}` },
    ]);

    const filteredRows = $derived(
        ops.requests
            .filter((r) => statusFilter === 'all' || r.status === statusFilter)
            .filter((r) => {
                if (!search.trim()) return true;
                const q = search.trim().toLowerCase();
                return r.cert_id.toLowerCase().includes(q) || (r.holder_label ?? '').toLowerCase().includes(q);
            })
    );

    function formatDate(iso) {
        return new Date(iso).toLocaleString('id-ID', { dateStyle: 'medium', timeStyle: 'short' });
    }

    function retry(request) {
        selectedId = null;
        onAjukan(request);
    }
</script>

<div class="dmo-page">
    {#if selected}
        <RequestDetail request={selected} on:back={() => (selectedId = null)} on:retry={(e) => retry(e.detail)} />
    {:else}
        <div class="dmo-head">
            <div>
                <h2 class="dmo-page-title">Antrean Signing Request</h2>
                <p class="dmo-hint">Request cert operational-signer dari mesin ini.</p>
            </div>
            <div class="dmo-head-actions">
                <Button iconOnly icon="rotate-cw" loading={refreshing} on:click={refresh} aria-label="Muat ulang" />
                <Button variant="primary" icon="plus" on:click={() => onAjukan()}>Ajukan</Button>
            </div>
        </div>

        <div class="dmo-filters">
            <SegmentedControl options={FILTER_OPTIONS} bind:value={statusFilter} />
            <div class="dmo-search">
                <Input size="sm" icon="search" bind:value={search} placeholder="Cari cert_id / catatan…" />
            </div>
        </div>

        {#if loading}
            <div class="dmo-skeleton-wrap">
                {#each Array(4) as _}
                    <Skeleton height="2.5rem" />
                {/each}
            </div>
        {:else if ops.requests.length === 0}
            <EmptyState icon="list-checks" title="Belum ada request" description="Ajukan yang pertama lewat tombol di atas.">
                <svelte:fragment slot="action">
                    <Button variant="primary" on:click={() => onAjukan()}>Ajukan Request</Button>
                </svelte:fragment>
            </EmptyState>
        {:else if filteredRows.length === 0}
            <EmptyState compact>Tak ada request yang cocok dengan filter/pencarian.</EmptyState>
        {:else}
            <div class="dmo-grid">
                <DataGrid columns={COLUMNS} rows={filteredRows}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'cert_id'}
                            <button type="button" class="dmo-link" on:click={() => (selectedId = row.request_id)}>{row.cert_id}</button>
                        {:else if column.key === 'holder_label'}
                            {row.holder_label ?? '—'}
                        {:else if column.key === 'created_at'}
                            {formatDate(row.created_at)}
                        {:else if column.key === 'status'}
                            <StatusText state={statusState(row.status)} text={statusLabel(row.status)} />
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
        .dmo-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dmo-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmo-hint { margin: 0 0 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }

        /* Judul + aksi satu baris; aksi tak ikut menyusut — search width:100%
           akan menggencet Button ikon di baris yang sama tanpa flex-shrink:0. */
        .dmo-head { display: flex; align-items: flex-start; justify-content: space-between; gap: var(--dlabsos-space-3); }
        .dmo-head > div:first-child { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); }
        .dmo-head-actions { display: flex; align-items: center; gap: var(--dlabsos-space-2); flex-shrink: 0; }

        /* Baris filter+cari sendiri, persis di atas tabel. */
        .dmo-filters { display: flex; align-items: center; justify-content: space-between; gap: var(--dlabsos-space-3); flex-wrap: wrap; }
        .dmo-filters :global(.dlabsos-segment) { white-space: nowrap; }
        .dmo-search { width: 16rem; flex-shrink: 0; }

        /* DataGrid sudah bawa border+radius sendiri (.dlabsos-datagrid-wrap) —
           JANGAN dibungkus Card/kotak lain, bordernya bakal bertumpuk. */
        .dmo-grid { flex: 1; min-height: 0; overflow: auto; }

        .dmo-skeleton-wrap { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); }
        .dmo-link { border: none; background: transparent; color: var(--dlabsos-blue); cursor: pointer; padding: 0; font-size: inherit; }
        .dmo-link:hover { text-decoration: underline; }
    }
</style>
