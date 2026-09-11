<!--
  ApproveIssue — flow "Verifikasi & Terbitkan". 3 bagian: cocokkan order,
  verifikasi pembayaran manual (checkbox), lalu cek struktural.

  Cek struktural di sini adalah PRE-FLIGHT UI, bukan penegak aturan: dihitung
  dari ResellerCert & kuota NYATA supaya operator tahu lebih awal kenapa sebuah
  order tak bisa disetujui. Otoritas tetap di server (CatalogVerifier /
  QuotaVerifier / pipeline ingest) — kalau keduanya berbeda, server yang benar.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Button, Checkbox, Breadcrumb } from '@dlabsos/ui';

    export let order;
    export let ctx;
    export let reseller;

    const dispatch = createEventDispatcher();

    let paymentConfirmed = false;
    let submitting = false;

    function scopeMatches(scope, productId) {
        return (scope ?? []).some((s) => s === '*' || s === productId || (s.endsWith(':*') && productId.startsWith(s.slice(0, -1))));
    }

    $: cert = reseller.cert;
    $: payment = order.paymentJson ?? null;

    $: checks = cert
        ? [
            {
                label: 'scope produk cocok cert',
                ok: scopeMatches(cert.product_scope, order.productId),
                detail: `(${order.productId})`,
            },
            { label: 'kind diizinkan', ok: (cert.allowed_kinds ?? []).includes(order.kind), detail: `(${order.kind})` },
            {
                label: 'term ≤ max_subscription_days',
                ok: order.kind !== 'subscription' || !cert.max_subscription_days || (order.termDays ?? 0) <= cert.max_subscription_days,
                detail: order.termDays ? `(${order.termDays} ≤ ${cert.max_subscription_days})` : '',
            },
            {
                label: 'kuota cukup',
                ok: cert.remaining > 0,
                detail: `sisa ${cert.remaining} · issue_counter ${cert.used} → ${cert.used + 1}`,
            },
            { label: 'cert belum dicabut', ok: !cert.revoked, detail: '' },
            { label: 'signer ⚿ terbuka', ok: reseller.signer.unlocked, detail: '' },
        ]
        : [{ label: 'ResellerCert dikenal node ini', ok: false, detail: '(cert belum tiba di forest)' }];

    $: allOk = checks.every((c) => c.ok);
    $: canApprove = allOk && paymentConfirmed && !submitting;

    async function approve() {
        const ok = await ctx.ui.confirm({
            message: `Order ${order.id} · ${order.productId} — konsumsi 1 kuota (sisa ${cert.remaining} → ${cert.remaining - 1}), issue_counter ${cert.used} → ${cert.used + 1} (permanen), tandatangani event issue, kirim LicenseBundle ke buyer. Kuota TIDAK kembali walau nanti di-revoke.`,
            confirmLabel: 'Terbitkan',
        });
        if (!ok) return;

        submitting = true;
        const done = await reseller.approveOrder(order.id);
        submitting = false;
        if (done) dispatch('done');
    }
</script>

<div class="dmr-page">
    <Breadcrumb items={[{ label: 'Kotak Order', id: 'back' }, { label: `Verifikasi & Terbitkan — ${order.id}` }]} on:navigate={() => dispatch('back')} />

    <div class="dmr-approve-section">
        <h3>1 · Cocokkan Order</h3>
        <dl class="dmr-order-meta">
            <div><dt>Buyer</dt><dd><code class="dmr-mono">{order.buyerNode}</code></dd></div>
            <div><dt>Produk</dt><dd>{order.productId} · kind {order.kind}{order.termDays ? ` · term ${order.termDays} hari` : ''}</dd></div>
            <div><dt>Offer</dt><dd><code class="dmr-mono">{(order.offerHash ?? '').slice(0, 24)}…</code></dd></div>
        </dl>
    </div>

    <div class="dmr-approve-section">
        <h3>2 · Verifikasi Pembayaran (MANUAL, di luar sistem)</h3>
        {#if payment}
            <p class="dmr-order-hint">Klaim buyer: {payment.payment_reference ?? '—'} · {payment.amount_minor ?? '—'}</p>
        {/if}
        <Checkbox bind:checked={paymentConfirmed} label="Dana sudah masuk & cocok dengan referensi klaim" />
        <p class="dmr-order-hint">↳ DMarket tak melihat rekeningmu; ini konfirmasimu sendiri.</p>
    </div>

    <div class="dmr-approve-section">
        <h3>3 · Cek Struktural (pra-terbang; server tetap otoritatif)</h3>
        {#each checks as c}
            <p class="dmr-check" class:is-fail={!c.ok}>{c.ok ? '●' : '⊘'} {c.label} {c.detail}</p>
        {/each}
    </div>

    {#if cert && cert.remaining <= 0}
        <p class="dmr-warn">⚠ Kuota habis. Minta top-up ke admin sebelum menerbitkan lisensi baru.</p>
    {/if}
    {#if !reseller.signer.unlocked}
        <p class="dmr-warn">⚠ Signer terkunci. Unlock untuk menandatangani event.</p>
    {/if}

    <div class="dmr-form-actions">
        <Button on:click={() => dispatch('back')}>Batal</Button>
        <Button
            variant="primary"
            loading={submitting}
            disabled={!canApprove}
            title={canApprove ? '' : 'lengkapi verifikasi & cek struktural dulu'}
            on:click={approve}
        >
            Approve &amp; Terbitkan
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dmr-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dmr-approve-section { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-3); border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); }
        .dmr-approve-section h3 { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
        .dmr-order-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0; }
        .dmr-order-meta div { display: flex; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dmr-order-meta dt { flex: 0 0 6rem; color: var(--dlabsos-text-muted); margin: 0; }
        .dmr-order-meta dd { margin: 0; color: var(--dlabsos-text); word-break: break-all; }
        .dmr-mono { font-size: var(--dlabsos-fs-xs); }
        .dmr-order-hint { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); margin: 0; }
        .dmr-check { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-green); }
        .dmr-check.is-fail { color: var(--dlabsos-danger); }
        .dmr-warn { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-warn); }
        .dmr-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); }
    }
</style>
