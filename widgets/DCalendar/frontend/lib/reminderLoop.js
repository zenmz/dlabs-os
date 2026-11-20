// Fires each reminder once per node: every tab schedules it, the server claim decides which tab shows it.
export const CHANGED_EVENT = 'dcalendar:changed';
const POLL_MS = 60000;
const HORIZON_MINUTES = 30;

const keyOf = (r) => `${r.event_id}|${r.occurrence_start}|${r.offset_minutes}`;

export function startReminderLoop({ request, notify, onMissed, onError = () => {} }) {
    const timers = new Map();
    const fired = new Set();
    let stopped = false;

    async function fire(r) {
        const key = keyOf(r);
        timers.delete(key);
        if (stopped || fired.has(key)) return;
        fired.add(key);
        try {
            const { claimed } = await request('/reminders/claim', {
                method: 'POST',
                body: JSON.stringify({ event_id: r.event_id, occurrence_start: r.occurrence_start, offset_minutes: r.offset_minutes }),
            });
            if (claimed) notify(r);
        } catch (e) {
            fired.delete(key);
            onError(e);
        }
    }

    async function refresh() {
        if (stopped) return;
        try {
            const { reminders } = await request(`/reminders/upcoming?horizon=${HORIZON_MINUTES}`);
            const live = new Set(reminders.map(keyOf));
            for (const [key, id] of timers) {
                if (!live.has(key)) {
                    clearTimeout(id);
                    timers.delete(key);
                }
            }
            for (const r of reminders) {
                const key = keyOf(r);
                if (timers.has(key) || fired.has(key)) continue;
                const delay = Date.parse(r.due_at) - Date.now();
                if (delay <= 0) fire(r);
                else timers.set(key, setTimeout(() => fire(r), delay));
            }
        } catch (e) {
            onError(e);
        }
    }

    async function checkMissed() {
        try {
            const { reminders } = await request('/reminders/missed');
            if (reminders.length && !stopped) {
                await onMissed(reminders);
                await request('/reminders/dismiss', {
                    method: 'POST',
                    body: JSON.stringify({ items: reminders.map((r) => ({ event_id: r.event_id, occurrence_start: r.occurrence_start, offset_minutes: r.offset_minutes })) }),
                });
            }
        } catch (e) {
            onError(e);
        }
    }

    const interval = setInterval(refresh, POLL_MS);
    window.addEventListener(CHANGED_EVENT, refresh);
    refresh();
    checkMissed();

    return () => {
        stopped = true;
        clearInterval(interval);
        window.removeEventListener(CHANGED_EVENT, refresh);
        for (const id of timers.values()) clearTimeout(id);
        timers.clear();
    };
}
