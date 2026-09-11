<!--
  DashboardPage — ringkasan delegasi + kuota + order + lisensi + status signer.
  Kartu bersifat drill-in (dispatch `navigate`), TIDAK mengeksekusi operasi
  privileged sendiri.

  Kuota ditampilkan sebagai SATU angka per cert (base + top-up vs issue_counter),
  bukan jatah per produk — itu memang model yang ditegakkan QuotaVerifier.
  Pembatasan per produk hidup di `product_scope`, bukan di jatah terpisah.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Card, Grid, GridItem, Button, Muted, Meter } from '@dlabsos/ui';
    import { useDmarketReseller } from '../../context.js';
    import { formatDate, licenseState } from '../../store/reseller.svelte.js';

    const { reseller } = useDmarketReseller();
    const dispatch = createEventDispatcher();

    // RUNES ($derived), BUKAN `$:` — komponen ini tak punya prop sama sekali, jadi blok `$:`
    // tak punya dependensi yang dilacak compiler: seluruh angka di bawah akan dihitung SEKALI
    // saat mount lalu beku, padahal `reseller.*` baru terisi setelah load() async selesai
    // (dashboard permanen 0/null). Rune melacak store dgn benar.
    const cert = $derived(reseller.cert);
    const newOrders = $derived(reseller.orders.filter((o) => o.status === 'submitted').length);
    const paymentReported = $derived(reseller.orders.filter((o) => o.status === 'payment_reported').length);
    const lifetimeCount = $derived(reseller.activeLicenses.filter((l) => l.kind === 'lifetime').length);
    const subCount = $derived(reseller.activeLicenses.filter((l) => l.kind === 'subscription').length);
    const quotaPct = $derived(cert && cert.effective_quota ? Math.round((cert.used / cert.effective_quota) * 100) : 0);
    const expiryDays = $derived(cert?.not_after ? Math.round((cert.not_after * 1000 - Date.now()) / 86400000) : null);
    const nearExpiry = $derived(expiryDays !== null && expiryDays <= 30);
    const expiredLicenses = $derived(reseller.licenses.filter((l) => licenseState(l) === 'expired').length);

    function goto(key) {
        dispatch('navigate', key);
    }
</script>

<div class="dmr-dash">
    <div class="dmr-dash-head">
        <h2 class="dmr-dash-title">⌂ Dashboard Reseller</h2>
    </div>

    {#if !reseller.signer.unlocked}
        <div class="dmr-banner">
            <span>⚿ Signer reseller terkunci. Unlock untuk publish offer, approve order, dan mengelola lisensi. Melihat data tetap bisa tanpa unlock.</span>
            <Button variant="primary" size="sm" on:click={() => dispatch('unlock')}>Unlock Signer</Button>
        </div>
    {/if}

    {#if !cert}
        <div class="dmr-banner">
            <span>
                Belum ada ResellerCert yang dikenal di node ini. Buat key lewat "Unlock Signer → Buat Key",
                kirim pubkey-nya ke admin, lalu tunggu cert-nya tiba di forest governance.
            </span>
        </div>
    {:else}
        <Grid cols={2} gap={4}>
            <GridItem span={2}>
                <Card title="Status Delegasi">
                    <dl class="dmr-meta">
                        <div><dt>ResellerCert</dt><dd>{cert.cert_id}{cert.revoked ? ' — ⊘ DICABUT' : ''}</dd></div>
                        <div><dt>Scope produk</dt><dd>{cert.product_scope.join(' · ')}</dd></div>
                        <div><dt>Kind</dt><dd>{cert.allowed_kinds.join(' · ')}{cert.max_subscription_days ? ` (maks ${cert.max_subscription_days} hari)` : ''}</dd></div>
                        <div><dt>Berlaku</dt><dd>{formatDate(cert.not_before)} → {formatDate(cert.not_after)} · root epoch {cert.root_epoch}</dd></div>
                    </dl>
                </Card>
            </GridItem>

            <GridItem span={2}>
                <Card title="Kuota Penerbitan">
                    <div class="dmr-quota-row">
                        <span class="dmr-quota-label">terpakai (issue_counter)</span>
                        <span class="dmr-quota-num">{cert.used} / {cert.effective_quota}</span>
                        <Meter value={cert.used} max={cert.effective_quota} warnAt={70} dangerAt={90} />
                    </div>
                    <p class="dmr-dash-sub">
                        effective_quota = base_quota {cert.base_quota} + Σ top-up {cert.effective_quota - cert.base_quota} = {cert.effective_quota}
                        · sisa {cert.remaining}
                    </p>
                    <Button variant="secondary" size="sm" on:click={() => goto('quota')}>Kuota ▸</Button>
                </Card>
            </GridItem>

            <Card title="Order Pending">
                <p class="dmr-dash-big">{reseller.pendingOrders.length} <Muted>menunggu aksi</Muted></p>
                <p class="dmr-dash-sub">{paymentReported} perlu verifikasi bayar · {newOrders} baru masuk (accept)</p>
                <Button variant="secondary" size="sm" on:click={() => goto('orders')}>Kotak Order ▸</Button>
            </Card>

            <Card title="Offer Aktif">
                <p class="dmr-dash-big">{reseller.offers.length} <Muted>offer</Muted></p>
                <p class="dmr-dash-sub">tanpa offer terverifikasi, buyer tak punya apa pun untuk dipesan</p>
                <Button variant="secondary" size="sm" on:click={() => goto('offers')}>Jual ▸</Button>
            </Card>

            <Card title="Lisensi Aktif Terbit">
                <p class="dmr-dash-big">{reseller.activeLicenses.length} <Muted>lisensi</Muted></p>
                <p class="dmr-dash-sub">{lifetimeCount} lifetime · {subCount} subscription</p>
                <Button variant="secondary" size="sm" on:click={() => goto('customers')}>Pelanggan ▸</Button>
            </Card>

            <Card title="Perlu Perhatian">
                {#if quotaPct < 70 && !nearExpiry && expiredLicenses === 0 && !cert.revoked}
                    <Muted>Tidak ada yang butuh perhatian saat ini.</Muted>
                {:else}
                    {#if cert.revoked}
                        <p class="dmr-warn">⊘ Cert ini sudah dicabut — penerbitan baru akan ditolak.</p>
                    {/if}
                    {#if quotaPct >= 70}
                        <p class="dmr-warn">⚠ Kuota {quotaPct}% terpakai — minta top-up ke admin.</p>
                    {/if}
                    {#if nearExpiry}
                        <p class="dmr-warn">⚠ Cert kadaluarsa {expiryDays} hari lagi.</p>
                    {/if}
                    {#if expiredLicenses > 0}
                        <p class="dmr-warn">⚠ {expiredLicenses} lisensi pelanggan sudah kadaluarsa.</p>
                    {/if}
                {/if}
            </Card>
        </Grid>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dmr-dash-head { display: flex; align-items: center; justify-content: space-between; }
        .dmr-dash-title { margin: 0 0 var(--dlabsos-space-3); font-size: var(--dlabsos-fs-lg); }
        .dmr-banner { display: flex; align-items: center; justify-content: space-between; gap: var(--dlabsos-space-3); padding: var(--dlabsos-space-3); border: 1px solid var(--dlabsos-panel-border); border-radius: var(--dlabsos-radius-md); background: var(--dlabsos-panel-bg-muted); margin-bottom: var(--dlabsos-space-3); font-size: var(--dlabsos-fs-sm); }
        .dmr-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0 0 var(--dlabsos-space-3); }
        .dmr-meta div { display: flex; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dmr-meta dt { flex: 0 0 8rem; color: var(--dlabsos-text-muted); margin: 0; }
        .dmr-meta dd { margin: 0; color: var(--dlabsos-text); }
        .dmr-quota-row { display: flex; align-items: center; gap: var(--dlabsos-space-2); margin-bottom: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dmr-quota-label { flex: 1; }
        .dmr-quota-num { flex: 0 0 5rem; text-align: right; color: var(--dlabsos-text-muted); }
        .dmr-dash-big { margin: 0 0 var(--dlabsos-space-1); font-size: var(--dlabsos-fs-xl); font-weight: 700; }
        .dmr-dash-sub { margin: 0 0 var(--dlabsos-space-3); font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dmr-warn { margin: 0 0 var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
    }
</style>
