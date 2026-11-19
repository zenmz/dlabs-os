export const WINDOW_TITLE_MAX = 200;

/** Judul window yang boleh disimpan, atau `null` bila bukan teks yang tampil (kosong, bukan string). */
export function cleanWindowTitle(raw) {
    if (typeof raw !== 'string') return null;
    const title = raw.replace(/\s+/g, ' ').trim().slice(0, WINDOW_TITLE_MAX);
    return title === '' ? null : title;
}
