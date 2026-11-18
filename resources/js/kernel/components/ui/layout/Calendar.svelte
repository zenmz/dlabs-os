<!--
  Calendar — tampilan bulan dengan event (bukan sekadar date picker). Membungkus
  atom .dlabsos-calendar*. events = [{ date:'YYYY-MM-DD', label, variant? }]. Nav
  prev/next bulan. bind:year / bind:month (0-based). Emit 'selectDay' saat sel
  diklik. @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { createEventDispatcher } from 'svelte';
    import ChevronLeft from '@lucide/svelte/icons/chevron-left';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import Button from '../primitives/Button.svelte';

    const now = new Date();
    export let year = now.getFullYear();
    export let month = now.getMonth(); // 0-based
    export let events = [];

    const dispatch = createEventDispatcher();
    const WEEKDAYS = ['Min', 'Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab'];
    const MONTHS = ['Januari', 'Februari', 'Maret', 'April', 'Mei', 'Juni', 'Juli', 'Agustus', 'September', 'Oktober', 'November', 'Desember'];

    const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    const todayIso = iso(now);

    // 6 minggu × 7 hari mulai dari Minggu sebelum tanggal 1.
    $: cells = (() => {
        const first = new Date(year, month, 1);
        const start = new Date(year, month, 1 - first.getDay());
        return Array.from({ length: 42 }, (_, i) => {
            const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i);
            return { date: d, key: iso(d), inMonth: d.getMonth() === month };
        });
    })();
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
        <span>{MONTHS[month]} {year}</span>
        <span class="dlabsos-calendar-nav">
            <Button iconOnly size="sm" type="button" aria-label={$tr('ui.calendar.prevMonth')} on:click={prev}><ChevronLeft size={14} strokeWidth={2} /></Button>
            <Button iconOnly size="sm" type="button" aria-label={$tr('ui.calendar.nextMonth')} on:click={next}><ChevronRight size={14} strokeWidth={2} /></Button>
        </span>
    </div>
    <div class="dlabsos-calendar-grid">
        {#each WEEKDAYS as wd}
            <div class="dlabsos-calendar-weekday">{wd}</div>
        {/each}
        {#each cells as cell}
            <button
                class="dlabsos-calendar-cell"
                class:is-other={!cell.inMonth}
                class:is-today={cell.key === todayIso}
                type="button"
                on:click={() => dispatch('selectDay', cell.key)}
            >
                <span class="dlabsos-calendar-daynum">{cell.date.getDate()}</span>
                {#each (eventsByDate[cell.key] || []).slice(0, 2) as ev}
                    <span class="dlabsos-calendar-event is-{ev.variant ?? 'info'}">{ev.label}</span>
                {/each}
            </button>
        {/each}
    </div>
</div>

<style>
    @layer dlabsos.components {
        /* Calendar — tampilan bulan. */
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
            min-height: 3.4rem;
            padding: 0.2rem;
            border: none;
            border-right: 1px solid var(--dlabsos-divider);
            border-bottom: 1px solid var(--dlabsos-divider);
            display: flex;
            flex-direction: column;
            gap: 0.15rem;
            background: transparent;
            cursor: pointer;
            text-align: left;
            font: inherit;
            color: inherit;
        }
        .dlabsos-calendar-cell:hover { background: var(--dlabsos-surface-hover); }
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
        }
        /* Kelas varian dipasang via interpolasi `is-{ev.variant}` (tak literal di
           template) — :global() supaya Svelte tak memangkasnya. */
        .dlabsos-calendar-event:global(.is-success) { background: rgb(var(--dlabsos-green-rgb) / 0.15); color: var(--dlabsos-green); }
        .dlabsos-calendar-event:global(.is-danger) { background: rgb(var(--dlabsos-danger-rgb) / 0.15); color: var(--dlabsos-danger); }
        .dlabsos-calendar-event:global(.is-warn) { background: rgb(var(--dlabsos-warn-rgb) / 0.15); color: var(--dlabsos-warn); }
    }
</style>
