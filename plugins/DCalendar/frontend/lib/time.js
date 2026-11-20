// Display-zone date math with Intl only; dates are 'YYYY-MM-DD', instants are UTC ISO strings.

const partsCache = new Map();

function formatter(tz) {
    if (!partsCache.has(tz)) {
        partsCache.set(tz, new Intl.DateTimeFormat('en-CA', {
            timeZone: tz, year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23',
        }));
    }
    return partsCache.get(tz);
}

export function browserZone() {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
}

// Wall-clock parts of an instant in `tz`.
export function zoned(instant, tz) {
    const p = Object.fromEntries(formatter(tz).formatToParts(new Date(instant)).map((x) => [x.type, x.value]));
    return {
        date: `${p.year}-${p.month}-${p.day}`,
        hour: Number(p.hour) + Number(p.minute) / 60 + Number(p.second) / 3600,
        time: `${p.hour}:${p.minute}`,
    };
}

// UTC instant for a wall-clock time in `tz` (two passes settle DST gaps and overlaps).
export function fromZoned(date, hour, tz) {
    const [y, m, d] = date.split('-').map(Number);
    const h = Math.floor(hour);
    const min = Math.round((hour - h) * 60);
    const guess = Date.UTC(y, m - 1, d, h, min);
    let t = guess;
    for (let i = 0; i < 2; i++) {
        const z = zoned(t, tz);
        const [zy, zm, zd] = z.date.split('-').map(Number);
        const shown = Date.UTC(zy, zm - 1, zd, Math.floor(z.hour), Math.round((z.hour % 1) * 60));
        t += guess - shown;
    }
    return new Date(t).toISOString().replace('.000Z', 'Z');
}

export function addDays(date, n) {
    const [y, m, d] = date.split('-').map(Number);
    return new Date(Date.UTC(y, m - 1, d + n)).toISOString().slice(0, 10);
}

export function weekday(date) {
    const [y, m, d] = date.split('-').map(Number);
    return new Date(Date.UTC(y, m - 1, d)).getUTCDay();
}

export function startOfWeek(date, weekStart) {
    return addDays(date, -((weekday(date) - weekStart + 7) % 7));
}

export function daysBetween(a, b) {
    const [ay, am, ad] = a.split('-').map(Number);
    const [by, bm, bd] = b.split('-').map(Number);
    return Math.round((Date.UTC(by, bm - 1, bd) - Date.UTC(ay, am - 1, ad)) / 86400000);
}

export function today(tz, now = Date.now()) {
    return zoned(now, tz).date;
}

// Locale week start (0 = Sunday); Intl.Locale weekInfo is missing in some engines, Monday is the ISO fallback.
export function localeWeekStart(locale) {
    try {
        const loc = new Intl.Locale(locale);
        const info = loc.getWeekInfo?.() ?? loc.weekInfo;
        if (info?.firstDay) return info.firstDay % 7;
    } catch {
        // invalid tag: fall through to the ISO default
    }
    return 1;
}

export function hourToTime(hour) {
    const h = Math.floor(hour);
    const m = Math.round((hour - h) * 60);
    return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}`;
}

export function timeToHour(time) {
    const [h, m] = time.split(':').map(Number);
    return h + m / 60;
}
