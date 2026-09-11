<!--
  SettingsPage — identitas signer yang dipakai portal ini.

  Empat tombol lama DIHAPUS, bukan disembunyikan, karena semuanya toast palsu
  dan tak satupun punya jalur nyata dari sini:
  - "Ganti Passphrase"/"Test-unlock" → ada sebagai CLI (`key:rewrap`,
    `key:unlock`); memindahkannya ke HTTP berarti mengirim dua passphrase lewat
    request, keputusan keamanan tersendiri yang bukan bagian pekerjaan ini.
  - "Rotasi Endpoint" → `SignerEndpointBinding` tak punya forest replikasi
    sendiri; binding hidup MENEMPEL pada offer. Rotasi endpoint = menerbitkan
    offer baru, jadi tempatnya di halaman Jual, bukan tombol tersendiri.
  - "Export Backup" → `key:backup` CLI; mengekspor material key lewat browser
    bukan sesuatu yang pantas ditambahkan diam-diam.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Card, Button, Field, Select, Muted } from '@dlabsos/ui';
    import { useDmarketReseller } from '../../context.js';
    import { formatDate } from '../../store/reseller.svelte.js';

    const { reseller } = useDmarketReseller();
    const dispatch = createEventDispatcher();

    // RUNES: `$:` di komponen tanpa prop tak melacak store → daftar cert & cert aktif beku di
    // keadaan saat mount, padahal keduanya hasil fetch dan berubah saat ganti cert.
    const cert = $derived(reseller.cert);
    const certOptions = $derived(reseller.availableCerts.map((c) => c.cert_id));
</script>

<div class="dmr-page">
    <h2 class="dmr-page-title">⚙ Setelan Reseller</h2>

    <Card title="Identitas signer">
        {#if certOptions.length > 1}
            <Field label="Cert aktif" hint="cert yang key-nya ada di mesin ini" forId="dmr-set-cert">
                <Select
                    id="dmr-set-cert"
                    value={reseller.signer.certId}
                    on:change={(e) => reseller.selectCert(e.target.value)}
                    options={certOptions}
                />
            </Field>
        {/if}

        <dl class="dmr-order-meta">
            <div><dt>Cert aktif</dt><dd>{reseller.signer.certId || '—'}</dd></div>
            <div><dt>Status signer</dt><dd>{reseller.signer.unlocked ? '⚿ unlocked (memori tab ini)' : '⚿ locked'}</dd></div>
            <div><dt>Role envelope</dt><dd>reseller · network_id dlabsos-production-v1</dd></div>
        </dl>

        <div class="dmr-form-actions">
            <Button variant="secondary" size="sm" on:click={() => dispatch('requestcert')}>Ajukan Cert</Button>
            {#if reseller.signer.unlocked}
                <Button variant="secondary" size="sm" on:click={() => reseller.lockSigner()}>Kunci Signer</Button>
            {:else}
                <Button variant="primary" size="sm" on:click={() => dispatch('unlock')}>Unlock / Buat Key</Button>
            {/if}
        </div>
    </Card>

    <Card title="Delegasi (dari cert)">
        {#if !cert}
            <Muted>
                Belum ada ResellerCert yang dikenal node ini. Pakai "Ajukan Cert" — key disiapkan di
                mesin ini lalu pengajuannya masuk antrean DMarket Ops; cert-nya tiba lewat feed
                governance setelah Root Council menandatangani.
            </Muted>
        {:else}
            <dl class="dmr-order-meta">
                <div><dt>Scope produk</dt><dd>{cert.product_scope.join(' · ')}</dd></div>
                <div><dt>Kind diizinkan</dt><dd>{cert.allowed_kinds.join(' · ')}</dd></div>
                <div><dt>Maks subscription</dt><dd>{cert.max_subscription_days ? `${cert.max_subscription_days} hari` : '—'}</dd></div>
                <div><dt>Berlaku</dt><dd>{formatDate(cert.not_before)} → {formatDate(cert.not_after)}</dd></div>
                <div><dt>Pubkey</dt><dd><code class="dmr-mono">{cert.reseller_pubkey}</code></dd></div>
                <div><dt>display_name_hash</dt><dd><code class="dmr-mono">{cert.display_name_hash ?? '—'}</code></dd></div>
            </dl>
            <Muted>
                Semua batas di atas ditetapkan admin saat menerbitkan cert dan tak bisa diubah dari
                sini — mengubahnya berarti menerbitkan cert baru lewat root ceremony.
            </Muted>
        {/if}
    </Card>
</div>

<style>
    @layer dlabsos.components {
        .dmr-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dmr-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmr-order-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0 0 var(--dlabsos-space-3); }
        .dmr-order-meta div { display: flex; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dmr-order-meta dt { flex: 0 0 10rem; color: var(--dlabsos-text-muted); margin: 0; }
        .dmr-order-meta dd { margin: 0; color: var(--dlabsos-text); word-break: break-all; }
        .dmr-mono { font-size: var(--dlabsos-fs-xs); }
        .dmr-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
