// store/goods.svelte.js — DOMAIN MODEL bagian BARANG (vertikal marketplace P2P).
//
// Terpisah dari `market.svelte.js` (vertikal lisensi) dengan sengaja: aturannya
// berbeda tajam — listing self-signed tanpa rantai cert, ujung transaksi bukti
// serah-terima, bukan entitlement. Satu store untuk dua-duanya cepat atau lambat
// melahirkan cabang `if (vertical)` di tempat yang salah.
//
// Peringatan wajib (hasil tak lengkap, risiko bayar duluan, sengketa dicatat bukan
// diputus) datang dari SERVER lewat field `notice`/`notices` — bukan dihafal di sini,
// supaya tak hilang saat komponen ditulis ulang.

export function createGoodsStore({ toast, apiBase } = {}) {
    const emitToast = (message, variant = 'info') => toast?.({ message, variant });

    async function apiFetch(path, options = {}) {
        const res = await fetch(`${apiBase}/goods${path}`, {
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            ...options,
        });
        const body = res.status === 204 ? null : await res.json().catch(() => null);
        if (!res.ok) throw new Error(body?.message ?? `Request gagal (${res.status}).`);
        return body;
    }

    let selfEndpointId = $state('');
    let listings = $state([]);
    let following = $state([]);
    let orders = $state([]);
    let orderNotices = $state({});
    let receipts = $state([]);
    let searchQueryId = $state(null);
    let searchTerms = $state('');
    let searchResults = $state([]);
    let searchNotice = $state(null);
    let searching = $state(false);

    const myListings = $derived(listings.filter((l) => l.is_mine));
    const followedListings = $derived(listings.filter((l) => !l.is_mine));
    const buyerOrders = $derived(orders.filter((o) => o.role === 'buyer'));
    const sellerOrders = $derived(orders.filter((o) => o.role === 'seller'));

    async function loadListings() {
        try {
            const data = await apiFetch('/listings');
            listings = data.listings ?? [];
            following = data.following ?? [];
            selfEndpointId = data.self_endpoint_id ?? '';
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function loadOrders() {
        try {
            const data = await apiFetch('/orders');
            orders = data.orders ?? [];
            orderNotices = data.notices ?? {};
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function loadReceipts(subject = null) {
        try {
            const data = await apiFetch(`/receipts${subject ? `?subject=${encodeURIComponent(subject)}` : ''}`);
            receipts = data.receipts ?? [];
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    // --- lapak ------------------------------------------------------------

    async function publishListing(payload) {
        try {
            const created = await apiFetch('/listings', { method: 'POST', body: JSON.stringify(payload) });
            await loadListings();
            emitToast(`Barang terbit: ${created.title}.`, 'success');
            return created;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    async function retireListing(listingId, passphrase) {
        try {
            await apiFetch(`/listings/${encodeURIComponent(listingId)}/retire`, {
                method: 'POST',
                body: JSON.stringify({ passphrase }),
            });
            await loadListings();
            emitToast('Barang ditarik — objek lama tetap ada di penerbitnya, tak ada yang dihapus.', 'info');
            return true;
        } catch (e) {
            emitToast(e.message, 'danger');
            return false;
        }
    }

    // --- penemuan ---------------------------------------------------------

    async function search(terms, category = null) {
        searching = true;
        searchResults = [];
        try {
            const data = await apiFetch('/search', { method: 'POST', body: JSON.stringify({ terms, category }) });
            searchQueryId = data.query_id;
            searchTerms = terms;
            searchNotice = data.notice;
            if (!data.peers) emitToast('Tak ada peer tersambung yang bisa ditanya.', 'warning');
            // Jawaban datang asinkron lewat p2p:listen — hasil ditarik belakangan.
            return data.query_id;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        } finally {
            searching = false;
        }
    }

    async function refreshSearchResults() {
        if (!searchQueryId) return;
        try {
            const data = await apiFetch(`/search/${searchQueryId}`);
            searchResults = data.results ?? [];
            searchNotice = data.notice ?? searchNotice;
            following = data.following ?? following;
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function follow(endpointId, note = null) {
        try {
            const data = await apiFetch('/follow', { method: 'POST', body: JSON.stringify({ endpoint_id: endpointId, note }) });
            following = data.following ?? following;
            await loadListings();
            emitToast(data.promoted ? `Mengikuti penjual — ${data.promoted} barang dipindahkan ke koleksimu.` : 'Mengikuti penjual.', 'success');
            return true;
        } catch (e) {
            emitToast(e.message, 'danger');
            return false;
        }
    }

    async function unfollow(endpointId, forget = false) {
        try {
            const data = await apiFetch(`/follow/${encodeURIComponent(endpointId)}${forget ? '?forget=1' : ''}`, { method: 'DELETE' });
            following = data.following ?? [];
            await loadListings();
            return true;
        } catch (e) {
            emitToast(e.message, 'danger');
            return false;
        }
    }

    // --- pesanan ----------------------------------------------------------

    async function orderAction(orderId, path, payload, successMessage) {
        try {
            const updated = await apiFetch(`/orders/${encodeURIComponent(orderId)}${path}`, {
                method: 'POST',
                body: JSON.stringify(payload),
            });
            await loadOrders();
            if (successMessage) emitToast(successMessage, 'success');
            return updated;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    async function submitOrder(payload) {
        try {
            const created = await apiFetch('/orders', { method: 'POST', body: JSON.stringify(payload) });
            await loadOrders();
            emitToast('Pesanan terkirim ke penjual.', 'success');
            return created;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    const sendContact = (orderId, payload) => orderAction(orderId, '/contact', payload, 'Alamat terkirim (terenkripsi, 1:1).');
    const reportPayment = (orderId, payload) => orderAction(orderId, '/report-payment', payload, 'Pembayaran dilaporkan.');
    const acceptOrder = (orderId, payload) => orderAction(orderId, '/accept', payload, 'Pesanan diterima dengan harga + ongkir final.');
    const shipOrder = (orderId, payload) => orderAction(orderId, '/ship', payload, 'Pengiriman tercatat & diberitahukan ke pembeli.');
    const confirmReceived = (orderId, payload) => orderAction(orderId, '/received', payload, 'Penerimaan tercatat.');
    const openDispute = (orderId, payload) => orderAction(orderId, '/dispute', payload, 'Catatan sengketa tersimpan & terkirim.');

    /** Pesanan lengkap termasuk alamat — HANYA saat pemakainya benar-benar meminta. */
    async function revealContact(orderId) {
        try {
            const data = await apiFetch(`/orders/${encodeURIComponent(orderId)}?reveal_contact=1`);
            return data.order?.contact?.details ?? null;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    // --- reputasi ---------------------------------------------------------

    async function issueReceipt(payload) {
        try {
            const created = await apiFetch('/receipts', { method: 'POST', body: JSON.stringify(payload) });
            await Promise.all([loadReceipts(), loadOrders()]);
            emitToast(created.notice, 'info');
            return created;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    async function countersignReceipt(receiptId, payload) {
        try {
            await apiFetch(`/receipts/${encodeURIComponent(receiptId)}/countersign`, { method: 'POST', body: JSON.stringify(payload) });
            await loadReceipts();
            emitToast('Kesaksian diakui — sekarang berbobot penuh di jaringan yang mengenal kalian berdua.', 'success');
            return true;
        } catch (e) {
            emitToast(e.message, 'danger');
            return false;
        }
    }

    async function reputationOf(endpointId) {
        try {
            return await apiFetch(`/reputation/${encodeURIComponent(endpointId)}`);
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    return {
        get selfEndpointId() { return selfEndpointId; },
        get listings() { return listings; },
        get myListings() { return myListings; },
        get followedListings() { return followedListings; },
        get following() { return following; },
        get orders() { return orders; },
        get buyerOrders() { return buyerOrders; },
        get sellerOrders() { return sellerOrders; },
        get orderNotices() { return orderNotices; },
        get receipts() { return receipts; },
        get searchQueryId() { return searchQueryId; },
        get searchTerms() { return searchTerms; },
        get searchResults() { return searchResults; },
        get searchNotice() { return searchNotice; },
        get searching() { return searching; },
        loadListings,
        loadOrders,
        loadReceipts,
        publishListing,
        retireListing,
        search,
        refreshSearchResults,
        follow,
        unfollow,
        submitOrder,
        sendContact,
        reportPayment,
        acceptOrder,
        shipOrder,
        confirmReceived,
        openDispute,
        revealContact,
        issueReceipt,
        countersignReceipt,
        reputationOf,
    };
}
