// Penempatan lapisan mengambang yang muncul DI TITIK KURSOR (context menu &
// sejenisnya) supaya tak pernah keluar viewport.
//
// Kenapa ada: `kernel/desktop/ContextMenu.svelte` dulu menaruh menunya persis di
// `event.clientX/clientY` tanpa pemeriksaan apa pun. Klik kanan 30px dari pojok
// kanan-bawah membuat menu 160×137 meluber 130px ke kanan dan 107px ke bawah —
// hampir seluruh menu di luar layar. Gagalnya senyap: tak ada error, cuma menu
// yang tak bisa diklik.
//
// Ini SENGAJA bukan bagian dari atom `Menu` (`ui/layout/Menu.svelte`): kontrak
// atom itu eksplisit "look saja, konsumen yang mengatur posisi", dan sebagian
// konsumennya sudah berada di dalam `<Popover>`/bits-ui yang punya collision
// detection sendiri — clamp ganda malah merusak.
//
// Untuk lapisan yang ter-ANCHOR ke sebuah elemen (tooltip, dropdown, popover),
// jangan pakai modul ini — pakai bits-ui (`ui/feedback/Popover.svelte`,
// `Tooltip.svelte`), yang sudah membawa floating-ui.

/** Jarak aman minimum dari tepi viewport (px). */
export const DEFAULT_MARGIN = 8;

/**
 * Tempatkan kotak berukuran `width`×`height` di titik (`x`,`y`).
 *
 * Urutannya: coba arah normal (kanan-bawah dari titik) → kalau tak muat, FLIP ke
 * sisi seberang titik → kalau di-flip pun tak muat, clamp ke dalam viewport.
 * Flip didahulukan daripada clamp supaya menu tak pernah menutupi titik yang
 * baru saja diklik user.
 *
 * @param {object} o
 * @param {number} o.x titik kursor
 * @param {number} o.y titik kursor
 * @param {number} o.width lebar kotak terukur (0 = belum diukur, dianggap muat)
 * @param {number} o.height tinggi kotak terukur
 * @param {{w:number,h:number}} o.viewport
 * @param {number} [o.margin]
 * @returns {{x:number, y:number, maxHeight:number|null}} `maxHeight` non-null
 *          hanya kalau kotaknya memang lebih tinggi dari ruang yang tersedia —
 *          konsumen wajib memasang `overflow-y:auto` saat itu terjadi.
 */
export function placeAtPoint({ x, y, width, height, viewport, margin = DEFAULT_MARGIN }) {
    const vw = Math.max(0, viewport?.w ?? 0);
    const vh = Math.max(0, viewport?.h ?? 0);
    const w = Math.max(0, width ?? 0);
    const h = Math.max(0, height ?? 0);

    return {
        x: axis(x, w, vw, margin),
        y: axis(y, h, vh, margin),
        // Ruang yang benar-benar tersedia dihitung dari sisi TERLUAS di sekitar
        // titik — kalau kotaknya lebih tinggi dari itu, tak ada penempatan yang
        // menyelamatkannya, jadi ia harus jadi scrollable.
        maxHeight: h > 0 && h > widestSpan(y, vh, margin) ? Math.max(0, vh - margin * 2) : null,
    };
}

/**
 * Tahan kotak yang bisa DISERET supaya tak keluar dari batasnya.
 *
 * Beda dari `placeAtPoint`: tak ada flip. Kotak yang diseret harus mengikuti
 * pointer semirip mungkin — memindahkannya ke sisi seberang di tengah gerakan
 * akan terasa seperti bug. Yang dijamin cuma: tak pernah hilang dari layar.
 *
 * `bounds` bukan selalu viewport. `FloatingPanel` diposisikan `absolute` di
 * dalam kontainer ber-`position:relative`, jadi batasnya kontainer itu; PiP
 * `position:fixed`, jadi batasnya viewport.
 *
 * @param {object} o
 * @param {number} o.x
 * @param {number} o.y
 * @param {number} o.width
 * @param {number} o.height
 * @param {{w:number,h:number}} o.bounds
 * @param {number} [o.margin]
 * @returns {{x:number, y:number}}
 */
export function clampToBounds({ x, y, width, height, bounds, margin = DEFAULT_MARGIN }) {
    return {
        x: clampAxis(x, Math.max(0, width ?? 0), Math.max(0, bounds?.w ?? 0), margin),
        y: clampAxis(y, Math.max(0, height ?? 0), Math.max(0, bounds?.h ?? 0), margin),
    };
}

// Kotak yang lebih besar dari batasnya tetap ditahan di tepi awal — tepi awal
// yang terlihat lebih berguna daripada tepi akhir (judul & tombol ada di sana).
function clampAxis(point, size, extent, margin) {
    const min = margin;
    const max = extent - size - margin;
    if (max < min) return min;
    return Math.min(max, Math.max(min, point));
}

// Satu sumbu, dipakai untuk x maupun y — logikanya identik, cuma ganti dimensi.
function axis(point, size, extent, margin) {
    const min = margin;
    const max = extent - size - margin;

    // Kotak lebih besar dari viewport: mepetkan ke tepi awal, biarkan konsumen
    // yang menanganinya (scroll). Jangan dipaksa ke `max` yang negatif — itu
    // menaruhnya di luar layar dari sisi yang berlawanan.
    if (max < min) return min;

    if (point <= max) return Math.max(min, point); // arah normal muat

    const flipped = point - size; // buka ke sisi seberang titik
    if (flipped >= min) return flipped;

    return max; // flip pun tak muat → clamp
}

// Ruang terluas di sekitar `point` pada sumbu sepanjang `extent`.
function widestSpan(point, extent, margin) {
    const after = extent - point - margin;
    const before = point - margin;
    return Math.max(after, before, 0);
}
