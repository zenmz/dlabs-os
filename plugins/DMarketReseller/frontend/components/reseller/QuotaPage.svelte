<!--
  QuotaPage — kuota efektif + riwayat top-up (menggantikan QuotaTopup lama).

  Tombol "Minta Top-up" DIHAPUS, bukan dipindah: tak ada protokol permintaan
  top-up dari reseller ke admin. Top-up adalah AuthorityEvent yang DITERBITKAN
  admin (`GovernanceIssuanceService::topup`), dan admin ada di mesin lain —
  channel permintaannya harus lewat mailbox P2P yang belum dibangun. Tombol
  yang cuma menambah baris "pending" lokal akan berbohong soal ada-tidaknya
  permintaan yang benar-benar terkirim.
-->
<script>
    import { Card, Meter, DataGrid, EmptyState, Muted } from '@dlabsos/ui';
    import { useDmarketReseller } from '../../context.js';
    import { formatDate } from '../../store/reseller.svelte.js';

    const { reseller } = useDmarketReseller();

    // RUNES: `$:` di komponen tanpa prop tak melacak store sama sekali → kuota beku di nilai
    // saat mount (cert baru terisi sesudah fetch, dan berubah tiap ganti cert aktif).
    const cert = $derived(reseller.cert);
    const topups = $derived(cert?.topups ?? []);
    const pct = $derived(cert && cert.effective_quota ? Math.round((cert.used / cert.effective_quota) * 100) : 0);

    const COLUMNS = [
        { key: 'additional_quota', label: 'JUMLAH' },
        { key: 'reason_code', label: 'ALASAN' },
        { key: 'issued_at', label: 'TANGGAL' },
        { key: 'topup_id', label: 'ID' },
    ];
</script>

<div class="dmr-page">
    <h2 class="dmr-page-title">◷ Kuota</h2>

    {#if !cert}
        <EmptyState icon="gauge" title="Belum ada cert" description="Kuota baru bisa dihitung setelah ResellerCert-mu tiba di forest governance." />
    {:else}
        <Card title="Kuota Penerbitan">
            <div class="dmr-quota-row">
                <span class="dmr-quota-label">terpakai (issue_counter)</span>
                <span class="dmr-quota-num">{cert.used} / {cert.effective_quota}</span>
                <Meter value={cert.used} max={cert.effective_quota} warnAt={70} dangerAt={90} />
            </div>
            <p class="dmr-hint">
                effective_quota = base_quota {cert.base_quota} + Σ top-up {cert.effective_quota - cert.base_quota}
                = <strong>{cert.effective_quota}</strong> · terpakai {pct}% · sisa {cert.remaining}
            </p>
            <p class="dmr-hint">
                Satu penerbitan lisensi = 1 kuota, apa pun produknya. Renew, migrate, dan revoke TIDAK
                menambah maupun mengembalikan kuota.
            </p>
        </Card>

        <Card title="Riwayat Top-up">
            {#if topups.length === 0}
                <Muted>Belum ada top-up. Top-up diterbitkan admin sebagai AuthorityEvent — hubungi admin di luar aplikasi ini kalau kuota menipis.</Muted>
            {:else}
                <DataGrid columns={COLUMNS} rows={topups}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'issued_at'}
                            {formatDate(row.issued_at)}
                        {:else if column.key === 'additional_quota'}
                            +{row.additional_quota}
                        {:else if column.key === 'topup_id'}
                            <code class="dmr-mono">{(row.topup_id ?? '').slice(0, 12)}…</code>
                        {:else}
                            {row[column.key] ?? '—'}
                        {/if}
                    </svelte:fragment>
                </DataGrid>
            {/if}
        </Card>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dmr-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dmr-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmr-quota-row { display: flex; align-items: center; gap: var(--dlabsos-space-2); margin-bottom: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dmr-quota-label { flex: 1; }
        .dmr-quota-num { flex: 0 0 5rem; text-align: right; color: var(--dlabsos-text-muted); }
        .dmr-hint { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); margin: 0 0 var(--dlabsos-space-2); }
        .dmr-mono { font-size: var(--dlabsos-fs-xs); }
    }
</style>
