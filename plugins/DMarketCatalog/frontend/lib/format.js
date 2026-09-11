// Format tampilan katalog. Bekerja pada offer TER-NORMALISASI store
// (camelCase: amountMinor/currency), beda dari dmarket/lib/format.js yang
// bekerja pada shape mentah server (snake_case) — plugin ini mandiri.

export function formatOfferPrice(offer) {
    const amount = (offer.amountMinor ?? 0).toLocaleString('id-ID');

    return `${offer.currency?.toUpperCase() ?? ''} ${amount}`;
}
