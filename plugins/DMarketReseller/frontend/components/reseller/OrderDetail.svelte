<!--
  OrderDetail — drill-down lokal dari OrderInbox. Tombol berbeda menurut status:
  submitted → Accept & Kirim Instruksi / Tolak; accepted → menunggu bayar;
  payment_reported → buka ApproveIssue.

  "Tandai Masalah Bayar" DIHAPUS: `OrderStateMachine` tak punya transisi
  payment_problem yang bisa dipicu seller — tombolnya dulu hanya memutasi state
  mock.

  "Tolak Order" kini HANYA di submitted: `reject` cuma legal dari sana, jadi
  tombolnya di accepted/payment_reported pasti dijawab 422. Jalan keluar dari
  `accepted` yang buyer-nya menghilang adalah "Tandai Hangus"
  (OrderService::expire), aktif sesudah tenggat bayar lewat.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Button, Input, Textarea, Select, Breadcrumb, StatusText } from '@dlabsos/ui';
    import { statusState, statusLabel } from '@dlabsos/kernel/lib/dmarketStatus.js';
    import { formatDate } from '../../store/reseller.svelte.js';

    export let order;
    export let ctx;
    export let reseller;

    const dispatch = createEventDispatcher();

    let instructions = 'Transfer ke rekening reseller, cantumkan order id sebagai berita.';
    let deadlineDays = 3;
    let amountMinor = 0;
    let currency = 'idr';
    let submitting = false;

    $: accepted = order.acceptedJson ?? null;
    $: payment = order.paymentJson ?? null;
    $: deadlinePassed = accepted?.payment_deadline != null && accepted.payment_deadline * 1000 <= Date.now();

    async function accept() {
        if (!instructions.trim() || Number(amountMinor) <= 0 || submitting) return;
        submitting = true;
        await reseller.acceptOrder(order.id, { amountMinor, currency, instructions, deadlineDays });
        submitting = false;
    }

    async function reject() {
        const ok = await ctx.ui.confirm({ message: `Tolak order ${order.id}? Order akan tertutup.`, confirmLabel: 'Tolak Order' });
        if (!ok) return;
        const done = await reseller.rejectOrder(order.id);
        if (done) dispatch('back');
    }

    async function expire() {
        const ok = await ctx.ui.confirm({
            message: `Tandai order ${order.id} hangus? Buyer diberi tahu dan order tertutup.`,
            confirmLabel: 'Tandai Hangus',
        });
        if (!ok) return;
        const done = await reseller.expireOrder(order.id);
        if (done) dispatch('back');
    }
</script>

<div class="dmr-page">
    <Breadcrumb items={[{ label: 'Kotak Order', id: 'back' }, { label: order.id }]} on:navigate={() => dispatch('back')} />

    <div class="dmr-order-head">
        <h2 class="dmr-page-title">{order.id}</h2>
        <StatusText state={statusState('order', order.status)} text={statusLabel('order', order.status)} />
    </div>

    <dl class="dmr-order-meta">
        <div><dt>Buyer (endpoint)</dt><dd><code class="dmr-mono">{order.buyerNode}</code></dd></div>
        <div><dt>Produk</dt><dd>{order.productId}</dd></div>
        <div><dt>Kind</dt><dd>{order.kind}{order.termDays ? ` · ${order.termDays} hari` : ''}</dd></div>
        <div><dt>Offer</dt><dd><code class="dmr-mono">{(order.offerHash ?? '').slice(0, 16)}…</code></dd></div>
        {#if order.licenseId}<div><dt>Lisensi</dt><dd>{order.licenseId}</dd></div>{/if}
    </dl>

    {#if order.status === 'submitted'}
        <div class="dmr-order-section">
            <h3>Instruksi bayar</h3>
            <p class="dmr-order-hint">
                Dikirim PRIVAT lewat mailbox ke buyer — tidak pernah masuk broadcast katalog.
            </p>
            <form class="dmr-accept-form" on:submit|preventDefault={accept}>
                <div class="dmr-inline-field">
                    <span>Jumlah (minor)</span>
                    <Input type="number" bind:value={amountMinor} />
                    <Input bind:value={currency} />
                </div>
                <Textarea rows={2} bind:value={instructions} />
                <div class="dmr-inline-field">
                    <span>Deadline</span>
                    <Select
                        bind:value={deadlineDays}
                        options={[{ value: 1, label: '1 hari' }, { value: 3, label: '3 hari' }, { value: 7, label: '7 hari' }]}
                    />
                </div>
                <div class="dmr-form-actions">
                    <Button type="button" variant="danger-outline" on:click={reject}>Tolak Order</Button>
                    <Button
                        type="submit"
                        variant="primary"
                        loading={submitting}
                        disabled={!instructions.trim() || Number(amountMinor) <= 0}
                    >
                        Accept &amp; Kirim Instruksi
                    </Button>
                </div>
            </form>
        </div>
    {:else if order.status === 'accepted'}
        <div class="dmr-order-section">
            <p class="dmr-order-hint">
                Instruksi bayar sudah dikirim{accepted?.payment_deadline ? ` (tenggat ${formatDate(accepted.payment_deadline)})` : ''}.
                Menunggu buyer transfer &amp; melaporkan pembayaran.
                {#if !deadlinePassed}Order baru bisa dihanguskan sesudah tenggat itu.{/if}
            </p>
            <div class="dmr-form-actions">
                <Button variant="danger-outline" disabled={!deadlinePassed} on:click={expire}>Tandai Hangus</Button>
            </div>
        </div>
    {:else if order.status === 'payment_reported'}
        <div class="dmr-order-section">
            <h3>Klaim pembayaran (dari buyer)</h3>
            <dl class="dmr-order-meta">
                <div><dt>Referensi</dt><dd>{payment?.payment_reference ?? '—'}</dd></div>
                <div><dt>Waktu</dt><dd>{formatDate(payment?.paid_at)}</dd></div>
                <div><dt>Jumlah</dt><dd>{payment?.amount_minor ?? '—'}</dd></div>
            </dl>
            <p class="dmr-order-hint">
                DMarket tidak pernah melihat rekeningmu — verifikasi dana masuk dilakukan manual di
                langkah berikutnya.
            </p>
            <div class="dmr-form-actions">
                <Button variant="primary" on:click={() => dispatch('openApprove')}>Verifikasi &amp; Terbitkan</Button>
            </div>
        </div>
    {:else}
        <p class="dmr-order-hint">Order sudah final ({statusLabel('order', order.status)}).</p>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dmr-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dmr-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmr-order-head { display: flex; align-items: center; gap: var(--dlabsos-space-3); }
        .dmr-order-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0; }
        .dmr-order-meta div { display: flex; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dmr-order-meta dt { flex: 0 0 9rem; color: var(--dlabsos-text-muted); margin: 0; }
        .dmr-order-meta dd { margin: 0; color: var(--dlabsos-text); display: flex; align-items: center; gap: var(--dlabsos-space-2); word-break: break-all; }
        .dmr-mono { font-size: var(--dlabsos-fs-xs); }
        .dmr-order-section { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding-top: var(--dlabsos-space-2); border-top: 1px solid var(--dlabsos-divider); }
        /* <form> pembungkus — gap sama dgn .dmr-order-section & margin:0 (UA stylesheet kadang beri
           form margin bawaan) supaya bungkus form tak mengubah tampilan. */
        .dmr-accept-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); margin: 0; }
        .dmr-order-section h3 { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
        .dmr-order-hint { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); margin: 0; }
        .dmr-inline-field { display: flex; align-items: center; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dmr-inline-field :global(select) { width: auto; }
        .dmr-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
