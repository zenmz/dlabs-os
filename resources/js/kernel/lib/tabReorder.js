/** Indeks sisip item yang diseret di antara item lain; `mids` = titik tengah (sumbu X) item lain berurutan. */
export function insertIndex(mids, pointerX) {
    for (let i = 0; i < mids.length; i++) {
        if (pointerX < mids[i]) return i;
    }
    return mids.length;
}

/** Salinan `list` dengan elemen di `from` dipindah ke `to`. */
export function moveItem(list, from, to) {
    if (from === to || from < 0 || from >= list.length) return list.slice();
    const next = list.slice();
    const [item] = next.splice(from, 1);
    next.splice(Math.max(0, Math.min(to, next.length)), 0, item);
    return next;
}

/** True kalau pergeseran pointer sudah melewati ambang sebelum drag dianggap dimulai. */
export function passedThreshold(startX, currentX, threshold = 6) {
    return Math.abs(currentX - startX) >= threshold;
}
