<!--
  Scheduler — tampilan minggu/hari dengan slot jam & event terposisi (bukan sekadar
  Calendar bulanan). Membungkus atom .dlabsos-scheduler*. days = label kolom (mis.
  Sen..Jum; untuk "hari" cukup satu). events = [{ day (index kolom), start, end (jam
  desimal, mis. 9.5), label, variant? }]. Rentang jam startHour..endHour. Emit
  'selectEvent'. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';

    export let days = ['Sen', 'Sel', 'Rab', 'Kam', 'Jum'];
    export let startHour = 7;
    export let endHour = 20;
    export let events = [];
    const slotRem = 2.4; // samakan dengan tinggi .dlabsos-scheduler-slot di app.css

    const dispatch = createEventDispatcher();
    $: hours = Array.from({ length: endHour - startHour }, (_, i) => startHour + i);
    $: template = `3rem repeat(${days.length}, 1fr)`;
</script>

<div class="dlabsos-scheduler">
    <div class="dlabsos-scheduler-head" style="grid-template-columns:{template}">
        <div class="dlabsos-scheduler-corner"></div>
        {#each days as d}<div class="dlabsos-scheduler-daylabel">{d}</div>{/each}
    </div>
    <div class="dlabsos-scheduler-body" style="grid-template-columns:{template}">
        <div class="dlabsos-scheduler-gutter">
            {#each hours as h}<div class="dlabsos-scheduler-hour">{h}:00</div>{/each}
        </div>
        {#each days as _, di}
            <div class="dlabsos-scheduler-col">
                {#each hours as _h}<div class="dlabsos-scheduler-slot"></div>{/each}
                {#each events.filter((e) => e.day === di) as ev}
                    <div
                        class="dlabsos-scheduler-event is-{ev.variant ?? 'info'}"
                        style="top:{(ev.start - startHour) * slotRem}rem; height:{(ev.end - ev.start) * slotRem}rem"
                        role="button"
                        tabindex="0"
                        on:click={() => dispatch('selectEvent', ev)}
                    >
                        {ev.label}
                    </div>
                {/each}
            </div>
        {/each}
    </div>
</div>

<style>
    @layer dlabsos.components {
        /* Scheduler — tampilan minggu/hari dengan slot jam. */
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
        /* Kelas varian dipasang via interpolasi `is-{ev.variant}` (tak literal di
           template) — :global() supaya Svelte tak memangkasnya. */
        .dlabsos-scheduler-event:global(.is-success) { background: rgb(var(--dlabsos-green-rgb) / 0.18); border-left-color: var(--dlabsos-green); }
        .dlabsos-scheduler-event:global(.is-danger) { background: rgb(var(--dlabsos-danger-rgb) / 0.18); border-left-color: var(--dlabsos-danger); }
        .dlabsos-scheduler-event:global(.is-warn) { background: rgb(var(--dlabsos-warn-rgb) / 0.18); border-left-color: var(--dlabsos-warn); }
    }
</style>
