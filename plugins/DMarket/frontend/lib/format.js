// Format tampilan storefront — offer/produk asli dari MarketStore (product_id,
// display_name, available_kinds, amount_minor, dst), BUKAN lagi shape mock.

export function formatOfferPrice(offer) {
    const amount = (offer.amount_minor ?? 0).toLocaleString('id-ID');

    return `${offer.currency?.toUpperCase() ?? ''} ${amount}`;
}

export function offerPriceType(offer) {
    return offer.kind === 'subscription' ? 'subscription' : 'lifetime';
}

/** Kartu storefront dari ProductDefinition + offer termurah/pertama (dlabsos-core cuma 1 produk). */
export function toStorefrontCard(product, offers) {
    if (!product) return null;
    const offer = offers[0] ?? null;

    return {
        id: product.product_id,
        name: product.display_name,
        tagline: product.description,
        description: product.description,
        icon: 'app-window',
        badge: offer ? (offerPriceType(offer) === 'subscription' ? 'Langganan' : 'Lifetime') : null,
        vendor: 'DLabs',
        vendorVerified: true,
        price: offer ? formatOfferPrice(offer) : null,
        priceType: offer ? offerPriceType(offer) : null,
        comingSoon: offer === null,
    };
}
