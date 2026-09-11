<!--
  MyLicenses — License Center. Bukan sekadar tabel entitlement aktif:

  (1) lisensi TIDAK aktif — dicabut/kedaluwarsa/dikarantina — tetap ditampilkan
      beserta alasannya, supaya lisensi yang berhenti berlaku tidak "hilang"
      tanpa penjelasan;
  (2) masa coba yang sedang berjalan (belum punya baris entitlement sama sekali);
  (3) kesegaran forest — kapan terakhir kali data lisensi bergerak, dan apakah
      ada percabangan (fork) yang menuntut audit.

  Kartu "Kesiapan gerbang core" menjawab tanpa harus mencoba menyalakan gerbangnya:
  kalau `licensing.core_gate` dinyalakan hari ini, apa yang tertutup, dan sudah
  berapa hari keadaan lisensi tercatat sehat. Gerbangnya sendiri masih mati —
  kartu ini pengamatan, bukan peringatan.

  Kesegaran di sini INDIKATOR, bukan gerbang: lisensi yang pernah terverifikasi
  tetap jalan offline (docs .../50-runtime-enforcement.md §"Cache dan offline").
  Ditulis runes karena seluruh isinya keadaan yang berubah async.
-->
<script>
    import { Button, DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';

    const { store } = useDmarket();

    const COLUMNS = [
        { key: 'license_id', label: 'LISENSI' },
        { key: 'product_id', label: 'PRODUK' },
        { key: 'kind', label: 'KIND' },
        { key: 'state', label: 'STATUS' },
        { key: 'reason_code', label: 'ALASAN' },
    ];

    // Sentinel dari LicenseFold: pencabutan yang dikenali dari event publik,
    // alasan aslinya ada di payload privat yang belum tiba.
    const REASON_LABELS = {
        'revoked-feed-only': 'dicabut penerbit (alasan menyusul)',
    };

    const TRIAL_COLUMNS = [
        { key: 'product_id', label: 'PRODUK' },
        { key: 'state', label: 'STATUS' },
        { key: 'days_left', label: 'SISA' },
    ];

    const freshness = $derived(store.freshness);
    const gate = $derived(store.gateReadiness);
    const trials = $derived(store.trials ?? []);
    const kosong = $derived(store.licenses.length === 0 && trials.length === 0);

    function umur(detik) {
        if (detik === null || detik === undefined) return 'belum pernah';
        if (detik < 3600) return `${Math.max(1, Math.round(detik / 60))} menit lalu`;
        if (detik < 86400) return `${Math.round(detik / 3600)} jam lalu`;
        return `${Math.round(detik / 86400)} hari lalu`;
    }

    function dampakLabel(g) {
        const p = g.would_block?.plugins?.length ?? 0;
        const w = g.would_block?.widgets?.length ?? 0;

        return `${p} plugin + ${w} widget`;
    }

    function refresh() {
        store.loadLicenses();
    }
</script>

<div class="dm-licenses-page">
    <div class="dm-licenses-header">
        <h2 class="dm-licenses-title">⛨ Lisensi Saya</h2>
        <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Refresh" on:click={refresh} />
    </div>

    {#if freshness}
        <div class="dm-freshness" class:dm-freshness-warn={freshness.stale || freshness.forked}>
            <span>Sinkronisasi mesh terakhir: <strong>{umur(freshness.age_seconds)}</strong></span>
            {#if freshness.stale}
                <span class="dm-freshness-note">
                    Data lisensi belum diperbarui — lisensi yang sudah aktif tetap berlaku, tapi pencabutan
                    yang terjadi di luar sana mungkin belum sampai ke sini.
                </span>
            {/if}
            {#if freshness.forked}
                <span class="dm-freshness-note">
                    ⚠ Percabangan riwayat terdeteksi ({freshness.forked_issuers.length} issuer,
                    {freshness.forked_authorities.length} authority) — butuh audit, bukan sekadar refresh.
                </span>
            {/if}
        </div>
    {/if}

    {#if gate}
        <details class="dm-gate">
            <summary class="dm-gate-summary">
                <span>Kesiapan gerbang core: <strong>{gate.armed ? 'AKTIF' : 'belum dinyalakan'}</strong></span>
                <span class="dm-gate-note">
                    {gate.healthy_streak_days} hari berturut tercatat sehat dari {gate.observed_days} hari diamati
                </span>
            </summary>
            <div class="dm-gate-body">
                <p class="dm-gate-note">
                    Kalau dinyalakan hari ini: <strong>{dampakLabel(gate)}</strong> tertutup sampai ada
                    entitlement <code>dlabsos-core</code>. Permukaan pemulihan (DMarket, DSystem, DChat, …)
                    tetap terbuka — itu jalan keluarnya.
                </p>
                {#if gate.would_block?.widgets?.length > 0}
                    <p class="dm-gate-note">
                        Widget yang tertutup: {gate.would_block.widgets.join(', ')} — seluruh rail berubah jadi
                        gerbang, bukan cuma window.
                    </p>
                {/if}
                {#if gate.clock_suspicious}
                    <p class="dm-gate-note">⚠ Jam mesin pernah terlihat mundur — masa coba memakai jam tertinggi yang pernah dilihat.</p>
                {/if}
                {#if gate.stale || gate.forked}
                    <p class="dm-gate-note">⚠ Forest belum segar/ada percabangan — selesaikan itu dulu sebelum mengarmir.</p>
                {/if}
            </div>
        </details>
    {/if}

    {#if kosong}
        <EmptyState icon="shield-check" title="Belum ada lisensi" description="Lisensi di device ini muncul di sini setelah order disetujui penjual. Masa coba yang sedang berjalan juga tampil di sini." />
    {:else}
        {#if store.licenses.length > 0}
            <div class="dm-licenses-grid-wrap">
                <DataGrid columns={COLUMNS} rows={store.licenses}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'state'}
                            <StatusText state={statusState('license', row.state)} text={statusLabel('license', row.state)} />
                        {:else if column.key === 'reason_code'}
                            {REASON_LABELS[row.reason_code] ?? row.reason_code ?? '—'}
                        {:else}
                            {row[column.key]}
                        {/if}
                    </svelte:fragment>
                </DataGrid>
            </div>
        {/if}

        {#if trials.length > 0}
            <h3 class="dm-licenses-subtitle">Masa coba</h3>
            <div class="dm-licenses-grid-wrap">
                <DataGrid columns={TRIAL_COLUMNS} rows={trials}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'state'}
                            <StatusText state={statusState('license', row.state)} text={statusLabel('license', row.state)} />
                        {:else if column.key === 'days_left'}
                            {row.days_left === null ? '—' : `${row.days_left} hari`}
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
        .dm-licenses-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-licenses-header { display: flex; align-items: center; justify-content: space-between; }
        .dm-licenses-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dm-licenses-subtitle { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-licenses-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
        .dm-freshness {
            display: flex; flex-direction: column; gap: var(--dlabsos-space-1);
            padding: var(--dlabsos-space-2); border-radius: var(--dlabsos-radius-md);
            border: 1px solid var(--dlabsos-divider); font-size: var(--dlabsos-fs-xs);
        }
        .dm-freshness-warn { border-color: var(--dlabsos-warn); }
        .dm-freshness-note { color: var(--dlabsos-text-muted); }
        .dm-gate {
            padding: var(--dlabsos-space-2); border-radius: var(--dlabsos-radius-md);
            border: 1px solid var(--dlabsos-divider); font-size: var(--dlabsos-fs-xs);
        }
        .dm-gate-summary { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); cursor: pointer; }
        .dm-gate-body { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin-top: var(--dlabsos-space-2); }
        .dm-gate-note { margin: 0; color: var(--dlabsos-text-muted); }
    }
</style>
