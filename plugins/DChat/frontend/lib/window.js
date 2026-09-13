// Jendela riwayat percakapan — berapa banyak pesan TERAKHIR yang boleh masuk DOM.
//
// Kenapa ada: kalau riwayat panjang dirender seluruhnya, ribuan gelembung masuk DOM sekaligus
// dan scrollHeight membengkak jauh melebihi viewport — layout/paint jadi berat meski query DOM
// biasa tetap cepat (yang mahal daftarnya, bukan datanya). Riwayat penuh TETAP di memori (array
// objek JS murah); yang dibatasi HANYA yang dirender.
//
// Fungsi MURNI, tanpa runes — bisa diuji `node --test` (lib/__tests__/window.test.js), sama
// idiomnya dengan lib/blobs.js dan lib/mentions.js.

/** Ukuran jendela awal, dan besar tiap penambahan saat user scroll ke atas. */
export const WINDOW_STEP = 60;

/**
 * Ambil `shown` pesan TERAKHIR dari `list`.
 *
 * Perhatikan penanganan `shown` yang tak masuk akal (0, negatif, NaN, undefined): ia JATUH KE
 * `WINDOW_STEP`, **bukan** ke "tampilkan semuanya". Ini disengaja. Kalau suatu saat pemanggil
 * lupa mengoper `shown` atau me-resetnya ke 0, jatuh-ke-semua akan mengembalikan persis cacat
 * yang fungsi ini ada untuk mencegahnya — dan tanpa error apa pun, cuma tab yang berat lagi.
 *
 * @param {Array<object>} list daftar pesan urut lama→baru
 * @param {number} shown berapa yang boleh dirender
 * @returns {{ list: Array<object>, hiddenCount: number, hasOlder: boolean }}
 */
export function windowMessages(list, shown) {
    const src = Array.isArray(list) ? list : [];
    const n = Number.isFinite(shown) && shown > 0 ? Math.floor(shown) : WINDOW_STEP;
    if (n >= src.length) return { list: src, hiddenCount: 0, hasOlder: false };
    return { list: src.slice(src.length - n), hiddenCount: src.length - n, hasOlder: true };
}
