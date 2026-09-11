<!--
  ResellerDetail — drill-down lokal: info cert + kuota efektif + riwayat top-up
  + penerbitan top-up baru + cascade-revoke (RevokeCertDialog).
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Button, Input, Select, Breadcrumb, StatusText, Meter } from '@dlabsos/ui';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import { resellerState } from '../store/reseller-admin.svelte.js';
    import RevokeCertDialog from './RevokeCertDialog.svelte';

    export let cert;
    export let ctx;
    export let admin;

    const dispatch = createEventDispatcher();

    let topupAmount = 20;
    let topupReason = 'prepaid-credit';
    let submitting = false;
    // Idempotency key milik SATU percobaan top-up: dipakai ulang kalau percobaan
    // gagal (retry aman), diperbarui sesudah sukses supaya top-up berikutnya yang
    // memang disengaja tetap terbit — server men-default-kan kunci ke hash argumen
    // tanpa unsur waktu, jadi tanpa ini top-up kedua yang sama persis jadi no-op.
    let topupRequestId = crypto.randomUUID();

    $: state = resellerState(cert);
    $: pct = cert.effectiveQuota ? Math.round((cert.used / cert.effectiveQuota) * 100) : 0;
    $: canTopup = admin.signer.operational.unlocked && state === 'active' && Number(topupAmount) > 0 && !submitting;

    function formatDate(unix) {
        return unix ? new Date(unix * 1000).toISOString().slice(0, 10) : '—';
    }

    async function doTopup() {
        submitting = true;
        const done = await admin.topupQuota(cert.certId, Number(topupAmount), topupReason, topupRequestId);
        submitting = false;
        if (done) topupRequestId = crypto.randomUUID();
    }

    function openRevoke() {
        ctx.ui.dialog({ title: `Revoke ${cert.certId}`, component: RevokeCertDialog, props: { cert, admin } });
    }
</script>

<div class="dma-page">
    <Breadcrumb items={[{ label: 'Daftar', id: 'back' }, { label: cert.certId }]} on:navigate={() => dispatch('back')} />

    <div class="dma-order-head">
        <h2 class="dma-page-title">{cert.certId}</h2>
        <StatusText state={statusState('reseller', state)} text={statusLabel('reseller', state)} />
    </div>

    <dl class="dma-order-meta">
        <div><dt>Scope</dt><dd>{cert.scope || '—'}</dd></div>
        <div><dt>Kinds</dt><dd>{cert.allowedKinds.join(', ')}{cert.maxSubscriptionDays ? ` (max ${cert.maxSubscriptionDays} hr)` : ''}</dd></div>
        <div><dt>Kuota</dt><dd>{cert.used} / {cert.effectiveQuota} (base {cert.baseQuota} · top-up +{cert.effectiveQuota - cert.baseQuota}) — {pct}%</dd></div>
    </dl>
    <Meter value={cert.used} max={cert.effectiveQuota} warnAt={80} dangerAt={90} />
    <dl class="dma-order-meta">
        <div><dt>Berlaku</dt><dd>{formatDate(cert.notBefore)} → {formatDate(cert.notAfter)}</dd></div>
        <div><dt>Pubkey</dt><dd><code class="dma-mono">{cert.pubkey}</code></dd></div>
        <div><dt>Nama</dt><dd>hash saja: <code class="dma-mono">{cert.displayNameHash ?? '—'}</code></dd></div>
    </dl>

    {#if cert.cascadeRevocations.length > 0}
        <div class="dma-order-section">
            <h3>Cascade-revoke tercatat</h3>
            {#each cert.cascadeRevocations as c}
                <p class="dma-order-hint">
                    mode <strong>{c.mode}</strong>{c.from_issue_counter !== null && c.from_issue_counter !== undefined ? ` dari counter ${c.from_issue_counter}` : ''} — {c.reason_code ?? '—'}
                </p>
            {/each}
        </div>
    {/if}

    {#if cert.topups.length > 0}
        <div class="dma-order-section">
            <h3>Riwayat top-up</h3>
            {#each cert.topups as t}
                <p class="dma-order-hint">+{t.additional_quota} · {t.reason_code} · {formatDate(t.issued_at)}</p>
            {/each}
        </div>
    {/if}

    {#if state === 'active'}
        <div class="dma-order-section">
            <h3>Top-up kuota</h3>
            <form class="dma-topup-row" on:submit|preventDefault={doTopup}>
                <Input type="number" bind:value={topupAmount} />
                <div class="dma-topup-reason">
                    <Select bind:value={topupReason} options={admin.reasons.length ? admin.reasons : ['prepaid-credit', 'correction', 'promotion']} />
                </div>
                <Button
                    type="submit"
                    variant="primary"
                    disabled={!canTopup}
                    loading={submitting}
                    title={admin.signer.operational.unlocked ? '' : 'unlock signer dulu'}
                >
                    Terbitkan Top-up
                </Button>
            </form>
        </div>
    {/if}

    <div class="dma-form-actions">
        <Button variant="danger-outline" disabled={state !== 'active'} on:click={openRevoke}>Revoke Cert</Button>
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
        .dma-mono { font-size: var(--dlabsos-fs-xs); }
        .dma-order-section { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding-top: var(--dlabsos-space-2); border-top: 1px solid var(--dlabsos-divider); }
        .dma-order-section h3 { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
        .dma-order-hint { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        /* margin:0 — sebagian UA stylesheet memberi <form> margin bawaan; nol-kan supaya layout tak geser. */
        .dma-topup-row { display: flex; gap: var(--dlabsos-space-2); align-items: center; margin: 0; }
        .dma-topup-reason { flex: 1; }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); }
    }
</style>
