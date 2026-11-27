<!-- Rail card: today's date, the next or current event, today's list; also hosts the reminder loop because it is always mounted. -->
<script>
    import { onDestroy, onMount } from 'svelte';
    import { WidgetCard, Row, Badge, EmptyState, Alert, Button, Muted } from '@dlabsos/ui';
    import { locale } from '@dlabsos/i18n';
    import { translateApiError } from '@dlabsos/kernel/lib/apiError.js';
    import { swallow } from '@dlabsos/kernel/lib/log.js';
    import { CHANGED_EVENT, holdsReminder, startReminderLoop } from './lib/reminderLoop.js';
    import MissedDialog from './MissedDialog.svelte';
    import StatusSwitch from '../../../plugins/DCalendar/frontend/components/StatusSwitch.svelte';
    import { CORE_TASKS, listSources, openSourceItem, sourceItems, toOccurrence } from '../../../plugins/DCalendar/frontend/lib/sources.js';

    export let ctx;

    const t = ctx.t;
    const TICK_MS = 30000;

    let prefs = null;
    let occurrences = [];
    let error = '';
    let loaded = false;
    let nowTick = Date.now();
    let tick;
    let stopLoop;
    let loadSeq = 0;
    let presence = null;
    let sourceOccs = [];
    const inFocus = () => presence?.presence === 'focus';

    $: tz = prefs?.timezone || Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
    $: todayIso = dateIn(nowTick, tz);
    $: dateTitle = new Intl.DateTimeFormat($locale, { weekday: 'long', day: 'numeric', month: 'long', timeZone: tz }).format(nowTick);
    $: timeFmt = new Intl.DateTimeFormat($locale, { hour: '2-digit', minute: '2-digit', timeZone: tz });
    $: allDay = [...occurrences, ...sourceOccs].filter((o) => o.all_day && o.start_date <= todayIso && o.end_date > todayIso);
    $: timed = occurrences.filter((o) => !o.all_day && dateIn(Date.parse(o.end) - 1, tz) >= todayIso && dateIn(Date.parse(o.start), tz) <= todayIso);
    $: current = timed.find((o) => Date.parse(o.start) <= nowTick && Date.parse(o.end) > nowTick) ?? null;
    $: next = timed.find((o) => Date.parse(o.start) > nowTick) ?? null;
    $: if (prefs && todayIso) load(todayIso);

    function dateIn(instant, zone) {
        return new Intl.DateTimeFormat('en-CA', { timeZone: zone, year: 'numeric', month: '2-digit', day: '2-digit' }).format(instant);
    }

    function duration(ms) {
        const minutes = Math.max(1, Math.round(ms / 60000));
        if (minutes < 60) return $t('duration.minutes', { n: minutes });
        return $t('duration.hours', { h: Math.floor(minutes / 60), m: minutes % 60 });
    }

    async function request(path, options = {}) {
        const res = await fetch(`${ctx.apiBase}${path}`, {
            ...options,
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        });
        const data = await res.json().catch(() => null);
        if (!res.ok) throw new Error(translateApiError(data));
        return data;
    }

    async function load(day) {
        const seq = ++loadSeq;
        const from = new Date(Date.parse(`${day}T00:00:00Z`) - 86400000).toISOString();
        const to = new Date(Date.parse(`${day}T00:00:00Z`) + 2 * 86400000).toISOString();
        try {
            const { occurrences: list } = await request(`/events?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`);
            if (seq !== loadSeq) return;
            occurrences = list;
            error = '';
            loadSources(seq, from, to);
        } catch (e) {
            if (seq === loadSeq) error = e.message;
        } finally {
            if (seq === loadSeq) loaded = true;
        }
    }

    // Package items (task deadlines and the like) join today's list read-only; a failing source is simply absent here.
    async function loadSources(seq, from, to) {
        let list = [];
        try {
            list = await listSources();
        } catch {
            return;
        }
        const hidden = new Set(prefs?.hidden_sources ?? []);
        const bySource = {};
        // each source lands as soon as it answers; a slow one never holds back the others
        for (const src of list.filter((s) => !hidden.has(s.id))) {
            sourceItems(src.id, from, to)
                .then((r) => {
                    if (seq !== loadSeq) return;
                    bySource[src.id] = (r.items ?? []).map((item) => toOccurrence(src.id, item));
                    sourceOccs = Object.values(bySource).flat();
                })
                .catch(swallow('dcalendar-today', `schedule source ${src.id} failed`));
        }
    }

    async function init() {
        error = '';
        try {
            ({ preferences: prefs } = await request('/preferences'));
            // the server needs the owner's zone for free/busy working hours even if the window is never opened
            const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
            if (zone && !prefs.timezone && prefs.detected_timezone !== zone) {
                request('/preferences', { method: 'PUT', body: JSON.stringify({ detected_timezone: zone }) })
                    .then((r) => (prefs = r.preferences))
                    .catch(swallow('dcalendar-today', 'could not record the browser time zone'));
            }
        } catch (e) {
            error = e.message;
            loaded = true;
        }
    }

    function openCalendar(date, occ = null) {
        ctx.openWindow({ pluginSlug: 'dcalendar', title: 'DCalendar', width: 1100, height: 720, args: { date, view: 'day', occurrence: occ?.id ?? null } });
    }

    function reminderBody(r) {
        const when = r.all_day ? $t('allDay') : timeFmt.format(Date.parse(r.start));
        return r.location ? $t('reminder.bodyWithLocation', { time: when, location: r.location }) : when;
    }

    function notify(r) {
        const body = reminderBody(r);
        const date = r.all_day ? r.start_date : dateIn(Date.parse(r.start), tz);
        // High priority: the user set this reminder, so it stays on screen and passes DND unless DND forbids that.
        ctx.notify.send({
            kind: 'reminder',
            title: r.title,
            body,
            priority: 'high',
            icon: 'calendar-check',
            dedupe_key: `${r.event_id}|${r.occurrence_start}|${r.offset_minutes}`,
            group_key: `event:${r.event_id}`,
            intent: { slug: 'dcalendar', args: { date, view: 'day', occurrence: null } },
        }).catch(() => ctx.ui.toast({ title: r.title, message: body, duration: 0 }));
    }

    const reload = () => prefs && load(todayIso);

    onMount(() => {
        init();
        tick = setInterval(() => (nowTick = Date.now()), TICK_MS);
        window.addEventListener(CHANGED_EVENT, reload);
        stopLoop = startReminderLoop({
            request,
            notify,
            // events changed in another tab or by the API reach the card at the next poll
            onPoll: reload,
            shouldHold: (r) => holdsReminder(presence, r),
            isHolding: inFocus,
            onMissed: (reminders) => ctx.ui.dialog({ title: $t('missed.title'), component: MissedDialog, props: { t, reminders, describe: reminderBody } }),
        });
    });

    onDestroy(() => {
        clearInterval(tick);
        window.removeEventListener(CHANGED_EVENT, reload);
        stopLoop?.();
    });
</script>

<div class="dcalendar-today">
    <WidgetCard>
        <div class="dcalendar-today-body">
            <div class="dcalendar-today-head">
                <button type="button" class="dcalendar-today-date" on:click={() => openCalendar(todayIso)}>{dateTitle}</button>
                {#if prefs}
                    <StatusSwitch {t} locale={$locale} {tz} {prefs} {occurrences} nowMs={nowTick} bind:presence />
                {/if}
            </div>

            {#if error}
                <Alert variant="danger">{error}</Alert>
                <Button on:click={init}>{$t('retry')}</Button>
            {:else if loaded}
                {#if current}
                    <button type="button" class="dcalendar-today-next is-now" on:click={() => openCalendar(todayIso, current)}>
                        <span class="dcalendar-today-next-title">{current.title}</span>
                        <Muted text={$t('next.now', { time: duration(Date.parse(current.end) - nowTick) })} />
                    </button>
                {:else if next}
                    <button type="button" class="dcalendar-today-next" on:click={() => openCalendar(todayIso, next)}>
                        <span class="dcalendar-today-next-title">{next.title}</span>
                        <Muted text={$t('next.in', { time: duration(Date.parse(next.start) - nowTick) })} />
                    </button>
                {/if}

                {#if allDay.length || timed.length}
                    <div class="dcalendar-today-list">
                        {#each allDay as occ (occ.id)}
                            {#if occ.source}
                                <button type="button" class="dcalendar-today-source" on:click={() => openSourceItem(ctx, occ).then((res) => res === CORE_TASKS && ctx.ui.toast($t('coreTask')))}>
                                    <span class="dcalendar-today-next-title">{occ.title}</span>
                                    <Badge variant="warn">{$t('due')}</Badge>
                                </button>
                            {:else}
                                <Row title={occ.title}>
                                    <svelte:fragment slot="badges"><Badge variant="neutral">{$t('allDay')}</Badge></svelte:fragment>
                                </Row>
                            {/if}
                        {/each}
                        {#each timed as occ (occ.id)}
                            <Row title={occ.title} description={`${timeFmt.format(Date.parse(occ.start))}–${timeFmt.format(Date.parse(occ.end))}`} />
                        {/each}
                    </div>
                {:else}
                    <EmptyState compact>{$t('empty')}</EmptyState>
                {/if}
            {/if}
        </div>
    </WidgetCard>
</div>

<style>
    .dcalendar-today {
        width: 100%;
        height: 100%;
        container-type: size;
        /* named: WidgetCard is a size container too, and the thresholds below are measured against the whole card */
        container-name: dcalendar-today;
    }
    /* a tighter inset than the card default: the 4-column minimum card needs the width for the status picker */
    .dcalendar-today :global(.dlabsos-widget-card) {
        padding: var(--dlabsos-space-3);
    }
    .dcalendar-today-body {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-2);
        flex: 1;
        min-height: 0;
        box-sizing: border-box;
    }
    .dcalendar-today-head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: var(--dlabsos-space-2);
        min-width: 0;
    }
    .dcalendar-today-head > :global(*) {
        min-width: 0;
        max-width: 100%;
    }
    .dcalendar-today-date {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    /* a narrow card drops the "set by you until …" sublabel; the chosen expiry stays checked in the status menu */
    @container dcalendar-today (max-width: 26rem) {
        .dcalendar-today-head :global(.dlabsos-picker-badge) {
            display: none;
        }
    }
    .dcalendar-today-date,
    .dcalendar-today-next {
        border: none;
        background: transparent;
        padding: 0;
        text-align: left;
        color: inherit;
        cursor: pointer;
    }
    .dcalendar-today-date {
        font-size: var(--dlabsos-fs-md);
        font-weight: var(--dlabsos-fw-semibold);
    }
    .dcalendar-today-next {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-1);
        padding: var(--dlabsos-space-2);
        border-radius: var(--dlabsos-radius-md);
        background: var(--dlabsos-fill-secondary);
    }
    .dcalendar-today-next.is-now {
        border-left: 3px solid var(--dlabsos-blue);
    }
    .dcalendar-today-next-title {
        font-weight: var(--dlabsos-fw-medium);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .dcalendar-today-date:focus-visible,
    .dcalendar-today-next:focus-visible {
        outline: 2px solid var(--dlabsos-blue);
        outline-offset: 2px;
    }
    .dcalendar-today-source {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--dlabsos-space-2);
        width: 100%;
        padding: var(--dlabsos-space-2);
        border: none;
        background: transparent;
        color: inherit;
        text-align: left;
        cursor: pointer;
    }
    .dcalendar-today-source:focus-visible {
        outline: 2px solid var(--dlabsos-blue);
        outline-offset: -2px;
    }
    .dcalendar-today-list {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
    }
    /* a short card keeps only the date and the next event */
    @container dcalendar-today (max-height: 9rem) {
        .dcalendar-today-list,
        .dcalendar-today :global(.dlabsos-empty) {
            display: none;
        }
    }
</style>
