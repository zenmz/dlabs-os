<!--
  Scheduler — week/day view with hour slots and positioned events (not a monthly Calendar). Wraps .dlabsos-scheduler*.
  Columns: days = labels (default Mon..Fri) or dates = ['YYYY-MM-DD'] (labels from the active locale).
  events = [{ day | date, start, end (decimal hours, e.g. 9.5), label, variant?, readonly? }]; overlapping events share the column side by side.
  allDayEvents = [{ day | date, span?, label, variant? }]; workHours = {start,end} or one per column (null = off all day);
  now = { day | date, hour }; initialScrollHour; fill (stretch to the parent's height); editable + snapMinutes enable drag.
  Emits selectEvent (event), selectSlot {day, date, start, end|null}, moveEvent {event, day, date, start, end}, resizeEvent {event, end}.
  Escape cancels a drag. Empty slots are pointer-only (no keyboard slot selection). @dlabsos/ui.
-->
<script>
    import { createEventDispatcher, onMount } from 'svelte';
    import { t as tr, locale as uiLocale } from '../../../lib/i18n/index.js';
    import { columnOf, dateLabel, layoutLanes, offHourBands, resizeEnd, shiftRange, snapHour } from '../../../lib/calendarLayout.js';

    export let days = null;
    export let dates = null;
    export let startHour = 7;
    export let endHour = 20;
    export let events = [];
    export let allDayEvents = [];
    export let workHours = null;
    export let now = null;
    export let initialScrollHour = null;
    export let editable = false;
    export let snapMinutes = 15;
    export let fill = false;
    export let locale = null;
    const slotRem = 2.4; // matches .dlabsos-scheduler-slot height below
    const DRAG_THRESHOLD_PX = 4;

    const dispatch = createEventDispatcher();
    let body;
    let colEls = [];
    let drag = null;
    let suppressClick = false;

    $: activeLocale = locale ?? $uiLocale;
    $: hours = Array.from({ length: endHour - startHour }, (_, i) => startHour + i);
    $: dayList = days ?? (dates ? dates.map((d) => dateLabel(activeLocale, d)) : ['mon', 'tue', 'wed', 'thu', 'fri'].map((d) => $tr(`ui.scheduler.day.${d}`)));
    $: template = `3rem repeat(${dayList.length}, 1fr)`;
    $: columns = dayList.map((_, di) => {
        const own = events.filter((e) => columnOf(e, dates) === di);
        const lanes = layoutLanes(own);
        return own.map((ev, i) => ({ ev, ...lanes[i] }));
    });
    $: allDay = (() => {
        const items = allDayEvents
            .map((ev) => ({ ev, col: columnOf(ev, dates) }))
            .filter((x) => x.col >= 0 && x.col < dayList.length)
            .map((x) => ({ ...x, span: Math.min(Math.max(1, x.ev.span ?? 1), dayList.length - x.col) }));
        const lanes = layoutLanes(items, (x) => x.col, (x) => x.col + x.span);
        return items.map((x, i) => ({ ...x, lane: lanes[i].lane }));
    })();
    $: bandsFor = (di) => (workHours == null ? [] : offHourBands(Array.isArray(workHours) ? workHours[di] ?? null : workHours, startHour, endHour));
    $: nowCol = now ? columnOf(now, dates) : -1;
    $: nowVisible = nowCol >= 0 && now.hour >= startHour && now.hour <= endHour;

    const top = (hour) => `${(hour - startHour) * slotRem}rem`;
    const height = (from, to) => `${(to - from) * slotRem}rem`;
    const laneStyle = (lane, lanes) => `left:calc(${(lane / lanes) * 100}% + 2px); width:calc(${100 / lanes}% - 4px); right:auto`;

    function rootFontPx() {
        return parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
    }
    // Falls back to the CSS slot size when the column has no layout yet (hidden at mount).
    function hourPx() {
        const r = colEls[0]?.getBoundingClientRect();
        return r && r.height ? r.height / (endHour - startHour) : slotRem * rootFontPx();
    }
    function colAt(x) {
        return colEls.findIndex((el) => {
            const r = el?.getBoundingClientRect();
            return r && x >= r.left && x < r.right;
        });
    }
    function hourAt(di, y) {
        const r = colEls[di].getBoundingClientRect();
        return startHour + (y - r.top) / hourPx();
    }
    function begin(e, state) {
        // capture is a nicety (events still reach the window listeners); synthetic or already-released pointers throw NotFoundError
        try {
            e.currentTarget.setPointerCapture?.(e.pointerId);
        } catch {
            // drag continues without capture
        }
        drag = { ...state, pointerId: e.pointerId, x0: e.clientX, y0: e.clientY, scroll0: body?.scrollTop ?? 0, moved: false, aborted: false };
    }

    function onEventDown(e, ev, di, mode) {
        if (!editable || ev.readonly || e.button !== 0 || drag) return;
        e.stopPropagation();
        begin(e, { mode, ev, col: di, col0: di, start: ev.start, end: ev.end });
    }
    function onSlotDown(e, di) {
        if (e.button !== 0 || drag || e.target.closest('.dlabsos-scheduler-event')) return;
        const step = snapMinutes / 60;
        const h = Math.min(Math.max(Math.floor(hourAt(di, e.clientY) / step) * step, startHour), endHour - step);
        begin(e, { mode: 'create', anchor: h, col: di, col0: di, start: h, end: h + step });
    }
    function onPointerMove(e) {
        if (!drag || e.pointerId !== drag.pointerId) return;
        if (e.buttons === 0) {
            const wasMoved = drag.moved || drag.wasMoved;
            drag = null;
            if (wasMoved) suppressTrailingClick();
            return;
        }
        if (drag.aborted) return;
        if (!drag.moved && Math.abs(e.clientX - drag.x0) < DRAG_THRESHOLD_PX && Math.abs(e.clientY - drag.y0) < DRAG_THRESHOLD_PX) return;
        if (!editable) {
            drag = { ...drag, aborted: true };
            return;
        }
        const scrolled = (body?.scrollTop ?? 0) - drag.scroll0;
        const delta = snapHour((e.clientY - drag.y0 + scrolled) / hourPx(), snapMinutes);
        const next = { ...drag, moved: true };
        if (drag.mode === 'move') {
            const col = colAt(e.clientX);
            Object.assign(next, shiftRange(drag.ev.start, drag.ev.end, delta, startHour, endHour), { col: col >= 0 ? col : drag.col });
        } else if (drag.mode === 'resize') {
            next.end = resizeEnd(drag.ev.start, drag.ev.end, delta, snapMinutes / 60, endHour);
        } else {
            const h = Math.min(Math.max(snapHour(hourAt(drag.col, e.clientY), snapMinutes), startHour), endHour);
            next.start = Math.min(drag.anchor, h);
            next.end = Math.max(drag.anchor + snapMinutes / 60, h);
        }
        drag = next;
    }
    function onPointerUp(e) {
        if (!drag || e.pointerId !== drag.pointerId) return;
        const d = drag;
        drag = null;
        if (d.aborted) {
            if (d.wasMoved) suppressTrailingClick();
            return;
        }
        const date = dates?.[d.col] ?? null;
        if (d.mode === 'create') {
            dispatch('selectSlot', { day: d.col, date, start: d.start, end: d.moved ? d.end : null });
            return;
        }
        if (!d.moved) return;
        suppressTrailingClick();
        const unchanged = d.col === d.col0 && d.start === d.ev.start && d.end === d.ev.end;
        if (unchanged) return;
        if (d.mode === 'move') dispatch('moveEvent', { event: d.ev, day: d.col, date, start: d.start, end: d.end });
        else dispatch('resizeEvent', { event: d.ev, end: d.end });
    }
    // The trailing click may land on another element (or none), so the flag must not outlive this gesture.
    function suppressTrailingClick() {
        suppressClick = true;
        setTimeout(() => (suppressClick = false), 0);
    }
    function onPointerCancel(e) {
        if (drag && e.pointerId === drag.pointerId) drag = null;
    }
    function onWindowKey(e) {
        if (drag && !drag.aborted && e.key === 'Escape') drag = { ...drag, aborted: true, wasMoved: drag.moved, moved: false };
    }
    function onEventClick(ev) {
        if (suppressClick) return;
        dispatch('selectEvent', ev);
    }
    function onEventKey(e, ev) {
        if (e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return;
        e.preventDefault();
        dispatch('selectEvent', ev);
    }

    onMount(() => {
        if (initialScrollHour != null && body) body.scrollTop = Math.max(0, (initialScrollHour - startHour) * hourPx());
    });
</script>

<svelte:window on:pointermove={onPointerMove} on:pointerup={onPointerUp} on:pointercancel={onPointerCancel} on:keydown={onWindowKey} />

<div class="dlabsos-scheduler" class:is-fill={fill} class:is-dragging={drag?.moved}>
    <div class="dlabsos-scheduler-head" style="grid-template-columns:{template}">
        <div class="dlabsos-scheduler-corner"></div>
        {#each dayList as d}<div class="dlabsos-scheduler-daylabel">{d}</div>{/each}
    </div>
    {#if allDay.length}
        <div class="dlabsos-scheduler-allday" style="grid-template-columns:3rem 1fr">
            <div class="dlabsos-scheduler-allday-label">{$tr('ui.scheduler.allDay')}</div>
            <div class="dlabsos-scheduler-allday-grid" style="grid-template-columns:repeat({dayList.length}, 1fr)">
                {#each allDay as item}
                    <div
                        class="dlabsos-scheduler-allday-event is-{item.ev.variant ?? 'info'}"
                        style="grid-column:{item.col + 1} / span {item.span}; grid-row:{item.lane + 1}"
                        title={item.ev.label}
                        role="button"
                        tabindex="0"
                        on:click={() => dispatch('selectEvent', item.ev)}
                        on:keydown={(e) => onEventKey(e, item.ev)}
                    >
                        {item.ev.label}
                    </div>
                {/each}
            </div>
        </div>
    {/if}
    <div class="dlabsos-scheduler-body" style="grid-template-columns:{template}" bind:this={body}>
        <div class="dlabsos-scheduler-gutter">
            {#each hours as h}<div class="dlabsos-scheduler-hour">{h}:00</div>{/each}
        </div>
        {#each dayList as _, di}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="dlabsos-scheduler-col" bind:this={colEls[di]} on:pointerdown={(e) => onSlotDown(e, di)}>
                {#each hours as _h}<div class="dlabsos-scheduler-slot"></div>{/each}
                {#each bandsFor(di) as band}
                    <div class="dlabsos-scheduler-off" style="top:{top(band.start)}; height:{height(band.start, band.end)}"></div>
                {/each}
                {#each columns[di] as item}
                    <div
                        class="dlabsos-scheduler-event is-{item.ev.variant ?? 'info'}"
                        class:is-readonly={item.ev.readonly}
                        class:is-editable={editable && !item.ev.readonly}
                        class:is-source={drag?.moved && drag.ev === item.ev}
                        style="top:{top(item.ev.start)}; height:{height(item.ev.start, item.ev.end)}; {laneStyle(item.lane, item.lanes)}"
                        title={item.ev.label}
                        role="button"
                        tabindex="0"
                        on:pointerdown={(e) => onEventDown(e, item.ev, di, 'move')}
                        on:click={() => onEventClick(item.ev)}
                        on:keydown={(e) => onEventKey(e, item.ev)}
                    >
                        {item.ev.label}
                        {#if editable && !item.ev.readonly}
                            <!-- svelte-ignore a11y_no_static_element_interactions -->
                            <div class="dlabsos-scheduler-resize" on:pointerdown={(e) => onEventDown(e, item.ev, di, 'resize')}></div>
                        {/if}
                    </div>
                {/each}
                {#if drag?.moved && drag.col === di}
                    <div class="dlabsos-scheduler-ghost" style="top:{top(drag.start)}; height:{height(drag.start, drag.end)}">{drag.ev?.label ?? ''}</div>
                {/if}
                {#if nowVisible && nowCol === di}
                    <div class="dlabsos-scheduler-now" style="top:{top(now.hour)}"></div>
                {/if}
            </div>
        {/each}
    </div>
</div>

<style>
    @layer dlabsos.components {
        /* Scheduler — week/day view with hour slots. */
        .dlabsos-scheduler {
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            overflow: hidden;
            font-size: var(--dlabsos-fs-xs);
        }
        .dlabsos-scheduler-head {
            display: grid;
            background: var(--dlabsos-panel-bg-muted);
            border-bottom: 1px solid var(--dlabsos-divider);
        }
        .dlabsos-scheduler-corner { border-right: 1px solid var(--dlabsos-divider); }
        .dlabsos-scheduler-daylabel {
            padding: var(--dlabsos-space-1);
            text-align: center;
            font-weight: 700;
            color: var(--dlabsos-text-muted);
            border-right: 1px solid var(--dlabsos-divider);
        }
        .dlabsos-scheduler-body { position: relative; display: grid; max-height: 22rem; overflow-y: auto; }
        .dlabsos-scheduler-gutter { border-right: 1px solid var(--dlabsos-divider); }
        .dlabsos-scheduler-hour {
            height: 2.4rem;
            padding: 0.1rem 0.3rem;
            text-align: right;
            color: var(--dlabsos-text-muted);
            border-bottom: 1px solid var(--dlabsos-divider);
            box-sizing: border-box;
        }
        .dlabsos-scheduler-col { position: relative; border-right: 1px solid var(--dlabsos-divider); }
        .dlabsos-scheduler-slot { height: 2.4rem; border-bottom: 1px solid var(--dlabsos-divider); box-sizing: border-box; }
        .dlabsos-scheduler-event {
            position: absolute;
            left: 2px;
            right: 2px;
            border-radius: var(--dlabsos-radius-sm);
            background: rgb(var(--dlabsos-blue-rgb) / 0.18);
            border-left: 3px solid var(--dlabsos-blue);
            color: var(--dlabsos-text);
            padding: 0.15rem 0.3rem;
            overflow: hidden;
            cursor: pointer;
        }
        /* The variant class is applied via interpolation `is-{ev.variant}` (not literal in the template), so :global() keeps Svelte from pruning it. */
        .dlabsos-scheduler-event:global(.is-success) { background: rgb(var(--dlabsos-green-rgb) / 0.18); border-left-color: var(--dlabsos-green); }
        .dlabsos-scheduler-event:global(.is-danger) { background: rgb(var(--dlabsos-danger-rgb) / 0.18); border-left-color: var(--dlabsos-danger); }
        .dlabsos-scheduler-event:global(.is-warn) { background: rgb(var(--dlabsos-warn-rgb) / 0.18); border-left-color: var(--dlabsos-warn); }
        .dlabsos-scheduler-event { z-index: 1; box-sizing: border-box; white-space: nowrap; text-overflow: ellipsis; }
        .dlabsos-scheduler-event.is-editable { cursor: grab; touch-action: none; }
        .dlabsos-scheduler-event.is-readonly { border-left-style: dashed; cursor: default; }
        .dlabsos-scheduler-event.is-source { opacity: 0.4; }
        .dlabsos-scheduler-event:focus-visible, .dlabsos-scheduler-allday-event:focus-visible { outline: 2px solid var(--dlabsos-blue); outline-offset: -2px; }
        .dlabsos-scheduler.is-dragging { user-select: none; }
        .dlabsos-scheduler.is-dragging .dlabsos-scheduler-event.is-editable { cursor: grabbing; }
        .dlabsos-scheduler-resize { position: absolute; left: 0; right: 0; bottom: 0; height: 0.4rem; cursor: ns-resize; }
        .dlabsos-scheduler-ghost {
            position: absolute;
            left: 2px;
            right: 2px;
            z-index: 2;
            box-sizing: border-box;
            border-radius: var(--dlabsos-radius-sm);
            border: 1px dashed var(--dlabsos-blue);
            background: rgb(var(--dlabsos-blue-rgb) / 0.12);
            padding: 0.15rem 0.3rem;
            overflow: hidden;
            pointer-events: none;
        }
        .dlabsos-scheduler-off { position: absolute; left: 0; right: 0; background: var(--dlabsos-panel-bg-muted); pointer-events: none; }
        .dlabsos-scheduler-now { position: absolute; left: 0; right: 0; z-index: 3; border-top: 2px solid var(--dlabsos-danger); pointer-events: none; }
        .dlabsos-scheduler-allday { display: grid; border-bottom: 1px solid var(--dlabsos-divider); }
        .dlabsos-scheduler-allday-label {
            padding: 0.15rem 0.3rem;
            text-align: right;
            color: var(--dlabsos-text-muted);
            border-right: 1px solid var(--dlabsos-divider);
        }
        .dlabsos-scheduler-allday-grid { display: grid; gap: 2px; padding: 2px; }
        .dlabsos-scheduler-allday-event {
            border-radius: var(--dlabsos-radius-sm);
            padding: 0.05rem 0.3rem;
            background: rgb(var(--dlabsos-blue-rgb) / 0.18);
            color: var(--dlabsos-text);
            overflow: hidden;
            white-space: nowrap;
            text-overflow: ellipsis;
            cursor: pointer;
        }
        .dlabsos-scheduler-allday-event:global(.is-success) { background: rgb(var(--dlabsos-green-rgb) / 0.18); }
        .dlabsos-scheduler-allday-event:global(.is-danger) { background: rgb(var(--dlabsos-danger-rgb) / 0.18); }
        .dlabsos-scheduler-allday-event:global(.is-warn) { background: rgb(var(--dlabsos-warn-rgb) / 0.18); }
        .dlabsos-scheduler.is-fill { display: flex; flex-direction: column; height: 100%; }
        .dlabsos-scheduler.is-fill .dlabsos-scheduler-body { flex: 1; min-height: 0; max-height: none; }
    }
</style>
