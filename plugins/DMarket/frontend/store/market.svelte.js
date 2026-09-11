// store/market.svelte.js — DOMAIN MODEL DMarket Buyer (Svelte 5 runes).
// Tersambung ke DMarketBuyerController nyata (MarketStore/OrderService via
// app/Plugins/DMarket) — bukan lagi data mock. Scope pembelian TERKUNCI ke
// aktivasi OS `dlabsos-core` (satu produk), sesuai app/Plugins/DMarket.

export function createBuyerStore({ toast, apiBase } = {}) {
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

    let product = $state(null);
    let offers = $state([]);
    // Katalog jamak (gate G7b): storefront tak lagi cuma aktivasi OS. `product`/
    // `offers` di atas TETAP menunjuk `dlabsos-core` supaya layar aktivasi tak
    // ikut berubah — dua-duanya berasal dari respons yang sama.
    let products = $state([]);
    let catalogSettling = $state(false);
    let orders = $state([]);
    let licenses = $state([]);
    // Masa coba berjalan (tak punya baris entitlement sama sekali) & kesegaran
    // forest — dua keadaan yang sebelumnya tak punya tempat di UI mana pun.
    let trials = $state([]);
    let gateReadiness = $state(null);
    let freshness = $state(null);
    let loadingCatalog = $state(false);

    const pendingOrders = $derived(orders.filter((o) => !['delivered', 'rejected', 'cancelled', 'expired'].includes(o.status)));
    const historyOrders = $derived(orders.filter((o) => ['delivered', 'rejected', 'cancelled', 'expired'].includes(o.status)));

    async function loadCatalog() {
        loadingCatalog = true;
        try {
            const data = await apiFetch('/catalog');
            product = data.product;
            offers = data.offers ?? [];
            products = data.products ?? [];
            catalogSettling = !!data.catalog_settling;
        } catch (e) {
            emitToast(e.message, 'danger');
        } finally {
            loadingCatalog = false;
        }
    }

    async function loadOrders() {
        try {
            const data = await apiFetch('/orders');
            orders = data.orders ?? [];
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function loadLicenses() {
        try {
            const data = await apiFetch('/licenses');
            // Termasuk yang TIDAK aktif — lisensi dicabut/kedaluwarsa yang hilang
            // dari layar tak menjelaskan apa-apa ke pemiliknya.
            licenses = data.licenses ?? [];
            trials = data.trials ?? [];
            freshness = data.freshness ?? null;
            gateReadiness = data.gate_readiness ?? null;
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function submitOrder({ offerId, requestedTermDays, buyerNote, passphrase }) {
        try {
            const created = await apiFetch('/orders', {
                method: 'POST',
                body: JSON.stringify({ offer_id: offerId, requested_term_days: requestedTermDays ?? null, buyer_note: buyerNote ?? null, passphrase }),
            });
            orders = [created, ...orders];
            emitToast(`Order diajukan: ${created.order_id}.`, 'success');
            return created;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    async function reportPayment(orderId, { transferReference, transferTimeClaimed, amountClaimed, proofBlobId, passphrase }) {
        try {
            const updated = await apiFetch(`/orders/${orderId}/report-payment`, {
                method: 'POST',
                body: JSON.stringify({
                    transfer_reference: transferReference,
                    transfer_time_claimed: transferTimeClaimed ?? null,
                    amount_claimed: amountClaimed,
                    proof_blob_id: proofBlobId ?? null,
                    passphrase,
                }),
            });
            orders = orders.map((o) => (o.order_id === orderId ? updated : o));
            emitToast('Pembayaran dilaporkan ke penjual.', 'success');
            return updated;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    async function cancelOrder(orderId, reasonCode = 'cancelled-by-buyer') {
        try {
            const updated = await apiFetch(`/orders/${orderId}/cancel`, {
                method: 'POST',
                body: JSON.stringify({ reason_code: reasonCode }),
            });
            orders = orders.map((o) => (o.order_id === orderId ? updated : o));
            emitToast(`Order ${orderId} dibatalkan.`, 'info');
            return updated;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    // --- Paket & instalasi (byte artifact) ---------------------------------
    // Lisensi = hak pakai, paket = byte-nya. Dua keadaan yang bisa berbeda:
    // lisensi aktif sementara byte belum sampai itu normal, jadi statusnya
    // dilacak terpisah dan bukan turunan dari status order.
    let packages = $state([]);
    let packagePlatform = $state('');
    let packageDetail = $state(null);
    let packageBusy = $state(''); // release_id yang sedang ditarik/dipasang
    let rebuild = $state(null);

    async function loadPackages() {
        try {
            const data = await apiFetch('/packages');
            packages = data.packages ?? [];
            packagePlatform = data.platform ?? '';
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    /** Detail = satu-satunya tempat byte benar-benar diverifikasi (sha256 s/d 64 MB). */
    async function loadPackageDetail(releaseId) {
        packageDetail = null;
        try {
            packageDetail = await apiFetch(`/packages/${encodeURIComponent(releaseId)}`);
        } catch (e) {
            emitToast(e.message, 'danger');
        }
        return packageDetail;
    }

    async function fetchPackage(releaseId) {
        packageBusy = releaseId;
        try {
            const result = await apiFetch(`/packages/${encodeURIComponent(releaseId)}/fetch`, { method: 'POST' });
            emitToast('Byte artifact diterima dan lolos verifikasi.', 'success');
            await Promise.all([loadPackages(), loadPackageDetail(releaseId)]);
            return result;
        } catch (e) {
            // Gagal menarik BUKAN kesalahan yang perlu dibungkam: daftar sumber
            // yang sudah dicoba ada di `delivery.attempts`, ditampilkan apa adanya.
            emitToast(e.message, 'danger');
            await loadPackages();
            return null;
        } finally {
            packageBusy = '';
        }
    }

    async function installPackage(releaseId) {
        packageBusy = releaseId;
        try {
            const result = await apiFetch(`/packages/${encodeURIComponent(releaseId)}/install`, { method: 'POST' });
            emitToast(`${result.name ?? result.slug} terpasang — menerapkan perubahan…`, 'success');
            await loadRebuild();
            return result;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        } finally {
            packageBusy = '';
        }
    }

    async function loadRebuild() {
        try {
            rebuild = await apiFetch('/packages/rebuild');
        } catch {
            rebuild = null;
        }
        return rebuild;
    }

    // Sinkronisasi realtime — objek order/lisensi tiba lewat mailbox P2P tanpa
    // ada satu pun klik di layar ini, jadi sebelumnya daftar cuma segar kalau
    // user kebetulan menekan refresh. Pola & toleransi Echo-absen menyalin
    // windowStore.js: tanpa `reverb:start`, semuanya tetap jalan, cuma manual.
    let unsubscribeRealtime = () => {};
    if (typeof window !== 'undefined' && typeof window.Echo !== 'undefined') {
        const orderChannel = window.Echo.channel('dmarket-orders');
        const licenseChannel = window.Echo.channel('licenses');

        orderChannel.listen('.dmarket.order-inbox-changed', () => loadOrders());
        // Lisensi berubah = order-nya besar kemungkinan ikut berpindah keadaan
        // (approved → delivered), jadi dua-duanya dimuat ulang.
        licenseChannel.listen('.license.entitlement-changed', () => {
            loadLicenses();
            loadOrders();
        });

        unsubscribeRealtime = () => {
            orderChannel.stopListening('.dmarket.order-inbox-changed');
            licenseChannel.stopListening('.license.entitlement-changed');
        };
    }

    return {
        /** Dipanggil saat plugin unmount — tanpa ini listener menumpuk tiap kali window dibuka ulang. */
        destroy() { unsubscribeRealtime(); },
        get product() { return product; },
        get offers() { return offers; },
        get products() { return products; },
        /** Offer milik satu produk — dipakai layar detail supaya tak selalu menampilkan offer aktivasi OS. */
        offersFor(productId) {
            return products.find((e) => e.product?.product_id === productId)?.offers ?? [];
        },
        get catalogSettling() { return catalogSettling; },
        get orders() { return orders; },
        get pendingOrders() { return pendingOrders; },
        get historyOrders() { return historyOrders; },
        get licenses() { return licenses; },
        get trials() { return trials; },
        get gateReadiness() { return gateReadiness; },
        get freshness() { return freshness; },
        get loadingCatalog() { return loadingCatalog; },
        get packages() { return packages; },
        get packagePlatform() { return packagePlatform; },
        get packageDetail() { return packageDetail; },
        get packageBusy() { return packageBusy; },
        get rebuild() { return rebuild; },
        loadCatalog,
        loadOrders,
        loadLicenses,
        submitOrder,
        reportPayment,
        cancelOrder,
        loadPackages,
        loadPackageDetail,
        fetchPackage,
        installPackage,
        loadRebuild,
    };
}
