// Logging kernel — satu sumber tunggal untuk pola `console.warn('[modul] pesan', err)`
// yang sebelumnya tersebar ad-hoc (dan sebagian ditelan diam-diam lewat `.catch(() => {})`).
// Dipakai di store yang menulis/membaca state server-side (window/widget/dock/theme/
// skin/background/sidebar-layout, p2p) supaya kegagalan tetap meninggalkan jejak yang
// bisa dicari — TANPA mengganggu user (tidak ada toast; lihat 00-desktop-kernel.md
// utk kapan boleh eskalasi ke `ctx.ui.toast`).
//
// Bukan modul baru dari nol: mengangkat & menyatukan dua salinan identik helper
// "bungkus callback listener, telan+log exception-nya" yang sebelumnya berdiri
// sendiri-sendiri di p2p/client.js (`safe()`) dan license/client.js (`notify()`).

export function warn(scope, message, error) {
    console.warn(`[${scope}] ${message}`, error);
}

// Pengganti `.catch(() => {})` satu-baris: `.catch(swallow('dockStore', 'Gagal simpan urutan dock'))`.
// Mengembalikan fungsi (bukan langsung memanggil warn) supaya bisa dipasang sebagai
// argumen `.catch()` tanpa closure tambahan di tiap call-site.
export function swallow(scope, message) {
    return (error) => warn(scope, message, error);
}

// Pembungkus callback listener — exception di dalam `fn` tak boleh menjatuhkan
// pemanggil (dispatcher event/notify), tapi juga tak boleh hilang tanpa jejak.
export function safeCall(scope, fn, arg) {
    try {
        fn(arg);
    } catch (error) {
        warn(scope, 'listener error', error);
    }
}
