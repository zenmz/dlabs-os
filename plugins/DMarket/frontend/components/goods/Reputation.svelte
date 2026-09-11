<!--
  Reputation — kesaksian transaksi & skor.

  Tiga hal yang WAJIB tetap terbaca di layar ini, dan bukan sekadar kesopanan:
  skornya LOKAL (node lain bisa melihat angka lain untuk orang yang sama), reputasi
  BUKAN jaminan, dan ketiadaan skor BUKAN tanda buruk — menampilkannya seperti
  peringatan akan mengunci penjual baru selamanya.
-->
<script>
    import { Toolbar, Button, Input, DataGrid, EmptyState, Badge } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import UnlockSignerDialog from '@dlabsos/kernel/components/dmarket/UnlockSignerDialog.svelte';

    const { ctx, goods } = useDmarket();

    let subject = $state('');
    let score = $state(null);

    const COLUMNS = [
        { key: 'receipt_id', label: 'KESAKSIAN' },
        { key: 'status', label: 'STATUS' },
        { key: 'outcome', label: 'HASIL' },
        { key: 'rating', label: 'NILAI' },
        { key: 'witness_endpoint_id', label: 'PENYAKSI' },
        { key: 'action', label: '' },
    ];

    const STATUS_TEXT = {
        penuh: 'diakui kedua pihak',
        klaim: 'klaim sepihak',
        menggantung: 'tak ditanggapi',
    };

    async function lookUp() {
        if (!subject.trim()) return;
        score = await goods.reputationOf(subject.trim());
        goods.loadReceipts(subject.trim());
    }

    function countersign(row) {
        const signer = { unlocked: false, unlocking: false };
        ctx.ui.dialog({
            title: 'Akui Kesaksian',
            component: UnlockSignerDialog,
            props: {
                signer,
                description: 'Yang kamu tandatangani adalah bahwa transaksinya memang terjadi — bukan persetujuan atas nilainya.',
                onUnlock: async (passphrase) => {
                    signer.unlocking = true;
                    await goods.countersignReceipt(row.receipt_id, { as: row.role === 'buyer' ? 'seller' : 'buyer', passphrase });
                    signer.unlocking = false;
                },
            },
        });
    }
</script>

<div class="dm-rep">
    <h2 class="dm-rep-title">Reputasi</h2>

    <!-- Komponen runes-mode: atribut `onsubmit`, bukan direktif `on:submit`
     (+modifier) yang sudah deprecated di Svelte 5. -->
    <form class="dm-rep-search" onsubmit={(e) => { e.preventDefault(); lookUp(); }}>
        <Toolbar>
            <Input bind:value={subject} placeholder="endpoint_id penjual/pembeli" />
            <svelte:fragment slot="end">
                <Button type="submit" variant="primary" size="sm" disabled={!subject.trim()}>Lihat skor</Button>
                <Button type="button" variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Muat ulang" on:click={() => goods.loadReceipts()} />
            </svelte:fragment>
        </Toolbar>
    </form>

    {#if score}
        <div class="dm-rep-score">
            {#if score.has_score}
                <p class="dm-rep-value">{score.score > 0 ? '+' : ''}{score.score.toFixed(2)}</p>
                <p class="dm-rep-detail">{score.full} kesaksian penuh dari {score.witnesses} penyaksi</p>
            {:else}
                <p class="dm-rep-value">—</p>
                <p class="dm-rep-detail">{score.absence_is_not_bad}</p>
            {/if}
            {#if score.claims > 0}
                <p class="dm-rep-detail">
                    {score.claims} klaim sepihak (tak dihitung){score.unanswered > 0 ? ` — ${score.unanswered} menggantung tanpa ditanggapi` : ''}
                </p>
            {/if}
            <p class="dm-rep-caveat">{score.caveat}</p>
        </div>
    {/if}

    {#if goods.receipts.length === 0}
        <EmptyState
            icon="scroll-text"
            title="Belum ada kesaksian"
            description="Kesaksian lahir dari pesanan yang sudah berujung — diterima atau bersengketa."
        />
    {:else}
        <div class="dm-rep-grid">
            <DataGrid columns={COLUMNS} rows={goods.receipts}>
                <svelte:fragment slot="cell" let:row let:column>
                    {#if column.key === 'receipt_id'}
                        {row.receipt_id.slice(0, 8)}…
                    {:else if column.key === 'status'}
                        <Badge text={STATUS_TEXT[row.status] ?? row.status} />
                    {:else if column.key === 'witness_endpoint_id'}
                        {row.witness_endpoint_id.slice(0, 10)}…
                    {:else if column.key === 'rating'}
                        {row.rating ?? '—'}
                    {:else if column.key === 'action'}
                        {#if row.about_me && row.status !== 'penuh'}
                            <Button variant="secondary" size="sm" on:click={() => countersign(row)}>Akui</Button>
                        {/if}
                    {:else}
                        {row[column.key]}
                    {/if}
                </svelte:fragment>
            </DataGrid>
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dm-rep { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-rep-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        /* margin:0 — sebagian UA stylesheet memberi <form> margin bawaan; nol-kan supaya layout tak geser. */
        .dm-rep-search { margin: 0; }
        .dm-rep-score { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); padding: var(--dlabsos-space-3); border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); }
        .dm-rep-value { margin: 0; font-size: var(--dlabsos-fs-xl, 1.5rem); font-weight: 700; color: var(--dlabsos-text); font-variant-numeric: tabular-nums; }
        .dm-rep-detail,
        .dm-rep-caveat { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-rep-grid { flex: 1; min-height: 0; overflow: auto; }
    }
</style>
