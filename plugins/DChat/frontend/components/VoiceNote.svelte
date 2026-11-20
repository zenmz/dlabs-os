<script>
    // Voice message player: play/pause + waveform + duration. The real waveform is decoded from the audio (AudioContext) into ~32 bars; on decode failure it falls back to flat bars.
    // `durationMs` from the file name is the initial duration (webm/opus MediaRecorder often carries none).
    import { onMount, onDestroy } from 'svelte';
    import { Icon } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    export let src;
    export let durationMs = 0;
    export let mine = false;

    const BARS = 32;
    let audio;
    let playing = false;
    let cur = 0;
    let total = durationMs ? durationMs / 1000 : 0;
    let peaks = new Array(BARS).fill(0.35);
    let waveEl;

    $: progress = total > 0 ? Math.min(1, cur / total) : 0;

    function fmt(s) {
        s = Math.max(0, Math.round(s || 0));
        return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
    }

    async function buildWaveform() {
        if (!src) return;
        const AC = window.AudioContext || window.webkitAudioContext;
        if (!AC) return;
        let actx = null;
        try {
            const res = await fetch(src);
            const buf = await res.arrayBuffer();
            actx = new AC();
            const audioBuf = await actx.decodeAudioData(buf);
            const data = audioBuf.getChannelData(0);
            const block = Math.floor(data.length / BARS) || 1;
            const out = [];
            let max = 0;
            for (let i = 0; i < BARS; i++) {
                let peak = 0;
                for (let j = 0; j < block; j++) {
                    const v = Math.abs(data[i * block + j] || 0);
                    if (v > peak) peak = v;
                }
                out.push(peak);
                if (peak > max) max = peak;
            }
            peaks = out.map((p) => (max > 0 ? Math.max(0.12, p / max) : 0.35));
            if (isFinite(audioBuf.duration) && audioBuf.duration > 0) total = audioBuf.duration;
        } catch (_) {
            /* flat-bar fallback: player keeps working */
        } finally {
            try { actx?.close?.(); } catch (_) {}
        }
    }

    function toggle() {
        if (!audio) return;
        if (playing) audio.pause();
        else audio.play().catch(() => {});
    }

    function seek(e) {
        if (!audio || !total || !waveEl) return;
        const rect = waveEl.getBoundingClientRect();
        const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
        audio.currentTime = ratio * total;
        cur = audio.currentTime;
    }

    function onMeta() {
        if (audio && isFinite(audio.duration) && audio.duration > 0) total = audio.duration;
    }

    onMount(buildWaveform);
    onDestroy(() => { try { audio?.pause(); } catch (_) {} });
</script>

<div class="vn" class:mine>
    <button class="vn-play" on:click={toggle} aria-label={playing ? $t('ui.voice.pause') : $t('ui.voice.play')}>
        <Icon name={playing ? 'pause' : 'play'} size={15} />
    </button>
    <div class="vn-wave" bind:this={waveEl} on:click={seek} role="slider"
         aria-label={$t('ui.voice.seek')} aria-valuemin="0" aria-valuemax={Math.round(total)} aria-valuenow={Math.round(cur)} tabindex="0">
        {#each peaks as p, i}
            <span class="vn-bar" class:played={i / peaks.length < progress} style="height: {Math.round(p * 100)}%"></span>
        {/each}
    </div>
    <span class="vn-time">{fmt(playing || cur ? cur : total)}</span>
    <!-- svelte-ignore a11y-media-has-caption -->
    <audio
        bind:this={audio}
        src={src || undefined}
        preload="metadata"
        on:play={() => (playing = true)}
        on:pause={() => (playing = false)}
        on:timeupdate={() => (cur = audio?.currentTime || 0)}
        on:loadedmetadata={onMeta}
        on:ended={() => { playing = false; cur = 0; }}
    ></audio>
</div>

<style>
    @layer dlabsos.components {
        .vn { display: flex; align-items: center; gap: 0.5rem; min-width: 180px; }
        .vn-play {
            flex-shrink: 0; width: 30px; height: 30px; border-radius: var(--dlabsos-radius-full); border: none; cursor: pointer;
            display: grid; place-items: center; color: #fff; background: var(--dlabsos-blue); /* #fff = teks pada aksen (tak ada token) */
        }
        .vn-play:hover { filter: brightness(1.08); }
        .vn-wave { flex: 1; display: flex; align-items: center; gap: 2px; height: 28px; cursor: pointer; }
        .vn-bar { flex: 1; min-width: 2px; border-radius: 1px; min-height: 3px; background: var(--dlabsos-text-muted); opacity: 0.45; }
        .vn-bar.played { background: var(--dlabsos-blue); opacity: 1; }
        .vn-time { flex-shrink: 0; font-size: 0.68rem; opacity: 0.7; font-variant-numeric: tabular-nums; }
    }
</style>
