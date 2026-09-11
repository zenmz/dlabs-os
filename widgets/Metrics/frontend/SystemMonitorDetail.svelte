<script>
    import { onMount, onDestroy } from 'svelte';
    import { metrics, resolveDaemonBase } from './metricsStore.js';
    import { formatGB, statusFor } from './metricsFormat.js';
    import { Chart, ProgressBar } from '@dlabsos/ui';

    const MAX_POINTS = 60;

    const RADIUS = 50;
    const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

    // Nilai live dibaca dari metricsStore (satu koneksi SSE dipakai bareng kartu
    // rail + window ini, supaya window tak perlu buka EventSource sendiri dan
    // dobel koneksi ke daemon).
    let cpu = null;
    let perCpu = [];
    let history = [];
    let online = false;
    let model = null;
    let cores = null;
    let ram = null;
    let swap = null;
    let disk = null;

    let unsub = null;

    $: status = statusFor(cpu);
    $: gaugeOffset = cpu === null ? CIRCUMFERENCE : CIRCUMFERENCE * (1 - Math.min(cpu, 100) / 100);
    $: gaugeAngle = cpu === null ? -90 : -90 + (Math.min(cpu, 100) / 100) * 360;
    $: gaugeDotX = 60 + RADIUS * Math.cos((gaugeAngle * Math.PI) / 180);
    $: gaugeDotY = 60 + RADIUS * Math.sin((gaugeAngle * Math.PI) / 180);

    $: ramPct = ram?.pct ?? null;
    $: diskPct = disk?.pct ?? null;
    $: ramStatus = statusFor(ramPct);
    $: diskStatus = statusFor(diskPct);

    // Riwayat CPU (sparkline) dipelihara lokal di window ini dari nilai store —
    // store sengaja tidak menyimpan history (hemat memori untuk kartu rail).
    // Preload 60 titik awal via satu GET /history (bukan stream persisten).
    function pushHistory(value) {
        history = [...history, value].slice(-MAX_POINTS);
    }

    function loadHistory() {
        // Base yang sama dgn store (resolved sekali) — di Docker multi-peer ini port
        // host per-peer, bukan 127.0.0.1:3030 di dalam container.
        resolveDaemonBase()
            .then((base) => fetch(base + '/history'))
            .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
            .then((samples) => {
                if (!Array.isArray(samples) || samples.length === 0) return;
                history = samples.slice(-MAX_POINTS).map((s) => s.cpu_pct ?? 0);
            })
            .catch(() => {});
    }

    // Window ini sengaja selalu gelap (lihat token override di .sysmon), jadi
    // warna chart dikunci lewat `options` alih-alih token tema global. `colorStops`
    // eksplisit (bukan mengandalkan resolusi otomatis dari `colors`) — <Chart> fondasi
    // memanggil updateOptions() tiap tick SSE, dan tanpa colorStops eksplisit stop
    // pertama gradien kadang jatuh ke hitam alih-alih indigo pada update berulang.
    const historyChartOptions = {
        colors: ['#818cf8'],
        fill: {
            type: 'gradient',
            gradient: {
                shadeIntensity: 1,
                colorStops: [
                    { offset: 0, color: '#818cf8', opacity: 0.4 },
                    { offset: 100, color: '#818cf8', opacity: 0.02 },
                ],
            },
        },
        grid: { borderColor: 'rgba(255,255,255,0.08)', strokeDashArray: 3 },
        xaxis: { labels: { show: false }, axisTicks: { show: false }, axisBorder: { show: false } },
        yaxis: { min: 0, max: 100, labels: { style: { colors: '#94a3b8' } } },
        tooltip: { theme: 'dark', y: { formatter: (v) => v.toFixed(0) + '%' } },
    };

    onMount(() => {
        metrics.start();
        loadHistory();

        // Live: satu subscription ke store bersama. Append ke sparkline hanya saat
        // nilai CPU benar-benar berubah, supaya tidak dobel saat store update field
        // lain (ram/disk) di sample yang sama.
        unsub = metrics.subscribe((s) => {
            const prevCpu = cpu;
            online = s.online;
            model = s.model;
            cores = s.cores;
            cpu = s.cpu;
            perCpu = s.perCpu;
            ram = s.ram;
            swap = s.swap;
            disk = s.disk;
            if (s.cpu !== null && s.cpu !== prevCpu) pushHistory(s.cpu);
        });
    });

    onDestroy(() => {
        unsub?.();
    });
</script>

<div class="sysmon">
    <div class="sysmon-top">
        <div class="sysmon-heading">
            <h2>Processor</h2>
            <p class="sysmon-subtitle">{model ?? 'Mendeteksi CPU…'}{cores ? ` · ${cores} core` : ''}</p>
            <div class="sysmon-status">
                <span class="sysmon-status-dot" style:background={status.color}></span>
                <span class="sysmon-status-label" style:color={status.color}>{status.label}</span>
            </div>
        </div>

        <div class="sysmon-gauge">
            <svg viewBox="0 0 120 120" width="120" height="120">
                <circle cx="60" cy="60" r={RADIUS} fill="none" stroke="rgba(255,255,255,0.08)" stroke-width="8" />
                <circle
                    cx="60" cy="60" r={RADIUS} fill="none" stroke="url(#sysmon-gauge-gradient)" stroke-width="8"
                    stroke-linecap="round"
                    stroke-dasharray={CIRCUMFERENCE}
                    stroke-dashoffset={gaugeOffset}
                    transform="rotate(-90 60 60)"
                />
                {#if cpu !== null}
                    <circle cx={gaugeDotX} cy={gaugeDotY} r="4.5" fill="#e0e7ff" />
                {/if}
                <defs>
                    <linearGradient id="sysmon-gauge-gradient" x1="0%" y1="0%" x2="100%" y2="100%">
                        <stop offset="0%" stop-color="#818cf8" />
                        <stop offset="100%" stop-color="#38bdf8" />
                    </linearGradient>
                </defs>
            </svg>
            <div class="sysmon-gauge-center">
                <span class="sysmon-gauge-value">{cpu !== null ? cpu.toFixed(0) : '—'}%</span>
                <span class="sysmon-gauge-caption">Utilization</span>
            </div>
        </div>
    </div>

    <div class="sysmon-history">
        <Chart type="area" series={[{ name: 'CPU', data: history }]} height={140} options={historyChartOptions} />
    </div>

    <div class="sysmon-cores-label">
        <span>Per core</span>
        <span class="sysmon-online" class:is-online={online}>{online ? 'live' : 'offline'}</span>
    </div>

    <div class="sysmon-cores">
        {#each perCpu as pct, i (i)}
            <div class="sysmon-core-row">
                <span class="sysmon-core-name">Core {i}</span>
                <div class="sysmon-core-bar" style="--dlabsos-blue: {statusFor(pct).color}">
                    <ProgressBar value={Math.min(pct, 100)} />
                </div>
                <span class="sysmon-core-pct">{pct.toFixed(0)}%</span>
            </div>
        {/each}
        {#if perCpu.length === 0}
            <p class="sysmon-cores-empty">Menunggu data per core…</p>
        {/if}
    </div>

    <div class="sysmon-resources">
        <section class="sysmon-res">
            <div class="sysmon-res-head">
                <span class="sysmon-res-title">Memory</span>
                <span class="sysmon-res-pct" style:color={ramStatus.color}>
                    {ramPct !== null ? ramPct.toFixed(0) + '%' : '—'}
                </span>
            </div>
            <div class="sysmon-res-bar" style="--dlabsos-blue: {ramStatus.color}">
                <ProgressBar value={ramPct !== null ? Math.min(ramPct, 100) : 0} />
            </div>
            <div class="sysmon-res-meta">
                <span>{ram ? formatGB(ram.used) : '—'} / {ram ? formatGB(ram.total) : '—'} GB terpakai</span>
                <span>Swap {swap ? formatGB(swap.used) : '—'} GB</span>
            </div>
        </section>

        <section class="sysmon-res">
            <div class="sysmon-res-head">
                <span class="sysmon-res-title">Storage</span>
                <span class="sysmon-res-pct" style:color={diskStatus.color}>
                    {diskPct !== null ? diskPct.toFixed(0) + '%' : '—'}
                </span>
            </div>
            <div class="sysmon-res-bar" style="--dlabsos-blue: {diskStatus.color}">
                <ProgressBar value={diskPct !== null ? Math.min(diskPct, 100) : 0} />
            </div>
            <div class="sysmon-res-meta">
                <span>{disk ? formatGB(disk.used) : '—'} / {disk ? formatGB(disk.total) : '—'} GB terpakai</span>
                <span>{disk ? formatGB(disk.total - disk.used) : '—'} GB tersedia</span>
            </div>
        </section>
    </div>
</div>

<style>
    .sysmon {
        /* Window ini sengaja selalu gelap terlepas dari tema desktop — token
           di-override lokal di sini supaya <ProgressBar>/<Chart> fondasi di
           dalamnya ikut warna gelap yang konsisten (bukan ikut tema global). */
        --dlabsos-text: #f8fafc;
        --dlabsos-text-muted: #94a3b8;
        --dlabsos-divider: rgba(255, 255, 255, 0.08);
        /* Track <ProgressBar> (RAM/Storage/per-core) pakai token ini —
           tanpa override ini track ikut tema desktop (bisa terang kalau
           light mode), kontras jelek di panel yang sengaja selalu gelap. */
        --dlabsos-panel-border: rgba(255, 255, 255, 0.08);

        min-height: 100%;
        padding: 1.5rem;
        background: linear-gradient(165deg, #1c1c22 0%, #131317 100%);
        color: #e2e8f0;
        font-family: inherit;
        box-sizing: border-box;
    }

    .sysmon-top {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 1rem;
    }

    .sysmon-heading h2 {
        margin: 0;
        font-size: 1.35rem;
        font-weight: 700;
        color: var(--dlabsos-text);
    }

    .sysmon-subtitle {
        margin: 0.15rem 0 0.6rem;
        font-size: 0.8rem;
        color: var(--dlabsos-text-muted);
    }

    .sysmon-status {
        display: flex;
        align-items: center;
        gap: 0.4rem;
    }

    .sysmon-status-dot {
        width: 0.5rem;
        height: 0.5rem;
        border-radius: 50%;
        flex-shrink: 0;
    }

    .sysmon-status-label {
        font-size: 0.8rem;
        font-weight: 600;
    }

    .sysmon-gauge {
        position: relative;
        width: 120px;
        height: 120px;
        flex-shrink: 0;
    }

    .sysmon-gauge-center {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
    }

    .sysmon-gauge-value {
        font-size: 1.4rem;
        font-weight: 700;
        color: var(--dlabsos-text);
        line-height: 1;
    }

    .sysmon-gauge-caption {
        font-size: 0.65rem;
        color: var(--dlabsos-text-muted);
        margin-top: 0.2rem;
    }

    .sysmon-history {
        margin: 1.5rem -0.25rem 0.5rem;
    }

    .sysmon-cores-label {
        display: flex;
        align-items: center;
        justify-content: space-between;
        margin: 1rem 0 0.6rem;
        font-size: 0.7rem;
        font-weight: 600;
        letter-spacing: 0.04em;
        color: var(--dlabsos-text-muted);
        text-transform: uppercase;
    }

    .sysmon-online {
        color: var(--dlabsos-warn);
    }

    .sysmon-online.is-online {
        color: var(--dlabsos-green);
    }

    .sysmon-cores {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
    }

    .sysmon-core-row {
        display: flex;
        align-items: center;
        gap: 0.6rem;
    }

    .sysmon-core-name {
        width: 3.3rem;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted);
        flex-shrink: 0;
    }

    .sysmon-core-bar {
        flex: 1;
    }

    .sysmon-core-pct {
        width: 2.2rem;
        text-align: right;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted);
        flex-shrink: 0;
    }

    .sysmon-cores-empty {
        font-size: 0.75rem;
        color: var(--dlabsos-text-muted);
        margin: 0;
    }

    .sysmon-resources {
        display: flex;
        flex-direction: column;
        gap: 1rem;
        margin-top: 1.5rem;
        padding-top: 1.25rem;
        border-top: 1px solid var(--dlabsos-divider);
    }

    .sysmon-res-head {
        display: flex;
        align-items: baseline;
        justify-content: space-between;
        margin-bottom: 0.4rem;
    }

    .sysmon-res-title {
        font-size: 0.7rem;
        font-weight: 600;
        letter-spacing: 0.04em;
        text-transform: uppercase;
        color: var(--dlabsos-text-muted);
    }

    .sysmon-res-pct {
        font-size: 0.85rem;
        font-weight: 700;
        font-variant-numeric: tabular-nums;
    }

    .sysmon-res-meta {
        display: flex;
        align-items: baseline;
        justify-content: space-between;
        margin-top: 0.4rem;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted);
    }
</style>
