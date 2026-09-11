<script>
    import { onMount } from 'svelte';
    import { metrics } from './metricsStore.js';
    import { statusFor } from './metricsFormat.js';
    import WidgetCard from './WidgetCard.svelte';

    // ctx dari kernel (buildWidgetCtx) — { openWindow, theme, ui, apiBase }.
    export let ctx;

    // Surface window milik paket ini (metrics), dibuka via ctx.openWindow —
    // pluginSlug harus cocok dengan id surface kind:'window' di manifest/main.js.
    const DETAIL_WINDOW = { pluginSlug: 'system-monitor', title: 'System Monitor', width: 460, height: 680 };

    const RADIUS = 26;
    const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

    $: cpu = $metrics.cpu;
    $: status = statusFor(cpu);
    $: gaugeOffset = cpu === null ? CIRCUMFERENCE : CIRCUMFERENCE * (1 - Math.min(cpu, 100) / 100);
    $: gaugeAngle = cpu === null ? -90 : -90 + (Math.min(cpu, 100) / 100) * 360;
    $: gaugeDotX = 32 + RADIUS * Math.cos((gaugeAngle * Math.PI) / 180);
    $: gaugeDotY = 32 + RADIUS * Math.sin((gaugeAngle * Math.PI) / 180);

    function openDetail() {
        ctx.openWindow(DETAIL_WINDOW);
    }

    onMount(() => metrics.start());
</script>

<WidgetCard onClick={openDetail} sourceId="system-monitor">
    <div class="wm-top">
        <div class="wm-info">
            <h3 class="wm-title">Processor</h3>
            <p class="wm-subtitle">{$metrics.model ?? 'Mendeteksi CPU…'}</p>
        </div>

        <div class="wm-side">
            <div class="wm-status">
                <span class="wm-status-dot" class:is-online={$metrics.online} style:background={status.color}></span>
                <span class="wm-status-label" style:--status-color={status.color}>{status.label}</span>
            </div>

            <div class="wm-gauge">
                <svg viewBox="0 0 64 64" width="100%" height="100%">
                    <circle cx="32" cy="32" r={RADIUS} fill="none" stroke="rgb(100 116 139 / 0.18)" stroke-width="6" />
                    <circle
                        cx="32" cy="32" r={RADIUS} fill="none" stroke="url(#wm-gauge-gradient)" stroke-width="6"
                        stroke-linecap="round"
                        stroke-dasharray={CIRCUMFERENCE}
                        stroke-dashoffset={gaugeOffset}
                        transform="rotate(-90 32 32)"
                    />
                    {#if cpu !== null}
                        <circle cx={gaugeDotX} cy={gaugeDotY} r="2.5" fill="#fff" />
                    {/if}
                    <defs>
                        <linearGradient id="wm-gauge-gradient" x1="0%" y1="0%" x2="100%" y2="100%">
                            <stop offset="0%" style="stop-color: var(--dlabsos-blue)" />
                            <stop offset="100%" style="stop-color: var(--dlabsos-green)" />
                        </linearGradient>
                    </defs>
                </svg>
                <div class="wm-gauge-center">
                    <span class="wm-gauge-value">{cpu !== null ? cpu.toFixed(0) : '—'}%</span>
                </div>
            </div>
        </div>
    </div>
</WidgetCard>

<style>
    .wm-top {
        display: flex;
        /* flex-start — judul & sisi (status+gauge) menempel ke ATAS kartu,
           tidak center vertikal. .wm-top sendiri flex:1 mengisi seluruh sisa
           ruang WidgetCard (dari padding-top sampai padding-bottom) supaya
           .wm-side punya tinggi acuan definit (height:100% di bawah bisa
           mengembang). min-height:0 supaya boleh mengecil juga kalau rowSpan
           kartu kecil. */
        align-items: flex-start;
        gap: 0.5rem;
        flex: 1;
        min-height: 0;
    }

    .wm-info {
        flex: 1;
        min-width: 0;
    }

    .wm-side {
        /* Wadah status+gauge. height:100% mengembang ikut tinggi .wm-top (=sisa
           ruang kartu), tapi DI-CAP max-height supaya gauge tidak jadi raksasa
           di kartu tinggi — inilah "mengembang tapi dibatasi max". Karena
           .wm-top align-items:flex-start, box ini menempel di atas. align-items:
           center di dalam sini bikin .wm-status center vertikal relatif ke
           .wm-gauge (yang mengisi tinggi penuh box ini). */
        display: flex;
        align-items: center;
        gap: 0.6rem;
        flex-shrink: 0;
        height: 100%;
        max-height: 6rem;
        min-height: 2rem;
    }

    .wm-title {
        margin: 0;
        font-size: 1.05rem;
        font-weight: 700;
        color: var(--dlabsos-text);
        line-height: 1.2;
    }

    .wm-subtitle {
        margin: 0.15rem 0 0;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted);
    }

    .wm-status {
        display: flex;
        align-items: center;
        gap: 0.4rem;
        flex-shrink: 0;
    }

    .wm-status-dot {
        width: 0.5rem;
        height: 0.5rem;
        border-radius: 50%;
        flex-shrink: 0;
        opacity: 0.5;
    }

    .wm-status-dot.is-online {
        opacity: 1;
    }

    .wm-status-label {
        font-size: 0.75rem;
        font-weight: 600;
        /* --status-color (dari statusFor()) sering kurang kontras dipakai
           langsung sebagai warna teks di atas kartu glass — campur ke arah
           --dlabsos-text (gelap di tema terang, terang di tema gelap) supaya
           tetap terbaca di kedua tema, tanpa mengubah token warna semantik
           global (dot tetap pakai warna murni, cuma teksnya yang dikontraskan). */
        color: color-mix(in srgb, var(--status-color) 60%, var(--dlabsos-text) 40%);
    }

    .wm-gauge {
        position: relative;
        /* Isi tinggi penuh .wm-side (yang sudah mengembang + di-cap max-height
           di sana). width:auto + aspect-ratio:1 menghitung lebar dari tinggi
           final ini — gauge tetap bundar sempurna di ukuran berapa pun. */
        height: 100%;
        width: auto;
        aspect-ratio: 1;
        flex-shrink: 0;
        /* container query utk ukuran font %  — supaya teks ikut mengecil/
           membesar proporsional terhadap ukuran gauge sungguhan, bukan rem tetap. */
        container-type: size;
    }

    .wm-gauge-center {
        position: absolute;
        inset: 0;
        display: flex;
        align-items: center;
        justify-content: center;
    }

    .wm-gauge-value {
        font-size: clamp(0.6rem, 24cqh, 0.95rem);
        font-weight: 700;
        color: var(--dlabsos-text);
    }

</style>
