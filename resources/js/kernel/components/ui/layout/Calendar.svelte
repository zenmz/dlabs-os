<!--
  Calendar — month view with events (not just a date picker); wraps .dlabsos-calendar*.
    events = [{ date:'YYYY-MM-DD', label, variant? }]. Prev/next month nav.
    bind:year / bind:month (0-based). weekStart (0 = Sunday), maxEvents per cell (rest as "+n"),
    today (ISO date in the consumer's display zone), locale (default: active UI locale).
    Emits 'selectDay' (ISO date) on a cell click and only 'selectEvent' (event) on a chip click. @dlabsos/ui.
-->
<script>
    import { t as tr, locale as uiLocale } from '../../../lib/i18n/index.js';
    import { createEventDispatcher } from 'svelte';
    import ChevronLeft from '@lucide/svelte/icons/chevron-left';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import Button from '../primitives/Button.svelte';
    import { isoDate, monthCells, monthLabel, weekdayLabels } from '../../../lib/calendarLayout.js';

    const now = new Date();
    export let year = now.getFullYear();
    export let month = now.getMonth(); // 0-based
    export let events = [];
    export let weekStart = 0;
    export let maxEvents = 2;
    export let today = isoDate(now);
    export let locale = null;

    const dispatch = createEventDispatcher();

    $: activeLocale = locale ?? $uiLocale;
    $: weekdays = weekdayLabels(activeLocale, weekStart);
    $: title = monthLabel(activeLocale, year, month);
    $: cells = monthCells(year, month, weekStart);
    $: dayFormat = new Intl.DateTimeFormat(activeLocale, { dateStyle: 'full' });
    $: dayName = (d) => dayFormat.format(d);
    $: eventsByDate = events.reduce((acc, e) => ((acc[e.date] = acc[e.date] || []).push(e), acc), {});

    function prev() {
        if (month === 0) { month = 11; year -= 1; } else month -= 1;
    }
    function next() {
        if (month === 11) { month = 0; year += 1; } else month += 1;
    }
</script>

<div class="dlabsos-calendar">
    <div class="dlabsos-calendar-head">
        <span>{title}</span>
        <span class="dlabsos-calendar-nav">
            <Button iconOnly size="sm" type="button" aria-label={$tr('ui.calendar.prevMonth')} on:click={prev}><ChevronLeft size={14} strokeWidth={2} /></Button>
            <Button iconOnly size="sm" type="button" aria-label={$tr('ui.calendar.nextMonth')} on:click={next}><ChevronRight size={14} strokeWidth={2} /></Button>
        </span>
    </div>
    <div class="dlabsos-calendar-grid">
        {#each weekdays as wd}
            <div class="dlabsos-calendar-weekday">{wd}</div>
        {/each}
        {#each cells as cell (cell.key)}
            {@const dayEvents = eventsByDate[cell.key] || []}
            <div class="dlabsos-calendar-cell" class:is-other={!cell.inMonth} class:is-today={cell.key === today}>
                <button type="button" class="dlabsos-calendar-hit" aria-label={dayName(cell.date)} aria-current={cell.key === today ? 'date' : undefined} on:click={() => dispatch('selectDay', cell.key)}></button>
                <span class="dlabsos-calendar-daynum">{cell.date.getDate()}</span>
                {#each dayEvents.slice(0, maxEvents) as ev}
                    <button type="button" class="dlabsos-calendar-event is-{ev.variant ?? 'info'}" title={ev.label} on:click={() => dispatch('selectEvent', ev)}>{ev.label}</button>
                {/each}
                {#if dayEvents.length > maxEvents}
                    <span class="dlabsos-calendar-more">{$tr('ui.calendar.more', { count: dayEvents.length - maxEvents })}</span>
                {/if}
            </div>
        {/each}
    </div>
</div>

<style>
    @layer dlabsos.components {
        /* Calendar: month view. */
        .dlabsos-calendar {
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            overflow: hidden;
        }
        .dlabsos-calendar-head {
            display: flex;
            align-items: center;
            justify-content: space-between;
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            background: var(--dlabsos-panel-bg-muted);
            border-bottom: 1px solid var(--dlabsos-divider);
            font-weight: 600;
            font-size: var(--dlabsos-fs-sm);
        }
        .dlabsos-calendar-nav { display: inline-flex; gap: var(--dlabsos-space-1); }
        .dlabsos-calendar-grid { display: grid; grid-template-columns: repeat(7, 1fr); }
        .dlabsos-calendar-weekday {
            padding: var(--dlabsos-space-1);
            text-align: center;
            font-size: var(--dlabsos-fs-xs);
            font-weight: 700;
            text-transform: uppercase;
            color: var(--dlabsos-text-muted);
            border-bottom: 1px solid var(--dlabsos-divider);
        }
        .dlabsos-calendar-cell {
            position: relative;
            min-height: 3.4rem;
            padding: 0.2rem;
            border: none;
            border-right: 1px solid var(--dlabsos-divider);
            border-bottom: 1px solid var(--dlabsos-divider);
            display: flex;
            flex-direction: column;
            gap: 0.15rem;
            background: transparent;
            text-align: left;
            min-width: 0;
        }
        .dlabsos-calendar-cell:hover { background: var(--dlabsos-surface-hover); }
        /* Full-cell hit target behind the chips, so chips stay sibling buttons instead of nesting. */
        .dlabsos-calendar-hit {
            position: absolute;
            inset: 0;
            border: none;
            padding: 0;
            background: transparent;
            cursor: pointer;
        }
        .dlabsos-calendar-hit:focus-visible { outline: 2px solid var(--dlabsos-blue); outline-offset: -2px; }
        .dlabsos-calendar-daynum, .dlabsos-calendar-more { position: relative; pointer-events: none; }
        .dlabsos-calendar-event { position: relative; }
        .dlabsos-calendar-event:focus-visible { outline: 2px solid var(--dlabsos-blue); outline-offset: 1px; }
        .dlabsos-calendar-cell:nth-child(7n) { border-right: none; }
        .dlabsos-calendar-daynum { font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text); align-self: flex-end; }
        .dlabsos-calendar-cell.is-other .dlabsos-calendar-daynum { color: var(--dlabsos-text-muted); opacity: 0.5; }
        .dlabsos-calendar-cell.is-today .dlabsos-calendar-daynum {
            background: var(--dlabsos-blue);
            color: var(--dlabsos-text-on-accent);
            border-radius: var(--dlabsos-radius-full);
            width: 1.3rem;
            height: 1.3rem;
            display: inline-flex;
            align-items: center;
            justify-content: center;
        }
        .dlabsos-calendar-event {
            font-size: var(--dlabsos-fs-xs);
            padding: 0.05rem 0.25rem;
            border-radius: var(--dlabsos-radius-sm);
            background: rgb(var(--dlabsos-blue-rgb) / 0.15);
            color: var(--dlabsos-blue);
            overflow: hidden;
            text-overflow: ellipsis;
            white-space: nowrap;
            border: none;
            font-family: inherit;
            text-align: left;
            cursor: pointer;
        }
        .dlabsos-calendar-more { font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); padding: 0 0.25rem; }
        /* Variant classes come from interpolation (`is-{ev.variant}`), so :global() stops Svelte pruning them */
        .dlabsos-calendar-event:global(.is-success) { background: rgb(var(--dlabsos-green-rgb) / 0.15); color: var(--dlabsos-green); }
        .dlabsos-calendar-event:global(.is-danger) { background: rgb(var(--dlabsos-danger-rgb) / 0.15); color: var(--dlabsos-danger); }
        .dlabsos-calendar-event:global(.is-warn) { background: rgb(var(--dlabsos-warn-rgb) / 0.15); color: var(--dlabsos-warn); }
    }
</style>
