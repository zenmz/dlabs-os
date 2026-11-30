// DMarket buyer & developer domain model (Svelte 5 runes), backed by DMarketBuyerController & DMarketSubmissionController.
import { tSync } from '@dlabsos/i18n';

const t = (key, params) => tSync(key, params, 'dmarket');

export function createBuyerStore({ toast, apiBase } = {}) {
    const emitToast = (message, variant = 'info') => toast?.({ message, variant });

    async function apiFetch(path, options = {}) {
        const isForm = options.body instanceof FormData;
        const headers = isForm
            ? { Accept: 'application/json', ...(options.headers ?? {}) }
            : { 'Content-Type': 'application/json', Accept: 'application/json', ...(options.headers ?? {}) };

        const res = await fetch(`${apiBase}${path}`, {
            ...options,
            headers,
        });
        const body = res.status === 204 ? null : await res.json().catch(() => null);
        if (!res.ok) {
            throw new Error(body?.message ?? t('store.requestFailed', { status: res.status }));
        }
        return body;
    }

    let product = $state(null);
    let offers = $state([]);
    let products = $state([]);
    let catalogSettling = $state(false);
    let orders = $state([]);
    let licenses = $state([]);
    let trials = $state([]);
    let gateReadiness = $state(null);
    let freshness = $state(null);
    let loadingCatalog = $state(false);

    let reachableContacts = $state([]);
    let nearbyPeers = $state([]);
    let loadingNearby = $state(false);

    let stores = $state([]);
    let ownProfile = $state(null);
    let ownEndpointId = $state(null);
    let loadingStores = $state(false);
    let savingProfile = $state(false);
    let localPlugins = $state([]);
    let loadingLocalPlugins = $state(false);
    let submissions = $state([]);
    let submittingApp = $state(false);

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

    async function loadNearby() {
        loadingNearby = true;
        try {
            const data = await apiFetch('/discovery/nearby');
            reachableContacts = data.reachable_contacts ?? [];
            nearbyPeers = data.nearby_peers ?? [];
        } catch {
            reachableContacts = [];
            nearbyPeers = [];
        } finally {
            loadingNearby = false;
        }
    }

    async function connectPeer(endpointId) {
        try {
            await apiFetch('/discovery/connect', {
                method: 'POST',
                body: JSON.stringify({ endpoint_id: endpointId }),
            });
            emitToast(t('discovery.connected', { id: endpointId.slice(0, 10) }), 'success');
            await loadNearby();
            return true;
        } catch (e) {
            emitToast(e.message, 'danger');
            return false;
        }
    }

    async function loadStores() {
        loadingStores = true;
        try {
            const data = await apiFetch('/stores');
            stores = data.stores ?? [];
            ownProfile = data.own_profile ?? null;
            ownEndpointId = data.own_endpoint_id ?? null;
        } catch {
            stores = [];
        } finally {
            loadingStores = false;
        }
    }

    async function saveStoreProfile(payload) {
        savingProfile = true;
        try {
            const data = await apiFetch('/store-profile', {
                method: 'PUT',
                body: JSON.stringify(payload),
            });
            ownProfile = data.profile ?? null;
            emitToast(t('stores.profileSaved'), 'success');
            await loadStores();
            return ownProfile;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        } finally {
            savingProfile = false;
        }
    }

    async function loadLocalPlugins() {
        loadingLocalPlugins = true;
        try {
            const data = await apiFetch('/local-plugins');
            localPlugins = data.plugins ?? [];
        } catch {
            localPlugins = [];
        } finally {
            loadingLocalPlugins = false;
        }
    }

    async function loadSubmissions() {
        try {
            const data = await apiFetch('/submissions');
            submissions = data.submissions ?? [];
        } catch {
            submissions = [];
        }
    }

    async function resendSubmission(submissionId) {
        try {
            const updated = await apiFetch(`/submissions/${submissionId}/resend`, { method: 'POST' });
            submissions = submissions.map((s) => (s.submission_id === submissionId ? updated : s));
            return updated;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    async function submitApp(formData) {
        submittingApp = true;
        try {
            const created = await apiFetch('/submissions', {
                method: 'POST',
                body: formData,
            });
            submissions = [created, ...submissions];
            emitToast(t('submit.success', { name: created.display_name }), 'success');
            return created;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        } finally {
            submittingApp = false;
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
            licenses = data.licenses ?? [];
            trials = data.trials ?? [];
            freshness = data.freshness ?? null;
            gateReadiness = data.gate_readiness ?? null;
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    // offer_hash pins the exact version and seller the buyer is looking at
    async function submitOrder({ offerId, offerHash, free, requestedTermDays, buyerNote, passphrase }) {
        try {
            const created = await apiFetch('/orders', {
                method: 'POST',
                body: JSON.stringify({ offer_id: offerId, offer_hash: offerHash ?? null, requested_term_days: requestedTermDays ?? null, buyer_note: buyerNote ?? null, passphrase }),
            });
            orders = [{ ...created, free: !!free }, ...orders];
            emitToast(t('store.orderSubmitted', { orderId: created.order_id }), 'success');
            return created;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    async function buyerKeyExists() {
        try {
            return !!(await apiFetch('/buyer-key')).exists;
        } catch {
            return true;
        }
    }

    async function createBuyerKey(passphrase) {
        try {
            await apiFetch('/buyer-key', { method: 'POST', body: JSON.stringify({ passphrase }) });
            return true;
        } catch (e) {
            emitToast(e.message, 'danger');
            return false;
        }
    }

    async function uploadPaymentProof(orderId, file) {
        const form = new FormData();
        form.append('proof', file);
        try {
            const res = await fetch(`${apiBase}/orders/${orderId}/payment-proof`, { method: 'POST', headers: { Accept: 'application/json' }, body: form });
            const body = await res.json().catch(() => null);
            if (!res.ok) throw new Error(body?.message ?? `HTTP ${res.status}`);

            return body.proof_blob_id;
        } catch (e) {
            emitToast(e.message, 'danger');

            return null;
        }
    }

    async function reportPayment(orderId, { transferReference, transferTimeClaimed, amountClaimed, proofBlobId, paymentChannel, passphrase }) {
        try {
            const updated = await apiFetch(`/orders/${orderId}/report-payment`, {
                method: 'POST',
                body: JSON.stringify({
                    transfer_reference: transferReference,
                    transfer_time_claimed: transferTimeClaimed ?? null,
                    amount_claimed: amountClaimed,
                    proof_blob_id: proofBlobId ?? null,
                    payment_channel: paymentChannel ? { kind: paymentChannel.kind, label: paymentChannel.label } : null,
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

    let packages = $state([]);
    let packagePlatform = $state('');
    let packageDetail = $state(null);
    let packageBusy = $state('');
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

    let unsubscribeRealtime = () => {};
    if (typeof window !== 'undefined' && typeof window.Echo !== 'undefined') {
        const orderChannel = window.Echo.channel('dmarket-orders');
        const licenseChannel = window.Echo.channel('licenses');

        orderChannel.listen('.dmarket.order-inbox-changed', () => loadOrders());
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
        destroy() { unsubscribeRealtime(); },
        get apiBase() { return apiBase; },
        get product() { return product; },
        get offers() { return offers; },
        get products() { return products; },
        offersFor(productId) {
            return products.find((e) => e.product?.product_id === productId)?.offers ?? [];
        },
        offerByHash(offerHash) {
            for (const entry of products) {
                const found = entry.offers?.find((o) => o.offer_hash === offerHash);
                if (found) return found;
            }

            return null;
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
        get reachableContacts() { return reachableContacts; },
        get nearbyPeers() { return nearbyPeers; },
        get loadingNearby() { return loadingNearby; },
        get stores() { return stores; },
        get ownProfile() { return ownProfile; },
        get ownEndpointId() { return ownEndpointId; },
        get loadingStores() { return loadingStores; },
        get savingProfile() { return savingProfile; },
        get localPlugins() { return localPlugins; },
        get loadingLocalPlugins() { return loadingLocalPlugins; },
        get submissions() { return submissions; },
        get submittingApp() { return submittingApp; },
        get packages() { return packages; },
        get packagePlatform() { return packagePlatform; },
        get packageDetail() { return packageDetail; },
        get packageBusy() { return packageBusy; },
        get rebuild() { return rebuild; },
        loadCatalog,
        loadStores,
        saveStoreProfile,
        loadNearby,
        connectPeer,
        loadLocalPlugins,
        loadSubmissions,
        submitApp,
        loadOrders,
        loadLicenses,
        submitOrder,
        reportPayment,
        uploadPaymentProof,
        buyerKeyExists,
        createBuyerKey,
        resendSubmission,
        cancelOrder,
        loadPackages,
        loadPackageDetail,
        fetchPackage,
        installPackage,
        loadRebuild,
    };
}
