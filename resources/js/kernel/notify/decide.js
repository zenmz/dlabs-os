// Pure presentation rules for the notify host; node --test covers them in notify/__tests__/decide.test.js.

/** Manual switch, a moment (`until`), or a daily schedule that may cross midnight. */
export function dndActive(dnd, now) {
    if (!dnd) return false;
    if (dnd.manual) return true;
    if (dnd.until && now < new Date(dnd.until)) return true;
    const s = dnd.schedule;
    if (!s?.enabled || !s.from || !s.to || s.from === s.to) return false;
    const hm = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
    return s.from < s.to ? hm >= s.from && hm < s.to : hm >= s.from || hm < s.to;
}

/**
 * @param {object} n  notification payload (source, kind, priority, meta.present)
 * @param {object} o
 * @param {object} o.prefs  notifications.prefs
 * @param {'show'|'mute'|'silent'} [o.filter]  the source package's own verdict; silent keeps the row but shows nothing
 * @param {boolean} o.focused  page visible and focused
 * @param {boolean} o.osAllowed  Notification permission granted
 * @param {Date} o.now
 * @returns {{ toast: boolean, os: boolean, sound: boolean }}
 */
export function decide(n, { prefs, filter = 'show', focused, osAllowed, now }) {
    const none = { toast: false, os: false, sound: false };
    const pkg = prefs?.packages?.[n.source] ?? {};

    if (pkg.enabled === false || pkg.kinds?.[n.kind] === false) return none;
    if (filter === 'silent') return none;

    const present = n.meta?.present ?? 'auto';
    if (present === 'silent') return none;

    const high = n.priority === 'high';
    if (dndActive(prefs?.dnd, now) && !(high && prefs?.dnd?.allow_high !== false)) return none;

    const sound = prefs?.sound !== false && pkg.sound !== false && filter !== 'mute';
    if (present === 'sound') return { ...none, sound };

    const wantsOs = !focused && prefs?.os !== false && pkg.os !== false && osAllowed;
    const wantsToast = prefs?.toast !== false && pkg.toast !== false && (focused || !wantsOs);

    return { toast: wantsToast, os: wantsOs, sound };
}
