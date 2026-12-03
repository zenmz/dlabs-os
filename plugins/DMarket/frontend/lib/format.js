import { tSync } from '@dlabsos/i18n';

export function formatOfferPrice(offer) {
    if (!offer) return '';
    if ((offer.amount_minor ?? 0) === 0) {
        return tSync('card.free', undefined, 'dmarket');
    }
    const amount = (offer.amount_minor ?? 0).toLocaleString('id-ID');
    const prefix = offer.currency?.toUpperCase() === 'IDR' ? 'Rp ' : `${offer.currency?.toUpperCase() ?? ''} `;

    return `${prefix}${amount}`;
}

export function formatOriginalPrice(offer) {
    if (!offer?.original_amount_minor) return null;
    const amount = offer.original_amount_minor.toLocaleString('id-ID');
    const prefix = offer.currency?.toUpperCase() === 'IDR' ? 'Rp ' : `${offer.currency?.toUpperCase() ?? ''} `;

    return `${prefix}${amount}`;
}

export function offerPriceType(offer) {
    return offer?.kind === 'subscription' ? 'subscription' : 'lifetime';
}

export function discountPercent(offer) {
    if (!offer?.original_amount_minor || offer.original_amount_minor <= offer.amount_minor) return null;

    return Math.round(((offer.original_amount_minor - offer.amount_minor) / offer.original_amount_minor) * 100);
}

export function resolveAssetUrl(apiBase, productId, fileOrBlobId, sellerEndpointId = null) {
    if (!fileOrBlobId) return '';
    if (/^[0-9a-f]{64}$/i.test(fileOrBlobId)) {
        const q = sellerEndpointId ? `?peer=${encodeURIComponent(sellerEndpointId)}` : '';

        return `${apiBase}/assets/${fileOrBlobId}${q}`;
    }
    if (productId?.startsWith('plugin:')) {
        const slug = productId.slice('plugin:'.length);
        const q = sellerEndpointId ? `?peer=${encodeURIComponent(sellerEndpointId)}` : '';

        return `${apiBase}/plugins/${encodeURIComponent(slug)}/assets/${encodeURIComponent(fileOrBlobId)}${q}`;
    }

    return `${apiBase}/assets/${encodeURIComponent(fileOrBlobId)}`;
}

/** Storefront card from a ProductDefinition + its offers. */
export function toStorefrontCard(product, offers = [], apiBase = '/api/plugins/dmarket') {
    if (!product) return null;
    const offer = offers[0] ?? null;
    const minKernel = product.compatibility?.min_kernel ?? '1.3.0';
    // Storefront blobs are pinned by the product's signer, which a reseller offer does not point to.
    const sellerPeer = (offers.find((o) => o.seller_cert_id === product.publisher_cert_id) ?? offer)?.seller_endpoint_id ?? null;
    // Signed `assets` carry blob ids the buyer can pull from the seller; `screenshots` filenames only resolve locally.
    const assets = product.assets ?? [];
    const byRole = (role) => assets.filter((a) => a.role === role).map((a) => a.blob_id);
    const shots = assets.length ? byRole('screenshot') : (product.screenshots ?? []);
    const iconFile = assets.length ? (byRole('icon')[0] ?? null) : (shots.find((f) => f.startsWith('icon')) ?? null);
    const bannerFile = assets.length
        ? (byRole('banner')[0] ?? null)
        : (shots.find((f) => f.startsWith('banner') || f.startsWith('store-hero')) ?? null);

    return {
        id: product.product_id,
        name: product.display_name,
        tagline: product.tagline || product.description,
        description: product.description,
        category: product.category || (product.product_id.startsWith('bundle:') ? 'bundles' : 'utilities'),
        icon: product.icon || (product.product_id === 'dlabsos-core' ? 'cpu' : 'app-window'),
        iconUrl: iconFile ? resolveAssetUrl(apiBase, product.product_id, iconFile, sellerPeer) : null,
        bannerUrl: bannerFile ? resolveAssetUrl(apiBase, product.product_id, bannerFile, sellerPeer) : null,
        bundleItems: product.bundle_items ?? null,
        assetPeer: sellerPeer,
        screenshots: assets.length ? shots : shots.filter((f) => !f.startsWith('icon')),
        minKernel,
        rating: product.rating ?? null,
        badge: offer
            ? (offerPriceType(offer) === 'subscription' ? tSync('badge.subscription', undefined, 'dmarket') : tSync('badge.lifetime', undefined, 'dmarket'))
            : null,
        vendor: product.store_name ?? offer?.store_name ?? tSync('card.communityStore', undefined, 'dmarket'),
        vendorVerified: Boolean(product.store_verified ?? offer?.store_verified ?? false),
        price: offer ? formatOfferPrice(offer) : null,
        originalPrice: offer ? formatOriginalPrice(offer) : null,
        discountPct: offer ? discountPercent(offer) : null,
        priceType: offer ? offerPriceType(offer) : null,
        isFree: offer ? (offer.amount_minor ?? 0) === 0 : false,
        isBundle: Array.isArray(product.bundle_items) && product.bundle_items.length > 0,
        comingSoon: offer === null,
        offers,
    };
}
