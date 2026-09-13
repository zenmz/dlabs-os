// Helper waktu manusiawi untuk DChat (id-ID). Semua via Intl, zona lokal.

const HARI = ['Minggu', 'Senin', 'Selasa', 'Rabu', 'Kamis', 'Jumat', 'Sabtu'];

/** Jam:menit, mis. "19:56". */
export function fmtTime(ts) {
    try {
        return new Date(ts).toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit' });
    } catch (_) {
        return '';
    }
}

function startOfDay(d) {
    const x = new Date(d);
    x.setHours(0, 0, 0, 0);
    return x;
}

/** Beda hari kalender antara ts dan sekarang (0 = hari ini, 1 = kemarin, …). */
function dayDiff(ts, now = Date.now()) {
    return Math.round((startOfDay(now) - startOfDay(ts)) / 86400000);
}

/** True kalau dua ts di hari kalender yang sama. */
export function sameDay(a, b) {
    return startOfDay(a).getTime() === startOfDay(b).getTime();
}

/** Label pemisah hari di thread: "Hari ini" / "Kemarin" / "Senin, 12 Jul". */
export function fmtDayLabel(ts) {
    const d = dayDiff(ts);
    if (d <= 0) return 'Hari ini';
    if (d === 1) return 'Kemarin';
    try {
        return new Date(ts).toLocaleDateString('id-ID', {
            weekday: 'long', day: 'numeric', month: 'short',
            ...(dayDiff(ts) > 365 ? { year: 'numeric' } : {}),
        });
    } catch (_) {
        return '';
    }
}

/** Waktu relatif ringkas untuk daftar percakapan: "19:56" / "kemarin" / "Sen" / "12 Jul". */
export function fmtRelative(ts) {
    if (!ts) return '';
    const d = dayDiff(ts);
    if (d <= 0) return fmtTime(ts);
    if (d === 1) return 'kemarin';
    if (d < 7) return HARI[new Date(ts).getDay()].slice(0, 3);
    try {
        return new Date(ts).toLocaleDateString('id-ID', {
            day: 'numeric', month: 'short',
            ...(d > 365 ? { year: 'numeric' } : {}),
        });
    } catch (_) {
        return '';
    }
}

/** "terakhir dilihat" untuk presence offline. */
export function fmtLastSeen(ts) {
    if (!ts) return 'offline';
    const mins = Math.floor((Date.now() - ts) / 60000);
    if (mins < 1) return 'terakhir dilihat baru saja';
    if (mins < 60) return `terakhir dilihat ${mins} mnt lalu`;
    const d = dayDiff(ts);
    if (d <= 0) return `terakhir dilihat ${fmtTime(ts)}`;
    if (d === 1) return 'terakhir dilihat kemarin';
    return `terakhir dilihat ${fmtRelative(ts)}`;
}
