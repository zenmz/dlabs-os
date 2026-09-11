<!--
  LicenseDetail — drill-down lisensi dari CustomersLicenses. Renew hanya untuk
  subscription (lifetime tak punya expiry). Migrasi = halaman terpisah
  (dispatch 'migrate'). Revoke = dialog danger.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Button, Breadcrumb, StatusText, Input, Field } from '@dlabsos/ui';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import { licenseState, formatDate } from '../../store/reseller.svelte.js';
    import RevokeLicenseDialog from './RevokeLicenseDialog.svelte';

    export let license;
    export let ctx;
    export let reseller;

    const dispatch = createEventDispatcher();

    let renewDays = 365;
    let submitting = false;

    $: state = licenseState(license);
    $: canRenew = license.kind === 'subscription' && state !== 'revoked' && !submitting;

    async function renew() {
        if (!canRenew || Number(renewDays) <= 0) return;
        submitting = true;
        await reseller.renewLicense(license.id, renewDays);
        submitting = false;
    }

    function openRevoke() {
        ctx.ui.dialog({ title: `Revoke ${license.id}`, component: RevokeLicenseDialog, props: { license, reseller } });
    }
</script>

<div class="dmr-page">
    <Breadcrumb items={[{ label: 'Daftar', id: 'back' }, { label: license.id }]} on:navigate={() => dispatch('back')} />

    <div class="dmr-order-head">
        <h2 class="dmr-page-title">⛨ Lisensi {license.id}</h2>
        <StatusText state={statusState('license', state)} text={statusLabel('license', state)} />
    </div>

    <dl class="dmr-order-meta">
        <div><dt>Produk</dt><dd>{license.productId}</dd></div>
        <div><dt>Kind</dt><dd>{license.kind}</dd></div>
        <div><dt>Buyer</dt><dd><code class="dmr-mono">{license.buyerNode}</code></dd></div>
        <div><dt>Terbit</dt><dd>{formatDate(license.issuedAt)}</dd></div>
        <div><dt>Expiry</dt><dd>{license.expiry ? formatDate(license.expiry) : '— (lifetime)'}</dd></div>
        <div><dt>Issuer</dt><dd>cert {reseller.signer.certId} (kamu)</dd></div>
        {#if license.reasonCode}<div><dt>Alasan terakhir</dt><dd>{license.reasonCode}</dd></div>{/if}
    </dl>

    {#if license.kind === 'subscription' && state !== 'revoked'}
        <div class="dmr-order-section">
            <h3>Perpanjang</h3>
            <form class="dmr-inline-field" on:submit|preventDefault={renew}>
                <Field label="Tambah hari" forId="dmr-renew-days">
                    <Input id="dmr-renew-days" type="number" bind:value={renewDays} />
                </Field>
                <Button type="submit" variant="secondary" loading={submitting} disabled={!canRenew}>↻ Renew</Button>
            </form>
            <p class="dmr-order-hint">Renew TIDAK mengonsumsi kuota (lihat QuotaVerifier).</p>
        </div>
    {/if}

    <div class="dmr-form-actions">
        <Button variant="secondary" disabled={state === 'revoked'} on:click={() => dispatch('migrate')}>⇄ Migrasi Device</Button>
        <Button variant="danger-outline" disabled={state === 'revoked'} on:click={openRevoke}>Revoke</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dmr-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dmr-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmr-order-head { display: flex; align-items: center; gap: var(--dlabsos-space-3); }
        .dmr-order-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0; }
        .dmr-order-meta div { display: flex; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dmr-order-meta dt { flex: 0 0 8rem; color: var(--dlabsos-text-muted); margin: 0; }
        .dmr-order-meta dd { margin: 0; color: var(--dlabsos-text); word-break: break-all; }
        .dmr-mono { font-size: var(--dlabsos-fs-xs); }
        .dmr-order-section { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding-top: var(--dlabsos-space-2); border-top: 1px solid var(--dlabsos-divider); }
        .dmr-order-section h3 { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
        .dmr-order-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        /* margin:0 — sebagian UA stylesheet memberi <form> margin bawaan; nol-kan supaya layout tak geser. */
        .dmr-inline-field { display: flex; align-items: flex-end; gap: var(--dlabsos-space-2); margin: 0; }
        .dmr-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); }
    }
</style>
