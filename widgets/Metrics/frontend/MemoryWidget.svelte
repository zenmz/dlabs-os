<script>
    import { onMount } from 'svelte';
    import MemoryStick from '@lucide/svelte/icons/memory-stick';
    import { metrics } from './metricsStore.js';
    import { statusFor, formatGB } from './metricsFormat.js';
    import WidgetCard from './WidgetCard.svelte';
    import { Button } from '@dlabsos/ui';

    const SEGMENTS = 8;

    $: ram = $metrics.ram;
    $: swap = $metrics.swap;
    $: pct = ram?.pct ?? null;
    $: status = statusFor(pct);
    $: filledSegments = pct === null ? 0 : Math.round((Math.min(pct, 100) / 100) * SEGMENTS);

    onMount(() => metrics.start());
</script>

<WidgetCard>
    <div class="mw-top">
        <div class="mw-info">
            <h3 class="mw-title">Memory</h3>
            <p class="mw-subtitle">{ram ? formatGB(ram.total) + ' GB Physical' : 'Mendeteksi RAM…'}</p>
        </div>
        <span class="mw-icon" aria-hidden="true"><MemoryStick size={20} strokeWidth={1.75} /></span>
    </div>

    <div class="mw-segments">
        {#each Array(SEGMENTS) as _, i (i)}
            <span
                class="mw-segment"
                class:is-filled={i < filledSegments}
                style:background={i < filledSegments ? status.color : null}
            ></span>
        {/each}
    </div>

    <div class="mw-scroll">
        <dl class="mw-stats">
            <div class="mw-stat-row">
                <dt>Memory Used</dt>
                <dd>{ram ? formatGB(ram.used) : '—'} GB</dd>
            </div>
            <div class="mw-stat-row">
                <dt>Swap Used</dt>
                <dd>{swap ? formatGB(swap.used) : '—'} GB</dd>
            </div>
        </dl>

        <div class="mw-footer">
            <Button type="button" variant="secondary" size="sm" title="Segera hadir" disabled>Free Up</Button>
        </div>
    </div>
</WidgetCard>

<style>
    .mw-top {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 0.5rem;
    }

    .mw-info {
        min-width: 0;
    }

    .mw-title {
        margin: 0;
        font-size: 1.05rem;
        font-weight: 700;
        color: var(--dlabsos-text);
        line-height: 1.2;
    }

    /* Total RAM fisik sebagai subtitle di bawah judul (mirror pola "Apple M1"
       di CPUWidget) — sifat statis hardware, bukan angka yang berubah cepat
       seperti Memory Used/Swap, jadi cocok jadi label spek, bukan baris stat. */
    .mw-subtitle {
        margin: 0.15rem 0 0;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted);
    }

    .mw-icon {
        display: flex;
        color: var(--dlabsos-text);
        opacity: 0.6;
    }

    .mw-segments {
        display: flex;
        gap: 0.3rem;
        margin: 0.85rem 0 0.9rem;
    }

    .mw-segment {
        flex: 1;
        height: 0.5rem;
        border-radius: var(--dlabsos-radius-full);
        background: rgb(var(--dlabsos-blue-rgb) / 0.15);
        transition: background 0.4s ease;
    }

    /* Wadah scroll: stats + footer (tombol Free Up) IKUT scroll bareng, bukan
       footer fixed di bawah. flex:1 + min-height:0 + overflow-y:auto — ambil
       sisa ruang WidgetCard (flex column, height:100%) dan scroll internal
       kalau isinya lebih tinggi dari ruang tersedia (kartu rowSpan kecil).
       min-height:0 wajib supaya flex item BOLEH lebih pendek dari kontennya
       (default min-height:auto mencegah scroll). */
    .mw-scroll {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        display: flex;
        flex-direction: column;
    }

    .mw-stats {
        margin: 0;
        display: flex;
        flex-direction: column;
        gap: 0.3rem;
    }

    .mw-stat-row {
        display: flex;
        align-items: baseline;
        justify-content: space-between;
        font-size: 0.75rem;
    }

    .mw-stat-row dt {
        color: var(--dlabsos-text-muted);
    }

    .mw-stat-row dd {
        margin: 0;
        color: var(--dlabsos-text);
        font-weight: 600;
    }

    .mw-footer {
        display: flex;
        justify-content: flex-end;
        /* margin-top:auto — di dalam .mw-scroll (flex column), footer terdorong
           ke bawah selama masih ada ruang; begitu isi melebihi ruang, ia ikut
           ter-scroll bareng daftar stat (bukan fixed di bawah kartu). */
        margin-top: auto;
        padding-top: 0.6rem;
    }

</style>
