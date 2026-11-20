// Owner presence via the core agent-mesh API; the expiry choices are computed here and sent as an ISO `until`.
import { fromZoned, timeToHour, weekday, zoned } from './time.js';

export const PRESENCE_URL = '/api/agent-mesh/presence';
export const PRESENCE_CHANGED = 'dcalendar:presence';
export const STATUSES = ['online', 'busy', 'focus', 'away'];
export const DOT = { online: 'running', busy: 'danger', focus: 'info', away: 'warn', offline: 'stopped' };

async function call(method, body) {
    const res = await fetch(PRESENCE_URL, {
        method,
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        ...(body ? { body: JSON.stringify(body) } : {}),
    });
    const data = await res.json().catch(() => null);
    if (!res.ok) {
        const err = new Error(data?.message || `presence ${res.status}`);
        err.status = res.status;
        throw err;
    }
    return data;
}

export const fetchPresence = () => call('GET');

export async function setPresence(status, until) {
    const data = await call('PUT', { status, until });
    window.dispatchEvent(new CustomEvent(PRESENCE_CHANGED, { detail: data }));
    return data;
}

// The timed event running now with the latest end, so "until this event ends" covers back-to-back overlaps.
export function currentEventEnd(occurrences, nowMs) {
    let end = null;
    for (const o of occurrences) {
        if (o.all_day || o.show_as === 'free') continue;
        const s = Date.parse(o.start);
        const e = Date.parse(o.end);
        if (s <= nowMs && e > nowMs && (end === null || e > end)) end = e;
    }
    return end;
}

export function workdayEnd(prefs, tz, nowMs) {
    const { date, hour } = zoned(nowMs, tz);
    const h = prefs?.working_hours?.[String(weekday(date))];
    if (!h) return null;
    const end = timeToHour(h.end);
    return hour < end && hour >= timeToHour(h.start) ? Date.parse(fromZoned(date, end, tz)) : null;
}

// Expiry choices in menu order; `until` null means "until I change it".
export function expiryChoices({ nowMs, tz, prefs, occurrences }) {
    const out = [];
    const eventEnd = currentEventEnd(occurrences, nowMs);
    if (eventEnd) out.push({ key: 'event', until: eventEnd });
    out.push({ key: '30m', until: nowMs + 30 * 60000 }, { key: '1h', until: nowMs + 60 * 60000 });
    const dayEnd = workdayEnd(prefs, tz, nowMs);
    if (dayEnd) out.push({ key: 'workday', until: dayEnd });
    out.push({ key: 'changed', until: null });
    return out;
}

// Default expiry: the running event if any, else one hour, so a forgotten status still ends.
export function defaultExpiry(choices) {
    return choices.find((c) => c.key === 'event') ?? choices.find((c) => c.key === '1h');
}

// Where the shown status comes from: manual, a calendar block, or the lock/idle signal.
export function presenceSource(p) {
    if (!p) return null;
    if (p.presence === 'away' && p.manual?.status !== 'away') return { kind: 'locked' };
    if (p.manual) return { kind: 'manual', until: p.manual.until };
    if (p.calendar) return { kind: 'calendar', until: p.calendar.until };
    return null;
}
