// Human-friendly time helpers for DChat; `t` and `locale` are passed in by the caller, all dates via Intl in the local timezone.

/** Hour:minute, e.g. "19:56". */
export function fmtTime(ts, locale) {
    try {
        return new Date(ts).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' });
    } catch (_) {
        return '';
    }
}

function startOfDay(d) {
    const x = new Date(d);
    x.setHours(0, 0, 0, 0);
    return x;
}

/** Calendar-day difference between ts and now (0 = today, 1 = yesterday, …). */
function dayDiff(ts, now = Date.now()) {
    return Math.round((startOfDay(now) - startOfDay(ts)) / 86400000);
}

/** True when two timestamps fall on the same calendar day. */
export function sameDay(a, b) {
    return startOfDay(a).getTime() === startOfDay(b).getTime();
}

/** Day separator label in the thread: "Today" / "Yesterday" / "Monday, Jul 12". */
export function fmtDayLabel(ts, t, locale) {
    const d = dayDiff(ts);
    if (d <= 0) return t('time.today');
    if (d === 1) return t('time.yesterday');
    try {
        return new Date(ts).toLocaleDateString(locale, {
            weekday: 'long', day: 'numeric', month: 'short',
            ...(dayDiff(ts) > 365 ? { year: 'numeric' } : {}),
        });
    } catch (_) {
        return '';
    }
}

/** Compact relative time for the conversation list: "19:56" / "yesterday" / "Mon" / "Jul 12". */
export function fmtRelative(ts, t, locale) {
    if (!ts) return '';
    const d = dayDiff(ts);
    if (d <= 0) return fmtTime(ts, locale);
    if (d === 1) return t('time.yesterdayShort');
    if (d < 7) return new Date(ts).toLocaleDateString(locale, { weekday: 'short' });
    try {
        return new Date(ts).toLocaleDateString(locale, {
            day: 'numeric', month: 'short',
            ...(d > 365 ? { year: 'numeric' } : {}),
        });
    } catch (_) {
        return '';
    }
}

/** Last-seen label for offline presence. */
export function fmtLastSeen(ts, t, locale) {
    if (!ts) return t('time.offline');
    const mins = Math.floor((Date.now() - ts) / 60000);
    if (mins < 1) return t('time.lastSeenNow');
    if (mins < 60) return t('time.lastSeenMin', { n: mins });
    const d = dayDiff(ts);
    if (d <= 0) return t('time.lastSeenAt', { when: fmtTime(ts, locale) });
    if (d === 1) return t('time.lastSeenAt', { when: t('time.yesterdayShort') });
    return t('time.lastSeenAt', { when: fmtRelative(ts, t, locale) });
}
