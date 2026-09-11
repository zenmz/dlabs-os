<!--
  PackagesPage — "Paket & Instalasi".

  Lisensi memberi HAK PAKAI; halaman ini soal BYTE-nya. Dua keadaan itu sengaja
  dipisah di layar: lisensi aktif sementara byte belum sampai adalah hal normal
  (penjual sedang offline), bukan kesalahan yang perlu ditampilkan merah.

  RUNES, bukan legacy: seluruh isi halaman ini adalah nilai yang berubah async
  (byte menyusul lewat antrean, rebuild berjalan di worker). Komponen legacy yang
  membaca store akan membeku di keadaan awal — lihat
  docs/00-reference/50-workspace/80-svelte-legacy-reactivity.md.

  TIDAK ada tombol Jeda/Batal dan progress persen seperti di mockup: kernel blob
  tak punya resume, dan `POST /blobs/pull` satu panggilan blocking tanpa progress
  per-permintaan. Tombol jeda yang tak benar-benar menjeda lebih menyesatkan
  daripada tak ada tombol.
-->
<script>
    import { onMount } from 'svelte';
    import { Button, Card, EmptyState, Muted, StatusText } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';

    const { ctx, store } = useDmarket();

    // Yang disimpan cuma PENUNJUK (product_id), bukan salinan barisnya. Menyimpan
    // objek barisnya membuat panel membeku di data lama begitu daftar dimuat ulang:
    // sesudah "Tarik byte" berhasil, `byte_ready` dan daftar `attempts` di panel
    // masih menunjukkan keadaan sebelum penarikan sampai baris itu diklik lagi.
    let selectedId = $state(null);

    /** release_id yang detail-nya BENAR-BENAR sedang tersimpan di store. */
    let detailUntuk = $state(null);

    const rows = $derived(
        store.packages.map((p) => ({
            ...p,
            release_id: p.release?.release_id ?? null,
            version: p.release?.version ?? '—',
            size: fmtSize(p.release?.artifact_size),
        })),
    );

    const selected = $derived(rows.find((r) => r.product_id === selectedId) ?? null);

    // Detail hanya dipakai kalau ia memang milik baris yang sedang terpilih.
    const detail = $derived(detailUntuk && detailUntuk === selected?.release_id ? store.packageDetail : null);
    const busy = $derived(store.packageBusy);
    const rebuild = $derived(store.rebuild);

    function fmtSize(bytes) {
        if (!bytes) return '—';
        const mb = bytes / (1024 * 1024);
        return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(bytes / 1024)} KB`;
    }

    /**
     * Status baris — urutannya menentukan mana yang menang: penarikan penerbit
     * mengalahkan apa pun, lalu ketiadaan release, baru keadaan byte.
     */
    function rowStatus(p) {
        if (p.withdrawn) return { state: 'danger', text: 'ditarik penerbit' };
        if (!p.has_release) return { state: 'neutral', text: 'belum ada release' };
        if (p.byte_ready) return { state: 'success', text: 'byte siap' };
        if (p.delivery?.state === 'failed') return { state: 'warn', text: 'byte belum didapat' };
        return { state: 'neutral', text: 'menunggu byte' };
    }

    // Penjaga urutan: klik cepat A lalu B bisa membuat respons A mendarat SESUDAH B,
    // sehingga panel verifikasi menampilkan A sementara tombol Install mengirim B —
    // user memasang paket yang panel verifikasinya belum pernah ia lihat. Respons yang
    // bukan milik permintaan terakhir dibuang.
    let permintaanTerakhir = 0;

    async function select(row) {
        selectedId = row.product_id;
        if (!row.release_id) return;

        const nomor = ++permintaanTerakhir;
        const hasil = await store.loadPackageDetail(row.release_id);
        if (nomor !== permintaanTerakhir) return;

        detailUntuk = hasil ? row.release_id : null;
    }

    function refresh() {
        store.loadPackages();
        store.loadRebuild();
        if (selected?.release_id) select(selected);
    }

    async function fetchBytes() {
        if (!selected?.release_id) return;
        await store.fetchPackage(selected.release_id);
    }

    async function install() {
        if (!selected?.release_id) return;

        const ok = await ctx.ui.confirm({
            message:
                `Pasang ${selected.product_id} ${selected.version}? Signature & hash sudah terverifikasi. ` +
                'Paket dipasang lewat transaksi installer (staging + rename atomik), lalu asset di-build ulang.',
            confirmLabel: 'Install',
        });
        if (!ok) return;

        await store.installPackage(selected.release_id);
        refresh();
    }

    onMount(() => {
        store.loadPackages();
        store.loadRebuild();

        // Status rebuild ditulis job di worker, jadi satu kali baca tak cukup: tanpa
        // ini kartunya berhenti di "Menunggu worker…" selamanya (status `queued`
        // ditulis SEBELUM dispatch), dan rebuild yang dipicu dari DSystem tak terlihat
        // sama sekali kalau halaman ini baru dibuka.
        const jam = setInterval(() => {
            if (['queued', 'running'].includes(store.rebuild?.state)) store.loadRebuild();
        }, 2000);

        return () => clearInterval(jam);
    });
</script>

<div class="dm-pkg-page">
    <div class="dm-pkg-head">
        <h2 class="dm-pkg-title">⬒ Paket &amp; Instalasi</h2>
        <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Muat ulang" on:click={refresh} />
    </div>

    {#if rebuild && ['queued', 'running'].includes(rebuild.state)}
        <Card title="Menerapkan perubahan">
            <Muted text={`${rebuild.step ?? 'Menunggu worker…'} (${rebuild.index ?? 0}/${rebuild.total ?? 0})`} />
        </Card>
    {/if}

    {#if rows.length === 0}
        <EmptyState
            icon="package"
            title="Belum ada paket"
            description="Paket muncul di sini untuk tiap produk yang lisensinya aktif di device ini."
        />
    {:else}
        <!-- Daftar tombol, bukan <DataGrid>: barisnya harus bisa diklik untuk
             membuka panel verifikasi, dan DataGrid tak punya event baris. -->
        <div class="dm-pkg-list">
            <div class="dm-pkg-row dm-pkg-head-row">
                <span>PRODUK</span><span>VERSI</span><span>UKURAN</span><span>STATUS</span>
            </div>
            {#each rows as row (row.product_id)}
                <button
                    type="button"
                    class="dm-pkg-row"
                    class:is-selected={selectedId === row.product_id}
                    on:click={() => select(row)}
                >
                    <span>{row.product_id}</span>
                    <span>{row.version}</span>
                    <span>{row.size}</span>
                    <span><StatusText state={rowStatus(row).state} text={rowStatus(row).text} /></span>
                </button>
            {/each}
        </div>
    {/if}

    {#if selected}
        <Card title={`${selected.product_id} ${selected.version}`}>
            {#if !selected.has_release}
                <Muted
                    as="p"
                    text="Belum ada release terverifikasi untuk produk ini yang cocok platform node ini. Metadata release menumpang feed katalog — mungkin belum mendarat."
                />
            {:else}
                <dl class="dm-pkg-facts">
                    <dt>artifact_format</dt>
                    <dd>{detail?.release?.artifact_format ?? selected.release?.artifact_format ?? '—'}</dd>
                    <dt>platform</dt>
                    <dd>{detail?.release?.platform ?? selected.release?.platform ?? '—'}</dd>
                    <dt>artifact_sha256</dt>
                    <dd class="dm-pkg-hash">{selected.release?.artifact_hash ?? '—'}</dd>
                </dl>

                {#if selected.withdrawn}
                    <p class="dm-pkg-warn">⚠ Release ini sudah ditarik penerbitnya — pemasangan baru diblokir.</p>
                {:else if detail?.verified}
                    <p class="dm-pkg-ok">✓ Byte terverifikasi: sha256, signature ReleaseSignerCert, manifest, dan kompatibilitas cocok.</p>
                {:else if detail && !detail.byte_ready}
                    <p class="dm-pkg-wait">◔ Byte belum ada di node ini.</p>
                {:else if detail}
                    <p class="dm-pkg-warn">⚠ Byte ada tapi DITOLAK verifikasi: {detail.verify_reason}</p>
                {/if}

                {#if selected.delivery?.attempts?.length}
                    <ul class="dm-pkg-attempts">
                        {#each selected.delivery.attempts as attempt, i (i)}
                            <li>{attempt}</li>
                        {/each}
                    </ul>
                {/if}

                <div class="dm-pkg-actions">
                    <Button size="sm" disabled={!!busy} on:click={fetchBytes}>
                        {busy === selected.release_id ? 'Menarik…' : 'Tarik byte'}
                    </Button>
                    <Button size="sm" variant="primary" disabled={!detail?.installable || !!busy} on:click={install}>
                        Install
                    </Button>
                </div>
            {/if}
        </Card>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dm-pkg-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-pkg-head { display: flex; align-items: center; justify-content: space-between; }
        .dm-pkg-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dm-pkg-list { border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); overflow: auto; }
        .dm-pkg-row {
            display: grid;
            grid-template-columns: 1fr 7rem 7rem 12rem;
            gap: var(--dlabsos-space-2);
            align-items: center;
            width: 100%;
            text-align: left;
            padding: 0.35rem var(--dlabsos-space-2);
            background: none;
            border: 0;
            border-bottom: 1px solid var(--dlabsos-divider);
            color: inherit;
            font: inherit;
            font-size: var(--dlabsos-fs-xs);
            cursor: pointer;
        }
        .dm-pkg-head-row { color: var(--dlabsos-text-muted); cursor: default; }
        .dm-pkg-row:last-child { border-bottom: 0; }
        .dm-pkg-row.is-selected { background: var(--dlabsos-surface-soft, rgba(127, 127, 127, 0.12)); }
        .dm-pkg-facts { display: grid; grid-template-columns: 10rem 1fr; gap: 0.2rem 0.75rem; margin: 0 0 var(--dlabsos-space-2); font-size: var(--dlabsos-fs-xs); }
        .dm-pkg-facts dt { color: var(--dlabsos-text-muted); }
        .dm-pkg-facts dd { margin: 0; }
        .dm-pkg-hash { font-family: var(--dlabsos-font-mono, monospace); word-break: break-all; }
        .dm-pkg-ok { color: var(--dlabsos-success); font-size: var(--dlabsos-fs-xs); margin: 0 0 var(--dlabsos-space-2); }
        .dm-pkg-warn { color: var(--dlabsos-danger); font-size: var(--dlabsos-fs-xs); margin: 0 0 var(--dlabsos-space-2); }
        .dm-pkg-wait { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); margin: 0 0 var(--dlabsos-space-2); }
        .dm-pkg-attempts { margin: 0 0 var(--dlabsos-space-2); padding-left: 1.1rem; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
        .dm-pkg-actions { display: flex; gap: var(--dlabsos-space-2); }
    }
</style>
