// Turns server occurrences into Scheduler/Calendar inputs for the dates on screen, in the owner's display zone.
import { addDays, daysBetween, startOfWeek, zoned } from './time.js';

const VARIANT = { busy: 'info', focus: 'success', free: 'info' };
// items from other packages' schedule sources are told apart from the owner's own events
const variantOf = (occ) => (occ.source ? 'warn' : VARIANT[occ.show_as] ?? 'info');

export function visibleDates(view, anchor, weekStart) {
    if (view === 'day') return [anchor];
    if (view === 'week') {
        const first = startOfWeek(anchor, weekStart);
        return Array.from({ length: 7 }, (_, i) => addDays(first, i));
    }
    const first = startOfWeek(`${anchor.slice(0, 7)}-01`, weekStart);
    return Array.from({ length: 42 }, (_, i) => addDays(first, i));
}

// One day of padding on both sides covers every zone offset; out-of-range occurrences are dropped client-side.
export function queryRange(dates) {
    return { from: `${addDays(dates[0], -1)}T00:00:00Z`, to: `${addDays(dates[dates.length - 1], 2)}T00:00:00Z` };
}

export function step(view, anchor, dir) {
    if (view === 'day') return addDays(anchor, dir);
    if (view === 'week') return addDays(anchor, 7 * dir);
    const [y, m] = anchor.split('-').map(Number);
    const d = new Date(Date.UTC(y, m - 1 + dir, 1));
    return d.toISOString().slice(0, 10);
}

export function toScheduler(occurrences, dates, tz) {
    const events = [];
    const allDayEvents = [];
    const first = dates[0];
    const afterLast = addDays(dates[dates.length - 1], 1);

    for (const occ of occurrences) {
        const variant = variantOf(occ);
        if (occ.all_day) {
            if (occ.end_date <= first || occ.start_date >= afterLast) continue;
            const from = occ.start_date < first ? first : occ.start_date;
            const to = occ.end_date > afterLast ? afterLast : occ.end_date;
            allDayEvents.push({ date: from, span: daysBetween(from, to), label: occ.title, variant, occ });
            continue;
        }
        const s = zoned(occ.start, tz);
        const e = zoned(occ.end, tz);
        const segments = [];
        for (const date of dates) {
            if (date < s.date || date > e.date) continue;
            const start = date === s.date ? s.hour : 0;
            const end = date === e.date ? e.hour : 24;
            if (end > start) segments.push({ date, start, end });
        }
        const multi = s.date !== e.date && !(e.hour === 0 && daysBetween(s.date, e.date) === 1);
        for (const seg of segments) {
            events.push({ ...seg, label: occ.title, variant, readonly: multi || !!occ.source, occ });
        }
    }
    return { events, allDayEvents };
}

// Chip times follow the locale like the Today card does; sorting still uses the zone-local 24 h time.
export function toMonth(occurrences, dates, tz, locale = undefined) {
    const out = [];
    const set = new Set(dates);
    const timeFmt = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', timeZone: tz });
    for (const occ of occurrences) {
        const variant = variantOf(occ);
        if (occ.all_day) {
            for (let d = occ.start_date; d < occ.end_date; d = addDays(d, 1)) {
                if (set.has(d)) out.push({ date: d, label: occ.title, variant, occ });
            }
            continue;
        }
        const s = zoned(occ.start, tz);
        if (set.has(s.date)) out.push({ date: s.date, label: `${timeFmt.format(new Date(occ.start))} ${occ.title}`, variant, occ, sortKey: s.time });
    }
    return out.sort((a, b) => (a.date === b.date ? (a.sortKey ?? '') .localeCompare(b.sortKey ?? '') : a.date.localeCompare(b.date)));
}
