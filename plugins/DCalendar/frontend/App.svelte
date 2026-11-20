<script>
    import { onDestroy, onMount } from 'svelte';
    import { Toolbar, Button, ButtonGroup, SegmentedControl, Split, Sidebar, Content, Calendar, Scheduler, SectionTitle, Checkbox, Muted } from '@dlabsos/ui';
    import { locale } from '@dlabsos/i18n';
    import { weekdayLabels } from '@dlabsos/kernel/lib/calendarLayout.js';
    import { createApi } from './lib/api.js';
    import { queryRange, step, toMonth, toScheduler, visibleDates } from './lib/layout.js';
    import { addDays, browserZone, fromZoned, hourToTime, localeWeekStart, timeToHour, today, weekday, zoned } from './lib/time.js';
    import EventDialog from './components/EventDialog.svelte';
    import ScopeDialog from './components/ScopeDialog.svelte';
    import SettingsDialog from './components/SettingsDialog.svelte';
    import StatusSwitch from './components/StatusSwitch.svelte';
    import ProposalDialog from './components/ProposalDialog.svelte';
    import { swallow } from '@dlabsos/kernel/lib/log.js';
    import { CORE_TASKS, SLOW_MS, listSources, openSourceItem, sourceItems, toOccurrence } from './lib/sources.js';

    export let ctx;

    const t = ctx.t;
    const api = createApi(ctx.apiBase);
    const zones = (Intl.supportedValuesOf?.('timeZone') ?? ['UTC']).map((z) => ({ value: z, label: z }));

    let prefs = null;
    let projects = [];
    const DATE_RE = /^\d{4}-\d{2}-\d{2}$/;
    const validDate = (d) => typeof d === 'string' && DATE_RE.test(d) && !Number.isNaN(Date.parse(`${d}T00:00:00Z`));

    let view = ['day', 'week', 'month'].includes(ctx.args?.view) ? ctx.args.view : 'week';
    let anchor = validDate(ctx.args?.date) ? ctx.args.date : null;
    let offArgs;
    let occurrences = [];
    let sources = [];
    let sourceOccs = {};
    let sourceState = {};
    let sourceSeq = 0;
    let proposals = [];
    const PROPOSAL_POLL_MS = 60000;
    let proposalTimer;
    let loading = false;
    let loadError = '';
    let loadSeq = 0;
    let nowTick = Date.now();
    let miniYear;
    let miniMonth;
    let monthYear;
    let monthMonth;
    let timer;

    $: tz = prefs?.timezone || browserZone();
    $: weekStart = prefs?.week_start ?? localeWeekStart($locale);
    $: todayDate = today(tz, nowTick);
    $: monthAnchor = monthYear === undefined ? null : `${monthYear}-${String(monthMonth + 1).padStart(2, '0')}-01`;
    $: dates = anchor && prefs ? visibleDates(view, view === 'month' ? monthAnchor ?? anchor : anchor, weekStart) : [];
    $: if (dates.length) load(dates);
    $: syncMini(anchor);
    $: navBase = view === 'month' ? monthAnchor ?? anchor : anchor;
    $: viewOptions = ['day', 'week', 'month'].map((v) => ({ value: v, label: $t(`view.${v}`) }));
    $: weekdayNames = weekdayLabels($locale, weekStart).map((label, i) => ({ day: (weekStart + i) % 7, label }));
    $: hidden = new Set(prefs?.hidden_sources ?? []);
    $: shown = [...occurrences, ...sources.filter((s) => !hidden.has(s.id)).flatMap((s) => sourceOccs[s.id] ?? [])];
    $: scheduled = view !== 'month' && dates.length ? toScheduler(shown, dates, tz) : { events: [], allDayEvents: [] };
    $: monthChips = view === 'month' && dates.length ? toMonth(shown, dates, tz, $locale) : [];
    $: workHours = dates.map((d) => {
        const h = prefs?.working_hours?.[String(weekday(d))];
        return h ? { start: timeToHour(h.start), end: timeToHour(h.end) } : null;
    });
    $: firstWork = Math.min(...workHours.filter(Boolean).map((h) => h.start), 8);
    $: nowMarker = { date: todayDate, hour: zoned(nowTick, tz).hour };
    $: visibleCount = view === 'month' ? new Set(monthChips.map((c) => c.occ.id)).size : new Set([...scheduled.events, ...scheduled.allDayEvents].map((e) => e.occ.id)).size;
    $: ctx.window?.setStatus?.({
        state: loadError ? 'failed' : 'idle',
        left: [loading ? { text: $t('status.loading'), spinner: true } : $t('status.events', { count: visibleCount }), loadError && { text: loadError, tone: 'danger' }],
        right: [{ text: $t('status.zone', { zone: tz }), tone: 'dim' }],
    });

    function syncMini(date) {
        if (!date) return;
        miniYear = Number(date.slice(0, 4));
        miniMonth = Number(date.slice(5, 7)) - 1;
    }

    // Each source is fetched on its own and drawn when it arrives; one marked slow after 2 s still lands later.
    async function loadSources(range) {
        const seq = ++sourceSeq;
        const { from, to } = queryRange(range);
        try {
            sources = await listSources();
        } catch {
            sources = [];
            return;
        }
        for (const src of sources) {
            sourceState = { ...sourceState, [src.id]: 'loading' };
            const slow = setTimeout(() => {
                if (seq === sourceSeq && sourceState[src.id] === 'loading') sourceState = { ...sourceState, [src.id]: 'slow' };
            }, SLOW_MS);
            sourceItems(src.id, from, to)
                .then((res) => {
                    if (seq !== sourceSeq) return;
                    sourceOccs = { ...sourceOccs, [src.id]: (res.items ?? []).map((item) => toOccurrence(src.id, item)) };
                    sourceState = { ...sourceState, [src.id]: res.status === 'ok' ? 'ok' : 'unavailable' };
                })
                .catch(() => {
                    if (seq === sourceSeq) sourceState = { ...sourceState, [src.id]: 'unavailable' };
                })
                .finally(() => clearTimeout(slow));
        }
    }

    async function toggleSource(id, show) {
        const next = show ? (prefs.hidden_sources ?? []).filter((x) => x !== id) : [...new Set([...(prefs.hidden_sources ?? []), id])];
        try {
            prefs = await api.savePreferences({ hidden_sources: next });
        } catch (e) {
            ctx.ui.toast({ message: e.message, variant: 'danger' });
        }
    }

    function openOccurrence(occ) {
        if (occ.source) {
            openSourceItem(ctx, occ).then((res) => {
                if (res === CORE_TASKS) ctx.ui.toast($t('sources.coreTask'));
                else if (!res) ctx.ui.toast({ message: $t('sources.notInstalled'), variant: 'warn' });
            });
            return;
        }
        openDialog(formFromOccurrence(occ), occ);
    }

    async function loadProposals() {
        try {
            proposals = await api.proposals();
        } catch (e) {
            proposals = [];
            swallow('dcalendar', 'could not load meeting proposals')(e);
        }
    }

    function openProposal(p) {
        const timeFmt = new Intl.DateTimeFormat($locale, { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', timeZone: tz });
        ctx.ui.dialog({
            title: p.title,
            component: ProposalDialog,
            props: {
                t, proposal: p, timeFmt,
                // the list refreshes even on failure: an expired proposal must leave the sidebar too
                onAccept: async (index, share) => {
                    try {
                        await api.acceptProposal(p.id, index, share);
                        ctx.ui.toast($t('proposals.accepted'));
                        reload();
                    } finally {
                        loadProposals();
                    }
                },
                onDecline: async () => {
                    try {
                        await api.declineProposal(p.id);
                    } finally {
                        loadProposals();
                    }
                },
            },
        });
    }

    async function load(range) {
        loadSources(range);
        const seq = ++loadSeq;
        loading = true;
        const { from, to } = queryRange(range);
        try {
            const list = await api.occurrences(from, to);
            if (seq !== loadSeq) return;
            occurrences = list;
            loadError = '';
        } catch (e) {
            if (seq !== loadSeq) return;
            loadError = e.message;
            ctx.ui.toast({ message: $t('toast.loadFailed', { message: e.message }), variant: 'danger' });
        } finally {
            if (seq === loadSeq) loading = false;
        }
    }
    // The Today card and its reminder loop live in another package and listen for this window event.
    function reload() {
        window.dispatchEvent(new CustomEvent('dcalendar:changed'));
        if (dates.length) load(dates);
    }
    // Asked on the save click itself: browsers only allow the prompt during a user gesture.
    function askNotificationPermission(f) {
        if (f.reminders.length && typeof Notification !== 'undefined' && Notification.permission === 'default') Notification.requestPermission();
    }

    // The month grid has its own arrows (bound year/month), so the anchor follows it when leaving month view.
    function navigate(next) {
        anchor = next;
        monthYear = Number(next.slice(0, 4));
        monthMonth = Number(next.slice(5, 7)) - 1;
        ctx.window?.setArgs?.({ view, date: anchor });
    }
    function setView(next) {
        if (view === 'month' && monthAnchor && anchor.slice(0, 7) !== monthAnchor.slice(0, 7)) anchor = monthAnchor;
        view = next;
        navigate(anchor);
    }

    function blankForm({ date, start = null, end = null, allDay = false }) {
        const s = start ?? Math.ceil(zoned(nowTick, tz).hour);
        const e = end ?? s + 0.5;
        const reminders = prefs.reminders[allDay ? 'all_day' : 'timed'];
        return {
            // all-day entries are mostly markers (trips, birthdays), so they do not block the day unless the owner says so
            title: '', all_day: allDay, tzid: tz, location: '', notes: '', show_as: allDay ? 'free' : 'busy', visibility: 'private', projectIndex: '',
            startDate: date, startTime: hourToTime(Math.min(s, 23.75)), endDate: e >= 24 ? addDays(date, 1) : date, endTime: hourToTime(e >= 24 ? e - 24 : e),
            prevStartDate: date, prevStartTime: hourToTime(Math.min(s, 23.75)),
            repeat: 'none', interval: 1, byday: [], ends: 'never', count: 10, until: addDays(date, 30), reminders: [...reminders],
        };
    }

    function formFromOccurrence(occ) {
        const r = occ.recurrence;
        const base = {
            title: occ.title, all_day: occ.all_day, tzid: occ.tzid, location: occ.location ?? '', notes: occ.notes ?? '', show_as: occ.show_as,
            visibility: occ.visibility, projectIndex: String(Math.max(0, projects.findIndex((p) => p.uid === occ.project_ref?.uid))),
            repeat: r?.freq ?? 'none', interval: r?.interval ?? 1, byday: r?.byday ?? [], ends: r?.count ? 'count' : r?.until ? 'until' : 'never',
            count: r?.count ?? 10, until: r?.until ?? '', reminders: [...occ.reminders],
        };
        if (occ.all_day) {
            return { ...base, startDate: occ.start_date, endDate: addDays(occ.end_date, -1), startTime: '09:00', endTime: '10:00', prevStartDate: occ.start_date, prevStartTime: '09:00' };
        }
        const s = zoned(occ.start, occ.tzid);
        const e = zoned(occ.end, occ.tzid);
        return { ...base, startDate: s.date, startTime: s.time, endDate: e.date, endTime: e.time, prevStartDate: s.date, prevStartTime: s.time };
    }

    function payloadFromForm(f) {
        const recurrence = f.repeat === 'none' ? null : {
            freq: f.repeat,
            interval: Number(f.interval) || 1,
            byday: f.repeat === 'weekly' ? f.byday : [],
            ...(f.ends === 'count' ? { count: Number(f.count) } : {}),
            ...(f.ends === 'until' && f.until ? { until: f.until } : {}),
        };
        const shared = f.visibility === 'shared' && projects[Number(f.projectIndex)];
        return {
            title: f.title.trim(), all_day: f.all_day, tzid: f.tzid, location: f.location || null, notes: f.notes || null, show_as: f.show_as,
            visibility: shared ? 'shared' : 'private',
            ...(shared ? { project_ref: { provider: shared.provider, uid: shared.uid, creator: shared.creator } } : {}),
            recurrence, reminders: f.reminders,
            ...(f.all_day
                ? { start_date: f.startDate, end_date: f.endDate }
                : { start: `${f.startDate}T${f.startTime}`, end: `${f.endDate}T${f.endTime}` }),
        };
    }

    async function askScope(title, props = {}) {
        return ctx.ui.dialog({ title, component: ScopeDialog, props: { t, ...props }, width: '22rem' });
    }

    async function saveOccurrence(occ, payload) {
        let scope = 'all';
        if (occ.recurring) {
            // all-day vs timed is a series property, so "this event" is not offered for that change
            scope = await askScope($t('scope.editTitle'), { allowThis: payload.all_day === occ.all_day });
            if (!scope) return false;
        }
        await api.update(occ.event_id, { ...payload, scope, original_start: occ.original_start });
        return true;
    }

    async function deleteOccurrence(occ) {
        let scope = 'all';
        if (occ.recurring) {
            scope = await askScope($t('scope.deleteTitle'), { confirmLabel: $t('action.delete') });
            if (!scope) return false;
        } else if (!(await ctx.ui.confirm({ message: $t('confirm.delete', { title: occ.title }), confirmLabel: $t('action.delete') }))) {
            return false;
        }
        await api.remove(occ.event_id, scope, occ.original_start);
        ctx.ui.toast($t('toast.deleted'));
        reload();
        return true;
    }

    function openDialog(form, occ = null) {
        ctx.ui.dialog({
            title: occ ? $t('event.editTitle') : $t('event.newTitle'),
            component: EventDialog,
            wide: true,
            props: {
                t, form, isNew: !occ, projects, zones, weekdays: weekdayNames,
                onSubmit: async (f) => {
                    askNotificationPermission(f);
                    const payload = payloadFromForm(f);
                    if (occ) {
                        if (!(await saveOccurrence(occ, payload))) return false;
                    } else {
                        await api.create(payload);
                    }
                    ctx.ui.toast($t('toast.saved'));
                    reload();
                },
                onDelete: occ ? () => deleteOccurrence(occ) : null,
            },
        });
    }

    function openCreate(opts) {
        if (prefs) openDialog(blankForm(opts));
    }

    // Drag gives display-zone hours; the payload is written in the event's own zone so the stored tzid is kept.
    async function applyTimes(occ, date, start, end) {
        const startUtc = fromZoned(date, start, tz);
        const endUtc = fromZoned(end >= 24 ? addDays(date, 1) : date, end >= 24 ? end - 24 : end, tz);
        const form = formFromOccurrence(occ);
        const s = zoned(startUtc, occ.tzid);
        const e = zoned(endUtc, occ.tzid);
        const payload = payloadFromForm({ ...form, startDate: s.date, startTime: s.time, endDate: e.date, endTime: e.time });
        try {
            if (await saveOccurrence(occ, payload)) ctx.ui.toast($t('toast.saved'));
        } catch (err) {
            ctx.ui.toast({ message: err.message, variant: 'danger' });
        }
        reload();
    }

    function onMove(e) {
        const { event, date, start, end } = e.detail;
        applyTimes(event.occ, date, start, end);
    }
    function onResize(e) {
        const { event, end } = e.detail;
        applyTimes(event.occ, event.date, event.start, end);
    }
    // A plain click picks the half hour it landed in; a drag keeps its exact snapped range.
    function onSlot(e) {
        const { date, start, end } = e.detail;
        const from = end === null ? Math.floor(start * 2) / 2 : start;
        openCreate({ date, start: from, end: end ?? from + 0.5 });
    }

    function openSettings() {
        ctx.ui.dialog({
            title: $t('settings.title'),
            component: SettingsDialog,
            wide: true,
            props: {
                t, prefs, zones, weekdays: weekdayNames,
                onSubmit: async (patch) => {
                    prefs = await api.savePreferences(patch);
                    ctx.ui.toast($t('toast.saved'));
                },
            },
        });
    }

    onMount(async () => {
        offArgs = ctx.window?.onArgs?.((args) => {
            if (['day', 'week', 'month'].includes(args?.view)) view = args.view;
            if (validDate(args?.date)) navigate(args.date);
        });
        try {
            [prefs, projects] = await Promise.all([api.preferences(), api.projects()]);
        } catch (e) {
            loadError = e.message;
            prefs = { timezone: null, week_start: null, reminders: { timed: [10], all_day: [-540] }, working_hours: {}, hidden_sources: [] };
        }
        // the server needs the zone for working hours in free/busy answers; it cannot see the browser itself
        if (!prefs.timezone && prefs.detected_timezone !== browserZone()) {
            api.savePreferences({ detected_timezone: browserZone() }).then((p) => (prefs = p)).catch(swallow('dcalendar', 'could not record the browser time zone'));
        }
        navigate(anchor ?? today(prefs.timezone || browserZone()));
        timer = setInterval(() => (nowTick = Date.now()), 60000);
        loadProposals();
        proposalTimer = setInterval(loadProposals, PROPOSAL_POLL_MS);
    });
    onDestroy(() => {
        clearInterval(timer);
        clearInterval(proposalTimer);
        offArgs?.();
    });
</script>

<div class="dcalendar-root">
    <Toolbar>
        <Button disabled={!anchor} on:click={() => navigate(todayDate)}>{$t('toolbar.today')}</Button>
        <ButtonGroup>
            <Button iconOnly icon="chevron-left" aria-label={$t('toolbar.prev')} disabled={!anchor} on:click={() => navigate(step(view, navBase, -1))} />
            <Button iconOnly icon="chevron-right" aria-label={$t('toolbar.next')} disabled={!anchor} on:click={() => navigate(step(view, navBase, 1))} />
        </ButtonGroup>
        <SegmentedControl value={view} options={viewOptions} on:change={(e) => setView(e.detail)} />
        <svelte:fragment slot="end">
            {#if prefs}
                <StatusSwitch {t} locale={$locale} {tz} {prefs} {occurrences} nowMs={nowTick} onError={(e) => ctx.ui.toast({ message: e.message, variant: 'danger' })} />
            {/if}
            <Button icon="settings" on:click={openSettings} disabled={!prefs}>{$t('toolbar.settings')}</Button>
            <Button variant="primary" icon="plus" on:click={() => openCreate({ date: anchor ?? todayDate })} disabled={!prefs}>{$t('toolbar.newEvent')}</Button>
        </svelte:fragment>
    </Toolbar>
    <Split>
        <Sidebar key="dcalendar">
            {#if miniYear !== undefined}
                <Calendar bind:year={miniYear} bind:month={miniMonth} today={todayDate} {weekStart} maxEvents={0} on:selectDay={(e) => navigate(e.detail)} />
            {/if}
            {#if proposals.length}
                <SectionTitle text={$t('proposals.title')} />
                {#each proposals as p (p.id)}
                    <Button wrap on:click={() => openProposal(p)}>{p.title}</Button>
                {/each}
            {/if}
            {#if sources.length}
                <SectionTitle text={$t('sources.title')} />
                {#each sources as src (src.id)}
                    <div class="dcalendar-source">
                        <Checkbox checked={!hidden.has(src.id)} label={src.label} on:change={(e) => toggleSource(src.id, e.currentTarget.checked)} />
                        {#if sourceState[src.id] === 'unavailable' || sourceState[src.id] === 'slow'}
                            <Muted text={$t(`sources.${sourceState[src.id]}`)} />
                        {/if}
                    </div>
                {/each}
            {/if}
        </Sidebar>
        <Content>
            {#if dates.length}
                {#if view === 'month'}
                    <Calendar
                        bind:year={monthYear}
                        bind:month={monthMonth}
                        events={monthChips}
                        today={todayDate}
                        {weekStart}
                        maxEvents={3}
                        on:selectDay={(e) => openCreate({ date: e.detail, allDay: true })}
                        on:selectEvent={(e) => openOccurrence(e.detail.occ)}
                    />
                {:else}
                    <Scheduler
                        {dates}
                        startHour={0}
                        endHour={24}
                        events={scheduled.events}
                        allDayEvents={scheduled.allDayEvents}
                        {workHours}
                        now={nowMarker}
                        initialScrollHour={firstWork}
                        editable
                        fill
                        on:selectEvent={(e) => openOccurrence(e.detail.occ)}
                        on:selectSlot={onSlot}
                        on:moveEvent={onMove}
                        on:resizeEvent={onResize}
                    />
                {/if}
            {/if}
        </Content>
    </Split>
</div>

<style>
    .dcalendar-root {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
    }
    .dcalendar-root :global(.dlabsos-split) {
        flex: 1;
        min-height: 0;
    }
    .dcalendar-source {
        display: flex;
        flex-direction: column;
        padding: var(--dlabsos-space-1) var(--dlabsos-space-2);
    }
    .dcalendar-root :global(.dlabsos-content) {
        display: flex;
        flex-direction: column;
        min-height: 0;
    }
</style>
