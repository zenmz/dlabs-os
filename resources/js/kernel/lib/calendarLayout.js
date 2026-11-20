// Pure date/layout helpers for the Calendar and Scheduler components (no DOM, no stores).

const UTC_SUNDAY = Date.UTC(2023, 0, 1);
const DAY_MS = 86400000;

export function isoDate(d) {
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

export function parseIsoDate(iso) {
    const [y, m, d] = iso.split('-').map(Number);
    return new Date(y, m - 1, d);
}

// weekStart: 0 = Sunday … 6 = Saturday.
export function weekdayLabels(locale, weekStart = 0, style = 'short') {
    const f = new Intl.DateTimeFormat(locale, { weekday: style, timeZone: 'UTC' });
    return Array.from({ length: 7 }, (_, i) => f.format(new Date(UTC_SUNDAY + ((weekStart + i) % 7) * DAY_MS)));
}

export function monthLabel(locale, year, month) {
    return new Intl.DateTimeFormat(locale, { month: 'long', year: 'numeric', timeZone: 'UTC' }).format(new Date(Date.UTC(year, month, 1)));
}

export function dateLabel(locale, iso) {
    const [y, m, d] = iso.split('-').map(Number);
    return new Intl.DateTimeFormat(locale, { weekday: 'short', day: 'numeric', timeZone: 'UTC' }).format(new Date(Date.UTC(y, m - 1, d)));
}

// 6 weeks x 7 days, starting on `weekStart` on or before the 1st.
export function monthCells(year, month, weekStart = 0) {
    const first = new Date(year, month, 1);
    const offset = (first.getDay() - weekStart + 7) % 7;
    return Array.from({ length: 42 }, (_, i) => {
        const d = new Date(year, month, 1 - offset + i);
        return { date: d, key: isoDate(d), inMonth: d.getMonth() === month };
    });
}

// Returns [{lane, lanes}] in input order; lanes = width of the overlap cluster, so touching items stay full width.
export function layoutLanes(items, getStart = (x) => x.start, getEnd = (x) => x.end) {
    const order = items
        .map((item, index) => ({ index, start: getStart(item), end: getEnd(item) }))
        .sort((a, b) => a.start - b.start || b.end - a.end);
    const result = new Array(items.length);
    let cluster = [];
    let laneEnds = [];
    let clusterEnd = -Infinity;

    const flush = () => {
        for (const c of cluster) result[c.index].lanes = laneEnds.length;
        cluster = [];
        laneEnds = [];
    };

    for (const it of order) {
        if (it.start >= clusterEnd) {
            flush();
            clusterEnd = -Infinity;
        }
        let lane = laneEnds.findIndex((end) => end <= it.start);
        if (lane === -1) {
            lane = laneEnds.length;
            laneEnds.push(it.end);
        } else {
            laneEnds[lane] = it.end;
        }
        result[it.index] = { lane, lanes: 0 };
        cluster.push(it);
        clusterEnd = Math.max(clusterEnd, it.end);
    }
    flush();
    return result;
}

export function snapHour(hour, snapMinutes = 15) {
    const step = snapMinutes / 60;
    return Math.round(hour / step) * step;
}

// Moves [start, end) by `delta` hours, keeping its length inside [min, max].
export function shiftRange(start, end, delta, min, max) {
    const length = end - start;
    const s = Math.min(Math.max(start + delta, min), max - length);
    return { start: s, end: s + length };
}

export function resizeEnd(start, end, delta, minLength, max) {
    return Math.min(Math.max(end + delta, start + minLength), max);
}

// Column index of an event: `date` (with a `dates` column list) wins over `day`.
export function columnOf(ev, dates) {
    if (ev.date != null && Array.isArray(dates)) return dates.indexOf(ev.date);
    return ev.day ?? -1;
}

// Off-hours bands for one column: `work` is {start, end} or null (whole column off).
export function offHourBands(work, startHour, endHour) {
    if (!work) return [{ start: startHour, end: endHour }];
    const bands = [];
    if (work.start > startHour) bands.push({ start: startHour, end: Math.min(work.start, endHour) });
    if (work.end < endHour) bands.push({ start: Math.max(work.end, startHour), end: endHour });
    return bands.filter((b) => b.end > b.start);
}
