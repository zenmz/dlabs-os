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

export const PACKAGE_OFFER = 'dchat.package-offer';

// Tawaran yang sudah tersimpan di transkrip sebelum fitur ini pindah ke DChat memakai
// prefiks paket lamanya. Tetap dikenali, kalau tidak riwayatnya berubah jadi teks mentah.
const KINDS = new Set([PACKAGE_OFFER, 'dnode.package-offer']);

/** {kind,ref} → teks pesan yang dikirim lewat jalur pesan biasa. */
export function encodeCard({ kind, ref }) {
    return PREFIX + JSON.stringify({ kind, ref });
}

/** Teks pesan → {kind,ref} atau null (bukan kartu / rusak / jenis tak dikenal). */
export function parseCard(text) {
    if (typeof text !== 'string' || !text.startsWith(PREFIX)) return null;
    try {
        const p = JSON.parse(text.slice(PREFIX.length));
        if (KINDS.has(p?.kind) && REF.test(String(p?.ref ?? ''))) {
            return { kind: p.kind, ref: String(p.ref) };
        }
    } catch (_) {}
    return null;
}
