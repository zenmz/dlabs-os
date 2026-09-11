// store/order-approval.svelte.js — DOMAIN MODEL DMarketOrderApproval (Svelte 5
// runes). Tersambung ke DMarketOrderApprovalController nyata (OrderService via
// app/Plugins/DMarketOrderApproval) — bukan lagi mutasi mock. Order asli
// (`dmarket_orders` role=seller) dinormalisasi ke view-model UI, `raw` tetap
// disimpan untuk aksi (order_id, dst).

function normalizeOrder(row) {
    const req = row.request_json ?? {};
    const accepted = row.accepted_json;
    const paymentReported = row.payment_reported_json;

    return {
        id: row.order_id,
        status: row.status,
        productId: req.requested_product_id,
        buyerNode: req.buyer_reply_address?.endpoint_id ?? '-',
        offerHash: req.offer_hash,
        termsHash: req.accepted_terms_hash,
        paymentDeadline: accepted?.payment_deadline ?? null,
        priceLabel: accepted ? `${accepted.currency?.toUpperCase() ?? ''} ${(accepted.amount_minor ?? 0).toLocaleString('id-ID')}` : '-',
        claim: paymentReported
            ? {
                  ref: paymentReported.transfer_reference,
                  ts: paymentReported.transfer_time_claimed ? new Date(paymentReported.transfer_time_claimed * 1000).toLocaleString('id-ID') : '-',
                  amount: paymentReported.amount_claimed,
                  proofId: paymentReported.proof_blob_id,
              }
            : null,
        reasonCode: row.reason_code,
        raw: row,
    };
}

export function createOrderApprovalStore({ toast, apiBase } = {}) {
    const emitToast = (message, variant = 'info') => toast?.({ message, variant });

    async function apiFetch(path, options = {}) {
        const res = await fetch(`${apiBase}${path}`, {
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            ...options,
        });
        const body = res.status === 204 ? null : await res.json().catch(() => null);
        if (!res.ok) {
            throw new Error(body?.message ?? `Request gagal (${res.status}).`);
        }
        return body;
    }

    let orders = $state([]);
    let signer = $state({ operational: { unlocked: false, unlocking: false, certId: '#OSC-07', passphrase: null } });

    const pendingOrders = $derived(orders.filter((o) => ['submitted', 'accepted', 'payment_reported', 'payment_problem'].includes(o.status)));
    const historyOrders = $derived(orders.filter((o) => ['approved', 'delivered', 'rejected', 'expired', 'cancelled'].includes(o.status)));

    async function loadOrders() {
        try {
            const data = await apiFetch('/orders');
            orders = (data.orders ?? []).map(normalizeOrder);
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function unlockSigner(kind, passphrase) {
        signer[kind].unlocking = true;
        signer[kind].passphrase = passphrase;
        signer[kind].unlocked = true;
        signer[kind].unlocking = false;
        emitToast('Signer operational unlocked.', 'success');
    }

    function lockSigner(kind) {
        signer[kind].unlocked = false;
        signer[kind].passphrase = null;
        emitToast('Signer operational dikunci kembali.', 'info');
    }

    async function acceptOrder(orderId, { amountMinor, currency, paymentInstructions, deadlineDays }) {
        if (!signer.operational.unlocked) {
            emitToast('Unlock signer operational dulu.', 'danger');

            return;
        }
        try {
            await apiFetch(`/orders/${orderId}/accept`, {
                method: 'POST',
                body: JSON.stringify({
                    amount_minor: amountMinor, currency, payment_instructions: paymentInstructions,
                    deadline_days: deadlineDays ?? 3, cert_id: signer.operational.certId, passphrase: signer.operational.passphrase,
                }),
            });
            await loadOrders();
            emitToast(`Order ${orderId} diterima, instruksi pembayaran terkirim.`, 'success');
        } catch (e) {
            if (/passphrase/i.test(e.message)) lockSigner('operational');
            emitToast(e.message, 'danger');
        }
    }

    /** Hangus: satu-satunya jalan keluar dari `accepted` yang buyer-nya tak pernah membayar (server menolak sebelum tenggat). */
    async function expireOrder(orderId, reasonCode = 'payment-deadline-passed') {
        try {
            await apiFetch(`/orders/${orderId}/expire`, { method: 'POST', body: JSON.stringify({ reason_code: reasonCode }) });
            await loadOrders();
            emitToast(`Order ${orderId} ditandai hangus.`, 'success');

            return true;
        } catch (e) {
            emitToast(e.message, 'danger');

            return false;
        }
    }

    async function rejectOrder(orderId, reasonCode = 'rejected-by-seller') {
        try {
            await apiFetch(`/orders/${orderId}/reject`, { method: 'POST', body: JSON.stringify({ reason_code: reasonCode }) });
            await loadOrders();
            emitToast(`Order ${orderId} ditolak.`, 'info');
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function approveOrder(orderId) {
        if (!signer.operational.unlocked) {
            emitToast('Unlock signer operational dulu.', 'danger');

            return;
        }
        try {
            await apiFetch(`/orders/${orderId}/approve`, {
                method: 'POST',
                body: JSON.stringify({ cert_id: signer.operational.certId, passphrase: signer.operational.passphrase }),
            });
            await loadOrders();
            emitToast(`Lisensi utk order ${orderId} diterbitkan.`, 'success');
        } catch (e) {
            if (/passphrase/i.test(e.message)) lockSigner('operational');
            emitToast(e.message, 'danger');
        }
    }

    return {
        get orders() { return orders; },
        get pendingOrders() { return pendingOrders; },
        get historyOrders() { return historyOrders; },
        get signer() { return signer; },
        loadOrders,
        unlockSigner,
        lockSigner,
        acceptOrder,
        expireOrder,
        rejectOrder,
        approveOrder,
    };
}
