<!--
  OrderDetail — drill-down lokal (bukan dialog) dari OrderApprovals, pola sama
  dmarket/ProductDetail. Alur nyata OrderService (35-order-protocol.md):
  submitted → [Terima Order, isi instruksi pembayaran] → accepted →
  (buyer lapor bayar) → payment_reported → [Approve → Issue] → approved.

  `Reject` HANYA legal dari submitted (OrderStateMachine::SHARED) — dulu tombolnya
  ikut muncul di accepted/payment_reported, tempat ia pasti dijawab 422. Jalan
  keluar dari `accepted` yang buyer-nya menghilang adalah "Tandai Hangus"
  (OrderService::expire), aktif hanya sesudah tenggat bayar lewat.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Button, Input, Field, Breadcrumb, StatusText } from '@dlabsos/ui';
    import { statusState, statusLabel } from '../lib/status.js';

    export let order;
    export let ctx;
    export let admin;

    const dispatch = createEventDispatcher();

    let amountMinor = '';
    let currency = 'idr';
    let paymentInstructions = '';

    $: canApprove = order.status === 'payment_reported' && admin.signer.operational.unlocked;
    $: deadlinePassed = order.paymentDeadline != null && order.paymentDeadline * 1000 <= Date.now();
    $: deadlineLabel = order.paymentDeadline ? new Date(order.paymentDeadline * 1000).toLocaleString('id-ID') : null;

    async function accept() {
        if (!amountMinor || !paymentInstructions.trim()) return;
        await admin.acceptOrder(order.id, { amountMinor: Number(amountMinor), currency, paymentInstructions });
        dispatch('back');
    }

    async function reject() {
        const ok = await ctx.ui.confirm({
            message: `Order ${order.id} akan ditolak — buyer diberi tahu, tak bisa di-undo.`,
            confirmWord: order.id,
            confirmLabel: 'Tolak',
        });
        if (!ok) return;
        await admin.rejectOrder(order.id, 'rejected-by-seller');
        dispatch('back');
    }

    async function expire() {
        const ok = await ctx.ui.confirm({
            message: `Order ${order.id} akan ditandai hangus — buyer diberi tahu, tak bisa di-undo.`,
            confirmWord: order.id,
            confirmLabel: 'Tandai Hangus',
        });
        if (!ok) return;
        await admin.expireOrder(order.id);
        dispatch('back');
    }

    async function approve() {
        const ok = await ctx.ui.confirm({
            message: `Order ${order.id} — Approve menulis event PERMANEN ke forest & mengirim LicenseBundle. Tak bisa di-undo; koreksi hanya lewat revoke terpisah.`,
            confirmWord: order.id,
            confirmLabel: 'Approve Now',
        });
        if (!ok) return;
        await admin.approveOrder(order.id);
        dispatch('back');
    }

    // Satu <form> membungkus seluruh halaman (meta + field kondisional + actions) supaya Enter di
    // field "Terima order" ikut tersambung ke tombol submit-nya. Aksi primer per status TIDAK
    // ambigu (submitted → Terima Order; payment_reported → Approve) jadi aman dipetakan di sini —
    // beda dari dialog "Simpan Draft vs Publish" yang sengaja dilewati krn ambigu.
    function handleSubmit() {
        if (order.status === 'submitted') return accept();
        if (order.status === 'payment_reported') return approve();
    }
</script>

<div class="dma-page">
    <Breadcrumb items={[{ label: 'Antre', id: 'back' }, { label: order.id }]} on:navigate={() => dispatch('back')} />

    <div class="dma-order-head">
        <h2 class="dma-page-title">{order.id}</h2>
        <StatusText state={statusState('order', order.status)} text={statusLabel('order', order.status)} />
    </div>

    <form class="dma-content" on:submit|preventDefault={handleSubmit}>
        <dl class="dma-order-meta">
            <div><dt>Produk</dt><dd>{order.productId}</dd></div>
            <div><dt>Offer</dt><dd>{order.offerHash} (✓ resolve dari MarketStore terverifikasi)</dd></div>
            <div><dt>Buyer node</dt><dd>{order.buyerNode}</dd></div>
            <div><dt>Terms hash</dt><dd>{order.termsHash}</dd></div>
        </dl>

        {#if order.status === 'submitted'}
            <div class="dma-order-section">
                <h3>Terima order</h3>
                <div class="dma-form-row">
                    <Field label="Jumlah (amount_minor)" forId="dma-od-amount">
                        <Input id="dma-od-amount" type="number" bind:value={amountMinor} />
                    </Field>
                    <Field label="Currency" forId="dma-od-currency">
                        <Input id="dma-od-currency" bind:value={currency} />
                    </Field>
                </div>
                <Field label="Instruksi pembayaran" hint="dikirim privat ke buyer lewat mailbox, tidak masuk broadcast" forId="dma-od-instructions">
                    <Input id="dma-od-instructions" bind:value={paymentInstructions} placeholder="Transfer ke bank X a.n. ..." />
                </Field>
            </div>
        {:else if order.claim}
            <div class="dma-order-section">
                <h3>Klaim pembayaran (dari buyer)</h3>
                <dl class="dma-order-meta">
                    <div><dt>Referensi transfer</dt><dd>{order.claim.ref}</dd></div>
                    <div><dt>Waktu diklaim</dt><dd>{order.claim.ts}</dd></div>
                    <div><dt>Jumlah diklaim</dt><dd>{order.claim.amount}</dd></div>
                    {#if order.claim.proofId}<div><dt>Bukti</dt><dd>{order.claim.proofId}</dd></div>{/if}
                </dl>
            </div>
        {:else if order.status === 'accepted'}
            <p class="dma-order-hint">
                Menunggu buyer melapor pembayaran{deadlineLabel ? ` — tenggat ${deadlineLabel}` : ''}.
                {#if deadlineLabel && !deadlinePassed}Order baru bisa dihanguskan sesudah tenggat itu.{/if}
            </p>
        {/if}

        <div class="dma-form-actions">
            <Button type="button" on:click={() => dispatch('back')}>‹ Antre</Button>
            {#if order.status === 'submitted'}
                <Button type="button" variant="secondary" on:click={reject}>Tolak</Button>
            {/if}
            {#if order.status === 'accepted'}
                <Button type="button" variant="secondary" disabled={!deadlinePassed} on:click={expire}>Tandai Hangus</Button>
            {/if}
            {#if order.status === 'submitted'}
                <Button type="submit" variant="primary" disabled={!amountMinor || !paymentInstructions.trim()}>Terima Order</Button>
            {:else if order.status === 'payment_reported'}
                <Button
                    type="submit"
                    variant="primary"
                    disabled={!canApprove}
                    title={!admin.signer.operational.unlocked ? 'unlock signer dulu' : ''}
                >
                    Approve → Issue
                </Button>
            {/if}
        </div>
    </form>
</div>

<style>
    @layer dlabsos.components {
        .dma-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dma-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        /* <form> pembungkus seluruh isi (meta+field kondisional+actions) — gap sama dgn .dma-page
           & margin:0 (UA stylesheet kadang beri form margin bawaan) supaya tampilan tak berubah. */
        .dma-content { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); margin: 0; }
        .dma-order-head { display: flex; align-items: center; gap: var(--dlabsos-space-3); }
        .dma-order-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0; }
        .dma-order-meta div { display: flex; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dma-order-meta dt { flex: 0 0 9rem; color: var(--dlabsos-text-muted); margin: 0; }
        .dma-order-meta dd { margin: 0; color: var(--dlabsos-text); display: flex; align-items: center; gap: var(--dlabsos-space-2); }
        .dma-order-section { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding-top: var(--dlabsos-space-2); border-top: 1px solid var(--dlabsos-divider); }
        .dma-order-section h3 { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
        .dma-form-row { display: grid; grid-template-columns: 1fr 1fr; gap: var(--dlabsos-space-3); }
        .dma-order-hint { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
