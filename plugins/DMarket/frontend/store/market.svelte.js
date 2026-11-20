// DMarket buyer domain model (Svelte 5 runes), backed by DMarketBuyerController.
import { tSync } from '@dlabsos/i18n';

const t = (key, params) => tSync(key, params, 'dmarket');

export function createBuyerStore({ toast, apiBase } = {}) {
    const emitToast = (message, variant = 'info') => toast?.({ message, variant });

    async function apiFetch(path, options = {}) {
        const res = await fetch(`${apiBase}${path}`, {
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            ...options,
        });
        const body = res.status === 204 ? null : await res.json().catch(() => null);
        if (!res.ok) {
            throw new Error(body?.message ?? t('store.requestFailed', { status: res.status }));
        }
        return body;
    }

    let product = $state(null);
    let offers = $state([]);
    // `product`/`offers` above still point at `dlabsos-core` so the activation screen keeps its shape; both come from the same response
    let products = $state([]);
    let catalogSettling = $state(false);
    let orders = $state([]);
    let licenses = $state([]);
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
            // includes inactive licenses: a revoked/expired one vanishing explains nothing to its owner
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
            emitToast(t('store.orderSubmitted', { orderId: created.order_id }), 'success');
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
            emitToast(t('store.paymentReported'), 'success');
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
            emitToast(t('store.orderCancelled', { orderId }), 'info');
            return updated;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    // packages: license state and byte state are tracked separately (an active license with bytes not yet arrived is normal)
    let packages = $state([]);
    let packagePlatform = $state('');
    let packageDetail = $state(null);
    let packageBusy = $state(''); // release_id being fetched/installed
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

    /** Detail is the only place bytes are actually verified (sha256 up to 64 MB). */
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
            emitToast(t('store.bytesVerified'), 'success');
            await Promise.all([loadPackages(), loadPackageDetail(releaseId)]);
            return result;
        } catch (e) {
            // the sources already tried are in `delivery.attempts` and shown as-is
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
            emitToast(t('store.installed', { name: result.name ?? result.slug }), 'success');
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

    // realtime sync: order/license objects arrive via P2P mailbox with no click here; works without Echo (manual refresh only)
    let unsubscribeRealtime = () => {};
    if (typeof window !== 'undefined' && typeof window.Echo !== 'undefined') {
        const orderChannel = window.Echo.channel('dmarket-orders');
        const licenseChannel = window.Echo.channel('licenses');

        orderChannel.listen('.dmarket.order-inbox-changed', () => loadOrders());
        // a license change likely moves its order too (approved -> delivered), so reload both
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
        /** Called on plugin unmount so Echo listeners do not pile up. */
        destroy() { unsubscribeRealtime(); },
        get product() { return product; },
        get offers() { return offers; },
        get products() { return products; },
        /** Offers of one product, so the detail screen does not always show the OS activation offer. */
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
