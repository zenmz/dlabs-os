<!--
  ReleaseDetail — drill-down lokal dari ReleasePublishing: metadata signed
  + Withdraw Release.

  Daftar "mirror" DIHAPUS dari layar ini (dulu seed mock): availability blob
  belum dibangun sama sekali, jadi menampilkannya cuma akan mengklaim
  ketersediaan yang tak pernah diperiksa. Lihat README plugin — jalur transfer
  byte adalah pekerjaan berikutnya, terpisah dari metadata release.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Button, Breadcrumb, StatusText } from '@dlabsos/ui';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import { formatSize, releaseState } from '../store/release-publishing.svelte.js';

    export let release;
    export let ctx;
    export let admin;

    const dispatch = createEventDispatcher();

    function copy(text) {
        navigator.clipboard?.writeText(text);
        ctx?.ui?.toast?.({ message: 'Disalin.', variant: 'success' });
    }

    async function withdraw() {
        const ok = await ctx.ui.confirm({
            message: `${release.productId} v${release.version} (${release.id}) akan ditarik. Memblok install BARU versi ini — TIDAK menghapus yang sudah terpasang. Ditandatangani release signer.`,
            confirmWord: release.version,
            confirmLabel: 'Withdraw',
        });
        if (!ok) return;

        const done = await admin.withdrawRelease(release.id, 'security');
        if (done) dispatch('back');
    }
</script>

<div class="dma-page">
    <Breadcrumb
        items={[{ label: 'Release', id: 'back' }, { label: `${release.productId} v${release.version}` }]}
        on:navigate={() => dispatch('back')}
    />

    <div class="dma-order-head">
        <h2 class="dma-page-title">{release.productId} v{release.version}</h2>
        <StatusText state={statusState('release', releaseState(release))} text={statusLabel('release', releaseState(release))} />
    </div>

    <dl class="dma-order-meta">
        <div>
            <dt>artifact_hash</dt>
            <dd><code>{release.artifactHash}</code> <button type="button" class="dma-copy" on:click={() => copy(release.artifactHash)}>⧉</button></dd>
        </div>
        <div>
            <dt>manifest_hash</dt>
            <dd><code>{release.manifestHash}</code> <button type="button" class="dma-copy" on:click={() => copy(release.manifestHash)}>⧉</button></dd>
        </div>
        <div><dt>ukuran</dt><dd>{formatSize(release.artifactSize)}</dd></div>
        <div><dt>format</dt><dd>{release.artifactFormat}</dd></div>
        <div><dt>platform</dt><dd>{release.platform}</dd></div>
        <div><dt>kompat kernel</dt><dd>{release.minKernel} → {release.maxKernel ?? '∞'}</dd></div>
        <div><dt>source protect</dt><dd>{release.sourceProtection}</dd></div>
        <div><dt>signer cert</dt><dd>{release.certId}</dd></div>
        <div><dt>release_id</dt><dd>{release.id}</dd></div>
        <div><dt>content_hash</dt><dd><code>{release.contentHash}</code></dd></div>
    </dl>

    {#if release.verifyStatus !== 'valid'}
        <p class="dma-order-hint">
            ⚠ Belum terverifikasi lokal{release.missingRefs?.length ? ` — menunggu: ${release.missingRefs.join(', ')}` : ''}.
            Release akan lolos sendiri begitu objek yang dinanti tiba (cert release signer / produk katalog).
        </p>
    {/if}

    <div class="dma-form-actions">
        <Button variant="danger-outline" disabled={release.withdrawn || release.verifyStatus !== 'valid'} on:click={withdraw}>
            Withdraw Release
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dma-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dma-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dma-order-head { display: flex; align-items: center; gap: var(--dlabsos-space-3); }
        .dma-order-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0; }
        .dma-order-meta div { display: flex; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dma-order-meta dt { flex: 0 0 9rem; color: var(--dlabsos-text-muted); margin: 0; }
        .dma-order-meta dd { margin: 0; color: var(--dlabsos-text); word-break: break-all; }
        .dma-copy { border: none; background: transparent; cursor: pointer; color: var(--dlabsos-blue); }
        .dma-order-hint { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); margin: 0; }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
