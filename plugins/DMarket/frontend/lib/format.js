import { tSync } from '@dlabsos/i18n';

export function formatOfferPrice(offer) {
    const amount = (offer.amount_minor ?? 0).toLocaleString('id-ID');

    return `${offer.currency?.toUpperCase() ?? ''} ${amount}`;
}

export function offerPriceType(offer) {
    return offer.kind === 'subscription' ? 'subscription' : 'lifetime';
}

/** Storefront card from a ProductDefinition + its first offer. */
export function toStorefrontCard(product, offers) {
    if (!product) return null;
    const offer = offers[0] ?? null;

    return {
        id: product.product_id,
        name: product.display_name,
        tagline: product.description,
        description: product.description,
        icon: 'app-window',
        badge: offer ? (offerPriceType(offer) === 'subscription' ? tSync('badge.subscription', undefined, 'dmarket') : 'Lifetime') : null,
        vendor: 'DLabs',
        vendorVerified: true,
        price: offer ? formatOfferPrice(offer) : null,
        priceType: offer ? offerPriceType(offer) : null,
        comingSoon: offer === null,
    };
}
