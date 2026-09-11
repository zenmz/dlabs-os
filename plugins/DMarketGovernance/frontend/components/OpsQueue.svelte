<!--
  OpsQueue — daftar signing-request DMarketOps yang perlu (atau sudah)
  ditandatangani Root Council. Cross-plugin fetch (lib/opsApi.js) — kalau
  DMarketOps belum terpasang/gagal diakses, tampilkan Alert, bukan crash.
  Klik baris -> OpsRequestDetail (form root_signers, tanda tangan di sini).
-->
<script>
    import { onMount } from 'svelte';
    import { DataGrid, StatusText, EmptyState, Alert } from '@dlabsos/ui';
    import { listOpsRequests } from '../lib/opsApi.js';
    import OpsRequestDetail from './OpsRequestDetail.svelte';

    let { focusRequestId = null } = $props();

    let requests = $state([]);
    let selectedId = $state(focusRequestId);
    const selected = $derived(requests.find((r) => r.request_id === selectedId));
    let loading = $state(true);
    let loadError = $state('');

    async function load() {
        loading = true;
        loadError = '';
        try {
            requests = await listOpsRequests();
        } catch (e) {
            loadError = e.message;
        } finally {
            loading = false;
        }
    }

    onMount(load);

    const STATE = { pending: 'warn', issued: 'success', failed: 'danger' };
    const LABEL = { pending: '◔ Menunggu tinjau', issued: '✓ Diterbitkan', failed: '✕ Gagal' };

    const COLUMNS = [
        { key: 'cert_id', label: 'CERT_ID' },
        // Root Council menandatangani tiga jenis cert dari antrean yang sama —
        // tipe wajib terlihat di daftar, bukan cuma setelah baris dibuka.
        { key: 'cert_type', label: 'TIPE' },
        { key: 'holder_pubkey', label: 'HOLDER_PUBKEY' },
        { key: 'status', label: 'STATUS', sortable: true },
    ];
</script>

<div class="dmg-page">
    {#if selected}
        <OpsRequestDetail
            request={selected}
            on:back={() => (selectedId = null)}
            on:updated={(e) => {
                if (e.detail) requests = requests.map((r) => (r.request_id === e.detail.request_id ? e.detail : r));
                else load();
            }}
        />
    {:else}
        <h2 class="dmg-page-title">Antrean Ops</h2>
        <p class="dmg-hint">Signing request cert (operational-signer, reseller, release-signer) dari DMarket Ops — tanda tangan Root Council dilakukan di sini.</p>

        {#if loadError}
            <Alert variant="info" title="DMarket Ops tidak tersedia">{loadError}</Alert>
        {:else if loading}
            <p class="dmg-hint">Memuat…</p>
        {:else if requests.length === 0}
            <EmptyState icon="inbox" title="Tidak ada signing request" description="Ops belum mengajukan permintaan key operational signer." />
        {:else}
            <div class="dmg-grid-wrap">
                <DataGrid columns={COLUMNS} rows={requests}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'cert_id'}
                            <button type="button" class="dmg-link" on:click={() => (selectedId = row.request_id)}>{row.cert_id}</button>
                        {:else if column.key === 'holder_pubkey'}
                            <code class="dmg-pubkey">{row.holder_pubkey?.slice(0, 16)}…</code>
                        {:else if column.key === 'status'}
                            <StatusText state={STATE[row.status] ?? 'neutral'} text={LABEL[row.status] ?? row.status} />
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
        .dmg-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dmg-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmg-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dmg-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
        .dmg-link { border: none; background: transparent; color: var(--dlabsos-blue); cursor: pointer; padding: 0; font-size: inherit; }
        .dmg-link:hover { text-decoration: underline; }
        .dmg-pubkey { font-size: var(--dlabsos-fs-xs); }
    }
</style>
