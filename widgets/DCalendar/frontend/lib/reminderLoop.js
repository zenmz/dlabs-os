// Fires each reminder once per node: every tab schedules it, the server claim decides which tab shows it.
export const CHANGED_EVENT = 'dcalendar:changed';
const POLL_MS = 60000;
const HORIZON_MINUTES = 30;
const RETRY_EARLY_MS = 5000;

// Focus holds reminders of other events; a reminder of a focus event itself still fires.
export function holdsReminder(presence, reminder) {
    return presence?.presence === 'focus' && reminder.show_as !== 'focus';
}

const keyOf = (r) => `${r.event_id}|${r.occurrence_start}|${r.offset_minutes}`;

// Server clock minus local clock, from a server ISO timestamp; null when unparseable.
export function skewFrom(serverIso, localNow) {
    const t = Date.parse(serverIso ?? '');
    return Number.isNaN(t) ? null : t - localNow;
}

// Delay before retrying a claim the server judged early: its due time on the server clock, never sooner than the floor.
export function earlyRetryDelay(dueIso, localNow, skew, floor = RETRY_EARLY_MS) {
    return Math.max(Date.parse(dueIso) - (localNow + skew), floor);
}

export function startReminderLoop({ request, notify, onMissed, onPoll = () => {}, shouldHold = () => false, isHolding = () => false, onError = () => {} }) {
    const timers = new Map();
    const fired = new Set();
    let stopped = false;
    let missedOpen = false;
    // server clock minus local clock; the claim is judged by the server, so timers follow its time
    let skew = 0;

    const serverNow = () => Date.now() + skew;
    const learnSkew = (iso) => {
        const s = skewFrom(iso, Date.now());
        if (s !== null) skew = s;
    };
    function arm(r) {
        const key = keyOf(r);
        clearTimeout(timers.get(key));
        const delay = Date.parse(r.due_at) - serverNow();
        if (delay <= 0) fire(r);
        else timers.set(key, setTimeout(() => fire(r), delay));
    }

    async function fire(r) {
        const key = keyOf(r);
        timers.delete(key);
        if (stopped || fired.has(key)) return;
        // unclaimed while held: the next poll re-arms it, or once overdue it lands in the missed list after the hold
        if (shouldHold(r)) return;
        fired.add(key);
        try {
            const res = await request('/reminders/claim', {
                method: 'POST',
                body: JSON.stringify({ event_id: r.event_id, occurrence_start: r.occurrence_start, offset_minutes: r.offset_minutes }),
            });
            learnSkew(res.server_now);
            if (res.claimed) {
                notify(r);
            } else if (res.reason === 'early') {
                if (stopped) return;
                fired.delete(key);
                timers.set(key, setTimeout(() => fire(r), earlyRetryDelay(r.due_at, Date.now(), skew)));
            }
        } catch (e) {
            fired.delete(key);
            onError(e);
        }
    }

    async function refresh() {
        if (stopped) return;
        try {
            const { reminders, server_now: now } = await request(`/reminders/upcoming?horizon=${HORIZON_MINUTES}`);
            learnSkew(now);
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
                arm(r);
            }
        } catch (e) {
            onError(e);
        }
    }

    // Runs on every poll too, so a laptop waking from sleep gets the reminders it slept through; one dialog at a time.
    async function checkMissed() {
        if (missedOpen || stopped || isHolding()) return;
        missedOpen = true;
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
        } finally {
            missedOpen = false;
        }
    }

    const interval = setInterval(() => {
        refresh();
        checkMissed();
        onPoll();
    }, POLL_MS);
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
