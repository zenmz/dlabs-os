// Kartu beraksi di dalam percakapan: tawaran paket dibawa sebagai SENTINEL TEKS di
// jalur pesan biasa, bukan sebagai bentuk value baru di doc CRDT.
//
// Alasannya bukan kerapian: value `msg:` punya dua bentuk yang sudah dipegang
// MailboxMessageFoldListener dan peer versi lama. Bentuk ketiga akan di-fold jadi teks
// kosong di jalur mailbox (tab tertutup) dan jadi gelembung kosong di peer lama — dua-duanya
// tanpa galat. Sentinel degradasinya jujur: yang tak mengenalinya melihat teksnya.
//
// Yang mengalir cuma POINTER `{kind, ref}`. Isi kartunya dibaca dari
// `GET /api/plugins/dchat/jobs/{ref}` di mesin masing-masing — nilai di doc CRDT ditulis
// peer, jadi ia klaim, bukan bukti.

const PREFIX = 'dlabsos:card:';
const REF = /^[A-Za-z0-9_:-]{1,120}$/;
// Kind of any package, so a card whose package is not installed here still parses as a card (ADR-123).
const KIND = /^[a-z0-9-]{1,64}\.[a-z0-9-]{1,64}$/;

export const PACKAGE_OFFER = 'dchat.package-offer';

// Tawaran yang sudah tersimpan di transkrip sebelum fitur ini pindah ke DChat memakai
// prefiks paket lamanya. Tetap dikenali, kalau tidak riwayatnya berubah jadi teks mentah.
const KINDS = new Set([PACKAGE_OFFER, 'dnode.package-offer']);

export function isPackageOffer(kind) {
    return KINDS.has(kind);
}

export function isCardKind(kind) {
    return KINDS.has(kind) || (typeof kind === 'string' && KIND.test(kind));
}

export function isCardRef(ref) {
    return typeof ref === 'string' && REF.test(ref);
}

/** {kind,ref} → teks pesan yang dikirim lewat jalur pesan biasa. */
export function encodeCard({ kind, ref }) {
    return PREFIX + JSON.stringify({ kind, ref });
}

/** Teks pesan → {kind,ref} atau null (bukan kartu / rusak / jenis tak dikenal). */
export function parseCard(text) {
    if (typeof text !== 'string' || !text.startsWith(PREFIX)) return null;
    try {
        const p = JSON.parse(text.slice(PREFIX.length));
        if (isCardKind(p?.kind) && REF.test(String(p?.ref ?? ''))) {
            return { kind: p.kind, ref: String(p.ref) };
        }
    } catch (_) {}
    return null;
}

/** Conversation-list preview: the owner's label when it resolves, otherwise a generic label naming the package. */
export function cardPreview(card, { labelFor, ownerOf, t }) {
    if (isPackageOffer(card.kind)) return t('offer.kind');
    return labelFor(card.kind) ?? t('card.generic', { slug: ownerOf(card.kind) ?? card.kind });
}
